# USGS earthquake feed (quake-poller, task #343)

What was checked on 2026-12-21 and what the poller does with it.

## The feed

`https://earthquake.usgs.gov/earthquakes/feed/v1.0/summary/all_hour.geojson` (also `all_day`, `2.5_day`, ...). A GeoJSON
`FeatureCollection`; each feature has the event `id` (`us7000u7n8`, `ci41593096`, ...), `properties` (`mag`, `magType`,
`time` = origin, `updated` = last revision, both in milliseconds, `type`, `place` free text, `status`, ...) and a `Point`
geometry `[longitude, latitude, depth_km]`. The feed documentation says the feeds are "updated every minute".

- **Conditional requests work with `Last-Modified`, not `ETag`.** The answer has `Last-Modified` and
  `Cache-Control: public, max-age=60` and no `ETag`; sending the same value back as `If-Modified-Since` returned
  `304 Not Modified`. The poller uses exactly that, so an unchanged feed costs a header-only answer.
- **Revisions are real.** In a live run against the day feed one earthquake was revised within minutes (the same id with a
  newer `updated`). Every new version is written to the `quakes` log; `quakes_latest` upserts by id.
- Not everything is an earthquake: `type` can be `quarry blast`, `explosion` and others. Only `earthquake` is kept.
- Weak events are left out below `min_quake_magnitude` (`data/thresholds`, 2.5); an event without a magnitude is kept.

## What is read and what is not

Only `id`, `mag`, `magType`, `time`, `updated`, `type` and the coordinates are deserialized. The free-text `place` field is
never read, so it cannot reach a table or a log. The nearest tracked place within `quake_max_distance_km` (300) is
looked up from the coordinates.

## Request rate

One request per `quake_poll_seconds` (60 by default; `POLL_INTERVAL_SECONDS`, at least 30), about 1,440 a day. In a live
run at 30 s, roughly half the answers were 304. There is no key and no quota that we know of; the feed is cached for 60 s,
so polling faster than once a minute gains nothing.

## Terms and credit (to verify)

USGS describes its earthquake data as US government public domain and asks for credit ("U.S. Geological Survey"). The
page with the policy (`usgs.gov/information-policies-and-instructions/copyrights-and-credits`) answered 403 to an
automated client, so this was **not read today**: the owner should read it once before the demo goes public, and the
dashboard should carry the credit line. The poller identifies itself with a User-Agent that says it is a non-commercial
demo.

## Restarts

The time of the newest written version (`updated`, milliseconds) is kept in the cursor store (source `quakes`). After a
restart, versions updated at or before that time minus `CURSOR_OVERLAP_SECONDS` (120) are not written again; versions in
the overlap can be written twice. In a live run a restart read 205 features and wrote 1 version again instead of 37.

## One-hour run (2026-12-21, K3s, scratch database removed afterwards)

Default settings (hour feed, 60 s): 61 polls in 61 minutes, no warnings or errors; every poll found a new feed (the feed is
regenerated every minute, so at a 60 s interval a 304 is rare; at 30 s about half were 304). It wrote 4 rows for 3
earthquakes (one revised), none within 300 km of a tracked place, and `quakes_latest` held 3 rows. The request rate is
about 1,460 a day.

## Evidence

Live run on K3s (scratch database, removed afterwards), day feed, 30 s interval: first start wrote 38 rows for 37 quakes
(one revision), 2 of them near a tracked place; the restart added 2 rows (the overlap and one new event) and the
primary-key table `quakes_latest` held 38 rows. The same run found a bug in the first version (old quakes that stay in the
feed were forgotten after 6 hours and written again on every poll: 122 rows for 38 quakes); it is fixed and has a test.
