# Gap scores (#356)

Compares what people post with what officials warn about and instruments measure. Code: `flink-jobs/gap-scorer`
(rules in `Gap.java`). Output: `gap_scores`, one row per place, topic and hour with posts, an alert or a measurement.

## How it runs

A Java batch job, run by the `gap-scorer` CronJob (namespace `flink`) at 25 minutes past each hour, after the
baseline scorer. It reads `chatter_scores`, `classified_events` and `alerts`, and rewrites the last 48 hours.

## Rules (proposed)

**Chatter level, 0 to 4.** Fewer than 3 posts in the hour is 0. Otherwise from the z-score of `chatter_scores`:
below 2 is 0, from 2 is 1, from 3 is 2, from 5 is 3, from 8 is 4. With 3 or more posts and no history it is unknown.

**Data severity, 0 to 4** (`docs/classification.md`), kept in two columns:
- alerts: an alert counts from when it is sent until its next version or its expiry (24 hours without one);
- measured: a weather reading counts in its hour, a quake in its hour and the two after it.

`gap` is the chatter level minus the larger of the two.

| `verdict` | Chatter level | Data severity |
|---|---|---|
| `unexplained_chatter` | 1 or more | 0 |
| `agreement` | 1 or more | 1 or more |
| `quiet_warning` | 0 | 2 or more |
| `quiet` | 0 | 0 or 1 |
| `no_baseline` | unknown | any |

**Lead and lag.** Over the 24 hours ending at the scored hour, posts are compared with data severity shifted by up to
6 hours each way. `lead_hours` is the shift that matches best (positive: posts came first). It is NULL unless there
was an hour with 3 or more posts, an hour with severity 2 or more, at least 12 hours to compare and a correlation of
0.5 or more.

## Limits

- Alerts with topic `other` (Environment Canada's plain `weather` alerts) are left out: no chatter topic matches them.
- Missing weather readings count as severity 0.
- Lead and lag are in whole hours, and a single burst and a single event can match by chance.
- The thresholds are constants in `Gap.java`, not in `data/thresholds`, which the collectors parse strictly.
