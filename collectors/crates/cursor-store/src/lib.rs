//! Resume points: the last Jetstream cursor (a time in microseconds) and similar counters of the pollers, so a
//! restart picks up where the reader stopped.
//!
//! - [`CursorStore`]: `load` and `save` per source name.
//! - [`FileStore`]: one JSON file, written crash-safely (temporary file, flush to disk, rename).
//! - [`MemoryStore`]: for tests.
//! - [`resume_from`]: the point to resume at, a little **before** the saved one, so nothing is missed. The overlap
//!   re-reads some events; duplicates are harmless because the primary-key tables are upserts and the log tables are
//!   de-duplicated downstream.
//! - [`CursorKeeper`]: the reader calls `note(value)` for every event (cheap); the keeper saves the newest value every
//!   few seconds and once more at shutdown.

mod fluss_store;

pub use fluss_store::FlussStore;

use collector_runtime::ShutdownToken;
use event_model::Timestamp;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

/// A saved resume point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor {
    /// The value the reader defines (Jetstream: microseconds since the epoch).
    pub value: i64,
    /// When it was saved.
    pub updated_at: Timestamp,
}

#[derive(Debug)]
pub enum StoreError {
    /// The source name is empty or has characters other than lower-case letters, digits, `-` and `_`.
    BadSource(String),
    /// The medium failed (disk, network).
    Io(String),
    /// The stored data cannot be read. The reader should log it and start from "now".
    Corrupt(String),
}

impl fmt::Display for StoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StoreError::BadSource(s) => {
                write!(f, "bad cursor source name ({} characters)", s.len())
            }
            StoreError::Io(e) => write!(f, "cursor store I/O error: {e}"),
            StoreError::Corrupt(e) => write!(f, "cursor store data is unreadable: {e}"),
        }
    }
}

impl std::error::Error for StoreError {}

fn check_source(source: &str) -> Result<(), StoreError> {
    let ok = !source.is_empty()
        && source.len() <= 64
        && source
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_');
    if ok {
        Ok(())
    } else {
        Err(StoreError::BadSource(source.to_string()))
    }
}

/// Somewhere to keep one cursor per source.
pub trait CursorStore: Send + Sync {
    fn load(&self, source: &str)
    -> impl Future<Output = Result<Option<Cursor>, StoreError>> + Send;
    fn save(
        &self,
        source: &str,
        cursor: Cursor,
    ) -> impl Future<Output = Result<(), StoreError>> + Send;
}

/// The point to resume at: the saved value minus `overlap`, never below zero. `None` if nothing was saved.
pub fn resume_from(saved: Option<Cursor>, overlap: i64) -> Option<i64> {
    saved.map(|c| c.value.saturating_sub(overlap.max(0)).max(0))
}

/// Keeps every cursor in one JSON file. A save writes `<file>.tmp`, flushes it to disk, renames it over the real file
/// and flushes the folder, so a crash leaves either the old file or the new one, never half of one.
#[derive(Debug, Clone)]
pub struct FileStore {
    path: PathBuf,
}

impl FileStore {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    fn tmp_path(&self) -> PathBuf {
        let mut name = self
            .path
            .file_name()
            .map(|n| n.to_os_string())
            .unwrap_or_default();
        name.push(".tmp");
        self.path.with_file_name(name)
    }

    fn read_all(&self) -> Result<BTreeMap<String, Cursor>, StoreError> {
        match std::fs::read_to_string(&self.path) {
            Ok(text) if text.trim().is_empty() => Ok(BTreeMap::new()),
            Ok(text) => serde_json::from_str(&text).map_err(|e| StoreError::Corrupt(e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
            Err(e) => Err(StoreError::Io(e.to_string())),
        }
    }

    fn write_all(&self, all: &BTreeMap<String, Cursor>) -> Result<(), StoreError> {
        use std::io::Write;
        let io = |e: std::io::Error| StoreError::Io(e.to_string());
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let text = serde_json::to_string_pretty(all).map_err(|e| StoreError::Io(e.to_string()))?;
        let tmp = self.tmp_path();
        let mut file = std::fs::File::create(&tmp).map_err(io)?;
        file.write_all(text.as_bytes()).map_err(io)?;
        file.sync_all().map_err(io)?;
        drop(file);
        std::fs::rename(&tmp, &self.path).map_err(io)?;
        if let Some(dir) = self.path.parent().filter(|d| !d.as_os_str().is_empty())
            && let Ok(dir) = std::fs::File::open(dir)
        {
            let _ = dir.sync_all(); // not supported everywhere; the rename itself is already atomic
        }
        Ok(())
    }
}

impl CursorStore for FileStore {
    async fn load(&self, source: &str) -> Result<Option<Cursor>, StoreError> {
        check_source(source)?;
        let me = self.clone();
        let source = source.to_string();
        tokio::task::spawn_blocking(move || me.read_all().map(|all| all.get(&source).copied()))
            .await
            .map_err(|e| StoreError::Io(e.to_string()))?
    }

    async fn save(&self, source: &str, cursor: Cursor) -> Result<(), StoreError> {
        check_source(source)?;
        let me = self.clone();
        let source = source.to_string();
        tokio::task::spawn_blocking(move || {
            let mut all = me.read_all().or_else(|e| match e {
                // A damaged file must not stop new cursors from being saved: start it again.
                StoreError::Corrupt(_) => Ok(BTreeMap::new()),
                other => Err(other),
            })?;
            all.insert(source, cursor);
            me.write_all(&all)
        })
        .await
        .map_err(|e| StoreError::Io(e.to_string()))?
    }
}

/// A store in memory, for tests.
#[derive(Debug, Default, Clone)]
pub struct MemoryStore {
    inner: Arc<std::sync::Mutex<BTreeMap<String, Cursor>>>,
    fail_saves: Arc<std::sync::atomic::AtomicBool>,
}

impl MemoryStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// Makes later saves fail (to test the keeper's behaviour).
    pub fn fail_saves(&self, fail: bool) {
        self.fail_saves.store(fail, Ordering::SeqCst);
    }
}

impl CursorStore for MemoryStore {
    async fn load(&self, source: &str) -> Result<Option<Cursor>, StoreError> {
        check_source(source)?;
        Ok(self
            .inner
            .lock()
            .map_err(|e| StoreError::Io(e.to_string()))?
            .get(source)
            .copied())
    }

    async fn save(&self, source: &str, cursor: Cursor) -> Result<(), StoreError> {
        check_source(source)?;
        if self.fail_saves.load(Ordering::SeqCst) {
            return Err(StoreError::Io("simulated failure".into()));
        }
        self.inner
            .lock()
            .map_err(|e| StoreError::Io(e.to_string()))?
            .insert(source.to_string(), cursor);
        Ok(())
    }
}

const NOTHING: i64 = i64::MIN;

/// The handle the reader uses for every event: `note` costs one atomic operation.
#[derive(Debug, Clone)]
pub struct CursorNotes {
    newest: Arc<AtomicI64>,
}

impl CursorNotes {
    /// Remembers `value` if it is newer than every value noted so far.
    pub fn note(&self, value: i64) {
        self.newest.fetch_max(value, Ordering::Relaxed);
    }

    pub fn newest(&self) -> Option<i64> {
        let v = self.newest.load(Ordering::Relaxed);
        (v != NOTHING).then_some(v)
    }
}

/// Saves the newest noted value every `interval` (only when it changed) and once more at shutdown.
pub struct CursorKeeper<S: CursorStore> {
    store: S,
    source: String,
    notes: CursorNotes,
}

impl<S: CursorStore> CursorKeeper<S> {
    pub fn new(store: S, source: &str) -> Result<(Self, CursorNotes), StoreError> {
        check_source(source)?;
        let notes = CursorNotes {
            newest: Arc::new(AtomicI64::new(NOTHING)),
        };
        Ok((
            Self {
                store,
                source: source.to_string(),
                notes: notes.clone(),
            },
            notes,
        ))
    }

    /// The saved cursor, or `None` if there is none or the store is unreadable (reported, not fatal).
    pub async fn load(&self) -> Option<Cursor> {
        match self.store.load(&self.source).await {
            Ok(saved) => saved,
            Err(e) => {
                tracing::error!(error = %e, "cannot read the saved cursor; starting from now");
                None
            }
        }
    }

    async fn save_if_changed(&self, last_saved: &mut Option<i64>) {
        let Some(value) = self.notes.newest() else {
            return;
        };
        if *last_saved == Some(value) {
            return;
        }
        match self
            .store
            .save(
                &self.source,
                Cursor {
                    value,
                    updated_at: Timestamp::now(),
                },
            )
            .await
        {
            Ok(()) => *last_saved = Some(value),
            Err(e) => tracing::warn!(error = %e, "cannot save the cursor; will try again"),
        }
    }

    /// Runs until shutdown, then saves a last time.
    pub async fn run(self, interval: Duration, shutdown: ShutdownToken) {
        let mut last_saved = None;
        loop {
            tokio::select! {
                _ = tokio::time::sleep(interval) => self.save_if_changed(&mut last_saved).await,
                _ = shutdown.cancelled() => break,
            }
        }
        self.save_if_changed(&mut last_saved).await;
    }
}

/// The path of the cursor file inside a state folder.
pub fn file_in(dir: &Path) -> PathBuf {
    dir.join("cursors.json")
}

#[cfg(test)]
mod tests {
    use super::*;
    use collector_runtime::Shutdown;

    fn scratch(name: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("cursor-store-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    fn cur(value: i64) -> Cursor {
        Cursor {
            value,
            updated_at: Timestamp::from_millis(1_000),
        }
    }

    #[tokio::test]
    async fn a_saved_cursor_comes_back_and_sources_are_separate() {
        let dir = scratch("roundtrip");
        let store = FileStore::new(file_in(&dir));
        assert_eq!(
            store.load("jetstream").await.unwrap(),
            None,
            "nothing yet, no file"
        );
        store
            .save("jetstream", cur(1_700_000_000_123_456))
            .await
            .unwrap();
        store.save("weather", cur(7)).await.unwrap();
        store
            .save("jetstream", cur(1_700_000_000_999_999))
            .await
            .unwrap();
        let again = FileStore::new(file_in(&dir)); // a new instance, as after a restart
        assert_eq!(
            again.load("jetstream").await.unwrap(),
            Some(cur(1_700_000_000_999_999))
        );
        assert_eq!(again.load("weather").await.unwrap(), Some(cur(7)));
        assert_eq!(again.load("other").await.unwrap(), None);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_crash_between_writing_and_renaming_leaves_the_old_cursor() {
        let dir = scratch("crash");
        let store = FileStore::new(file_in(&dir));
        store.save("jetstream", cur(100)).await.unwrap();
        // The process died after writing half of a new temporary file and before the rename.
        std::fs::write(dir.join("cursors.json.tmp"), "{\"jetstream\":{\"value\":2").unwrap();
        assert_eq!(
            store.load("jetstream").await.unwrap(),
            Some(cur(100)),
            "the real file is untouched"
        );
        // The next save replaces the leftover.
        store.save("jetstream", cur(200)).await.unwrap();
        assert_eq!(store.load("jetstream").await.unwrap(), Some(cur(200)));
        assert!(
            !dir.join("cursors.json.tmp").exists(),
            "the temporary file was renamed away"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn a_damaged_file_is_reported_on_load_and_replaced_on_save() {
        let dir = scratch("corrupt");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(file_in(&dir), "this is not json").unwrap();
        let store = FileStore::new(file_in(&dir));
        assert!(matches!(
            store.load("jetstream").await,
            Err(StoreError::Corrupt(_))
        ));
        store.save("jetstream", cur(5)).await.unwrap();
        assert_eq!(store.load("jetstream").await.unwrap(), Some(cur(5)));
        std::fs::write(file_in(&dir), "").unwrap();
        assert_eq!(
            store.load("jetstream").await.unwrap(),
            None,
            "an empty file is the same as none"
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test]
    async fn bad_source_names_are_refused() {
        let store = MemoryStore::new();
        for bad in ["", "Jetstream", "a b", "a/b", "../x", &"x".repeat(65)] {
            assert!(
                matches!(store.load(bad).await, Err(StoreError::BadSource(_))),
                "{bad:?}"
            );
            assert!(
                matches!(store.save(bad, cur(1)).await, Err(StoreError::BadSource(_))),
                "{bad:?}"
            );
        }
        assert!(store.load("jetstream-eu_1").await.is_ok());
    }

    #[test]
    fn resume_starts_a_little_before_the_saved_cursor() {
        assert_eq!(
            resume_from(Some(cur(10_000_000)), 5_000_000),
            Some(5_000_000)
        );
        assert_eq!(
            resume_from(Some(cur(3)), 5_000_000),
            Some(0),
            "never below zero"
        );
        assert_eq!(resume_from(Some(cur(i64::MIN + 1)), 10), Some(0));
        assert_eq!(
            resume_from(Some(cur(100)), -50),
            Some(100),
            "a negative overlap counts as none"
        );
        assert_eq!(resume_from(None, 5), None);
    }

    #[test]
    fn notes_keep_only_the_newest_value() {
        let (_keeper, notes) = CursorKeeper::new(MemoryStore::new(), "jetstream").unwrap();
        assert_eq!(notes.newest(), None);
        for v in [5, 9, 7, 9, 3] {
            notes.note(v);
        }
        assert_eq!(
            notes.newest(),
            Some(9),
            "an older event never moves the cursor back"
        );
        notes.note(-4);
        assert_eq!(notes.newest(), Some(9));
    }

    #[tokio::test(start_paused = true)]
    async fn the_keeper_saves_every_interval_only_when_changed_and_once_more_at_shutdown() {
        let store = MemoryStore::new();
        let (keeper, notes) = CursorKeeper::new(store.clone(), "jetstream").unwrap();
        assert_eq!(keeper.load().await, None);
        let (shutdown, token) = Shutdown::new();
        let task = tokio::spawn(keeper.run(Duration::from_secs(5), token));

        tokio::time::sleep(Duration::from_secs(6)).await;
        assert_eq!(
            store.load("jetstream").await.unwrap(),
            None,
            "nothing noted yet, nothing saved"
        );
        notes.note(100);
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(
            store.load("jetstream").await.unwrap().map(|c| c.value),
            Some(100)
        );
        notes.note(250);
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(
            store.load("jetstream").await.unwrap().map(|c| c.value),
            Some(100),
            "saved every few seconds, not per event"
        );
        shutdown.trigger();
        task.await.unwrap();
        assert_eq!(
            store.load("jetstream").await.unwrap().map(|c| c.value),
            Some(250),
            "the last value is saved at shutdown"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn a_failing_store_is_retried_and_does_not_stop_the_keeper() {
        let store = MemoryStore::new();
        let (keeper, notes) = CursorKeeper::new(store.clone(), "jetstream").unwrap();
        let (shutdown, token) = Shutdown::new();
        let task = tokio::spawn(keeper.run(Duration::from_secs(5), token));
        store.fail_saves(true);
        notes.note(1);
        tokio::time::sleep(Duration::from_secs(12)).await;
        assert_eq!(store.load("jetstream").await.unwrap(), None);
        store.fail_saves(false);
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(
            store.load("jetstream").await.unwrap().map(|c| c.value),
            Some(1),
            "saved once the store works again"
        );
        shutdown.trigger();
        task.await.unwrap();
    }

    /// The restart scenario of the task: a reader runs, is killed, and the next one resumes with a bounded overlap.
    #[tokio::test]
    async fn a_restart_resumes_at_the_saved_cursor_with_a_bounded_overlap() {
        let dir = scratch("restart");
        let overlap = 5_000_000; // five seconds in microseconds
        let events: Vec<i64> = (1..=1_000)
            .map(|i| 1_700_000_000_000_000 + i * 100_000)
            .collect(); // one every 0.1 s

        // First run: reads 600 events, saves the cursor, is killed.
        let (keeper, notes) =
            CursorKeeper::new(FileStore::new(file_in(&dir)), "jetstream").unwrap();
        for e in &events[..600] {
            notes.note(*e);
        }
        let (shutdown, token) = Shutdown::new();
        let task = tokio::spawn(keeper.run(Duration::from_secs(3600), token));
        shutdown.trigger();
        task.await.unwrap();

        // Second run: a new process reads the file and resumes.
        let (second, _) = CursorKeeper::new(FileStore::new(file_in(&dir)), "jetstream").unwrap();
        let start = resume_from(second.load().await, overlap).expect("a cursor was saved");
        let replayed: Vec<i64> = events.iter().copied().filter(|e| *e >= start).collect();
        assert!(
            replayed.contains(&events[600]),
            "the first unread event is read: no gap"
        );
        assert!(
            replayed.contains(&events[599]),
            "the overlap re-reads the last event of the first run"
        );
        let duplicates = replayed
            .iter()
            .filter(|e| events[..600].contains(e))
            .count();
        assert!(
            (1..=51).contains(&duplicates),
            "the overlap is bounded: {duplicates} events"
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
