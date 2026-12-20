//! The shared data files of the demo, loaded and checked.
//!
//! - `data/watchlist/places.json`: the tracked places, their aliases and disambiguation context;
//! - `data/keywords/<lang>.json`: weather keywords per topic, one file per language;
//! - `data/thresholds/thresholds.json`: tunable numbers.
//!
//! The format is plain JSON so the Flink side and a maintainer can read it too; `data/README.md` describes it.
//! Loading checks everything and reports the file and the line of the first problem, so a typo in a data file stops the
//! collector at start-up instead of silently losing places.
//!
//! [`Places::find_in`] is the only place that looks at post text for place names. The text goes in and only places
//! come out; nothing is kept.

mod error;
mod keywords;
mod places;
mod text;
mod thresholds;

pub use error::LoadError;
pub use keywords::Keywords;
pub use places::{Place, Places};
pub use thresholds::Thresholds;

use std::path::Path;

/// Everything under `data/`, loaded and checked together (aliases may only name languages that have keywords).
#[derive(Debug)]
pub struct Data {
    pub keywords: Keywords,
    pub places: Places,
    pub thresholds: Thresholds,
}

impl Data {
    /// Loads `watchlist/places.json`, `keywords/*.json` and `thresholds/thresholds.json` below `dir`.
    pub fn load(dir: &Path) -> Result<Data, LoadError> {
        let keywords = Keywords::load_dir(&dir.join("keywords"))?;
        let places = Places::load(&dir.join("watchlist").join("places.json"), &keywords)?;
        let thresholds = Thresholds::load(&dir.join("thresholds").join("thresholds.json"))?;
        Ok(Data {
            keywords,
            places,
            thresholds,
        })
    }
}

pub use places::distance_km;
