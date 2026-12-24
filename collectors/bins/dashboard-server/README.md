# dashboard-server

The only public service of the demo (#362). It keeps a copy of the result tables in memory and serves it as JSON,
together with the static page. Visitors choose a place id and never send a query, so Fluss load does not depend on how
many visit.

## Routes

Data routes answer `{"stale": bool, "as_of_hour_ms": number|null, "data": ...}`, with `Cache-Control: public,
max-age=5`. `stale` is true while Fluss cannot be followed; the last data is still served. Times are Unix milliseconds.

| Route | `data` |
|---|---|
| `GET /api/places` | a plain list from `data/watchlist` (no envelope) |
| `GET /api/places/{id}/status` | banner: `verdict`, `topic`, `gap`, `lead_hours` |
| `GET /api/places/{id}/now` | `weather` and active `alerts` |
| `GET /api/places/{id}/lanes` | 48 scored hours, oldest first: `alert`, `measured`, `posts`, `chatter_level`, `topics` |
| `GET /api/world` | every place with its position and banner |
| `GET /api/quakes` | quakes of the last 48 hours, newest first |

An id that is not on the watchlist gets 404. Data routes answer 503 until every table has been loaded once. What the
page reads and the rules behind it: [`../../../docs/dashboard-data.md`](../../../docs/dashboard-data.md).

## Settings

| Variable | Default | |
|---|---|---|
| `FLUSS_BOOTSTRAP` | required | Fluss coordinator |
| `FLUSS_DATABASE` | `social` | |
| `DATA_DIR` | `data` | watchlist |
| `HTTP_ADDR` | `0.0.0.0:8000` | public: page and `/api` |
| `STATIC_DIR` | `web` | static page and WASM bundle |
| `HEALTH_ADDR` | `0.0.0.0:8080` | internal only: `/healthz`, `/readyz`, `/metrics` |

The server sets no request rate limit or connection timeout of its own. It is meant to run behind the ingress and
Cloudflare (#367).

## Running it

Fluss is only reachable inside the cluster, so run it there. Tests need no Fluss:

```sh
cargo test -p dashboard-server
```

The image is built like the collectors', from `jobs/social-media`:

```sh
docker build -f collectors/Dockerfile --build-arg BIN=dashboard-server -t dashboard-server:dev .
```
