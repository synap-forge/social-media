use crate::record::{Record, Table};
use event_model::Timestamp;
use fluss::client::{AppendWriter, FlussConnection, UpsertWriter};
use fluss::config::Config as FlussConfig;
use fluss::metadata::TablePath;
use fluss::row::GenericRow;
use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// A batch could not be written. The writer retries it.
#[derive(Debug, Clone)]
pub struct SinkError(pub String);

impl fmt::Display for SinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for SinkError {}

/// Where batches go. The real one is [`FlussSink`]; [`FakeSink`] is for tests.
///
/// `write` must be safe to call again with the same batch after an error, and a sink that lost its connection
/// reconnects on the next call.
pub trait Sink: Send + 'static {
    fn write(&mut self, batch: &[Record]) -> impl Future<Output = Result<(), SinkError>> + Send;
}

enum TableWriter {
    Append(AppendWriter),
    Upsert(UpsertWriter),
}

struct Connected {
    // Also keeps the connection alive for the writers.
    connection: FlussConnection,
    writers: HashMap<Table, TableWriter>,
}

/// Writes to the Fluss tables of one database through `fluss-rs`.
pub struct FlussSink {
    bootstrap_servers: String,
    database: String,
    connect_timeout: Duration,
    flush_timeout: Duration,
    state: Option<Connected>,
}

impl FlussSink {
    pub fn new(bootstrap_servers: impl Into<String>, database: impl Into<String>) -> Self {
        Self {
            bootstrap_servers: bootstrap_servers.into(),
            database: database.into(),
            connect_timeout: Duration::from_secs(10),
            flush_timeout: Duration::from_secs(30),
            state: None,
        }
    }

    async fn connect(&self) -> Result<Connected, SinkError> {
        let err = |what: &str, e: &dyn fmt::Display| SinkError(format!("{what}: {e}"));
        let config = FlussConfig {
            bootstrap_servers: self.bootstrap_servers.clone(),
            ..Default::default()
        };
        let connection = tokio::time::timeout(self.connect_timeout, FlussConnection::new(config))
            .await
            .map_err(|_| SinkError("connecting to Fluss timed out".into()))?
            .map_err(|e| err("connecting to Fluss", &e))?;
        Ok(Connected {
            connection,
            writers: HashMap::new(),
        })
    }

    /// Opens the writer of a table on its first use, so a database without a table only matters to those who write it.
    async fn open(&self, state: &mut Connected, table: Table) -> Result<(), SinkError> {
        if state.writers.contains_key(&table) {
            return Ok(());
        }
        let err = |e: &dyn fmt::Display| SinkError(format!("{}: {e}", table.name()));
        let path = TablePath::new(self.database.as_str(), table.name());
        let handle = state
            .connection
            .get_table(&path)
            .await
            .map_err(|e| err(&e))?;
        let writer = if table.is_upsert() {
            TableWriter::Upsert(
                handle
                    .new_upsert()
                    .and_then(|u| u.create_writer())
                    .map_err(|e| err(&e))?,
            )
        } else {
            TableWriter::Append(
                handle
                    .new_append()
                    .and_then(|a| a.create_writer())
                    .map_err(|e| err(&e))?,
            )
        };
        state.writers.insert(table, writer);
        Ok(())
    }

    async fn write_connected(
        &self,
        state: &mut Connected,
        batch: &[Record],
    ) -> Result<(), SinkError> {
        let now = Timestamp::now();
        // A flush costs about half a second however few rows it carries, so only the tables this batch wrote to are flushed.
        let mut touched = std::collections::BTreeSet::new();
        for record in batch {
            for (table, values) in record.rows(now) {
                let mut row = GenericRow::new(values.len());
                for (pos, value) in values.into_iter().enumerate() {
                    row.set_field(pos, value);
                }
                touched.insert(table);
                self.open(state, table).await?;
                let writer = &state.writers[&table];
                let queued = match writer {
                    TableWriter::Append(w) => w.append(&row).map(|_| ()),
                    TableWriter::Upsert(w) if record.is_delete() => w.delete(&row).map(|_| ()),
                    TableWriter::Upsert(w) => w.upsert(&row).map(|_| ()),
                };
                queued.map_err(|e| SinkError(format!("{}: {e}", table.name())))?;
            }
        }
        for table in touched {
            let writer = &state.writers[&table];
            let flush = async {
                match writer {
                    TableWriter::Append(w) => w.flush().await,
                    TableWriter::Upsert(w) => w.flush().await,
                }
            };
            tokio::time::timeout(self.flush_timeout, flush)
                .await
                .map_err(|_| SinkError(format!("{}: flush timed out", table.name())))?
                .map_err(|e| SinkError(format!("{}: {e}", table.name())))?;
        }
        Ok(())
    }
}

impl Sink for FlussSink {
    async fn write(&mut self, batch: &[Record]) -> Result<(), SinkError> {
        // Taken out while writing: after an error it is not put back, so the next try connects afresh.
        let mut state = match self.state.take() {
            Some(state) => state,
            None => self.connect().await?,
        };
        let result = self.write_connected(&mut state, batch).await;
        if result.is_ok() {
            self.state = Some(state);
        }
        result
    }
}

/// A sink for tests: records every batch, and can be told to fail.
#[derive(Clone, Default)]
pub struct FakeSink {
    inner: Arc<Mutex<FakeState>>,
}

#[derive(Default)]
struct FakeState {
    written: Vec<Record>,
    batches: Vec<usize>,
    fail: bool,
    attempts: usize,
}

impl FakeSink {
    pub fn new() -> Self {
        Self::default()
    }

    /// While `true`, every write fails.
    pub fn set_failing(&self, failing: bool) {
        self.inner.lock().unwrap().fail = failing;
    }

    pub fn written(&self) -> Vec<Record> {
        self.inner.lock().unwrap().written.clone()
    }

    /// The size of every successful batch.
    pub fn batch_sizes(&self) -> Vec<usize> {
        self.inner.lock().unwrap().batches.clone()
    }

    pub fn attempts(&self) -> usize {
        self.inner.lock().unwrap().attempts
    }
}

impl Sink for FakeSink {
    async fn write(&mut self, batch: &[Record]) -> Result<(), SinkError> {
        let mut state = self.inner.lock().unwrap();
        state.attempts += 1;
        if state.fail {
            return Err(SinkError("fake sink is failing".into()));
        }
        state.written.extend_from_slice(batch);
        state.batches.push(batch.len());
        Ok(())
    }
}
