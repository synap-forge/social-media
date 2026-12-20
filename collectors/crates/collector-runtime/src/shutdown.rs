//! Graceful shutdown: SIGTERM or Ctrl-C asks every part of the program to stop; the main function then flushes the writer
//! and saves the cursor before it exits.

use std::sync::Arc;
use tokio::sync::watch;

/// The trigger side. Cheap to clone.
#[derive(Clone)]
pub struct Shutdown {
    tx: Arc<watch::Sender<bool>>,
}

/// The waiting side. Give a clone to every task that has a loop.
#[derive(Clone)]
pub struct ShutdownToken {
    rx: watch::Receiver<bool>,
}

impl Shutdown {
    pub fn new() -> (Shutdown, ShutdownToken) {
        let (tx, rx) = watch::channel(false);
        (Shutdown { tx: Arc::new(tx) }, ShutdownToken { rx })
    }

    /// Asks everyone to stop. Safe to call more than once.
    pub fn trigger(&self) {
        self.tx.send_replace(true);
    }

    /// Triggers on SIGTERM or Ctrl-C (SIGINT). Returns an error if the signal handlers cannot be installed.
    pub fn install_signal_handlers(&self) -> std::io::Result<()> {
        use tokio::signal::unix::{SignalKind, signal};
        let mut term = signal(SignalKind::terminate())?;
        let mut int = signal(SignalKind::interrupt())?;
        let shutdown = self.clone();
        tokio::spawn(async move {
            let which = tokio::select! {
                _ = term.recv() => "SIGTERM",
                _ = int.recv() => "SIGINT",
            };
            tracing::info!(signal = which, "shutdown requested");
            shutdown.trigger();
        });
        Ok(())
    }
}

impl ShutdownToken {
    pub fn is_shutdown(&self) -> bool {
        *self.rx.borrow()
    }

    /// Completes when shutdown was requested (immediately if it already was).
    pub async fn cancelled(&self) {
        let mut rx = self.rx.clone();
        // An error means the trigger side is gone, which also means: stop.
        let _ = rx.wait_for(|stop| *stop).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[tokio::test]
    async fn waiters_wake_up_when_triggered() {
        let (shutdown, token) = Shutdown::new();
        assert!(!token.is_shutdown());
        let waiter = tokio::spawn({
            let token = token.clone();
            async move { token.cancelled().await }
        });
        tokio::time::sleep(Duration::from_millis(20)).await;
        assert!(!waiter.is_finished());
        shutdown.trigger();
        tokio::time::timeout(Duration::from_secs(1), waiter)
            .await
            .unwrap()
            .unwrap();
        assert!(token.is_shutdown());
    }

    #[tokio::test]
    async fn a_late_waiter_returns_at_once_and_triggering_twice_is_fine() {
        let (shutdown, token) = Shutdown::new();
        shutdown.trigger();
        shutdown.trigger();
        tokio::time::timeout(Duration::from_millis(100), token.cancelled())
            .await
            .unwrap();
    }

    #[tokio::test]
    async fn dropping_the_trigger_also_releases_waiters() {
        let (shutdown, token) = Shutdown::new();
        drop(shutdown);
        tokio::time::timeout(Duration::from_millis(100), token.cancelled())
            .await
            .unwrap();
    }
}
