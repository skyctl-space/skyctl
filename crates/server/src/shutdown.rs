//! Waiting for the signal that stops the server: Ctrl-C (SIGINT) and SIGTERM, which is what `systemctl stop`, `systemctl restart` and
//! `apt` send. Both end the same way, so the engine's `shutdown()` runs (camera controls put back, the cooler record kept, the RAM buffer
//! flushed to disk, the mount stopped and detached).

/// Resolves when the process is asked to stop (SIGINT or SIGTERM; on a system without Unix signals, Ctrl-C only).
pub async fn signal() {
    #[cfg(unix)]
    {
        use tokio::signal::unix::{signal, SignalKind};
        match (signal(SignalKind::terminate()), signal(SignalKind::interrupt())) {
            (Ok(mut term), Ok(mut int)) => {
                tokio::select! {
                    _ = term.recv() => log::info!("SIGTERM received"),
                    _ = int.recv() => log::info!("SIGINT received"),
                }
                return;
            }
            (Err(e), _) | (_, Err(e)) => log::warn!("cannot listen for SIGTERM: {e}; Ctrl-C only"),
        }
    }
    let _ = tokio::signal::ctrl_c().await;
}

/// Runs `wait` (the signal in production, any future in a test), then logs that the server is shutting down.
pub async fn wait_then_log(wait: impl std::future::Future<Output = ()>) {
    wait.await;
    log::info!("shutting down");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn the_shutdown_waits_for_its_future_and_then_returns() {
        let (tx, rx) = tokio::sync::oneshot::channel::<()>();
        let mut done = Box::pin(wait_then_log(async { let _ = rx.await; }));
        // nothing happens before the signal
        assert!(futures_poll_once(&mut done).await.is_none());
        tx.send(()).unwrap();
        done.await;
    }

    async fn futures_poll_once<F: std::future::Future<Output = ()> + Unpin>(f: &mut F) -> Option<()> {
        futures_util::poll!(f).is_ready().then_some(())
    }
}
