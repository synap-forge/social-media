"use client";
import Link from "next/link";
import { useEffect, useState } from "react";
import WorldMap, { METRICS, type Metric } from "./WorldMap";
import CityDashboard from "./CityDashboard";
import CategoryPosts from "./CategoryPosts";
import { useLive } from "../lib/api";
import { useTheme } from "../lib/theme";
import type { CategoryCount, CityDot } from "../lib/types";

export default function App() {
  const live = useLive<CityDot[]>("/api/cities");
  const theme = useTheme();
  const [metric, setMetric] = useState<Metric>("posts_this_hour");
  const [selected, setSelected] = useState<string | null>(null);
  const cities = live.data ?? [];
  // The ten most popular topics, like the ten busiest cities. "other" is not a topic, so it is not one of them.
  const categories = (useLive<CategoryCount[]>("/api/categories").data ?? []).filter((c) => c.category !== "other").slice(0, 10);
  // Which of the two lists on the map are open, and the category whose posts are being read.
  const [open, setOpen] = useState({ categories: true, cities: true });
  const show = (list: keyof typeof open, shown: boolean) => setOpen((o) => ({ ...o, [list]: shown }));
  const [reading, setReading] = useState<string | null>(null);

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
  const busiest = [...cities].sort((a, b) => b.posts_this_hour - a.posts_this_hour || b.posts_24h - a.posts_24h).slice(0, 10);

  return (
    <main className={selected ? "with-city" : ""}>
      <header className="top">
        <h1>City voices</h1>
        <div className="range" role="group" aria-label="What the dots show">
          {(Object.keys(METRICS) as Metric[]).map((m) => <button key={m} aria-pressed={m === metric} onClick={() => setMetric(m)}>{METRICS[m]}</button>)}
        </div>
        <input list="cities" placeholder="Find a city…" aria-label="Find a city" onChange={(e) => { if (find(e.target.value)) e.target.value = ""; }} />
        <datalist id="cities">{cities.map((c) => <option key={c.id} value={`${c.name}, ${c.country}`} />)}</datalist>
        <div className="range lists" role="group" aria-label="Lists on the map">
          <button aria-pressed={open.categories} onClick={() => show("categories", !open.categories)}>Categories</button>
          <button aria-pressed={open.cities} onClick={() => show("cities", !open.cities)}>Cities</button>
        </div>
        <Link href="/privacy">Privacy and contact</Link>
        <span className={live.error || live.stale ? "status warn" : "status"}>{live.error ? `⚠ ${live.error}` : live.stale ? "⚠ not up to date" : live.data ? <><span className="live-dot" aria-hidden="true">●</span> live</> : "loading…"}</span>
      </header>
      <div className="world">
        <WorldMap cities={cities} metric={metric} theme={theme} selected={selected} onSelect={select} />
        {open.categories && (
          <section className="panel categories" aria-label="Popular categories of the last 24 hours">
            <header><h3>Popular topics · 24 h</h3><button onClick={() => show("categories", false)} aria-label="Close categories">✕</button></header>
            <ol>
              {categories.map((c) => <li key={c.category}><button aria-haspopup="dialog" onClick={() => setReading(c.category)}>{c.category}<b>{c.posts}</b></button></li>)}
            </ol>
          </section>
        )}
        {open.cities && (
          <section className="panel busiest" aria-label="Busiest cities this hour">
            <header><h3>Cities · this hour</h3><button onClick={() => show("cities", false)} aria-label="Close cities">✕</button></header>
            <ol>
              {busiest.map((c) => <li key={c.id}><button aria-pressed={c.id === selected} onClick={() => select(c.id)}>{c.name}<b>{c.posts_this_hour}</b></button></li>)}
            </ol>
          </section>
        )}
      </div>
      {reading && <CategoryPosts key={reading} category={reading} onClose={() => setReading(null)} />}
      {selected && <CityDashboard key={selected} id={selected} theme={theme} onClose={() => select(null)} />}
    </main>
  );
}
