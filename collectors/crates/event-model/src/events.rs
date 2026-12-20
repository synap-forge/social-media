use crate::Timestamp;
use crate::codes::{AlertId, EventName, LanguageCode, MagnitudeType, PlaceId, QuakeId, TopicCode};
use serde::{Deserialize, Serialize};

/// A weather post that matched a watchlist place. Table `posts`.
///
/// This is all that is kept of a post. There is deliberately nothing to carry the text, the author, a link or a post id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PostEvent {
    /// When Jetstream saw the post.
    pub event_time: Timestamp,
    /// When the collector built this event.
    pub ingest_time: Timestamp,
    pub place_id: PlaceId,
    pub topic: TopicCode,
    pub lang: LanguageCode,
}

/// The CAP message type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum MsgType {
    Alert,
    Update,
    Cancel,
}

/// CAP severity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Severity {
    Extreme,
    Severe,
    Moderate,
    Minor,
    Unknown,
}

/// CAP urgency.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Urgency {
    Immediate,
    Expected,
    Future,
    Past,
    Unknown,
}

/// CAP certainty.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Certainty {
    Observed,
    Likely,
    Possible,
    Unlikely,
    Unknown,
}

/// One official alert message for one place. Table `alerts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertEvent {
    /// CAP `sent`.
    pub sent_time: Timestamp,
    pub ingest_time: Timestamp,
    pub alert_id: AlertId,
    pub place_id: PlaceId,
    pub msg_type: MsgType,
    pub event: EventName,
    pub severity: Option<Severity>,
    pub urgency: Option<Urgency>,
    pub certainty: Option<Certainty>,
    pub effective: Option<Timestamp>,
    pub expires: Option<Timestamp>,
}

impl AlertEvent {
    /// True if this alert still applies at `now`: it is not a cancel and has not expired.
    pub fn is_active(&self, now: Timestamp) -> bool {
        self.msg_type != MsgType::Cancel && self.expires.is_none_or(|expires| expires > now)
    }

    /// The row for `alerts_latest`: this message plus whether the alert is still active at `now`.
    pub fn into_latest(self, now: Timestamp) -> AlertLatest {
        let is_active = self.is_active(now);
        AlertLatest {
            alert: self,
            is_active,
        }
    }
}

/// The current state of an alert and place. Table `alerts_latest`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertLatest {
    #[serde(flatten)]
    pub alert: AlertEvent,
    pub is_active: bool,
}

/// Measured weather at a place. Tables `observations` and `observations_latest` (the same columns).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ObservationEvent {
    /// The observation time reported by the source.
    pub observed_at: Timestamp,
    pub ingest_time: Timestamp,
    pub place_id: PlaceId,
    pub temperature_c: Option<f64>,
    pub apparent_temperature_c: Option<f64>,
    pub relative_humidity_pct: Option<i32>,
    pub precipitation_mm: Option<f64>,
    /// WMO weather code.
    pub weather_code: Option<i32>,
    pub pressure_hpa: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
    pub wind_direction_deg: Option<i32>,
}

/// One version of an earthquake. Tables `quakes` and `quakes_latest` (the same columns).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QuakeEvent {
    /// Origin time.
    pub event_time: Timestamp,
    /// USGS `updated` of this version.
    pub updated_time: Timestamp,
    pub ingest_time: Timestamp,
    pub quake_id: QuakeId,
    pub magnitude: Option<f64>,
    pub magnitude_type: Option<MagnitudeType>,
    pub depth_km: Option<f64>,
    pub latitude: f64,
    pub longitude: f64,
    /// The nearest watchlist place within the configured distance, if any.
    pub place_id: Option<PlaceId>,
    pub distance_km: Option<f64>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn alert(msg_type: MsgType, expires: Option<i64>) -> AlertEvent {
        AlertEvent {
            sent_time: Timestamp::from_millis(1_000),
            ingest_time: Timestamp::from_millis(1_001),
            alert_id: AlertId::new("urn:oid:2.49.0.1.124.1").unwrap(),
            place_id: PlaceId::new("6173331").unwrap(),
            msg_type,
            event: EventName::new("wind warning").unwrap(),
            severity: Some(Severity::Moderate),
            urgency: None,
            certainty: None,
            effective: None,
            expires: expires.map(Timestamp::from_millis),
        }
    }

    #[test]
    fn an_alert_is_active_until_it_expires() {
        let now = Timestamp::from_millis(5_000);
        assert!(alert(MsgType::Alert, Some(6_000)).is_active(now));
        assert!(alert(MsgType::Update, None).is_active(now));
        assert!(!alert(MsgType::Alert, Some(5_000)).is_active(now));
        assert!(!alert(MsgType::Alert, Some(4_000)).is_active(now));
    }

    #[test]
    fn a_cancel_is_never_active() {
        let now = Timestamp::from_millis(5_000);
        assert!(!alert(MsgType::Cancel, Some(9_000)).is_active(now));
        assert!(!alert(MsgType::Cancel, None).is_active(now));
    }

    #[test]
    fn into_latest_keeps_the_message_and_sets_is_active() {
        let now = Timestamp::from_millis(5_000);
        let latest = alert(MsgType::Alert, Some(6_000)).into_latest(now);
        assert!(latest.is_active);
        assert_eq!(latest.alert.msg_type, MsgType::Alert);
        let cancelled = alert(MsgType::Cancel, None).into_latest(now);
        assert!(!cancelled.is_active);
    }

    #[test]
    fn events_round_trip_through_json() {
        let post = PostEvent {
            event_time: Timestamp::from_millis(10),
            ingest_time: Timestamp::from_millis(11),
            place_id: PlaceId::new("6173331").unwrap(),
            topic: TopicCode::new("wind").unwrap(),
            lang: LanguageCode::new("en").unwrap(),
        };
        let json = serde_json::to_string(&post).unwrap();
        assert_eq!(serde_json::from_str::<PostEvent>(&json).unwrap(), post);

        let a = alert(MsgType::Update, Some(7_000));
        let json = serde_json::to_string(&a).unwrap();
        assert_eq!(serde_json::from_str::<AlertEvent>(&json).unwrap(), a);

        let latest = a.into_latest(Timestamp::from_millis(1));
        let json = serde_json::to_string(&latest).unwrap();
        assert_eq!(serde_json::from_str::<AlertLatest>(&json).unwrap(), latest);
    }

    #[test]
    fn a_post_event_with_a_sentence_as_topic_cannot_be_read() {
        let json = r#"{"event_time":1,"ingest_time":2,"place_id":"6173331","topic":"the wind is crazy today","lang":"en"}"#;
        assert!(serde_json::from_str::<PostEvent>(json).is_err());
    }
}
