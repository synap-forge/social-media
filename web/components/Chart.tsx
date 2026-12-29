"use client";
import * as echarts from "echarts";
import { useEffect, useRef } from "react";

interface Props {
  option: echarts.EChartsCoreOption; height: number | string; label: string; onClick?: (params: any) => void;
  /** Filled with the chart itself, for controls outside it. */
  handle?: { current: echarts.ECharts | null };
}

/** An ECharts chart that keeps the reader's zoom and legend choice across data updates. */
export default function Chart({ option, height, label, onClick, handle }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const chart = useRef<echarts.ECharts | null>(null);
  const click = useRef(onClick);
  click.current = onClick;
  useEffect(() => {
    const c = echarts.init(box.current!);
    chart.current = c;
    if (handle) handle.current = c;
    c.on("click", (p) => click.current?.(p));
    const observer = new ResizeObserver(() => c.resize());
    observer.observe(box.current!);
    return () => { observer.disconnect(); c.dispose(); chart.current = null; if (handle) handle.current = null; };
  }, []);
  // Tooltips are drawn on the canvas, so a hashtag or word can never be read as HTML.
  useEffect(() => { chart.current?.setOption(option, { replaceMerge: ["geo"] }); }, [option]);
  return <div ref={box} style={{ height, width: "100%" }} role="img" aria-label={label} />;
}
