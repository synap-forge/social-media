//! What the dashboard shows, in the shapes the dashboard server sends (`collectors/bins/dashboard-server`).

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Envelope<T> {
    pub stale: bool,
    pub as_of_hour_ms: Option<i64>,
    pub data: T,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Place {
    pub id: String,
    pub name: String,
    pub country: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Spot {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
    pub verdict: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Status {
    pub verdict: Option<String>,
    pub topic: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Now {
    pub weather: Option<Weather>,
    pub alerts: Vec<Alert>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Weather {
    pub temperature_c: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Alert {
    pub event: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Hour {
    pub hour_ms: i64,
    pub alert: i32,
    pub measured: i32,
    pub posts: i64,
    pub chatter_level: Option<i32>,
    pub topics: Vec<Topic>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Topic {
    pub topic: String,
    pub posts: i64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Quake {
    pub event_time_ms: i64,
    pub magnitude: Option<f64>,
    pub depth_km: Option<f64>,
    pub latitude: f64,
    pub longitude: f64,
}

/// Posts per topic over the given hours, the busiest first.
pub fn posts_by_topic(hours: &[Hour]) -> Vec<(String, i64)> {
    let mut totals = std::collections::BTreeMap::<&str, i64>::new();
    for topic in hours.iter().flat_map(|h| &h.topics) {
        *totals.entry(&topic.topic).or_default() += topic.posts;
    }
    let mut found: Vec<(String, i64)> = totals
        .into_iter()
        .filter(|(_, posts)| *posts > 0)
        .map(|(topic, posts)| (topic.to_string(), posts))
        .collect();
    found.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found
}

/// `HH:00` (UTC) of a Unix time in milliseconds.
pub fn hour_label(ms: i64) -> String {
    format!("{:02}:00", ms.div_euclid(3_600_000).rem_euclid(24))
}

/// `HH:MM` (UTC) of a Unix time in milliseconds.
pub fn time_label(ms: i64) -> String {
    let minutes = ms.div_euclid(60_000).rem_euclid(24 * 60);
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read<T: serde::de::DeserializeOwned>(text: &str) -> T {
        serde_json::from_str(text).expect("a recorded server answer")
    }

    #[test]
    fn reads_what_the_server_sends() {
        let places: Vec<Place> = read(include_str!("../fixtures/places.json"));
        let world: Envelope<Vec<Spot>> = read(include_str!("../fixtures/world.json"));
        assert_eq!(places.len(), world.data.len());
        let lanes: Envelope<Vec<Hour>> = read(include_str!("../fixtures/lanes.json"));
        assert_eq!(lanes.data.len(), 48);
        let _: Envelope<Status> = read(include_str!("../fixtures/status.json"));
        let now: Envelope<Now> = read(include_str!("../fixtures/now.json"));
        assert!(now.data.weather.is_some());
        let quakes: Envelope<Vec<Quake>> = read(include_str!("../fixtures/quakes.json"));
        assert!(!quakes.data.is_empty());

        let topics = posts_by_topic(&lanes.data);
        assert!(topics.windows(2).all(|w| w[0].1 >= w[1].1));
        assert_eq!(
            topics.iter().map(|t| t.1).sum::<i64>(),
            lanes.data.iter().map(|h| h.posts).sum::<i64>()
        );
    }

    #[test]
    fn labels_times() {
        assert_eq!(hour_label(25 * 3_600_000 + 59_000), "01:00");
        assert_eq!(time_label(25 * 3_600_000 + 59 * 60_000), "01:59");
    }
}
