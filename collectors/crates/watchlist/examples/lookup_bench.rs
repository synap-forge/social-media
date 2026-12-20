//! `cargo run --release -p watchlist --example lookup_bench`: how fast is place and topic lookup in text?
//! The posts are made up (random words, with place names and keywords mixed in); no real post text is used.

use event_model::codes::LanguageCode;
use std::path::{Path, PathBuf};
use std::time::Instant;
use watchlist::{Data, Keywords, Places};

const FILLER: &[&str] = &[
    "the", "a", "is", "so", "very", "today", "tonight", "really", "can't", "believe", "this",
    "weather", "again", "my", "commute", "was", "terrible", "lol", "anyone", "else", "seeing",
    "that", "outside", "right", "now", "stay", "safe",
];

/// A small deterministic generator, so runs are comparable.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[(self.next() % items.len() as u64) as usize]
    }
}

fn posts(n: usize, names: &[String], topics: &[&str]) -> Vec<String> {
    let mut rng = Rng(0x9E3779B97F4A7C15);
    (0..n)
        .map(|_| {
            let len = 12 + (rng.next() % 20) as usize;
            let mut words: Vec<String> = (0..len).map(|_| rng.pick(FILLER).to_string()).collect();
            if rng.next().is_multiple_of(4) {
                let at = (rng.next() % len as u64) as usize;
                words[at] = rng.pick(names).clone();
            }
            if rng.next().is_multiple_of(3) {
                let at = (rng.next() % len as u64) as usize;
                words[at] = rng.pick(topics).to_string();
            }
            words.join(" ")
        })
        .collect()
}

fn run(label: &str, places: &Places, keywords: &Keywords, texts: &[String]) {
    let en = LanguageCode::new("en").unwrap();
    let started = Instant::now();
    let mut place_hits = 0usize;
    let mut topic_hits = 0usize;
    for t in texts {
        place_hits += places.find_in(t, Some(&en)).len();
        topic_hits += keywords.topics_in(&en, t).len();
    }
    let el = started.elapsed();
    println!(
        "{label}: {} posts in {:.2?} = {:.0} posts/s, {:.2} us per post ({place_hits} place hits, {topic_hits} topic hits)",
        texts.len(),
        el,
        texts.len() as f64 / el.as_secs_f64(),
        el.as_secs_f64() * 1e6 / texts.len() as f64
    );
}

fn main() {
    let dir: PathBuf = [env!("CARGO_MANIFEST_DIR"), "..", "..", "fixtures", "data"]
        .iter()
        .collect();
    let data = Data::load(&dir).expect("data loads");
    let names: Vec<String> = data.places.iter().map(|p| p.name.clone()).collect();
    let topics = [
        "storm",
        "wind",
        "rain",
        "snow",
        "heat",
        "fog",
        "flood",
        "earthquake",
    ];
    let texts = posts(300_000, &names, &topics);
    run("shipped data", &data.places, &data.keywords, &texts);

    // 2,000 places: far more than the demo needs, to show lookup does not slow down with the list size.
    let mut json = String::from("{\"places\":[");
    let mut big_names = Vec::new();
    for i in 0..2000 {
        if i > 0 {
            json.push(',');
        }
        let name = format!("Town{i} Springs");
        json.push_str(&format!(
            "{{\"id\":\"{i}\",\"name\":\"{name}\",\"country\":\"CA\",\"latitude\":{},\"longitude\":{},\"aliases\":[\"T{i}\"]}}",
            40.0 + (i % 40) as f64,
            -120.0 + (i % 60) as f64
        ));
        big_names.push(name);
    }
    json.push_str("]}");
    let big = Places::parse(&json, Path::new("synthetic.json"), &data.keywords)
        .expect("synthetic list loads");
    let texts = posts(300_000, &big_names, &topics);
    run("2000 places ", &big, &data.keywords, &texts);
}
