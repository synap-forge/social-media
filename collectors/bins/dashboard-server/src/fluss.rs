//! Reads the result tables from Fluss: note where each bucket's change log ends, scan the current rows, then follow the
//! change log from there (`docs/spikes/fluss-read.md`). Point lookups are not used (#376).

use crate::follow::{Changes, Feed, FeedError, now_ms};
use crate::posts;
use crate::view::{
    Activity, Alert, Change, HOUR_MS, KEEP_HOURS, Label, Observation, Post, Row, TableKind, Vector,
};
use fluss::client::{FlussConnection, LogScanner};
use fluss::config::Config;
use fluss::metadata::{TableBucket, TablePath};
use fluss::record::ChangeType;
use fluss::row::{ColumnarRow, DataGetters, InternalArray};
use fluss::rpc::message::OffsetSpec;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::OnceCell;
use tokio::time::{Instant, timeout};

/// How long one request to Fluss may take.
const CALL_TIMEOUT: Duration = Duration::from_secs(60);
/// The first load of a table. Replaying a week of labels takes longer than any single call.
const LOAD_TIMEOUT: Duration = Duration::from_secs(300);
/// A quiet scanner does not say that Fluss is gone, so it is asked this often.
const HEARTBEAT: Duration = Duration::from_secs(30);
const HEARTBEAT_TIMEOUT: Duration = Duration::from_secs(10);

pub struct FlussFeed {
    bootstrap: String,
    database: String,
    connection: OnceCell<Arc<FlussConnection>>,
}

impl FlussFeed {
    pub fn new(bootstrap: String, database: String) -> Self {
        Self {
            bootstrap,
            database,
            connection: OnceCell::new(),
        }
    }

    async fn connection(&self) -> Result<Arc<FlussConnection>, FeedError> {
        let connection = self
            .connection
            .get_or_try_init(|| async {
                let config = Config {
                    bootstrap_servers: self.bootstrap.clone(),
                    ..Config::default()
                };
                let connection = timeout(CALL_TIMEOUT, FlussConnection::new(config)).await??;
                Ok::<_, FeedError>(Arc::new(connection))
            })
            .await?;
        Ok(connection.clone())
    }
}

impl Feed for FlussFeed {
    type Changes = FlussChanges;

    async fn open(&self, kind: TableKind) -> Result<(Vec<Row>, FlussChanges), FeedError> {
        let connection = self.connection().await?;
        let path = TablePath::new(self.database.as_str(), kind.table());
        let load = async {
            let table = connection.get_table(&path).await?;
            let info = table.get_table_info();
            let buckets: Vec<i32> = (0..info.get_num_buckets()).collect();
            let row_type = Arc::new(info.get_row_type().clone());

            // These three are far too big to scan, and only the last hours are shown: their change logs are replayed
            // from there. A label is written after its post, so none in range is missed.
            let shown = match kind {
                TableKind::Posts | TableKind::Vectors => Some(posts::KEEP_MS),
                TableKind::Labels => Some(KEEP_HOURS * HOUR_MS),
                _ => None,
            };
            if let Some(shown) = shown {
                let admin = connection.get_admin()?;
                let from = OffsetSpec::Timestamp(now_ms() - shown);
                let from = admin.list_offsets(&path, &buckets, from).await?;
                let to = admin
                    .list_offsets(&path, &buckets, OffsetSpec::Latest)
                    .await?;
                let scanner = table.new_scan().create_log_scanner()?;
                scanner.subscribe_buckets(&from).await?;
                let rows = replay(kind, &scanner, &from, &to).await?;
                return Ok::<_, FeedError>((rows, scanner, buckets));
            }

            // Noted before the scan: changes made during it are applied twice, which does no harm.
            let offsets = connection
                .get_admin()?
                .list_offsets(&path, &buckets, OffsetSpec::Latest)
                .await?;

            let mut rows = Vec::new();
            for &bucket in &buckets {
                let mut scanner = table
                    .new_scan()
                    .limit(i32::MAX)?
                    .create_bucket_batch_scanner(TableBucket::new(info.table_id, bucket))?;
                for scanned in scanner.collect_all_batches().await? {
                    let batch = Arc::new(scanned.batch().clone());
                    for index in 0..batch.num_rows() {
                        let row = ColumnarRow::new(batch.clone(), row_type.clone(), index, None)?;
                        let row = decode(kind, &row)?;
                        // The table holds a week of minutes; most of it is never shown.
                        if matches!(&row, Row::Activity(a) if !a.is_recent(now_ms())) {
                            continue;
                        }
                        rows.push(row);
                    }
                }
            }

            let scanner = table.new_scan().create_log_scanner()?;
            scanner.subscribe_buckets(&offsets).await?;
            Ok::<_, FeedError>((rows, scanner, buckets))
        };
        let (rows, scanner, buckets) = timeout(LOAD_TIMEOUT, load).await??;
        Ok((
            rows,
            FlussChanges {
                kind,
                connection,
                path,
                buckets,
                scanner,
                heartbeat: Instant::now() + HEARTBEAT,
            },
        ))
    }
}

/// The rows that exist at the end of the replayed part of the change log.
async fn replay(
    kind: TableKind,
    scanner: &LogScanner,
    from: &HashMap<i32, i64>,
    to: &HashMap<i32, i64>,
) -> Result<Vec<Row>, FeedError> {
    let mut behind: HashMap<i32, i64> = to
        .iter()
        .filter(|&(bucket, &end)| {
            from.get(bucket)
                .is_some_and(|&start| start >= 0 && start < end)
        })
        .map(|(&bucket, &end)| (bucket, end))
        .collect();
    let mut rows = HashMap::new();
    while !behind.is_empty() {
        let polled = scanner.poll(Duration::from_secs(1)).await?;
        for (bucket, records) in polled.into_records_by_buckets() {
            for record in records {
                if behind
                    .get(&bucket.bucket_id())
                    .is_some_and(|&end| record.offset() >= end - 1)
                {
                    behind.remove(&bucket.bucket_id());
                }
                if matches!(record.change_type(), ChangeType::UpdateBefore) {
                    continue;
                }
                let row = decode(kind, record.row())?;
                let key = match &row {
                    Row::Post(p) => (&p.place_id, &p.author_key, &p.post_key),
                    Row::Label(l) => (&l.place_id, &l.author_key, &l.post_key),
                    Row::Vector(v) => (&v.place_id, &v.author_key, &v.post_key),
                    _ => continue,
                };
                let key = (key.0.clone(), key.1.clone(), key.2.clone());
                // A rebuilt job writes old posts again: their vectors are not held while the rest is read.
                let old = matches!(&row, Row::Vector(v) if !v.is_searchable(now_ms()));
                if old || matches!(record.change_type(), ChangeType::Delete) {
                    rows.remove(&key);
                } else {
                    rows.insert(key, row);
                }
            }
        }
    }
    Ok(rows.into_values().collect())
}

pub struct FlussChanges {
    kind: TableKind,
    connection: Arc<FlussConnection>,
    path: TablePath,
    buckets: Vec<i32>,
    scanner: LogScanner,
    heartbeat: Instant,
}

impl Changes for FlussChanges {
    async fn next(&mut self) -> Result<Vec<Change>, FeedError> {
        if Instant::now() >= self.heartbeat {
            let admin = self.connection.get_admin()?;
            let ask = admin.list_offsets(&self.path, &self.buckets, OffsetSpec::Latest);
            timeout(HEARTBEAT_TIMEOUT, ask).await??;
            self.heartbeat = Instant::now() + HEARTBEAT;
        }
        let polled = self.scanner.poll(Duration::from_secs(1)).await?;
        let mut changes = Vec::new();
        for records in polled.into_records_by_buckets().into_values() {
            for record in records {
                let change = match record.change_type() {
                    ChangeType::UpdateBefore => continue,
                    ChangeType::Delete => Change::Delete(decode(self.kind, record.row())?),
                    _ => Change::Put(decode(self.kind, record.row())?),
                };
                changes.push(change);
            }
        }
        Ok(changes)
    }
}

/// Column positions follow `schemas/fluss/pk/*.sql`; the test below checks them against those files.
fn columns(kind: TableKind) -> &'static [&'static str] {
    match kind {
        TableKind::Observations => &[
            "place_id",
            "observed_at",
            "ingest_time",
            "temperature_c",
            "apparent_temperature_c",
            "relative_humidity_pct",
            "precipitation_mm",
            "weather_code",
            "pressure_hpa",
            "wind_speed_kmh",
            "wind_gust_kmh",
            "wind_direction_deg",
        ],
        TableKind::Alerts => &[
            "alert_id",
            "place_id",
            "sent_time",
            "ingest_time",
            "msg_type",
            "event",
            "severity",
            "urgency",
            "certainty",
            "effective",
            "expires",
            "is_active",
        ],
        TableKind::Activity => &[
            "place_id",
            "window_start",
            "window_minutes",
            "post_count",
            "hashtag_matches",
            "author_count",
            "lang_counts",
            "top_hashtags",
            "top_words",
            "temperature_c",
            "precipitation_mm",
            "wind_speed_kmh",
            "weather_code",
            "alert_count",
            "quake_count",
        ],
        TableKind::Posts => &[
            "author_key",
            "post_key",
            "place_id",
            "event_time",
            "matched_by",
            "text",
            "langs",
            "hashtags",
        ],
        TableKind::Labels => &[
            "author_key",
            "post_key",
            "place_id",
            "event_time",
            "category",
            "score",
        ],
        TableKind::Vectors => &[
            "author_key",
            "post_key",
            "place_id",
            "event_time",
            "model",
            "embedding",
        ],
    }
}

fn decode(kind: TableKind, r: &impl DataGetters) -> Result<Row, FeedError> {
    let at = |name: &str| {
        columns(kind)
            .iter()
            .position(|c| *c == name)
            .expect("a column listed in columns()")
    };
    macro_rules! optional {
        ($name:literal, $get:ident) => {{
            let i = at($name);
            if r.is_null_at(i)? {
                None
            } else {
                Some(r.$get(i)?)
            }
        }};
    }
    let text =
        |name: &str| -> Result<String, FeedError> { Ok(r.get_string(at(name))?.to_string()) };
    let time = |name: &str| -> Result<i64, FeedError> {
        Ok(r.get_timestamp_ltz(at(name), 3)?.get_epoch_millisecond())
    };
    let optional_time = |name: &str| -> Result<Option<i64>, FeedError> {
        Ok(if r.is_null_at(at(name))? {
            None
        } else {
            Some(time(name)?)
        })
    };
    let optional_text = |name: &str| -> Result<Option<String>, FeedError> {
        Ok(if r.is_null_at(at(name))? {
            None
        } else {
            Some(text(name)?)
        })
    };

    // The job writes these as JSON objects of term to count.
    let counts = |name: &str| -> Result<std::collections::BTreeMap<String, i64>, FeedError> {
        Ok(match optional_text(name)? {
            Some(json) => serde_json::from_str(&json)?,
            None => Default::default(),
        })
    };

    let strings = |name: &str| -> Result<Vec<String>, FeedError> {
        if r.is_null_at(at(name))? {
            return Ok(Vec::new());
        }
        let array = r.get_array(at(name))?;
        let mut found = Vec::new();
        for i in 0..array.size() {
            if !array.is_null_at(i)? {
                found.push(array.get_string(i)?.to_string());
            }
        }
        Ok(found)
    };

    Ok(match kind {
        TableKind::Observations => Row::Observation(Observation {
            place_id: text("place_id")?,
            observed_at_ms: time("observed_at")?,
            temperature_c: optional!("temperature_c", get_double),
            apparent_temperature_c: optional!("apparent_temperature_c", get_double),
            precipitation_mm: optional!("precipitation_mm", get_double),
            weather_code: optional!("weather_code", get_int),
            wind_speed_kmh: optional!("wind_speed_kmh", get_double),
            wind_gust_kmh: optional!("wind_gust_kmh", get_double),
        }),
        TableKind::Alerts => Row::Alert(Alert {
            alert_id: text("alert_id")?,
            place_id: text("place_id")?,
            event: text("event")?,
            severity: optional_text("severity")?,
            effective_ms: optional_time("effective")?,
            expires_ms: optional_time("expires")?,
            is_active: r.get_boolean(at("is_active"))?,
        }),
        TableKind::Activity => Row::Activity(Activity {
            place_id: text("place_id")?,
            start_ms: time("window_start")?,
            minutes: r.get_int(at("window_minutes"))?,
            posts: optional!("post_count", get_long),
            authors: optional!("author_count", get_long),
            hashtag_matches: optional!("hashtag_matches", get_long),
            languages: counts("lang_counts")?,
            hashtags: counts("top_hashtags")?,
            words: counts("top_words")?,
            temperature_c: optional!("temperature_c", get_double),
            precipitation_mm: optional!("precipitation_mm", get_double),
            wind_speed_kmh: optional!("wind_speed_kmh", get_double),
            weather_code: optional!("weather_code", get_int),
            alerts: optional!("alert_count", get_int),
            quakes: optional!("quake_count", get_int),
            categories: Default::default(),
        }),
        TableKind::Posts => Row::Post(Post {
            place_id: text("place_id")?,
            author_key: text("author_key")?,
            post_key: text("post_key")?,
            time_ms: time("event_time")?,
            matched_by: text("matched_by")?,
            text: text("text")?,
            languages: strings("langs")?,
            category: None,
        }),
        TableKind::Labels => Row::Label(Label {
            place_id: text("place_id")?,
            author_key: text("author_key")?,
            post_key: text("post_key")?,
            time_ms: time("event_time")?,
            category: text("category")?,
            score: r.get_double(at("score"))?,
        }),
        TableKind::Vectors => Row::Vector(Vector {
            place_id: text("place_id")?,
            author_key: text("author_key")?,
            post_key: text("post_key")?,
            time_ms: time("event_time")?,
            model: text("model")?,
            embedding: r
                .get_bytes(at("embedding"))?
                .iter()
                .map(|&b| b as i8)
                .collect(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn column_positions_match_the_table_definitions() {
        let dir =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../schemas/fluss/pk");
        for kind in TableKind::ALL {
            let ddl = std::fs::read_to_string(dir.join(format!("{}.sql", kind.table()))).unwrap();
            let found: Vec<&str> = ddl
                .lines()
                .skip_while(|l| !l.starts_with("CREATE TABLE"))
                .skip(1)
                .take_while(|l| !l.starts_with(')'))
                .map(str::trim)
                .filter(|l| !l.is_empty() && !l.starts_with("--") && !l.starts_with("PRIMARY KEY"))
                .map(|l| l.split_whitespace().next().unwrap())
                .collect();
            assert_eq!(found, columns(kind), "{}", kind.table());
        }
    }
}
