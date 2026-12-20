use crate::error::{LoadError, line_of};
use crate::keywords::Keywords;
use crate::text::words;
use event_model::codes::{LanguageCode, PlaceId};
use serde::Deserialize;
use std::collections::HashMap;
use std::path::Path;

/// A tracked place.
#[derive(Debug, Clone, PartialEq)]
pub struct Place {
    pub id: PlaceId,
    pub name: String,
    /// ISO 3166-1 alpha-2, upper case.
    pub country: String,
    pub admin_area: Option<String>,
    pub latitude: f64,
    pub longitude: f64,
    pub timezone: Option<String>,
    pub population: Option<u64>,
    /// The GeoNames row this place came from, kept for the attribution.
    pub geonames_id: Option<u64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFile {
    places: Vec<RawPlace>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawPlace {
    id: String,
    name: String,
    country: String,
    admin_area: Option<String>,
    latitude: f64,
    longitude: f64,
    timezone: Option<String>,
    population: Option<u64>,
    geonames_id: Option<u64>,
    #[serde(default)]
    aliases: Vec<RawAlias>,
}

/// An alias is a plain string, or an object when it needs a language or context words.
#[derive(Deserialize)]
#[serde(untagged)]
enum RawAlias {
    Plain(String),
    Full(RawFullAlias),
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawFullAlias {
    text: String,
    /// Only counts in posts of this language.
    lang: Option<String>,
    /// Only counts if one of these words also appears in the post ("Paris" with `texas`).
    #[serde(default)]
    context: Vec<String>,
}

#[derive(Debug, Clone)]
struct Candidate {
    place: usize,
    lang: Option<LanguageCode>,
    context: Vec<String>,
}

/// The tracked places with an index from alias to place.
#[derive(Debug)]
pub struct Places {
    places: Vec<Place>,
    by_id: HashMap<PlaceId, usize>,
    /// Normalized alias phrase to the places that use it.
    aliases: HashMap<String, Vec<Candidate>>,
    max_alias_words: usize,
}

impl Places {
    pub fn load(file: &Path, keywords: &Keywords) -> Result<Self, LoadError> {
        let text = std::fs::read_to_string(file)
            .map_err(|e| LoadError::new(file, None, format!("cannot read: {e}")))?;
        Self::parse(&text, file, keywords)
    }

    /// Parses and checks the place file. `keywords` gives the known languages for the alias `lang` field.
    pub fn parse(text: &str, file: &Path, keywords: &Keywords) -> Result<Self, LoadError> {
        let raw: RawFile =
            serde_json::from_str(text).map_err(|e| LoadError::from_json(file, &e))?;
        if raw.places.is_empty() {
            return Err(LoadError::new(
                file,
                line_of(text, "\"places\"", 0),
                "the place list is empty",
            ));
        }
        let mut places = Vec::new();
        let mut by_id: HashMap<PlaceId, usize> = HashMap::new();
        let mut aliases: HashMap<String, Vec<Candidate>> = HashMap::new();
        let mut max_alias_words = 1;
        let mut id_seen: HashMap<String, usize> = HashMap::new();

        for (index, p) in raw.places.into_iter().enumerate() {
            let seen = id_seen.entry(p.id.clone()).or_insert(0);
            let line = line_of(text, &format!("\"{}\"", p.id), *seen);
            *seen += 1;
            let err = |message: String| LoadError::new(file, line, message);

            let id = PlaceId::new(p.id.as_str())
                .map_err(|e| err(format!("place id {:?}: {e}", p.id)))?;
            if by_id.contains_key(&id) {
                return Err(err(format!("duplicate place id {id}")));
            }
            if p.name.trim().is_empty() {
                return Err(err(format!("place {id} has an empty name")));
            }
            if p.country.len() != 2 || !p.country.chars().all(|c| c.is_ascii_uppercase()) {
                return Err(err(format!(
                    "place {id}: country {:?} must be two upper-case letters",
                    p.country
                )));
            }
            if !(p.latitude.is_finite() && (-90.0..=90.0).contains(&p.latitude)) {
                return Err(err(format!(
                    "place {id}: latitude {} is outside -90..90",
                    p.latitude
                )));
            }
            if !(p.longitude.is_finite() && (-180.0..=180.0).contains(&p.longitude)) {
                return Err(err(format!(
                    "place {id}: longitude {} is outside -180..180",
                    p.longitude
                )));
            }

            // The name is an alias too, unless an explicit alias with the same words replaces it (to add context).
            let mut entries: Vec<(String, Option<LanguageCode>, Vec<String>)> = Vec::new();
            for alias in p.aliases {
                let (alias_text, lang, context) = match alias {
                    RawAlias::Plain(t) => (t, None, Vec::new()),
                    RawAlias::Full(f) => (f.text, f.lang, f.context),
                };
                let phrase = words(&alias_text);
                if phrase.is_empty() {
                    return Err(err(format!("place {id} has an empty alias {alias_text:?}")));
                }
                let lang = match lang {
                    None => None,
                    Some(code) => {
                        let language = LanguageCode::new(code.as_str()).map_err(|e| {
                            err(format!(
                                "place {id}, alias {alias_text:?}: language {code:?}: {e}"
                            ))
                        })?;
                        if !keywords.has_language(&language) {
                            return Err(err(format!(
                                "place {id}, alias {alias_text:?}: language {language} has no keyword file (known: {})",
                                keywords
                                    .languages()
                                    .map(|l| l.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            )));
                        }
                        Some(language)
                    }
                };
                let mut context_words = Vec::new();
                for term in &context {
                    let w = words(term);
                    if w.len() != 1 {
                        return Err(err(format!(
                            "place {id}, alias {alias_text:?}: context {term:?} must be one word"
                        )));
                    }
                    context_words.push(w.into_iter().next().unwrap());
                }
                entries.push((phrase.join(" "), lang, context_words));
            }
            let name_phrase = words(&p.name).join(" ");
            if !entries.iter().any(|(phrase, _, _)| *phrase == name_phrase)
                && !name_phrase.is_empty()
            {
                entries.push((name_phrase, None, Vec::new()));
            }
            for (phrase, lang, context) in entries {
                max_alias_words = max_alias_words.max(phrase.split(' ').count());
                let list = aliases.entry(phrase).or_default();
                if !list
                    .iter()
                    .any(|c| c.place == index && c.lang == lang && c.context == context)
                {
                    list.push(Candidate {
                        place: index,
                        lang,
                        context,
                    });
                }
            }
            by_id.insert(id.clone(), index);
            places.push(Place {
                id,
                name: p.name,
                country: p.country,
                admin_area: p.admin_area,
                latitude: p.latitude,
                longitude: p.longitude,
                timezone: p.timezone,
                population: p.population,
                geonames_id: p.geonames_id,
            });
        }

        // The same words for two places is only allowed if every one of them needs context to count.
        for (phrase, candidates) in &aliases {
            let mut distinct: Vec<usize> = candidates.iter().map(|c| c.place).collect();
            distinct.dedup();
            distinct.sort_unstable();
            distinct.dedup();
            if distinct.len() > 1
                && candidates
                    .iter()
                    .any(|c| c.context.is_empty() && c.lang.is_none())
            {
                let names: Vec<String> =
                    distinct.iter().map(|i| places[*i].id.to_string()).collect();
                let line = line_of(text, &format!("\"{}\"", places[distinct[1]].id), 0);
                return Err(LoadError::new(
                    file,
                    line,
                    format!(
                        "alias {phrase:?} belongs to places {}; each of them needs context words or a language to tell them apart",
                        names.join(" and ")
                    ),
                ));
            }
        }
        Ok(Places {
            places,
            by_id,
            aliases,
            max_alias_words,
        })
    }

    pub fn len(&self) -> usize {
        self.places.len()
    }

    pub fn is_empty(&self) -> bool {
        self.places.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Place> {
        self.places.iter()
    }

    pub fn get(&self, id: &PlaceId) -> Option<&Place> {
        self.by_id.get(id).map(|i| &self.places[*i])
    }

    /// The places named in `text`, each once, in order of first appearance. `language` is the detected language of the
    /// text, if known; an alias that is limited to a language only counts when the text is in that language. The text is only read; nothing is kept.
    ///
    /// The longest alias wins at each position ("new york city" before "new york"), and an alias with context words only
    /// counts if one of them appears elsewhere in the text.
    pub fn find_in(&self, text: &str, language: Option<&LanguageCode>) -> Vec<&Place> {
        let tokens = words(text);
        let mut found: Vec<usize> = Vec::new();
        let mut key = String::new();
        let mut i = 0;
        while i < tokens.len() {
            let mut advanced = 1;
            'lengths: for len in (1..=self.max_alias_words.min(tokens.len() - i)).rev() {
                key.clear();
                key.push_str(&tokens[i]);
                for token in &tokens[i + 1..i + len] {
                    key.push(' ');
                    key.push_str(token);
                }
                let Some(candidates) = self.aliases.get(key.as_str()) else {
                    continue;
                };
                // (place, matched through context words). Context is stronger evidence than a language guess.
                let mut matched: Vec<(usize, bool)> = Vec::new();
                for c in candidates {
                    if c.lang.as_ref().is_some_and(|want| language != Some(want)) {
                        continue;
                    }
                    if !c.context.is_empty()
                        && !c.context.iter().any(|w| tokens.iter().any(|t| t == w))
                    {
                        continue;
                    }
                    matched.push((c.place, !c.context.is_empty()));
                }
                if matched.iter().any(|(_, by_context)| *by_context) {
                    matched.retain(|(_, by_context)| *by_context);
                }
                for (place, _) in &matched {
                    if !found.contains(place) {
                        found.push(*place);
                    }
                }
                let matched = !matched.is_empty();
                if matched {
                    advanced = len;
                    break 'lengths;
                }
            }
            i += advanced;
        }
        found.into_iter().map(|i| &self.places[i]).collect()
    }

    /// The place nearest to a point, with its distance in kilometres, if it is within `max_km`.
    pub fn nearest(&self, latitude: f64, longitude: f64, max_km: f64) -> Option<(&Place, f64)> {
        self.places
            .iter()
            .map(|p| (p, distance_km(latitude, longitude, p.latitude, p.longitude)))
            .filter(|(_, km)| *km <= max_km)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Great-circle distance (haversine) in kilometres.
pub fn distance_km(lat1: f64, lon1: f64, lat2: f64, lon2: f64) -> f64 {
    const EARTH_RADIUS_KM: f64 = 6371.0088;
    let (p1, p2) = (lat1.to_radians(), lat2.to_radians());
    let dphi = (lat2 - lat1).to_radians();
    let dlambda = (lon2 - lon1).to_radians();
    let a = (dphi / 2.0).sin().powi(2) + p1.cos() * p2.cos() * (dlambda / 2.0).sin().powi(2);
    2.0 * EARTH_RADIUS_KM * a.sqrt().asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keywords() -> Keywords {
        let mut k = Keywords::default();
        for code in ["en", "fr"] {
            let text = format!(r#"{{"language":"{code}","topics":{{"storm":["storm"]}}}}"#);
            k.add_file(&text, Path::new(&format!("{code}.json")))
                .unwrap();
        }
        k
    }

    const GOOD: &str = r#"{
  "places": [
    {"id": "1", "name": "Vancouver", "country": "CA", "latitude": 49.25, "longitude": -123.12, "aliases": ["YVR"]},
    {"id": "2", "name": "New York City", "country": "US", "latitude": 40.71, "longitude": -74.0, "aliases": ["NYC", "New York"]},
    {"id": "3", "name": "York", "country": "GB", "latitude": 53.96, "longitude": -1.08},
    {"id": "4", "name": "Paris", "country": "FR", "latitude": 48.85, "longitude": 2.35,
     "aliases": [{"text": "Paris", "lang": "fr"}, {"text": "Paris", "context": ["france"]}]},
    {"id": "5", "name": "Paris", "country": "US", "latitude": 33.66, "longitude": -95.56,
     "aliases": [{"text": "Paris", "context": ["texas", "tx"]}]},
    {"id": "6", "name": "Montréal", "country": "CA", "latitude": 45.5, "longitude": -73.6, "aliases": ["Montreal"]}
  ]
}"#;

    fn parse(text: &str) -> Result<Places, LoadError> {
        Places::parse(text, Path::new("places.json"), &keywords())
    }

    fn ids(found: Vec<&Place>) -> Vec<String> {
        found.into_iter().map(|p| p.id.to_string()).collect()
    }

    fn lang(c: &str) -> LanguageCode {
        LanguageCode::new(c).unwrap()
    }

    #[test]
    fn loads_and_looks_up_by_id() {
        let p = parse(GOOD).unwrap();
        assert_eq!(p.len(), 6);
        assert_eq!(
            p.get(&PlaceId::new("1").unwrap()).unwrap().name,
            "Vancouver"
        );
        assert!(p.get(&PlaceId::new("99").unwrap()).is_none());
    }

    #[test]
    fn finds_places_by_name_alias_and_ignores_case_and_accents() {
        let p = parse(GOOD).unwrap();
        assert_eq!(
            ids(p.find_in("Heavy wind in VANCOUVER tonight", None)),
            ["1"]
        );
        assert_eq!(ids(p.find_in("landing at yvr", None)), ["1"]);
        assert_eq!(ids(p.find_in("orage sur Montréal", None)), ["6"]);
        assert_eq!(ids(p.find_in("orage sur montreal!", None)), ["6"]);
        assert!(p.find_in("nothing here", None).is_empty());
        assert!(p.find_in("", None).is_empty());
    }

    #[test]
    fn matches_whole_words_only() {
        let p = parse(GOOD).unwrap();
        assert!(p.find_in("Vancouverite weather", None).is_empty());
        assert!(p.find_in("nonyc", None).is_empty());
    }

    #[test]
    fn the_longest_alias_wins() {
        let p = parse(GOOD).unwrap();
        // "new york city" is one place; the word "york" inside it must not also match York.
        assert_eq!(ids(p.find_in("storm in New York City", None)), ["2"]);
        assert_eq!(ids(p.find_in("storm in York", None)), ["3"]);
        assert_eq!(ids(p.find_in("New York and York", None)), ["2", "3"]);
    }

    #[test]
    fn each_place_is_returned_once() {
        let p = parse(GOOD).unwrap();
        assert_eq!(
            ids(p.find_in("YVR, Vancouver, vancouver again", None)),
            ["1"]
        );
    }

    #[test]
    fn context_words_pick_between_two_places_with_one_name() {
        let p = parse(GOOD).unwrap();
        assert_eq!(ids(p.find_in("hail in Paris, Texas", None)), ["5"]);
        assert_eq!(ids(p.find_in("hail in Paris TX", None)), ["5"]);
        assert_eq!(ids(p.find_in("hail in Paris, France", None)), ["4"]);
        // No context and no language: the name alone does not decide.
        assert!(p.find_in("hail in Paris", None).is_empty());
    }

    #[test]
    fn language_is_used_when_there_is_no_context() {
        let p = parse(GOOD).unwrap();
        assert_eq!(
            ids(p.find_in("de la pluie à Paris", Some(&lang("fr")))),
            ["4"]
        );
        assert!(p.find_in("rain in Paris", Some(&lang("en"))).is_empty());
    }

    #[test]
    fn context_beats_language() {
        let p = parse(GOOD).unwrap();
        // A French sentence about Paris, Texas: the context decides, not the language.
        assert_eq!(
            ids(p.find_in("la grêle à Paris, Texas", Some(&lang("fr")))),
            ["5"]
        );
    }

    #[test]
    fn nearest_place_within_a_distance() {
        let p = parse(GOOD).unwrap();
        let (place, km) = p.nearest(49.3, -123.1, 100.0).unwrap();
        assert_eq!(place.id.as_str(), "1");
        assert!(km < 10.0, "{km}");
        assert!(p.nearest(0.0, 0.0, 100.0).is_none());
    }

    #[test]
    fn distance_is_right_for_known_cities() {
        // Vancouver to Seattle is about 195 km.
        let km = distance_km(49.2497, -123.1193, 47.6062, -122.3321);
        assert!((190.0..200.0).contains(&km), "{km}");
        assert!(distance_km(10.0, 10.0, 10.0, 10.0) < 1e-9);
    }

    // ---- bad files: every one names the file, most name the line ----

    #[test]
    fn duplicate_ids_are_rejected_at_the_second_entry() {
        let text = GOOD.replace("\"id\": \"3\"", "\"id\": \"1\"");
        let e = parse(&text).unwrap_err();
        assert!(e.message.contains("duplicate place id 1"), "{e}");
        assert_eq!(e.line, Some(5));
    }

    #[test]
    fn coordinates_out_of_range_are_rejected() {
        let e = parse(&GOOD.replace("49.25", "95.0")).unwrap_err();
        assert!(e.message.contains("latitude"), "{e}");
        assert_eq!(e.line, Some(3));
        assert!(parse(&GOOD.replace("-123.12", "190")).is_err());
    }

    #[test]
    fn empty_alias_and_empty_name_are_rejected() {
        assert!(
            parse(&GOOD.replace("\"YVR\"", "\"  \""))
                .unwrap_err()
                .message
                .contains("empty alias")
        );
        assert!(parse(&GOOD.replace("\"YVR\"", "\"!!!\"")).is_err());
        assert!(
            parse(&GOOD.replace("\"name\": \"Vancouver\"", "\"name\": \"\""))
                .unwrap_err()
                .message
                .contains("empty name")
        );
    }

    #[test]
    fn an_unknown_alias_language_is_rejected() {
        let e = parse(&GOOD.replace("\"lang\": \"fr\"", "\"lang\": \"de\"")).unwrap_err();
        assert!(e.message.contains("no keyword file"), "{e}");
        assert!(e.message.contains("known: en, fr"), "{e}");
        assert!(parse(&GOOD.replace("\"lang\": \"fr\"", "\"lang\": \"French\"")).is_err());
    }

    #[test]
    fn bad_ids_and_countries_are_rejected() {
        assert!(parse(&GOOD.replace("\"id\": \"1\"", "\"id\": \"van couver\"")).is_err());
        assert!(parse(&GOOD.replace("\"CA\"", "\"Canada\"")).is_err());
        assert!(parse(&GOOD.replace("\"CA\"", "\"ca\"")).is_err());
    }

    #[test]
    fn one_name_for_two_places_needs_context_or_language() {
        let text = GOOD.replace(
            "{\"text\": \"Paris\", \"context\": [\"texas\", \"tx\"]}",
            "\"Paris\"",
        );
        let e = parse(&text).unwrap_err();
        assert!(
            e.message
                .contains("alias \"paris\" belongs to places 4 and 5"),
            "{e}"
        );
        assert!(e.line.is_some());
    }

    #[test]
    fn context_must_be_single_words() {
        assert!(parse(&GOOD.replace("\"texas\"", "\"north texas\"")).is_err());
        assert!(parse(&GOOD.replace("\"texas\"", "\"!!\"")).is_err());
    }

    #[test]
    fn syntax_errors_and_unknown_fields_name_the_line() {
        let e = parse(&GOOD.replace("\"country\": \"US\",", "\"country\": \"US\"")).unwrap_err();
        assert!(e.line.is_some());
        assert!(e.to_string().starts_with("places.json:"));
        assert!(parse(&GOOD.replace("\"country\"", "\"countri\"")).is_err());
        assert!(
            parse("{\"places\": []}")
                .unwrap_err()
                .message
                .contains("empty")
        );
    }
}
