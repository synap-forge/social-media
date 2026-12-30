//! The routes and the follower, against a scripted feed instead of Fluss.

use crate::api::{App, router};
use crate::follow::{Changes, Feed, FeedError, Shared, follow, now_ms};
use crate::guard::Guard;
use crate::search::{self, Embedder};
use crate::view::{Activity, Alert, Change, HOUR_MS, Label, Post, Row, TableKind, Vector, View};
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::Request;
use collector_runtime::{Shutdown, Stats};
use serde_json::Value;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tower::ServiceExt;
use watchlist::Data;

fn data() -> Data {
    Data::load(&PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../data")).unwrap()
}

fn app(view: Shared) -> (Router, String) {
    let places = data().places;
    let place = places.iter().next().unwrap().id.as_str().to_string();
    let app = App {
        view,
        places: Arc::new(places),
        model: Arc::new(FirstAxis),
        searching: Arc::new(tokio::sync::Semaphore::new(1)),
    };
    let limits = Guard::new(16, Duration::from_secs(5));
    (router(app, limits, &PathBuf::from("no-such-folder")), place)
}

async fn get(router: &Router, path: &str) -> (u16, Option<String>, Value) {
    let response = router
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = response.status().as_u16();
    let cache = response
        .headers()
        .get("cache-control")
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        cache,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

fn window(place: &str, minutes: i32, start_ms: i64, posts: i64) -> Row {
    Row::Activity(Activity {
        place_id: place.into(),
        start_ms,
        minutes,
        posts: Some(posts),
        ..Activity::default()
    })
}

fn loaded(rows: Vec<Row>) -> Shared {
    let shared = Shared::default();
    let mut view = shared.write().unwrap();
    for kind in TableKind::ALL {
        let of_kind = if kind == TableKind::Activity {
            rows.clone()
        } else {
            Vec::new()
        };
        view.replace(kind, of_kind, now_ms());
    }
    drop(view);
    shared
}

const HOUR: i64 = 500_000 * HOUR_MS;

#[tokio::test]
async fn refuses_data_routes_until_every_table_is_loaded() {
    let shared = Shared::default();
    shared
        .write()
        .unwrap()
        .replace(TableKind::Alerts, Vec::new(), now_ms());
    let (router, place) = app(shared);
    let (status, cache, body) = get(&router, &format!("/api/cities/{place}")).await;
    assert_eq!((status, cache.as_deref()), (503, Some("no-store")));
    assert_eq!(body["error"], "loading");
}

#[tokio::test]
async fn rejects_cities_that_are_not_on_the_watchlist_and_removed_routes() {
    let (router, _) = app(loaded(Vec::new()));
    for id in ["999999999999", "abc", "1%27%20OR%201%3D1", "%2E%2E"] {
        let (status, cache, _) = get(&router, &format!("/api/cities/{id}")).await;
        assert_eq!((status, cache.as_deref()), (404, Some("no-store")), "{id}");
    }
    for path in ["/api/nothing", "/api/world", "/api/places"] {
        assert_eq!(get(&router, path).await.0, 404, "{path}");
    }
}

#[test]
fn shows_an_alert_only_while_it_is_in_force() {
    let now = HOUR;
    let mut view = View::default();
    let alert = |expires_ms, is_active| Alert {
        alert_id: "a".into(),
        place_id: "1".into(),
        event: "wind warning".into(),
        severity: None,
        effective_ms: None,
        expires_ms,
        is_active,
    };
    view.apply(
        vec![Change::Put(Row::Alert(alert(Some(now + 1), true)))],
        now,
    );
    assert_eq!(view.alerts("1", now).len(), 1);
    // Expired although no message said so, then cancelled.
    assert!(view.alerts("1", now + 2).is_empty());
    view.apply(vec![Change::Put(Row::Alert(alert(None, false)))], now);
    assert!(view.alerts("1", now).is_empty());
}

/// Gives each table one row; the activity table fails once while followed and stays down until `up` is set again.
struct Script {
    up: Arc<Mutex<bool>>,
    opened: Arc<Mutex<u32>>,
}

struct Scripted {
    kind: TableKind,
    up: Arc<Mutex<bool>>,
}

impl Feed for Script {
    type Changes = Scripted;

    async fn open(&self, kind: TableKind) -> Result<(Vec<Row>, Scripted), FeedError> {
        if !*self.up.lock().unwrap() {
            return Err("Fluss is down".into());
        }
        let rows = if kind == TableKind::Activity {
            let mut opened = self.opened.lock().unwrap();
            *opened += 1;
            vec![window("1", 60, now_ms(), i64::from(*opened))]
        } else {
            Vec::new()
        };
        Ok((
            rows,
            Scripted {
                kind,
                up: self.up.clone(),
            },
        ))
    }
}

impl Changes for Scripted {
    async fn next(&mut self) -> Result<Vec<Change>, FeedError> {
        tokio::time::sleep(Duration::from_secs(1)).await;
        if self.kind == TableKind::Activity && !*self.up.lock().unwrap() {
            return Err("Fluss is down".into());
        }
        Ok(Vec::new())
    }
}

#[tokio::test(start_paused = true)]
async fn serves_the_last_data_during_a_fluss_outage_and_reloads_after_it() {
    let up = Arc::new(Mutex::new(true));
    let feed = Arc::new(Script {
        up: up.clone(),
        opened: Arc::default(),
    });
    let shared = Shared::default();
    let stats = Stats::new("test", None);
    let (_shutdown, token) = Shutdown::new();
    for kind in TableKind::ALL {
        tokio::spawn(follow(
            feed.clone(),
            kind,
            shared.clone(),
            stats.clone(),
            token.clone(),
        ));
    }
    let posts = || {
        let view = shared.read().unwrap();
        view.activity().filter_map(|a| a.posts).sum::<i64>()
    };

    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(stats.health().healthy);
    assert!(!shared.read().unwrap().stale());
    assert_eq!(posts(), 1);

    *up.lock().unwrap() = false;
    tokio::time::sleep(Duration::from_secs(90)).await;
    assert!(shared.read().unwrap().stale());
    assert!(shared.read().unwrap().ready());
    assert_eq!(posts(), 1, "the last data is still served");

    *up.lock().unwrap() = true;
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(!shared.read().unwrap().stale());
    assert_eq!(posts(), 2, "the table was loaded again");
}

async fn fetch(router: &Router, path: &str) -> axum::response::Response {
    router
        .clone()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

#[tokio::test]
async fn sets_security_headers_counts_requests_and_refuses_when_full() {
    let places = Arc::new(data().places);
    let app = App {
        view: loaded(Vec::new()),
        places,
        model: Arc::new(FirstAxis),
        searching: Arc::new(tokio::sync::Semaphore::new(1)),
    };
    let limits = Guard::new(0, Duration::from_secs(5));
    let full = router(
        app.clone(),
        limits.clone(),
        &PathBuf::from("no-such-folder"),
    );
    let refused = fetch(&full, "/api/cities").await;
    assert_eq!(refused.status(), 503);
    assert_eq!(refused.headers()["retry-after"], "5");
    assert_eq!(refused.headers()["x-content-type-options"], "nosniff");

    let limits_ok = Guard::new(1, Duration::from_secs(5));
    let open = router(app, limits_ok.clone(), &PathBuf::from("no-such-folder"));
    let answered = fetch(&open, "/api/cities").await;
    assert_eq!(answered.headers()["x-frame-options"], "DENY");
    assert!(answered.headers().contains_key("content-security-policy"));

    assert!(
        limits
            .render()
            .contains("dashboard_requests_rejected_total 1")
    );
    assert!(
        limits_ok
            .render()
            .contains("dashboard_requests_total{class=\"2xx\"} 1")
    );
}

/// Loads at first, then never answers again, as a connection that drops packets would.
struct Silent {
    opened: Mutex<u32>,
}

struct Never;

impl Feed for Silent {
    type Changes = Never;

    async fn open(&self, _: TableKind) -> Result<(Vec<Row>, Never), FeedError> {
        let first = {
            let mut opened = self.opened.lock().unwrap();
            *opened += 1;
            *opened as usize <= TableKind::ALL.len()
        };
        if !first {
            std::future::pending::<()>().await;
        }
        Ok((Vec::new(), Never))
    }
}

impl Changes for Never {
    async fn next(&mut self) -> Result<Vec<Change>, FeedError> {
        std::future::pending().await
    }
}

#[tokio::test(start_paused = true)]
async fn a_feed_that_stops_answering_is_reported_as_stale() {
    let shared = Shared::default();
    let feed = Arc::new(Silent {
        opened: Mutex::new(0),
    });
    let (_shutdown, token) = Shutdown::new();
    for kind in TableKind::ALL {
        tokio::spawn(follow(
            feed.clone(),
            kind,
            shared.clone(),
            Stats::new("test", None),
            token.clone(),
        ));
    }
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(!shared.read().unwrap().stale());
    tokio::time::sleep(Duration::from_secs(60)).await;
    assert!(shared.read().unwrap().stale());
    assert!(shared.read().unwrap().ready());
    // Loading that hangs is given up too, and tried again.
    tokio::time::sleep(Duration::from_secs(600)).await;
    assert!(*feed.opened.lock().unwrap() as usize > 2 * TableKind::ALL.len());
}

#[tokio::test]
async fn the_openapi_file_describes_every_route_and_each_one_answers() {
    let (router, place) = app(loaded(Vec::new()));
    let (status, _, spec) = get(&router, "/api/openapi.json").await;
    assert_eq!(status, 200);
    let paths = spec["paths"].as_object().unwrap();
    assert_eq!(paths.len(), 6, "{:?}", paths.keys());
    // Search is the one route that is asked with a body.
    assert!(paths["/api/search"]["post"].is_object());
    assert_eq!(ask(&router, r#"{"q":"snow"}"#).await.0, 200);
    for path in paths.keys().filter(|&p| p != "/api/search") {
        let real = path
            .replace("{id}", &place)
            .replace("{category}", "sport")
            .replace("{page}", "0");
        let (status, ..) = get(&router, &real).await;
        assert_eq!(status, 200, "{path}");
    }
    // Every schema that is referred to is in the file.
    let text = spec.to_string();
    for part in text.split("#/components/schemas/").skip(1) {
        let name = part.split('"').next().unwrap();
        assert!(spec["components"]["schemas"][name].is_object(), "{name}");
    }
}

#[tokio::test]
async fn a_city_shows_its_hours_minutes_and_weather_without_its_own_name() {
    let shared = loaded(Vec::new());
    let (router, place) = app(shared.clone());
    let name = data().places.iter().next().unwrap().name.to_lowercase();
    let now = now_ms();
    let this_hour = now - now.rem_euclid(HOUR_MS);
    let row = |minutes: i32, start_ms: i64, posts: i64| {
        Change::Put(Row::Activity(Activity {
            place_id: place.clone(),
            start_ms,
            minutes,
            posts: Some(posts),
            authors: Some(posts - 1),
            words: [(name.clone(), 9), ("snow".to_string(), 3)].into(),
            ..Activity::default()
        }))
    };
    shared.write().unwrap().apply(
        vec![
            row(60, this_hour, 5),
            row(60, this_hour - HOUR_MS, 7),
            row(60, this_hour - 30 * HOUR_MS, 100),
            row(60, this_hour - 200 * HOUR_MS, 100),
            row(1, now - now.rem_euclid(60_000), 2),
            row(1, this_hour - 3 * HOUR_MS, 2),
        ],
        now,
    );
    let (status, _, body) = get(&router, &format!("/api/cities/{place}")).await;
    assert_eq!(status, 200);
    let hours = body["data"]["hours"].as_array().unwrap();
    // The one from 200 hours ago is past the week that is kept; oldest first.
    assert_eq!(hours.len(), 3);
    assert_eq!(hours[2]["posts"], 5);
    assert_eq!(hours[2]["words"], serde_json::json!({"snow": 3}));
    assert_eq!(body["data"]["minutes"].as_array().unwrap().len(), 1);

    let (status, _, body) = get(&router, "/api/cities").await;
    assert_eq!(status, 200);
    let dot = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == place.as_str())
        .unwrap();
    // Everything kept: this hour, the one before and the one 30 hours ago.
    assert_eq!(dot["posts"], 112);
    let (_, _, narrow) = get(&router, &format!("/api/cities?from={this_hour}")).await;
    let found = narrow["data"].as_array().unwrap();
    let dot = found.iter().find(|c| c["id"] == place.as_str()).unwrap();
    assert_eq!(dot["posts"], 5);
    assert_eq!(
        dot["name"],
        data().places.iter().next().unwrap().name.as_str()
    );
    assert_eq!(get(&router, "/api/cities/999999999999").await.0, 404);
}

#[tokio::test]
async fn shows_the_newest_posts_of_a_city_and_drops_deleted_ones() {
    let shared = loaded(Vec::new());
    let (router, place) = app(shared.clone());
    let now = now_ms();
    let post = |key: &str, age_ms: i64, text: &str| {
        Row::Post(Post {
            place_id: place.clone(),
            author_key: "author-fingerprint".into(),
            post_key: key.into(),
            time_ms: now - age_ms,
            matched_by: "text".into(),
            text: text.into(),
            languages: vec!["en".into()],
            category: None,
        })
    };
    let put = |row| Change::Put(row);
    shared.write().unwrap().apply(
        vec![
            put(post("a", 60_000, "older, ask @bo.bsky.social")),
            put(post("b", 1_000, "newer")),
            put(post("c", 2_000, "porn")),
            put(post("d", 25 * HOUR_MS, "too old")),
            put(post("e", 3_000, "to be deleted")),
            Change::Delete(post("e", 3_000, "to be deleted")),
        ],
        now,
    );
    let (status, _, body) = get(&router, &format!("/api/cities/{place}/posts")).await;
    assert_eq!(status, 200);
    let texts: Vec<&str> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["text"].as_str().unwrap())
        .collect();
    assert_eq!(texts, ["newer", "older, ask @…"]);
    assert!(!body.to_string().contains("fingerprint"));

    let many = (0..80)
        .map(|i| put(post(&format!("n{i}"), i, "hello")))
        .collect();
    shared.write().unwrap().apply(many, now);
    let (_, _, body) = get(&router, &format!("/api/cities/{place}/posts")).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 50);
}

#[tokio::test]
async fn counts_categories_by_hour_and_tags_only_sure_posts() {
    let now = now_ms();
    let hour = now - now.rem_euclid(HOUR_MS);
    let shared = loaded(Vec::new());
    let (router, place) = app(shared.clone());
    let label = |key: &str, category: &str, score: f64| Label {
        place_id: place.clone(),
        author_key: "author-fingerprint".into(),
        post_key: key.into(),
        time_ms: hour,
        category: category.into(),
        score,
    };
    let post = Post {
        place_id: place.clone(),
        author_key: "author-fingerprint".into(),
        post_key: "a".into(),
        time_ms: hour,
        matched_by: "text".into(),
        text: "a goal".into(),
        languages: Vec::new(),
        category: None,
    };
    let unsure = Post {
        post_key: "b".into(),
        text: "hmm".into(),
        ..post.clone()
    };
    shared.write().unwrap().apply(
        vec![
            Change::Put(window(&place, 60, hour, 2)),
            Change::Put(Row::Post(post)),
            Change::Put(Row::Post(unsure)),
            Change::Put(Row::Label(label("a", "sport", 0.9))),
            Change::Put(Row::Label(label("b", "politics", 0.2))),
            Change::Put(Row::Label(label("c", "travel", 0.5))),
            Change::Delete(Row::Label(label("c", "travel", 0.5))),
        ],
        now,
    );

    let (_, _, body) = get(&router, &format!("/api/cities/{place}")).await;
    assert_eq!(
        body["data"]["hours"][0]["categories"],
        serde_json::json!({"sport": 1, "unclear": 1})
    );
    let (_, _, body) = get(&router, &format!("/api/cities/{place}/posts")).await;
    let tags: Vec<(&str, Option<&str>)> = body["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["text"].as_str().unwrap(), p["category"].as_str()))
        .collect();
    assert!(tags.contains(&("a goal", Some("sport"))));
    assert!(tags.contains(&("hmm", None)));
    assert!(!body.to_string().contains("fingerprint"));
}

#[tokio::test]
async fn lists_the_posts_of_a_category_over_all_cities_once_each() {
    let now = now_ms();
    let shared = loaded(Vec::new());
    let (router, _) = app(shared.clone());
    let places = data().places;
    let two: Vec<String> = places
        .iter()
        .take(2)
        .map(|p| p.id.as_str().to_string())
        .collect();
    let mut changes = Vec::new();
    let mut add = |place: &str, key: String, age: i64, category: &str, score: f64| {
        changes.push(Change::Put(Row::Post(Post {
            place_id: place.into(),
            author_key: "author-fingerprint".into(),
            post_key: key.clone(),
            time_ms: now - age,
            matched_by: "text".into(),
            text: format!("post {key}"),
            languages: Vec::new(),
            category: None,
        })));
        changes.push(Change::Put(Row::Label(Label {
            place_id: place.into(),
            author_key: "author-fingerprint".into(),
            post_key: key,
            time_ms: now - age,
            category: category.into(),
            score,
        })));
    };
    // One post about both cities, more sport posts than one page or one city lists, one doubtful and one old.
    add(&two[0], "both".into(), 0, "sport", 0.9);
    add(&two[1], "both".into(), 0, "sport", 0.9);
    for i in 1..=120 {
        add(&two[0], format!("s{i}"), i * 1_000, "sport", 0.9);
    }
    add(&two[0], "travel".into(), 5, "travel", 0.9);
    add(&two[0], "unsure".into(), 6, "sport", 0.1);
    add(&two[0], "old".into(), 25 * HOUR_MS, "sport", 0.9);
    shared.write().unwrap().apply(changes, now);

    // Counts come from the labels, so they reach past the day of texts.
    let (_, _, all) = get(&router, "/api/categories").await;
    assert_eq!(all["data"][0]["posts"], 122);
    let day = now - 24 * HOUR_MS;
    let (status, _, body) = get(&router, &format!("/api/categories?from={day}")).await;
    assert_eq!(status, 200);
    assert_eq!(
        body["data"],
        serde_json::json!([{"category": "sport", "posts": 121}, {"category": "travel", "posts": 1}])
    );
    let (_, _, first) = get(&router, "/api/categories/sport/posts/0").await;
    assert_eq!(first["data"]["total"], 121);
    assert_eq!(first["data"]["posts"].as_array().unwrap().len(), 100);
    assert_eq!(first["data"]["posts"][0]["text"], "post both");
    assert_eq!(
        first["data"]["posts"][0]["cities"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    assert!(!first.to_string().contains("fingerprint"));
    let (_, _, second) = get(&router, "/api/categories/sport/posts/1").await;
    assert_eq!(second["data"]["posts"].as_array().unwrap().len(), 21);
    assert_eq!(second["data"]["posts"][20]["text"], "post s120");
    let (_, _, none) = get(&router, "/api/categories/unclear/posts/0").await;
    assert_eq!(none["data"]["total"], 0);

    let (_, _, city) = get(&router, &format!("/api/cities/{}/posts", two[0])).await;
    assert_eq!(city["data"].as_array().unwrap().len(), 50);
}

#[tokio::test]
async fn a_window_narrows_the_answer() {
    let shared = loaded(Vec::new());
    let (router, place) = app(shared.clone());
    let now = now_ms();
    let this_hour = now - now.rem_euclid(HOUR_MS);
    let row = |back: i64| Change::Put(window(&place, 60, this_hour - back * HOUR_MS, back + 1));
    shared
        .write()
        .unwrap()
        .apply(vec![row(0), row(10), row(100)], now);
    let posts = async |query: String| -> Vec<i64> {
        let (status, _, body) = get(&router, &format!("/api/cities/{place}{query}")).await;
        assert_eq!(status, 200);
        let hours = body["data"]["hours"].as_array().unwrap();
        hours.iter().map(|h| h["posts"].as_i64().unwrap()).collect()
    };
    assert_eq!(posts(String::new()).await, [101, 11, 1]);
    let from = this_hour - 10 * HOUR_MS;
    assert_eq!(posts(format!("?from={from}")).await, [11, 1]);
    assert_eq!(posts(format!("?from={from}&to={this_hour}")).await, [11]);

    for query in ["?from=yesterday", "?from=5&to=5"] {
        let (status, cache, _) = get(&router, &format!("/api/cities/{place}{query}")).await;
        assert_eq!(status, 400);
        assert_eq!(cache.as_deref(), Some("no-store"));
    }
}

/// A stand-in model: every query points along the first axis.
struct FirstAxis;

impl Embedder for FirstAxis {
    fn embed(&self, _: &str) -> Result<Vec<i8>, String> {
        Ok(axis(100, 0))
    }
}

/// A vector with `along` on the first axis and `across` on the second: the more across, the further from the query.
fn axis(along: i8, across: i8) -> Vec<i8> {
    let mut vector = vec![0; search::SIZE];
    (vector[0], vector[1]) = (along, across);
    vector
}

fn said(place: &str, key: &str, text: &str, time_ms: i64) -> Row {
    Row::Post(Post {
        place_id: place.into(),
        author_key: "a".into(),
        post_key: key.into(),
        time_ms,
        matched_by: "text".into(),
        text: text.into(),
        languages: vec!["en".into()],
        category: None,
    })
}

fn vector(place: &str, key: &str, embedding: Vec<i8>, model: &str) -> Vector {
    Vector {
        place_id: place.into(),
        author_key: "a".into(),
        post_key: key.into(),
        time_ms: now_ms(),
        model: model.into(),
        embedding,
    }
}

async fn ask(router: &Router, body: &str) -> (u16, Option<String>, Value) {
    let response = router
        .clone()
        .oneshot(
            Request::post("/api/search")
                .header("content-type", "application/json")
                .body(Body::from(body.to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    let status = response.status().as_u16();
    let cache = response
        .headers()
        .get("cache-control")
        .map(|v| v.to_str().unwrap().to_string());
    let bytes = to_bytes(response.into_body(), usize::MAX).await.unwrap();
    (
        status,
        cache,
        serde_json::from_slice(&bytes).unwrap_or(Value::Null),
    )
}

#[tokio::test]
async fn search_lists_the_closest_posts_first_and_forgets_deleted_ones() {
    let shared = loaded(Vec::new());
    let (router, place) = app(shared.clone());
    let other = data().places.iter().nth(1).unwrap().id.as_str().to_string();
    let now = now_ms();
    let put = |row| Change::Put(row);
    let of = |place: &str, key: &str, v| put(Row::Vector(vector(place, key, v, search::MODEL)));
    shared.write().unwrap().apply(
        vec![
            put(said(&place, "far", "far", now)),
            of(&place, "far", axis(10, 100)),
            put(said(&place, "near", "near, says @ann.bsky.social", now)),
            put(said(&other, "near", "near, says @ann.bsky.social", now)),
            of(&place, "near", axis(100, 5)),
            of(&other, "near", axis(100, 5)),
            // The same words again, a little further away: listed once.
            put(said(&place, "again", "far", now)),
            of(&place, "again", axis(5, 100)),
            put(said(&place, "no-vector", "not embedded yet", now)),
            put(said(&place, "old-model", "old model", now)),
            put(Row::Vector(vector(
                &place,
                "old-model",
                axis(100, 0),
                "another",
            ))),
            put(said(&place, "old", "yesterday", now - 25 * HOUR_MS)),
            of(&place, "old", axis(100, 0)),
        ],
        now,
    );

    let (status, cache, body) = ask(&router, r#"{"q":"anything"}"#).await;
    assert_eq!((status, cache.as_deref()), (200, Some("no-store")));
    assert_eq!(body["data"]["searched"], 3);
    let posts = body["data"]["posts"].as_array().unwrap();
    let texts: Vec<&str> = posts.iter().map(|p| p["text"].as_str().unwrap()).collect();
    assert_eq!(texts, ["near, says @…", "far"]);
    assert_eq!(posts[0]["cities"].as_array().unwrap().len(), 2);
    assert!(posts[0].get("author_key").is_none() && posts[0].get("post_key").is_none());

    // A deleted post is gone from search, its vector or not.
    shared.write().unwrap().apply(
        vec![
            Change::Delete(said(&place, "near", "", now)),
            Change::Delete(said(&other, "near", "", now)),
        ],
        now,
    );
    let (_, _, body) = ask(&router, r#"{"q":"anything"}"#).await;
    assert_eq!(body["data"]["posts"][0]["text"], "far");
    assert_eq!(body["data"]["searched"], 2);
}

#[tokio::test]
async fn search_refuses_what_is_not_a_short_query_and_waits_for_the_vectors() {
    let (router, _) = app(loaded(Vec::new()));
    let long = format!(r#"{{"q":"{}"}}"#, "x".repeat(101));
    let huge = format!(r#"{{"q":"{}"}}"#, "x".repeat(5000));
    for body in ["", "{}", r#"{"q":" a "}"#, "q=snow", &long, &huge] {
        assert_eq!(ask(&router, body).await.0, 400, "{body:.40}");
    }
    assert_eq!(get(&router, "/api/search?q=snow").await.0, 405);

    // Everything but the vectors: the page works, search says it is loading.
    let shared = Shared::default();
    for kind in TableKind::ALL {
        if kind != TableKind::Vectors {
            shared.write().unwrap().replace(kind, Vec::new(), now_ms());
        }
    }
    let (router, place) = app(shared);
    assert_eq!(get(&router, &format!("/api/cities/{place}")).await.0, 200);
    let (status, _, body) = ask(&router, r#"{"q":"snow"}"#).await;
    assert_eq!((status, body["error"].as_str()), (503, Some("loading")));
}
