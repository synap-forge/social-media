# Classification rules (enrich job, #354)

Proposed values, to be confirmed by the owner. They live in `flink-jobs/enrich/enrich.sql`.

## Severity, 0 to 4

| Origin | 1 | 2 | 3 | 4 |
|---|---|---|---|---|
| Alert (CAP severity) | Minor, Unknown or none | Moderate | Severe | Extreme |
| Quake (magnitude) | below 4 | 4 to below 5 | 5 to below 6 | 6 and above |
| Wind gust (km/h) | 60 | 90 | 120 | |
| Rain (mm, with a rain or drizzle weather code) | 0.5 | 2 | 5 | |
| Snow (WMO code) | 71, 77, 85 | 73 | 75, 86 | |
| Thunderstorm (WMO code) | | 95 | 96, 99 | |
| Fog (WMO code) | 45, 48 | | | |
| Heat (apparent temperature, °C) | 32 | 38 | 43 | |
| Cold (apparent temperature, °C) | -15 | -25 | -35 | |

A cancelled alert, or one whose urgency is `Past`, has severity 0. A measurement below every threshold writes no row,
so "no measured row" means severity 0. Chatter has no severity: the scorers count it.

## Topics

Chatter keeps the topic the collector found. Alerts are mapped from the official event name (snow and winter storm,
flood, thunderstorm/tornado/hurricane, rain, wind, fog, heat, cold); anything else, including Environment Canada's
plain `weather`, is `other`. Quakes are `quake`. A quake with no tracked place nearby is left out.

## Late data and repeats

The output table has a watermark 5 minutes behind `event_time`. The job itself keeps no state and drops nothing.
Alert updates and quake revisions share a `ref_id`; restarts can repeat source rows.
