use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Weak,
};

use rex_core::{
    events::{CoreEvent, EventSink},
    storage::{
        secrets::{
            PlatformSecretBackend, SecretError, ANDROID_SECRET_PREFIX, MAX_SECRET_PAYLOAD_BYTES,
        },
        SettingChangedEvent,
    },
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use zeroize::Zeroizing;

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum AndroidSecretError {
    #[error("Keystore is unavailable")]
    Unavailable,
    #[error("Keystore could not authenticate this ciphertext")]
    Corrupt,
}

#[uniffi::export(callback_interface)]
pub trait AndroidSecretBridge: Send + Sync {
    fn encrypt(
        &self,
        target_name: String,
        plaintext: Vec<u8>,
    ) -> Result<Vec<u8>, AndroidSecretError>;
    fn decrypt(
        &self,
        target_name: String,
        ciphertext: Vec<u8>,
    ) -> Result<Vec<u8>, AndroidSecretError>;
    fn is_available(&self) -> bool;
}

#[uniffi::export(callback_interface)]
pub trait RexEventListener: Send + Sync {
    fn on_event(&self, event_name: String, payload_json: String);
}

pub(crate) struct AndroidBackend {
    bridge: Box<dyn AndroidSecretBridge>,
    events: Weak<QueuedEvents>,
    warned: AtomicBool,
}

impl AndroidBackend {
    pub fn new(bridge: Box<dyn AndroidSecretBridge>, events: &Arc<QueuedEvents>) -> Self {
        Self {
            bridge,
            events: Arc::downgrade(events),
            warned: AtomicBool::new(false),
        }
    }

    fn warn_unavailable(&self, error: AndroidSecretError) -> SecretError {
        if matches!(error, AndroidSecretError::Unavailable)
            && !self.warned.swap(true, Ordering::Relaxed)
        {
            if let Some(events) = self.events.upgrade() {
                rex_core::events::broadcast(
                    events.as_ref(),
                    "secrets://degraded",
                    serde_json::json!({
                        "code": "secrets.unavailable",
                        "memoryOnly": true,
                    }),
                );
            }
        }
        error.into()
    }
}

impl From<AndroidSecretError> for SecretError {
    fn from(error: AndroidSecretError) -> Self {
        match error {
            AndroidSecretError::Unavailable => Self::PlatformUnavailable,
            AndroidSecretError::Corrupt => Self::Corrupt,
        }
    }
}

const GCM_ENVELOPE_OVERHEAD: usize = 2 + 12 + 16;

fn valid_envelope(cipher: &[u8]) -> bool {
    cipher.starts_with(&[2, 12])
        && (GCM_ENVELOPE_OVERHEAD + 1..=GCM_ENVELOPE_OVERHEAD + MAX_SECRET_PAYLOAD_BYTES)
            .contains(&cipher.len())
}

impl PlatformSecretBackend for AndroidBackend {
    fn namespace(&self) -> &'static str {
        ANDROID_SECRET_PREFIX
    }

    // Core invokes all platform operations via spawn_blocking and with no store locks held.
    fn encrypt(&self, target: &str, plaintext: &[u8]) -> Result<Vec<u8>, SecretError> {
        if !self.bridge.is_available() {
            return Err(self.warn_unavailable(AndroidSecretError::Unavailable));
        }
        let cipher = self
            .bridge
            .encrypt(target.to_owned(), plaintext.to_vec())
            .map_err(|e| self.warn_unavailable(e))?;
        if !valid_envelope(&cipher) || cipher.len() != plaintext.len() + GCM_ENVELOPE_OVERHEAD {
            return Err(SecretError::Corrupt);
        }
        Ok(cipher)
    }

    fn decrypt(&self, target: &str, cipher: &[u8]) -> Result<Zeroizing<Vec<u8>>, SecretError> {
        if !valid_envelope(cipher) {
            return Err(SecretError::Corrupt);
        }
        if !self.bridge.is_available() {
            return Err(self.warn_unavailable(AndroidSecretError::Unavailable));
        }
        let plain = Zeroizing::new(
            self.bridge
                .decrypt(target.to_owned(), cipher.to_vec())
                .map_err(|e| self.warn_unavailable(e))?,
        );
        if plain.len() + GCM_ENVELOPE_OVERHEAD != cipher.len() {
            return Err(SecretError::Corrupt);
        }
        Ok(plain)
    }
}

pub(crate) struct QueuedEvents {
    send: mpsc::Sender<(&'static str, serde_json::Value)>,
}

impl QueuedEvents {
    pub fn new(listener: Box<dyn RexEventListener>, cancel: CancellationToken) -> Self {
        let listener: Arc<dyn RexEventListener> = Arc::from(listener);
        let (send, mut receive) = mpsc::channel::<(&'static str, serde_json::Value)>(64);
        tokio::spawn(async move {
            loop {
                tokio::select! {
                    biased;
                    _ = cancel.cancelled() => break,
                    next = receive.recv() => {
                        let Some((name, value)) = next else { break };
                        let listener = listener.clone();
                        let _ = tokio::task::spawn_blocking(move || {
                            listener.on_event(name.to_owned(), value.to_string());
                        }).await;
                    }
                }
            }
        });
        Self { send }
    }
}

impl EventSink for QueuedEvents {
    fn emit(&self, event: CoreEvent) {
        let item = match event {
            CoreEvent::Broadcast { name, payload } | CoreEvent::ToWindows { name, payload, .. } => {
                (name, payload)
            }
            CoreEvent::SettingChanged { record, source } => {
                let payload = SettingChangedEvent {
                    key: record.key,
                    value: record.value,
                    rev: record.rev,
                    source_window: source,
                };
                let Ok(value) = serde_json::to_value(payload) else {
                    return;
                };
                ("settings://changed", value)
            }
            CoreEvent::ProxyConfigChanged { .. } => return,
        };
        let _ = self.send.try_send(item);
    }
}
