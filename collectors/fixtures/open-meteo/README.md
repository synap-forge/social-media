# Open-Meteo fixtures

Real responses of the Open-Meteo forecast API (`current=` variables), fetched on 2026-12-20 for the 11 starter places of
`data/watchlist/places.json`, kept unchanged so the weather poller can be tested without the network.

- `forecast-11-places.json`: several locations give a JSON **array**, in the order of the request.
- `forecast-1-place.json`: one location gives a single **object** (the first entry of the file above).

The request is the one `weather-poller` builds (`open_meteo::build_url`). Data: Open-Meteo.com, licence CC BY 4.0
(<https://open-meteo.com/en/license>). See `docs/spikes/open-meteo.md` for the terms.
