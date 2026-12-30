"use client";
import { useEffect, useRef, useState } from "react";
import { rangeStart } from "../lib/derive";
import type { CategoryPage, CategoryPost, Envelope } from "../lib/types";

/**
 * The posts of one category over all cities, in their own window. Read when it opens and a page at a time after that,
 * so the list does not move while it is being read.
 */
export default function CategoryPosts({ category, hours, onClose }: { category: string; hours: number; onClose: () => void }) {
  // Fixed when the window opens, so its pages cover the same hours.
  const [from] = useState(() => rangeStart(hours, Date.now()));
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  const [pages, setPages] = useState(1);
  const [posts, setPosts] = useState<CategoryPost[]>([]);
  const [total, setTotal] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [search, setSearch] = useState("");
  useEffect(() => {
    const stop = new AbortController();
    (async () => {
      try {
        const response = await fetch(`/api/categories/${encodeURIComponent(category)}/posts/${pages - 1}?from=${from}`, { cache: "no-store", signal: stop.signal });
        if (!response.ok) throw new Error(`server answered ${response.status}`);
        const { data } = (await response.json()) as Envelope<CategoryPage>;
        setTotal(data.total);
        // Posts that arrived meanwhile push older ones onto this page again, so those are dropped.
        setPosts((shown) => {
          const seen = new Set(shown.map((p) => `${p.time_ms} ${p.text}`));
          return [...shown, ...data.posts.filter((p) => !seen.has(`${p.time_ms} ${p.text}`))];
        });
        setError(null);
      } catch (e) {
        if (!stop.signal.aborted) setError((e as Error).message);
      }
    })();
    return () => stop.abort();
  }, [category, from, pages]);
  const wanted = search.trim().toLowerCase();
  const found = posts.filter((p) => `${p.text} ${p.cities.join(" ")}`.toLowerCase().includes(wanted));
  return (
    <dialog ref={dialog} className="window" aria-label={`Posts about ${category}`} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      <div>
        <header>
          <h3>Posts about {category}</h3>
          <button onClick={() => dialog.current?.close()} aria-label="Close posts">✕</button>
        </header>
        <p className="empty note">All cities, {hours === 1 ? "this hour" : `last ${hours} hours`}, without names or links. Topics are given automatically and are not always right. <a href="/privacy#contact">Report or remove a post</a></p>
        {total !== null && <p className="empty note">Showing {Math.min(posts.length, total)} of {total}, newest first.</p>}
        <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search the posts shown, or a city…" aria-label="Search the posts" />
        {error && <p className="warn">Posts are not available: {error}</p>}
        {total === null && !error && <p className="empty">Loading…</p>}
        {total !== null && !found.length && <p className="empty">{wanted ? "No post matches." : "No posts to list."}</p>}
        <ul className="posts">
          {found.map((p) => (
            <li key={`${p.time_ms}-${p.text}`}>
              <small>{new Date(p.time_ms).toISOString().slice(5, 16).replace("T", " ")} · {p.cities.join(", ")}{p.languages.length ? ` · ${p.languages.join(", ")}` : ""}</small>
              <p dir="auto" lang={p.languages[0]}>{p.text}</p>
            </li>
          ))}
          {total !== null && posts.length < total && !wanted && <li><button onClick={() => setPages((n) => n + 1)}>Show older posts</button></li>}
        </ul>
      </div>
    </dialog>
  );
}
