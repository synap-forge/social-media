# Fluss table definitions

Fluss DDL shared by the collectors (Rust), Flink jobs and Live API. Per the model, schemas are shared as DDL, not as code, because the components use different languages.

- `fluss/log/`: replayable normalized event log tables (posts, alerts, observations, quakes).
- `fluss/pk/`: primary-key tables for latest state, the watchlist dimension and the reader cursors.

All tables live in the Fluss database `social`. `classified_events`, `chatter_scores` and `gap_scores` are left from the retired scoring jobs (#409); nothing writes them now. The dashboard server reads these tables directly; see `dashboard-data.md` (in Quiet, see [`../docs/README.md`](../docs/README.md)).

## Tables

| Table | Kind | Key | Written by | Retention | Holds |
|---|---|---|---|---|---|
| `posts` | log | none | nothing since #401 | 3 days | One row per weather post that matched a watchlist place: `event_time`, `ingest_time`, `place_id`, `topic`, `lang` |
| `alerts` | log | none | alerts-reader | 30 days | Every CAP message (issue, update, cancel), one row per alert and place |
| `observations` | log | none | weather-poller | 14 days | Measured weather per place and poll |
| `quakes` | log | none | quake-poller | 30 days | Every version of an earthquake seen in the USGS feed |
| `classified_events` | log | none | nothing since #409 | 30 days | One row per source event and topic, with severity; see `docs/classification.md` |
| `chatter_scores` | primary key | `place_id, topic, hour_start` | nothing since #409 | none | Posts per place, topic and hour with a z-score; see `docs/baseline.md` |
| `gap_scores` | primary key | `place_id, topic, hour_start` | nothing since #409 | none | Posts against alerts and measurements, with a verdict and lead or lag; see `docs/gap.md` |
| `bsky_posts` | primary key | `author_key, post_key` | jetstream-reader | 7 days | Every new post, with its text; one copy |
| `bsky_post_deletes` | log | none | jetstream-reader | 7 days | Post deletions |
| `bsky_account_deletes` | log | none | jetstream-reader | 7 days | Account deletions |
| `city_posts` | primary key | `author_key, post_key, place_id` | Flink city filter (planned) | 7 days | Posts about a tracked city |
| `post_vectors` | primary key | `author_key, post_key, place_id` | Flink post-embedding (not deployed) | 7 days | A vector per city post, for semantic search; no text |
| `city_activity` | primary key | `place_id, window_start, window_minutes` | Flink city summary (planned) | 7 days | Counts per city and window, with weather |
| `alerts_latest` | primary key | `alert_id, place_id` | alerts-reader | none | Current state per alert and place; `is_active` is false after a cancel or expiry |
| `observations_latest` | primary key | `place_id` | weather-poller | none | Latest measurement per place |
| `quakes_latest` | primary key | `quake_id` | quake-poller | none | Current version of each earthquake |
| `watchlist` | primary key | `place_id` | a loader from `data/watchlist` | none | The tracked places, the dimension the Flink enricher joins |
| `cursors` | primary key | `source` | readers (cursor store) | none | Resume point per source; only used if the cursor store uses Fluss instead of a file |

Retention is `table.log.ttl`. The chatter table is the busiest and is only needed for replay, so it is the shortest. Alerts and quakes are rare, and are what chatter is scored against, so they are kept longer. Long-term history is the lakehouse's job (model assumption 10), and no table sets `table.datalake.enabled` yet.

`bucket.num` is 3 (the cluster has 3 tablet servers); the one-row-per-place and cursor tables use 1.

## Privacy

There is no column for handle, DID, link, IP address or post id. Post text and the author fingerprint are allowed only in the City voices tables (`bsky_*`, `city_posts`; the author fingerprint also in `post_labels` and `post_vectors`), as listed in `check-privacy.sh`. A post id is left out on purpose: together with a public post feed it would trace a row back to its author. The cost is that restarting a reader can write a few rows twice, which the Flink window counts tolerate. `check-privacy.sh` fails if a column name contains one of those words, and `apply.sh` runs it first.

## Conventions

- Times are `TIMESTAMP_LTZ(3)`. `event_time` (or `sent_time`, `observed_at`) is when it happened; `ingest_time` is when a collector wrote it.
- `place_id` is a watchlist place id, text.
- Column names avoid reserved Flink SQL words: the post language is `lang`, not `language`.
- Enum columns hold the variant name as text: `msg_type` is `Alert`, `Update` or `Cancel`; `severity` is `Extreme`, `Severe`, `Moderate`, `Minor` or `Unknown`; `urgency` is `Immediate`, `Expected`, `Future`, `Past` or `Unknown`; `certainty` is `Observed`, `Likely`, `Possible`, `Unlikely` or `Unknown`. They come from the `event-model` types, so the collectors never write another value.
- The primary-key tables list their key columns first, so their column order differs from the log tables. The `fluss-writer` tests check the order against these files.
- Optional source fields are nullable. Everything else is `NOT NULL`.

## Applying

```sh
schemas/apply.sh            # database 'social'
schemas/apply.sh my_test    # any other database name, for a trial run
```

The script runs the statements through the Flink SQL gateway on K3s (`kubectl` access to the cluster is needed), stops on any `[ERROR]`, and checks that every table shows up in `SHOW TABLES`. Every statement is `CREATE ... IF NOT EXISTS`, so running it twice is safe. A changed definition needs `DROP TABLE` first, and that deletes its data.
