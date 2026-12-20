//! Throughput of `Extractor::post` on the fixture posts: `cargo run --release -p extractor --example throughput`.

use event_model::Timestamp;
use extractor::Extractor;
use std::path::PathBuf;
use std::time::Instant;
use watchlist::Data;

fn main() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let data = Data::load(&root.join("../../fixtures/data")).expect("data loads");
    let text =
        std::fs::read_to_string(root.join("../../fixtures/posts/posts.json")).expect("fixtures");
    let json: serde_json::Value = serde_json::from_str(&text).expect("json");
    let posts: Vec<(String, Vec<String>)> = json["posts"]
        .as_array()
        .expect("posts")
        .iter()
        .map(|p| {
            let tags = p["langs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|t| t.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default();
            (p["text"].as_str().unwrap_or("").to_string(), tags)
        })
        .collect();
    let ex = Extractor::new(&data);
    let now = Timestamp::now();
    let rounds = 2_000;
    let started = Instant::now();
    let mut events = 0usize;
    for _ in 0..rounds {
        for (text, tags) in &posts {
            let tags: Vec<&str> = tags.iter().map(String::as_str).collect();
            events += ex.post(text, &tags, now, now).events.len();
        }
    }
    let n = rounds * posts.len();
    let secs = started.elapsed().as_secs_f64();
    println!(
        "{n} posts, {events} events in {secs:.2} s: {:.0} posts/s ({:.1} us per post), one core",
        n as f64 / secs,
        secs / n as f64 * 1e6
    );
}
