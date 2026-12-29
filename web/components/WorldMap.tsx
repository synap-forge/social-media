"use client";
import * as echarts from "echarts";
import { feature } from "topojson-client";
import type { Topology, GeometryCollection } from "topojson-specification";
import countries from "world-atlas/countries-110m.json";
import { useMemo, useRef, useState } from "react";
import Chart from "./Chart";
import type { CityDot } from "../lib/types";
import type { Theme } from "../lib/theme";

const topology = countries as unknown as Topology<{ countries: GeometryCollection }>;
const world = feature(topology, topology.objects.countries);
// A country cut by the 180th meridian would be drawn as a line across the map, so its longitudes are carried on.
const unwrap = (ring: number[][]) => {
  let shift = 0;
  return ring.map(([x, y], i) => {
    const step = i ? x! - ring[i - 1]![0]! : 0;
    shift += step > 180 ? -360 : step < -180 ? 360 : 0;
    return [x! + shift, y!];
  });
};
for (const { geometry } of world.features) {
  if (geometry.type === "Polygon") geometry.coordinates = geometry.coordinates.map(unwrap);
  if (geometry.type === "MultiPolygon") geometry.coordinates = geometry.coordinates.map((p) => p.map(unwrap));
}
// Antarctica circles the pole and has no city.
echarts.registerMap("world", { ...world, features: world.features.filter((f) => f.id !== "010") } as any);

export type Metric = "posts_this_hour" | "posts_24h" | "temperature_c";
export const METRICS: Record<Metric, string> = { posts_this_hour: "Posts this hour", posts_24h: "Posts in 24 hours", temperature_c: "Temperature" };

export default function WorldMap({ cities, metric, theme, selected, onSelect }: {
  cities: CityDot[]; metric: Metric; theme: Theme; selected: string | null; onSelect: (id: string) => void;
}) {
  const [zoomed, setZoomed] = useState(0);
  const chart = useRef<echarts.ECharts | null>(null);
  // Zooms about the middle of the map, within the same limits as the wheel and pinching.
  const zoom = (factor: number) => {
    const c = chart.current;
    c?.dispatchAction({ type: "geoRoam", componentType: "geo", zoom: factor, originX: c.getWidth() / 2, originY: c.getHeight() / 2 });
  };
  const option = useMemo(() => {
    const temperature = metric === "temperature_c";
    const value = (c: CityDot) => c[metric];
    const max = Math.max(1, ...cities.map((c) => value(c) ?? 0));
    return {
      tooltip: {
        renderMode: "richText", backgroundColor: theme.surface, borderColor: theme.border, textStyle: { color: theme.text },
        formatter: (p: any) => {
          const c: CityDot = p.data?.city;
          return c ? `${c.name}, ${c.country}\n${c.posts_this_hour} posts this hour, ${c.posts_24h} in 24 h\n${c.temperature_c ?? "–"} °C` : "";
        },
      },
      visualMap: {
        type: "continuous", dimension: 2, left: 8, bottom: 8, calculable: true, textStyle: { color: theme.muted },
        min: temperature ? -30 : 0, max: temperature ? 40 : max,
        inRange: { color: temperature ? theme.diverging : theme.sequential },
      },
      // Re-made only by the reset button, so a data update does not move the reader's view.
      geo: { id: `world-${zoomed}`, map: "world", roam: true, scaleLimit: { min: 1, max: 30 }, itemStyle: { areaColor: theme.land, borderColor: theme.border }, emphasis: { disabled: true }, silent: true },
      series: [{
        type: "scatter", coordinateSystem: "geo",
        symbolSize: (v: number[]) => (temperature ? 10 : 8 + 22 * Math.sqrt(Math.max(0, v[2]!) / max)),
        itemStyle: { borderColor: theme.surface, borderWidth: 1 },
        emphasis: { scale: 1.4, label: { show: true, formatter: (p: any) => p.data.city.name, position: "top", color: theme.text } },
        data: cities.filter((c) => value(c) !== null).map((c) => ({
          city: c, value: [c.longitude, c.latitude, value(c)],
          ...(c.id === selected ? { itemStyle: { borderColor: theme.text, borderWidth: 3 }, label: { show: true, formatter: c.name, position: "top", color: theme.text } } : {}),
        })),
      }],
    };
  }, [cities, metric, theme, selected, zoomed]);
  return (
    <div className="map">
      <Chart handle={chart} option={option} height="100%" label={`World map of ${METRICS[metric].toLowerCase()} by city`} onClick={(p) => p.data?.city && onSelect(p.data.city.id)} />
      <div className="zoom" role="group" aria-label="Zoom">
        <button onClick={() => zoom(1.6)} aria-label="Zoom in" title="Zoom in">+</button>
        <button onClick={() => zoom(1 / 1.6)} aria-label="Zoom out" title="Zoom out">−</button>
      </div>
      <button className="reset" onClick={() => setZoomed((n) => n + 1)}>Reset view</button>
    </div>
  );
}
