# Chatter vs. Reality

Public real-time demo that compares Bluesky chatter with official alerts and measured weather, per place. Built on Apache Fluss, Flink and Superset. The architecture model is [`workspace.dsl`](workspace.dsl) (Structurizr).

| Folder | Model element | Technology |
|---|---|---|
| [`collectors/`](collectors/) | Collectors container | Rust Cargo workspace, one binary per source |
| [`flink-jobs/`](flink-jobs/) | Flink streaming jobs | Flink SQL and Java |
| [`live-api/`](live-api/) | Live API | Java, SSE server |
| [`web/`](web/) | Public live page | Static JavaScript single-page app |
| [`gateway/`](gateway/) | Flink SQL Gateway and query session cluster | Flink SQL Gateway, HiveServer2 endpoint |
| [`superset/`](superset/) | Apache Superset (explore tab) | Superset image and dashboard exports |
| [`lakehouse/`](lakehouse/) | Lakehouse and Fluss tiering | Paimon or Iceberg |
| [`schemas/`](schemas/) | Fluss table definitions shared by all components | Fluss DDL |
| [`data/`](data/) | Watchlist, gazetteer and keyword lists shared by collectors and Flink | JSON or YAML data files |
| [`infra/`](infra/) | Development and production deployment | Docker Compose, reverse proxy, Cloudflare |
| [`docs/`](docs/) | Versions, assumptions, privacy, runbook | Markdown |

Open assumptions (VERIFY items in the model) are tracked in [`docs/assumptions.md`](docs/assumptions.md).
