//! The Open-Meteo forecast API, `current=` variables: building the request and mapping the answer to events.
//!
//! The values are Open-Meteo's 15-minute **model** conditions for the grid cell around the point, not readings from a
//! weather station. They are stored as `ObservationEvent` all the same; the page must not call them measurements.

use event_model::{ObservationEvent, Timestamp};
use serde::Deserialize;
use std::fmt;
use watchlist::Place;

/// The nine `current` variables. Nine stays under the ten that count as one call per place.
pub const VARIABLES: &str = "temperature_2m,apparent_temperature,relative_humidity_2m,precipitation,weather_code,pressure_msl,wind_speed_10m,wind_gusts_10m,wind_direction_10m";

/// How far the returned point may be from the requested one (the API snaps to its grid).
const MAX_SNAP_DEGREES: f64 = 0.5;

/// One request for `places`, in order. UTC times as unix seconds, metric units.
pub fn build_url(base: &str, places: &[&Place]) -> String {
    let join = |f: fn(&Place) -> f64| {
        places
            .iter()
            .map(|p| f(p).to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    format!(
        "{base}?latitude={}&longitude={}&current={VARIABLES}&timeformat=unixtime&timezone=GMT&wind_speed_unit=kmh&temperature_unit=celsius&precipitation_unit=mm",
        join(|p| p.latitude),
        join(|p| p.longitude)
    )
}

#[derive(Debug, PartialEq)]
pub enum ParseError {
    /// The API answered with `{"error": true, "reason": ...}`.
    Api(String),
    /// Not the JSON shape we expect.
    Malformed(String),
    /// A different number of locations than we asked for.
    CountMismatch { expected: usize, got: usize },
    /// A returned location is far from the requested place, so the order may have been lost.
    WrongLocation { place_id: String },
}

impl fmt::Display for ParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::Api(reason) => write!(f, "the API reported an error: {reason}"),
            ParseError::Malformed(e) => write!(f, "unexpected response: {e}"),
            ParseError::CountMismatch { expected, got } => {
                write!(f, "asked for {expected} locations, got {got}")
            }
            ParseError::WrongLocation { place_id } => {
                write!(f, "location for place {place_id} is not where we asked")
            }
        }
    }
}

impl std::error::Error for ParseError {}

#[derive(Deserialize)]
struct ApiError {
    #[allow(dead_code)]
    error: bool,
    reason: String,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Body {
    Many(Vec<Location>),
    One(Box<Location>),
}

#[derive(Deserialize)]
struct Location {
    latitude: f64,
    longitude: f64,
    current: Option<Current>,
}

#[derive(Deserialize)]
struct Current {
    time: i64,
    temperature_2m: Option<f64>,
    apparent_temperature: Option<f64>,
    relative_humidity_2m: Option<f64>,
    precipitation: Option<f64>,
    weather_code: Option<f64>,
    pressure_msl: Option<f64>,
    wind_speed_10m: Option<f64>,
    wind_gusts_10m: Option<f64>,
    wind_direction_10m: Option<f64>,
}

/// What a response held.
#[derive(Debug, Default)]
pub struct Parsed {
    pub observations: Vec<ObservationEvent>,
    /// Locations without a `current` block.
    pub missing: usize,
    /// Values outside any physical range, dropped (the rest of the observation is kept).
    pub implausible: usize,
}

/// Keeps a value only if it is inside `range`; counts the ones that are not.
fn within(
    value: Option<f64>,
    range: std::ops::RangeInclusive<f64>,
    dropped: &mut usize,
) -> Option<f64> {
    match value {
        Some(v) if v.is_finite() && range.contains(&v) => Some(v),
        Some(_) => {
            *dropped += 1;
            None
        }
        None => None,
    }
}

/// Maps a response for `places` (in request order) to events. `ingest_time` is when we received it.
pub fn parse(body: &str, places: &[&Place], ingest_time: Timestamp) -> Result<Parsed, ParseError> {
    if let Ok(e) = serde_json::from_str::<ApiError>(body) {
        return Err(ParseError::Api(e.reason));
    }
    let locations = match serde_json::from_str::<Body>(body)
        .map_err(|e| ParseError::Malformed(e.to_string()))?
    {
        Body::Many(list) => list,
        Body::One(one) => vec![*one],
    };
    if locations.len() != places.len() {
        return Err(ParseError::CountMismatch {
            expected: places.len(),
            got: locations.len(),
        });
    }
    let mut parsed = Parsed::default();
    for (place, location) in places.iter().zip(locations) {
        if (location.latitude - place.latitude).abs() > MAX_SNAP_DEGREES
            || (location.longitude - place.longitude).abs() > MAX_SNAP_DEGREES
        {
            return Err(ParseError::WrongLocation {
                place_id: place.id.to_string(),
            });
        }
        let Some(c) = location.current else {
            parsed.missing += 1;
            continue;
        };
        let d = &mut parsed.implausible;
        let whole = |v: Option<f64>| v.map(|x| x.round() as i32);
        parsed.observations.push(ObservationEvent {
            observed_at: Timestamp::from_millis(c.time.saturating_mul(1000)),
            ingest_time,
            place_id: place.id.clone(),
            temperature_c: within(c.temperature_2m, -100.0..=70.0, d),
            apparent_temperature_c: within(c.apparent_temperature, -120.0..=90.0, d),
            relative_humidity_pct: whole(within(c.relative_humidity_2m, 0.0..=100.0, d)),
            precipitation_mm: within(c.precipitation, 0.0..=500.0, d),
            weather_code: whole(within(c.weather_code, 0.0..=99.0, d)),
            pressure_hpa: within(c.pressure_msl, 800.0..=1100.0, d),
            wind_speed_kmh: within(c.wind_speed_10m, 0.0..=500.0, d),
            wind_gust_kmh: within(c.wind_gusts_10m, 0.0..=500.0, d),
            wind_direction_deg: whole(within(c.wind_direction_10m, 0.0..=360.0, d)),
        });
    }
    Ok(parsed)
}

#[cfg(test)]
mod tests {
    use super::*;
    use event_model::codes::PlaceId;
    use std::path::{Path, PathBuf};
    use watchlist::Data;

    fn place_ids(observations: &[ObservationEvent]) -> Vec<PlaceId> {
        observations.iter().map(|o| o.place_id.clone()).collect()
    }

    fn fixture(name: &str) -> String {
        let path: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "fixtures",
            "open-meteo",
            name,
        ]
        .iter()
        .collect();
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()))
    }

    fn data() -> Data {
        Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap()
    }

    fn places(d: &Data) -> Vec<&Place> {
        d.places.iter().collect()
    }

    fn now() -> Timestamp {
        Timestamp::from_millis(1_800_000_000_000)
    }

    #[test]
    fn the_url_lists_every_place_in_order_with_nine_variables() {
        let d = data();
        let p = places(&d);
        let url = build_url("https://api.open-meteo.com/v1/forecast", &p);
        assert!(
            url.starts_with("https://api.open-meteo.com/v1/forecast?latitude=49.24966,43.70011,"),
            "{url}"
        );
        assert!(url.contains("&longitude=-123.11934,-79.4163,"));
        assert!(url.contains("&timeformat=unixtime&timezone=GMT&wind_speed_unit=kmh"));
        assert_eq!(VARIABLES.split(',').count(), 9);
        assert_eq!(url.matches("latitude=").count(), 1);
    }

    #[test]
    fn maps_the_real_eleven_place_response() {
        let d = data();
        let p = places(&d);
        let parsed = parse(&fixture("forecast-11-places.json"), &p, now()).unwrap();
        assert_eq!(parsed.observations.len(), 11);
        assert_eq!((parsed.missing, parsed.implausible), (0, 0));
        assert_eq!(
            place_ids(&parsed.observations),
            p.iter().map(|x| x.id.clone()).collect::<Vec<_>>()
        );
        let first = &parsed.observations[0];
        assert_eq!(first.place_id.as_str(), "6173331", "Vancouver is first");
        assert_eq!(first.temperature_c, Some(3.0));
        assert_eq!(first.apparent_temperature_c, Some(-0.7));
        assert_eq!(first.relative_humidity_pct, Some(92));
        assert_eq!(first.weather_code, Some(3));
        assert_eq!(first.pressure_hpa, Some(1013.6));
        assert_eq!(first.wind_gust_kmh, Some(25.2));
        assert_eq!(first.wind_direction_deg, Some(142));
        assert_eq!(
            first.observed_at.as_millis(),
            1_797_746_400_000,
            "unix seconds become milliseconds"
        );
        assert_eq!(first.ingest_time, now());
        // Every value of every place was present and plausible.
        for o in &parsed.observations {
            assert!(
                o.temperature_c.is_some() && o.wind_speed_kmh.is_some() && o.pressure_hpa.is_some()
            );
        }
    }

    #[test]
    fn a_single_location_comes_back_as_an_object() {
        let d = data();
        let one = [d.places.iter().next().unwrap()];
        let parsed = parse(&fixture("forecast-1-place.json"), &one, now()).unwrap();
        assert_eq!(parsed.observations.len(), 1);
    }

    #[test]
    fn an_api_error_is_reported_with_its_reason() {
        let d = data();
        let e = parse(
            r#"{"error":true,"reason":"Daily API request limit exceeded."}"#,
            &places(&d),
            now(),
        )
        .unwrap_err();
        assert_eq!(
            e,
            ParseError::Api("Daily API request limit exceeded.".into())
        );
    }

    #[test]
    fn a_wrong_number_of_locations_is_rejected() {
        let d = data();
        let p = places(&d);
        let e = parse(&fixture("forecast-11-places.json"), &p[..5], now()).unwrap_err();
        assert_eq!(
            e,
            ParseError::CountMismatch {
                expected: 5,
                got: 11
            }
        );
    }

    #[test]
    fn locations_in_the_wrong_order_are_rejected() {
        let d = data();
        let mut p = places(&d);
        p.swap(0, 7); // Vancouver and Paris swapped
        let e = parse(&fixture("forecast-11-places.json"), &p, now()).unwrap_err();
        assert!(matches!(e, ParseError::WrongLocation { .. }), "{e}");
    }

    #[test]
    fn garbage_is_malformed_not_a_panic() {
        let d = data();
        let p = places(&d);
        for bad in ["", "not json", "[]", "{}", "[1,2,3]", r#"[{"latitude":1}]"#] {
            assert!(parse(bad, &p, now()).is_err(), "{bad:?}");
        }
    }

    fn one_with(current: &str) -> String {
        format!(r#"{{"latitude":49.25,"longitude":-123.12,"current":{current}}}"#)
    }

    #[test]
    fn nulls_become_none_and_a_missing_current_block_is_counted() {
        let d = data();
        let van = [d.places.iter().next().unwrap()];
        let parsed = parse(
            &one_with(r#"{"time":1800000000,"temperature_2m":null,"wind_speed_10m":10.5}"#),
            &van,
            now(),
        )
        .unwrap();
        let o = &parsed.observations[0];
        assert_eq!(
            (o.temperature_c, o.wind_speed_kmh, o.pressure_hpa),
            (None, Some(10.5), None)
        );
        let none = parse(r#"{"latitude":49.25,"longitude":-123.12}"#, &van, now()).unwrap();
        assert_eq!((none.observations.len(), none.missing), (0, 1));
    }

    #[test]
    fn impossible_values_are_dropped_and_counted_but_the_rest_is_kept() {
        let d = data();
        let van = [d.places.iter().next().unwrap()];
        let cur = r#"{"time":1800000000,"temperature_2m":999,"relative_humidity_2m":140,"wind_speed_10m":12,"pressure_msl":50,"wind_direction_10m":361}"#;
        let parsed = parse(&one_with(cur), &van, now()).unwrap();
        let o = &parsed.observations[0];
        assert_eq!(parsed.implausible, 4);
        assert_eq!(
            (
                o.temperature_c,
                o.relative_humidity_pct,
                o.pressure_hpa,
                o.wind_direction_deg
            ),
            (None, None, None, None)
        );
        assert_eq!(o.wind_speed_kmh, Some(12.0));
    }

    #[test]
    fn whole_number_fields_are_rounded() {
        let d = data();
        let van = [d.places.iter().next().unwrap()];
        let parsed = parse(&one_with(r#"{"time":1800000000,"relative_humidity_2m":91.6,"weather_code":61.0,"wind_direction_10m":141.5}"#), &van, now()).unwrap();
        let o = &parsed.observations[0];
        assert_eq!(
            (
                o.relative_humidity_pct,
                o.weather_code,
                o.wind_direction_deg
            ),
            (Some(92), Some(61), Some(142))
        );
    }
}
