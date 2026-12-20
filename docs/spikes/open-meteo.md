# Open-Meteo: terms and request cost (task #342, assumption 6)

Read on 2026-12-20 from <https://open-meteo.com/en/terms>, <https://open-meteo.com/en/pricing> and
<https://open-meteo.com/en/docs>. The terms can change; read them again before the demo goes public.

## Verdict

**Allowed for this demo, on one condition: the demo must stay non-commercial.** If the dashboard ever shows
advertising, needs a subscription, or is part of a commercial product, the free API is not allowed and a paid plan
(customer API with an API key) is needed. The code only needs a different URL and an `apikey` parameter for that.

## What the free API requires

| Rule | Text of the terms (shortened) | What we do |
|---|---|---|
| Non-commercial only | Private or non-profit sites or apps **without subscriptions or advertising**; public research at public institutions; education; voluntary donations and a tip jar are fine. Commercial: sites with subscriptions or ads, commercial products or promotion. | The demo has no ads, no subscription, no login. Keep it so. |
| Call limits | Fewer than **10,000 calls a day, 5,000 an hour, 600 a minute**. | The poller refuses to start if its plan needs more than `MAX_CALLS_PER_DAY` (default 8,000). |
| Attribution | The data is **CC BY 4.0**: give credit and say if you changed it. | Credit line below, on the page. |
| Blocking | They may block abusive applications and IPs without notice. Limits apply per IP and application, and shared hosts (Vercel, Netlify, Render ...) may be limited earlier. | K3s on OCI has its own IP. A clear `User-Agent` is sent. |
| No uptime guarantee | "No uptime guarantee", no accuracy guarantee. | A failed poll is skipped and the page shows the last observation time. |

Credit line for the page (the data licence page is <https://open-meteo.com/en/license>):

> Weather data by Open-Meteo.com (CC BY 4.0). Values are model conditions for a 15-minute grid cell, not station readings.

## What a call costs (measured)

One request with 11 places, 9 `current` variables, answered in 0.3 s, reply headers:

```
X-RateLimit-Cost: 11.0
X-RateLimit-Limit: 600.0
X-RateLimit-Window: 60
```

- **Each place in a request counts as one call.** Batching saves HTTP requests, not quota.
- Up to 10 variables per place count as one call; more count as several. The poller asks for 9.
- Free limit per minute is 600, so a batch of 100 places is cheap; the daily limit is the one that matters.

Daily cost = places x (86,400 / interval seconds):

| Places | Every 15 min (default) | Every 30 min |
|---|---|---|
| 11 (starter list) | 1,056 | 528 |
| 83 | 7,968 | 3,984 |
| 100 | 9,600 (over our 8,000 guard) | 4,800 |
| 300 | 28,800 (over the free limit) | 14,400 (over) |

**So the free API supports about 83 places every 15 minutes, or about 166 places every 30 minutes.** The real
watchlist (#337) has to fit this, or poll less often, or only poll places that currently matter.

## The values are model data, not measurements

The `current` block is **15-minute weather model data** for the grid cell around the point ("Current conditions are
based on 15-minutely weather model data"), not a weather station. The data updates every 15 minutes, so polling more
often than that only repeats values; the poller skips an observation whose time it already has.
The page and the README must say "model conditions", not "measured". The model in `workspace.dsl` says "Measured
weather" for Open-Meteo; that wording should change (task #348).

## Response shape (fixtures in `collectors/fixtures/open-meteo/`)

- Several locations: a JSON array in request order. One location: a single object.
- Errors: `{"error": true, "reason": "..."}` (can come with status 200 or 400).
- `current.time` is unix seconds with `timeformat=unixtime`; `timezone=GMT` makes every time UTC.
- The API moves each point to its grid, so `latitude` and `longitude` in the answer differ slightly from the request.
  The poller checks they are within 0.5 degrees and rejects a batch otherwise (protects against a lost order).
