//! The USGS GeoJSON summary feed (`.../feed/v1.0/summary/all_hour.geojson`) turned into quake events.
//!
//! Only numbers and codes are read: id, magnitude, magnitude type, origin time, update time and coordinates. The feed's
//! free-text `place` ("4 km WSW of Anza, CA") is not even deserialized. USGS data is public domain; see
//! `docs/spikes/usgs.md`.

use event_model::codes::{MagnitudeType, QuakeId};
use event_model::{QuakeEvent, Timestamp};
use extractor::Extractor;
use serde::Deserialize;

#[derive(Deserialize)]
struct Feed {
    features: Vec<Feature>,
}

#[derive(Deserialize)]
struct Feature {
    id: String,
    properties: Properties,
    geometry: Geometry,
}

#[derive(Deserialize)]
struct Properties {
    mag: Option<f64>,
    #[serde(rename = "magType")]
    mag_type: Option<String>,
    /// Origin time, milliseconds since the epoch.
    time: i64,
    /// Last update of this version, milliseconds since the epoch.
    updated: i64,
    /// `earthquake`, `quarry blast`, `explosion`, ...
    #[serde(rename = "type")]
    kind: Option<String>,
}

#[derive(Deserialize)]
struct Geometry {
    /// `[longitude, latitude, depth in km]`.
    coordinates: Vec<Option<f64>>,
}

#[derive(Debug)]
pub enum ParseError {
    /// Not JSON, or not the shape of the feed.
    Malformed(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ParseError::Malformed(why) => write!(f, "the feed could not be read: {why}"),
        }
    }
}

impl std::error::Error for ParseError {}

/// The events of one feed, and why the others were left out.
#[derive(Debug, Default)]
pub struct Parsed {
    pub quakes: Vec<QuakeEvent>,
    /// In the feed, whatever it is (earthquake or not).
    pub features: usize,
    /// Quarry blasts, explosions and the like.
    pub not_an_earthquake: usize,
    /// Below `min_quake_magnitude`.
    pub too_weak: usize,
    /// An id, a coordinate or a magnitude type that is not valid.
    pub invalid: usize,
}

/// Reads the feed. The result is every relevant earthquake in it, new or not; the caller decides what is new.
pub fn parse(
    body: &str,
    ingest_time: Timestamp,
    extractor: &Extractor,
) -> Result<Parsed, ParseError> {
    let feed: Feed =
        serde_json::from_str(body).map_err(|e| ParseError::Malformed(e.to_string()))?;
    let mut out = Parsed {
        features: feed.features.len(),
        ..Parsed::default()
    };
    for f in feed.features {
        if f.properties
            .kind
            .as_deref()
            .is_some_and(|k| k != "earthquake")
        {
            out.not_an_earthquake += 1;
            continue;
        }
        if !extractor.quake_is_relevant(f.properties.mag) {
            out.too_weak += 1;
            continue;
        }
        let (Some(Some(longitude)), Some(Some(latitude))) = (
            f.geometry.coordinates.first(),
            f.geometry.coordinates.get(1),
        ) else {
            out.invalid += 1;
            continue;
        };
        let (longitude, latitude) = (*longitude, *latitude);
        if !(-90.0..=90.0).contains(&latitude) || !(-180.0..=180.0).contains(&longitude) {
            out.invalid += 1;
            continue;
        }
        let Ok(quake_id) = QuakeId::new(&f.id) else {
            out.invalid += 1;
            continue;
        };
        // A missing magnitude type is fine; one that does not fit the code type is left out, not guessed.
        let magnitude_type = f
            .properties
            .mag_type
            .as_deref()
            .filter(|t| !t.is_empty())
            .and_then(|t| MagnitudeType::new(t.to_ascii_lowercase()).ok());
        let place = extractor.quake_place(latitude, longitude);
        out.quakes.push(QuakeEvent {
            event_time: Timestamp::from_millis(f.properties.time),
            updated_time: Timestamp::from_millis(f.properties.updated),
            ingest_time,
            quake_id,
            magnitude: f.properties.mag,
            magnitude_type,
            depth_km: f.geometry.coordinates.get(2).copied().flatten(),
            latitude,
            longitude,
            place_id: place.as_ref().map(|(id, _)| id.clone()),
            distance_km: place.map(|(_, km)| km),
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use watchlist::Data;

    fn data() -> Data {
        Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap()
    }

    fn feed(features: &str) -> String {
        format!(r#"{{"type":"FeatureCollection","features":[{features}]}}"#)
    }

    fn feature(id: &str, mag: &str, kind: &str, updated: i64, lon: f64, lat: f64) -> String {
        format!(
            r#"{{"type":"Feature","id":"{id}","properties":{{"mag":{mag},"place":"somewhere","time":1000,"updated":{updated},"type":"{kind}","magType":"ml"}},"geometry":{{"type":"Point","coordinates":[{lon},{lat},8.5]}}}}"#
        )
    }

    const NOW: Timestamp = Timestamp::from_millis(5_000);

    #[test]
    fn the_real_hour_feed_reads_and_weak_quakes_are_left_out() {
        let data = data();
        let ex = Extractor::new(&data);
        let body = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/usgs/all_hour.geojson"),
        )
        .unwrap();
        let p = parse(&body, NOW, &ex).unwrap();
        assert_eq!(p.features, 7);
        // Only the magnitude 4.9 event reaches the 2.5 threshold; the one at 2.1 and the weaker ones are too weak.
        assert_eq!(p.quakes.len(), 1, "{p:?}");
        assert_eq!(p.too_weak, 6);
        let q = &p.quakes[0];
        assert_eq!(q.quake_id.as_str(), "us7000u7n8");
        assert_eq!(q.magnitude, Some(4.9));
        assert_eq!(q.magnitude_type.as_ref().map(|t| t.as_str()), Some("mb"));
        assert!(q.depth_km.is_some());
        assert_eq!(q.ingest_time, NOW);
        assert!(q.updated_time >= q.event_time);
    }

    #[test]
    fn a_quake_near_a_tracked_place_is_linked_to_it() {
        let data = data();
        let ex = Extractor::new(&data);
        let body = feed(&feature("us1", "3.4", "earthquake", 2_000, -114.0, 51.1));
        let p = parse(&body, NOW, &ex).unwrap();
        let q = &p.quakes[0];
        assert!(
            q.place_id.is_some() && q.distance_km.is_some_and(|km| km < 50.0),
            "{q:?}"
        );
        let far = feed(&feature("us2", "3.4", "earthquake", 2_000, 0.0, 0.0));
        let q = &parse(&far, NOW, &ex).unwrap().quakes[0];
        assert!(q.place_id.is_none() && q.distance_km.is_none());
    }

    #[test]
    fn blasts_and_invalid_features_are_counted_and_skipped() {
        let data = data();
        let ex = Extractor::new(&data);
        let body = feed(
            &[
                feature("ok1", "3.0", "earthquake", 2_000, -114.0, 51.1),
                feature("blast1", "3.0", "quarry blast", 2_000, -114.0, 51.1),
                feature("bad id!", "3.0", "earthquake", 2_000, -114.0, 51.1),
                feature("lat1", "3.0", "earthquake", 2_000, -114.0, 91.0),
                feature("weak1", "1.0", "earthquake", 2_000, -114.0, 51.1),
            ]
            .join(","),
        );
        let p = parse(&body, NOW, &ex).unwrap();
        assert_eq!(p.features, 5);
        assert_eq!(p.quakes.len(), 1);
        assert_eq!((p.not_an_earthquake, p.invalid, p.too_weak), (1, 2, 1));
    }

    #[test]
    fn a_missing_magnitude_is_kept_and_an_odd_magnitude_type_is_dropped() {
        let data = data();
        let ex = Extractor::new(&data);
        let a = feature("nomag", "null", "earthquake", 2_000, -114.0, 51.1);
        let b = a.replace("nomag", "oddtype").replace("\"ml\"", "\"M W!\"");
        let p = parse(&feed(&format!("{a},{b}")), NOW, &ex).unwrap();
        assert_eq!(p.quakes.len(), 2);
        assert_eq!(p.quakes[0].magnitude, None);
        assert!(p.quakes[1].magnitude_type.is_none());
    }

    #[test]
    fn garbage_is_an_error_not_a_panic() {
        let data = data();
        let ex = Extractor::new(&data);
        assert!(parse("<html>maintenance</html>", NOW, &ex).is_err());
        assert!(parse("{}", NOW, &ex).is_err());
        assert!(parse(r#"{"features":[{"id":"x"}]}"#, NOW, &ex).is_err());
    }
}
