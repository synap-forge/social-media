//! Detects topic, city and language and keeps derived fields only: "extract first, then drop".
//!
//! [`Extractor::post`] takes the text of one post and returns [`PostEvent`]s, which have no field for text, handles,
//! DIDs, links or post ids. The text is only read; the function keeps nothing and logs nothing. A post that does not
//! talk about weather in a tracked place gives no event at all.
//!
//! One post gives one event per (place, topic) pair it mentions: a post about snow and wind in Calgary counts once
//! for `snow` and once for `wind`. Places are already disambiguated by the watchlist rules ("Paris" in French text
//! is the French city), so two places in one post are two real mentions.
//!
//! Quakes and weather observations carry coordinates, not text. [`Extractor::quake_place`] links a quake to the
//! nearest tracked place under the configured distance.

use event_model::codes::{LanguageCode, PlaceId};
use event_model::{PostEvent, Timestamp};
use watchlist::Data;

/// Why a post gave no event. Counted by the caller; never contains any of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Dropped {
    /// Empty or only white space.
    Empty,
    /// The language is not one we have keywords for (or could not be told).
    UnknownLanguage,
    /// No weather keyword.
    NotWeather,
    /// Weather, but no tracked place.
    NoPlace,
}

/// What a post gave.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PostOutcome {
    pub events: Vec<PostEvent>,
    /// The language used, when it was found.
    pub lang: Option<LanguageCode>,
    /// Set when `events` is empty.
    pub dropped: Option<Dropped>,
}

impl PostOutcome {
    fn dropped(why: Dropped, lang: Option<LanguageCode>) -> Self {
        Self {
            events: Vec::new(),
            lang,
            dropped: Some(why),
        }
    }
}

/// Reads the shared data files (places, keywords, thresholds) and extracts events.
pub struct Extractor<'a> {
    data: &'a Data,
}

/// Posts longer than this are cut before detection (Bluesky allows 300 characters, so this is generous).
const MAX_CHARS: usize = 1_000;

impl<'a> Extractor<'a> {
    pub fn new(data: &'a Data) -> Self {
        Self { data }
    }

    /// The language of a post.
    ///
    /// `tags` are the language tags the author's app set (`en`, `fr-CA`, ...). A reliable detection of a language we
    /// have keywords for wins over the tag, because many posts carry the default tag `en` whatever the language. When
    /// the detection is not reliable (short text), the first tag we have keywords for is used.
    pub fn language(&self, text: &str, tags: &[&str]) -> Option<LanguageCode> {
        if let Some(info) = whatlang::detect(text).filter(|i| i.is_reliable())
            && let Some(code) = iso_639_1(info.lang())
            && let Ok(code) = LanguageCode::new(code)
            && self.data.keywords.has_language(&code)
        {
            return Some(code);
        }
        tags.iter()
            .filter_map(|tag| {
                let primary = tag.split(['-', '_']).next()?.to_ascii_lowercase();
                LanguageCode::new(primary).ok()
            })
            .find(|code| self.data.keywords.has_language(code))
    }

    /// Extracts the events of one post. `created_at` is the time the author's app gave the post; `ingest_time` is now.
    pub fn post(
        &self,
        text: &str,
        tags: &[&str],
        created_at: Timestamp,
        ingest_time: Timestamp,
    ) -> PostOutcome {
        let text = text.trim();
        if text.is_empty() {
            return PostOutcome::dropped(Dropped::Empty, None);
        }
        let text = match text.char_indices().nth(MAX_CHARS) {
            Some((end, _)) => &text[..end],
            None => text,
        };
        let Some(lang) = self.language(text, tags) else {
            return PostOutcome::dropped(Dropped::UnknownLanguage, None);
        };
        // Topics first: most posts are not about weather, and this is the cheaper test.
        let topics = self.data.keywords.topics_in(&lang, text);
        if topics.is_empty() {
            return PostOutcome::dropped(Dropped::NotWeather, Some(lang));
        }
        let places = self.data.places.find_in(text, Some(&lang));
        if places.is_empty() {
            return PostOutcome::dropped(Dropped::NoPlace, Some(lang));
        }
        let mut events = Vec::with_capacity(places.len() * topics.len());
        for place in &places {
            for topic in &topics {
                events.push(PostEvent {
                    event_time: created_at,
                    ingest_time,
                    place_id: place.id.clone(),
                    topic: topic.clone(),
                    lang: lang.clone(),
                });
            }
        }
        PostOutcome {
            events,
            lang: Some(lang),
            dropped: None,
        }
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

/// The ISO 639-1 code for the languages the demo can have keywords for.
fn iso_639_1(lang: whatlang::Lang) -> Option<&'static str> {
    use whatlang::Lang::*;
    Some(match lang {
        Eng => "en",
        Fra => "fr",
        Spa => "es",
        Por => "pt",
        Deu => "de",
        Ita => "it",
        Nld => "nl",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;
    use std::path::{Path, PathBuf};

    fn data() -> Data {
        Data::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/data")).unwrap()
    }

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_millis(ms)
    }

    #[derive(Deserialize)]
    struct Fixtures {
        posts: Vec<Case>,
    }

    #[derive(Deserialize)]
    struct Case {
        text: String,
        #[serde(default)]
        langs: Vec<String>,
        expect: Expect,
    }

    #[derive(Deserialize)]
    struct Expect {
        /// `[place id, topic]` pairs, in the order the extractor returns them.
        #[serde(default)]
        events: Vec<(String, String)>,
        lang: Option<String>,
        dropped: Option<String>,
    }

    fn fixtures() -> Fixtures {
        let p: PathBuf = [
            env!("CARGO_MANIFEST_DIR"),
            "..",
            "..",
            "fixtures",
            "posts",
            "posts.json",
        ]
        .iter()
        .collect();
        serde_json::from_str(&std::fs::read_to_string(p).unwrap()).unwrap()
    }

    fn dropped_name(d: Dropped) -> &'static str {
        match d {
            Dropped::Empty => "Empty",
            Dropped::UnknownLanguage => "UnknownLanguage",
            Dropped::NotWeather => "NotWeather",
            Dropped::NoPlace => "NoPlace",
        }
    }

    #[test]
    fn every_fixture_post_gives_the_expected_events() {
        let (data, fx) = (data(), fixtures());
        let ex = Extractor::new(&data);
        assert!(fx.posts.len() >= 50, "{} posts", fx.posts.len());
        let mut failures = Vec::new();
        for (i, case) in fx.posts.iter().enumerate() {
            let tags: Vec<&str> = case.langs.iter().map(String::as_str).collect();
            let out = ex.post(&case.text, &tags, at(1_000), at(2_000));
            let got: Vec<(String, String)> = out
                .events
                .iter()
                .map(|e| (e.place_id.to_string(), e.topic.to_string()))
                .collect();
            let lang = out.lang.as_ref().map(|l| l.to_string());
            let dropped = out.dropped.map(dropped_name).map(String::from);
            if got != case.expect.events
                || lang != case.expect.lang
                || dropped != case.expect.dropped
            {
                failures.push(format!("#{i}: expected {:?} lang {:?} dropped {:?}; got {got:?} lang {lang:?} dropped {dropped:?}", case.expect.events, case.expect.lang, case.expect.dropped));
            }
        }
        assert!(
            failures.is_empty(),
            "{} of {} fixtures differ:\n{}",
            failures.len(),
            fx.posts.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn events_carry_the_times_the_language_and_nothing_else() {
        let data = data();
        let out = Extractor::new(&data).post(
            "Heavy snow in Calgary tonight, stay safe",
            &["en"],
            at(1_000),
            at(2_000),
        );
        assert_eq!(out.events.len(), 1);
        let e = &out.events[0];
        assert_eq!((e.event_time, e.ingest_time), (at(1_000), at(2_000)));
        assert_eq!(
            (e.place_id.as_str(), e.topic.as_str(), e.lang.as_str()),
            ("5913490", "snow", "en")
        );
    }

    #[test]
    fn a_post_about_two_topics_and_two_places_gives_each_pair() {
        let data = data();
        let out = Extractor::new(&data).post(
            "Snow and wind in Calgary and Halifax today",
            &["en"],
            at(0),
            at(0),
        );
        let pairs: Vec<(&str, &str)> = out
            .events
            .iter()
            .map(|e| (e.place_id.as_str(), e.topic.as_str()))
            .collect();
        assert_eq!(
            pairs,
            [
                ("5913490", "snow"),
                ("5913490", "wind"),
                ("6324729", "snow"),
                ("6324729", "wind")
            ]
        );
    }

    #[test]
    fn a_reliable_detection_beats_a_wrong_default_tag() {
        let data = data();
        let ex = Extractor::new(&data);
        let french = "Il y a énormément de neige à Montréal ce matin et la tempête continue toute la journée, restez chez vous";
        assert_eq!(ex.language(french, &["en"]).unwrap().as_str(), "fr");
        // Short text is not reliable: the tag is used, and a tag we have no keywords for is skipped.
        assert_eq!(
            ex.language("snow", &["de", "en-CA"]).unwrap().as_str(),
            "en"
        );
        assert_eq!(ex.language("x", &["de"]), None);
        assert_eq!(ex.language("x", &[]), None);
    }

    #[test]
    fn empty_oversized_and_odd_input_never_panics() {
        let data = data();
        let ex = Extractor::new(&data);
        assert_eq!(
            ex.post("   \n\t ", &["en"], at(0), at(0)).dropped,
            Some(Dropped::Empty)
        );
        let long = "storm in Calgary ".repeat(500);
        assert!(
            ex.post(&long, &["en"], at(0), at(0)).events.len() <= 1,
            "cut to the limit, one pair"
        );
        for odd in [
            "\u{0}",
            "🌧️🌧️🌧️",
            "snow\u{200b}Calgary",
            &"é".repeat(5000),
            "Calgary",
            "snow",
        ] {
            let _ = ex.post(odd, &["en"], at(0), at(0));
        }
    }

    #[test]
    fn nothing_from_the_text_reaches_the_outcome() {
        let data = data();
        let ex = Extractor::new(&data);
        // Distinctive strings of the kind that must never be kept: a handle, a DID, a link, an address, a name.
        let secrets = [
            "zebra-handle.bsky.social",
            "did:plc:abcdefghij",
            "https://example.com/secret-path",
            "203.0.113.77",
            "Quentin Zarkov",
        ];
        let text = "Quentin Zarkov says heavy snow in Calgary @zebra-handle.bsky.social did:plc:abcdefghij https://example.com/secret-path from 203.0.113.77";
        let out = ex.post(text, &["en"], at(1), at(2));
        assert_eq!(out.events.len(), 1);
        let shown = format!("{out:?}{:?}", out.events);
        for secret in secrets {
            assert!(!shown.contains(secret), "{secret} leaked");
        }
        // The dropped paths do not carry text either.
        let dropped = ex.post(
            "Quentin Zarkov said nothing about the sky",
            &["en"],
            at(1),
            at(2),
        );
        assert!(!format!("{dropped:?}").contains("Zarkov"));
    }

    #[test]
    fn quakes_link_to_the_nearest_place_within_the_distance() {
        let data = data();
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

    /// A rough speed check that runs with the tests: far above the Jetstream rate even in a debug build.
    #[test]
    fn throughput_is_far_above_the_jetstream_rate() {
        let (data, fx) = (data(), fixtures());
        let ex = Extractor::new(&data);
        let started = std::time::Instant::now();
        let mut n = 0u64;
        for _ in 0..20 {
            for case in &fx.posts {
                let tags: Vec<&str> = case.langs.iter().map(String::as_str).collect();
                let _ = ex.post(&case.text, &tags, at(0), at(0));
                n += 1;
            }
        }
        let per_second = n as f64 / started.elapsed().as_secs_f64();
        assert!(per_second > 500.0, "{per_second:.0} posts/s");
    }
}
