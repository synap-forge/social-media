"use client";
import { useEffect, useState } from "react";
import type { Envelope } from "./types";

const EVERY_MS = 5000;

export interface Live<T> { data: T | null; stale: boolean; error: string | null; at: number }

/** Asks again every few seconds while the page is visible; the last answer stays on screen when one fails. */
export function useLive<T>(path: string | null): Live<T> {
  const [state, setState] = useState<Live<T> & { path: string | null }>({ path, data: null, stale: false, error: null, at: 0 });
  // Another time window of the same thing keeps what is on screen until the new answer is there.
  const same = (other: string | null) => other?.split("?")[0] === path?.split("?")[0];
  useEffect(() => {
    if (!path) return;
    let done = false;
    let timer: ReturnType<typeof setTimeout>;
    const ask = async () => {
      if (!document.hidden) {
        try {
          // The browser keeps no copy of its own: every few seconds it asks again, and means it.
          const response = await fetch(path, { cache: "no-store", signal: AbortSignal.timeout(10_000) });
          if (!response.ok) throw new Error(`server answered ${response.status}`);
          const body = (await response.json()) as Envelope<T>;
          if (!done) setState({ path, data: body.data, stale: body.stale, error: null, at: Date.now() });
        } catch (e) {
          if (!done) setState((s) => ({ ...s, path, data: same(s.path) ? s.data : null, error: (e as Error).message }));
        }
      }
      if (!done) timer = setTimeout(ask, EVERY_MS);
    };
    void ask();
    return () => { done = true; clearTimeout(timer); };
  }, [path]);
  // An answer for another path is never shown as this one's.
  return same(state.path) ? state : { data: null, stale: false, error: null, at: 0 };
}
