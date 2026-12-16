//! Platform boundary for core notifications.

use serde::Serialize;
use serde_json::Value;

#[derive(Debug, Clone)]
pub enum CoreEvent {
    Broadcast {
        name: &'static str,
        payload: Value,
    },
    ToWindows {
        windows: &'static [&'static str],
        name: &'static str,
        payload: Value,
    },
    ProxyConfigChanged {
        catalog_ids: Option<std::collections::HashSet<String>>,
        external_changed: bool,
    },
    SettingChanged {
        record: crate::storage::db::SettingRecord,
        source: String,
    },
}

pub trait EventSink: Send + Sync {
    fn emit(&self, event: CoreEvent);
}

#[derive(Debug, Default)]
pub struct NoopEventSink;

impl EventSink for NoopEventSink {
    fn emit(&self, _: CoreEvent) {}
}

pub fn broadcast(sink: &dyn EventSink, name: &'static str, payload: impl Serialize) {
    if let Ok(payload) = serde_json::to_value(payload) {
        sink.emit(CoreEvent::Broadcast { name, payload });
    }
}

pub fn emit_to(
    sink: &dyn EventSink,
    windows: &'static [&'static str],
    name: &'static str,
    payload: impl Serialize,
) {
    if let Ok(payload) = serde_json::to_value(payload) {
        sink.emit(CoreEvent::ToWindows {
            windows,
            name,
            payload,
        });
    }
}
