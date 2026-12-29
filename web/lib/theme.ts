"use client";
import { useEffect, useState } from "react";

const light = {
  surface: "#ffffff", text: "#191919", muted: "#666666", grid: "#e6e6e6", land: "#eceef0", border: "#c9cdd2",
  posts: "#257de0", authors: "#f47230", weather: "#00b894",
  sequential: ["#b7d5f6", "#257de0", "#0b3f7a"], diverging: ["#257de0", "#b4b4b4", "#ec4647"],
};
const dark: typeof light = {
  surface: "#191919", text: "#efefef", muted: "#9c9c9c", grid: "#2e2e2e", land: "#262a2e", border: "#3d434a",
  posts: "#338ced", authors: "#e76624", weather: "#00a888",
  sequential: ["#1c4573", "#338ced", "#b7d5f6"], diverging: ["#338ced", "#707070", "#eb6263"],
};
export type Theme = typeof light;

export function useTheme(): Theme {
  const [isDark, setDark] = useState(false);
  useEffect(() => {
    const query = window.matchMedia("(prefers-color-scheme: dark)");
    const update = () => setDark(query.matches);
    update();
    query.addEventListener("change", update);
    return () => query.removeEventListener("change", update);
  }, []);
  return isDark ? dark : light;
}
