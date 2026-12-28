use crate::record::Record;
use crate::sink::Sink;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::Instant;
use tokio::time::{sleep, timeout_at};

/// Tuning of the buffer and the batches.
#[derive(Debug, Clone)]
pub struct Config {
    /// Records the buffer holds before new ones are dropped.
    pub buffer_capacity: usize,
    /// A batch is written as soon as it has this many records.
    pub batch_size: usize,
    /// A batch is written at the latest this long after its first record arrived.
    pub flush_interval: Duration,
    /// The wait after a failed write, doubled after every failure up to `backoff_max`.
    pub backoff_min: Duration,
    pub backoff_max: Duration,
    /// After the last [`Writer`] is dropped, the task keeps trying to write what is left for this long.
    pub shutdown_timeout: Duration,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            buffer_capacity: 50_000,
            batch_size: 5_000,
            flush_interval: Duration::from_secs(1),
            backoff_min: Duration::from_millis(500),
            backoff_max: Duration::from_secs(30),
            shutdown_timeout: Duration::from_secs(10),
        }
    }
}

/// Counters the readers expose as metrics.
#[derive(Debug, Default)]
pub struct Metrics {
    written: AtomicU64,
    dropped: AtomicU64,
    flushes: AtomicU64,
    failed_flushes: AtomicU64,
    last_flush_micros: AtomicU64,
    buffered: AtomicU64,
}

/// A copy of the counters at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MetricsSnapshot {
    /// Records written to the sink.
    pub written: u64,
    /// Records dropped because the buffer was full (or lost at shutdown).
    pub dropped: u64,
    pub flushes: u64,
    pub failed_flushes: u64,
    /// How long the last successful write took, in microseconds.
    pub last_flush_micros: u64,
    /// Records waiting in the buffer now.
    pub buffered: u64,
    pub buffer_capacity: u64,
}

/// Reads the counters without keeping the channel open (a [`Writer`] clone would).
#[derive(Clone)]
pub struct MetricsReader {
    metrics: Arc<Metrics>,
    capacity: u64,
}

impl MetricsReader {
    pub fn snapshot(&self) -> MetricsSnapshot {
        let m = &self.metrics;
        MetricsSnapshot {
            written: m.written.load(Ordering::Relaxed),
            dropped: m.dropped.load(Ordering::Relaxed),
            flushes: m.flushes.load(Ordering::Relaxed),
            failed_flushes: m.failed_flushes.load(Ordering::Relaxed),
            last_flush_micros: m.last_flush_micros.load(Ordering::Relaxed),
            buffered: m.buffered.load(Ordering::Relaxed),
            buffer_capacity: self.capacity,
        }
    }
}

/// The sending side. Cheap to clone; give one to each producer.
#[derive(Clone)]
pub struct Writer {
    tx: mpsc::Sender<Record>,
    metrics: Arc<Metrics>,
    capacity: usize,
}

impl Writer {
    /// Starts the background task. Drop every `Writer` and await the handle to flush what is left.
    pub fn spawn<S: Sink>(sink: S, config: Config) -> (Writer, JoinHandle<()>) {
        let (tx, rx) = mpsc::channel(config.buffer_capacity.max(1));
        let metrics = Arc::new(Metrics::default());
        let writer = Writer {
            tx,
            metrics: metrics.clone(),
            capacity: config.buffer_capacity.max(1),
        };
        let handle = tokio::spawn(run(sink, rx, config, metrics));
        (writer, handle)
    }

    /// Queues a record without waiting. Returns `false` if the buffer is full and the record was dropped (and counted).
    pub fn try_send(&self, record: Record) -> bool {
        match self.tx.try_send(record) {
            Ok(()) => {
                self.metrics.buffered.fetch_add(1, Ordering::Relaxed);
                true
            }
            Err(_) => {
                self.metrics.dropped.fetch_add(1, Ordering::Relaxed);
                false
            }
        }
    }

    /// Queues a record, waiting for room. For records that must not be dropped: the caller stops reading its source
    /// while it waits. Returns `false` only if the writer task is gone.
    pub async fn send(&self, record: Record) -> bool {
        // Counted before the send: the writer task may take the record at once.
        self.metrics.buffered.fetch_add(1, Ordering::Relaxed);
        let sent = self.tx.send(record).await.is_ok();
        if !sent {
            self.metrics.buffered.fetch_sub(1, Ordering::Relaxed);
            self.metrics.dropped.fetch_add(1, Ordering::Relaxed);
        }
        sent
    }

    /// A handle for reading the counters, for example from a metrics endpoint. It does not keep the buffer open.
    pub fn metrics_reader(&self) -> MetricsReader {
        MetricsReader {
            metrics: self.metrics.clone(),
            capacity: self.capacity as u64,
        }
    }

    pub fn metrics(&self) -> MetricsSnapshot {
        self.metrics_reader().snapshot()
    }
}

async fn run<S: Sink>(
    mut sink: S,
    mut rx: mpsc::Receiver<Record>,
    config: Config,
    metrics: Arc<Metrics>,
) {
    let batch_size = config.batch_size.max(1);
    let mut batch: Vec<Record> = Vec::with_capacity(batch_size);
    loop {
        // Wait for the first record, then collect more until the batch is full or the interval is over.
        let Some(first) = rx.recv().await else { break };
        metrics.buffered.fetch_sub(1, Ordering::Relaxed);
        batch.push(first);
        let deadline = tokio::time::Instant::now() + config.flush_interval;
        while batch.len() < batch_size {
            match timeout_at(deadline, rx.recv()).await {
                Ok(Some(record)) => {
                    metrics.buffered.fetch_sub(1, Ordering::Relaxed);
                    batch.push(record);
                }
                Ok(None) | Err(_) => break,
            }
        }
        deliver(&mut sink, &mut batch, &mut rx, &config, &metrics).await;
    }
    // The channel is closed and empty: nothing is left to write.
}

/// Writes the batch, retrying with backoff. Gives up only once the channel is closed and `shutdown_timeout` has passed.
async fn deliver<S: Sink>(
    sink: &mut S,
    batch: &mut Vec<Record>,
    rx: &mut mpsc::Receiver<Record>,
    config: &Config,
    metrics: &Metrics,
) {
    let mut backoff = config.backoff_min;
    let mut give_up_at: Option<Instant> = None;
    loop {
        let started = Instant::now();
        match sink.write(batch).await {
            Ok(()) => {
                metrics
                    .written
                    .fetch_add(batch.len() as u64, Ordering::Relaxed);
                metrics.flushes.fetch_add(1, Ordering::Relaxed);
                metrics
                    .last_flush_micros
                    .store(started.elapsed().as_micros() as u64, Ordering::Relaxed);
                batch.clear();
                return;
            }
            Err(_) => {
                metrics.failed_flushes.fetch_add(1, Ordering::Relaxed);
                if rx.is_closed() {
                    let limit =
                        *give_up_at.get_or_insert_with(|| Instant::now() + config.shutdown_timeout);
                    if Instant::now() >= limit {
                        let lost = batch.len() as u64 + drain(rx, metrics);
                        metrics.dropped.fetch_add(lost, Ordering::Relaxed);
                        batch.clear();
                        return;
                    }
                }
                sleep(backoff).await;
                backoff = (backoff * 2).min(config.backoff_max);
            }
        }
    }
}

/// Empties the channel after shutdown gave up; returns how many records were thrown away.
fn drain(rx: &mut mpsc::Receiver<Record>, metrics: &Metrics) -> u64 {
    let mut n = 0;
    while rx.try_recv().is_ok() {
        n += 1;
        metrics.buffered.fetch_sub(1, Ordering::Relaxed);
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sink::FakeSink;
    use event_model::{BskyAccountDelete, Timestamp};

    fn post(n: i64) -> Record {
        Record::BskyAccountDelete(BskyAccountDelete {
            event_time: Timestamp::from_millis(n),
            author_key: "a".into(),
        })
    }

    fn config() -> Config {
        Config {
            buffer_capacity: 100,
            batch_size: 10,
            flush_interval: Duration::from_secs(1),
            backoff_min: Duration::from_millis(100),
            backoff_max: Duration::from_secs(1),
            shutdown_timeout: Duration::from_secs(5),
        }
    }

    #[tokio::test(start_paused = true)]
    async fn writes_in_batches_of_the_configured_size() {
        let sink = FakeSink::new();
        let (writer, task) = Writer::spawn(sink.clone(), config());
        for n in 0..25 {
            assert!(writer.try_send(post(n)));
        }
        let metrics = writer.metrics_reader();
        drop(writer);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 25);
        assert_eq!(sink.batch_sizes(), vec![10, 10, 5]);
        let m = metrics.snapshot();
        assert_eq!((m.written, m.dropped, m.buffered), (25, 0, 0));
    }

    #[tokio::test(start_paused = true)]
    async fn keeps_order() {
        let sink = FakeSink::new();
        let (writer, task) = Writer::spawn(sink.clone(), config());
        for n in 0..50 {
            writer.try_send(post(n));
        }
        drop(writer);
        task.await.unwrap();
        let times: Vec<i64> = sink
            .written()
            .into_iter()
            .map(|r| match r {
                Record::BskyAccountDelete(p) => p.event_time.as_millis(),
                _ => unreachable!(),
            })
            .collect();
        assert_eq!(times, (0..50).collect::<Vec<_>>());
    }

    #[tokio::test(start_paused = true)]
    async fn a_single_record_is_written_after_the_flush_interval() {
        let sink = FakeSink::new();
        let (writer, _task) = Writer::spawn(sink.clone(), config());
        writer.try_send(post(1));
        tokio::time::sleep(Duration::from_millis(900)).await;
        assert_eq!(sink.written().len(), 0, "not before the interval");
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert_eq!(sink.written().len(), 1, "after the interval");
        assert_eq!(writer.metrics().flushes, 1);
    }

    #[tokio::test(start_paused = true)]
    async fn a_full_buffer_drops_the_newest_and_never_grows() {
        let sink = FakeSink::new();
        sink.set_failing(true);
        let mut cfg = config();
        cfg.buffer_capacity = 10;
        cfg.batch_size = 5;
        let (writer, _task) = Writer::spawn(sink.clone(), cfg);
        // Let the task take its first batch and get stuck retrying it.
        for n in 0..5 {
            writer.try_send(post(n));
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
        let accepted = (5..1_000).filter(|n| writer.try_send(post(*n))).count();
        let m = writer.metrics();
        assert_eq!(
            accepted, 10,
            "only the buffer capacity fits behind the stuck batch"
        );
        assert_eq!(m.dropped, 995 - 10);
        assert!(
            m.buffered <= m.buffer_capacity,
            "buffered {} > capacity {}",
            m.buffered,
            m.buffer_capacity
        );
        assert_eq!(m.written, 0);
    }

    #[tokio::test(start_paused = true)]
    async fn a_failed_write_is_retried_and_nothing_is_lost() {
        let sink = FakeSink::new();
        sink.set_failing(true);
        let (writer, task) = Writer::spawn(sink.clone(), config());
        for n in 0..20 {
            writer.try_send(post(n));
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(sink.attempts() >= 3, "retried: {}", sink.attempts());
        assert_eq!(sink.written().len(), 0);
        sink.set_failing(false);
        let handle = writer.metrics_reader();
        drop(writer);
        task.await.unwrap();
        assert_eq!(sink.written().len(), 20);
        let m = handle.snapshot();
        assert_eq!((m.written, m.dropped), (20, 0));
        assert!(m.failed_flushes >= 3);
    }

    #[tokio::test(start_paused = true)]
    async fn backoff_grows_and_stops_at_the_maximum() {
        let sink = FakeSink::new();
        sink.set_failing(true);
        let (writer, _task) = Writer::spawn(sink.clone(), config());
        writer.try_send(post(1));
        // flush interval 1 s, then attempts at about 1.0, 1.1, 1.3, 1.7, 2.5, 3.5, 4.5 ... (100 ms doubling, capped at 1 s)
        tokio::time::sleep(Duration::from_secs(10)).await;
        let attempts = sink.attempts();
        assert!(
            (8..=14).contains(&attempts),
            "attempts after 10 s: {attempts}"
        );
    }

    #[tokio::test(start_paused = true)]
    async fn shutdown_gives_up_after_the_timeout_and_counts_the_loss() {
        let sink = FakeSink::new();
        sink.set_failing(true);
        let (writer, task) = Writer::spawn(sink.clone(), config());
        for n in 0..15 {
            writer.try_send(post(n));
        }
        tokio::time::sleep(Duration::from_secs(2)).await;
        let handle = writer.metrics_reader();
        drop(writer);
        task.await.unwrap();
        let m = handle.snapshot();
        assert_eq!(m.written, 0);
        assert_eq!(
            m.dropped, 15,
            "everything that could not be written is counted"
        );
        assert_eq!(m.buffered, 0);
    }
}
