//! Live check of the writer against a real Fluss: `live smoke | burst <N> | soak <seconds>`.
//!
//! `FLUSS_BOOTSTRAP` is the bootstrap address (default `127.0.0.1:9123`), `FLUSS_DB` the database (default `wtest`).
//! Never point it at the real `social` database: it writes test rows that cannot be told apart from real ones.

use event_model::codes::{
    AlertId, EventName, LanguageCode, MagnitudeType, PlaceId, QuakeId, TopicCode,
};
use event_model::{
    AlertEvent, MsgType, ObservationEvent, PostEvent, QuakeEvent, Severity, Timestamp,
};
use fluss_writer::{Config, FlussSink, Record, Writer};
use std::time::{Duration, Instant};

fn post(n: i64, topic: &str) -> Record {
    Record::Post(PostEvent {
        event_time: Timestamp::from_millis(n),
        ingest_time: Timestamp::now(),
        place_id: PlaceId::new("6173331").unwrap(),
        topic: TopicCode::new(topic).unwrap(),
        lang: LanguageCode::new("en").unwrap(),
    })
}

fn alert(version: i64, msg_type: MsgType) -> Record {
    Record::Alert(AlertEvent {
        sent_time: Timestamp::from_millis(1_000 + version),
        ingest_time: Timestamp::now(),
        alert_id: AlertId::new("smoke-alert-1").unwrap(),
        place_id: PlaceId::new("6173331").unwrap(),
        msg_type,
        event: EventName::new("wind warning").unwrap(),
        severity: Some(Severity::Moderate),
        urgency: None,
        certainty: None,
        effective: None,
        expires: Some(Timestamp::from_millis(
            Timestamp::now().as_millis() + 3_600_000,
        )),
    })
}

fn observation(temp: f64) -> Record {
    Record::Observation(ObservationEvent {
        observed_at: Timestamp::now(),
        ingest_time: Timestamp::now(),
        place_id: PlaceId::new("6173331").unwrap(),
        temperature_c: Some(temp),
        apparent_temperature_c: None,
        relative_humidity_pct: Some(80),
        precipitation_mm: None,
        weather_code: Some(61),
        pressure_hpa: None,
        wind_speed_kmh: Some(30.0),
        wind_gust_kmh: None,
        wind_direction_deg: None,
    })
}

fn quake(magnitude: f64) -> Record {
    Record::Quake(QuakeEvent {
        event_time: Timestamp::from_millis(5_000),
        updated_time: Timestamp::now(),
        ingest_time: Timestamp::now(),
        quake_id: QuakeId::new("smokequake1").unwrap(),
        magnitude: Some(magnitude),
        magnitude_type: Some(MagnitudeType::new("mww").unwrap()),
        depth_km: Some(10.0),
        latitude: 49.28,
        longitude: -123.12,
        place_id: Some(PlaceId::new("6173331").unwrap()),
        distance_km: Some(12.5),
    })
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("smoke");
    let bootstrap = std::env::var("FLUSS_BOOTSTRAP").unwrap_or_else(|_| "127.0.0.1:9123".into());
    let database = std::env::var("FLUSS_DB").unwrap_or_else(|_| "wtest".into());
    println!("bootstrap={bootstrap} database={database} mode={mode}");
    let (writer, task) = Writer::spawn(FlussSink::new(bootstrap, database), Config::default());
    let reader = writer.metrics_reader();
    let started = Instant::now();
    let (mut sent, mut accepted) = (0u64, 0u64);
    let mut max_buffered = 0u64;
    match mode {
        "smoke" => {
            // Each of the three latest-state tables gets the same key twice; the second version must win.
            let records = [
                post(1, "smoke"),
                alert(1, MsgType::Alert),
                alert(2, MsgType::Cancel),
                observation(10.0),
                observation(11.0),
                quake(4.0),
                quake(4.6),
            ];
            for r in records {
                sent += 1;
                accepted += u64::from(writer.try_send(r));
            }
        }
        "burst" => {
            let n: i64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(100_000);
            for i in 0..n {
                sent += 1;
                accepted += u64::from(writer.try_send(post(10_000_000 + i, "burst")));
                max_buffered = max_buffered.max(reader.snapshot().buffered);
            }
        }
        "soak" => {
            let secs: u64 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(90);
            let end = Instant::now() + Duration::from_secs(secs);
            let mut tick = Instant::now();
            let mut i = 0i64;
            while Instant::now() < end {
                for _ in 0..20 {
                    sent += 1;
                    accepted += u64::from(writer.try_send(post(20_000_000 + i, "soak")));
                    i += 1;
                }
                max_buffered = max_buffered.max(reader.snapshot().buffered);
                if tick.elapsed() >= Duration::from_secs(5) {
                    let m = reader.snapshot();
                    println!(
                        "[{:>3}s] sent={sent} written={} dropped={} failed_flushes={} buffered={}",
                        started.elapsed().as_secs(),
                        m.written,
                        m.dropped,
                        m.failed_flushes,
                        m.buffered
                    );
                    tick = Instant::now();
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        other => {
            println!("unknown mode {other}");
            return;
        }
    }
    println!(
        "queued everything in {:?}; shutting down (flushes what is left)",
        started.elapsed()
    );
    drop(writer);
    task.await.unwrap();
    let m = reader.snapshot();
    println!(
        "DONE sent={sent} accepted={accepted} {m:?} max_buffered={max_buffered} total={:?}",
        started.elapsed()
    );
}
