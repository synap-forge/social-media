use crate::error::LoadError;
use serde::Deserialize;
use std::path::Path;

/// Tunable numbers the collectors use. Edited by the maintainer in `data/thresholds/thresholds.json`.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Thresholds {
    /// A quake is linked to the nearest watchlist place only if it is at most this far away.
    pub quake_max_distance_km: f64,
    /// Quakes below this magnitude are ignored.
    pub min_quake_magnitude: f64,
    /// Seconds between two Open-Meteo polls.
    pub weather_poll_seconds: u64,
    /// Seconds between two USGS feed polls.
    pub quake_poll_seconds: u64,
}

impl Thresholds {
    pub fn load(file: &Path) -> Result<Self, LoadError> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| LoadError::new(file, None, format!("cannot read: {e}")))?;
        Self::parse(&text, file)
    }

    pub fn parse(text: &str, file: &Path) -> Result<Self, LoadError> {
        let t: Thresholds =
            serde_json::from_str(text).map_err(|e| LoadError::from_json(file, &e))?;
        let bad = |name: &str, line_of_key: &str| {
            LoadError::new(
                file,
                crate::error::line_of(text, line_of_key, 0),
                format!("{name} must be greater than 0"),
            )
        };
        if !(t.quake_max_distance_km.is_finite() && t.quake_max_distance_km > 0.0) {
            return Err(bad("quake_max_distance_km", "quake_max_distance_km"));
        }
        if !(t.min_quake_magnitude.is_finite() && t.min_quake_magnitude >= 0.0) {
            return Err(LoadError::new(
                file,
                crate::error::line_of(text, "min_quake_magnitude", 0),
                "min_quake_magnitude must be 0 or more",
            ));
        }
        if t.weather_poll_seconds == 0 {
            return Err(bad("weather_poll_seconds", "weather_poll_seconds"));
        }
        if t.quake_poll_seconds == 0 {
            return Err(bad("quake_poll_seconds", "quake_poll_seconds"));
        }
        Ok(t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = r#"{
  "quake_max_distance_km": 300,
  "min_quake_magnitude": 2.5,
  "weather_poll_seconds": 900,
  "quake_poll_seconds": 60
}"#;

    fn parse(text: &str) -> Result<Thresholds, LoadError> {
        Thresholds::parse(text, Path::new("thresholds.json"))
    }

    #[test]
    fn loads_good_thresholds() {
        let t = parse(GOOD).unwrap();
        assert_eq!(t.weather_poll_seconds, 900);
        assert_eq!(t.min_quake_magnitude, 2.5);
    }

    #[test]
    fn rejects_zero_and_negative_values_with_the_line() {
        let e = parse(&GOOD.replace("900", "0")).unwrap_err();
        assert_eq!(e.line, Some(4));
        assert!(e.message.contains("weather_poll_seconds"));
        assert!(parse(&GOOD.replace("300", "-1")).is_err());
        assert!(parse(&GOOD.replace("2.5", "-0.1")).is_err());
    }

    #[test]
    fn rejects_unknown_and_missing_fields() {
        assert!(parse(&GOOD.replace("quake_poll_seconds", "quake_poll_secs")).is_err());
        assert!(parse(r#"{"quake_max_distance_km": 300}"#).is_err());
    }

    #[test]
    fn a_syntax_error_names_the_line() {
        let e = parse("{\n  \"quake_max_distance_km\": 300,\n  oops\n}").unwrap_err();
        assert_eq!(e.line, Some(3));
        assert!(e.to_string().starts_with("thresholds.json:3:"));
    }
}
