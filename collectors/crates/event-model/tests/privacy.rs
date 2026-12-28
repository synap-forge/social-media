//! No field of any event may look like it holds text, a handle, a DID, a link, an IP address or a post id.
//! The same word list as `schemas/check-privacy.sh`, applied to the Rust side. City voices events are the exception:
//! they carry post text and an author fingerprint, and nothing else of that kind.

mod schema_samples {
    // The samples are built in tests/schema.rs; repeat the few lines needed here instead of sharing a module,
    // so each test file stays independent.
    use event_model::codes::*;
    use event_model::*;

    pub fn all_events() -> Vec<serde_json::Value> {
        let t = Timestamp::from_millis(1);
        let place = PlaceId::new("6173331").unwrap();
        let alert = AlertEvent {
            sent_time: t,
            ingest_time: t,
            alert_id: AlertId::new("a1").unwrap(),
            place_id: place.clone(),
            msg_type: MsgType::Alert,
            event: EventName::new("wind warning").unwrap(),
            severity: Some(Severity::Minor),
            urgency: Some(Urgency::Future),
            certainty: Some(Certainty::Possible),
            effective: Some(t),
            expires: Some(t),
        };
        vec![
            serde_json::to_value(alert.clone()).unwrap(),
            serde_json::to_value(alert.into_latest(t)).unwrap(),
            serde_json::to_value(ObservationEvent {
                observed_at: t,
                ingest_time: t,
                place_id: place.clone(),
                temperature_c: Some(1.0),
                apparent_temperature_c: Some(1.0),
                relative_humidity_pct: Some(1),
                precipitation_mm: Some(1.0),
                weather_code: Some(1),
                pressure_hpa: Some(1.0),
                wind_speed_kmh: Some(1.0),
                wind_gust_kmh: Some(1.0),
                wind_direction_deg: Some(1),
            })
            .unwrap(),
            serde_json::to_value(QuakeEvent {
                event_time: t,
                updated_time: t,
                ingest_time: t,
                quake_id: QuakeId::new("q1").unwrap(),
                magnitude: Some(1.0),
                magnitude_type: Some(MagnitudeType::new("ml").unwrap()),
                depth_km: Some(1.0),
                latitude: 1.0,
                longitude: 1.0,
                place_id: Some(place),
                distance_km: Some(1.0),
            })
            .unwrap(),
        ]
    }
}

const FORBIDDEN: &[&str] = &[
    "text", "handle", "did", "ip", "content", "body", "author", "username", "user", "email",
    "comment", "message", "uri", "url", "rkey", "cid", "link",
];

#[test]
fn no_field_name_looks_like_text_a_handle_a_did_an_ip_or_a_post_id() {
    let mut checked = 0;
    for event in schema_samples::all_events() {
        for name in event.as_object().unwrap().keys() {
            for word in name.split('_') {
                assert!(
                    !FORBIDDEN.contains(&word),
                    "field `{name}` contains the forbidden word `{word}`"
                );
            }
            checked += 1;
        }
    }
    assert!(
        checked > 25,
        "the test looked at too few fields ({checked})"
    );
}

#[test]
fn the_forbidden_word_check_would_catch_a_bad_field() {
    for bad in [
        "post_text",
        "author_did",
        "client_ip",
        "handle",
        "post_id_uri",
    ] {
        assert!(
            bad.split('_').any(|w| FORBIDDEN.contains(&w)),
            "{bad} should be flagged"
        );
    }
    for good in ["place_id", "precipitation_mm", "lang", "topic"] {
        assert!(
            !good.split('_').any(|w| FORBIDDEN.contains(&w)),
            "{good} should pass"
        );
    }
}

#[test]
fn city_voices_events_carry_only_text_and_fingerprints() {
    use event_model::{BskyPost, Timestamp};
    let t = Timestamp::from_millis(1);
    let post = serde_json::to_value(BskyPost {
        author_key: "a".into(),
        post_key: "p".into(),
        event_time: t,
        ingest_time: t,
        text: "snow".into(),
        langs: Vec::new(),
        hashtags: Vec::new(),
    })
    .unwrap();
    let sensitive: Vec<&String> = post
        .as_object()
        .unwrap()
        .keys()
        .filter(|name| name.split('_').any(|w| FORBIDDEN.contains(&w)))
        .collect();
    assert_eq!(sensitive, ["author_key", "text"]);
}
