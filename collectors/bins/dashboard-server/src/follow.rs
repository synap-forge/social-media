//! Keeps the view current: load a table, follow its changes, and load it again after any failure.

use crate::view::{Change, Row, TableKind, View};
use collector_runtime::{ShutdownToken, Stats};
use std::future::Future;
use std::sync::{Arc, RwLock};
use std::time::Duration;

pub type FeedError = Box<dyn std::error::Error + Send + Sync>;

/// Where rows come from. Fluss in production, a script in the tests.
pub trait Feed: Send + Sync + 'static {
    type Changes: Changes;

    /// The current rows of a table and the changes that follow them.
    fn open(
        &self,
        kind: TableKind,
    ) -> impl Future<Output = Result<(Vec<Row>, Self::Changes), FeedError>> + Send;
}

pub trait Changes: Send {
    /// The next changes; an empty list after a quiet moment. An error means the table has to be loaded again.
    fn next(&mut self) -> impl Future<Output = Result<Vec<Change>, FeedError>> + Send;
}

pub type Shared = Arc<RwLock<View>>;

const FIRST_RETRY: Duration = Duration::from_secs(1);
const LAST_RETRY: Duration = Duration::from_secs(30);

pub fn now_ms() -> i64 {
    event_model::Timestamp::now().as_millis()
}

pub async fn follow<F: Feed>(
    feed: Arc<F>,
    kind: TableKind,
    view: Shared,
    stats: Arc<Stats>,
    shutdown: ShutdownToken,
) {
    let run = async {
        let mut retry = FIRST_RETRY;
        loop {
            match feed.open(kind).await {
                Ok((rows, mut changes)) => {
                    tracing::info!(table = kind.table(), rows = rows.len(), "table loaded");
                    let ready = {
                        let mut view = view.write().unwrap();
                        view.replace(kind, rows, now_ms());
                        view.ready()
                    };
                    if ready {
                        stats.set_ready();
                    }
                    retry = FIRST_RETRY;
                    let error = loop {
                        match changes.next().await {
                            Ok(found) => {
                                stats.read(found.len() as u64);
                                stats.success();
                                view.write().unwrap().apply(found, now_ms());
                            }
                            Err(e) => break e,
                        }
                    };
                    view.write().unwrap().mark_stale(kind);
                    tracing::warn!(table = kind.table(), %error, "lost the table, loading it again");
                }
                Err(error) => {
                    tracing::warn!(table = kind.table(), %error, "cannot load the table");
                }
            }
            tokio::time::sleep(retry).await;
            retry = (retry * 2).min(LAST_RETRY);
        }
    };
    tokio::select! {
        () = run => {}
        () = shutdown.cancelled() => {}
    }
}
