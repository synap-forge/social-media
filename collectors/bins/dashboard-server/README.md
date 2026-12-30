# dashboard-server

The only public service of the demo (#362). It keeps a copy of the result tables in memory and serves it as JSON,
together with the static page. Visitors never query Fluss, so its load does not depend on how many visit. Search runs in
the server, on vectors held in memory.

## Routes

Data routes answer `{"stale": bool, "data": ...}`, with `Cache-Control: public, max-age=5`. `stale` is true while Fluss
cannot be followed; the last data is still served. Times are Unix milliseconds.

| Route | `data` |
|---|---|
| `GET /api/cities` | every city: name, position, posts, weather |
| `GET /api/cities/{id}` | one city: weather, active alerts, hourly rows (7 days, with posts per category) and minute rows (2 hours) with hashtags, words and languages |
| `GET /api/categories` | categories over all cities, with their post counts, most first |
| `GET /api/categories/{category}/posts/{page}` | `total` and 100 posts of one category, newest first: `time_ms`, `text`, `languages`, `cities` |
| `POST /api/search` with `{"q": "…"}` | `searched` and the 20 posts of the last 24 hours closest in meaning to `q` (2 to 100 characters): `time_ms`, `text`, `languages`, `cities`. Not cached |
| `GET /api/cities/{id}/posts` | up to 50 posts of the last 24 hours, newest first: `time_ms`, `text`, `languages`, `matched_by`, `category` |

The list, city, post and category routes take an optional `?from=…&to=…` (Unix milliseconds, `to` not included), so the page
decides which ranges it offers. A window never reaches past what is kept: 7 days of figures, 24 hours of posts.

The server follows `city_activity`, `observations_latest`, `alerts_latest`, the last 24 hours of `city_posts` and the last 7 days of `post_labels`
(written by the `post-category` job; a score under 0.5 counts as `unclear`). Posts carry
no author or link; `@` handles, links and email addresses are masked, and posts with blocked terms (`src/blocked.txt`) or
more than 8 hashtags are left out. An id that is not on the watchlist gets
404. Data routes answer 503 until every table has been loaded once. Search also needs `post_vectors` (written by the
`post-embedding` job) and answers 503 until that is loaded; the other routes do not wait for it.

The search model (`training/export_embedder.py`) runs in the process with `tract`: about 600 MB of memory. At most 2
searches run at once; per visitor, the Cloudflare Worker allows 10 a minute. A minimum score would not separate good
matches from bad ones (#438), so the answer is always the closest posts.

## Settings

| Variable | Default | |
|---|---|---|
| `FLUSS_BOOTSTRAP` | required | Fluss coordinator |
| `FLUSS_DATABASE` | `social` | |
| `DATA_DIR` | `data` | watchlist |
| `HTTP_ADDR` | `0.0.0.0:8000` | public: page and `/api` |
| `MODEL_DIR` | `model` | `query.int8.onnx` and `tokenizer.json` |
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

## In production

- At most `MAX_REQUESTS` (256) requests run at once, the rest get `503` with `Retry-After`; a request is cut off after
  10 s. Rate limiting per visitor belongs to Cloudflare.
- A table that takes over 120 s to load, or whose changes are silent for 90 s, is loaded again and reported as stale.
- `/metrics` adds `dashboard_requests_total`, `dashboard_request_seconds`, `dashboard_requests_rejected_total`,
  `dashboard_data_stale` and `dashboard_latest_post_window_age_seconds`.

Tried on the cluster (2026-12-24): with Fluss unreachable at start it stays up and not ready, then loads once it can.
An outage while connected was tested with a scripted feed only.

## API description

`GET /api/openapi.json` is the OpenAPI file, generated from the handlers (public:
`https://api.cognitivebridge.ai/dashboard/api/openapi.json`). Import it into Postman or any OpenAPI viewer. A new route
needs its `utoipa::path` attribute and an entry in `ApiDoc`.
