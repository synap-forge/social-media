//! One program for both targets: a native desktop window, or the same UI as WebAssembly in a browser.

mod app;
mod charts;
mod data;
mod fetch;
mod map;

use gpui::{App, AppContext, Bounds, TaskExt, WindowBounds, WindowOptions, px, size};
use std::borrow::Cow;

fn main() {
    #[cfg(target_family = "wasm")]
    gpui_platform::web_init();

    gpui_platform::application().run(|cx: &mut App| {
        // The browser build has no system fonts, so the font travels with the app.
        let font = include_bytes!("../assets/fonts/IBMPlexSans-Regular.ttf");
        if let Err(error) = cx
            .text_system()
            .add_fonts(vec![Cow::Borrowed(font.as_slice())])
        {
            eprintln!("cannot load the font: {error:#}");
        }
        let bounds = Bounds::centered(None, size(px(1280.), px(820.)), cx);
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(bounds)),
            ..Default::default()
        };
        cx.open_window(options, |_, cx| cx.new(app::Dashboard::new))
            .detach_and_log_err(cx);
        cx.activate(true);
    });
}
