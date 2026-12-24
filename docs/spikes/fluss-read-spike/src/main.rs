//! Spike for task #361: can fluss-rs give the dashboard server a current copy of the result tables?
//! Read-only. Env: FLUSS_BOOTSTRAP, DB (default social), FOLLOW_SECS (default 0).
use fluss::client::{EARLIEST_OFFSET, FlussConnection, FlussTable};
use fluss::config::Config;
use fluss::error::Result;
use fluss::metadata::TablePath;
use fluss::record::ChangeType;
use fluss::row::{DataGetters, GenericRow};
use fluss::rpc::message::OffsetSpec;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// place_id, topic, hour_start (ms)
type Key = (String, String, i64);

fn rss_mb() -> u64 {
    let s = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    s.lines()
        .find(|l| l.starts_with("VmRSS"))
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(0, |kb| kb / 1024)
}

/// The value columns of gap_scores as text, so a changelog row and a looked-up row can be compared.
fn values(r: &impl DataGetters) -> Result<String> {
    let int = |p| -> Result<Option<i32>> { Ok(if r.is_null_at(p)? { None } else { Some(r.get_int(p)?) }) };
    let dbl = |p| -> Result<Option<f64>> { Ok(if r.is_null_at(p)? { None } else { Some(r.get_double(p)?) }) };
    Ok(format!(
        "{} {:?} {:?} {:?} {:?} {:?} {} {:?} {:?}",
        r.get_long(3)?, dbl(4)?, int(5)?, int(6)?, int(7)?, int(8)?, r.get_string(9)?, int(10)?, dbl(11)?
    ))
}

struct View {
    rows: HashMap<Key, String>,
    bucket_of: HashMap<Key, i32>,
    next: HashMap<i32, i64>,
    records: u64,
    changes: HashMap<&'static str, u64>,
}

impl View {
    fn apply(&mut self, bucket: i32, recs: Vec<fluss::record::ScanRecord>) -> Result<()> {
        for rec in recs {
            let r = rec.row();
            let key = (
                r.get_string(0)?.to_string(),
                r.get_string(1)?.to_string(),
                r.get_timestamp_ltz(2, 3)?.get_epoch_millisecond(),
            );
            self.records += 1;
            self.next.insert(bucket, rec.offset() + 1);
            let kind = match rec.change_type() {
                ChangeType::Insert => "+I",
                ChangeType::UpdateBefore => "-U",
                ChangeType::UpdateAfter => "+U",
                ChangeType::Delete => "-D",
                ChangeType::AppendOnly => "+A",
            };
            *self.changes.entry(kind).or_default() += 1;
            match rec.change_type() {
                ChangeType::UpdateBefore => {}
                ChangeType::Delete => {
                    self.rows.remove(&key);
                }
                _ => {
                    self.bucket_of.insert(key.clone(), bucket);
                    self.rows.insert(key, values(r)?);
                }
            }
        }
        Ok(())
    }
}

async fn describe(conn: &FlussConnection, path: &TablePath) -> Result<()> {
    let t = conn.get_table(path).await?;
    let i = t.get_table_info();
    let buckets: Vec<i32> = (0..i.get_num_buckets()).collect();
    let admin = conn.get_admin()?;
    let lo = admin.list_offsets(path, &buckets, OffsetSpec::Earliest).await?;
    let hi = admin.list_offsets(path, &buckets, OffsetSpec::Latest).await?;
    println!(
        "{path}: buckets={} primary_key={:?} bucket_key={:?} earliest={lo:?} latest={hi:?}",
        buckets.len(), i.get_primary_keys(), i.get_bucket_keys()
    );
    Ok(())
}

/// Current row count through the bounded per-bucket scan (no change log involved).
async fn limit_scan(table: &FlussTable<'_>) -> Result<usize> {
    let info = table.get_table_info();
    let mut rows = 0;
    for b in 0..info.get_num_buckets() {
        let bucket = fluss::metadata::TableBucket::new(info.table_id, b);
        let mut s = table.new_scan().limit(1_000_000)?.create_bucket_batch_scanner(bucket)?;
        for batch in s.collect_all_batches().await? {
            rows += batch.batch().num_rows();
        }
    }
    Ok(rows)
}

#[tokio::main]
async fn main() -> Result<()> {
    let mut config = Config::default();
    config.bootstrap_servers = std::env::var("FLUSS_BOOTSTRAP").unwrap_or("127.0.0.1:9123".into());
    let db = std::env::var("DB").unwrap_or("social".into());
    let follow: u64 = std::env::var("FOLLOW_SECS").ok().and_then(|s| s.parse().ok()).unwrap_or(0);
    let started = Instant::now();
    let conn = FlussConnection::new(config).await?;

    println!("== tables (rss {} MB)", rss_mb());
    for name in ["gap_scores", "chatter_scores", "quakes_latest", "alerts_latest", "watchlist"] {
        let path = TablePath::new(db.as_str(), name);
        describe(&conn, &path).await?;
        let table = conn.get_table(&path).await?;
        let t = Instant::now();
        match limit_scan(&table).await {
            Ok(n) => println!("  limit scan: {n} rows in {:?}", t.elapsed()),
            Err(e) => println!("  limit scan failed: {e}"),
        }
    }

    println!("== change log of gap_scores from the start");
    let path = TablePath::new(db.as_str(), "gap_scores");
    let table = conn.get_table(&path).await?;
    let buckets: Vec<i32> = (0..table.get_table_info().get_num_buckets()).collect();
    let end = conn.get_admin()?.list_offsets(&path, &buckets, OffsetSpec::Latest).await?;
    let scanner = table.new_scan().create_log_scanner()?;
    for &b in &buckets {
        scanner.subscribe(b, EARLIEST_OFFSET).await?;
    }
    let mut view = View { rows: HashMap::new(), bucket_of: HashMap::new(), next: HashMap::new(), records: 0, changes: HashMap::new() };
    let load = Instant::now();
    while buckets.iter().any(|b| view.next.get(b).copied().unwrap_or(0) < end[b]) {
        for (bucket, recs) in scanner.poll(Duration::from_secs(1)).await?.into_records_by_buckets() {
            view.apply(bucket.bucket_id(), recs)?;
        }
        if load.elapsed() > Duration::from_secs(120) {
            println!("  did not catch up in 120 s: next={:?} end={end:?}", view.next);
            break;
        }
    }
    println!(
        "  caught up in {:?}: {} records {:?} -> {} rows; rss {} MB; {:?} since process start",
        load.elapsed(), view.records, view.changes, view.rows.len(), rss_mb(), started.elapsed()
    );

    println!("== point lookups against the view");
    let mut lookuper = table.new_lookup()?.create_lookuper()?;
    let sample: Vec<(&Key, &String)> = view.rows.iter().take(30).collect();
    let (mut equal, mut differ, mut missing) = (0, 0, 0);
    let t = Instant::now();
    for (key, want) in &sample {
        let mut k = GenericRow::new(3);
        k.set_field(0, key.0.as_str());
        k.set_field(1, key.1.as_str());
        k.set_field(2, fluss::row::TimestampLtz::new(key.2));
        match lookuper.lookup(&k).await?.get_single_row()? {
            Some(row) if &values(&row)? == *want => equal += 1,
            Some(_) => differ += 1,
            None => missing += 1,
        }
    }
    println!(
        "  {} lookups one at a time in {:?}: equal {equal}, different {differ}, missing {missing}",
        sample.len(), t.elapsed()
    );

    // Which keys are found? By the bucket the change log delivered them from, and by topic.
    let mut by: std::collections::BTreeMap<String, (u32, u32)> = Default::default();
    let mut examples = Vec::new();
    for b in &buckets {
        let keys: Vec<&Key> = view.rows.keys().filter(|k| view.bucket_of[*k] == *b).take(40).collect();
        for key in keys {
            let mut k = GenericRow::new(3);
            k.set_field(0, key.0.as_str());
            k.set_field(1, key.1.as_str());
            k.set_field(2, fluss::row::TimestampLtz::new(key.2));
            let found = lookuper.lookup(&k).await?.get_single_row()?.is_some();
            for group in [format!("bucket {b}"), format!("topic {}", key.1), format!("place_id length {:02}", key.0.len())] {
                let e = by.entry(group).or_default();
                if found { e.0 += 1 } else { e.1 += 1 }
            }
            if examples.len() < 6 {
                examples.push(format!("{key:?} bucket {b} found={found}"));
            }
        }
    }
    for (group, (found, missing)) in by {
        println!("  {group}: found {found}, missing {missing}");
    }
    examples.iter().for_each(|e| println!("  {e}"));

    println!("== concurrent lookups");
    let t = Instant::now();
    let mut set = tokio::task::JoinSet::new();
    for (key, _) in view.rows.iter().take(1000) {
        let mut l = table.new_lookup()?.create_lookuper()?;
        let key = key.clone();
        set.spawn(async move {
            let mut k = GenericRow::new(3);
            k.set_field(0, key.0.as_str());
            k.set_field(1, key.1.as_str());
            k.set_field(2, fluss::row::TimestampLtz::new(key.2));
            l.lookup(&k).await.and_then(|r| Ok(r.get_single_row()?.is_some()))
        });
    }
    let mut found = 0;
    while let Some(r) = set.join_next().await {
        if r.expect("task")? {
            found += 1;
        }
    }
    println!("  1000 concurrent lookups in {:?}: found {found}", t.elapsed());

    println!("== prefix lookup by place_id");
    match table.new_lookup()?.lookup_by(vec!["place_id".to_string()]).create_lookuper() {
        Ok(_) => println!("  lookuper created"),
        Err(e) => println!("  not possible: {e}"),
    }

    println!("== follow for {follow} s");
    let until = Instant::now() + Duration::from_secs(follow);
    let mut tick = Instant::now();
    while Instant::now() < until {
        let polled = scanner.poll(Duration::from_secs(1)).await?.into_records_by_buckets();
        if polled.is_empty() {
            if tick.elapsed() > Duration::from_secs(600) {
                println!("  [{} s] waiting, {} rows", started.elapsed().as_secs(), view.rows.len());
                tick = Instant::now();
            }
            continue;
        }
        let before = view.records;
        for (bucket, recs) in polled {
            view.apply(bucket.bucket_id(), recs)?;
        }
        println!(
            "  [{} s] {} new records; totals {:?}; {} rows; rss {} MB",
            started.elapsed().as_secs(), view.records - before, view.changes, view.rows.len(), rss_mb()
        );
    }
    println!("DONE");
    Ok(())
}
