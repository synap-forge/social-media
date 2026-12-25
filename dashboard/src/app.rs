//! The dashboard window, laid out like an Apache Superset dashboard: a top bar, a filter panel and a grid of cards.

use crate::charts::{self, ACCENT, MUTED, TEXT};
use crate::data::{
    Envelope, Hour, Now, Place, Quake, Spot, Status, hour_label, posts_by_topic, time_label,
};
use crate::fetch;
use crate::map::{City, Picked, WorldMap};
use gpui::{
    AnyElement, ClickEvent, Context, Div, Entity, IntoElement, Render, SharedString, Window, div,
    prelude::*, px, rgb,
};
use std::time::Duration;

const PAGE: u32 = 0xf5f6fa;
const CARD: u32 = 0xffffff;
const BORDER: u32 = 0xe0e3ea;
const ALERT: u32 = 0xe04355;
const MEASURED: u32 = 0x3b82f6;
const CHATTER: u32 = 0xf59e0b;
const AGREE: u32 = 0x22a06b;
const UNKNOWN: u32 = 0x9ca3af;
const QUIET: u32 = 0xc3c9d5;
const REFRESH: Duration = Duration::from_secs(20);

/// Verdict, its label and its colour, in the order of the legend.
const VERDICTS: [(&str, &str, u32); 5] = [
    ("unexplained_chatter", "Unexplained chatter", CHATTER),
    ("quiet_warning", "Quiet warning", ALERT),
    ("agreement", "Agreement", AGREE),
    ("no_baseline", "No baseline yet", UNKNOWN),
    ("quiet", "Quiet", QUIET),
];

fn verdict(name: Option<&str>) -> (&'static str, u32) {
    VERDICTS
        .iter()
        .find(|v| Some(v.0) == name)
        .map_or(("Not scored", UNKNOWN), |v| (v.1, v.2))
}

#[derive(Clone)]
struct World {
    spots: Vec<Spot>,
    quakes: Vec<Quake>,
    as_of: Option<i64>,
    stale: bool,
}

#[derive(Clone)]
struct Detail {
    id: String,
    status: Status,
    now: Now,
    hours: Vec<Hour>,
}

pub struct Dashboard {
    base: String,
    places: Vec<Place>,
    selected: String,
    /// The window opens on the world map; picking a city opens its dashboard.
    on_map: bool,
    /// How many of the latest hours the charts show.
    range: usize,
    world: Option<World>,
    detail: Option<Detail>,
    error: Option<SharedString>,
    map: Entity<WorldMap>,
}

impl Dashboard {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                if this.update(cx, |this, cx| this.refresh(cx)).is_err() {
                    break;
                }
                cx.background_executor().timer(REFRESH).await;
            }
        })
        .detach();
        let map = cx.new(WorldMap::new);
        cx.subscribe(&map, |this, _, picked: &Picked, cx| {
            this.pick(picked.0.clone(), cx)
        })
        .detach();
        Self {
            map,
            base: fetch::base(),
            places: Vec::new(),
            // Sydney until the visitor picks a place.
            selected: "2147714".to_string(),
            on_map: true,
            range: 48,
            world: None,
            detail: None,
            error: None,
        }
    }

    fn refresh(&mut self, cx: &mut Context<Self>) {
        let api = format!("{}/api", self.base);
        let need_places = self.places.is_empty();
        let id = self.selected.clone();
        cx.spawn(async move |this, cx| {
            let loaded: Result<_, String> = async {
                let places = if need_places {
                    Some(fetch::json::<Vec<Place>>(format!("{api}/places"), cx).await?)
                } else {
                    None
                };
                let world: Envelope<Vec<Spot>> = fetch::json(format!("{api}/world"), cx).await?;
                let quakes: Envelope<Vec<Quake>> = fetch::json(format!("{api}/quakes"), cx).await?;
                let one = format!("{api}/places/{id}");
                let status: Envelope<Status> = fetch::json(format!("{one}/status"), cx).await?;
                let now: Envelope<Now> = fetch::json(format!("{one}/now"), cx).await?;
                let lanes: Envelope<Vec<Hour>> = fetch::json(format!("{one}/lanes"), cx).await?;
                Ok((places, world, quakes, status, now, lanes))
            }
            .await;
            // The window may be gone by now.
            let _ = this.update(cx, |this, cx| {
                match loaded {
                    Ok((places, world, quakes, status, now, lanes)) => {
                        if let Some(places) = places {
                            this.places = places;
                        }
                        this.world = Some(World {
                            as_of: world.as_of_hour_ms,
                            stale: world.stale,
                            spots: world.data,
                            quakes: quakes.data,
                        });
                        // An answer for a place the visitor has left is dropped.
                        if this.selected == id {
                            this.detail = Some(Detail {
                                id,
                                status: status.data,
                                now: now.data,
                                hours: lanes.data,
                            });
                        }
                        this.error = None;
                        this.show_cities(cx);
                    }
                    Err(e) => this.error = Some(format!("Cannot reach the server: {e}").into()),
                }
                cx.notify();
            });
        })
        .detach();
    }

    fn pick(&mut self, id: String, cx: &mut Context<Self>) {
        self.on_map = false;
        if id != self.selected {
            self.selected = id;
            self.detail = None;
            self.refresh(cx);
        }
        self.show_cities(cx);
        self.map.update(cx, |map, _| map.wheel_zooms = false);
        cx.notify();
    }

    /// Hands the map what it is to draw.
    fn show_cities(&self, cx: &mut Context<Self>) {
        let Some(world) = &self.world else { return };
        let cities = world
            .spots
            .iter()
            .map(|s| {
                let (label, color) = verdict(s.verdict.as_deref());
                City {
                    id: s.id.clone(),
                    name: self.place_name(&s.id).into(),
                    latitude: s.latitude,
                    longitude: s.longitude,
                    verdict: label,
                    color,
                    lively: !matches!(s.verdict.as_deref(), Some("quiet") | None),
                    selected: !self.on_map && s.id == self.selected,
                }
            })
            .collect();
        self.map.update(cx, |map, cx| map.set_cities(cities, cx));
    }

    /// The first page: every city as a dot in the colour of its verdict.
    fn world_map(&self) -> AnyElement {
        let Some(world) = &self.world else {
            return div()
                .p_4()
                .text_color(rgb(MUTED))
                .child("Loading…")
                .into_any_element();
        };
        let key = VERDICTS
            .iter()
            .map(|(name, label, color)| {
                let n = world
                    .spots
                    .iter()
                    .filter(|s| s.verdict.as_deref() == Some(*name))
                    .count();
                (format!("{label} {n}"), *color)
            })
            .collect();
        column()
            .p_3()
            .child(card(
                "World · scroll to zoom, drag to move, click a city",
                column()
                    .gap_2()
                    .child(grow(self.map.clone()))
                    .child(legend(key)),
            ))
            .into_any_element()
    }

    fn place_name(&self, id: &str) -> String {
        self.places
            .iter()
            .find(|p| p.id == id)
            .map_or_else(|| id.to_string(), |p| format!("{}, {}", p.name, p.country))
    }

    fn top_bar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let state = match &self.world {
            Some(w) => format!(
                "scored up to {} UTC{}",
                w.as_of.map_or("–".to_string(), hour_label),
                if w.stale { " · stale" } else { "" }
            ),
            None => "loading".to_string(),
        };
        div()
            .flex()
            .items_center()
            .justify_between()
            .h(px(48.))
            .px_4()
            .bg(rgb(CARD))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_2()
                    .child(div().size_3().rounded_full().bg(rgb(ACCENT)))
                    .child(div().text_lg().child("Chatter vs. Reality"))
                    .child(div().text_sm().text_color(rgb(MUTED)).child("Dashboard")),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .when_some(self.error.clone(), |d, e| {
                        d.child(div().text_sm().text_color(rgb(ALERT)).child(e))
                    })
                    .child(div().text_sm().text_color(rgb(MUTED)).child(state))
                    .child(
                        button("refresh", "Refresh", false)
                            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| this.refresh(cx))),
                    ),
            )
    }

    fn filters(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let ranges = [12usize, 24, 48].map(|hours| {
            button(("range", hours), format!("{hours} h"), self.range == hours).on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.range = hours;
                    cx.notify();
                }),
            )
        });
        let mut places: Vec<&Place> = self.places.iter().collect();
        places.sort_by(|a, b| a.name.cmp(&b.name));
        let rows = places.into_iter().enumerate().map(|(i, p)| {
            let id = p.id.clone();
            let chosen = p.id == self.selected;
            let color = self
                .world
                .as_ref()
                .and_then(|w| w.spots.iter().find(|s| s.id == p.id))
                .map_or(QUIET, |s| verdict(s.verdict.as_deref()).1);
            div()
                .id(("place", i))
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_sm()
                .cursor_pointer()
                .when(chosen, |d| d.bg(rgb(0xe3f4f9)))
                .hover(|d| d.bg(rgb(PAGE)))
                .child(div().size_2().flex_none().rounded_full().bg(rgb(color)))
                .child(div().text_sm().child(format!("{}, {}", p.name, p.country)))
                .on_click(cx.listener(move |this, _: &ClickEvent, _, cx| this.pick(id.clone(), cx)))
        });
        div()
            .w(px(210.))
            .flex_none()
            .flex()
            .flex_col()
            .gap_2()
            .p_3()
            .bg(rgb(CARD))
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(div().text_sm().text_color(rgb(MUTED)).child("TIME RANGE"))
            .child(div().flex().gap_1().children(ranges))
            .child(div().text_sm().text_color(rgb(MUTED)).child("PLACE"))
            .child(
                div()
                    .id("places")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .children(rows),
            )
    }

    fn cards(&self, cx: &mut Context<Self>) -> AnyElement {
        let (Some(world), Some(detail)) = (&self.world, &self.detail) else {
            return div()
                .p_4()
                .text_color(rgb(MUTED))
                .child("Loading…")
                .into_any_element();
        };
        let hours = &detail.hours[detail.hours.len().saturating_sub(self.range)..];
        let posts: i64 = hours.iter().map(|h| h.posts).sum();
        let (status_label, status_color) = verdict(detail.status.verdict.as_deref());
        let unusual = world
            .spots
            .iter()
            .filter(|s| !matches!(s.verdict.as_deref(), Some("quiet") | None))
            .count();
        let latest = hours.last();
        let weather = detail.now.weather.clone();
        let alerts = detail.now.alerts.len();

        let tiles = row()
            .h(px(104.))
            .child(big_number(
                "Status now",
                status_label.to_string(),
                detail.status.topic.clone().unwrap_or("no topic".into()),
                status_color,
            ))
            .child(big_number(
                "Posts",
                posts.to_string(),
                format!("last {} h", hours.len()),
                CHATTER,
            ))
            .child(big_number(
                "Active alerts",
                alerts.to_string(),
                detail
                    .now
                    .alerts
                    .first()
                    .map_or("none".to_string(), |a| a.event.clone()),
                ALERT,
            ))
            .child(big_number(
                "Places not quiet",
                unusual.to_string(),
                format!("of {}", world.spots.len()),
                ACCENT,
            ));

        let level = latest.and_then(|h| h.chatter_level).map(|l| l as f32);
        let measured = latest.map(|h| h.measured as f32);
        let gust = weather
            .as_ref()
            .and_then(|w| w.wind_gust_kmh)
            .map(|v| v as f32);
        let temperature = weather.as_ref().and_then(|w| w.temperature_c);
        let rain = weather.as_ref().and_then(|w| w.precipitation_mm);
        let gauges = row()
            .h(px(150.))
            .child(card(
                "Chatter level (0–4)",
                charts::gauge(level, 4.0, "", CHATTER),
            ))
            .child(card(
                "Measured severity (0–4)",
                charts::gauge(measured, 4.0, "", MEASURED),
            ))
            .child(card(
                "Wind gust",
                charts::gauge(gust, 120.0, " km/h", ACCENT),
            ))
            .child(card(
                "Temperature",
                // The dial runs from -40 to 45 °C; the number is the real temperature.
                gauge_temperature(temperature, rain),
            ));

        let first = hours
            .first()
            .map_or(String::new(), |h| hour_label(h.hour_ms));
        let last = latest.map_or(String::new(), |h| hour_label(h.hour_ms));
        let axis = move || {
            div()
                .flex()
                .justify_between()
                .text_xs()
                .text_color(rgb(MUTED))
                .child(first.clone())
                .child(last.clone())
        };
        let peak = hours.iter().map(|h| h.posts).max().unwrap_or(0);
        let series = row()
            .h(px(220.))
            .child(card(
                "Bluesky posts per hour",
                column()
                    .child(
                        div()
                            .text_xs()
                            .text_color(rgb(MUTED))
                            .child(format!("peak {peak}")),
                    )
                    .child(grow(charts::area(
                        hours.iter().map(|h| h.posts as f32).collect(),
                        CHATTER,
                    )))
                    .child(axis()),
            ))
            .child(card(
                "Alerts and measured weather (severity 0–4)",
                column()
                    .child(legend(vec![
                        ("Alert".into(), ALERT),
                        ("Measured".into(), MEASURED),
                    ]))
                    .child(grow(charts::paired_bars(
                        hours
                            .iter()
                            .map(|h| (h.alert as f32, h.measured as f32))
                            .collect(),
                        4.0,
                        ALERT,
                        MEASURED,
                    )))
                    .child(axis()),
            ));

        let counts: Vec<(&str, usize, u32)> = VERDICTS
            .iter()
            .map(|(name, label, color)| {
                let n = world
                    .spots
                    .iter()
                    .filter(|s| s.verdict.as_deref() == Some(*name))
                    .count();
                (*label, n, *color)
            })
            .filter(|c| c.1 > 0)
            .collect();
        let places = row()
            .h(px(260.))
            .child(card(
                "Places now",
                column()
                    .child(grow(charts::donut(
                        counts.iter().map(|c| (c.1 as f32, c.2)).collect(),
                    )))
                    .child(legend(
                        counts
                            .iter()
                            .map(|c| (format!("{} {}", c.0, c.1), c.2))
                            .collect(),
                    )),
            ))
            .child(card("World (click a place)", self.map.clone()));

        let topics = posts_by_topic(hours);
        let most = topics.first().map_or(1, |t| t.1.max(1));
        let topic_rows = topics.into_iter().take(8).map(|(topic, n)| {
            div()
                .flex()
                .items_center()
                .gap_2()
                .text_sm()
                .child(div().w(px(56.)).child(topic))
                .child(
                    div().flex_1().child(
                        div()
                            .h(px(12.))
                            .rounded_sm()
                            .bg(rgb(ACCENT))
                            .w(gpui::relative(n as f32 / most as f32)),
                    ),
                )
                .child(div().w(px(36.)).text_color(rgb(MUTED)).child(n.to_string()))
        });
        let quake_rows = world.quakes.iter().take(7).map(|q| {
            table_row([
                time_label(q.event_time_ms),
                q.magnitude.map_or("–".into(), |m| format!("{m:.1}")),
                q.depth_km.map_or("–".into(), |d| format!("{d:.0} km")),
                format!("{:.1}, {:.1}", q.latitude, q.longitude),
            ])
        });
        let tables = row()
            .h(px(260.))
            .child(card(
                "Posts by topic",
                column().gap_1().children(topic_rows),
            ))
            .child(card(
                "Recent earthquakes",
                column()
                    .child(
                        table_row(["UTC", "Mag", "Depth", "Position"].map(String::from))
                            .text_color(rgb(MUTED)),
                    )
                    .children(quake_rows),
            ));

        // As tall as its cards, not as tall as the window, so that there is something to scroll.
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap_3()
            .p_3()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(button("back", "← World map", false).on_click(cx.listener(
                        |this, _: &ClickEvent, _, cx| {
                            this.on_map = true;
                            this.map.update(cx, |map, _| map.wheel_zooms = true);
                            this.show_cities(cx);
                            cx.notify();
                        },
                    )))
                    .child(div().text_xl().child(self.place_name(&detail.id))),
            )
            .child(tiles)
            .child(gauges)
            .child(series)
            .child(places)
            .child(tables)
            .into_any_element()
    }
}

fn row() -> Div {
    div().flex().flex_none().gap_3()
}

fn column() -> Div {
    div().size_full().flex().flex_col()
}

fn grow(child: impl IntoElement) -> Div {
    div().flex_1().min_h_0().child(child)
}

fn card(title: &'static str, body: impl IntoElement) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .h_full()
        .flex()
        .flex_col()
        .gap_1()
        .p_3()
        .bg(rgb(CARD))
        .border_1()
        .border_color(rgb(BORDER))
        .rounded_md()
        .child(div().text_sm().child(title))
        .child(grow(body))
}

fn big_number(title: &'static str, value: String, note: String, color: u32) -> Div {
    card(
        title,
        column()
            .child(div().text_2xl().text_color(rgb(color)).child(value))
            .child(div().text_xs().text_color(rgb(MUTED)).child(note)),
    )
}

fn gauge_temperature(temperature: Option<f64>, rain: Option<f64>) -> impl IntoElement {
    let share = temperature.map(|t| (t as f32 + 40.0).max(0.0));
    let note = format!(
        "{} · rain {}",
        temperature.map_or("–".into(), |t| format!("{t:.1} °C")),
        rain.map_or("–".into(), |r| format!("{r:.1} mm"))
    );
    column()
        .child(grow(charts::gauge_dial(share, 85.0, ALERT)))
        .child(div().flex().justify_center().text_sm().child(note))
}

fn legend(items: Vec<(String, u32)>) -> Div {
    div()
        .flex()
        .flex_wrap()
        .gap_3()
        .children(items.into_iter().map(|(label, color)| {
            div()
                .flex()
                .items_center()
                .gap_1()
                .text_xs()
                .child(div().size_2().rounded_full().bg(rgb(color)))
                .child(label)
        }))
}

fn table_row(cells: [String; 4]) -> Div {
    let [time, magnitude, depth, position] = cells;
    div()
        .flex()
        .gap_2()
        .py(px(1.))
        .text_sm()
        .child(div().w(px(48.)).child(time))
        .child(div().w(px(36.)).child(magnitude))
        .child(div().w(px(56.)).child(depth))
        .child(div().flex_1().child(position))
}

fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    active: bool,
) -> gpui::Stateful<Div> {
    div()
        .id(id)
        .px_2()
        .py_1()
        .text_sm()
        .rounded_sm()
        .border_1()
        .border_color(rgb(if active { ACCENT } else { BORDER }))
        .when(active, |d| d.bg(rgb(ACCENT)).text_color(rgb(CARD)))
        .cursor_pointer()
        .child(label.into())
}

impl Render for Dashboard {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(rgb(PAGE))
            .text_color(rgb(TEXT))
            .font_family("IBM Plex Sans")
            .child(self.top_bar(cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.filters(cx))
                    .child(
                        div()
                            .id("cards")
                            .flex_1()
                            .min_w_0()
                            .overflow_y_scroll()
                            .child(if self.on_map {
                                self.world_map()
                            } else {
                                self.cards(cx)
                            }),
                    ),
            )
    }
}
