# Flink Query Service (REST)

> **Superseded 2026-12-23:** the dashboard server reads Fluss directly (see [`../docs/assumptions.md`](../../docs/assumptions.md)). Not deployed.

One Java 25 application that replaces the Query API, the Flink SQL Gateway and the Flink query jobs.
It uses the Flink Table API in remote mode: each request becomes one bounded **batch** job on a Flink
session cluster that reads Fluss tables, and the rows come back as JSON.

```
Next.js route handler --REST + bearer token--> Flink Query Service --Table API (remote)--> Flink cluster --> Fluss
```

Changes from the WebSocket version: `ws/` package replaced by `http/`; no per-connection sessions;
batch mode instead of streaming (a request needs a result that ends); the token travels in the
`Authorization` header, never in the URL; `QUERY_TIMEOUT_SECONDS` is mandatory (default 30).

## API

All JSON. `Authorization: Bearer <AUTH_TOKEN>` on everything except `/healthz`.

| Method and path | Purpose | Success |
|---|---|---|
| `GET /healthz` | Liveness (does not call Flink) | `200 {"status":"ok"}` |
| `POST /v1/queries` | Run one query and wait for the rows | `200` |
| `DELETE /v1/queries/{id}` | Cancel a running query | `202` |

Request body for `POST /v1/queries` (unknown fields are rejected):

```json
{ "sql": "SELECT place_id, status FROM place_status WHERE place_id = 'vancouver'",
  "id": "optional-client-id-for-cancel", "maxRows": 200 }
```

Response:

```json
{ "id": "…", "columns": [{"name":"place_id","type":"STRING"}], "rows": [["vancouver","ok"]],
  "rowCount": 1, "truncated": false, "durationMs": 1840 }
```

`truncated: true` means more rows existed than `maxRows`; the job was cancelled after that many.
DECIMAL and temporal values are strings; BIGINT stays a JSON number, so keep values below 2^53
or cast to STRING in SQL.

Errors: `{"error":{"code":"…","message":"…"}}`

| Status | code | Meaning |
|---|---|---|
| 400 | `invalid_request` | Bad JSON, bad field, or SQL that is not a single query |
| 401 / 403 | `unauthorized` / `forbidden` | Missing or wrong token; Origin not allowed |
| 409 | `id_in_use` / `cancelled` | Duplicate id; cancelled by `DELETE` |
| 413 / 415 | | Body over 64 KiB; not `application/json` |
| 422 | `query_rejected` | Flink refused it while planning (unknown table, bad SQL) |
| 429 | `busy` | All permits taken. `Retry-After: 1`. Requests are never queued |
| 500 | `query_failed` | Job failed after submission |
| 503 / 504 | `shutting_down` / `timeout` | Draining; ran longer than `QUERY_TIMEOUT_SECONDS` |

## Configuration (environment variables)

| Variable | Default | Notes |
|---|---|---|
| `AUTH_TOKEN` | required | 16+ characters. Keep it in the Next.js server environment only |
| `HTTP_BIND` / `HTTP_PORT` | `127.0.0.1` / `8080` | Use `0.0.0.0` inside a container; never expose publicly |
| `FLUSS_BOOTSTRAP_SERVERS` | `localhost:9123` | Required unless `DEMO_MODE=true` |
| `FLUSS_DATABASE` | `social` | Database with the result tables; the registered SQL names tables without it |
| `FLINK_MODE` | `local` | `remote` for the real cluster |
| `FLINK_REST_ADDRESS` / `FLINK_REST_PORT` | none / `8081` | Remote mode only |
| `FLINK_PIPELINE_JARS` | none | Remote mode: `file:` URIs of the Fluss connector jar and any others shipped with each job |
| `DEFAULT_PARALLELISM` | `1` | |
| `MAX_CONCURRENT_QUERIES` | `10` | Global permits; the 11th request gets `429` |
| `QUERY_TIMEOUT_SECONDS` | `30` | |
| `MAX_RESULT_ROWS` | `1000` | Upper bound for `maxRows` and its default |
| `ALLOWED_ORIGINS` | empty | Only if a browser calls this service directly. Normally leave empty |
| `DEMO_MODE` | `false` | Uses a finite generated `orders` table instead of Fluss |

## Build and run

```bash
mvn -q package            # jar in target/, dependencies in target/lib/
DEMO_MODE=true AUTH_TOKEN=change-me-0123456789 java -jar target/flink-query-service-0.1.0.jar
curl -s localhost:8080/v1/queries -H 'Authorization: Bearer change-me-0123456789' \
  -H 'Content-Type: application/json' -d '{"sql":"SELECT store_id, SUM(amount) AS total FROM orders GROUP BY store_id"}'
```

## Using it from Next.js

The browser never talks to this service and never sees the token. A route handler holds the SQL
templates and checks the place id against the watchlist before building the statement.
Table and column names below are placeholders until the Fluss tables are designed.

```ts
// app/api/place/[id]/route.ts
import { NextResponse } from "next/server";

export const dynamic = "force-dynamic";
const QUERY_URL = process.env.QUERY_SERVICE_URL!;    // http://query-service:8080
const TOKEN = process.env.QUERY_SERVICE_TOKEN!;      // server only, never NEXT_PUBLIC_
const PLACES = new Set(["vancouver", "calgary", "montreal"]); // generate from the watchlist file

export async function GET(_req: Request, { params }: { params: Promise<{ id: string }> }) {
  const { id } = await params;
  if (!PLACES.has(id)) return NextResponse.json({ error: "unknown place" }, { status: 404 });

  const res = await fetch(`${QUERY_URL}/v1/queries`, {
    method: "POST",
    headers: { "content-type": "application/json", authorization: `Bearer ${TOKEN}` },
    body: JSON.stringify({
      sql: `SELECT lane, score, updated_at FROM place_status WHERE place_id = '${id}'`,
      maxRows: 200,
    }),
    cache: "no-store",
  });
  if (res.status === 429) {
    return NextResponse.json({ error: "busy" }, { status: 503, headers: { "Retry-After": "2" } });
  }
  if (!res.ok) return NextResponse.json({ error: "query failed" }, { status: 502 });

  // Let Cloudflare and browsers share one answer for a few seconds.
  return NextResponse.json(await res.json(), {
    headers: { "Cache-Control": "public, s-maxage=15, stale-while-revalidate=30" },
  });
}
```

## Safety notes

- Every request is a Flink job, so expect seconds per query. The cap, the timeout and the 15 second
  edge cache are what keep the cluster safe; run it as a dedicated session cluster.
- `SqlValidator` is a lexical guard and `sqlQuery` only accepts queries, but a SELECT can still scan
  any table in the catalog. Keep this service on the internal network and let only the Next.js
  server build SQL, from templates and allow-listed values.
- Verified on K3s (2026-12-22) against the Flink 2.3 session and Fluss log tables: queries including `LIMIT`, the permit
  cap, cancel and timeout. Not verified: batch reads of primary-key tables (they fail once a snapshot exists) and
  behaviour under sustained concurrent load.
- On JDK 25 the JVM needs Flink's `--add-opens` and `--add-exports` flags (the list in Flink's
  `env.java.opts.all`); without them `LIMIT` queries fail. The container image must set them.
- Startup in a pod has taken from seconds to several minutes, so give readiness probes generous timeouts.
