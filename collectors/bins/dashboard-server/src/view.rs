//! The in-memory copy of the result tables that every request is answered from.

use crate::posts;
use crate::search;
use std::collections::{BTreeMap, HashMap, HashSet};

pub const HOUR_MS: i64 = 3_600_000;
/// How much history the page shows.
pub const KEEP_HOURS: i64 = 7 * 24;
/// How long the one-minute rows of City voices are kept.
pub const KEEP_MINUTES: i64 = 120;
/// A category below this score is counted as unclear: from it up the model was right for 80 of 100 test posts,
/// and 63 of 100 posts reach it (#424).
pub const SURE: f64 = 0.5;
/// What a post without a sure category counts as.
pub const UNCLEAR: &str = "unclear";

/// The times a request asks about: from `from` up to, not including, `to`.
#[derive(Debug, Clone, Copy)]
pub struct Span {
    pub from: i64,
    pub to: i64,
}

impl Span {
    pub const ALL: Span = Span {
        from: i64::MIN,
        to: i64::MAX,
    };

    pub fn holds(&self, time_ms: i64) -> bool {
        time_ms >= self.from && time_ms < self.to
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TableKind {
    Observations,
    Alerts,
    Activity,
    Posts,
    Labels,
    Vectors,
}

impl TableKind {
    pub const ALL: [TableKind; 6] = [
        Self::Observations,
        Self::Alerts,
        Self::Activity,
        Self::Posts,
        Self::Labels,
        Self::Vectors,
    ];

    pub fn table(self) -> &'static str {
        match self {
            Self::Observations => "observations_latest",
            Self::Alerts => "alerts_latest",
            Self::Activity => "city_activity",
            Self::Posts => "city_posts",
            Self::Labels => "post_labels",
            Self::Vectors => "post_vectors",
        }
    }
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Observation {
    #[serde(skip)]
    pub place_id: String,
    pub observed_at_ms: i64,
    pub temperature_c: Option<f64>,
    pub apparent_temperature_c: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub weather_code: Option<i32>,
    pub wind_speed_kmh: Option<f64>,
    pub wind_gust_kmh: Option<f64>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Alert {
    #[serde(skip)]
    pub alert_id: String,
    #[serde(skip)]
    pub place_id: String,
    pub event: String,
    pub severity: Option<String>,
    pub effective_ms: Option<i64>,
    pub expires_ms: Option<i64>,
    #[serde(skip)]
    pub is_active: bool,
}

impl Alert {
    /// `is_active` alone is not enough: it is only updated when a message arrives.
    pub fn active_at(&self, now_ms: i64) -> bool {
        self.is_active && self.expires_ms.is_none_or(|e| e > now_ms)
    }
}

/// What was said about one city in one window, with its weather (`city_activity`). Counts only, never a post.
#[derive(Debug, Clone, PartialEq, Default, serde::Serialize, utoipa::ToSchema)]
pub struct Activity {
    #[serde(skip)]
    pub place_id: String,
    pub start_ms: i64,
    #[serde(skip)]
    pub minutes: i32,
    /// `null` in an hour that has weather but no post; the same for the other counts.
    pub posts: Option<i64>,
    pub authors: Option<i64>,
    pub hashtag_matches: Option<i64>,
    /// Category to number of posts, `unclear` for the doubtful ones. Hours only.
    pub categories: BTreeMap<String, i64>,
    /// Term to count. Languages count authors; hashtags and words need at least three of them.
    pub languages: BTreeMap<String, i64>,
    pub hashtags: BTreeMap<String, i64>,
    pub words: BTreeMap<String, i64>,
    pub temperature_c: Option<f64>,
    pub precipitation_mm: Option<f64>,
    pub wind_speed_kmh: Option<f64>,
    pub weather_code: Option<i32>,
    /// Official alerts issued in the window.
    pub alerts: Option<i32>,
    pub quakes: Option<i32>,
}

impl Activity {
    /// Whether the page still shows a window that starts at this time.
    pub fn is_recent(&self, now_ms: i64) -> bool {
        let keep = if self.minutes == 1 {
            KEEP_MINUTES * 60_000
        } else {
            KEEP_HOURS * HOUR_MS
        };
        self.start_ms >= now_ms - keep
    }
}

/// One post about a city. The fingerprints only find it again when it is deleted; they are never sent out.
#[derive(Debug, Clone, PartialEq, serde::Serialize, utoipa::ToSchema)]
pub struct Post {
    #[serde(skip)]
    pub place_id: String,
    #[serde(skip)]
    pub author_key: String,
    #[serde(skip)]
    pub post_key: String,
    pub time_ms: i64,
    /// `text`, `hashtag` or `both`.
    pub matched_by: String,
    pub text: String,
    pub languages: Vec<String>,
    /// What the post is about, `null` while unlabelled or doubtful.
    pub category: Option<String>,
}

/// The category of one city post (`post_labels`). The fingerprints join it to the post and are never sent out.
#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub place_id: String,
    pub author_key: String,
    pub post_key: String,
    pub time_ms: i64,
    pub category: String,
    pub score: f64,
}

impl Label {
    /// The category, unless the model was too unsure of it.
    pub fn sure(&self) -> Option<&str> {
        (self.score >= SURE).then_some(self.category.as_str())
    }

    fn is_recent(&self, now_ms: i64) -> bool {
        self.time_ms >= now_ms - KEEP_HOURS * HOUR_MS
    }
}

/// The meaning of one city post (`post_vectors`), for search. The fingerprints join it to the post and are never sent out.
#[derive(Debug, Clone, PartialEq)]
pub struct Vector {
    pub place_id: String,
    pub author_key: String,
    pub post_key: String,
    pub time_ms: i64,
    /// Which model made it; vectors of another model are not kept.
    pub model: String,
    pub embedding: Vec<i8>,
}

impl Vector {
    /// Search covers the posts the page shows, and nothing older.
    pub fn is_searchable(&self, now_ms: i64) -> bool {
        self.model == search::MODEL
            && self.embedding.len() == search::SIZE
            && self.time_ms >= now_ms - posts::KEEP_MS
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    Observation(Observation),
    Alert(Alert),
    Activity(Activity),
    Post(Post),
    Label(Label),
    Vector(Vector),
}

#[derive(Debug, Clone, PartialEq)]
pub enum Change {
    Put(Row),
    Delete(Row),
}

#[derive(Debug, Default)]
pub struct View {
    observations: HashMap<String, Observation>,
    alerts: HashMap<(String, String), Alert>,
    activity: HashMap<(String, i32, i64), Activity>,
    /// Newest first, per city.
    posts: HashMap<String, Vec<Post>>,
    /// Per city, by author and post.
    labels: HashMap<String, HashMap<(String, String), Label>>,
    /// Per city, by author and post.
    vectors: HashMap<String, HashMap<(String, String), Vector>>,
    loaded: HashMap<TableKind, bool>,
}

impl View {
    /// Replaces everything held for one table with a fresh copy.
    pub fn replace(&mut self, kind: TableKind, rows: Vec<Row>, now_ms: i64) {
        match kind {
            TableKind::Observations => self.observations.clear(),
            TableKind::Alerts => self.alerts.clear(),
            TableKind::Activity => self.activity.clear(),
            TableKind::Posts => self.posts.clear(),
            TableKind::Labels => self.labels.clear(),
            TableKind::Vectors => self.vectors.clear(),
        }
        for row in rows {
            self.put(row);
        }
        self.trim(now_ms);
        self.loaded.insert(kind, true);
    }

    pub fn apply(&mut self, changes: Vec<Change>, now_ms: i64) {
        if changes.is_empty() {
            return;
        }
        for change in changes {
            match change {
                Change::Put(row) => self.put(row),
                Change::Delete(row) => self.delete(&row),
            }
        }
        self.trim(now_ms);
    }

    /// The table can no longer be followed: what is held stays, but is reported as stale.
    pub fn mark_stale(&mut self, kind: TableKind) {
        if let Some(current) = self.loaded.get_mut(&kind) {
            *current = false;
        }
    }

    /// Every table the page needs has been loaded at least once. Search has its own: the page does not wait for it.
    pub fn ready(&self) -> bool {
        TableKind::ALL
            .iter()
            .filter(|&&k| k != TableKind::Vectors)
            .all(|k| self.loaded.contains_key(k))
    }

    /// The vectors have been loaded too.
    pub fn search_ready(&self) -> bool {
        self.ready() && self.loaded.contains_key(&TableKind::Vectors)
    }

    pub fn stale(&self) -> bool {
        self.loaded.values().any(|current| !current)
    }

    fn put(&mut self, row: Row) {
        match row {
            Row::Observation(r) => {
                self.observations.insert(r.place_id.clone(), r);
            }
            Row::Alert(r) => {
                self.alerts
                    .insert((r.alert_id.clone(), r.place_id.clone()), r);
            }
            Row::Activity(r) => {
                self.activity
                    .insert((r.place_id.clone(), r.minutes, r.start_ms), r);
            }
            Row::Post(r) => self.put_post(r),
            Row::Label(r) => {
                self.labels
                    .entry(r.place_id.clone())
                    .or_default()
                    .insert((r.author_key.clone(), r.post_key.clone()), r);
            }
            Row::Vector(r) => {
                let city = self.vectors.entry(r.place_id.clone()).or_default();
                let key = (r.author_key.clone(), r.post_key.clone());
                if r.model == search::MODEL && r.embedding.len() == search::SIZE {
                    city.insert(key, r);
                } else {
                    city.remove(&key);
                }
            }
        }
    }

    fn delete(&mut self, row: &Row) {
        match row {
            Row::Observation(r) => {
                self.observations.remove(&r.place_id);
            }
            Row::Alert(r) => {
                self.alerts
                    .remove(&(r.alert_id.clone(), r.place_id.clone()));
            }
            Row::Activity(r) => {
                self.activity
                    .remove(&(r.place_id.clone(), r.minutes, r.start_ms));
            }
            Row::Post(r) => self.delete_post(r),
            Row::Label(r) => {
                if let Some(city) = self.labels.get_mut(&r.place_id) {
                    city.remove(&(r.author_key.clone(), r.post_key.clone()));
                }
            }
            Row::Vector(r) => {
                if let Some(city) = self.vectors.get_mut(&r.place_id) {
                    city.remove(&(r.author_key.clone(), r.post_key.clone()));
                }
            }
        }
    }

    fn put_post(&mut self, mut post: Post) {
        // A new version replaces the old one, also when the new one may not be shown.
        self.delete_post(&post);
        let Some(text) = posts::shown(&post.text) else {
            return;
        };
        post.text = text;
        let city = self.posts.entry(post.place_id.clone()).or_default();
        let at = city.partition_point(|p| p.time_ms > post.time_ms);
        city.insert(at, post);
    }

    fn delete_post(&mut self, post: &Post) {
        if let Some(city) = self.posts.get_mut(&post.place_id) {
            city.retain(|p| (&p.author_key, &p.post_key) != (&post.author_key, &post.post_key));
        }
    }

    /// The newest posts about a city.
    pub fn posts(&self, place_id: &str, span: Span, now_ms: i64) -> Vec<&Post> {
        self.posts
            .get(place_id)
            .into_iter()
            .flatten()
            .filter(|p| p.time_ms >= now_ms - posts::KEEP_MS && span.holds(p.time_ms))
            .take(posts::PER_CITY)
            .collect()
    }

    /// Every post of the last day with a sure category, once however many cities it is about, with those cities.
    fn categorised(
        &self,
        span: Span,
        now_ms: i64,
    ) -> impl Iterator<Item = (&str, &Post, Vec<&str>)> {
        let mut found: HashMap<(&str, &str), (&str, &Post, Vec<&str>)> = HashMap::new();
        for post in self.posts.values().flatten() {
            if post.time_ms < now_ms - posts::KEEP_MS || !span.holds(post.time_ms) {
                continue;
            }
            let Some(category) = self.category(post) else {
                continue;
            };
            found
                .entry((&post.author_key, &post.post_key))
                .or_insert_with(|| (category, post, Vec::new()))
                .2
                .push(&post.place_id);
        }
        found.into_values()
    }

    /// How many posts each category has, over all cities, once however many cities a post is about. Counted from the
    /// labels, which are kept much longer than the texts.
    pub fn category_counts(&self, span: Span, now_ms: i64) -> HashMap<String, usize> {
        let mut seen = HashSet::new();
        let mut counts = HashMap::new();
        for label in self.labels.values().flat_map(HashMap::values) {
            if !label.is_recent(now_ms) || !span.holds(label.time_ms) {
                continue;
            }
            let Some(category) = label.sure() else {
                continue;
            };
            if seen.insert((&label.author_key, &label.post_key)) {
                *counts.entry(category.to_string()).or_default() += 1;
            }
        }
        counts
    }

    /// The posts of one category, newest first, each with the cities it is about.
    pub fn category_posts(
        &self,
        category: &str,
        span: Span,
        now_ms: i64,
    ) -> Vec<(&Post, Vec<&str>)> {
        let mut found: Vec<_> = self
            .categorised(span, now_ms)
            .filter(|(of, ..)| *of == category)
            .map(|(_, post, mut places)| {
                places.sort_unstable();
                (post, places)
            })
            .collect();
        // The fingerprints only settle the order of posts of the same millisecond, so pages do not shuffle.
        found.sort_by(|(a, _), (b, _)| {
            (b.time_ms, &b.author_key, &b.post_key).cmp(&(a.time_ms, &a.author_key, &a.post_key))
        });
        found
    }

    /// The posts of the last day closest in meaning to a query, closest first, each with the cities it is about, and
    /// how many posts were compared. A text posted more than once is listed once.
    pub fn search(
        &self,
        query: &[i8],
        span: Span,
        now_ms: i64,
    ) -> (usize, Vec<(&Post, Vec<&str>)>) {
        type Found<'a> = (f32, &'a Post, Vec<&'a str>);
        let mut found: HashMap<(&str, &str), Found> = HashMap::new();
        for post in self.posts.values().flatten() {
            if post.time_ms < now_ms - posts::KEEP_MS || !span.holds(post.time_ms) {
                continue;
            }
            let key = (post.author_key.clone(), post.post_key.clone());
            let Some(vector) = self.vectors.get(&post.place_id).and_then(|c| c.get(&key)) else {
                continue;
            };
            found
                .entry((&post.author_key, &post.post_key))
                .or_insert_with(|| {
                    (
                        search::similarity(query, &vector.embedding),
                        post,
                        Vec::new(),
                    )
                })
                .2
                .push(&post.place_id);
        }
        let searched = found.len();
        let mut ranked: Vec<Found> = found.into_values().collect();
        ranked.sort_by(|(score_a, a, _), (score_b, b, _)| {
            score_b.total_cmp(score_a).then_with(|| {
                (b.time_ms, &b.author_key, &b.post_key).cmp(&(
                    a.time_ms,
                    &a.author_key,
                    &a.post_key,
                ))
            })
        });
        let mut texts = HashSet::new();
        let best = ranked
            .into_iter()
            .filter(|(_, post, _)| texts.insert(post.text.as_str()))
            .take(posts::PER_SEARCH)
            .map(|(_, post, mut places)| {
                places.sort_unstable();
                (post, places)
            })
            .collect();
        (searched, best)
    }

    /// Drops what the page no longer shows, so memory does not grow with the tables.
    fn trim(&mut self, now_ms: i64) {
        self.alerts.retain(|_, a| a.active_at(now_ms));
        self.activity.retain(|_, a| a.is_recent(now_ms));
        for city in self.posts.values_mut() {
            city.retain(|p| p.time_ms >= now_ms - posts::KEEP_MS);
        }
        for city in self.labels.values_mut() {
            city.retain(|_, l| l.is_recent(now_ms));
        }
        for city in self.vectors.values_mut() {
            city.retain(|_, v| v.is_searchable(now_ms));
        }
    }

    /// The sure category of a post, if it has one.
    pub fn category(&self, post: &Post) -> Option<&str> {
        self.labels
            .get(&post.place_id)?
            .get(&(post.author_key.clone(), post.post_key.clone()))?
            .sure()
    }

    /// How many posts of each category a city has, per hour.
    pub fn categories(&self, place_id: &str) -> HashMap<i64, BTreeMap<String, i64>> {
        let mut hours: HashMap<i64, BTreeMap<String, i64>> = HashMap::new();
        for label in self
            .labels
            .get(place_id)
            .into_iter()
            .flat_map(HashMap::values)
        {
            let hour = label.time_ms - label.time_ms.rem_euclid(HOUR_MS);
            let name = label.sure().unwrap_or(UNCLEAR).to_string();
            *hours.entry(hour).or_default().entry(name).or_default() += 1;
        }
        hours
    }

    /// The recent windows of every city, in no order.
    pub fn activity(&self) -> impl Iterator<Item = &Activity> {
        self.activity.values()
    }

    /// The start of the newest window that has posts.
    pub fn latest_post_window(&self) -> Option<i64> {
        self.activity()
            .filter(|a| a.posts.is_some())
            .map(|a| a.start_ms)
            .max()
    }

    pub fn observation(&self, place_id: &str) -> Option<&Observation> {
        self.observations.get(place_id)
    }

    pub fn alerts(&self, place_id: &str, now_ms: i64) -> Vec<&Alert> {
        let mut found: Vec<&Alert> = self
            .alerts
            .values()
            .filter(|a| a.place_id == place_id && a.active_at(now_ms))
            .collect();
        found.sort_by(|a, b| (&a.event, &a.alert_id).cmp(&(&b.event, &b.alert_id)));
        found
    }
}
