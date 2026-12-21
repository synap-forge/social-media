# Chatter vs. Reality

Public real-time demo that compares Bluesky chatter with official alerts and measured weather, per place. Built on Apache Fluss and Flink, with a Next.js dashboard on top. The architecture model is [`workspace.dsl`](workspace.dsl) (Structurizr).

| Folder | Model element | State |
|---|---|---|
| [`collectors/`](collectors/) | Collectors | Rust Cargo workspace, one binary per source plus `watchlist-loader`. Built, tested and soaking on K3s. |
| [`schemas/`](schemas/) | Fluss table definitions shared by all components | Fluss DDL, with a privacy check. Deployed. |
| [`data/`](data/) | Watchlist, keywords and thresholds shared by collectors and Flink | JSON data files. 115 places. |
| [`infra/`](infra/) | Deployment | `k3s-soak/` manifests for the 24-hour test. The demo's own deployment is not decided yet (Compose or K3s, #347). |
| [`flink-query-service/`](flink-query-service/) | Flink Query Service | Java, REST. Source exists, not yet built or run against the platform (#359). |
| [`live-api/`](live-api/) | none in the model | Empty. Stays or goes with decision #361. |
| [`web/`](web/) | Dashboard | Empty. Next.js (#362, #363). |
| [`docs/`](docs/) | Versions, assumptions, privacy, runbook, spikes | Markdown |

The Flink streaming jobs and the lakehouse (Paimon) have no folder yet (#354 to #358, #366).

Open assumptions (VERIFY items in the model) are tracked in [`docs/assumptions.md`](docs/assumptions.md).
