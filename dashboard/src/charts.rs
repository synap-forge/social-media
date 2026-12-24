//! The chart shapes: gauge, donut, area, bars and map. Each is a `canvas` that draws its values; labels are ordinary
//! elements around it.

use gpui::{
    Bounds, Hsla, IntoElement, MouseButton, MouseDownEvent, PathBuilder, Pixels, Point,
    SharedString, Styled, Window, canvas, div, fill, point, prelude::*, px, rgb, size,
};
use std::f32::consts::PI;

pub const ACCENT: u32 = 0x20a7c9;
pub const TEXT: u32 = 0x2b2f38;
pub const MUTED: u32 = 0x80879a;
pub const GRID: u32 = 0xe6e8ee;

fn colour(value: u32) -> Hsla {
    rgb(value).into()
}

/// Points on a circle; angles in radians, clockwise from the right.
fn arc(
    centre: Point<Pixels>,
    radius: f32,
    from: f32,
    to: f32,
) -> impl Iterator<Item = Point<Pixels>> {
    let steps = (((to - from).abs() * 24.0).ceil() as usize).max(2);
    (0..=steps).map(move |i| {
        let angle = from + (to - from) * i as f32 / steps as f32;
        point(
            centre.x + px(radius * angle.cos()),
            centre.y + px(radius * angle.sin()),
        )
    })
}

fn line(points: impl Iterator<Item = Point<Pixels>>, width: f32, color: Hsla, window: &mut Window) {
    let mut builder = PathBuilder::stroke(px(width));
    for (i, p) in points.enumerate() {
        if i == 0 {
            builder.move_to(p);
        } else {
            builder.line_to(p);
        }
    }
    if let Ok(path) = builder.build() {
        window.paint_path(path, color);
    }
}

/// A half-circle dial from 0 to `max`, with the value written under it. `None` leaves the dial empty.
pub fn gauge(value: Option<f32>, max: f32, unit: &'static str, color: u32) -> impl IntoElement {
    let text: SharedString = value.map_or("–".into(), |v| format!("{v:.0}{unit}").into());
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .child(
            div()
                .w_full()
                .flex_1()
                .min_h_0()
                .child(gauge_dial(value, max, color)),
        )
        .child(div().text_xl().child(text))
}

/// The dial alone.
pub fn gauge_dial(value: Option<f32>, max: f32, color: u32) -> impl IntoElement {
    let share = value.map_or(0.0, |v| (v / max).clamp(0.0, 1.0));
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let width = f32::from(bounds.size.width);
            let height = f32::from(bounds.size.height);
            let radius = (width / 2.0).min(height) - 8.0;
            if radius <= 4.0 {
                return;
            }
            let centre = point(
                bounds.origin.x + bounds.size.width / 2.0,
                bounds.origin.y + bounds.size.height - px(4.0),
            );
            line(
                arc(centre, radius, PI, 2.0 * PI),
                12.0,
                colour(GRID),
                window,
            );
            if share > 0.0 {
                line(
                    arc(centre, radius, PI, PI + PI * share),
                    12.0,
                    colour(color),
                    window,
                );
            }
        },
    )
    .size_full()
}

/// Shares of a whole as a ring. The legend is drawn by the caller.
pub fn donut(parts: Vec<(f32, u32)>) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            let total: f32 = parts.iter().map(|p| p.0).sum();
            let radius = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0 - 14.0;
            if total <= 0.0 || radius <= 4.0 {
                return;
            }
            let centre = bounds.center();
            let mut from = -PI / 2.0;
            for (value, color) in &parts {
                let to = from + 2.0 * PI * value / total;
                if *value > 0.0 {
                    line(arc(centre, radius, from, to), 22.0, colour(*color), window);
                }
                from = to;
            }
        },
    )
    .size_full()
}

fn grid(bounds: Bounds<Pixels>, window: &mut Window) {
    for i in 0..=4 {
        let y = bounds.origin.y + bounds.size.height * (i as f32 / 4.0);
        let row = Bounds::new(
            point(bounds.origin.x, y - px(1.0)),
            size(bounds.size.width, px(1.0)),
        );
        window.paint_quad(fill(row, colour(GRID)));
    }
}

/// A line with the area under it filled.
pub fn area(values: Vec<f32>, color: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            grid(bounds, window);
            if values.len() < 2 {
                return;
            }
            let top = values.iter().copied().fold(1.0_f32, f32::max);
            let base = bounds.origin.y + bounds.size.height;
            let step = bounds.size.width / (values.len() - 1) as f32;
            let points: Vec<Point<Pixels>> = values
                .iter()
                .enumerate()
                .map(|(i, v)| {
                    let height = bounds.size.height * (v / top);
                    point(bounds.origin.x + step * i as f32, base - height)
                })
                .collect();
            let mut under = PathBuilder::fill();
            under.move_to(point(bounds.origin.x, base));
            points.iter().for_each(|p| under.line_to(*p));
            under.line_to(point(bounds.origin.x + bounds.size.width, base));
            under.close();
            if let Ok(path) = under.build() {
                window.paint_path(path, colour(color).opacity(0.18));
            }
            line(points.into_iter(), 2.0, colour(color), window);
        },
    )
    .size_full()
}

/// Two series side by side on a fixed scale of 0 to `top`.
pub fn paired_bars(values: Vec<(f32, f32)>, top: f32, first: u32, second: u32) -> impl IntoElement {
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            grid(bounds, window);
            let step = bounds.size.width / values.len().max(1) as f32;
            let half = (step - px(2.0)) / 2.0;
            let base = bounds.origin.y + bounds.size.height;
            for (i, (a, b)) in values.iter().enumerate() {
                let x = bounds.origin.x + step * i as f32 + px(1.0);
                for (slot, value, color) in [(0.0, a, first), (1.0, b, second)] {
                    let height = bounds.size.height * (value / top).clamp(0.0, 1.0);
                    let bar =
                        Bounds::new(point(x + half * slot, base - height), size(half, height));
                    window.paint_quad(fill(bar, colour(color)));
                }
            }
        },
    )
    .size_full()
}

pub struct Dot {
    pub latitude: f64,
    pub longitude: f64,
    pub radius: f32,
    pub color: u32,
}

/// Dots on a plain latitude and longitude grid. A click reports the index of the nearest dot.
pub fn map(dots: Vec<Dot>, on_pick: impl Fn(usize, &mut gpui::App) + 'static) -> impl IntoElement {
    let on_pick = std::rc::Rc::new(on_pick);
    canvas(
        |_, _, _| {},
        move |bounds, (), window, _| {
            // Latitudes from 75 north to 60 south hold every tracked place.
            let at = |latitude: f64, longitude: f64| {
                let x = (longitude + 180.0) / 360.0;
                let y = ((75.0 - latitude) / 135.0).clamp(0.0, 1.0);
                point(
                    bounds.origin.x + bounds.size.width * x as f32,
                    bounds.origin.y + bounds.size.height * y as f32,
                )
            };
            for i in 0..=6 {
                let x = bounds.origin.x + bounds.size.width * (i as f32 / 6.0);
                let meridian =
                    Bounds::new(point(x, bounds.origin.y), size(px(1.0), bounds.size.height));
                window.paint_quad(fill(meridian, colour(GRID)));
            }
            grid(bounds, window);
            let centres: Vec<Point<Pixels>> =
                dots.iter().map(|d| at(d.latitude, d.longitude)).collect();
            for (dot, centre) in dots.iter().zip(&centres) {
                let r = px(dot.radius);
                let square = Bounds::new(point(centre.x - r, centre.y - r), size(r * 2.0, r * 2.0));
                window.paint_quad(fill(square, colour(dot.color)).corner_radii(r));
            }
            let on_pick = on_pick.clone();
            window.on_mouse_event(move |event: &MouseDownEvent, _, _, cx| {
                if event.button != MouseButton::Left || !bounds.contains(&event.position) {
                    return;
                }
                let distance = |p: &Point<Pixels>| {
                    let dx = f32::from(p.x - event.position.x);
                    let dy = f32::from(p.y - event.position.y);
                    dx * dx + dy * dy
                };
                let nearest = centres
                    .iter()
                    .enumerate()
                    .min_by(|a, b| distance(a.1).total_cmp(&distance(b.1)));
                if let Some((index, centre)) = nearest
                    && distance(centre) <= 144.0
                {
                    on_pick(index, cx);
                }
            });
        },
    )
    .size_full()
}
