# What the page reads (#357)

The dashboard server reads these Fluss tables directly (read pattern: [spikes/fluss-read.md](spikes/fluss-read.md)).
No SQL runs at read time, and **no new table or Flink job is needed**. Checked against `social` on 2026-12-24.

## Elements

| Element | Table | Columns | Fresh |
|---|---|---|---|
| Place picker | `data/watchlist` (the files behind the `watchlist` table) | id, name, country, admin area, position, time zone | with the server image |
| Status banner | `gap_scores`, latest scored hour | `verdict`, `topic`, `gap`, `lead_hours` | hourly |
| Now: weather | `observations_latest` | temperature, wind, precipitation, `weather_code`, `observed_at` | every weather poll |
| Now: alerts | `alerts_latest` | `event`, `severity`, `effective`, `expires`, `is_active` | seconds |
| Lane: alert | `gap_scores` | `alert_severity` per hour | hourly |
| Lane: measured | `gap_scores` | `measured_severity` per hour | hourly |
| Lane: chatter | `gap_scores` | `posts`, `chatter_level`, `zscore` per hour | hourly |
| World strip: places | `data/watchlist` + `gap_scores`, latest scored hour | position and `verdict` | hourly |
| World strip: quakes | `quakes_latest` | `latitude`, `longitude`, `magnitude`, `event_time` | about a minute |

`chatter_scores` is not read: `gap_scores` carries its `posts` and `zscore`.

## Rules for the server (#362)

- **Latest scored hour** is the newest `hour_start` in `gap_scores`. Show it on the page. The baseline job runs at :10 and
  the gap job at :25, and only finished hours are scored, so this data is about 25 to 85 minutes old.
- **No row** for a place, topic and hour means no posts, alert or measurement above a threshold.
- **Banner over several topics:** a proposal, to settle with the page design: `unexplained_chatter`, then
  `quiet_warning`, then `agreement`, then `no_baseline`, then `quiet`; ties go to the larger `gap` in either direction.
- **Active alert:** `is_active` and `expires` not yet passed. Do not rely on `is_active` alone.
- **Memory:** keep the last 48 hours of `gap_scores`; older rows are not on the page.

## Size

`gap_scores` had 2,369 rows about 29 hours after collection started, about 90 an hour. That is roughly 2,000 a day or
800,000 a year. It has no retention, and the server's startup scan reads all of it (#377).

## Not covered

- Chatter for the running hour. Showing it would need a streaming count job and a new table.
