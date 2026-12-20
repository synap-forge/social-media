//! The real files in `data/` (the GeoNames watchlist) must load and behave: this is what the collectors run with.

use event_model::codes::LanguageCode;
use std::path::PathBuf;
use watchlist::Data;

fn data() -> Data {
    let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "..", "data"]
        .iter()
        .collect();
    Data::load(&dir).unwrap_or_else(|e| panic!("{e}"))
}

fn lang(c: &str) -> LanguageCode {
    LanguageCode::new(c).unwrap()
}

#[test]
fn the_real_watchlist_loads_with_a_sensible_size() {
    let d = data();
    let n = d.places.len();
    assert!((80..=300).contains(&n), "{n} places");
    let canada = d.places.iter().filter(|p| p.country == "CA").count();
    assert!(canada >= 25, "only {canada} Canadian places");
}

#[test]
fn ids_are_the_geonames_ids_and_coordinates_are_plausible() {
    for p in data().places.iter() {
        assert_eq!(
            p.geonames_id,
            p.id.to_string().parse::<u64>().ok(),
            "{}",
            p.name
        );
        assert!(p.population.unwrap_or(0) >= 15_000, "{}", p.name);
    }
}

#[test]
fn the_two_londons_are_told_apart_by_context() {
    let d = data();
    let en = lang("en");
    let ids = |text: &str| -> Vec<String> {
        d.places
            .find_in(text, Some(&en))
            .into_iter()
            .map(|p| p.id.to_string())
            .collect()
    };
    assert_eq!(ids("storm over london, ontario tonight"), vec!["6058560"]);
    assert_eq!(ids("tube strike in london uk"), vec!["2643743"]);
    assert!(ids("so much rain in london").is_empty());
}

#[test]
fn ordinary_words_do_not_match_without_context() {
    let d = data();
    let en = lang("en");
    assert!(d.places.find_in("what a nice day", Some(&en)).is_empty());
    assert!(d.places.find_in("nice, france is flooded", Some(&en)).len() == 1);
    assert!(d.places.find_in("phoenix rising", Some(&en)).is_empty());
    assert!(d.places.find_in("phoenix arizona heat", Some(&en)).len() == 1);
}

#[test]
fn canadian_cities_match_in_english_and_french() {
    let d = data();
    assert_eq!(
        d.places
            .find_in("verglas à Montréal", Some(&lang("fr")))
            .len(),
        1
    );
    assert_eq!(
        d.places
            .find_in("snow in Vancouver", Some(&lang("en")))
            .len(),
        1
    );
}

#[test]
fn every_place_is_found_by_its_own_name_unless_the_name_needs_context() {
    let d = data();
    let mut missing = Vec::new();
    for place in d.places.iter() {
        let text = format!("weather in {} today", place.name);
        if !d
            .places
            .find_in(&text, None)
            .iter()
            .any(|p| p.id == place.id)
        {
            missing.push(place.name.clone());
        }
    }
    // Only names that are ordinary words or shared with another place may need context.
    let allowed = ["London", "Phoenix", "Nice"];
    let unexpected: Vec<_> = missing
        .iter()
        .filter(|n| !allowed.contains(&n.as_str()))
        .collect();
    assert!(unexpected.is_empty(), "not found by name: {unexpected:?}");
}

#[test]
fn the_weather_poll_interval_keeps_open_meteo_under_the_daily_budget() {
    // Open-Meteo's free limit is 10,000 calls a day and every place in a request counts as one call.
    // The weather poller refuses to start above 8,000.
    let d = data();
    let polls_per_day = (86_400.0 / d.thresholds.weather_poll_seconds as f64).ceil() as usize;
    let calls = d.places.len() * polls_per_day;
    assert!(calls <= 8_000, "{calls} calls a day");
}
