//! The public routes, one per page element. Visitors choose a place id and nothing else.

use crate::follow::{Shared, now_ms};
use crate::guard::{Guard, guard};
use crate::view::{GapRow, HOUR_MS, KEEP_HOURS, View};
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use event_model::codes::PlaceId;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
use std::hash::{DefaultHasher, Hasher};
use std::sync::Arc;
use tower_http::services::ServeDir;
use utoipa::{OpenApi, ToSchema};
use watchlist::{Place, Places};

const CACHE: &str = "public, max-age=5";

#[derive(Clone)]
pub struct App {
    pub view: Shared,
    pub places: Arc<Places>,
}

pub fn router(app: App, limits: Arc<Guard>, static_dir: &std::path::Path) -> Router {
    Router::new()
        .route("/api/places", get(places))
        .route("/api/places/{id}/status", get(status))
        .route("/api/places/{id}/now", get(now))
        .route("/api/places/{id}/lanes", get(lanes))
        .route("/api/places/{id}/dashboard", get(dashboard))
        .route("/api/world", get(world))
        .route("/api/quakes", get(quakes))
        .route("/api/openapi.json", get(openapi))
        .route("/api/{*rest}", get(|| async { Refusal::NoSuchRoute }))
        .fallback_service(ServeDir::new(static_dir))
        .layer(from_fn_with_state(limits, guard))
        .with_state(app)
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Chatter vs. Reality dashboard API",
        description = "Read only and public: no token. Every answer also may be `429` (rate limit) or `504` (too slow)."
    ),
    servers(
        (url = "https://api.cognitivebridge.ai/dashboard", description = "Public"),
        (url = "http://127.0.0.1:8000", description = "Local")
    ),
    paths(places, status, now, lanes, dashboard, world, quakes)
)]
pub(crate) struct ApiDoc;

async fn openapi() -> Response {
    ([(header::CACHE_CONTROL, CACHE)], Json(ApiDoc::openapi())).into_response()
}

pub enum Refusal {
    Loading,
    UnknownPlace,
    NoSuchRoute,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (code, message) = match self {
            Refusal::Loading => (StatusCode::SERVICE_UNAVAILABLE, "loading"),
            Refusal::UnknownPlace => (StatusCode::NOT_FOUND, "unknown place"),
            Refusal::NoSuchRoute => (StatusCode::NOT_FOUND, "no such route"),
        };
        (
            code,
            [(header::CACHE_CONTROL, "no-store")],
            Json(BTreeMap::from([("error", message)])),
        )
            .into_response()
    }
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Body<T> {
    /// True while Fluss cannot be followed: the data is the last that was read.
    stale: bool,
    /// The newest scored hour, `null` before anything was scored.
    as_of_hour_ms: Option<i64>,
    data: T,
}

/// Answers from the view, or refuses while it is still loading.
fn answer<T: Serialize>(app: &App, make: impl FnOnce(&View) -> T) -> Result<Response, Refusal> {
    let view = app.view.read().unwrap();
    if !view.ready() {
        return Err(Refusal::Loading);
    }
    let body = Body {
        stale: view.stale(),
        as_of_hour_ms: view.latest_hour(),
        data: make(&view),
    };
    Ok(([(header::CACHE_CONTROL, CACHE)], Json(body)).into_response())
}

fn known<'a>(app: &'a App, id: &str) -> Result<&'a Place, Refusal> {
    PlaceId::new(id)
        .ok()
        .and_then(|id| app.places.get(&id))
        .ok_or(Refusal::UnknownPlace)
}

#[derive(Serialize, ToSchema)]
pub(crate) struct PlaceOut<'a> {
    id: &'a str,
    name: &'a str,
    country: &'a str,
    admin_area: Option<&'a str>,
    latitude: f64,
    longitude: f64,
    timezone: Option<&'a str>,
}

/// From `data/watchlist`, so it needs no table and no loading.
#[utoipa::path(
    get,
    path = "/api/places",
    summary = "The places on the watchlist",
    responses(
        (status = 200, description = "OK", body = Vec<PlaceOut>),
        (status = 503, description = "Too many requests at once"),
    )
)]
async fn places(State(app): State<App>) -> Response {
    let list: Vec<PlaceOut> = app
        .places
        .iter()
        .map(|p| PlaceOut {
            id: p.id.as_str(),
            name: &p.name,
            country: &p.country,
            admin_area: p.admin_area.as_deref(),
            latitude: p.latitude,
            longitude: p.longitude,
            timezone: p.timezone.as_deref(),
        })
        .collect();
    ([(header::CACHE_CONTROL, CACHE)], Json(list)).into_response()
}

/// Which verdict a banner shows when a place has several topics (`docs/dashboard-data.md`).
fn rank(row: &GapRow) -> (u8, i32) {
    let order = match row.verdict.as_str() {
        "unexplained_chatter" => 4,
        "quiet_warning" => 3,
        "agreement" => 2,
        "no_baseline" => 1,
        _ => 0,
    };
    (order, row.gap.map_or(0, i32::abs))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Status {
    /// `null` when nothing was scored yet.
    verdict: Option<String>,
    topic: Option<String>,
    gap: Option<i32>,
    lead_hours: Option<i32>,
}

/// The banner of one place from its rows of the latest scored hour. No row means quiet.
fn banner<'a>(rows: impl Iterator<Item = &'a GapRow>, latest: Option<i64>) -> Status {
    // The topic breaks a tie, so the banner does not change between two requests.
    let top = rows.max_by(|a, b| (rank(a), &b.topic).cmp(&(rank(b), &a.topic)));
    match top {
        Some(r) => Status {
            verdict: Some(r.verdict.clone()),
            topic: Some(r.topic.clone()),
            gap: r.gap,
            lead_hours: r.lead_hours,
        },
        None => Status {
            verdict: latest.map(|_| "quiet".to_string()),
            topic: None,
            gap: None,
            lead_hours: None,
        },
    }
}

fn status_of(view: &View, place: &str) -> Status {
    let latest = view.latest_hour();
    banner(
        view.gaps()
            .filter(|r| r.place_id == place && Some(r.hour_ms) == latest),
        latest,
    )
}

#[utoipa::path(
    get,
    path = "/api/places/{id}/status",
    summary = "The verdict banner of one place",
    params(("id" = String, Path, description = "A place id from `/api/places`")),
    responses(
        (status = 200, description = "OK", body = Body<Status>),
        (status = 404, description = "Unknown place"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn status(State(app): State<App>, Path(id): Path<String>) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    answer(&app, |view| status_of(view, &place))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Now {
    weather: Option<crate::view::Observation>,
    alerts: Vec<crate::view::Alert>,
}

fn now_of(view: &View, place: &str) -> Now {
    Now {
        weather: view.observation(place).cloned(),
        alerts: view.alerts(place, now_ms()).into_iter().cloned().collect(),
    }
}

#[utoipa::path(
    get,
    path = "/api/places/{id}/now",
    summary = "Current weather and active alerts of one place",
    params(("id" = String, Path, description = "A place id from `/api/places`")),
    responses(
        (status = 200, description = "OK", body = Body<Now>),
        (status = 404, description = "Unknown place"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn now(State(app): State<App>, Path(id): Path<String>) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    answer(&app, |view| now_of(view, &place))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Topic {
    topic: String,
    posts: i64,
    chatter_level: Option<i32>,
    zscore: Option<f64>,
    alert: i32,
    measured: i32,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Hour {
    hour_ms: i64,
    alert: i32,
    measured: i32,
    posts: i64,
    /// `null` when no topic of the hour could be judged yet.
    chatter_level: Option<i32>,
    topics: Vec<Topic>,
}

/// The three lanes: the last 48 scored hours, oldest first, quiet hours included.
fn lanes_of(view: &View, place: &str) -> Vec<Hour> {
    let Some(latest) = view.latest_hour() else {
        return Vec::new();
    };
    let mut rows: Vec<&GapRow> = view.gaps().filter(|r| r.place_id == place).collect();
    rows.sort_by(|a, b| (a.hour_ms, &a.topic).cmp(&(b.hour_ms, &b.topic)));
    (0..KEEP_HOURS)
        .rev()
        .map(|back| {
            let hour_ms = latest - back * HOUR_MS;
            let of_hour: Vec<&&GapRow> = rows.iter().filter(|r| r.hour_ms == hour_ms).collect();
            let quiet = of_hour.is_empty();
            Hour {
                hour_ms,
                alert: of_hour.iter().map(|r| r.alert_severity).max().unwrap_or(0),
                measured: of_hour
                    .iter()
                    .map(|r| r.measured_severity)
                    .max()
                    .unwrap_or(0),
                posts: of_hour.iter().map(|r| r.posts).sum(),
                chatter_level: if quiet {
                    Some(0)
                } else {
                    of_hour.iter().filter_map(|r| r.chatter_level).max()
                },
                topics: of_hour
                    .iter()
                    .map(|r| Topic {
                        topic: r.topic.clone(),
                        posts: r.posts,
                        chatter_level: r.chatter_level,
                        zscore: r.zscore,
                        alert: r.alert_severity,
                        measured: r.measured_severity,
                    })
                    .collect(),
            }
        })
        .collect()
}

#[utoipa::path(
    get,
    path = "/api/places/{id}/lanes",
    summary = "The last 48 scored hours of one place, oldest first",
    params(("id" = String, Path, description = "A place id from `/api/places`")),
    responses(
        (status = 200, description = "OK", body = Body<Vec<Hour>>),
        (status = 404, description = "Unknown place"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn lanes(State(app): State<App>, Path(id): Path<String>) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    answer(&app, |view| lanes_of(view, &place))
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Spot<'a> {
    id: &'a str,
    latitude: f64,
    longitude: f64,
    #[serde(flatten)]
    status: Status,
}

/// The world strip: the banner of every place.
fn world_of<'a>(app: &'a App, view: &View) -> Vec<Spot<'a>> {
    let latest = view.latest_hour();
    let mut rows: HashMap<&str, Vec<&GapRow>> = HashMap::new();
    for r in view.gaps().filter(|r| Some(r.hour_ms) == latest) {
        rows.entry(r.place_id.as_str()).or_default().push(r);
    }
    app.places
        .iter()
        .map(|p| Spot {
            id: p.id.as_str(),
            latitude: p.latitude,
            longitude: p.longitude,
            status: banner(
                rows.get(p.id.as_str()).into_iter().flatten().copied(),
                latest,
            ),
        })
        .collect()
}

#[utoipa::path(
    get,
    path = "/api/world",
    summary = "The verdict of every place",
    responses(
        (status = 200, description = "OK", body = Body<Vec<Spot>>),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn world(State(app): State<App>) -> Result<Response, Refusal> {
    answer(&app, |view| world_of(&app, view))
}

fn quakes_of(view: &View) -> Vec<crate::view::Quake> {
    view.quakes(now_ms()).into_iter().cloned().collect()
}

#[utoipa::path(
    get,
    path = "/api/quakes",
    summary = "Recent earthquakes",
    responses(
        (status = 200, description = "OK", body = Body<Vec<crate::view::Quake>>),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn quakes(State(app): State<App>) -> Result<Response, Refusal> {
    answer(&app, quakes_of)
}

#[derive(Serialize, ToSchema)]
pub(crate) struct Everything<'a> {
    status: Status,
    now: Now,
    lanes: Vec<Hour>,
    world: Vec<Spot<'a>>,
    quakes: Vec<crate::view::Quake>,
}

/// Everything one place view shows, in one request. The `ETag` is of the content, so a client that sends it back gets
/// `304` and no body while nothing has changed.
#[utoipa::path(
    get,
    path = "/api/places/{id}/dashboard",
    summary = "Everything one place view shows, in one request",
    params(("id" = String, Path, description = "A place id from `/api/places`")),
    responses(
        (status = 200, description = "OK", body = Body<Everything>),
        (status = 304, description = "Unchanged since the `ETag` sent in `If-None-Match`"),
        (status = 404, description = "Unknown place"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn dashboard(
    State(app): State<App>,
    Path(id): Path<String>,
    request: HeaderMap,
) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    let response = {
        let view = app.view.read().unwrap();
        if !view.ready() {
            return Err(Refusal::Loading);
        }
        serde_json::to_vec(&Body {
            stale: view.stale(),
            as_of_hour_ms: view.latest_hour(),
            data: Everything {
                status: status_of(&view, &place),
                now: now_of(&view, &place),
                lanes: lanes_of(&view, &place),
                world: world_of(&app, &view),
                quakes: quakes_of(&view),
            },
        })
    };
    let body = response.expect("plain data always serialises");
    let mut hash = DefaultHasher::new();
    hash.write(&body);
    let etag = format!("\"{:016x}\"", hash.finish());
    let unchanged = request
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|sent| {
            sent.split(',')
                .any(|t| t.trim().trim_start_matches("W/") == etag)
        });
    let headers = [
        (header::CACHE_CONTROL, CACHE.to_string()),
        (header::ETAG, etag),
    ];
    Ok(if unchanged {
        (StatusCode::NOT_MODIFIED, headers).into_response()
    } else {
        (headers, [(header::CONTENT_TYPE, "application/json")], body).into_response()
    })
}
