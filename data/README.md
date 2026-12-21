# Shared data files

Used by the collectors' watchlist component and loaded into Fluss as a dimension table for the Flink enricher.

- `watchlist/places.json`: the tracked places, their aliases and the context words that tell two places with one name apart.
- `keywords/<lang>.json`: weather keywords per topic, one file per language.
- `thresholds/thresholds.json`: tunable numbers, edited by the maintainer.

The files are plain JSON, loaded by the `watchlist` crate (`collectors/crates/watchlist`). Loading checks everything and stops at the first problem with the file and line, for example `places.json:5: duplicate place id 1`. A collector refuses to start on a bad data file.

**The places in `places.json` come from GeoNames** (115 places: the 34 Canadian cities of 150,000 people or more, the biggest cities of the US, UK, France, Spain, Mexico, Australia, Ireland and New Zealand, and the two biggest of 20 other countries). The collectors' own tests use a separate 11-place copy in `collectors/fixtures/data/`, so rebuilding this list never breaks them.

## Credit and licence (GeoNames)

Place names, coordinates, populations and time zones come from the GeoNames `cities15000` extract, <https://www.geonames.org>, licensed under [Creative Commons Attribution 4.0](https://creativecommons.org/licenses/by/4.0/). The data is provided "as is" without warranty. The dashboard footer must say: "Place data from GeoNames (CC BY 4.0)." Each place keeps its `geonames_id`, so a row can be traced to its source. Environment Canada and Open-Meteo credits are in `docs/spikes/`.

## Rebuilding the list

```
curl -O https://download.geonames.org/export/dump/cities15000.zip    # into a scratch folder, never into this repository
unzip cities15000.zip
python3 -I data/tools/import_geonames.py path/to/cities15000.txt --report   # look at the picks first
python3 -I data/tools/import_geonames.py path/to/cities15000.txt            # writes watchlist/places.json
```

`data/tools/import_geonames.py` picks the places (the numbers at the top of the script are the knobs) and stops when a name is shared by two places or is an ordinary word (Nice, Phoenix) without an entry in `data/tools/overrides.json`. In `overrides.json`: `exclude` drops a place by GeoNames id, `aliases` adds extra names (a bare string, or an object with `text`, `lang` and `context`), `disambiguate` gives each of two same-named places its own conditional alias, and `ordinary_words_ok` accepts a name that is only an ordinary word to the dictionary check (Bangkok). Then run `cargo test -p watchlist`: `tests/real_data.rs` checks that the file loads, that the two Londons are told apart and that every place is found by its name.

After a change of `places.json`, load it into Fluss for the Flink enricher with `watchlist-loader` (see `collectors/README.md`; use `--prune` when a place was removed).

## `watchlist/places.json`

```json
{
  "places": [
    {
      "id": "6173331", "name": "Vancouver", "country": "CA", "admin_area": "BC",
      "latitude": 49.24966, "longitude": -123.11934, "timezone": "America/Vancouver",
      "population": 675218, "geonames_id": 6173331,
      "aliases": ["YVR", "Vancity"]
    }
  ]
}
```

| Field | Required | Meaning |
|---|---|---|
| `id` | yes | Stable id, becomes `place_id` everywhere. Letters, digits, `_`, `-`, up to 32 characters, unique. The GeoNames id as text is the convention. |
| `name` | yes | Display name. It is also an alias (see below). |
| `country` | yes | ISO 3166-1 alpha-2, upper case. |
| `latitude`, `longitude` | yes | Decimal degrees, within -90..90 and -180..180. |
| `admin_area`, `timezone`, `population`, `geonames_id` | no | Copied into the Fluss `watchlist` table. `geonames_id` is kept for the attribution. |
| `aliases` | no | Other names people use in posts. |

### Aliases

An alias is a string, or an object when it needs a condition:

```json
"aliases": [
  "YVR",
  {"text": "Paris", "lang": "fr"},
  {"text": "Paris", "context": ["texas", "tx"]}
]
```

- Matching is on whole words, ignoring case and accents: `Montréal`, `montreal` and `MONTREAL` are the same. Punctuation splits words, so `Paris, TX` is `paris` and `tx`. The longest alias wins at each position, so `New York City` is found as one place and does not also find `York`.
- `lang`: the alias only counts in posts of this language, and only when the language is known. The language must have a file in `keywords/`.
- `context`: the alias only counts if one of these single words also appears in the post.
- The `name` is an alias too, unless you list an alias with the same words yourself, which replaces it. That is how you give the name a context.
- **Two places may share an alias only if each of them has a `lang` or `context` condition.** Otherwise loading fails and names both places. When both a context and a language match, the context wins.
- Accents are folded for common Latin letters, so `Montreal` does not need its own alias; the starter file lists it anyway for clarity.

## `keywords/<lang>.json`

```json
{
  "language": "en",
  "topics": {
    "storm": ["storm", "thunderstorm", "lightning"],
    "heat": ["heat", "heat wave"]
  }
}
```

- The file name must equal `language` (`en.json`), a two or three letter lower-case code.
- A topic is a lower-case code (`storm`, `wind`, `rain`, `snow`, `heat`, `cold`, `fog`, `flood`, `quake`). It becomes `topic` in the `posts` table.
- A keyword is a word or a phrase, matched like an alias. One keyword may belong to one topic only.
- A new language is a new file; nothing else changes.

## `thresholds/thresholds.json`

| Field | Meaning |
|---|---|
| `quake_max_distance_km` | A quake is linked to the nearest place only if it is at most this far away. |
| `min_quake_magnitude` | Quakes below this are ignored. |
| `weather_poll_seconds` | Seconds between Open-Meteo polls. |
| `quake_poll_seconds` | Seconds between USGS polls. |

Unknown fields are rejected, so a misspelled name cannot silently fall back to a default.

## Privacy

These files hold places and words, never posts. The code that reads post text ([`Places::find_in`], [`Keywords::topics_in`]) returns places and topic codes only and keeps nothing.
