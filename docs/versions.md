# Pinned versions

Each pin with the reason. Last checked 2026-12-21. Exact crate versions are in `collectors/Cargo.lock`; the lock file is checked in and every CI build uses `--locked`.

## Collectors (Rust)

| Component | Version | Reason |
|---|---|---|
| Rust toolchain | `1.100.1` (`collectors/rust-toolchain.toml`, with rustfmt and clippy) | CI and the image build use exactly the same compiler. |
| Minimum supported Rust | `1.88` (`rust-version` in `collectors/Cargo.toml`) | The code uses let chains, which need 1.88; `fluss-rs` itself needs 1.85. |
| Edition | `2024` | Current edition at the time of writing. |
| `fluss-rs` | `1.0.0` | Proven against Fluss `1.1-jdk25.2` ([spikes/fluss-rs.md](spikes/fluss-rs.md)). The only crate that talks to Fluss is `fluss-writer` (plus `cursor-store` and `watchlist-loader` for key lookups). |
| `tokio` | `1` (lock: 1.54.x) | Async runtime shared by all binaries and by `fluss-rs`. |
| `reqwest` | `0.12` with rustls | HTTP for Open-Meteo, USGS and the Environment Canada listing; no OpenSSL, so the images are static. |
| `lapin` | `2.5` | AMQP client for the Environment Canada broker ([spikes/ec-alerts.md](spikes/ec-alerts.md)). |
| `tokio-tungstenite` | `0.26` | Jetstream WebSocket. |
| `quick-xml` | `0.42` | CAP XML parsing. `cargo-deny` ignores two advisories that come from a second, older copy inside `opendal` (a dependency of `fluss-rs`); see `collectors/deny.toml`. |
| `whatlang` | `0.18` | Language detection in the extractor. |
| `tracing`, `tracing-subscriber` | `0.1`, `0.3` | Logging; a test rejects log fields that could carry post text or identifiers (see [privacy.md](privacy.md)). |

## Images

| Component | Version | Reason |
|---|---|---|
| Build image | `rust:1.100.1-bookworm` by digest (in `collectors/Dockerfile`) | Same compiler as CI; digest of the multi-arch index so a moved tag changes nothing. |
| Runtime image | `gcr.io/distroless/static-debian12:nonroot` by digest | Static binaries need no libc; non-root user 65532; no shell. |
| Collector images | `0.1.0` (run 50681778669, three binaries) and `0.1.1` (run 50895968999, all five binaries) | Immutable tags on GHCR (`ghcr.io/synap-forge/social-media-<binary>`); the deployment uses the index digest from the release record. |

## Platform (not owned by this project)

| Component | Version | Reason |
|---|---|---|
| Fluss | `1.1-jdk25.2` | The server the platform runs on K3s (see the platform repository `k3-platform-deploy`, `releases/platform.json`). |
| Flink | 2.3 with the Fluss connector | Same. Batch reads of Fluss primary-key tables fail until #349 is decided. |
| Java for the Query Service | to decide (#359) | The model says 21; the platform runs 25. |
| Paimon | to decide (#366) | Depends on the Fluss release. |
