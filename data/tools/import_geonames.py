#!/usr/bin/env python3
"""Builds data/watchlist/places.json from the GeoNames `cities15000` file.

Usage:
    python3 -I data/tools/import_geonames.py CITIES15000_TXT [--out data/watchlist/places.json] [--report]

The GeoNames file is downloaded by hand into a scratch folder (never into the repository):
https://download.geonames.org/export/dump/cities15000.zip  (licence CC BY 4.0, credit in data/README.md)

What it picks (the numbers below are the knobs to turn):
- every Canadian city of at least CANADA_MIN_POPULATION (Environment Canada alerts only cover Canada);
- the largest cities of the FOCUS_CAPS countries, up to the cap of each (people write about them in English, French, Spanish);
- the largest other cities of the world, at most REST_PER_COUNTRY per country and REST_COUNT in all;
- never a district of a city (feature code PPLX), a historical place, or a name listed in overrides.json "exclude".

Names that two selected places share ("London") get an explicit alias with context words for each place, from overrides.json
"disambiguate". A shared name without such an entry stops the script, so an ambiguity is never shipped silently. A city name that is also an ordinary word (found in
the system word list) stops it too, unless overrides.json lists it in "ordinary_words_ok" or gives it a context alias. Extra aliases (airport
codes, short names) come from overrides.json "aliases", keyed by GeoNames id.

The output is sorted by population. The script needs only the Python standard library.
"""

import argparse
import json
import sys
import unicodedata
from pathlib import Path

CANADA_MIN_POPULATION = 150_000
FOCUS_CAPS = {"US": 14, "GB": 5, "FR": 5, "ES": 5, "MX": 6, "AU": 4, "IE": 1, "NZ": 1}
REST_PER_COUNTRY = 2
REST_COUNT = 40
# Feature codes that are real cities or towns. PPLX is a district of a city, PPLH a historical place, PPLQ abandoned, and so on.
OK_FEATURE_CODES = {"PPL", "PPLA", "PPLA2", "PPLA3", "PPLA4", "PPLA5", "PPLC", "PPLG", "PPLS"}

CANADA_ADMIN = {
    "01": "AB", "02": "BC", "03": "MB", "04": "NB", "05": "NL", "07": "NS",
    "08": "ON", "09": "PE", "10": "QC", "11": "SK", "12": "YT", "13": "NT", "14": "NU",
}


def fold(text: str) -> str:
    """Lower case without accents, like the matching in the Rust loader."""
    decomposed = unicodedata.normalize("NFKD", text.lower())
    return "".join(c for c in decomposed if not unicodedata.combining(c))


def read_cities(path: Path):
    for line in path.read_text(encoding="utf8").splitlines():
        f = line.split("\t")
        if len(f) < 19:
            continue
        yield {
            "id": f[0], "name": f[1], "lat": float(f[4]), "lon": float(f[5]), "feature": f[7],
            "country": f[8], "admin1": f[10], "population": int(f[14]), "timezone": f[17],
        }


def admin_area(city):
    if city["country"] == "CA":
        return CANADA_ADMIN.get(city["admin1"])
    code = city["admin1"]
    return code if code.isalpha() and code.isupper() and len(code) <= 3 else None


def pick(cities, exclude):
    usable = [c for c in cities
              if c["feature"] in OK_FEATURE_CODES and c["id"] not in exclude and f'{c["name"]}|{c["country"]}' not in exclude]
    by_population = sorted(usable, key=lambda c: -c["population"])
    canada = [c for c in by_population if c["country"] == "CA" and c["population"] >= CANADA_MIN_POPULATION]
    focus, taken = [], {}
    for c in by_population:
        if taken.get(c["country"], 0) < FOCUS_CAPS.get(c["country"], 0):
            taken[c["country"]] = taken.get(c["country"], 0) + 1
            focus.append(c)
    rest, taken = [], {}
    for c in by_population:
        if len(rest) >= REST_COUNT:
            break
        if c["country"] == "CA" or c["country"] in FOCUS_CAPS or taken.get(c["country"], 0) >= REST_PER_COUNTRY:
            continue
        taken[c["country"]] = taken.get(c["country"], 0) + 1
        rest.append(c)
    return sorted(canada + focus + rest, key=lambda c: -c["population"])


def build(selected, overrides):
    aliases = overrides.get("aliases", {})
    disambiguate = overrides.get("disambiguate", {})
    by_name = {}
    for c in selected:
        by_name.setdefault(fold(c["name"]), []).append(c)
    problems = []
    for name, group in by_name.items():
        if len(group) < 2:
            continue
        missing = [c["id"] for c in group
                   if not any(fold(a["text"]) == name for a in disambiguate.get(c["id"], []))]
        if missing:
            problems.append(f"the name {name!r} is shared by {[(c['id'], c['country']) for c in group]}; "
                            f'add "disambiguate" entries for {missing}')
    if problems:
        sys.exit("\n".join(problems))
    places = []
    for c in selected:
        entry_aliases = list(aliases.get(c["id"], [])) + list(disambiguate.get(c["id"], []))
        place = {
            "id": c["id"], "name": c["name"], "country": c["country"], "admin_area": admin_area(c),
            "latitude": round(c["lat"], 5), "longitude": round(c["lon"], 5),
            "timezone": c["timezone"] or None, "population": c["population"], "geonames_id": int(c["id"]),
        }
        place = {k: v for k, v in place.items() if v is not None}
        if entry_aliases:
            place["aliases"] = entry_aliases
        places.append(place)
    return places


def dump(places) -> str:
    lines = ["{", '  "places": [']
    for i, p in enumerate(places):
        head = ", ".join(f"{json.dumps(k)}: {json.dumps(v, ensure_ascii=False)}" for k, v in p.items() if k != "aliases")
        block = f"    {{{head}"
        if "aliases" in p:
            block += f',\n      "aliases": {json.dumps(p["aliases"], ensure_ascii=False)}'
        block += "}" + ("," if i + 1 < len(places) else "")
        lines.append(block)
    lines += ["  ]", "}"]
    return "\n".join(lines) + "\n"


def ordinary_word_names(places, dictionary: Path, ok):
    """Names of places that are ordinary words, without a context alias or an entry in `ok`."""
    if not dictionary.exists():
        return []
    words = {w.strip() for w in dictionary.read_text(encoding="utf8", errors="ignore").splitlines() if w.strip().islower()}
    found = []
    for p in places:
        n = fold(p["name"])
        has_context = any(isinstance(a, dict) and a.get("context") and fold(a["text"]) == n for a in p.get("aliases", []))
        if n in words and n not in ok and not has_context:
            found.append(f'{p["name"]} ({p["country"]})')
    return found


def main():
    here = Path(__file__).resolve().parent
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("cities", type=Path, help="cities15000.txt from GeoNames")
    ap.add_argument("--out", type=Path, default=here.parent / "watchlist" / "places.json")
    ap.add_argument("--overrides", type=Path, default=here / "overrides.json")
    ap.add_argument("--report", action="store_true", help="print the picked places and write nothing")
    ap.add_argument("--dictionary", type=Path, default=Path("/usr/share/dict/words"),
                    help="word list used to find city names that are ordinary words")
    args = ap.parse_args()

    overrides = json.loads(args.overrides.read_text(encoding="utf8"))
    exclude = {str(i) for i in overrides.get("exclude", [])}
    ok = {fold(n) for n in overrides.get("ordinary_words_ok", [])}
    places = build(pick(list(read_cities(args.cities)), exclude), overrides)

    unresolved = ordinary_word_names(places, args.dictionary, ok)
    if unresolved:
        print('ordinary words needing an "exclude", an "ordinary_words_ok" or a context alias in overrides.json: '
              + ", ".join(unresolved), file=sys.stderr)
    if args.report:
        for p in places:
            print(f'{p["id"]:>9} {p["country"]} {p.get("admin_area") or "":<3} {p["population"]:>9}  {p["name"]}')
        print(f"{len(places)} places ({sum(1 for p in places if p['country'] == 'CA')} in Canada)")
        return
    if unresolved:
        sys.exit(1)
    args.out.write_text(dump(places), encoding="utf8")
    print(f"wrote {len(places)} places to {args.out}")


if __name__ == "__main__":
    main()
