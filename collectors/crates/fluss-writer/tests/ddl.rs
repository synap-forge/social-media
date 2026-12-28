//! The rows must match the Fluss tables in `schemas/fluss/` in column order, type and nullability.
//! The DDL files are read from the repository, so a change on either side fails this test.

use event_model::codes::{AlertId, EventName, MagnitudeType, PlaceId, QuakeId};
use event_model::{
    AlertEvent, BskyAccountDelete, BskyPost, BskyPostDelete, Certainty, MsgType, ObservationEvent,
    QuakeEvent, Severity, Timestamp, Urgency,
};
use fluss::row::Datum;
use fluss_writer::{Record, Table};
use std::path::PathBuf;

struct Column {
    name: String,
    sql_type: String,
    not_null: bool,
}

fn ddl_columns(table: Table) -> Vec<Column> {
    let dir = if table.is_upsert() { "pk" } else { "log" };
    let path: PathBuf = [
        env!("CARGO_MANIFEST_DIR"),
        "..",
        "..",
        "..",
        "schemas",
        "fluss",
        dir,
        &format!("{}.sql", table.name()),
    ]
    .iter()
    .collect();
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("cannot read {}: {e}", path.display()));
    let mut columns = Vec::new();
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
        columns.push(Column {
            name: name.to_string(),
            sql_type: sql_type.split('(').next().unwrap().to_string(),
            not_null: code.contains("NOT NULL"),
        });
    }
    assert!(!columns.is_empty(), "no columns in {}", path.display());
    columns
}

fn kind(datum: &Datum<'_>) -> &'static str {
    match datum {
        Datum::Null => "NULL",
        Datum::TimestampLtz(_) => "TIMESTAMP_LTZ",
        Datum::String(_) => "STRING",
        Datum::Float64(_) => "DOUBLE",
        Datum::Int32(_) => "INT",
        Datum::Bool(_) => "BOOLEAN",
        Datum::Array(_) => "ARRAY<STRING>",
        _ => "OTHER",
    }
}

fn t(ms: i64) -> Timestamp {
    Timestamp::from_millis(ms)
}

fn place() -> PlaceId {
    PlaceId::new("6173331").unwrap()
}

fn samples(full: bool) -> Vec<Record> {
    vec![
        Record::Alert(AlertEvent {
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
        }),
        Record::Observation(ObservationEvent {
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
        }),
        Record::Quake(QuakeEvent {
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
        }),
        Record::BskyPost(BskyPost {
            author_key: "a".into(),
            post_key: "p".into(),
            event_time: t(1),
            ingest_time: t(2),
            text: "snow".into(),
            langs: if full {
                vec!["en".to_string()]
            } else {
                Vec::new()
            },
            hashtags: if full {
                vec!["halifax".to_string()]
            } else {
                Vec::new()
            },
        }),
        Record::BskyPostDelete(BskyPostDelete {
            event_time: t(1),
            author_key: "a".into(),
            post_key: "p".into(),
        }),
        Record::BskyAccountDelete(BskyAccountDelete {
            event_time: t(1),
            author_key: "a".into(),
        }),
    ]
}

#[test]
fn rows_match_the_ddl_column_for_column() {
    let mut seen = std::collections::BTreeSet::new();
    for full in [true, false] {
        for record in samples(full) {
            for (table, row) in record.rows(t(100)) {
                seen.insert(table);
                let columns = ddl_columns(table);
                // A delete only needs the key columns; the rest of its row stays empty.
                if record.is_delete() && table.is_upsert() {
                    assert_eq!(row.len(), columns.len());
                    assert!(row[..2].iter().all(|v| kind(v) == "STRING"));
                    continue;
                }
                assert_eq!(
                    row.len(),
                    columns.len(),
                    "`{}`: {} values for {} columns",
                    table.name(),
                    row.len(),
                    columns.len()
                );
                for (pos, (value, column)) in row.iter().zip(&columns).enumerate() {
                    let actual = kind(value);
                    if actual == "NULL" {
                        assert!(
                            !column.not_null,
                            "`{}.{}` (position {pos}) is NOT NULL but the row has NULL",
                            table.name(),
                            column.name
                        );
                    } else {
                        assert_eq!(
                            actual,
                            column.sql_type,
                            "`{}.{}` (position {pos})",
                            table.name(),
                            column.name
                        );
                    }
                }
            }
        }
    }
    assert_eq!(seen.len(), Table::ALL.len(), "every table was exercised");
}

#[test]
fn values_land_in_the_right_columns() {
    // Position check by value, not only by type: the pk tables put their key first.
    let alert = match &samples(true)[0] {
        Record::Alert(a) => a.clone(),
        _ => unreachable!(),
    };
    let rows = Record::Alert(alert.clone()).rows(t(0));
    let (_, log) = &rows[0];
    let (_, latest) = &rows[1];
    assert_eq!(
        log[2],
        Datum::from("urn:oid:2.49.0.1.124.1".to_string()),
        "alerts.alert_id is third"
    );
    assert_eq!(
        latest[0],
        Datum::from("urn:oid:2.49.0.1.124.1".to_string()),
        "alerts_latest.alert_id is first"
    );
    // The alert expires at 4 ms: active at 0 ms, not active at 100 ms.
    assert_eq!(latest[11], Datum::from(true));
    let later = Record::Alert(alert).rows(t(100));
    assert_eq!(later[1].1[11], Datum::from(false));
}
