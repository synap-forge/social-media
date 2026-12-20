//! Throwaway spike for task #330: can fluss-rs write to our Fluss server?
//! Modes: `smoke` (10 appends + 10 upserts, read both back) and `burst <N>` (N appends).
//! Env: FLUSS_BOOTSTRAP (default 127.0.0.1:9123).
use fluss::client::{EARLIEST_OFFSET, FlussConnection};
use fluss::config::Config;
use fluss::error::Result;
use fluss::metadata::{DataTypes, Schema, TableDescriptor, TablePath};
use fluss::row::{DataGetters, GenericRow};
use std::time::{Duration, Instant};

const DB: &str = "spike";

async fn ensure_tables(conn: &FlussConnection) -> Result<(TablePath, TablePath)> {
    let admin = conn.get_admin()?;
    admin.create_database(DB, None, true).await?;
    let log = TablePath::new(DB, "events");
    let kv = TablePath::new(DB, "latest");
    let log_desc = TableDescriptor::builder()
        .schema(
            Schema::builder()
                .column("id", DataTypes::int())
                .column("ts", DataTypes::bigint())
                .column("topic", DataTypes::string())
                .build()?,
        )
        .build()?;
    admin.create_table(&log, &log_desc, true).await?;
    let kv_desc = TableDescriptor::builder()
        .schema(
            Schema::builder()
                .column("id", DataTypes::int())
                .column("msg", DataTypes::string())
                .primary_key(vec!["id"])?
                .build()?,
        )
        .build()?;
    admin.create_table(&kv, &kv_desc, true).await?;
    Ok((log, kv))
}

async fn count_log(conn: &FlussConnection, log: &TablePath, want: usize) -> Result<usize> {
    let table = conn.get_table(log).await?;
    let buckets = table.get_table_info().get_num_buckets();
    let scanner = table.new_scan().create_log_scanner()?;
    for b in 0..buckets {
        scanner.subscribe(b, EARLIEST_OFFSET).await?;
    }
    let mut seen = 0usize;
    let deadline = Instant::now() + Duration::from_secs(20);
    while seen < want && Instant::now() < deadline {
        let recs = scanner.poll(Duration::from_secs(1)).await?;
        for r in recs {
            let _ = r.row().get_int(0)?;
            seen += 1;
        }
    }
    println!("log scan: {seen} rows from {buckets} buckets");
    Ok(seen)
}

#[tokio::main]
async fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("smoke");
    let mut config = Config::default();
    config.bootstrap_servers = std::env::var("FLUSS_BOOTSTRAP").unwrap_or("127.0.0.1:9123".into());
    println!("bootstrap = {}", config.bootstrap_servers);
    let t0 = Instant::now();
    let conn = FlussConnection::new(config).await?;
    println!("connected in {:?}", t0.elapsed());
    let (log, kv) = ensure_tables(&conn).await?;
    println!("tables ready in {:?}", t0.elapsed());

    match mode {
        "smoke" => {
            let log_t = conn.get_table(&log).await?;
            let w = log_t.new_append()?.create_writer()?;
            for i in 0..10i32 {
                let mut r = GenericRow::new(3);
                r.set_field(0, i);
                r.set_field(1, 1_700_000_000i64 + i as i64);
                r.set_field(2, "smoke");
                w.append(&r)?;
            }
            w.flush().await?;
            println!("appended 10 rows");

            let kv_t = conn.get_table(&kv).await?;
            let uw = kv_t.new_upsert()?.create_writer()?;
            for i in 0..10i32 {
                let val = format!("v1-{i}");
                let mut r = GenericRow::new(2);
                r.set_field(0, i);
                r.set_field(1, val.as_str());
                uw.upsert(&r)?;
            }
            // second pass changes the value: the primary key must keep one row per id
            for i in 0..10i32 {
                let val = format!("v2-{i}");
                let mut r = GenericRow::new(2);
                r.set_field(0, i);
                r.set_field(1, val.as_str());
                uw.upsert(&r)?;
            }
            uw.flush().await?;
            println!("upserted 10 keys twice");

            let mut lk = kv_t.new_lookup()?.create_lookuper()?;
            let mut ok = 0;
            for i in 0..10i32 {
                let mut key = GenericRow::new(1);
                key.set_field(0, i);
                if let Some(row) = lk.lookup(&key).await?.get_single_row()? {
                    if row.get_string(1)? == format!("v2-{i}") {
                        ok += 1;
                    }
                }
            }
            println!("lookup: {ok}/10 keys return the second value");
            count_log(&conn, &log, 10).await?;
        }
        "burst" => {
            let n: i32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(50_000);
            let log_t = conn.get_table(&log).await?;
            let w = log_t.new_append()?.create_writer()?;
            let t = Instant::now();
            for i in 0..n {
                let mut r = GenericRow::new(3);
                r.set_field(0, i);
                r.set_field(1, 1_700_000_000i64 + i as i64);
                r.set_field(2, "burst");
                w.append(&r)?;
            }
            println!("queued {n} rows in {:?}", t.elapsed());
            w.flush().await?;
            let el = t.elapsed();
            println!("flushed {n} rows in {:?} ({:.0} rows/s)", el, n as f64 / el.as_secs_f64());
        }
        "soak" => {
            // Continuous small batches for N seconds; report errors and recoveries, count acked rows.
            let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(90);
            let end = Instant::now() + Duration::from_secs(secs);
            let mut next: i32 = 1_000_000; // distinct id range for this run
            let (mut acked, mut errs, mut last_ok) = (0usize, 0usize, true);
            let mut table = conn.get_table(&log).await?;
            let mut w = table.new_append()?.create_writer()?;
            let mut tick = Instant::now();
            while Instant::now() < end {
                let start = next;
                let mut queued = 0;
                let mut res: Result<()> = Ok(());
                for _ in 0..20 {
                    let mut r = GenericRow::new(3);
                    r.set_field(0, next);
                    r.set_field(1, 1_700_000_000i64 + next as i64);
                    r.set_field(2, "soak");
                    next += 1;
                    match w.append(&r) { Ok(_) => queued += 1, Err(e) => { res = Err(e); break; } }
                }
                if res.is_ok() {
                    res = tokio::time::timeout(Duration::from_secs(30), w.flush()).await
                        .unwrap_or_else(|_| Err(fluss::error::Error::UnexpectedError {
                            message: "flush timed out after 30s".into(), source: None }));
                }
                match res {
                    Ok(()) => { acked += queued; if !last_ok { println!("[{:>3}s] RECOVERED", t0.elapsed().as_secs()); last_ok = true; } }
                    Err(e) => {
                        errs += 1;
                        println!("[{:>3}s] ERROR batch starting {start}: {e}", t0.elapsed().as_secs());
                        last_ok = false;
                        // fresh table handle and writer, then keep going
                        if let Ok(t) = conn.get_table(&log).await { table = t; }
                        if let Ok(nw) = table.new_append().and_then(|a| a.create_writer()) { w = nw; }
                        tokio::time::sleep(Duration::from_millis(500)).await;
                    }
                }
                if tick.elapsed() >= Duration::from_secs(5) {
                    println!("[{:>3}s] acked={acked} errors={errs}", t0.elapsed().as_secs());
                    tick = Instant::now();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
            println!("SOAK DONE acked={acked} errors={errs} ids {}..{}", 1_000_000, next - 1);
        }
        other => println!("unknown mode {other}"),
    }
    Ok(())
}
