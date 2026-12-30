import assert from "node:assert/strict";
import { test } from "node:test";
import { HOUR_MS, indexes, rangeName, rangeStart, series, tickLabel, topTerms } from "../lib/derive.ts";
import type { Window } from "../lib/types.ts";

const NOW = 1000 * HOUR_MS + 120_000;
const hour = (back: number, posts: number, words: Record<string, number> = {}): Window => ({
  start_ms: (1000 - back) * HOUR_MS, posts, authors: Math.ceil(posts / 2), hashtag_matches: 0, languages: {}, hashtags: {}, words, categories: {},
  temperature_c: 1, precipitation_mm: 0, wind_speed_kmh: 2, weather_code: 0, alerts: null, quakes: null,
});

test("a series starts at the first row and fills the gaps with no posts", () => {
  const points = series([hour(3, 5), hour(0, 2)], HOUR_MS, 24, NOW);
  assert.deepEqual(points.map((p) => p.posts), [5, 0, 0, 2]);
  assert.deepEqual(series([], HOUR_MS, 24, NOW), []);
});

test("indexes compare complete hours only", () => {
  const found = indexes([hour(4, 10), hour(3, 10), hour(2, 10), hour(1, 20), hour(0, 1)], 24, NOW);
  assert.equal(found.activity, 200);
  assert.equal(found.trend, 100);
  assert.equal(found.posts, 51);
  assert.equal(indexes([hour(2, 10), hour(1, 20)], 24, NOW).activity, null);
  assert.equal(indexes([], 24, NOW).activity, null);
});

test("terms are added over the range and ordered", () => {
  const rows = [hour(30, 1, { old: 9 }), hour(1, 1, { snow: 3, rain: 4 }), hour(0, 1, { snow: 3 })];
  assert.deepEqual(topTerms(rows, (r) => r.words, 24, NOW), [["snow", 6], ["rain", 4]]);
});

test("hours with weather only, before the first post, have no post figure", () => {
  const weather = { ...hour(2, 0), posts: null, authors: null };
  assert.deepEqual(series([weather, hour(1, 4)], HOUR_MS, 24, NOW).map((p) => p.posts), [null, 4, 0]);
});

test("long ranges are named in days and their points carry the date", () => {
  assert.deepEqual([6, 48, 72, 168].map(rangeName), ["6 h", "48 h", "72 h", "7 d"]);
  assert.equal(rangeStart(1, NOW), 1000 * HOUR_MS);
  assert.equal(rangeStart(24, NOW), 977 * HOUR_MS);
  assert.equal(tickLabel(1000 * HOUR_MS, 24), "16:00");
  assert.equal(tickLabel(1000 * HOUR_MS, 48), "02-11 16:00");
});
