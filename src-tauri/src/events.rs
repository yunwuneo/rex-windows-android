use rex_core::events::{CoreEvent, EventSink};
use tauri::{AppHandle, Emitter, Manager};

pub(crate) struct TauriEventSink(AppHandle);

impl TauriEventSink {
    pub(crate) fn new(app: AppHandle) -> Self {
        Self(app)
    }
}

impl EventSink for TauriEventSink {
    fn emit(&self, event: CoreEvent) {
        match event {
            CoreEvent::Broadcast { name, payload } => {
                let _ = self.0.emit(name, payload);
            }
            CoreEvent::ToWindows {
                windows,
                name,
                payload,
            } => {
                for window in windows {
                    let _ = self.0.emit_to(*window, name, payload.clone());
                }
            }
            CoreEvent::SettingChanged { record, source } => {
                crate::storage::emit_setting_changed(&self.0, &record, &source);
            }
            CoreEvent::ProxyConfigChanged {
                catalog_ids,
                external_changed,
            } => {
                if let Some(registry) = self.0.try_state::<crate::drivemby::DrivembyRegistry>() {
                    registry.invalidate_proxy_sessions(catalog_ids.as_ref());
                }
                if external_changed {
                    if let Some(hub) =
                        self.0.try_state::<crate::rexscript::manager::ScriptEngineHub>()
                    {
                        hub.net().invalidate_external_proxy();
                    }
                }
            }
        }
    }
}
