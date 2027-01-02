import type { Metadata } from "next";
import Link from "next/link";
import { CONTACT_EMAIL } from "../../lib/contact";

export const metadata: Metadata = { title: "Privacy and contact · City voices" };

export default function Privacy() {
  return (
    <article className="page">
      <p><Link href="/">← Back to the map</Link></p>
      <h1>Privacy and contact</h1>
      <p>City voices is a non-commercial demo. It shows what people say about cities in public Bluesky posts, next to the weather. It is not run or endorsed by Bluesky.</p>

      <h2>What we collect</h2>
      <p>We read the public stream of new Bluesky posts. For each post we keep its text, its hashtags, the languages set on it and its time. We do not keep the author&apos;s handle, account identifier, name or profile, or a link or identifier of the post.</p>
      <p>So that a deletion can be followed, we keep a scrambled fingerprint of the author and of the post, made with a secret key. A fingerprint is still personal data. The text of a post is kept as written, so it can itself contain names, handles or links.</p>
      <p>We use automatic rules to decide which posts are about a city. The rules make mistakes.</p>
      <p>A model we run ourselves gives each of those posts a topic, such as sport or transport. It reads the text only, and it is often wrong.</p>

      <h2>What we show</h2>
      <ul>
        <li>Counts of posts and authors per city, and the languages used.</li>
        <li>Words and hashtags that several authors used.</li>
        <li>How many posts were about each topic.</li>
        <li>Search: the posts closest in meaning to what you type, from the last 24 hours, without author or link. A model we run ourselves turns each post into numbers so that it can be found.</li>
        <li>Recent posts about a city or a topic, from the last 24 hours, without author or link. We mask handles, links and email addresses and leave out posts with blocked terms. A post can carry its topic. The filter is automatic and can miss things.</li>
      </ul>

      <h2>How long we keep it, and where</h2>
      <p>Post text, fingerprints, topics and the city figures are kept for 7 days on our server, hosted on Oracle Cloud. The website is delivered by Cloudflare. We do not sell or share the data.</p>

      <h2>Deleted posts and accounts</h2>
      <p>When you delete a post or your account on Bluesky, we remove the stored posts automatically. Figures already counted are not recalculated. If our system misses a deletion, for example during an outage, the post still expires after 7 days, or ask us to remove it.</p>

      <h2>Visitors of this site</h2>
      <p>We set no cookies and run no analytics. To deliver the pages and limit abuse, Cloudflare and our hosting handle your IP address. Your browser remembers that you have seen the introduction, so that it opens only once; this is not sent to us.</p>
      <p>What you type in the search box is sent to our server to answer you, through Cloudflare. We do not store or log it.</p>

      <h2 id="contact">Report a post, or ask us to remove it</h2>
      {CONTACT_EMAIL ? (
        <p>Write to <a href={`mailto:${CONTACT_EMAIL}`}>{CONTACT_EMAIL}</a>. Quote the post, and tell us the city and the time shown. You can use the same address to report illegal or abusive content, to ask what we hold, or to object to our using your posts.</p>
      ) : (
        <p>The contact address is not published yet.</p>
      )}

      <h2>Sources</h2>
      <ul>
        <li>Posts: the public Bluesky stream (Jetstream).</li>
        <li><a href="https://open-meteo.com/">Weather data by Open-Meteo.com</a>, CC BY 4.0; we show selected values.</li>
        <li>Alerts: Contains information licenced under the Data Server End-use Licence of Environment and Climate Change Canada. This is not an official alert source; follow Environment Canada for warnings.</li>
        <li>Earthquakes: U.S. Geological Survey.</li>
        <li>Place data from <a href="https://www.geonames.org">GeoNames</a> (CC BY 4.0).</li>
        <li>Map outlines: Natural Earth.</li>
      </ul>
    </article>
  );
}
