# Project: "Pulse of the Internet", a public real-time demo (v2: no Pinot)

## Goal
Build a public, real-time demo for my website that shows live activity from Wikipedia and Bluesky using Apache Flink, Apache Fluss, and Apache Superset. It must be understandable to general visitors, visually polished, and safe to expose publicly. It also doubles as a showcase of the stack: Fluss as the streaming storage layer, Flink as both the stream processor and the SQL query engine, Superset as the dashboard layer.

## How to work
1. Start in plan mode. Before writing code, produce a short plan and list any open questions.
2. Do not rely on memory for versions or APIs. Check the current docs for Fluss, Flink, and Superset, then pin compatible versions (Flink, the Fluss Flink connector, the Fluss Java client, Superset and its Hive driver dependencies) and record them in `docs/versions.md` with the reason for each choice.
3. Work in small, runnable milestones. Each milestone ends with something I can run and see, plus a short note on how to verify it.
4. Tell me when an assumption is unverified. Never invent connector, class, or config names. If something does not exist, say so and propose the closest working alternative.
5. The Flink-to-Superset path (below) is the biggest technical risk. Prove it with a spike before building anything on top of it.

## Architecture (target)
Public sources -> Java collectors -> Fluss (log tables) -> Flink streaming jobs -> Fluss (small primary-key "result" tables) -> Flink SQL Gateway (HiveServer2 endpoint) -> Superset -> website

- Sources:
  - Wikimedia EventStreams `recentchange` (SSE, plain HTTP stream, resumable with the last event ID).
  - Bluesky Jetstream (WebSocket, supports collection filters and a cursor timestamp for resuming).
- Collectors: a small Java service with one reader per protocol, a shared extractor, and a Fluss writer (append writer for log tables, upsert writer for primary-key tables). Handle reconnects, resume from the last ID or cursor, batching, and a bounded buffer for bursts.
- Fluss: log tables for raw normalized events (short retention, replayable) and primary-key tables for latest state and for pre-aggregated dashboard results. Tier history to Paimon or Iceberg later.
- Flink streaming jobs: do all heavy work here, not in Superset. Sliding-window trending, bot vs. human ratios, revert/edit-war detection, language and hashtag stats, a cross-source join (Bluesky posts linking to `wikipedia.org/wiki/<title>` matched against edits on that title), and an activity score per source against its own baseline (index where 100 = typical). Each job writes small result tables (for example top-10 trending, per-minute counts, bot share, language shares) into Fluss primary-key tables, so dashboard queries only read tiny tables.
- Query layer: Flink SQL Gateway with the HiveServer2 endpoint, enabled with `sql-gateway.endpoint.type: hiveserver2` (the docs say the gateway is bundled with Flink and only needs a running cluster). The HiveServer2 endpoint speaks the HiveServer2 wire protocol, and the docs list Hive JDBC, Beeline, DBeaver, and Apache Superset as supported clients. The docs also suggest using it with the Hive catalog and Hive dialect. Run the gateway against a dedicated Flink session cluster, separate from the streaming jobs, so public dashboard queries cannot disturb ingestion.
- Superset: connects through its Hive driver (check the current docs for the exact SQLAlchemy URI and driver packages that must be added to the Superset image). Dashboards embedded with guest tokens and a read-only role. Use Superset's query cache with a 10 to 30 second TTL.

## Known risks to verify (do not assume)
- Whether queries from Superset can read Fluss catalog tables through the HiveServer2 endpoint, given that the endpoint opens sessions with the Hive dialect and Hive module. Test with an actual Fluss primary-key table, not a Hive table.
- Query latency per chart and behavior under concurrent dashboard refreshes. Each Superset query becomes a Flink batch job, so expect seconds, not milliseconds.
- Whether the Hive catalog and extra jars are required, and what that does to the Flink image and version compatibility.
- Which Fluss primary-key lookup and scan patterns work in batch mode for point lookups versus full scans.

## Decision gate and fallback
If the Superset-to-Flink path is too slow, unstable, or cannot read Fluss tables, stop and tell me. The fallback is to have Flink also sink the small result tables to a lightweight database (for example Postgres), which Superset reads natively. Do not switch to the fallback or add Pinot without my approval.

## Privacy rules (hard requirements)
- Extract first, then drop. The collector derives language, hashtags, link domains, and any Wikipedia link target from each Bluesky post, then discards the raw post text.
- Never store or display usernames, handles, DIDs, or IP addresses (anonymous Wikipedia edits expose IPs).
- Do not store Wikipedia edit comments. Keep only derived flags such as `is_revert`.
- Public tables and charts show aggregates and article titles only, with capped result sizes. Provide a configurable blocklist of sensitive article titles for the "recent" and "trending" views.

## Data to keep
- Wikipedia edits: timestamp, wiki, article title, bot flag, minor flag, byte delta, revert flag, anonymous-or-registered flag.
- Bluesky events: timestamp, event type (post, like, repost, follow), language, hashtags, link domains, Wikipedia target (if any).
- Aggregates: per-minute and per-hour rollups by article, hashtag, and language, kept longer than the detail rows.
- Retention: Fluss log tables hours to days, result tables bounded by design, lakehouse (Paimon or Iceberg) for long-term aggregates and any heavy historical charts.

## Dashboard (what to build)
1. Hero row: events per second, edits last hour, posts last hour, bot share.
2. "The pulse": Wikipedia and Bluesky activity index on one axis, spikes visible.
3. Now trending on Wikipedia: top 10 articles with editor counts.
4. Bots vs. humans over the last 24 hours (stacked).
5. Bluesky languages and top hashtags.
6. Edit-war watch: most contested articles right now.
7. "Under the hood": Fluss ingest rate, Flink checkpoint time, and gateway query latency.
Style: dark theme, auto-refresh every 15 to 30 seconds (not faster, because of the query cost), big-number tiles, plain-language captions for non-technical visitors. Every chart must read from a pre-aggregated Fluss result table.

## Milestones
1. Repo skeleton, `docker-compose` for local dev (Fluss, Flink with a session cluster, SQL Gateway, Superset), `docs/versions.md`, and a smoke test that each service starts.
   - Done when: `make up` starts everything and `make smoke` passes.
2. Connection spike (the gate): create one tiny Fluss primary-key table with hand-inserted rows, start the SQL Gateway with the HiveServer2 endpoint, connect Superset, and chart that table. Measure query latency, then run N concurrent refreshes and record the results in `docs/spike-results.md`.
   - Done when: a Superset chart reads a Fluss table through the gateway, with measured latency and a go/no-go recommendation.
3. Wikipedia-only vertical slice: collector -> Fluss log table -> Flink job (edits per minute, bot share, trending articles) -> Fluss result tables -> Superset charts with caching on.
   - Done when: I can open Superset and see live edits-per-minute and a trending-articles table.
4. Bluesky collector plus language and hashtag aggregates.
   - Done when: the languages and hashtags charts update live.
5. Cross-source join, activity index, edit-war detection, and the Fluss primary-key "latest state" tables.
6. Dashboard polish, guest-token embedding, cache tuning, rate limits, and a read-only user, with only the embedded dashboards reachable from outside.
7. Deployment notes for a single VM behind a CDN (Cloudflare), with monitoring for collector lag, Flink checkpoints, and gateway query latency.
8. Lakehouse tiering (Paimon or Iceberg) for the "live vs. history" story.

## Repo layout (proposed, adjust if you have a better idea)
```
/collectors      Java: SSE reader, WebSocket reader, extractor, Fluss writer
/flink           Flink jobs and SQL scripts (streaming aggregates, result tables)
/gateway         SQL Gateway config (HiveServer2 endpoint), session cluster config
/superset        Dockerfile with Hive driver, dashboard exports, theme, embedding config
/infra           docker-compose, Makefile, deployment notes
/docs            versions.md, architecture.md, privacy.md, spike-results.md, runbook.md
```

## Constraints and preferences
- Java for collectors and Flink jobs (Flink SQL where it is clearer). I am comfortable with Java, Flink, and Kafka, so skip the basics and focus on the Fluss and gateway specifics.
- Keep third-party dependencies minimal and well maintained.
- No secrets in the repo. Use `.env.example`.
- Public-facing services must never expose Flink, the SQL Gateway, or Fluss ports directly.
- Write tests for the extractor (privacy rules especially), including a test that proves usernames, IPs, and raw post text never reach Fluss.

## First task
Do not write code yet. Produce:
1. A verified compatibility matrix of versions (with doc links), including which Flink version the Fluss connector and the HiveServer2 endpoint support.
2. A concrete plan for the milestone 2 spike: exact gateway config, the Superset driver and connection string, the Fluss table definition, and how you will measure latency and concurrency.
3. A list of the risks above, each with how you will test it and what the fallback is.
4. A milestone 1 and 2 task breakdown.
Then wait for my approval before implementing.
