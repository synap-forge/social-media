/** The shapes served by the dashboard server (`/api/openapi.json`). */
export type Terms = Record<string, number>;

export interface CityDot {
  id: string; name: string; country: string; latitude: number; longitude: number;
  posts: number;
  temperature_c: number | null; weather_code: number | null;
}

export interface Window {
  start_ms: number;
  posts: number | null; authors: number | null; hashtag_matches: number | null;
  languages: Terms; hashtags: Terms; words: Terms; categories: Terms;
  temperature_c: number | null; precipitation_mm: number | null; wind_speed_kmh: number | null;
  weather_code: number | null; alerts: number | null; quakes: number | null;
}

export interface City {
  name: string; country: string;
  weather: {
    observed_at_ms: number; temperature_c: number | null; apparent_temperature_c: number | null;
    precipitation_mm: number | null; weather_code: number | null; wind_speed_kmh: number | null; wind_gust_kmh: number | null;
  } | null;
  alerts: { event: string; severity: string | null; effective_ms: number | null; expires_ms: number | null }[];
  hours: Window[];
  minutes: Window[];
}

export interface Envelope<T> { stale: boolean; data: T }

export interface Post { time_ms: number; matched_by: string; text: string; languages: string[]; category: string | null }

export interface CategoryCount { category: string; posts: number }
export interface CategoryPost { time_ms: number; text: string; languages: string[]; cities: string[] }
export interface CategoryPage { total: number; posts: CategoryPost[] }
export interface SearchResult { searched: number; posts: CategoryPost[] }
