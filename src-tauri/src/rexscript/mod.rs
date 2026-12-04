//! RexScript v0.0.6 plugin runtime (Phase 3).
//!
//! Planned components per `docs/specs/02-rexscript-runtime.md`:
//! - Embedded `rquickjs` classic-script contexts per module
//! - Synchronous bridges (`Widget.callSync`, `Widget.storage`, `Widget.sharedCache`, `Widget.i18n`, `Widget.html.load` + Cheerio)
//! - Async bridges (`Widget.http.*` with Cookie Jar / GB18030 / zlib, `Widget.tmdb.get`)
//! - Official module compatibility suite (`rex-tmdb`, `bangumi`, `danmu`, `nlsearch`)
