# Spike: Environment Canada alerts, AMQP or HTTP polling

Task #332, model assumption 5 (item 4 in `docs/assumptions.md`). Done 2026-12-20.

**Verdict: go, with AMQP.** The anonymous public broker works from a plain Rust client, and each notification names a public CAP file that is fetched over HTTPS. A directory listing over HTTPS is the catch-up path after downtime, not the main path.

## Results

| Question | Answer | Evidence |
|---|---|---|
| Is the AMQP service open to the public? | Yes. `amqps://anonymous:anonymous@dd.weather.gc.ca:5671/%2f`, TLS, no registration. | Connected in 0.44 to 0.49 s on every run |
| Exchange and topic? | Exchange `xpublic`, topic `v02.post.*.WXO-DD.alerts.cap.#` (`*` is the date) | Bound and consumed; a busier topic (`observations.swob-ml`) delivered messages at once |
| What does a notification hold? | Only a pointer: `<publish time yyyymmddHHMMSS.fff> <base URL> <relative path>`, for example `20261220052940.645 https://dd1.weather.gc.ca/ 20261220/WXO-DD/observations/swob-ml/...xml`. The file is then fetched over HTTPS. | `ec-alerts-amqp-spike` output |
| What does a CAP message contain? | CAP 1.2 XML: `identifier`, `sent`, `status`, `msgType` (`Alert`, `Update`, `Cancel`), `references`, and one `info` block per language (en-CA and fr-CA) with `event`, `severity`, `urgency`, `certainty`, `effective`, `onset`, `expires`, `headline`, `description`, and `area` blocks. | 12 fixtures in `collectors/fixtures/cap/` |
| How is an area described? | Every `area` has a `polygon` (lat,lon pairs) plus geocodes (forecast region `CLC`, census subdivision codes). | 674 areas in 88 messages, all with a parseable polygon |
| Which id is stable across updates? | **Not `identifier`**: every message has a new one. The **first entry of `references`** is the same across the whole chain, and a message with no references starts a chain with its own `identifier`. | All 129 reference links between the 88 messages of 2026-12-19 keep the same first reference (34 chains, up to 7 messages in a day, up to 18 references on one message) |
| How much traffic? | 88 messages on 2026-12-19 over six offices (a winter day): 15 `Alert`, 73 `Update`, 0 `Cancel`; 1 to 32 per office. Files are 14 kB to 510 kB. | Archive of that day |
| HTTP alternative? | Works: `https://dd.weather.gc.ca/today/alerts/cap/<date>/<office>/<hour>/<file>.cap` (and `/<date>/WXO-DD/alerts/cap/<date>/...` for older days). It has no change feed, so each poll lists the date, every office and the current hour: about 15 requests, 20,000 a day at one poll a minute, against about 100 file downloads a day with AMQP. | Listings of both trees (the request count is an estimate) |

**Live alert capture:** a capture on the alerts topic ran for about 18 minutes in the middle of the Canadian night (planned 45, stopped by hand) and received **no alert notification**: the connection, the queue and the binding were fine, but nothing was issued in that time. So the delay between an alert being issued and our client seeing it was **not measured**. The only latency figure is from the busy `observations.swob-ml` topic, where one notification published at 05:29:40 UTC reached the client at 05:29:50 UTC (about 10 s, one sample, and it includes any clock difference between the broker and this Mac), which says nothing precise about alerts. The alerts reader task should log the CAP `sent` time against the receive time so the real delay shows up in its first days of running.

## What the alerts reader needs to do

1. **Receive** notifications over AMQP with `lapin`. Queue `q_anonymous.<app>.<instance>` (the operators ask for an identifying name), durable, `x-expires` 600000 ms (10 minutes after the last connection the server drops the queue and its messages).
2. **Fetch** the CAP file from the base URL and path in the notification, with a descriptive `User-Agent`. Fall back to `https://dd.weather.gc.ca/` plus the path if that host fails.
3. **Catch up** at start and after any reconnect later than the queue lifetime: list `today/alerts/cap/<date>/` (and the previous date around midnight UTC), fetch the files newer than the cursor in `cursors` (source `alerts`) and skip identifiers already seen.
4. **Identity:** `alert_id` is the first `references` entry's identifier, or the message's own `identifier` when it has no references. One `alerts_latest` row per (`alert_id`, `place_id`).
5. **Places:** a watchlist place is covered if its coordinates are inside one of the `area` polygons of the English `info` block (fall back to the first block; the Quebec office puts French first). Tested on 674 real polygons: Calgary, Halifax and London matched real "weather" statements that day; Vancouver, Toronto and Montréal had none. Add a bounding-box test before the polygon test for speed.
6. **Updates can shrink the area.** The CWHX winter storm went from 4 areas to 1 over the day, so places that dropped out must get `is_active = false` in `alerts_latest`. The reader keeps a map `alert_id -> places` in memory and rebuilds it from `alerts_latest` at start.
7. **Fields:** `sent` to `sent_time`, `msgType`, `event` (the issuer's own words, public official text), `severity`, `urgency` and `certainty` (unknown values become `Unknown`), `effective`, `expires`. Never store `headline`, `description`, `instruction`, `senderName` or any free text; they are not columns.
8. **Cancel:** no `Cancel` message appeared in a day of 88, so alerts normally end by `expires`. Treat a `Cancel` like an update that sets `is_active = false` for every place. The fixtures have none; tests build one by changing `msgType`.
9. **Be tolerant.** A note inside every message says the CAP service changes from time to time (event values renamed for coastal flooding and marine alerts, new parameters, time zones). Unknown elements and values must not stop the reader.

## Terms of use

- The ECCC Data Services End-use Licence (v2.1, <https://eccc-msc.github.io/open-data/en/licence/>) allows use worldwide and commercially, royalty free.
- **Attribution is required:** *Contains information licenced under the Data Server End-use Licence of Environment and Climate Change Canada.* The dashboard footer needs this line.
- The licence forbids suggesting official status or endorsement. The dashboard must say it is not an official alert source and that people should follow Environment Canada for real warnings.
- The data is licensed "as is". The MSC Open Data Service Usage Policy (rate and connection limits) was **not found** in the current documentation tree during this spike; keep to a single connection, an identifying queue and user agent, and a handful of file downloads a day.

## Not covered

- Reconnect after a dropped AMQP connection and a missed-message catch-up were designed, not tested (the alerts reader task tests them).
- Real `Cancel` messages and `status` other than `Actual` (such as `Test`) were not seen. The reader should skip any status other than `Actual`.
- Alerts outside Canada: this source covers Canada only, so the demo's alerts view needs Canadian places in the watchlist (#337).
- The Pelmorex NAADS feed named in the service notice was not looked at.

## Files

- `docs/spikes/ec-alerts-amqp-spike/`: the AMQP client used here (`lapin` 2, about 70 lines).
- `collectors/fixtures/cap/`: 12 real CAP messages and their README.
