"use client";
import Link from "next/link";
import { useEffect, useState } from "react";
import WorldMap, { METRICS, type Metric } from "./WorldMap";
import CityDashboard from "./CityDashboard";
import CategoryPosts from "./CategoryPosts";
import SearchResults from "./SearchResults";
import About, { aboutSeen } from "./About";
import { useLive } from "../lib/api";
import { rangeName, rangeStart } from "../lib/derive";
import { useTheme } from "../lib/theme";
import type { CategoryCount, CityDot } from "../lib/types";

const RANGES = [1, 12, 24, 48, 72];

export default function App() {
  // The map and both lists cover the same hours.
  const [hours, setHours] = useState(24);
  const from = rangeStart(hours, Date.now());
  const range = hours === 1 ? "this hour" : `in ${rangeName(hours)}`;
  const title = hours === 1 ? "this hour" : rangeName(hours);
  const live = useLive<CityDot[]>(`/api/cities?from=${from}`);
  const theme = useTheme();
  const [metric, setMetric] = useState<Metric>("posts");
  const [selected, setSelected] = useState<string | null>(null);
  const cities = live.data ?? [];
  // The ten most popular topics, like the ten busiest cities. "other" is not a topic, so it is not one of them.
  const categories = (useLive<CategoryCount[]>(`/api/categories?from=${from}`).data ?? []).filter((c) => c.category !== "other").slice(0, 10);
  // Which of the two lists on the map are open, and the category whose posts are being read.
  const [open, setOpen] = useState({ categories: true, cities: true });
  const show = (list: keyof typeof open, shown: boolean) => setOpen((o) => ({ ...o, [list]: shown }));
  const [reading, setReading] = useState<string | null>(null);
  const [query, setQuery] = useState<string | null>(null);
  const [about, setAbout] = useState(false);
  useEffect(() => { if (!aboutSeen()) setAbout(true); }, []);

  // The chosen city is in the address, so it can be shared and the back button works.
  useEffect(() => {
    const read = () => setSelected(new URLSearchParams(location.search).get("city"));
    read();
    addEventListener("popstate", read);
    return () => removeEventListener("popstate", read);
  }, []);
  const select = (id: string | null) => {
    setSelected(id);
    history.pushState(null, "", id ? `?city=${encodeURIComponent(id)}` : location.pathname);
  };
  const find = (text: string) => {
    const found = cities.find((c) => `${c.name}, ${c.country}` === text);
    if (found) select(found.id);
    return found;
  };
  const busiest = [...cities].sort((a, b) => b.posts - a.posts || a.name.localeCompare(b.name)).slice(0, 10);

  return (
    <main className={selected ? "with-city" : ""}>
      <header className="top">
        <h1>City voices</h1>
        <div className="range" role="group" aria-label="What the dots show">
          {(Object.keys(METRICS) as Metric[]).map((m) => <button key={m} aria-pressed={m === metric} onClick={() => setMetric(m)}>{METRICS[m]}</button>)}
        </div>
        <div className="range" role="group" aria-label="Time range">
          {RANGES.map((h) => <button key={h} aria-pressed={h === hours} onClick={() => setHours(h)}>{rangeName(h)}</button>)}
        </div>
        <input list="cities" placeholder="Find a city…" aria-label="Find a city" onChange={(e) => { if (find(e.target.value)) e.target.value = ""; }} />
        <datalist id="cities">{cities.map((c) => <option key={c.id} value={`${c.name}, ${c.country}`} />)}</datalist>
        <form role="search" onSubmit={(e) => { e.preventDefault(); const q = String(new FormData(e.currentTarget).get("q")).trim(); if (q.length >= 2) setQuery(q); }}>
          <input name="q" placeholder="Search posts…" aria-label="Search posts by meaning" minLength={2} maxLength={100} enterKeyHint="search" />
        </form>
        <div className="range lists" role="group" aria-label="Lists on the map">
          <button aria-pressed={open.categories} onClick={() => show("categories", !open.categories)}>Categories</button>
          <button aria-pressed={open.cities} onClick={() => show("cities", !open.cities)}>Cities</button>
        </div>
        <button className="as-link" aria-haspopup="dialog" onClick={() => setAbout(true)}>How it works</button>
        <Link href="/privacy">Privacy and contact</Link>
        <span className={live.error || live.stale ? "status warn" : "status"}>{live.error ? `⚠ ${live.error}` : live.stale ? "⚠ not up to date" : live.data ? <><span className="live-dot" aria-hidden="true">●</span> live</> : "loading…"}</span>
      </header>
      <div className="world">
        <WorldMap cities={cities} range={range} metric={metric} theme={theme} selected={selected} onSelect={select} />
        {open.categories && (
          <section className="panel categories" aria-label={`Popular categories ${range}`}>
            <header><h3>Popular topics · {title}</h3><button onClick={() => show("categories", false)} aria-label="Close categories">✕</button></header>
            <ol>
              {categories.map((c) => <li key={c.category}><button aria-haspopup="dialog" onClick={() => setReading(c.category)}>{c.category}<b>{c.posts}</b></button></li>)}
            </ol>
          </section>
        )}
        {open.cities && (
          <section className="panel busiest" aria-label={`Busiest cities ${range}`}>
            <header><h3>Cities · {title}</h3><button onClick={() => show("cities", false)} aria-label="Close cities">✕</button></header>
            <ol>
              {busiest.map((c) => <li key={c.id}><button aria-pressed={c.id === selected} onClick={() => select(c.id)}>{c.name}<b>{c.posts}</b></button></li>)}
            </ol>
          </section>
        )}
      </div>
      {about && <About onClose={() => setAbout(false)} />}
      {reading && <CategoryPosts key={reading} category={reading} hours={Math.min(hours, 24)} onClose={() => setReading(null)} />}
      {query && <SearchResults key={query} query={query} onClose={() => setQuery(null)} />}
      {selected && <CityDashboard key={selected} id={selected} theme={theme} onClose={() => select(null)} />}
    </main>
  );
}
