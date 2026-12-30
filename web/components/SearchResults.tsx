"use client";
import { useEffect, useRef, useState } from "react";
import type { Envelope, SearchResult } from "../lib/types";

/** The posts closest in meaning to what was typed, in their own window. Asked once: the list does not move. */
export default function SearchResults({ query, onClose }: { query: string; onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  const [result, setResult] = useState<SearchResult | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    const stop = new AbortController();
    (async () => {
      try {
        const response = await fetch("/api/search", {
          method: "POST",
          headers: { "content-type": "application/json" },
          body: JSON.stringify({ q: query }),
          signal: stop.signal,
        });
        if (response.status === 429) throw new Error("too many searches, try again in a minute");
        if (!response.ok) throw new Error(`server answered ${response.status}`);
        setResult(((await response.json()) as Envelope<SearchResult>).data);
      } catch (e) {
        if (!stop.signal.aborted) setError((e as Error).message);
      }
    })();
    return () => stop.abort();
  }, [query]);
  return (
    <dialog ref={dialog} className="window" aria-label={`Posts like ${query}`} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      <div>
        <header>
          <h3>Posts like “{query}”</h3>
          <button onClick={() => dialog.current?.close()} aria-label="Close search">✕</button>
        </header>
        <p className="empty note">Closest matches by meaning over all cities, last 24 hours, without names or links. Some may not be about what you asked. <a href="/privacy#contact">Report or remove a post</a></p>
        {result && <p className="empty note">{result.posts.length} closest of {result.searched} posts, closest first.</p>}
        {error && <p className="warn">Search is not available: {error}</p>}
        {!result && !error && <p className="empty">Searching…</p>}
        {result && !result.posts.length && <p className="empty">No posts to search yet.</p>}
        <ul className="posts">
          {result?.posts.map((p) => (
            <li key={`${p.time_ms}-${p.text}`}>
              <small>{new Date(p.time_ms).toISOString().slice(5, 16).replace("T", " ")} · {p.cities.join(", ")}{p.languages.length ? ` · ${p.languages.join(", ")}` : ""}</small>
              <p dir="auto" lang={p.languages[0]}>{p.text}</p>
            </li>
          ))}
        </ul>
      </div>
    </dialog>
  );
}
