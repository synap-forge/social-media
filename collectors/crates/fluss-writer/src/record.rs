use event_model::{
    AlertEvent, AlertLatest, BskyAccountDelete, BskyPost, BskyPostDelete, ObservationEvent,
    QuakeEvent, Timestamp,
};
use fluss::metadata::DataTypes;
use fluss::row::Datum;
use fluss::row::TimestampLtz;
use fluss::row::binary_array::FlussArrayWriter;

/// One normalized event to write. Alerts, observations and quakes go to a log table and to a latest-state table.
#[derive(Debug, Clone, PartialEq)]
pub enum Record {
    Alert(AlertEvent),
    Observation(ObservationEvent),
    Quake(QuakeEvent),
    BskyPost(BskyPost),
    BskyPostDelete(BskyPostDelete),
    BskyAccountDelete(BskyAccountDelete),
}

/// A Fluss table in the `social` database.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Table {
    Alerts,
    AlertsLatest,
    Observations,
    ObservationsLatest,
    Quakes,
    QuakesLatest,
    BskyPosts,
    BskyPostDeletes,
    BskyAccountDeletes,
}

impl Table {
    pub const ALL: [Table; 9] = [
        Table::Alerts,
        Table::AlertsLatest,
        Table::Observations,
        Table::ObservationsLatest,
        Table::Quakes,
        Table::QuakesLatest,
        Table::BskyPosts,
        Table::BskyPostDeletes,
        Table::BskyAccountDeletes,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Table::Alerts => "alerts",
            Table::AlertsLatest => "alerts_latest",
            Table::Observations => "observations",
            Table::ObservationsLatest => "observations_latest",
            Table::Quakes => "quakes",
            Table::QuakesLatest => "quakes_latest",
            Table::BskyPosts => "bsky_posts",
            Table::BskyPostDeletes => "bsky_post_deletes",
            Table::BskyAccountDeletes => "bsky_account_deletes",
        }
    }

    /// Primary-key tables are written with upsert, log tables with append.
    pub fn is_upsert(self) -> bool {
        matches!(
            self,
            Table::AlertsLatest
                | Table::ObservationsLatest
                | Table::QuakesLatest
                | Table::BskyPosts
        )
    }
}

type Row<'a> = Vec<Datum<'a>>;

fn ts<'a>(t: Timestamp) -> Datum<'a> {
    Datum::TimestampLtz(TimestampLtz::new(t.as_millis()))
}

fn opt_ts<'a>(t: Option<Timestamp>) -> Datum<'a> {
    t.map_or(Datum::Null, ts)
}

fn opt_f64<'a>(v: Option<f64>) -> Datum<'a> {
    v.map_or(Datum::Null, Datum::from)
}

fn opt_i32<'a>(v: Option<i32>) -> Datum<'a> {
    v.map_or(Datum::Null, Datum::from)
}

fn name<T: std::fmt::Debug>(v: &T) -> String {
    format!("{v:?}")
}

/// An `ARRAY<STRING>` value.
fn strings(values: &[String]) -> Datum<'static> {
    let mut array = FlussArrayWriter::new(values.len(), &DataTypes::string());
    for (pos, value) in values.iter().enumerate() {
        array.write_string(pos, value);
    }
    // Completing only checks the bytes the writer itself laid out.
    Datum::Array(array.complete().expect("a string array is well formed"))
}

impl Record {
    /// Whether the rows of the primary-key tables are to be deleted rather than upserted.
    pub fn is_delete(&self) -> bool {
        matches!(self, Record::BskyPostDelete(_))
    }

    /// The rows this record produces, in the column order of the DDL in `schemas/fluss/` (`tests/ddl.rs` checks it).
    ///
    /// `now` decides `is_active` of an alert.
    pub fn rows(&self, now: Timestamp) -> Vec<(Table, Vec<Datum<'static>>)> {
        match self {
            Record::Alert(a) => {
                let latest = a.clone().into_latest(now);
                vec![
                    (Table::Alerts, alert_row(a)),
                    (Table::AlertsLatest, alert_latest_row(&latest)),
                ]
            }
            Record::Observation(o) => {
                vec![
                    (Table::Observations, observation_row(o, false)),
                    (Table::ObservationsLatest, observation_row(o, true)),
                ]
            }
            Record::Quake(q) => vec![
                (Table::Quakes, quake_row(q, false)),
                (Table::QuakesLatest, quake_row(q, true)),
            ],
            Record::BskyPost(p) => vec![(
                Table::BskyPosts,
                vec![
                    text_owned(&p.author_key),
                    text_owned(&p.post_key),
                    ts(p.event_time),
                    ts(p.ingest_time),
                    text_owned(&p.text),
                    strings(&p.langs),
                    strings(&p.hashtags),
                ],
            )],
            Record::BskyPostDelete(d) => vec![
                // The key of the row to delete; the other columns are not read.
                (
                    Table::BskyPosts,
                    vec![
                        text_owned(&d.author_key),
                        text_owned(&d.post_key),
                        Datum::Null,
                        Datum::Null,
                        Datum::Null,
                        Datum::Null,
                        Datum::Null,
                    ],
                ),
                (
                    Table::BskyPostDeletes,
                    vec![
                        ts(d.event_time),
                        text_owned(&d.author_key),
                        text_owned(&d.post_key),
                    ],
                ),
            ],
            Record::BskyAccountDelete(d) => vec![(
                Table::BskyAccountDeletes,
                vec![ts(d.event_time), text_owned(&d.author_key)],
            )],
        }
    }
}

fn text_owned(s: &str) -> Datum<'static> {
    Datum::from(s.to_string())
}

fn opt_text_owned(s: Option<String>) -> Datum<'static> {
    s.map_or(Datum::Null, Datum::from)
}

fn alert_tail(a: &AlertEvent) -> Row<'static> {
    vec![
        opt_text_owned(a.severity.map(|v| name(&v))),
        opt_text_owned(a.urgency.map(|v| name(&v))),
        opt_text_owned(a.certainty.map(|v| name(&v))),
        opt_ts(a.effective),
        opt_ts(a.expires),
    ]
}

fn alert_row(a: &AlertEvent) -> Row<'static> {
    let mut row = vec![
        ts(a.sent_time),
        ts(a.ingest_time),
        text_owned(a.alert_id.as_str()),
        text_owned(a.place_id.as_str()),
        text_owned(&name(&a.msg_type)),
        text_owned(a.event.as_str()),
    ];
    row.extend(alert_tail(a));
    row
}

fn alert_latest_row(l: &AlertLatest) -> Row<'static> {
    let a = &l.alert;
    let mut row = vec![
        text_owned(a.alert_id.as_str()),
        text_owned(a.place_id.as_str()),
        ts(a.sent_time),
        ts(a.ingest_time),
        text_owned(&name(&a.msg_type)),
        text_owned(a.event.as_str()),
    ];
    row.extend(alert_tail(a));
    row.push(Datum::from(l.is_active));
    row
}

fn observation_row(o: &ObservationEvent, key_first: bool) -> Row<'static> {
    let mut head = vec![ts(o.observed_at), ts(o.ingest_time)];
    let place = text_owned(o.place_id.as_str());
    let mut row = if key_first {
        let mut r = vec![place];
        r.append(&mut head);
        r
    } else {
        head.push(place);
        head
    };
    row.extend([
        opt_f64(o.temperature_c),
        opt_f64(o.apparent_temperature_c),
        opt_i32(o.relative_humidity_pct),
        opt_f64(o.precipitation_mm),
        opt_i32(o.weather_code),
        opt_f64(o.pressure_hpa),
        opt_f64(o.wind_speed_kmh),
        opt_f64(o.wind_gust_kmh),
        opt_i32(o.wind_direction_deg),
    ]);
    row
}

fn quake_row(q: &QuakeEvent, key_first: bool) -> Row<'static> {
    let mut times = vec![ts(q.event_time), ts(q.updated_time), ts(q.ingest_time)];
    let id = text_owned(q.quake_id.as_str());
    let mut row = if key_first {
        let mut r = vec![id];
        r.append(&mut times);
        r
    } else {
        times.push(id);
        times
    };
    row.extend([
        opt_f64(q.magnitude),
        opt_text_owned(q.magnitude_type.as_ref().map(|m| m.as_str().to_string())),
        opt_f64(q.depth_km),
        Datum::from(q.latitude),
        Datum::from(q.longitude),
        opt_text_owned(q.place_id.as_ref().map(|p| p.as_str().to_string())),
        opt_f64(q.distance_km),
    ]);
    row
}
