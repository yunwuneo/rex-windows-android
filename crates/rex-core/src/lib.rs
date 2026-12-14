pub mod drivemby;
pub mod error;
pub mod events;
pub mod http_client;
pub mod observability;
pub mod redact;
pub mod request;
pub mod rexscript;
pub mod skip;
pub mod sources;
pub mod storage;
pub mod workspace;

pub fn default_update_channel() -> &'static str {
    match option_env!("REX_UPDATE_CHANNEL") {
        Some("stable") => "stable",
        _ => "beta",
    }
}
