"use client";
import { useEffect, useRef } from "react";

const SEEN = "about-seen";

/** Storage can be blocked. Then the window opens on every visit, which is better than breaking the page. */
export const aboutSeen = () => { try { return localStorage.getItem(SEEN) !== null; } catch { return false; } };
const remember = () => { try { localStorage.setItem(SEEN, "1"); } catch {} };

/** How the site works, in plain words. Opens on a first visit and from the header. */
export default function About({ onClose }: { onClose: () => void }) {
  const dialog = useRef<HTMLDialogElement>(null);
  useEffect(() => dialog.current?.showModal(), []);
  return (
    <dialog ref={dialog} className="window about" aria-labelledby="about-title" onClose={() => { remember(); onClose(); }} onClick={(e) => e.target === e.currentTarget && e.currentTarget.close()}>
      <div>
        <header>
          <h2 id="about-title">How City voices works</h2>
          <button onClick={() => dialog.current?.close()} aria-label="Close">✕</button>
        </header>
        <div className="body">
          <p>See what people are saying about cities around the world in public Bluesky posts, as they write them.</p>
          <ol>
            <li><b>Collect.</b> Small Rust programs read the public stream of new Bluesky posts, as well as the weather.</li>
            <li><b>Store.</b> Posts go into Apache Fluss, a database made for data that keeps arriving.</li>
            <li><b>Process.</b> Apache Flink works on each post as it arrives: it finds which city the post is about, and counts posts and words.</li>
            <li><b>Understand.</b> AI models that we run ourselves give each city post a topic, and turn it into numbers that capture its meaning.</li>
            <li><b>Show.</b> A Rust server keeps the figures up to date, and this page draws them on the map.</li>
          </ol>
          <h3>Try it</h3>
          <ul>
            <li>Click a city on the map to see its posts and weather.</li>
            <li>Click a popular topic to read what was said about it.</li>
            <li>Search by meaning over the last 24 hours, in many languages. It finds similar posts; it does not answer questions.</li>
          </ul>
          <p className="note">Posts are shown without author or link, and are kept for 7 days. The rules and AI models make mistakes. <a href="/privacy">Privacy and contact</a></p>
        </div>
        <button className="go" onClick={() => dialog.current?.close()}>Show me the map</button>
      </div>
    </dialog>
  );
}
