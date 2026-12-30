"use client";
import { useMemo, useState } from "react";
import Chart from "./Chart";
import Posts from "./Posts";
import { HOUR_MS, indexes, rangeName, series, tickLabel, topTerms } from "../lib/derive";
import { useLive } from "../lib/api";
import type { City, Terms, Window } from "../lib/types";
import type { Theme } from "../lib/theme";

const RANGES = [6, 12, 24, 48, 72, 168];
const hourLabel = (ms: number) => new Date(ms).toISOString().slice(11, 16);

function base(theme: Theme) {
  return {
    textStyle: { color: theme.muted },
    tooltip: { trigger: "axis", renderMode: "richText", backgroundColor: theme.surface, borderColor: theme.border, textStyle: { color: theme.text } },
    grid: { left: 44, right: 12, top: 28, bottom: 56 },
  };
}
const axis = (theme: Theme) => ({ axisLine: { lineStyle: { color: theme.border } }, splitLine: { lineStyle: { color: theme.grid } }, axisLabel: { color: theme.muted } });

function gauge(theme: Theme, name: string, value: number | null, min: number, max: number, unit: string, color: string) {
  return {
    tooltip: { renderMode: "richText", formatter: () => `${name}: ${value ?? "–"} ${unit}` },
    series: [{
      type: "gauge", min, max, radius: "92%", center: ["50%", "58%"],
      progress: { show: true, width: 10, itemStyle: { color } }, pointer: { show: false },
      axisLine: { lineStyle: { width: 10, color: [[1, theme.grid]] } }, axisTick: { show: false }, splitLine: { show: false },
      axisLabel: { show: false }, anchor: { show: false }, title: { offsetCenter: [0, "38%"], color: theme.muted, fontSize: 12 },
      detail: { offsetCenter: [0, "0%"], color: theme.text, fontSize: 22, formatter: () => (value === null ? "–" : `${value}${unit ? ` ${unit}` : ""}`) },
      data: [{ value: value ?? min, name }],
    }],
  };
}

function bars(theme: Theme, terms: [string, number][], color: string) {
  const ordered = [...terms].reverse();
  return {
    ...base(theme), tooltip: { ...base(theme).tooltip, trigger: "item" },
    grid: { left: 8, right: 36, top: 4, bottom: 4, containLabel: true },
    xAxis: { type: "value", show: false },
    yAxis: { type: "category", data: ordered.map(([t]) => t), ...axis(theme), axisTick: { show: false }, axisLabel: { color: theme.text, width: 130, overflow: "truncate" } },
    series: [{ type: "bar", data: ordered.map(([, n]) => n), itemStyle: { color, borderRadius: [0, 4, 4, 0] }, barMaxWidth: 16, label: { show: true, position: "right", color: theme.muted } }],
  };
}

function Tile({ name, value, hint }: { name: string; value: string; hint: string }) {
  return <div className="tile" title={hint}><span>{name}</span><strong>{value}</strong><small>{hint}</small></div>;
}

function TermCard({ title, rows, pick, hours, now, theme }: { title: string; rows: Window[]; pick: (r: Window) => Terms; hours: number; now: number; theme: Theme }) {
  const terms = topTerms(rows, pick, hours, now);
  return (
    <section className="card">
      <h3>{title}</h3>
      {terms.length ? <Chart option={bars(theme, terms, theme.posts)} height={Math.max(80, terms.length * 24)} label={title} />
        : <p className="empty">Nothing said often enough in this range.</p>}
    </section>
  );
}

/** What the posts are about, by the model's labels; doubtful ones are only counted. */
function CategoryCard({ rows, hours, now, theme }: { rows: Window[]; hours: number; now: number; theme: Theme }) {
  const all = topTerms(rows, (r) => r.categories ?? {}, hours, now, 30);
  const unclear = all.find(([t]) => t === "unclear")?.[1] ?? 0;
  const terms = all.filter(([t]) => t !== "unclear");
  const total = unclear + terms.reduce((n, [, count]) => n + count, 0);
  return (
    <section className="card">
      <h3>What posts are about</h3>
      {terms.length ? <Chart option={bars(theme, terms, theme.posts)} height={Math.max(80, terms.length * 24)} label="Posts per category" />
        : <p className="empty">No categories yet in this range.</p>}
      {total > 0 && <p className="empty note">Labelled automatically and not always right. {unclear} of {total} posts had no clear category.</p>}
    </section>
  );
}

export default function CityDashboard({ id, theme, onClose }: { id: string; theme: Theme; onClose: () => void }) {
  const [hours, setHours] = useState(24);
  // Whole hours, so the address changes once an hour and the answer can be cached. One hour more than shown, for the
  // comparisons with the hour before.
  const from = Math.floor(Date.now() / HOUR_MS - hours) * HOUR_MS;
  const live = useLive<City>(`/api/cities/${encodeURIComponent(id)}?from=${from}`);
  const [reading, setReading] = useState(false);
  const city = live.data;
  const now = live.at;
  const view = useMemo(() => city && {
    index: indexes(city.hours, hours, now),
    hourly: series(city.hours, HOUR_MS, hours, now),
    minutely: series(city.minutes, 60_000, 60, now),
    // The server keeps a day of posts, so a longer range lists that day.
    listed: { hours: Math.min(hours, 24), since: now - (now % HOUR_MS) - (Math.min(hours, 24) - 1) * HOUR_MS, counted: indexes(city.hours, Math.min(hours, 24), now).posts },
    peak: Math.max(1, ...city.hours.map((h) => h.posts ?? 0)),
  }, [city, hours, now]);

  if (!city || !view) return <aside className="city"><p className="empty">{live.error ?? "Loading…"}</p><button onClick={onClose}>Close</button></aside>;
  const { index, hourly, minutely, listed, peak } = view;
  const current = hourly.at(-1);
  const w = city.weather;
  const show = (v: number | null, suffix = "") => (v === null ? "–" : `${v}${suffix}`);
  const zoom = [{ type: "inside" }, { type: "slider", height: 18, bottom: 8, textStyle: { color: theme.muted } }];
  const line = (name: string, data: (number | null)[], color: string) => ({ name, type: "line", data, showSymbol: false, symbolSize: 8, lineStyle: { width: 2, color }, itemStyle: { color } });
  const x = { type: "category", data: hourly.map((p) => tickLabel(p.start, hours)), ...axis(theme) };

  return (
    <aside className="city" aria-label={`${city.name} dashboard`}>
      <header>
        <h2>{city.name} <small>{city.country}</small></h2>
        <button onClick={onClose} aria-label="Close city">✕</button>
      </header>
      {(live.stale || live.error) && <p className="warn">⚠ Not up to date: {live.error ?? "the server has lost its source"}</p>}
      {city.alerts.map((a, i) => <p className="warn" key={i}>⚠ {a.event}{a.severity ? ` (${a.severity})` : ""}</p>)}

      <div className="range" role="group" aria-label="Time range">
        {RANGES.map((h) => <button key={h} aria-pressed={h === hours} onClick={() => setHours(h)}>{rangeName(h)}</button>)}
        <span>times in UTC</span>
        <button className="open-posts" aria-haspopup="dialog" onClick={() => setReading(true)}>Posts</button>
      </div>

      <div className="gauges">
        {/* Full circle: every hour of the range as busy as the busiest one. */}
        <Chart height={150} label={`Posts in ${rangeName(hours)}`} option={gauge(theme, `posts in ${rangeName(hours)}`, current?.posts == null ? null : index.posts, 0, peak * hours, "", theme.posts)} />
        <Chart height={150} label="Temperature" option={gauge(theme, "temperature", w?.temperature_c ?? null, -30, 45, "°C", theme.weather)} />
        <Chart height={150} label="Wind speed" option={gauge(theme, "wind", w?.wind_speed_kmh ?? null, 0, 100, "km/h", theme.weather)} />
      </div>

      <div className="tiles">
        <Tile name="Activity index" value={show(index.activity)} hint="last full hour; 100 is this city's average" />
        <Tile name="Trend" value={index.trend === null ? "–" : `${index.trend > 0 ? "▲" : index.trend < 0 ? "▼" : ""} ${Math.abs(index.trend)}%`} hint="last full hour against the one before" />
        <Tile name="Voices index" value={show(index.voices)} hint="authors per 100 posts" />
        <Tile name="This hour" value={show(current?.posts ?? null)} hint="posts so far" />
        <Tile name="Hashtag matches" value={show(index.hashtagShare, "%")} hint="found by hashtag" />
        <Tile name="Feels like" value={show(w?.apparent_temperature_c ?? null, " °C")} hint={w ? `rain ${show(w.precipitation_mm, " mm")}, gusts ${show(w.wind_gust_kmh, " km/h")}` : "no observation"} />
      </div>

      <section className="card">
        <h3>Posts and authors per hour</h3>
        <Chart height={240} label="Posts and authors per hour" option={{ ...base(theme), legend: { top: 0, textStyle: { color: theme.text } }, dataZoom: zoom, xAxis: x, yAxis: { type: "value", ...axis(theme) },
          series: [line("Posts", hourly.map((p) => p.posts), theme.posts), line("Authors", hourly.map((p) => p.authors), theme.authors)] }} />
      </section>
      <section className="card">
        <h3>Temperature, °C</h3>
        <Chart height={200} label="Temperature per hour" option={{ ...base(theme), dataZoom: zoom, xAxis: x, yAxis: { type: "value", scale: true, ...axis(theme) },
          series: [{ ...line("°C", hourly.map((p) => p.temperature), theme.weather), connectNulls: true }] }} />
      </section>
      <section className="card">
        <h3>Posts per minute, last hour</h3>
        <Chart height={160} label="Posts per minute" option={{ ...base(theme), grid: { left: 44, right: 12, top: 8, bottom: 24 }, xAxis: { type: "category", data: minutely.map((p) => hourLabel(p.start)), ...axis(theme) }, yAxis: { type: "value", minInterval: 1, ...axis(theme) },
          series: [{ name: "Posts", type: "bar", data: minutely.map((p) => p.posts), itemStyle: { color: theme.posts, borderRadius: [4, 4, 0, 0] } }] }} />
      </section>

      {reading && <Posts id={id} name={city.name} {...listed} onClose={() => setReading(false)} />}
      <CategoryCard rows={city.hours} hours={hours} now={now} theme={theme} />
      <TermCard title="Words people use" rows={city.hours} pick={(r) => r.words} hours={hours} now={now} theme={theme} />
      <TermCard title="Hashtags" rows={city.hours} pick={(r) => r.hashtags} hours={hours} now={now} theme={theme} />
      <TermCard title="Languages (authors, counted hourly)" rows={city.hours} pick={(r) => r.languages} hours={hours} now={now} theme={theme} />

      <details className="card">
        <summary>Hourly figures as a table</summary>
        <table>
          <thead><tr><th>Hour</th><th>Posts</th><th>Authors</th><th>°C</th></tr></thead>
          <tbody>{[...hourly].reverse().map((p) => <tr key={p.start}><td>{new Date(p.start).toISOString().slice(5, 16).replace("T", " ")}</td><td>{show(p.posts)}</td><td>{show(p.authors)}</td><td>{show(p.temperature)}</td></tr>)}</tbody>
        </table>
      </details>
    </aside>
  );
}
