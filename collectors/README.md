# Collectors

Implements the **Collectors** container. Reads public sources, extracts topic, city and language, drops post text and handles, and writes normalized events to Fluss. Each reader is its own small static binary and runs in its own container.

| Crate | Kind | Component |
|---|---|---|
| `event-model` | library | Event extractor types: normalized events with no field for raw text, handles or IPs |
| `extractor` | library | Places an earthquake near a tracked city |
| `watchlist` | library | Watchlist and gazetteer loader (reads [`../data/`](../data/)) |
| `cursor-store` | library | Resume cursor store |
| `fluss-writer` | library | Fluss writer: batching, log append, primary-key upsert, bounded buffer |
| `jetstream-reader` | binary | Jetstream reader (Bluesky WebSocket) |
| `alerts-reader` | binary | Alerts reader (Environment Canada CAP) |
| `weather-poller` | binary | Open-Meteo poller |
| `quake-poller` | binary | USGS poller |
| `watchlist-loader` | binary | One-shot: writes `data/watchlist` into the Fluss `watchlist` table for the Flink enricher |

All four collector binaries, the libraries and the tests are done.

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

All five binaries have an image (`jetstream-reader`, `alerts-reader`, `weather-poller`, `quake-poller`, and the one-shot
`watchlist-loader`, which runs as a Kubernetes Job; its smoke test checks that it fails fast without Fluss instead of
waiting for `/metrics`). The places are baked into the image, so a new `data/watchlist` needs a new image version.

`.github/workflows/collectors-ci.yml` runs the checks on pull requests; `collectors-images.yml` builds both platforms
natively and, only when `publish` is ticked on the default branch, publishes by digest with a release record.

## Configuration (environment)

Common: `FLUSS_BOOTSTRAP` (required), `FLUSS_DATABASE` (default `social`), `DATA_DIR`, `HEALTH_ADDR` (default
`0.0.0.0:8080`; `/healthz`, `/metrics`), `HEALTH_MAX_SILENCE_SECONDS` (0 = no limit), `LOG_FORMAT` (text or json), `RUST_LOG`, `WRITER_BUFFER`, `WRITER_BATCH`.

- `jetstream-reader`: `JETSTREAM_URLS`, `CURSOR_STORE` (`fluss`, `file`, `none`), `CURSOR_OVERLAP_SECONDS`,
  `CURSOR_MAX_AGE_MINUTES`, `IDLE_TIMEOUT_SECONDS`, `STATE_DIR`.
- `alerts-reader`: `AMQP_URI`, `AMQP_EXCHANGE`, `AMQP_TOPIC`, `AMQP_QUEUE`, `CAP_LISTING_BASE`, `CAP_FALLBACK_BASE`,
  `CATCHUP_HOURS`, `CATCHUP_INTERVAL_MINUTES`, and for restarts `CURSOR_STORE` (`fluss`, `file`, `none`),
  `CURSOR_OVERLAP_MINUTES` (default 30), `CURSOR_SAVE_SECONDS`, `STATE_DIR`: it keeps the publication time of the newest
  handled file (cursor source `alerts`) and, after a restart, catches up from there minus the overlap instead of
  replaying the whole `CATCHUP_HOURS` window. Files inside the overlap are read again, so a restart can repeat the alerts
  of the last overlap minutes in `alerts` (the `_latest` upserts are harmless).
- `weather-poller`: `OPEN_METEO_URL`, `POLL_INTERVAL_SECONDS` (default from `data/thresholds`), `BATCH_SIZE`,
  `MAX_CALLS_PER_DAY`.

- `quake-poller`: `FEED_URL` (default the USGS "past hour" summary feed), `POLL_INTERVAL_SECONDS` (default `quake_poll_seconds`
  from `data/thresholds`, at least 30), `HTTP_TIMEOUT_SECONDS`, `RETRIES`, and for restarts `CURSOR_STORE` (`fluss`, `file`,
  `none`), `CURSOR_OVERLAP_SECONDS` (default 120), `CURSOR_SAVE_SECONDS`, `STATE_DIR`. It asks with `If-Modified-Since` and
  writes new and revised earthquakes; see `../docs/spikes/usgs.md`.
- `watchlist-loader` (runs once and exits; no health endpoint): the common settings above (`FLUSS_BOOTSTRAP`,
  `FLUSS_DATABASE`, `DATA_DIR`), and the flags `--prune` (also remove rows of places no longer in the file; refuses an empty
  file) and `--dry-run` (only count). Rows that already match are skipped, so a second run writes nothing. Run it after every
  change of `data/watchlist/`. Like the other binaries it needs to run inside the cluster (Fluss brokers are not reachable from outside).

Privacy: handles and DIDs are never stored, and post text is stored only in `bsky_posts` and never logged; `crates/collector-runtime/tests/log_privacy.rs`
checks every logging call.

## The Jetstream reader

It writes **every** post, with its text, to `bsky_posts`, and every post and account deletion to `bsky_post_deletes` and
`bsky_account_deletes`. It does no city matching. `FINGERPRINT_KEY` (a secret of at least 32 characters) is required:
authors and posts are stored only as HMAC fingerprints made with it. Changing the key means later deletions no longer
match earlier posts. Mentions and links are removed from the text.

When the writer's buffer is full the reader waits instead of dropping, and the cursor does not move past what was not
accepted. Records still in the buffer are lost if the process is killed while Fluss is unreachable.

It collects from the moment it starts: do not deploy it before the items of task #399 are done.
