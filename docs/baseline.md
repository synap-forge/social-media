# Baseline scores (#355)

Answers "is this much chatter unusual for this place and topic?". Code: `flink-jobs/baseline`. Output:
`chatter_scores`, one row per place, topic and completed hour.

## How it runs

A Flink batch job, run by the `baseline-scorer` CronJob (namespace `flink`) at 10 minutes past each hour. The model
draws it as part of the streaming jobs; a batch run was chosen because hours without posts must count as zero, and
because it needs no state: it survives a session restart, and scoring an hour again replaces its row. Each run reads
`classified_events` (30 days) and writes the last 48 hours, so a few missed runs are made up.

## Rules (proposed)

| `baseline` | Compared with | Needs |
|---|---|---|
| `hour_of_week` | the same local hour of the week, up to 8 weeks back (30 days are kept, so about 4) | 3 earlier weeks |
| `recent` | the previous 72 hours | 24 earlier hours |
| `not_enough_history` | nothing; `zscore` is NULL | |

`zscore = (posts - mean) / max(stddev, 1)`. The floor of 1 stops one post in a normally silent place from scoring
very high. Only hours in which some post was collected anywhere are used, so a collector outage is not read as quiet.
The first hour of collection and the running hour are left out.

## When scores mean something

Collection into `social` started 2026-12-22 20:48 UTC. `recent` scores appear from about 2026-12-23 22:10 UTC, and
`hour_of_week` scores from about 2027-01-12.

## Limits

- Repeated rows in `classified_events` (for example after submitting the enrich job again) are counted again.
- `chatter_scores` keeps every row: about 25,000 a day.
- `recent` ignores the daily cycle, so busy times of day score higher than quiet ones.
