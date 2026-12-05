use super::db::{map_sqlite_err, Db};
use crate::error::{now_unix_ms, AppResult};
use rusqlite::{params, OptionalExtension};

#[derive(Debug, Clone, Default)]
pub struct TrackSignature {
    pub lang: Option<String>,
    pub title: Option<String>,
}

impl TrackSignature {
    pub fn off() -> Self {
        Self {
            lang: Some(String::new()),
            title: Some(String::new()),
        }
    }

    pub fn is_off(&self) -> bool {
        self.lang.as_deref() == Some("") && self.title.as_deref() == Some("")
    }
}

#[derive(Debug, Clone, Default)]
pub struct TrackSelectionPatch {
    pub audio: Option<TrackSignature>,
    pub primary: Option<TrackSignature>,
    pub secondary: Option<TrackSignature>,
    pub audio_delay_ms: Option<i64>,
    pub subtitle_delay_ms: Option<i64>,
}

#[derive(Debug, Clone)]
pub struct TrackSelectionKey {
    pub catalog_id: String,
    pub item_id: String,
    pub media_source_id: String,
}

impl Db {
    pub async fn get_track_selection(
        &self,
        key: TrackSelectionKey,
    ) -> AppResult<Option<TrackSelectionPatch>> {
        self.read(move |conn| read_track_selection(conn, &key))
            .await
    }

    pub async fn patch_track_selection(
        &self,
        key: TrackSelectionKey,
        patch: TrackSelectionPatch,
    ) -> AppResult<()> {
        self.write(move |tx| {
            let prior = read_track_selection(tx, &key)?.unwrap_or_default();
            let audio = patch.audio.or(prior.audio).unwrap_or_default();
            let primary = patch.primary.or(prior.primary).unwrap_or_default();
            let secondary = patch.secondary.or(prior.secondary).unwrap_or_default();
            tx.execute(
                "INSERT INTO track_selections (
                    catalog_id, item_id, media_source_id, audio_lang, audio_title, subtitle_lang, subtitle_title,
                    secondary_subtitle_lang, secondary_subtitle_title, audio_delay_ms, subtitle_delay_ms, updated_at
                 ) VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12)
                 ON CONFLICT(catalog_id, item_id, media_source_id) DO UPDATE SET
                    audio_lang = excluded.audio_lang, audio_title = excluded.audio_title,
                    subtitle_lang = excluded.subtitle_lang, subtitle_title = excluded.subtitle_title,
                    secondary_subtitle_lang = excluded.secondary_subtitle_lang,
                    secondary_subtitle_title = excluded.secondary_subtitle_title,
                    audio_delay_ms = excluded.audio_delay_ms, subtitle_delay_ms = excluded.subtitle_delay_ms,
                    updated_at = excluded.updated_at",
                params![key.catalog_id, key.item_id, key.media_source_id, audio.lang, audio.title,
                    primary.lang, primary.title, secondary.lang, secondary.title,
                    patch.audio_delay_ms.or(prior.audio_delay_ms).unwrap_or_default(),
                    patch.subtitle_delay_ms.or(prior.subtitle_delay_ms).unwrap_or_default(), now_unix_ms()],
            ).map_err(map_sqlite_err)?;
            Ok(())
        }).await
    }
}

fn read_track_selection(
    conn: &rusqlite::Connection,
    key: &TrackSelectionKey,
) -> AppResult<Option<TrackSelectionPatch>> {
    conn.query_row(
        "SELECT audio_lang, audio_title, subtitle_lang, subtitle_title,
                secondary_subtitle_lang, secondary_subtitle_title, audio_delay_ms, subtitle_delay_ms
         FROM track_selections WHERE catalog_id = ?1 AND item_id = ?2
         ORDER BY (media_source_id = ?3) DESC, updated_at DESC, media_source_id LIMIT 1",
        params![key.catalog_id, key.item_id, key.media_source_id],
        |row| {
            let signature = |lang_index, title_index| -> rusqlite::Result<Option<TrackSignature>> {
                let lang: Option<String> = row.get(lang_index)?;
                let title: Option<String> = row.get(title_index)?;
                Ok((lang.is_some() || title.is_some()).then_some(TrackSignature { lang, title }))
            };
            Ok(TrackSelectionPatch {
                audio: signature(0, 1)?,
                primary: signature(2, 3)?,
                secondary: signature(4, 5)?,
                audio_delay_ms: Some(row.get(6)?),
                subtitle_delay_ms: Some(row.get(7)?),
            })
        },
    )
    .optional()
    .map_err(map_sqlite_err)
}
