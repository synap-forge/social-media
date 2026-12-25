//! The world map as its own component: zoom with the wheel or the buttons, drag to move, hover a city for its verdict,
//! click it to open its dashboard. It knows nothing about the server: the dashboard hands it cities and is told which
//! one was picked.

use crate::charts::{MUTED, TEXT};
use gpui::{
    Bounds, ContentMask, Context, Corners, EventEmitter, Hsla, Image, ImageFormat, IntoElement,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Pixels, Point, Render, ScrollEvent,
    SharedString, Window, canvas, div, fill, point, prelude::*, px, rgb, size,
};
use std::cell::Cell;
use std::rc::Rc;
use std::sync::{Arc, LazyLock};
use std::time::Duration;

/// The background: Tom Patterson's Equal Earth physical map, public domain (`assets/map/README.md`).
static WORLD: LazyLock<Arc<Image>> = LazyLock::new(|| {
    let bytes = include_bytes!("../assets/map/equal-earth.jpg");
    Arc::new(Image::from_bytes(ImageFormat::Jpeg, bytes.to_vec()))
});
const MAP_SIZE: (f32, f32) = (1920.0, 939.0);
const MAX_ZOOM: f32 = 12.0;
/// From this zoom on, cities carry their names.
const NAMES_FROM: f32 = 3.5;
/// A press that moves less than this is a click, not a drag.
const CLICK_SLOP: f32 = 4.0;
/// How far from a dot the pointer may be and still mean it.
const REACH: f32 = 12.0;
const PULSE_STEP: Duration = Duration::from_millis(60);

#[derive(Debug, Clone)]
pub struct City {
    pub id: String,
    pub name: SharedString,
    pub latitude: f64,
    pub longitude: f64,
    pub verdict: &'static str,
    pub color: u32,
    /// Something is going on: the dot is larger and pulses.
    pub lively: bool,
    pub selected: bool,
}

/// The visitor clicked the city with this id.
pub struct Picked(pub String);

/// Where a position is on the map picture, as shares of its width and height. The formulas are those of the Equal
/// Earth projection; the centre and the scale were read off the picture's 0 and 30 degree grid lines.
fn equal_earth(latitude: f64, longitude: f64) -> (f32, f32) {
    const A1: f64 = 1.340264;
    const A2: f64 = -0.081106;
    const A3: f64 = 0.000893;
    const A4: f64 = 0.003796;
    const SCALE: f64 = 352.8;
    let m = 3.0_f64.sqrt() / 2.0;
    let t = (m * latitude.to_radians().sin()).asin();
    let t2 = t * t;
    let t6 = t2 * t2 * t2;
    let x = longitude.to_radians() * t.cos()
        / (m * (A1 + 3.0 * A2 * t2 + t6 * (7.0 * A3 + 9.0 * A4 * t2)));
    let y = t * (A1 + A2 * t2 + t6 * (A3 + A4 * t2));
    (
        ((960.0 + SCALE * x) / f64::from(MAP_SIZE.0)) as f32,
        ((470.0 - SCALE * y) / f64::from(MAP_SIZE.1)) as f32,
    )
}

/// What part of the picture is on screen. Positions are in pixels from the frame's top left corner.
#[derive(Debug, Clone, Copy)]
struct Camera {
    zoom: f32,
    /// The point of the picture, as shares of its size, that sits in the middle of the frame.
    centre: (f32, f32),
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            centre: (0.5, 0.5),
        }
    }
}

impl Camera {
    /// The size of the whole picture on screen: at zoom 1 it just fits the frame.
    fn picture(&self, frame: (f32, f32)) -> (f32, f32) {
        let ratio = MAP_SIZE.0 / MAP_SIZE.1;
        let width = frame.0.min(frame.1 * ratio) * self.zoom;
        (width, width / ratio)
    }

    fn to_screen(self, frame: (f32, f32), at: (f32, f32)) -> (f32, f32) {
        let picture = self.picture(frame);
        (
            frame.0 / 2.0 + (at.0 - self.centre.0) * picture.0,
            frame.1 / 2.0 + (at.1 - self.centre.1) * picture.1,
        )
    }

    fn pan(&mut self, frame: (f32, f32), by: (f32, f32)) {
        let picture = self.picture(frame);
        if picture.0 > 0.0 {
            self.centre.0 -= by.0 / picture.0;
            self.centre.1 -= by.1 / picture.1;
            self.keep_inside(frame);
        }
    }

    /// Zooms by `factor`; what is under `anchor` stays there.
    fn zoom_at(&mut self, frame: (f32, f32), anchor: (f32, f32), factor: f32) {
        let before = self.picture(frame);
        if before.0 <= 0.0 {
            return;
        }
        let offset = (anchor.0 - frame.0 / 2.0, anchor.1 - frame.1 / 2.0);
        let under = (
            self.centre.0 + offset.0 / before.0,
            self.centre.1 + offset.1 / before.1,
        );
        self.zoom = (self.zoom * factor).clamp(1.0, MAX_ZOOM);
        let after = self.picture(frame);
        self.centre = (under.0 - offset.0 / after.0, under.1 - offset.1 / after.1);
        self.keep_inside(frame);
    }

    /// The picture never leaves a gap it could fill.
    fn keep_inside(&mut self, frame: (f32, f32)) {
        let picture = self.picture(frame);
        let hold = |centre: f32, frame: f32, picture: f32| {
            let half = frame / picture / 2.0;
            if half >= 0.5 {
                0.5
            } else {
                centre.clamp(half, 1.0 - half)
            }
        };
        self.centre = (
            hold(self.centre.0, frame.0, picture.0),
            hold(self.centre.1, frame.1, picture.1),
        );
    }
}

struct Drag {
    start: Point<Pixels>,
    last: Point<Pixels>,
    moved: bool,
}

pub struct WorldMap {
    /// Off where the map sits in a page that scrolls: the wheel then moves the page, and the buttons zoom.
    pub wheel_zooms: bool,
    cities: Vec<City>,
    camera: Camera,
    drag: Option<Drag>,
    hover: Option<usize>,
    /// Where the map was last drawn, to turn pointer positions into map positions.
    frame: Rc<Cell<Bounds<Pixels>>>,
    /// Goes from 0 to 1 over and over, for the pulse.
    pulse: f32,
}

impl EventEmitter<Picked> for WorldMap {}

impl WorldMap {
    pub fn new(cx: &mut Context<Self>) -> Self {
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PULSE_STEP).await;
                let alive = this.update(cx, |this, cx| {
                    if this.cities.iter().any(|c| c.lively) {
                        this.pulse = (this.pulse + 0.04) % 1.0;
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            wheel_zooms: true,
            cities: Vec::new(),
            camera: Camera::default(),
            drag: None,
            hover: None,
            frame: Rc::default(),
            pulse: 0.0,
        }
    }

    pub fn set_cities(&mut self, cities: Vec<City>, cx: &mut Context<Self>) {
        self.cities = cities;
        self.hover = None;
        cx.notify();
    }

    fn size(&self) -> (f32, f32) {
        let frame = self.frame.get();
        (f32::from(frame.size.width), f32::from(frame.size.height))
    }

    /// A pointer position, measured from the frame's corner.
    fn local(&self, at: Point<Pixels>) -> (f32, f32) {
        let origin = self.frame.get().origin;
        (f32::from(at.x - origin.x), f32::from(at.y - origin.y))
    }

    fn screen(&self, city: &City) -> (f32, f32) {
        self.camera
            .to_screen(self.size(), equal_earth(city.latitude, city.longitude))
    }

    fn city_at(&self, at: (f32, f32)) -> Option<usize> {
        let distance = |c: &City| {
            let (x, y) = self.screen(c);
            (x - at.0).hypot(y - at.1)
        };
        self.cities
            .iter()
            .enumerate()
            .map(|(i, c)| (i, distance(c)))
            .filter(|(_, d)| *d <= REACH)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    fn zoom_by(&mut self, factor: f32, cx: &mut Context<Self>) {
        let size = self.size();
        self.camera
            .zoom_at(size, (size.0 / 2.0, size.1 / 2.0), factor);
        cx.notify();
    }

    fn pressed(&mut self, event: &MouseDownEvent, _: &mut Window, _: &mut Context<Self>) {
        self.drag = Some(Drag {
            start: event.position,
            last: event.position,
            moved: false,
        });
    }

    fn moved(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        // The button may have been let go where no event reached us.
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
        }
        let size = self.size();
        if let Some(drag) = &mut self.drag {
            let by = (
                f32::from(event.position.x - drag.last.x),
                f32::from(event.position.y - drag.last.y),
            );
            drag.last = event.position;
            let from_start = f32::from(event.position.x - drag.start.x)
                .hypot(f32::from(event.position.y - drag.start.y));
            drag.moved |= from_start > CLICK_SLOP;
            if drag.moved {
                self.camera.pan(size, by);
                self.hover = None;
                cx.notify();
                return;
            }
        }
        let hover = self.city_at(self.local(event.position));
        if hover != self.hover {
            self.hover = hover;
            cx.notify();
        }
    }

    fn released(&mut self, event: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        if self.drag.take().is_some_and(|d| !d.moved)
            && let Some(i) = self.city_at(self.local(event.position))
        {
            cx.emit(Picked(self.cities[i].id.clone()));
        }
    }

    fn scrolled(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        if !self.wheel_zooms {
            return;
        }
        let dy = f32::from(event.delta.pixel_delta(px(20.)).y);
        let size = self.size();
        self.camera
            .zoom_at(size, self.local(event.position), (dy * 0.004).exp());
        self.hover = None;
        // The page around the map must not scroll at the same time.
        cx.stop_propagation();
        cx.notify();
    }

    /// The picture and the dots.
    fn drawing(&self) -> impl IntoElement {
        let frame = self.frame.clone();
        let camera = self.camera;
        let cities = self.cities.clone();
        let hover = self.hover;
        let pulse = self.pulse;
        canvas(
            move |bounds, window, cx| {
                frame.set(bounds);
                WORLD.clone().use_render_image(window, cx)
            },
            move |bounds, picture, window, _| {
                let size_now = (f32::from(bounds.size.width), f32::from(bounds.size.height));
                let place = |at: (f32, f32)| {
                    let (x, y) = camera.to_screen(size_now, at);
                    point(bounds.origin.x + px(x), bounds.origin.y + px(y))
                };
                window.with_content_mask(Some(ContentMask { bounds }), |window| {
                    if let Some(picture) = picture {
                        let corner = place((0.0, 0.0));
                        let (w, h) = camera.picture(size_now);
                        let area = Bounds::new(corner, size(px(w), px(h)));
                        if let Err(error) =
                            window.paint_image(area, area, Corners::default(), picture, 0, false)
                        {
                            eprintln!("cannot draw the map: {error:#}");
                        }
                    }
                    let mut disc = |centre: Point<Pixels>, radius: f32, color: Hsla| {
                        let r = px(radius);
                        let square =
                            Bounds::new(point(centre.x - r, centre.y - r), size(r * 2.0, r * 2.0));
                        window.paint_quad(fill(square, color).corner_radii(r));
                    };
                    // Lively cities last, so that no quiet dot covers them.
                    let mut order: Vec<usize> = (0..cities.len()).collect();
                    order.sort_by_key(|&i| (cities[i].selected, cities[i].lively));
                    for i in order {
                        let city = &cities[i];
                        let centre = place(equal_earth(city.latitude, city.longitude));
                        let mut radius: f32 = if city.lively { 7.0 } else { 5.0 };
                        if hover == Some(i) || city.selected {
                            radius += 2.5;
                        }
                        let color: Hsla = rgb(city.color).into();
                        if city.lively {
                            disc(
                                centre,
                                radius + 14.0 * pulse,
                                color.opacity(0.45 * (1.0 - pulse)),
                            );
                        }
                        // A dark rim keeps the pale dots visible on land and sea.
                        disc(centre, radius + 1.5, rgb(TEXT).into());
                        disc(centre, radius, color);
                    }
                });
            },
        )
        .size_full()
    }

    /// City names once zoomed in, and the card of the city under the pointer.
    fn texts(&self) -> Vec<gpui::Div> {
        let (width, height) = self.size();
        let tag = |x: f32, y: f32| {
            div()
                .absolute()
                .left(px(x))
                .top(px(y))
                .px_1()
                .rounded_sm()
                .bg(gpui::white().opacity(0.85))
                .text_xs()
                .whitespace_nowrap()
        };
        let mut found = Vec::new();
        if self.camera.zoom >= NAMES_FROM {
            // A name that would cover another is left out; lively cities choose first. Zooming further brings it back.
            let mut order: Vec<usize> = (0..self.cities.len()).collect();
            order.sort_by_key(|&i| !(self.cities[i].selected || self.cities[i].lively));
            let mut taken: Vec<(f32, f32, f32)> = Vec::new();
            for i in order {
                let city = &self.cities[i];
                let (x, y) = self.screen(city);
                if self.hover == Some(i)
                    || !(0.0..width).contains(&x)
                    || !(0.0..height).contains(&y)
                {
                    continue;
                }
                // Near enough for this font: the label is not measured before it is drawn.
                let (left, top) = (x + 10.0, y - 8.0);
                let wide = city.name.chars().count() as f32 * 6.5 + 10.0;
                if taken
                    .iter()
                    .any(|&(l, t, w)| left < l + w && l < left + wide && (top - t).abs() < 17.0)
                {
                    continue;
                }
                taken.push((left, top, wide));
                found.push(tag(left, top).child(city.name.clone()));
            }
        }
        if let Some(city) = self.hover.and_then(|i| self.cities.get(i)) {
            let (x, y) = self.screen(city);
            // Kept inside the frame near its right and bottom edges.
            let x = if x > width - 180.0 {
                x - 172.0
            } else {
                x + 14.0
            };
            let y = if y > height - 60.0 { y - 52.0 } else { y + 8.0 };
            found.push(
                tag(x, y)
                    .w(px(160.))
                    .py_1()
                    .border_1()
                    .border_color(rgb(city.color))
                    .child(div().text_sm().child(city.name.clone()))
                    .child(div().text_color(rgb(MUTED)).child(city.verdict)),
            );
        }
        found
    }

    fn controls(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let control = |id: &'static str, label: &'static str| {
            div()
                .id(id)
                .flex()
                .justify_center()
                .w(px(34.))
                .py_1()
                .rounded_sm()
                .border_1()
                .border_color(rgb(0xc3c9d5))
                .bg(gpui::white())
                .text_sm()
                .cursor_pointer()
                .child(label)
        };
        div()
            .absolute()
            .top_2()
            .right_2()
            .flex()
            .flex_col()
            .gap_1()
            // A click on a button is not a click on the map under it.
            .occlude()
            .child(
                control("zoom-in", "+")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.6, cx))),
            )
            .child(
                control("zoom-out", "−")
                    .on_click(cx.listener(|this, _, _, cx| this.zoom_by(1.0 / 1.6, cx))),
            )
            .child(
                control("reset", "All").on_click(cx.listener(|this, _, _, cx| {
                    this.camera = Camera::default();
                    cx.notify();
                })),
            )
    }
}

impl Render for WorldMap {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("world-map")
            .relative()
            .size_full()
            .overflow_hidden()
            .when(self.hover.is_some(), |d| d.cursor_pointer())
            .on_mouse_down(MouseButton::Left, cx.listener(Self::pressed))
            .on_mouse_move(cx.listener(Self::moved))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::released))
            .on_mouse_up_out(
                MouseButton::Left,
                cx.listener(|this, _, _, _| this.drag = None),
            )
            .on_scroll(cx.listener(Self::scrolled))
            .on_hover(cx.listener(|this, inside: &bool, _, cx| {
                if !inside && this.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .child(self.drawing())
            .children(self.texts())
            .child(self.controls(cx))
    }
}

#[cfg(test)]
mod tests {
    use super::{Camera, MAX_ZOOM, equal_earth};

    const FRAME: (f32, f32) = (1000.0, 600.0);

    fn near(a: f32, b: f32) {
        assert!((a - b).abs() < 0.01, "{a} is not near {b}");
    }

    /// Pixel rows and columns of the picture's own grid and outline.
    #[test]
    fn places_positions_on_the_map_picture() {
        let at = |lat, lon| {
            let (x, y) = equal_earth(lat, lon);
            (x * 1920.0, y * 939.0)
        };
        let near = |a: f32, b: f32| assert!((a - b).abs() < 4.0, "{a} is not near {b}");
        near(at(0.0, 0.0).0, 960.0);
        near(at(0.0, 0.0).1, 470.0);
        near(at(30.0, 0.0).1, 261.0);
        near(at(-30.0, 0.0).1, 679.0);
        near(at(0.0, 180.0).0, 1915.0);
        near(at(0.0, -180.0).0, 5.0);
        near(at(90.0, 0.0).1, 5.0);
    }

    #[test]
    fn zooming_keeps_the_point_under_the_pointer() {
        let mut camera = Camera::default();
        let at = (0.3, 0.4);
        let pointer = camera.to_screen(FRAME, at);
        camera.zoom_at(FRAME, pointer, 3.0);
        near(camera.zoom, 3.0);
        near(camera.to_screen(FRAME, at).0, pointer.0);
        near(camera.to_screen(FRAME, at).1, pointer.1);
    }

    #[test]
    fn zoom_is_limited_and_the_picture_stays_in_the_frame() {
        let mut camera = Camera::default();
        camera.zoom_at(FRAME, (0.0, 0.0), 0.1);
        near(camera.zoom, 1.0);
        near(camera.centre.0, 0.5);
        camera.zoom_at(FRAME, (500.0, 300.0), 1000.0);
        near(camera.zoom, MAX_ZOOM);
        camera.pan(FRAME, (1.0e6, -1.0e6));
        // Dragged as far as it goes: the picture's left and bottom edges meet the frame's.
        near(camera.to_screen(FRAME, (0.0, 1.0)).0, 0.0);
        near(camera.to_screen(FRAME, (0.0, 1.0)).1, FRAME.1);
    }
}
