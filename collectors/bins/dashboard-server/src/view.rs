//! The in-memory copy of the result tables that every request is answered from.

use std::collections::HashMap;

pub const HOUR_MS: i64 = 3_600_000;
/// How much history the page shows.
pub const KEEP_HOURS: i64 = 48;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableKind {
    Gap,
    Observations,
    Alerts,
    Quakes,
}

impl TableKind {
    pub const ALL: [TableKind; 4] = [Self::Gap, Self::Observations, Self::Alerts, Self::Quakes];

    pub fn table(self) -> &'static str {
        match self {
            Self::Gap => "gap_scores",
            Self::Observations => "observations_latest",
            Self::Alerts => "alerts_latest",
            Self::Quakes => "quakes_latest",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GapRow {
    pub place_id: String,
    pub topic: String,
    pub hour_ms: i64,
    pub posts: i64,
    pub zscore: Option<f64>,
    pub chatter_level: Option<i32>,
    pub alert_severity: i32,
    pub measured_severity: i32,
    pub gap: Option<i32>,
    pub verdict: String,
    pub lead_hours: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Observation {
    #[serde(skip)]
    pub place_id: String,
    pub observed_at_ms: i64,
    pub temperature_c: Option<f64>,
    pub apparent_temperature_c: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub weather_code: Option<i32>,
    pub wind_speed_kmh: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Alert {
    #[serde(skip)]
    pub alert_id: String,
    #[serde(skip)]
    pub place_id: String,
    pub event: String,
    pub severity: Option<String>,
    pub effective_ms: Option<i64>,
    pub expires_ms: Option<i64>,
    #[serde(skip)]
    pub is_active: bool,
}

impl Alert {
    /// `is_active` alone is not enough: it is only updated when a message arrives.
    pub fn active_at(&self, now_ms: i64) -> bool {
        self.is_active && self.expires_ms.is_none_or(|e| e > now_ms)
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Quake {
    pub quake_id: String,
    pub event_time_ms: i64,
    pub magnitude: Option<f64>,
    pub depth_km: Option<f64>,
    pub latitude: f64,
    pub longitude: f64,
    pub place_id: Option<String>,
    pub distance_km: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Gap(GapRow),
    Observation(Observation),
    Alert(Alert),
    Quake(Quake),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Put(Row),
    Delete(Row),
}

#[derive(Debug, Default)]
pub struct View {
    gaps: HashMap<(String, String, i64), GapRow>,
    observations: HashMap<String, Observation>,
    alerts: HashMap<(String, String), Alert>,
    quakes: HashMap<String, Quake>,
    loaded: HashMap<TableKind, bool>,
}

impl View {
    /// Replaces everything held for one table with a fresh copy.
    pub fn replace(&mut self, kind: TableKind, rows: Vec<Row>, now_ms: i64) {
        match kind {
            TableKind::Gap => self.gaps.clear(),
            TableKind::Observations => self.observations.clear(),
            TableKind::Alerts => self.alerts.clear(),
            TableKind::Quakes => self.quakes.clear(),
        }
        for row in rows {
            self.put(row);
        }
        self.trim(now_ms);
        self.loaded.insert(kind, true);
    }

    pub fn apply(&mut self, changes: Vec<Change>, now_ms: i64) {
        if changes.is_empty() {
            return;
        }
        for change in changes {
            match change {
                Change::Put(row) => self.put(row),
                Change::Delete(row) => self.delete(&row),
            }
        }
        self.trim(now_ms);
    }

    /// The table can no longer be followed: what is held stays, but is reported as stale.
    pub fn mark_stale(&mut self, kind: TableKind) {
        if let Some(current) = self.loaded.get_mut(&kind) {
            *current = false;
        }
    }

    /// Every table has been loaded at least once.
    pub fn ready(&self) -> bool {
        TableKind::ALL.iter().all(|k| self.loaded.contains_key(k))
    }

    pub fn stale(&self) -> bool {
        self.loaded.values().any(|current| !current)
    }

    fn put(&mut self, row: Row) {
        match row {
            Row::Gap(r) => {
                self.gaps
                    .insert((r.place_id.clone(), r.topic.clone(), r.hour_ms), r);
            }
            Row::Observation(r) => {
                self.observations.insert(r.place_id.clone(), r);
            }
            Row::Alert(r) => {
                self.alerts
                    .insert((r.alert_id.clone(), r.place_id.clone()), r);
            }
            Row::Quake(r) => {
                self.quakes.insert(r.quake_id.clone(), r);
            }
        }
    }

    fn delete(&mut self, row: &Row) {
        match row {
            Row::Gap(r) => {
                self.gaps
                    .remove(&(r.place_id.clone(), r.topic.clone(), r.hour_ms));
            }
            Row::Observation(r) => {
                self.observations.remove(&r.place_id);
            }
            Row::Alert(r) => {
                self.alerts
                    .remove(&(r.alert_id.clone(), r.place_id.clone()));
            }
            Row::Quake(r) => {
                self.quakes.remove(&r.quake_id);
            }
        }
    }

    /// Drops what the page no longer shows, so memory does not grow with the tables.
    fn trim(&mut self, now_ms: i64) {
        if let Some(latest) = self.latest_hour() {
            let oldest = latest - (KEEP_HOURS - 1) * HOUR_MS;
            self.gaps.retain(|_, r| r.hour_ms >= oldest);
        }
        self.alerts.retain(|_, a| a.active_at(now_ms));
        let oldest = now_ms - KEEP_HOURS * HOUR_MS;
        self.quakes.retain(|_, q| q.event_time_ms >= oldest);
    }

    /// The newest scored hour.
    pub fn latest_hour(&self) -> Option<i64> {
        self.gaps.values().map(|r| r.hour_ms).max()
    }

    pub fn gaps(&self) -> impl Iterator<Item = &GapRow> {
        self.gaps.values()
    }

    pub fn observation(&self, place_id: &str) -> Option<&Observation> {
        self.observations.get(place_id)
    }

    pub fn alerts(&self, place_id: &str, now_ms: i64) -> Vec<&Alert> {
        let mut found: Vec<&Alert> = self
            .alerts
            .values()
            .filter(|a| a.place_id == place_id && a.active_at(now_ms))
            .collect();
        found.sort_by(|a, b| (&a.event, &a.alert_id).cmp(&(&b.event, &b.alert_id)));
        found
    }

    /// Newest first.
    pub fn quakes(&self, now_ms: i64) -> Vec<&Quake> {
        let oldest = now_ms - KEEP_HOURS * HOUR_MS;
        let mut found: Vec<&Quake> = self
            .quakes
            .values()
            .filter(|q| q.event_time_ms >= oldest)
            .collect();
        found.sort_by(|a, b| (b.event_time_ms, &b.quake_id).cmp(&(a.event_time_ms, &a.quake_id)));
        found
    }
}
