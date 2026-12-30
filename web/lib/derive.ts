import type { Terms, Window } from "./types.ts";

export const HOUR_MS = 3_600_000;

/** Ranges over three days are named in days. */
export const rangeName = (hours: number) => (hours > 72 ? `${hours / 24} d` : `${hours} h`);

/** Where a range of so many clock hours, this one included, begins. */
export const rangeStart = (hours: number, now: number) => now - (now % HOUR_MS) - (hours - 1) * HOUR_MS;

/** A point of an hourly chart, in UTC: with its date once the range is longer than a day. */
export const tickLabel = (ms: number, hours: number) => {
  const iso = new Date(ms).toISOString();
  return hours > 24 ? `${iso.slice(5, 10)} ${iso.slice(11, 16)}` : iso.slice(11, 16);
};

export interface Point { start: number; posts: number | null; authors: number | null; temperature: number | null; wind: number | null }

/**
 * One point per step from the first row inside the range to now. After the first post a step without one had none;
 * before it nothing was being collected, so there is no figure.
 */
export function series(rows: Window[], step: number, count: number, now: number): Point[] {
  const last = now - (now % step);
  const byStart = new Map(rows.map((r) => [r.start_ms, r]));
  const first = Math.max(last - (count - 1) * step, Math.min(...rows.map((r) => r.start_ms)));
  const collecting = Math.min(...rows.filter((r) => r.posts !== null).map((r) => r.start_ms));
  const points: Point[] = [];
  for (let start = first; start <= last; start += step) {
    const r = byStart.get(start);
    points.push({ start, posts: start < collecting ? null : (r?.posts ?? 0), authors: start < collecting ? null : (r?.authors ?? 0), temperature: r?.temperature_c ?? null, wind: r?.wind_speed_kmh ?? null });
  }
  return points;
}

export interface Indexes {
  /** Last complete hour against the average of at least three earlier complete hours, 100 = usual. */
  activity: number | null;
  /** Last complete hour against the one before, in percent. */
  trend: number | null;
  /** Authors per 100 posts, counted hour by hour. */
  voices: number | null;
  /** Posts matched by a hashtag, in percent. */
  hashtagShare: number | null;
  posts: number;
}

export function indexes(rows: Window[], hours: number, now: number): Indexes {
  const current = now - (now % HOUR_MS);
  const inRange = rows.filter((r) => r.start_ms > current - hours * HOUR_MS);
  const sum = (pick: (r: Window) => number | null) => inRange.reduce((t, r) => t + (pick(r) ?? 0), 0);
  const posts = sum((r) => r.posts);
  // The running hour is still filling up, so it is left out of comparisons.
  const complete = series(rows, HOUR_MS, hours + 1, now).slice(0, -1).flatMap((p) => (p.posts === null ? [] : [p.posts]));
  const last = complete.at(-1);
  const before = complete.slice(0, -1);
  const average = before.length >= 3 ? before.reduce((t, n) => t + n, 0) / before.length : 0;
  const previous = before.at(-1);
  return {
    activity: last !== undefined && average > 0 ? Math.round((last / average) * 100) : null,
    trend: last !== undefined && previous ? Math.round(((last - previous) / previous) * 100) : null,
    voices: posts ? Math.round((sum((r) => r.authors) / posts) * 100) : null,
    hashtagShare: posts ? Math.round((sum((r) => r.hashtag_matches) / posts) * 100) : null,
    posts,
  };
}

/** The most frequent terms over the range. Each hour lists only its own top terms, so totals are a lower bound. */
export function topTerms(rows: Window[], pick: (r: Window) => Terms, hours: number, now: number, limit = 10): [string, number][] {
  const current = now - (now % HOUR_MS);
  const totals = new Map<string, number>();
  for (const r of rows) {
    if (r.start_ms <= current - hours * HOUR_MS) continue;
    for (const [term, n] of Object.entries(pick(r))) totals.set(term, (totals.get(term) ?? 0) + n);
  }
  return [...totals].sort((a, b) => b[1] - a[1] || a[0].localeCompare(b[0])).slice(0, limit);
}
