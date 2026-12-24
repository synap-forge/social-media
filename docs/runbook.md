# Runbook

Operating notes for the maintainer. They describe what exists today: the collectors on K3s (the 24-hour soak, `infra/k3s-soak/`). The demo's own deployment on K3s (database `social`) is task #370; until then the same steps apply with the soak manifests.

## What runs

Four long-running collectors write to Fluss (the database is `FLUSS_DATABASE`: `soak` for the soak, `social` for the demo):

- `jetstream-reader`: Bluesky posts, as derived events (`posts`)
- `alerts-reader`: Environment Canada alerts (`alerts`, `alerts_latest`)
- `weather-poller`: Open-Meteo observations (`observations`, `observations_latest`)
- `quake-poller`: USGS earthquakes (`quakes`, `quakes_latest`)

One one-shot tool, `watchlist-loader`, writes the places into the `watchlist` table (a Kubernetes Job).

## Start and stop (K3s soak)

```sh
kubectl apply --dry-run=server -f jobs/social-media/infra/k3s-soak/soak.yaml   # check first
kubectl apply -f jobs/social-media/infra/k3s-soak/soak.yaml
kubectl -n collectors rollout restart deploy/<name>                           # restart one
kubectl delete namespace collectors                                           # stop everything
```

The Fluss tables come first: `jobs/social-media/schemas/apply.sh <database>` (it runs the privacy check, then creates the nine tables). Details and the `0.1.1` steps are in `infra/k3s-soak/README.md`.

Collectors stop cleanly on SIGTERM: they flush the writer and save the cursor (within 30 s).

## What a healthy collector looks like

- The pod is `Running`, `RESTARTS` is 0, `READY` is 1/1 (`/readyz` answers 200).
- No `WARN` or `ERROR` line in `kubectl -n collectors logs deploy/<name>` (logs are JSON in the cluster).
- `/metrics` (port 8080; use `kubectl port-forward`) shows `collector_events_read_total` and `collector_events_written_total` growing, `collector_events_dropped_total` and `collector_failed_flushes_total` at 0, `collector_buffer_buffered` far below `collector_buffer_capacity`, and `collector_last_success_timestamp_seconds` recent.
- Rows grow in the log tables: `SELECT COUNT(*) FROM soak.posts;` (and `alerts`, `observations`, `quakes`) through the Flink SQL gateway. Do not read the `_latest` tables with Flink until #349 is decided.
- Expected rates: Jetstream about 4,000 messages a minute but only a few matched posts; weather 115 observations every 25 minutes; quakes about one request a minute; alerts only when Environment Canada issues one.

## What to do when something is wrong

| Symptom | Likely cause | What to do |
|---|---|---|
| `/readyz` answers 503 | The source or Fluss has been silent longer than `HEALTH_MAX_SILENCE_SECONDS`, or Fluss is unreachable | Read the log for the last error; check the Fluss pods (`kubectl -n fluss get pods`); a restart is safe |
| `collector_events_dropped_total` grows | The writer's buffer is full (Fluss slow or down) | Fix Fluss first; dropped events are lost for the log tables, the `_latest` tables heal on the next poll |
| `collector_failed_flushes_total` grows | Fluss errors (a tablet server restarted: a stall of about 13 s is normal) | If it keeps growing for minutes, check Fluss |
| `jetstream-reader` restarts and no new posts | The public Jetstream server is down | It switches to the next URL in `JETSTREAM_URLS`; add another server if all fail |
| A gap in posts after a long outage | The saved cursor is older than `CURSOR_MAX_AGE_MINUTES` (default 360), so it starts live instead of replaying hours of backlog | Intended; the gap is the outage |
| `weather-poller` refuses to start | The plan exceeds the free Open-Meteo limit (8,000 calls a day) | Raise `weather_poll_seconds` in `data/thresholds` or track fewer places |
| Open-Meteo or USGS answers 429 | Too many requests | The pollers back off; check the intervals |
| Duplicate `alerts` or `quakes` rows after a restart | Overlap: files or versions from the last `CURSOR_OVERLAP_MINUTES` (30) or `CURSOR_OVERLAP_SECONDS` (120) are read again | Expected and harmless; the `_latest` tables upsert |

## Changing the watchlist, keywords and thresholds

All in `data/` (format: `data/README.md`). The collectors read the files at start, from the image or from `DATA_DIR`.

1. Edit the files; run `cargo test -p watchlist` (it validates the real files).
2. Rebuild and publish the images (the data is baked in), update the digests, apply.
3. Run `watchlist-loader` again so the Flink enricher sees the same places (`--prune` also removes places that left the file).

`weather_poll_seconds`, `quake_poll_seconds`, `min_quake_magnitude` and `quake_max_distance_km` are in `data/thresholds/thresholds.json`. Keep the Open-Meteo plan under the free limit (see [spikes/open-meteo.md](spikes/open-meteo.md)).

## Restart behaviour (cursors)

The resume points are in the Fluss table `cursors` (`CURSOR_STORE=fluss`): the Jetstream time, the newest alert file minute, the newest quake update time. After a restart each collector resumes from the saved value minus a small overlap, so a restart leaves no gap and may repeat a few minutes of data. `CURSOR_STORE=file` needs a writable `STATE_DIR`; `none` starts live each time.

## Known limits

- Flink batch reads of Fluss primary-key tables fail once a snapshot exists (platform task #349; tracked here as #353). Log tables are fine.
- The demo's own deployment (#370) and the public edge (#367) are not done yet.
- The privacy rules and the checks that enforce them: [privacy.md](privacy.md).

## Production deployment (K3s)

The collectors run in namespace `social-media` and write to the database `social`. First deployment and the update
procedure (release record, `deploy.sh plan`, `deploy.sh apply`, check) are in `infra/k3s/README.md`.

## Flink jobs

`enrich` runs continuously on the session cluster. `baseline-scorer` (minute 10) and `gap-scorer` (minute 25) are
CronJobs in namespace `flink`. The session has high availability on, so `enrich` comes back after a JobManager
restart.

To change the session or the job without reading everything again:

```sh
flink-jobs/enrich/stop.sh social social                       # prints a savepoint path
# make the change
flink-jobs/enrich/submit.sh social social <savepoint path>    # resumes where it stopped
```

A savepoint fits only the same SQL. After changing `enrich.sql`, resuming from it can fail, and submitting without
it reads the source tables again and repeats rows in `classified_events`.

