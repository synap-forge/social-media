# Spike: one GPUI app, on the desktop and as WebAssembly (assumption 11)

Task: Tasklane #375. Date: 2026-12-24. Result: **it works for both targets; accessibility on the web is missing.**
Go or no-go is the owner's decision. Code: [`../../dashboard/`](../../dashboard/).

## What was built

Three lanes (alerts, measured weather, posts) over 48 hours for one place, with a selected hour that follows the mouse
or the arrow keys. The data is a recorded answer of the dashboard server (Sydney). The same source builds natively and
for the web; the only target-specific line is `gpui_platform::web_init()`.

## Results

| Check | Result |
|---|---|
| Crates | `gpui` and `gpui_platform` 0.3.0 from crates.io, stable Rust 1.100.1 |
| Native macOS | Builds and starts. Its window was not inspected by the agent |
| Web, WebGPU | Renders in headless Chrome on macOS; mouse selection and arrow keys work |
| Web, WebGL2 fallback | With WebGPU disabled, falls back by itself and renders the same |
| Narrow window (500 px) | Layout adapts |
| Size | 7.0 MB of WebAssembly: 2.7 MB with gzip, 2.0 MB with brotli; 157 KB of JavaScript |
| Screen reader | **Nothing.** The page exposes an unnamed canvas and a hidden text field, no text or values |

## What it took

- `gpui_platform` must be used with `default-features = false`: its default `multithreaded` feature needs nightly Rust.
- The release profile must not `strip`, or `wasm-opt` rejects the file.
- The web build has no system fonts, so the app carries IBM Plex Sans (`dashboard/assets/fonts/`, with its licence).

## Not checked

- Safari, Firefox, Windows, Linux, and any real phone. Touch: the app only reacts to mouse movement and keys so far.
- Text input, load time on a slow connection, long-running use.
- Fetching from the server (browser `fetch` against a native HTTP client); the data is bundled.

## Since the spike

The same day the screen grew into the full dashboard with live data from the server (`ureq` on the desktop, the
browser's `fetch` on the web): the one difference between the targets, in `dashboard/src/fetch.rs`. Checked in headless
Chrome on macOS: the cards fill, and choosing a time range and a place works.

## For the decision

The screen reader gap matters for a public page. Options: accept it for the demo; offer a plain HTML text view of the
same data next to the app (served by the dashboard server); or choose another UI library.
