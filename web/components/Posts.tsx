"use client";
import { useEffect, useRef, useState } from "react";
import { useLive } from "../lib/api";
import type { Post } from "../lib/types";

/**
 * The newest posts about a city, in their own window over the dashboard; asked for only while it is open. The server
 * sends no author or link, and React writes the text as text.
 */
export default function Posts({ id, name, hours, since, counted, onClose }: {
  id: string; name: string; hours: number; since: number; counted: number; onClose: () => void;
}) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  const live = useLive<Post[]>(`/api/cities/${encodeURIComponent(id)}/posts?from=${since}`);
  const [search, setSearch] = useState("");
  const wanted = search.trim().toLowerCase();
  const recent = (live.data ?? []).filter((p) => p.time_ms >= since);
  const found = recent.filter((p) => p.text.toLowerCase().includes(wanted) || p.category?.includes(wanted));
  return (
    // Escape and a click beside the window close it too.
    <dialog ref={dialog} className="window" aria-label={`Recent posts about ${name}`} onClose={onClose} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      <div>
        <header>
          <h3>Recent posts about {name}</h3>
          <button onClick={() => dialog.current?.close()} aria-label="Close posts">✕</button>
        </header>
      <p className="empty note">Last {hours} hours, without names or links, filtered automatically. Some may not be about the city. <a href="/privacy#contact">Report or remove a post</a></p>
      {live.data && <p className="empty note">Listing {recent.length} of {Math.max(counted, recent.length)} counted posts. The newest 50 at most; blocked and deleted posts are not listed.</p>}
      <input type="search" value={search} onChange={(e) => setSearch(e.target.value)} placeholder="Search text or category…" aria-label="Search the posts" />
      {!live.data && <p className="empty">{live.error ? `Posts are not available: ${live.error}` : "Loading…"}</p>}
      {live.data && !found.length && <p className="empty">{wanted ? "No post matches." : `No posts to list in the last ${hours} hours.`}</p>}
      <ul className="posts">
        {found.map((p) => (
          <li key={`${p.time_ms}-${p.text}`}>
            <small>{new Date(p.time_ms).toISOString().slice(5, 16).replace("T", " ")}{p.languages.length ? ` · ${p.languages.join(", ")}` : ""} · matched by {p.matched_by}{p.category && <> · <span className="tag">{p.category}</span></>}</small>
            <p dir="auto" lang={p.languages[0]}>{p.text}</p>
          </li>
        ))}
      </ul>
      </div>
    </dialog>
  );
}
