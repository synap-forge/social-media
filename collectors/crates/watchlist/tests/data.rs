//! The test data in `fixtures/data/` (the 11-place starter set) must load, and the matching must behave on it.
//! The real watchlist in `data/` is checked by `real_data.rs`.

use event_model::codes::LanguageCode;
use std::path::PathBuf;
use watchlist::Data;

fn data() -> Data {
    let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "fixtures", "data"]
        .iter()
        .collect();
    Data::load(&dir).unwrap_or_else(|e| panic!("{e}"))
}

fn lang(c: &str) -> LanguageCode {
    LanguageCode::new(c).unwrap()
}

fn ids(found: Vec<&watchlist::Place>) -> Vec<String> {
    found.into_iter().map(|p| p.id.to_string()).collect()
}

#[test]
fn the_shipped_data_loads() {
    let d = data();
    assert!(d.places.len() >= 10, "{} places", d.places.len());
    let languages: Vec<&str> = d.keywords.languages().map(|l| l.as_str()).collect();
    assert_eq!(languages, ["en", "es", "fr"]);
    assert!(d.thresholds.weather_poll_seconds > 0);
}

#[test]
fn every_place_can_be_found_by_its_own_name() {
    let d = data();
    for place in d.places.iter() {
        let text = format!("weather in {} today {}", place.name, place.country);
        let found = d.places.find_in(&text, None);
        // Places that share a name need context; the others must be found.
        let shares_name = d.places.iter().filter(|p| p.name == place.name).count() > 1;
        if !shares_name {
            assert!(
                found.iter().any(|p| p.id == place.id),
                "{} not found in {text:?}",
                place.name
            );
        }
    }
}

#[test]
fn ambiguous_names_are_told_apart() {
    let d = data();
    assert_eq!(
        ids(d.places.find_in("hail in Paris, Texas", Some(&lang("en")))),
        ["4717560"]
    );
    assert_eq!(
        ids(d.places.find_in("de la grêle à Paris", Some(&lang("fr")))),
        ["2988507"]
    );
    assert!(
        d.places
            .find_in("rain in Paris", Some(&lang("en")))
            .is_empty()
    );
    assert_eq!(
        ids(d.places.find_in("storm in London, Ontario", None)),
        ["6058560"]
    );
    assert_eq!(
        ids(d.places.find_in("storm in London, England", None)),
        ["2643743"]
    );
    assert!(d.places.find_in("storm in London", None).is_empty());
}

#[test]
fn accents_and_other_languages_work() {
    let d = data();
    assert_eq!(
        ids(d
            .places
            .find_in("tempête de neige à Montréal", Some(&lang("fr")))),
        ["6077243"]
    );
    assert_eq!(
        ids(d.places.find_in("tormenta en Madrid", Some(&lang("es")))),
        ["3117735"]
    );
    assert_eq!(
        ids(d.places.find_in("lluvia en la CDMX", Some(&lang("es")))),
        ["3530597"]
    );
}

#[test]
fn topics_are_found_in_each_language() {
    let d = data();
    let topics = |l: &str, t: &str| -> Vec<String> {
        d.keywords
            .topics_in(&lang(l), t)
            .into_iter()
            .map(|x| x.to_string())
            .collect()
    };
    assert_eq!(
        topics("en", "Wild wind and a thunderstorm in Vancouver"),
        ["wind", "storm"]
    );
    assert_eq!(topics("fr", "Une tempête de neige à Montréal"), ["snow"]);
    assert_eq!(topics("es", "Hay una ola de calor en Madrid"), ["heat"]);
    assert!(topics("en", "lovely sandwich").is_empty());
}

#[test]
fn quakes_are_linked_to_the_nearest_place() {
    let d = data();
    let (place, km) = d
        .places
        .nearest(49.1, -123.0, d.thresholds.quake_max_distance_km)
        .unwrap();
    assert_eq!(place.name, "Vancouver");
    assert!(km < 30.0);
    assert!(
        d.places
            .nearest(-40.0, 170.0, d.thresholds.quake_max_distance_km)
            .is_none()
    );
}

#[test]
fn a_missing_folder_is_a_clear_error() {
    let e = Data::load(std::path::Path::new("/nonexistent/data")).unwrap_err();
    assert!(e.to_string().contains("/nonexistent/data/keywords"), "{e}");
}
