//! The public routes: every city for the map, and one city. Visitors choose a city id and nothing else.

use crate::follow::{Shared, now_ms};
use crate::guard::{Guard, guard};
use crate::posts::PER_PAGE;
use crate::view::{Activity, Alert, HOUR_MS, Observation, Post, View};
use axum::extract::{Path, State};
use axum::http::{StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use event_model::codes::PlaceId;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};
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
        .route("/api/cities", get(cities))
        .route("/api/cities/{id}", get(city))
        .route("/api/cities/{id}/posts", get(posts))
        .route("/api/categories", get(categories))
        .route(
            "/api/categories/{category}/posts/{page}",
            get(category_posts),
        )
        .route("/api/openapi.json", get(openapi))
        .route("/api/{*rest}", get(|| async { Refusal::NoSuchRoute }))
        .fallback_service(ServeDir::new(static_dir))
        .layer(from_fn_with_state(limits, guard))
        .with_state(app)
}

#[derive(OpenApi)]
#[openapi(
    info(
        title = "City voices API",
        description = "Read only and public: no token. Every answer also may be `429` (rate limit) or `504` (too slow)."
    ),
    servers(
        (url = "https://api.cognitivebridge.ai/dashboard", description = "Public"),
        (url = "http://127.0.0.1:8000", description = "Local")
    ),
    paths(cities, city, posts, categories, category_posts)
)]
pub(crate) struct ApiDoc;

async fn openapi() -> Response {
    ([(header::CACHE_CONTROL, CACHE)], Json(ApiDoc::openapi())).into_response()
}

pub enum Refusal {
    Loading,
    UnknownCity,
    NoSuchRoute,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (code, message) = match self {
            Refusal::Loading => (StatusCode::SERVICE_UNAVAILABLE, "loading"),
            Refusal::UnknownCity => (StatusCode::NOT_FOUND, "unknown city"),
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
        data: make(&view),
    };
    Ok(([(header::CACHE_CONTROL, CACHE)], Json(body)).into_response())
}

fn known<'a>(app: &'a App, id: &str) -> Result<&'a Place, Refusal> {
    PlaceId::new(id)
        .ok()
        .and_then(|id| app.places.get(&id))
        .ok_or(Refusal::UnknownCity)
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CityDot<'a> {
    id: &'a str,
    name: &'a str,
    country: &'a str,
    latitude: f64,
    longitude: f64,
    /// Posts about the city since the start of this clock hour.
    posts_this_hour: i64,
    authors_this_hour: i64,
    /// Posts in this hour and the 23 before it.
    posts_24h: i64,
    temperature_c: Option<f64>,
    weather_code: Option<i32>,
}

fn cities_of<'a>(app: &'a App, view: &View, now_ms: i64) -> Vec<CityDot<'a>> {
    let this_hour = now_ms - now_ms.rem_euclid(HOUR_MS);
    let mut hours: HashMap<&str, Vec<&Activity>> = HashMap::new();
    for a in view.activity().filter(|a| a.minutes == 60) {
        hours.entry(a.place_id.as_str()).or_default().push(a);
    }
    app.places
        .iter()
        .map(|p| {
            let own = hours.get(p.id.as_str()).map_or(&[][..], Vec::as_slice);
            let current = own.iter().find(|a| a.start_ms == this_hour);
            let weather = view.observation(p.id.as_str());
            CityDot {
                id: p.id.as_str(),
                name: &p.name,
                country: &p.country,
                latitude: p.latitude,
                longitude: p.longitude,
                posts_this_hour: current.and_then(|a| a.posts).unwrap_or(0),
                authors_this_hour: current.and_then(|a| a.authors).unwrap_or(0),
                posts_24h: own
                    .iter()
                    .filter(|a| a.start_ms > this_hour - 24 * HOUR_MS)
                    .filter_map(|a| a.posts)
                    .sum(),
                temperature_c: weather.and_then(|w| w.temperature_c),
                weather_code: weather.and_then(|w| w.weather_code),
            }
        })
        .collect()
}

#[derive(Serialize, ToSchema)]
pub(crate) struct City {
    name: String,
    country: String,
    /// The last observation, `null` before there is one.
    weather: Option<Observation>,
    /// Official alerts in force now.
    alerts: Vec<Alert>,
    /// Oldest first, up to 48. An hour without posts or weather is not listed.
    hours: Vec<Activity>,
    /// Oldest first, the last two hours. Only minutes with posts are listed.
    minutes: Vec<Activity>,
}

/// The city's own name would top its own word list, so it is left out.
fn without_name(mut activity: Activity, name: &str) -> Activity {
    let name = name.to_lowercase();
    let joined: String = name.split([' ', '-']).collect();
    let own = |term: &String| *term == joined || name.split([' ', '-']).any(|w| w == term);
    activity.words.retain(|term, _| !own(term));
    activity.hashtags.retain(|term, _| !own(term));
    activity
}

fn with_categories(
    mut hours: Vec<Activity>,
    mut categories: HashMap<i64, BTreeMap<String, i64>>,
) -> Vec<Activity> {
    for hour in &mut hours {
        hour.categories = categories.remove(&hour.start_ms).unwrap_or_default();
    }
    hours
}

fn city_of(view: &View, place: &Place) -> City {
    let mut all: Vec<&Activity> = view
        .activity()
        .filter(|a| a.place_id == place.id.as_str())
        .collect();
    all.sort_by_key(|a| a.start_ms);
    let of = |minutes: i32| -> Vec<Activity> {
        all.iter()
            .filter(|a| a.minutes == minutes)
            .map(|a| without_name((*a).clone(), &place.name))
            .collect()
    };
    City {
        name: place.name.clone(),
        country: place.country.clone(),
        weather: view.observation(place.id.as_str()).cloned(),
        alerts: view
            .alerts(place.id.as_str(), now_ms())
            .into_iter()
            .cloned()
            .collect(),
        hours: with_categories(of(60), view.categories(place.id.as_str())),
        minutes: of(1),
    }
}

#[utoipa::path(
    get,
    path = "/api/cities",
    summary = "Every city for the map: how much is said about it and its weather",
    responses(
        (status = 200, description = "OK", body = Body<Vec<CityDot>>),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn cities(State(app): State<App>) -> Result<Response, Refusal> {
    answer(&app, |view| cities_of(&app, view, now_ms()))
}

#[utoipa::path(
    get,
    path = "/api/cities/{id}",
    summary = "What people say about one city, and its weather, over time",
    params(("id" = String, Path, description = "A city id from `/api/cities`")),
    responses(
        (status = 200, description = "OK", body = Body<City>),
        (status = 404, description = "Unknown city"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn city(State(app): State<App>, Path(id): Path<String>) -> Result<Response, Refusal> {
    let place = known(&app, &id)?;
    answer(&app, |view| city_of(view, place))
}

#[utoipa::path(
    get,
    path = "/api/cities/{id}/posts",
    summary = "The newest posts about one city, newest first, without author or link",
    params(("id" = String, Path, description = "A city id from `/api/cities`")),
    responses(
        (status = 200, description = "OK", body = Body<Vec<Post>>),
        (status = 404, description = "Unknown city"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn posts(State(app): State<App>, Path(id): Path<String>) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    answer(&app, |view| {
        view.posts(&place, now_ms())
            .into_iter()
            .map(|p| Post {
                category: view.category(p).map(str::to_string),
                ..p.clone()
            })
            .collect::<Vec<Post>>()
    })
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryCount {
    category: String,
    /// Posts of the last 24 hours, over all cities.
    posts: usize,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryPost {
    time_ms: i64,
    text: String,
    languages: Vec<String>,
    /// The names of the cities the post is about.
    cities: Vec<String>,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct CategoryPage {
    /// All posts of the category, not only this page's.
    total: usize,
    posts: Vec<CategoryPost>,
}

#[utoipa::path(
    get,
    path = "/api/categories",
    summary = "What the posts of the last day are about, over all cities, most posts first",
    responses(
        (status = 200, description = "OK", body = Body<Vec<CategoryCount>>),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn categories(State(app): State<App>) -> Result<Response, Refusal> {
    answer(&app, |view| {
        let mut found: Vec<CategoryCount> = view
            .category_counts(now_ms())
            .into_iter()
            .map(|(category, posts)| CategoryCount { category, posts })
            .collect();
        found.sort_by(|a, b| (b.posts, &a.category).cmp(&(a.posts, &b.category)));
        found
    })
}

#[utoipa::path(
    get,
    path = "/api/categories/{category}/posts/{page}",
    summary = "The posts of one category, newest first, 100 to a page, without author or link",
    params(
        ("category" = String, Path, description = "A category from `/api/categories`"),
        ("page" = usize, Path, description = "0 is the newest"),
    ),
    responses(
        (status = 200, description = "OK; empty for a category without posts", body = Body<CategoryPage>),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn category_posts(
    State(app): State<App>,
    Path((category, page)): Path<(String, usize)>,
) -> Result<Response, Refusal> {
    answer(&app, |view| {
        let found = view.category_posts(&category, now_ms());
        let name = |id: &&str| {
            PlaceId::new(*id)
                .ok()
                .and_then(|id| app.places.get(&id))
                .map(|p| p.name.clone())
        };
        CategoryPage {
            total: found.len(),
            posts: found
                .iter()
                .skip(page.saturating_mul(PER_PAGE))
                .take(PER_PAGE)
                .map(|(post, places)| CategoryPost {
                    time_ms: post.time_ms,
                    text: post.text.clone(),
                    languages: post.languages.clone(),
                    cities: places.iter().filter_map(name).collect(),
                })
                .collect(),
        }
    })
}
