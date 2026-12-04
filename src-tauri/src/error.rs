//! Shared IPC error model (B5), strict 64-bit string newtypes (B4), and loose Emby wire-protocol helpers.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize, Serializer};
use serde_json::Value as JsonValue;

/// 1 second = 10,000,000 ticks (Emby / .NET tick unit).
pub const TICKS_PER_SECOND: i64 = 10_000_000;

/// Maximum safe integer for JS `number` (`2^53 - 1`), enforced on optimistic-lock `rev` counters.
pub const MAX_JS_SAFE_REV: i64 = (1_i64 << 53) - 1;

/// Unified IPC error payload returned by all Phase 1+ Tauri commands (B5).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub retryable: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<JsonValue>,
}

impl AppError {
    pub fn new(
        code: impl Into<String>,
        message: impl Into<String>,
        retryable: bool,
        details: Option<JsonValue>,
    ) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            retryable,
            details,
        }
    }

    pub fn non_retryable(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message, false, None)
    }

    pub fn retryable(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self::new(code, message, true, None)
    }

    pub fn with_details(mut self, details: JsonValue) -> Self {
        self.details = Some(details);
        self
    }

    pub fn invalid_arg(message: impl Into<String>) -> Self {
        Self::non_retryable("validation.invalidArg", message)
    }

    pub fn forbidden_window(window_label: &str, command: &str) -> Self {
        Self::non_retryable(
            "auth.forbiddenWindow",
            format!("Window '{window_label}' is not permitted to invoke '{command}'"),
        )
    }

    pub fn storage_conflict(current_rev: i64) -> Self {
        Self::new(
            "storage.conflict",
            "Record was modified concurrently; please reload and retry",
            false,
            Some(serde_json::json!({ "currentRev": current_rev })),
        )
    }

    pub fn internal(message: impl Into<String>) -> Self {
        Self::non_retryable("internal.error", message)
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "[{}] {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

pub type AppResult<T> = Result<T, AppError>;

/// Enforce window label allowlist inside Tauri commands (defense-in-depth alongside capabilities).
pub fn require_window_label(
    window: &tauri::WebviewWindow,
    allowed: &[&str],
    command: &str,
) -> AppResult<()> {
    let label = window.label();
    if allowed.contains(&label) {
        Ok(())
    } else {
        Err(AppError::forbidden_window(label, command))
    }
}

/// Current UTC Unix timestamp in milliseconds.
pub fn now_unix_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Signed 64-bit Emby ticks (`1s = 10_000_000` ticks).
///
/// Crosses the Rust <-> TS IPC boundary strictly as a base-10 string to prevent
/// IEEE-754 double precision loss for values above `2^53` (B4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Ticks(pub i64);

impl Ticks {
    pub const ZERO: Self = Self(0);

    pub fn from_secs_f64(secs: f64) -> Self {
        if !secs.is_finite() || secs <= 0.0 {
            return Self(0);
        }
        let raw = (secs * (TICKS_PER_SECOND as f64)).round();
        if raw >= (i64::MAX as f64) {
            Self(i64::MAX)
        } else if raw <= 0.0 {
            Self(0)
        } else {
            Self(raw as i64)
        }
    }

    pub fn as_secs_f64(self) -> f64 {
        (self.0 as f64) / (TICKS_PER_SECOND as f64)
    }

    pub fn raw(self) -> i64 {
        self.0
    }
}

impl From<i64> for Ticks {
    fn from(value: i64) -> Self {
        Self(value)
    }
}

impl From<Ticks> for i64 {
    fn from(value: Ticks) -> Self {
        value.0
    }
}

impl fmt::Display for Ticks {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for Ticks {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for Ticks {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct TicksVisitor;
        impl Visitor<'_> for TicksVisitor {
            type Value = Ticks;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a base-10 integer string representing 64-bit ticks")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                let digits = v.strip_prefix('-').unwrap_or(v);
                if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(de::Error::custom("expected a decimal tick count"));
                }
                v
                    .parse::<i64>()
                    .map(Ticks)
                    .map_err(|_| de::Error::custom(format!("invalid 64-bit ticks string: '{v}'")))
            }
        }
        deserializer.deserialize_str(TicksVisitor)
    }
}

/// Unsigned 64-bit byte count.
///
/// Crosses the Rust <-> TS IPC boundary strictly as a base-10 string to prevent
/// IEEE-754 double precision loss for values above `2^53` (B4).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Bytes(pub u64);

impl Bytes {
    pub const ZERO: Self = Self(0);

    pub fn raw(self) -> u64 {
        self.0
    }
}

impl From<u64> for Bytes {
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<Bytes> for u64 {
    fn from(value: Bytes) -> Self {
        value.0
    }
}

impl fmt::Display for Bytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0)
    }
}

impl Serialize for Bytes {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: Serializer,
    {
        serializer.serialize_str(&self.0.to_string())
    }
}

impl<'de> Deserialize<'de> for Bytes {
    fn deserialize<D>(deserializer: D) -> Result<Self, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct BytesVisitor;
        impl Visitor<'_> for BytesVisitor {
            type Value = Bytes;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a base-10 unsigned integer string representing 64-bit bytes")
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v.is_empty() || !v.bytes().all(|byte| byte.is_ascii_digit()) {
                    return Err(de::Error::custom("expected a decimal byte count"));
                }
                v
                    .parse::<u64>()
                    .map(Bytes)
                    .map_err(|_| de::Error::custom(format!("invalid 64-bit bytes string: '{v}'")))
            }
        }
        deserializer.deserialize_str(BytesVisitor)
    }
}

/// Loose wire-protocol serde helpers specifically for Emby/Drivemby JSON responses,
/// where servers may emit integer IDs or floating-point ticks/sizes.
pub mod loose_serde {
    use std::fmt;

    use serde::de::{self, Deserializer, Visitor};

    pub fn de_string_or_number<'de, D>(deserializer: D) -> Result<String, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(de_opt_string_or_number(deserializer)?.unwrap_or_default())
    }

    pub fn de_opt_string_or_number<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptStringOrNumber;
        impl Visitor<'_> for OptStringOrNumber {
            type Value = Option<String>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a string, number, or null")
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E> {
                Ok(Some(v.to_owned()))
            }

            fn visit_string<E>(self, v: String) -> Result<Self::Value, E> {
                Ok(Some(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Some(v.to_string()))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(Some(v.to_string()))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E> {
                if v.is_finite() && v.fract() == 0.0 && v >= (i64::MIN as f64) && v <= (i64::MAX as f64) {
                    Ok(Some((v as i64).to_string()))
                } else {
                    Ok(Some(v.to_string()))
                }
            }
        }
        deserializer.deserialize_any(OptStringOrNumber)
    }

    pub fn de_i64_loose<'de, D>(deserializer: D) -> Result<i64, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(de_opt_i64_loose(deserializer)?.unwrap_or(0))
    }

    pub fn de_opt_i64_loose<'de, D>(deserializer: D) -> Result<Option<i64>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptI64Loose;
        impl Visitor<'_> for OptI64Loose {
            type Value = Option<i64>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("an integer, float, numeric string, or null")
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E> {
                Ok(Some(v))
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                i64::try_from(v)
                    .map(Some)
                    .map_err(|_| de::Error::custom(format!("u64 out of i64 range: {v}")))
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if !v.is_finite() {
                    return Err(de::Error::custom("non-finite float for i64"));
                }
                let rounded = v.round();
                if rounded < (i64::MIN as f64) || rounded > (i64::MAX as f64) {
                    return Err(de::Error::custom(format!("float out of i64 range: {v}")));
                }
                Ok(Some(rounded as i64))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(None);
                }
                if let Ok(n) = trimmed.parse::<i64>() {
                    return Ok(Some(n));
                }
                if let Ok(f) = trimmed.parse::<f64>() {
                    return self.visit_f64(f);
                }
                Err(de::Error::custom(format!("invalid loose i64 string: '{v}'")))
            }
        }
        deserializer.deserialize_any(OptI64Loose)
    }

    pub fn de_u64_loose<'de, D>(deserializer: D) -> Result<u64, D::Error>
    where
        D: Deserializer<'de>,
    {
        Ok(de_opt_u64_loose(deserializer)?.unwrap_or(0))
    }

    pub fn de_opt_u64_loose<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
    where
        D: Deserializer<'de>,
    {
        struct OptU64Loose;
        impl Visitor<'_> for OptU64Loose {
            type Value = Option<u64>;

            fn expecting(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
                formatter.write_str("a non-negative integer, float, numeric string, or null")
            }

            fn visit_none<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_unit<E>(self) -> Result<Self::Value, E> {
                Ok(None)
            }

            fn visit_u64<E>(self, v: u64) -> Result<Self::Value, E> {
                Ok(Some(v))
            }

            fn visit_i64<E>(self, v: i64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if v < 0 {
                    Ok(Some(0))
                } else {
                    Ok(Some(v as u64))
                }
            }

            fn visit_f64<E>(self, v: f64) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                if !v.is_finite() {
                    return Err(de::Error::custom("non-finite float for u64"));
                }
                let rounded = v.round();
                if rounded <= 0.0 {
                    return Ok(Some(0));
                }
                if rounded > (u64::MAX as f64) {
                    return Err(de::Error::custom(format!("float out of u64 range: {v}")));
                }
                Ok(Some(rounded as u64))
            }

            fn visit_str<E>(self, v: &str) -> Result<Self::Value, E>
            where
                E: de::Error,
            {
                let trimmed = v.trim();
                if trimmed.is_empty() {
                    return Ok(None);
                }
                if let Ok(n) = trimmed.parse::<u64>() {
                    return Ok(Some(n));
                }
                if let Ok(f) = trimmed.parse::<f64>() {
                    return self.visit_f64(f);
                }
                Err(de::Error::custom(format!("invalid loose u64 string: '{v}'")))
            }
        }
        deserializer.deserialize_any(OptU64Loose)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_and_bytes_roundtrip_above_js_safe_integer() {
        let big_ticks = Ticks((1_i64 << 53) + 1);
        let json = serde_json::to_string(&big_ticks).unwrap();
        assert_eq!(json, format!("\"{}\"", (1_i64 << 53) + 1));
        let back: Ticks = serde_json::from_str(&json).unwrap();
        assert_eq!(back, big_ticks);

        let big_bytes = Bytes((1_u64 << 53) + 1);
        let json_b = serde_json::to_string(&big_bytes).unwrap();
        assert_eq!(json_b, format!("\"{}\"", (1_u64 << 53) + 1));
        let back_b: Bytes = serde_json::from_str(&json_b).unwrap();
        assert_eq!(back_b, big_bytes);
    }

    #[test]
    fn ticks_and_bytes_reject_json_numbers() {
        assert!(serde_json::from_str::<Ticks>("12345").is_err());
        assert!(serde_json::from_str::<Ticks>("12345.0").is_err());
        assert!(serde_json::from_str::<Bytes>("12345").is_err());
        assert!(serde_json::from_str::<Bytes>("12345.0").is_err());
    }

    #[test]
    fn ticks_and_bytes_require_ascii_decimal_strings_within_range() {
        for value in ["", " 1", "1 ", "+1", "0x10", "1e2", "1.0", "１２", "--1", "-"] {
            let json = serde_json::to_string(value).unwrap();
            assert!(serde_json::from_str::<Ticks>(&json).is_err(), "{value}");
            assert!(serde_json::from_str::<Bytes>(&json).is_err(), "{value}");
        }
        assert_eq!(serde_json::from_str::<Ticks>(r#""-9223372036854775808""#).unwrap().raw(), i64::MIN);
        assert_eq!(serde_json::from_str::<Ticks>(r#""9223372036854775807""#).unwrap().raw(), i64::MAX);
        assert!(serde_json::from_str::<Ticks>(r#""9223372036854775808""#).is_err());
        assert!(serde_json::from_str::<Ticks>(r#""-9223372036854775809""#).is_err());
        assert_eq!(serde_json::from_str::<Bytes>(r#""18446744073709551615""#).unwrap().raw(), u64::MAX);
        assert!(serde_json::from_str::<Bytes>(r#""18446744073709551616""#).is_err());
        assert!(serde_json::from_str::<Bytes>(r#""-0""#).is_err());
    }

    #[test]
    fn loose_serde_handles_int_float_and_string() {
        #[derive(Deserialize)]
        struct Wire {
            #[serde(deserialize_with = "loose_serde::de_string_or_number")]
            id: String,
            #[serde(default, deserialize_with = "loose_serde::de_opt_i64_loose")]
            ticks: Option<i64>,
            #[serde(default, deserialize_with = "loose_serde::de_opt_u64_loose")]
            size: Option<u64>,
        }

        let w1: Wire = serde_json::from_str(r#"{"id": 42, "ticks": 123456.7, "size": "9007199254740993"}"#).unwrap();
        assert_eq!(w1.id, "42");
        assert_eq!(w1.ticks, Some(123457));
        assert_eq!(w1.size, Some(9007199254740993));

        let w2: Wire = serde_json::from_str(r#"{"id": "abc", "ticks": "500", "size": 1024.4}"#).unwrap();
        assert_eq!(w2.id, "abc");
        assert_eq!(w2.ticks, Some(500));
        assert_eq!(w2.size, Some(1024));
    }
}
