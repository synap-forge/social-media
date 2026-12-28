//! The event types must match the Fluss tables in `schemas/fluss/` column for column: same names, same nullability,
//! compatible types. The DDL files are read from the repository, so a change on either side fails this test.

use event_model::codes::{AlertId, EventName, MagnitudeType, PlaceId, QuakeId};
use event_model::{
    AlertEvent, AlertLatest, BskyAccountDelete, BskyPost, BskyPostDelete, Certainty, MsgType,
    ObservationEvent, QuakeEvent, Severity, Timestamp, Urgency,
};
use serde::Serialize;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Debug)]
struct Column {
    sql_type: String,
    not_null: bool,
}

/// Reads the column list of a table from its DDL file (the same line shape `schemas/check-privacy.sh` reads).
fn ddl_columns(subdir: &str, table: &str) -> BTreeMap<String, Column> {
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "..",
        "schemas",
        "fluss",
        subdir,
        &format!("{table}.sql"),
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut columns = BTreeMap::new();
    for line in text.lines() {
        let Some(rest) = line.strip_prefix("  ") else {
            continue;
        };
        if rest.starts_with(' ') || rest.starts_with('-') || rest.starts_with("PRIMARY") {
            continue;
        }
        let code = rest
            .split("--")
            .next()
            .unwrap()
            .trim()
            .trim_end_matches(',');
        let mut parts = code.split_whitespace();
        let (Some(name), Some(sql_type)) = (parts.next(), parts.next()) else {
            continue;
        };
        if !name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
        {
            continue;
        }
        let not_null = code.contains("NOT NULL");
        let base = sql_type.split('(').next().unwrap().to_string();
        columns.insert(
            name.to_string(),
            Column {
                sql_type: base,
                not_null,
            },
        );
    }
    assert!(
        !columns.is_empty(),
        "no columns found in {}",
        path.display()
    );
    columns
}

fn object(value: &impl Serialize) -> serde_json::Map<String, Value> {
    match serde_json::to_value(value).unwrap() {
        Value::Object(map) => map,
        other => panic!("expected an object, got {other}"),
    }
}

/// `full` has every optional field set, `minimal` has none. Checks names, types and nullability against the DDL.
fn assert_matches(table: &str, subdir: &str, full: &impl Serialize, minimal: &impl Serialize) {
    let ddl = ddl_columns(subdir, table);
    let full = object(full);
    let minimal = object(minimal);

    let ddl_names: Vec<&String> = ddl.keys().collect();
    let rust_names: Vec<&String> = full
        .keys()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect();
    assert_eq!(
        ddl_names, rust_names,
        "column names of `{table}` differ between the DDL and the Rust type"
    );

    for (name, column) in &ddl {
        let value = &full[name];
        let ok = match column.sql_type.as_str() {
            "STRING" => value.is_string(),
            "INT" | "BIGINT" | "TIMESTAMP_LTZ" => value.is_i64(),
            "DOUBLE" => value.is_f64() || value.is_i64(),
            "BOOLEAN" => value.is_boolean(),
            "ARRAY<STRING>" => value.is_array(),
            other => panic!("`{table}.{name}` uses a type this test does not know: {other}"),
        };
        assert!(
            ok,
            "`{table}.{name}` is {} in the DDL but the Rust value is {value}",
            column.sql_type
        );
        if column.sql_type == "ARRAY<STRING>" {
            assert!(
                minimal[name].is_array(),
                "`{table}.{name}` is always a list, maybe empty"
            );
            continue;
        }
        let is_null_when_minimal = minimal[name].is_null();
        assert_eq!(
            is_null_when_minimal,
            !column.not_null,
            "`{table}.{name}`: NOT NULL in the DDL is {}, but the Rust field is {}",
            column.not_null,
            if is_null_when_minimal {
                "optional"
            } else {
                "required"
            }
        );
    }
}

fn t(ms: i64) -> Timestamp {
    Timestamp::from_millis(ms)
}

fn place() -> PlaceId {
    PlaceId::new("6173331").unwrap()
}

pub fn alert(full: bool) -> AlertEvent {
    AlertEvent {
        sent_time: t(1),
        ingest_time: t(2),
        alert_id: AlertId::new("urn:oid:2.49.0.1.124.1").unwrap(),
        place_id: place(),
        msg_type: MsgType::Alert,
        event: EventName::new("wind warning").unwrap(),
        severity: full.then_some(Severity::Severe),
        urgency: full.then_some(Urgency::Expected),
        certainty: full.then_some(Certainty::Likely),
        effective: full.then(|| t(3)),
        expires: full.then(|| t(4)),
    }
}

pub fn observation(full: bool) -> ObservationEvent {
    ObservationEvent {
        observed_at: t(1),
        ingest_time: t(2),
        place_id: place(),
        temperature_c: full.then_some(11.5),
        apparent_temperature_c: full.then_some(9.0),
        relative_humidity_pct: full.then_some(80),
        precipitation_mm: full.then_some(0.4),
        weather_code: full.then_some(61),
        pressure_hpa: full.then_some(1012.0),
        wind_speed_kmh: full.then_some(30.0),
        wind_gust_kmh: full.then_some(55.0),
        wind_direction_deg: full.then_some(270),
    }
}

pub fn quake(full: bool) -> QuakeEvent {
    QuakeEvent {
        event_time: t(1),
        updated_time: t(2),
        ingest_time: t(3),
        quake_id: QuakeId::new("us7000abcd").unwrap(),
        magnitude: full.then_some(4.6),
        magnitude_type: full.then(|| MagnitudeType::new("mww").unwrap()),
        depth_km: full.then_some(10.0),
        latitude: 49.28,
        longitude: -123.12,
        place_id: full.then(place),
        distance_km: full.then_some(12.5),
    }
}

#[test]
fn city_voices_events_match_their_tables() {
    let post = BskyPost {
        author_key: "a".into(),
        post_key: "p".into(),
        event_time: t(1),
        ingest_time: t(2),
        text: "snow".into(),
        langs: vec!["en".into()],
        hashtags: Vec::new(),
    };
    assert_matches("bsky_posts", "pk", &post, &post);
    let gone = BskyPostDelete {
        event_time: t(1),
        author_key: "a".into(),
        post_key: "p".into(),
    };
    assert_matches("bsky_post_deletes", "log", &gone, &gone);
    let account = BskyAccountDelete {
        event_time: t(1),
        author_key: "a".into(),
    };
    assert_matches("bsky_account_deletes", "log", &account, &account);
}

#[test]
fn alerts_match_the_table() {
    assert_matches("alerts", "log", &alert(true), &alert(false));
}

#[test]
fn alerts_latest_matches_the_table() {
    let now = t(0);
    let full = AlertLatest {
        is_active: true,
        ..alert(true).into_latest(now)
    };
    let minimal = alert(false).into_latest(now);
    assert_matches("alerts_latest", "pk", &full, &minimal);
}

#[test]
fn observations_match_both_tables() {
    assert_matches(
        "observations",
        "log",
        &observation(true),
        &observation(false),
    );
    assert_matches(
        "observations_latest",
        "pk",
        &observation(true),
        &observation(false),
    );
}

#[test]
fn quakes_match_both_tables() {
    assert_matches("quakes", "log", &quake(true), &quake(false));
    assert_matches("quakes_latest", "pk", &quake(true), &quake(false));
}
