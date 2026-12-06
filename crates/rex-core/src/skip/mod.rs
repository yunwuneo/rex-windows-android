//! Skip segment parsing, priority resolution, and manual record storage.

pub mod providers;

use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::{now_unix_ms, AppError, AppResult, Ticks};
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ChapterInfo {
    pub id: String,
    pub title: String,
    pub start: f64,
    pub end: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SegmentInfo {
    pub id: String,
    pub kind: String,
    pub start: f64,
    pub end: f64,
    pub source: String,
}
use crate::storage::db::{map_sqlite_err, Db};

pub const PROVIDERS: &[&str] = &["manual", "emby", "theintrodb", "introdb", "publicmetadb"];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipKind {
    Intro,
    Credits,
    Recap,
    Preview,
    Clips,
    Custom,
}

impl SkipKind {
    fn parse(value: &str) -> Option<Self> {
        match value.to_ascii_lowercase().as_str() {
            "intro" | "opening" | "op" => Some(Self::Intro),
            "credits" | "outro" | "ending" | "ed" => Some(Self::Credits),
            "recap" => Some(Self::Recap),
            "preview" => Some(Self::Preview),
            "clips" | "commercial" => Some(Self::Clips),
            "custom" => Some(Self::Custom),
            _ => None,
        }
    }

    fn as_str(self) -> &'static str {
        match self {
            Self::Intro => "intro",
            Self::Credits => "credits",
            Self::Recap => "recap",
            Self::Preview => "preview",
            Self::Clips => "clips",
            Self::Custom => "custom",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SkipAnchor {
    Absolute,
    FromEnd,
}

impl SkipAnchor {
    fn as_str(self) -> &'static str {
        match self {
            Self::Absolute => "absolute",
            Self::FromEnd => "fromEnd",
        }
    }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkipScope {
    Episode,
    Season,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ManualSkipSegmentDto {
    pub id: String,
    pub kind: SkipKind,
    pub anchor: SkipAnchor,
    pub start_sec: f64,
    pub end_sec: f64,
    pub scope: SkipScope,
    pub title: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SkipSessionStateDto {
    pub segments: Vec<SegmentInfo>,
    pub manual_records: Vec<ManualSkipSegmentDto>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CandidateSegment {
    pub id: String,
    pub kind: SkipKind,
    pub anchor: SkipAnchor,
    pub start: f64,
    pub end: f64,
    pub source: String,
}

pub fn resolve_interval(
    start: f64,
    end: f64,
    duration: f64,
    anchor: SkipAnchor,
) -> Option<(f64, f64)> {
    if !start.is_finite()
        || !end.is_finite()
        || !duration.is_finite()
        || start < 0.0
        || start >= end
        || end > duration
    {
        return None;
    }
    Some(match anchor {
        SkipAnchor::Absolute => (start, end),
        SkipAnchor::FromEnd => (duration - end, duration - start),
    })
}

pub fn merge_segments(
    candidates: &[CandidateSegment],
    order: &[String],
    duration: f64,
) -> Vec<SegmentInfo> {
    let mut merged: Vec<SegmentInfo> = Vec::new();
    for provider in order {
        for segment in candidates
            .iter()
            .filter(|candidate| candidate.source == *provider)
        {
            let Some((start, end)) =
                resolve_interval(segment.start, segment.end, duration, segment.anchor)
            else {
                continue;
            };
            if end - start < 2.0 || provider != "manual" && end - start > 0.55 * duration {
                continue;
            }
            let kind = segment.kind.as_str();
            if !merged.iter().any(|previous| {
                previous.kind == kind && start < previous.end && previous.start < end
            }) {
                merged.push(SegmentInfo {
                    id: segment.id.clone(),
                    kind: kind.into(),
                    start,
                    end,
                    source: provider.clone(),
                });
            }
        }
    }
    merged.sort_by(|a, b| a.start.total_cmp(&b.start).then_with(|| a.id.cmp(&b.id)));
    merged
}

#[derive(Debug, Clone)]
pub struct ManualKey {
    pub catalog_id: Option<String>,
    pub media_key: String,
    pub season: Option<i32>,
    pub episode: Option<i32>,
}

#[derive(Debug, Clone)]
pub struct ManualScope {
    pub episode_key: ManualKey,
    pub season_key: Option<ManualKey>,
    pub legacy_key: Option<ManualKey>,
}

pub struct ManualChange {
    pub id: Option<String>,
    pub kind: SkipKind,
    pub anchor: SkipAnchor,
    pub start: f64,
    pub end: f64,
    pub title: Option<String>,
}

const OWNERSHIP: &str = "catalog_id IS ?1 AND media_key = ?2 AND season IS ?3 AND episode IS ?4";

impl Db {
    pub async fn list_manual_segments(
        &self,
        scope: ManualScope,
    ) -> AppResult<Vec<ManualSkipSegmentDto>> {
        self.read(move |conn| {
            let mut stmt = conn
                .prepare(&format!(
                    "SELECT id, kind, anchor, start_ticks, end_ticks, title FROM skip_segments
                 WHERE {OWNERSHIP} ORDER BY start_ticks, id",
                ))
                .map_err(map_sqlite_err)?;
            let mut result = Vec::new();
            for (key, scope) in [
                (Some(scope.episode_key), SkipScope::Episode),
                (scope.legacy_key, SkipScope::Episode),
                (scope.season_key, SkipScope::Season),
            ] {
                let Some(key) = key else { continue };
                let rows = stmt
                    .query_map(
                        params![key.catalog_id, key.media_key, key.season, key.episode],
                        |row| {
                            let kind: String = row.get(1)?;
                            let anchor: String = row.get(2)?;
                            Ok(ManualSkipSegmentDto {
                                id: row.get(0)?,
                                kind: SkipKind::parse(&kind).unwrap_or(SkipKind::Custom),
                                anchor: if anchor == "fromEnd" {
                                    SkipAnchor::FromEnd
                                } else {
                                    SkipAnchor::Absolute
                                },
                                start_sec: Ticks(row.get(3)?).as_secs_f64(),
                                end_sec: Ticks(row.get(4)?).as_secs_f64(),
                                scope,
                                title: row.get(5)?,
                            })
                        },
                    )
                    .map_err(map_sqlite_err)?;
                for row in rows {
                    result.push(row.map_err(map_sqlite_err)?);
                }
            }
            Ok(result)
        })
        .await
    }

    pub async fn upsert_manual_segment(
        &self,
        scope: ManualScope,
        key: ManualKey,
        change: ManualChange,
    ) -> AppResult<()> {
        self.write(move |tx| {
            let is_update = change.id.is_some();
            let id = change.id.unwrap_or_else(|| uuid::Uuid::new_v4().to_string());
            let owner = if is_update { Some(require_manual_owner(tx, &scope, &id)?) } else { None };
            let same_owner = owner.is_some_and(|owner| same_key(owner, &key));
            let count = tx.query_row("SELECT COUNT(*) FROM skip_segments WHERE catalog_id IS ?1 AND media_key = ?2",
                params![key.catalog_id, key.media_key], |row| row.get::<_, i64>(0))
                .map_err(map_sqlite_err)?;
            if count >= 32 && !same_owner {
                return Err(AppError::non_retryable("skip.limitExceeded", "This media key already has 32 skip segments"));
            }
            tx.execute(
                "INSERT INTO skip_segments (id, catalog_id, media_key, season, episode, kind, anchor,
                    start_ticks, end_ticks, title, created_at, modified_at)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?11)
                 ON CONFLICT(id) DO UPDATE SET catalog_id = excluded.catalog_id,
                    media_key = excluded.media_key, season = excluded.season, episode = excluded.episode,
                    kind = excluded.kind, anchor = excluded.anchor, start_ticks = excluded.start_ticks,
                    end_ticks = excluded.end_ticks, title = excluded.title, modified_at = excluded.modified_at",
                params![id, key.catalog_id, key.media_key, key.season, key.episode, change.kind.as_str(),
                    change.anchor.as_str(), Ticks::from_secs_f64(change.start).raw(),
                    Ticks::from_secs_f64(change.end).raw(), change.title, now_unix_ms()],
            ).map_err(map_sqlite_err)?;
            Ok(())
        }).await
    }

    pub async fn delete_manual_segment(&self, scope: ManualScope, id: String) -> AppResult<()> {
        self.write(move |tx| {
            require_manual_owner(tx, &scope, &id)?;
            tx.execute("DELETE FROM skip_segments WHERE id = ?1", [id])
                .map_err(map_sqlite_err)?;
            Ok(())
        })
        .await
    }
}

fn same_key(a: &ManualKey, b: &ManualKey) -> bool {
    a.catalog_id == b.catalog_id
        && a.media_key == b.media_key
        && a.season == b.season
        && a.episode == b.episode
}

fn require_manual_owner<'a>(
    tx: &rusqlite::Transaction<'_>,
    scope: &'a ManualScope,
    id: &str,
) -> AppResult<&'a ManualKey> {
    let owner = tx
        .query_row(
            "SELECT catalog_id, media_key, season, episode FROM skip_segments WHERE id = ?1",
            [id],
            |row| {
                Ok(ManualKey {
                    catalog_id: row.get(0)?,
                    media_key: row.get(1)?,
                    season: row.get(2)?,
                    episode: row.get(3)?,
                })
            },
        )
        .optional()
        .map_err(map_sqlite_err)?
        .ok_or_else(|| {
            AppError::non_retryable("skip.notFound", "The manual segment was not found")
        })?;
    [
        Some(&scope.episode_key),
        scope.legacy_key.as_ref(),
        scope.season_key.as_ref(),
    ]
    .into_iter()
    .flatten()
    .find(|key| same_key(key, &owner))
    .ok_or_else(|| {
        AppError::non_retryable(
            "auth.forbiddenTarget",
            "The segment belongs to a different media item",
        )
    })
}

impl From<&ManualSkipSegmentDto> for CandidateSegment {
    fn from(record: &ManualSkipSegmentDto) -> Self {
        Self {
            id: record.id.clone(),
            kind: record.kind,
            anchor: record.anchor,
            start: record.start_sec,
            end: record.end_sec,
            source: "manual".into(),
        }
    }
}

fn segment(provider: &str, kind: SkipKind, start: f64, end: f64) -> CandidateSegment {
    CandidateSegment {
        id: format!(
            "{provider}-{}-{}-{}",
            kind.as_str(),
            Ticks::from_secs_f64(start).raw(),
            Ticks::from_secs_f64(end).raw()
        ),
        kind,
        anchor: SkipAnchor::Absolute,
        start,
        end,
        source: provider.into(),
    }
}

pub fn from_chapters(
    chapters: &[(ChapterInfo, Option<String>)],
    duration: f64,
) -> Vec<CandidateSegment> {
    let mut results = Vec::new();
    for (index, (chapter, marker)) in chapters.iter().enumerate() {
        let following = chapters
            .get(index + 1)
            .map(|(c, _)| c.start)
            .or(chapter.end)
            .unwrap_or(duration);
        let title = chapter.title.trim().to_lowercase();
        let keyword = title
            .split(|ch: char| !ch.is_alphanumeric())
            .next()
            .unwrap_or_default();
        let kind = match marker.as_deref() {
            Some("IntroEnd") => continue,
            Some("IntroStart") => Some(SkipKind::Intro),
            Some("CreditsStart") => Some(SkipKind::Credits),
            _ if title.contains("\u{7247}\u{5934}") => Some(SkipKind::Intro),
            _ if title.contains("\u{7247}\u{5c3e}") => Some(SkipKind::Credits),
            _ if title.contains("\u{524d}\u{60c5}\u{56de}\u{987e}") => Some(SkipKind::Recap),
            _ if title.contains("\u{9884}\u{544a}") => Some(SkipKind::Preview),
            _ => SkipKind::parse(keyword).filter(|kind| *kind != SkipKind::Custom),
        };
        let Some(kind) = kind else { continue };
        let end = match marker.as_deref() {
            Some("IntroStart") => chapters[index + 1..]
                .iter()
                .find(|(_, marker)| marker.as_deref() == Some("IntroEnd"))
                .map_or(following, |(chapter, _)| chapter.start),
            Some("CreditsStart") => duration,
            _ => following,
        };
        results.push(segment("emby", kind, chapter.start, end));
    }
    results
}

pub fn parse_provider_payload(provider: &str, body: &[u8]) -> AppResult<Vec<CandidateSegment>> {
    let value: Value = serde_json::from_slice(body).map_err(|_| {
        AppError::non_retryable("skip.invalidResponse", "Invalid skip provider response")
    })?;
    let mut results = Vec::new();
    parse_provider_node(provider, &value, None, &mut results, 0);
    Ok(results)
}

fn parse_provider_node(
    provider: &str,
    value: &Value,
    kind: Option<SkipKind>,
    output: &mut Vec<CandidateSegment>,
    depth: u8,
) {
    if depth > 8 || output.len() >= 256 {
        return;
    }
    if let Some(values) = value.as_array() {
        if let Some(((start, end), kind)) = values
            .first()
            .and_then(Value::as_f64)
            .zip(values.get(1).and_then(Value::as_f64))
            .zip(kind)
        {
            output.push(segment(provider, kind, start, end));
        } else {
            for value in values {
                parse_provider_node(provider, value, kind, output, depth + 1);
            }
        }
        return;
    }
    let Some(object) = value.as_object() else {
        return;
    };
    let kind = ["Type", "type", "kind", "segmentType", "segment_type"]
        .iter()
        .find_map(|key| {
            object
                .get(*key)
                .and_then(Value::as_str)
                .and_then(SkipKind::parse)
        })
        .or(kind);
    let get = |keys: &[&str]| {
        keys.iter().find_map(|key| {
            object
                .get(*key)
                .and_then(|value| value.as_f64().or_else(|| value.as_str()?.parse().ok()))
        })
    };
    let bounds = get(&[
        "StartTicks",
        "StartPositionTicks",
        "startTicks",
        "start_ticks",
    ])
    .zip(get(&[
        "EndTicks",
        "EndPositionTicks",
        "endTicks",
        "end_ticks",
    ]))
    .map(|(start, end)| (start / 1e7, end / 1e7))
    .or_else(|| {
        get(&["start_ms", "startMs"])
            .zip(get(&["end_ms", "endMs"]))
            .map(|(a, b)| (a / 1000.0, b / 1000.0))
    })
    .or_else(|| {
        get(&[
            "start",
            "startTime",
            "startTimeSec",
            "start_time",
            "start_sec",
            "startSec",
            "Start",
        ])
        .zip(get(&[
            "end",
            "endTime",
            "endTimeSec",
            "end_time",
            "end_sec",
            "endSec",
            "End",
        ]))
    });
    if let Some(((start, end), kind)) = bounds.zip(kind) {
        if start.is_finite() && end.is_finite() && start >= 0.0 && end > start {
            output.push(segment(provider, kind, start, end));
        }
        return;
    }
    for (key, node) in object {
        let nested_kind = SkipKind::parse(key);
        if nested_kind.is_some()
            || matches!(
                key.as_str(),
                "Items"
                    | "items"
                    | "Segments"
                    | "segments"
                    | "data"
                    | "timestamps"
                    | "skips"
                    | "results"
            )
        {
            parse_provider_node(provider, node, nested_kind.or(kind), output, depth + 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_end_offsets_and_boundaries() {
        assert_eq!(
            resolve_interval(0.0, 90.0, 100.0, SkipAnchor::FromEnd),
            Some((10.0, 100.0))
        );
        assert_eq!(
            resolve_interval(3.0, 100.0, 100.0, SkipAnchor::FromEnd),
            Some((0.0, 97.0))
        );
        for (start, end) in [(0.0, 101.0), (2.0, 2.0), (-1.0, 5.0), (f64::NAN, 5.0)] {
            assert_eq!(
                resolve_interval(start, end, 100.0, SkipAnchor::FromEnd),
                None
            );
        }
    }

    #[test]
    fn source_priority_overlap_and_invalid_length() {
        let input = [
            segment("manual", SkipKind::Intro, 10.0, 25.0),
            segment("emby", SkipKind::Intro, 5.0, 20.0),
            segment("theintrodb", SkipKind::Recap, 5.0, 20.0),
            segment("introdb", SkipKind::Credits, 10.0, 97.0),
            segment("publicmetadb", SkipKind::Preview, 31.0, 32.0),
            segment("publicmetadb", SkipKind::Preview, 35.0, 40.0),
        ];
        let order = PROVIDERS
            .iter()
            .map(|source| source.to_string())
            .collect::<Vec<_>>();
        let merged = merge_segments(&input, &order, 100.0);
        assert_eq!(
            merged.iter().map(|s| s.source.as_str()).collect::<Vec<_>>(),
            ["theintrodb", "manual", "publicmetadb"]
        );
        assert_eq!(
            merge_segments(&input, &["emby".into(), "manual".into()], 100.0)[0].source,
            "emby"
        );
    }

    #[test]
    fn emby_and_external_payloads_normalize_units() {
        let emby = br#"{"Items":[{"Type":"Outro","StartTicks":100000000,"EndTicks":200000000}]}"#;
        let segments = parse_provider_payload("emby", emby).unwrap();
        assert_eq!(
            (segments[0].kind, segments[0].start, segments[0].end),
            (SkipKind::Credits, 10.0, 20.0)
        );
        let introdb = br#"{"data":{"intro":[2,10],"recap":{"start_ms":2000,"end_ms":7000},"custom":{"start":5,"end":2}}}"#;
        assert_eq!(parse_provider_payload("introdb", introdb).unwrap().len(), 2);
    }
}
