//! The public routes: every city for the map, one city, a category, and search. Visitors choose a city, a category or what
//! to search for, and a time window.

use crate::follow::{Shared, now_ms};
use crate::guard::{Guard, guard};
use crate::posts::PER_PAGE;
use crate::search::Embedder;
use crate::view::{Activity, Alert, Observation, Post, Span, View};
use axum::extract::rejection::{JsonRejection, QueryRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{StatusCode, header};
use axum::middleware::from_fn_with_state;
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use event_model::codes::PlaceId;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use tokio::sync::Semaphore;
use tower_http::services::ServeDir;
use utoipa::{IntoParams, OpenApi, ToSchema};
use watchlist::{Place, Places};

const CACHE: &str = "public, max-age=5";
/// Shortest and longest search, in characters.
const QUERY_CHARS: std::ops::RangeInclusive<usize> = 2..=100;
/// Searches that may run the model at once; it shares one CPU with the page.
pub const SEARCHES_AT_ONCE: usize = 2;

#[derive(Clone)]
pub struct App {
    pub view: Shared,
    pub places: Arc<Places>,
    pub model: Arc<dyn Embedder>,
    pub searching: Arc<Semaphore>,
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
        .route(
            "/api/search",
            post(search).layer(DefaultBodyLimit::max(2048)),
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
    paths(cities, city, posts, categories, category_posts, search)
)]
pub(crate) struct ApiDoc;

async fn openapi() -> Response {
    ([(header::CACHE_CONTROL, CACHE)], Json(ApiDoc::openapi())).into_response()
}

pub enum Refusal {
    Loading,
    UnknownCity,
    NoSuchRoute,
    BadWindow,
    BadQuery,
    Busy,
    Failed,
}

impl IntoResponse for Refusal {
    fn into_response(self) -> Response {
        let (code, message) = match self {
            Refusal::Loading => (StatusCode::SERVICE_UNAVAILABLE, "loading"),
            Refusal::UnknownCity => (StatusCode::NOT_FOUND, "unknown city"),
            Refusal::NoSuchRoute => (StatusCode::NOT_FOUND, "no such route"),
            Refusal::BadWindow => (
                StatusCode::BAD_REQUEST,
                "from and to are Unix milliseconds, from before to",
            ),
            Refusal::BadQuery => (
                StatusCode::BAD_REQUEST,
                "send {\"q\": \"2 to 100 characters\"}",
            ),
            Refusal::Busy => (StatusCode::SERVICE_UNAVAILABLE, "busy"),
            Refusal::Failed => (StatusCode::INTERNAL_SERVER_ERROR, "search failed"),
        };
        (
            code,
            [(header::CACHE_CONTROL, "no-store")],
            Json(BTreeMap::from([("error", message)])),
        )
            .into_response()
    }
}

/// The time window a route is asked about. Both ends are optional; without them the answer is all that is kept.
#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub(crate) struct Window {
    /// Unix milliseconds; what starts at this time or later.
    from: Option<i64>,
    /// Unix milliseconds; what starts before this time.
    to: Option<i64>,
}

fn span(window: Result<Query<Window>, QueryRejection>) -> Result<Span, Refusal> {
    let Query(window) = window.map_err(|_| Refusal::BadWindow)?;
    let span = Span {
        from: window.from.unwrap_or(Span::ALL.from),
        to: window.to.unwrap_or(Span::ALL.to),
    };
    (span.from < span.to)
        .then_some(span)
        .ok_or(Refusal::BadWindow)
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
    /// Posts about the city in the hours that start inside the window.
    posts: i64,
    temperature_c: Option<f64>,
    weather_code: Option<i32>,
}

fn cities_of<'a>(app: &'a App, view: &View, span: Span) -> Vec<CityDot<'a>> {
    let mut hours: HashMap<&str, Vec<&Activity>> = HashMap::new();
    for a in view.activity().filter(|a| a.minutes == 60) {
        hours.entry(a.place_id.as_str()).or_default().push(a);
    }
    app.places
        .iter()
        .map(|p| {
            let own = hours.get(p.id.as_str()).map_or(&[][..], Vec::as_slice);
            let weather = view.observation(p.id.as_str());
            CityDot {
                id: p.id.as_str(),
                name: &p.name,
                country: &p.country,
                latitude: p.latitude,
                longitude: p.longitude,
                posts: own
                    .iter()
                    .filter(|a| span.holds(a.start_ms))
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
    /// Oldest first, up to 168. An hour without posts or weather is not listed.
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

fn city_of(view: &View, place: &Place, span: Span) -> City {
    let mut all: Vec<&Activity> = view
        .activity()
        .filter(|a| a.place_id == place.id.as_str() && span.holds(a.start_ms))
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
    params(Window),
    responses(
        (status = 200, description = "OK", body = Body<Vec<CityDot>>),
        (status = 400, description = "Not a time window"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn cities(
    State(app): State<App>,
    window: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Refusal> {
    let span = span(window)?;
    answer(&app, |view| cities_of(&app, view, span))
}

#[utoipa::path(
    get,
    path = "/api/cities/{id}",
    summary = "What people say about one city, and its weather, over time",
    params(("id" = String, Path, description = "A city id from `/api/cities`"), Window),
    responses(
        (status = 200, description = "OK", body = Body<City>),
        (status = 400, description = "Not a time window"),
        (status = 404, description = "Unknown city"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn city(
    State(app): State<App>,
    Path(id): Path<String>,
    window: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Refusal> {
    let place = known(&app, &id)?;
    let span = span(window)?;
    answer(&app, |view| city_of(view, place, span))
}

#[utoipa::path(
    get,
    path = "/api/cities/{id}/posts",
    summary = "The newest posts about one city, newest first, without author or link",
    params(("id" = String, Path, description = "A city id from `/api/cities`"), Window),
    responses(
        (status = 200, description = "OK; from the last 24 hours at most", body = Body<Vec<Post>>),
        (status = 400, description = "Not a time window"),
        (status = 404, description = "Unknown city"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn posts(
    State(app): State<App>,
    Path(id): Path<String>,
    window: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Refusal> {
    let place = known(&app, &id)?.id.as_str().to_string();
    let span = span(window)?;
    answer(&app, |view| {
        view.posts(&place, span, now_ms())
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
    /// Posts inside the window, over all cities.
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
    summary = "What posts are about, over all cities, most posts first",
    params(Window),
    responses(
        (status = 200, description = "OK; from the last 7 days at most", body = Body<Vec<CategoryCount>>),
        (status = 400, description = "Not a time window"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn categories(
    State(app): State<App>,
    window: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Refusal> {
    let span = span(window)?;
    answer(&app, |view| {
        let mut found: Vec<CategoryCount> = view
            .category_counts(span, now_ms())
            .into_iter()
            .map(|(category, posts)| CategoryCount { category, posts })
            .collect();
        found.sort_by(|a, b| (b.posts, &a.category).cmp(&(a.posts, &b.category)));
        found
    })
}

/// A post as it is listed, with the names of its cities.
fn shown_post(app: &App, post: &Post, places: &[&str]) -> CategoryPost {
    let name = |id: &&str| {
        PlaceId::new(*id)
            .ok()
            .and_then(|id| app.places.get(&id))
            .map(|p| p.name.clone())
    };
    CategoryPost {
        time_ms: post.time_ms,
        text: post.text.clone(),
        languages: post.languages.clone(),
        cities: places.iter().filter_map(name).collect(),
    }
}

#[utoipa::path(
    get,
    path = "/api/categories/{category}/posts/{page}",
    summary = "The posts of one category, newest first, 100 to a page, without author or link",
    params(
        ("category" = String, Path, description = "A category from `/api/categories`"),
        ("page" = usize, Path, description = "0 is the newest"),
        Window,
    ),
    responses(
        (status = 200, description = "OK; from the last 24 hours at most, empty for a category without posts", body = Body<CategoryPage>),
        (status = 400, description = "Not a time window"),
        (status = 503, description = "Still loading the tables, or too many requests at once"),
    )
)]
async fn category_posts(
    State(app): State<App>,
    Path((category, page)): Path<(String, usize)>,
    window: Result<Query<Window>, QueryRejection>,
) -> Result<Response, Refusal> {
    let span = span(window)?;
    answer(&app, |view| {
        let found = view.category_posts(&category, span, now_ms());
        CategoryPage {
            total: found.len(),
            posts: found
                .iter()
                .skip(page.saturating_mul(PER_PAGE))
                .take(PER_PAGE)
                .map(|(post, places)| shown_post(&app, post, places))
                .collect(),
        }
    })
}

#[derive(Deserialize, ToSchema)]
pub(crate) struct Search {
    /// What to look for, in any language: 2 to 100 characters.
    q: String,
}

#[derive(Serialize, ToSchema)]
pub(crate) struct SearchResult {
    /// How many posts were compared.
    searched: usize,
    /// The closest in meaning first. There may be no real match among them.
    posts: Vec<CategoryPost>,
}

// POST, so that what a visitor searches for is in no address and no access log. It is not logged here either.
#[utoipa::path(
    post,
    path = "/api/search",
    summary = "The posts closest in meaning to a query, without author or link",
    params(Window),
    request_body = Search,
    responses(
        (status = 200, description = "OK; from the last 24 hours at most", body = Body<SearchResult>),
        (status = 400, description = "Not a query or not a time window"),
        (status = 503, description = "Still loading, or too many searches at once"),
    )
)]
async fn search(
    State(app): State<App>,
    window: Result<Query<Window>, QueryRejection>,
    body: Result<Json<Search>, JsonRejection>,
) -> Result<Response, Refusal> {
    let span = span(window)?;
    let Json(Search { q }) = body.map_err(|_| Refusal::BadQuery)?;
    let q = q.trim().to_string();
    if !QUERY_CHARS.contains(&q.chars().count()) {
        return Err(Refusal::BadQuery);
    }
    if !app.view.read().unwrap().search_ready() {
        return Err(Refusal::Loading);
    }
    let permit = app
        .searching
        .clone()
        .try_acquire_owned()
        .map_err(|_| Refusal::Busy)?;
    let model = app.model.clone();
    // The permit goes with the work: a visitor who gives up does not make room while the model still runs.
    let query = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        model.embed(&q)
    })
    .await
    .map_err(|_| Refusal::Failed)?
    .map_err(|error| {
        tracing::warn!(%error, "search failed");
        Refusal::Failed
    })?;
    let mut response = answer(&app, |view| {
        let (searched, found) = view.search(&query, span, now_ms());
        SearchResult {
            searched,
            posts: found
                .iter()
                .map(|(post, places)| shown_post(&app, post, places))
                .collect(),
        }
    })?;
    response.headers_mut().insert(
        header::CACHE_CONTROL,
        header::HeaderValue::from_static("no-store"),
    );
    Ok(response)
}
