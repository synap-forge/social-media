//! The routes and the follower, against a scripted feed instead of Fluss.

use crate::api::{App, router};
use crate::follow::{Changes, Feed, FeedError, Shared, follow, now_ms};
use crate::view::{Alert, Change, GapRow, HOUR_MS, Quake, Row, TableKind, View};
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
    };
    (router(app, &PathBuf::from("no-such-folder")), place)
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

fn gap(place: &str, topic: &str, hour_ms: i64, posts: i64, verdict: &str) -> Row {
    Row::Gap(GapRow {
        place_id: place.into(),
        topic: topic.into(),
        hour_ms,
        posts,
        zscore: None,
        chatter_level: Some(0),
        alert_severity: 0,
        measured_severity: 0,
        gap: Some(0),
        verdict: verdict.into(),
        lead_hours: None,
    })
}

fn loaded(rows: Vec<Row>) -> Shared {
    let shared = Shared::default();
    let mut view = shared.write().unwrap();
    for kind in TableKind::ALL {
        let of_kind = if kind == TableKind::Gap {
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
        .replace(TableKind::Gap, Vec::new(), now_ms());
    let (router, place) = app(shared);
    let (status, cache, body) = get(&router, &format!("/api/places/{place}/status")).await;
    assert_eq!((status, cache.as_deref()), (503, Some("no-store")));
    assert_eq!(body["error"], "loading");
    // The place list comes from data/watchlist and needs no table.
    assert_eq!(get(&router, "/api/places").await.0, 200);
}

#[tokio::test]
async fn rejects_places_that_are_not_on_the_watchlist() {
    let (router, _) = app(loaded(Vec::new()));
    for id in ["999999999999", "abc", "1%27%20OR%201%3D1", "%2E%2E"] {
        for element in ["status", "now", "lanes"] {
            let (status, cache, _) = get(&router, &format!("/api/places/{id}/{element}")).await;
            assert_eq!(
                (status, cache.as_deref()),
                (404, Some("no-store")),
                "{id} {element}"
            );
        }
    }
    assert_eq!(get(&router, "/api/nothing").await.0, 404);
}

#[tokio::test]
async fn banner_lanes_and_world_come_from_the_latest_scored_hour() {
    let place = data().places.iter().next().unwrap().id.as_str().to_string();
    let (router, _) = app(loaded(vec![
        gap(&place, "wind", HOUR - HOUR_MS, 7, "agreement"),
        gap(&place, "rain", HOUR, 2, "quiet"),
        gap(&place, "storm", HOUR, 9, "unexplained_chatter"),
    ]));

    let (status, cache, body) = get(&router, &format!("/api/places/{place}/status")).await;
    assert_eq!((status, cache.as_deref()), (200, Some("public, max-age=5")));
    assert_eq!(body["as_of_hour_ms"], HOUR);
    assert_eq!(body["stale"], false);
    assert_eq!(body["data"]["verdict"], "unexplained_chatter");
    assert_eq!(body["data"]["topic"], "storm");

    let hours = get(&router, &format!("/api/places/{place}/lanes")).await.2;
    let hours = hours["data"].as_array().unwrap();
    assert_eq!(hours.len(), 48);
    assert_eq!(hours[47]["posts"], 11);
    assert_eq!(hours[46]["posts"], 7);
    assert_eq!(hours[0]["posts"], 0);

    let world = get(&router, "/api/world").await.2;
    let spots = world["data"].as_array().unwrap();
    assert_eq!(spots.len(), data().places.len());
    let of = |id: &str| spots.iter().find(|s| s["id"] == id).unwrap().clone();
    assert_eq!(of(&place)["verdict"], "unexplained_chatter");
    assert_eq!(
        spots.iter().filter(|s| s["verdict"] == "quiet").count(),
        spots.len() - 1
    );
}

#[test]
fn keeps_only_what_the_page_shows() {
    let now = HOUR;
    let mut view = View::default();
    view.replace(
        TableKind::Gap,
        vec![
            gap("1", "rain", HOUR, 1, "quiet"),
            gap("1", "rain", HOUR - 47 * HOUR_MS, 1, "quiet"),
            gap("1", "rain", HOUR - 48 * HOUR_MS, 1, "quiet"),
        ],
        now,
    );
    assert_eq!(view.gaps().count(), 2);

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

    let quake = Row::Quake(Quake {
        quake_id: "q".into(),
        event_time_ms: now,
        magnitude: Some(4.0),
        depth_km: None,
        latitude: 0.0,
        longitude: 0.0,
        place_id: None,
        distance_km: None,
    });
    view.apply(vec![Change::Put(quake.clone())], now);
    assert_eq!(view.quakes(now).len(), 1);
    view.apply(vec![Change::Delete(quake)], now);
    assert!(view.quakes(now).is_empty());
}

/// Gives each table one row; the gap table fails once while followed and stays down until `up` is set again.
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
        let rows = if kind == TableKind::Gap {
            let mut opened = self.opened.lock().unwrap();
            *opened += 1;
            vec![gap("1", "rain", HOUR, i64::from(*opened), "quiet")]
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
        if self.kind == TableKind::Gap && !*self.up.lock().unwrap() {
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
    let posts = || shared.read().unwrap().gaps().map(|r| r.posts).sum::<i64>();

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
