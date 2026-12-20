# Collectors

Implements the **Collectors** container. Reads public sources, extracts topic, city and language, drops post text and handles, and writes normalized events to Fluss. Each reader is its own small static binary and runs in its own container.

| Crate | Kind | Component |
|---|---|---|
| `event-model` | library | Event extractor types: normalized events with no field for raw text, handles or IPs |
| `extractor` | library | Event extractor: topic, city and language detection |
| `watchlist` | library | Watchlist and gazetteer loader (reads [`../data/`](../data/)) |
| `cursor-store` | library | Resume cursor store |
| `fluss-writer` | library | Fluss writer: batching, log append, primary-key upsert, bounded buffer |
| `jetstream-reader` | binary | Jetstream reader (Bluesky WebSocket) |
| `alerts-reader` | binary | Alerts reader (Environment Canada CAP) |
| `weather-poller` | binary | Open-Meteo poller |
| `quake-poller` | binary | USGS poller |

`quake-poller` is still a stub (task #343). The other three binaries, the libraries and the tests are done.

## Checks

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked      # unit tests, mock servers, and the real binaries (lifecycle tests)
cargo deny check                     # licences, advisories, banned crates (deny.toml)
```

The toolchain is pinned in `rust-toolchain.toml`. The tests read `fixtures/data/` (an 11-place starter set); the real
watchlist lives in `../data/` and is checked by `crates/watchlist/tests/real_data.rs`.

## End-to-end test (needs the K3s cluster and Podman)

```sh
tools/e2e-replay/run.sh [--skip-build] [--keep]
```

Runs the real `jetstream-reader`, `alerts-reader` and `weather-poller` binaries in a scratch pod against mock sources
(saved fixtures), writes into a scratch Fluss database `e2e`, reads the tables back through the Flink SQL gateway,
compares them with the expected rows, and searches every table and log for canary strings (DID, record key, content
id, handle, the text of every post). It fails on any difference or any canary. Primary-key tables that Fluss has
snapshotted cannot be read from Flink yet (task #349); the script reports them. Nothing is deployed: the pod and
database are removed at the end.

## Images

One static (musl) image per binary, pinned base images, non-root, read-only root file system:

```sh
cd ..    # jobs/social-media is the build context
podman build -f collectors/Dockerfile --build-arg BIN=jetstream-reader -t social-media-jetstream-reader:dev .
```

`.github/workflows/collectors-ci.yml` runs the checks on pull requests; `collectors-images.yml` builds both platforms
natively and, only when `publish` is ticked on the default branch, publishes by digest with a release record.

## Configuration (environment)

Common: `FLUSS_BOOTSTRAP` (required), `FLUSS_DATABASE` (default `social`), `DATA_DIR`, `HEALTH_ADDR` (default
`0.0.0.0:8080`; `/healthz`, `/metrics`), `HEALTH_MAX_SILENCE_SECONDS` (0 = no limit), `LOG_FORMAT` (text or json), `RUST_LOG`, `WRITER_BUFFER`, `WRITER_BATCH`.

- `jetstream-reader`: `JETSTREAM_URLS`, `CURSOR_STORE` (`fluss`, `file`, `none`), `CURSOR_OVERLAP_SECONDS`,
  `CURSOR_MAX_AGE_MINUTES`, `IDLE_TIMEOUT_SECONDS`, `STATE_DIR`.
- `alerts-reader`: `AMQP_URI`, `AMQP_EXCHANGE`, `AMQP_TOPIC`, `AMQP_QUEUE`, `CAP_LISTING_BASE`, `CAP_FALLBACK_BASE`,
  `CATCHUP_HOURS`, `CATCHUP_INTERVAL_MINUTES`.
- `weather-poller`: `OPEN_METEO_URL`, `POLL_INTERVAL_SECONDS` (default from `data/thresholds`), `BATCH_SIZE`,
  `MAX_CALLS_PER_DAY`.

Privacy: post text, handles and DIDs are never stored or logged (`../docs/privacy.md`); `crates/collector-runtime/tests/log_privacy.rs`
checks every logging call.
