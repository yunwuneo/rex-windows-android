//! Cancellation context used by hosts that can cancel a pending request.
use std::future::Future;
use tokio_util::sync::CancellationToken;

tokio::task_local! {
    static REQUEST: CancellationToken;
}

pub async fn scope<T>(token: CancellationToken, work: impl Future<Output = T>) -> T {
    REQUEST.scope(token, work).await
}

pub fn token() -> CancellationToken {
    REQUEST
        .try_with(CancellationToken::child_token)
        .unwrap_or_default()
}
