# dashboard

The page of the demo as one GPUI app: a native desktop window, and the same code as WebAssembly in a browser.
It is laid out like an Apache Superset dashboard (filters, numbers, gauges, graphs, a donut, a map and tables) and
shows live data from the dashboard server, which reads Fluss. Spike results: [`../docs/spikes/gpui.md`](../docs/spikes/gpui.md).

```sh
DASHBOARD_URL=http://127.0.0.1:8000 cargo run   # desktop; this is also the default address
trunk build --release                           # web files in dist/; serve them with the server's STATIC_DIR
```

The web build asks the server that served the page, so `trunk serve` alone shows no data.

Choose a place in the list or on the map, and 12, 24 or 48 hours at the top left. The data is fetched again every
20 seconds. `fixtures/` holds recorded server answers, used only by the tests.

It is its own Cargo workspace, apart from `collectors/`: GPUI's dependencies are large and unrelated.
