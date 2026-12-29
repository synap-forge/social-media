"use client";
import { useState } from "react";
import { useLive } from "../lib/api";
import type { Post } from "../lib/types";

/** The newest posts about a city. The server sends no author or link, and React writes the text as text. */
export default function Posts({ id }: { id: string }) {
  const live = useLive<Post[]>(`/api/cities/${encodeURIComponent(id)}/posts`);
  const [search, setSearch] = useState("");
  const wanted = search.trim().toLowerCase();
  const found = (live.data ?? []).filter((p) => p.text.toLowerCase().includes(wanted));
  return (
    <section className="card">
      <h3>Recent posts about this city</h3>
      <p className="empty note">Last 6 hours, without names or links, filtered automatically. Some may not be about the city.</p>
      <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search these posts…" aria-label="Search the posts" />
      {!live.data && <p className="empty">{live.error ? `Posts are not available: ${live.error}` : "Loading…"}</p>}
      {live.data && !found.length && <p className="empty">{wanted ? "No post matches." : "No posts in the last 6 hours."}</p>}
      <ul className="posts">
        {found.map((p) => (
          <li key={`${p.time_ms}-${p.text}`}>
            <small>{new Date(p.time_ms).toISOString().slice(11, 16)}{p.languages.length ? ` · ${p.languages.join(", ")}` : ""} · matched by {p.matched_by}</small>
            <p dir="auto" lang={p.languages[0]}>{p.text}</p>
          </li>
        ))}
      </ul>
    </section>
  );
}
