# Chatter vs. Reality

Public real-time demo that compares Bluesky chatter with official alerts and measured weather, per place. Built on Apache Fluss and Flink, with a Rust GPUI (WebAssembly) dashboard on top, served by a Rust server that reads Fluss directly. The architecture model is [`workspace.dsl`](workspace.dsl) (Structurizr).

| Folder | Model element | State |
|---|---|---|
| [`collectors/`](collectors/) | Collectors | Rust Cargo workspace, one binary per source plus `watchlist-loader`. Built, tested and soaking on K3s. |
| [`schemas/`](schemas/) | Fluss table definitions shared by all components | Fluss DDL, with a privacy check. Deployed. |
| [`data/`](data/) | Watchlist, keywords and thresholds shared by collectors and Flink | JSON data files. 115 places. |
| [`infra/`](infra/) | Deployment | `k3s-soak/` manifests for the 24-hour test. The demo's own deployment on K3s is task #370. |
| [`Backup/flink-query-service/`](Backup/flink-query-service/) | none in the model | Superseded 2026-12-23 by the dashboard server reading Fluss. Kept for reference (#374). |
| [`Backup/live-api/`](Backup/live-api/) | none in the model | Empty. Not needed; kept for reference (#374). |
| [`dashboard/`](dashboard/) | Dashboard app | GPUI dashboard for desktop and web, with live data from the dashboard server (#363). |
| [`web/`](web/) | none | Empty, replaced by `dashboard/`. |
| [`docs/`](docs/) | Spike code; the documents are in Quiet, see [`docs/README.md`](docs/README.md) | Markdown, Rust |

The Flink streaming jobs and the lakehouse (Paimon) have no folder yet (#354 to #358, #366).

Open assumptions (VERIFY items in the model) are tracked in `assumptions.md` (in Quiet, see [`docs/README.md`](docs/README.md)).
