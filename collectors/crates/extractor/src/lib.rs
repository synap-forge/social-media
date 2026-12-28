//! What the quake poller needs from the data files: the nearest tracked place and the smallest magnitude to keep.
//!
//! Post text is no longer matched here: the Jetstream reader writes every post and Flink finds the city (#401).

use event_model::codes::PlaceId;
use watchlist::Data;

/// Reads the shared data files (places and thresholds).
pub struct Extractor<'a> {
    data: &'a Data,
}

impl<'a> Extractor<'a> {
    pub fn new(data: &'a Data) -> Self {
        Self { data }
    }

    /// The tracked place nearest to a quake and its distance in km, if one is within `quake_max_distance_km`.
    pub fn quake_place(&self, latitude: f64, longitude: f64) -> Option<(PlaceId, f64)> {
        self.data
            .places
            .nearest(
                latitude,
                longitude,
                self.data.thresholds.quake_max_distance_km,
            )
            .map(|(place, km)| (place.id.clone(), km))
    }

    /// True if a quake is strong enough to keep (`min_quake_magnitude`). A quake without a magnitude is kept, because
    /// USGS sometimes reports it late.
    pub fn quake_is_relevant(&self, magnitude: Option<f64>) -> bool {
        magnitude.is_none_or(|m| m >= self.data.thresholds.min_quake_magnitude)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn quakes_link_to_the_nearest_place_within_the_distance() {
        let data =
            Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap();
        let ex = Extractor::new(&data);
        let (id, km) = ex.quake_place(51.1, -114.0).expect("near Calgary");
        assert_eq!(id.as_str(), "5913490");
        assert!(km < 20.0, "{km}");
        assert!(
            ex.quake_place(0.0, 0.0).is_none(),
            "nothing near the Gulf of Guinea"
        );
        assert!(
            ex.quake_is_relevant(Some(2.5))
                && !ex.quake_is_relevant(Some(1.0))
                && ex.quake_is_relevant(None)
        );
    }
}
