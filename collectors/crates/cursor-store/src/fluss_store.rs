//! The cursor in the Fluss primary-key table `cursors` (`schemas/fluss/pk/cursors.sql`): it survives a pod being
//! moved, unlike a file on a disk that is not mounted.
//!
//! Columns: `source STRING` (key), `cursor_value BIGINT`, `updated_at TIMESTAMP_LTZ(3)`.

use crate::{Cursor, CursorStore, StoreError, check_source};
use event_model::Timestamp;
use fluss::client::{FlussConnection, UpsertWriter};
use fluss::config::Config;
use fluss::metadata::TablePath;
use fluss::row::{DataGetters, Datum, GenericRow, TimestampLtz};
use std::time::Duration;
use tokio::sync::Mutex;

struct Connected {
    // Keeps the connection alive for the writer and the lookuper.
    _connection: FlussConnection,
    writer: UpsertWriter,
    lookuper: fluss::client::Lookuper,
}

/// Reads and writes cursors in the `cursors` table of one database. Connects on first use and again after an error.
pub struct FlussStore {
    bootstrap_servers: String,
    database: String,
    timeout: Duration,
    state: Mutex<Option<Connected>>,
}

impl FlussStore {
    pub fn new(bootstrap_servers: impl Into<String>, database: impl Into<String>) -> Self {
        Self {
            bootstrap_servers: bootstrap_servers.into(),
            database: database.into(),
            timeout: Duration::from_secs(15),
            state: Mutex::new(None),
        }
    }

    async fn connect(&self) -> Result<Connected, StoreError> {
        let io = |what: &str, e: &dyn std::fmt::Display| StoreError::Io(format!("{what}: {e}"));
        let config = Config {
            bootstrap_servers: self.bootstrap_servers.clone(),
            ..Default::default()
        };
        let connection = tokio::time::timeout(self.timeout, FlussConnection::new(config))
            .await
            .map_err(|_| StoreError::Io("connecting to Fluss timed out".into()))?
            .map_err(|e| io("connecting to Fluss", &e))?;
        let table = connection
            .get_table(&TablePath::new(self.database.as_str(), "cursors"))
            .await
            .map_err(|e| io("table cursors", &e))?;
        let writer = table
            .new_upsert()
            .and_then(|u| u.create_writer())
            .map_err(|e| io("upsert writer", &e))?;
        let lookuper = table
            .new_lookup()
            .and_then(|l| l.create_lookuper())
            .map_err(|e| io("lookup", &e))?;
        drop(table);
        Ok(Connected {
            _connection: connection,
            writer,
            lookuper,
        })
    }
}

impl CursorStore for FlussStore {
    async fn load(&self, source: &str) -> Result<Option<Cursor>, StoreError> {
        check_source(source)?;
        let mut guard = self.state.lock().await;
        if guard.is_none() {
            *guard = Some(self.connect().await?);
        }
        let Some(state) = guard.as_mut() else {
            return Err(StoreError::Io("not connected".into()));
        };
        let mut key = GenericRow::new(3);
        key.set_field(0, Datum::from(source.to_string()));
        let result = tokio::time::timeout(self.timeout, state.lookuper.lookup(&key)).await;
        let found = match result {
            Ok(Ok(found)) => found,
            Ok(Err(e)) => {
                *guard = None;
                return Err(StoreError::Io(format!("lookup: {e}")));
            }
            Err(_) => {
                *guard = None;
                return Err(StoreError::Io("lookup timed out".into()));
            }
        };
        let row = found
            .get_single_row()
            .map_err(|e| StoreError::Corrupt(e.to_string()))?;
        let Some(row) = row else { return Ok(None) };
        let value = row
            .get_long(1)
            .map_err(|e| StoreError::Corrupt(e.to_string()))?;
        let at = row
            .get_timestamp_ltz(2, 3)
            .map_err(|e| StoreError::Corrupt(e.to_string()))?;
        Ok(Some(Cursor {
            value,
            updated_at: Timestamp::from_millis(at.get_epoch_millisecond()),
        }))
    }

    async fn save(&self, source: &str, cursor: Cursor) -> Result<(), StoreError> {
        check_source(source)?;
        let mut guard = self.state.lock().await;
        if guard.is_none() {
            *guard = Some(self.connect().await?);
        }
        let Some(state) = guard.as_mut() else {
            return Err(StoreError::Io("not connected".into()));
        };
        let mut row = GenericRow::new(3);
        row.set_field(0, Datum::from(source.to_string()));
        row.set_field(1, Datum::Int64(cursor.value));
        row.set_field(
            2,
            Datum::TimestampLtz(TimestampLtz::new(cursor.updated_at.as_millis())),
        );
        let written = async {
            state.writer.upsert(&row).map_err(|e| e.to_string())?;
            state.writer.flush().await.map_err(|e| e.to_string())
        };
        match tokio::time::timeout(self.timeout, written).await {
            Ok(Ok(())) => Ok(()),
            Ok(Err(e)) => {
                *guard = None;
                Err(StoreError::Io(format!("save: {e}")))
            }
            Err(_) => {
                *guard = None;
                Err(StoreError::Io("save timed out".into()))
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn bad_source_names_are_refused_before_any_connection() {
        let store = FlussStore::new("127.0.0.1:1", "social");
        assert!(matches!(
            store.load("Bad Name").await,
            Err(StoreError::BadSource(_))
        ));
        assert!(matches!(
            store
                .save(
                    "",
                    Cursor {
                        value: 1,
                        updated_at: Timestamp::from_millis(0)
                    }
                )
                .await,
            Err(StoreError::BadSource(_))
        ));
    }

    #[tokio::test]
    async fn an_unreachable_fluss_is_an_error_not_a_hang_or_a_panic() {
        let mut store = FlussStore::new("127.0.0.1:1", "social");
        store.timeout = Duration::from_secs(3);
        let started = std::time::Instant::now();
        assert!(matches!(
            store.load("jetstream").await,
            Err(StoreError::Io(_))
        ));
        assert!(started.elapsed() < Duration::from_secs(30));
    }
}
