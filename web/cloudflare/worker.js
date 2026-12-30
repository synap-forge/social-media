// Passes /api/* to the dashboard server, so the page and the desktop app have one public address.
// Only reads and searches are passed on, and nothing about the visitor goes with them.

const CACHE_SECONDS = 5;

function failure(status, message) {
  return Response.json(
    { error: message },
    { status, headers: { "cache-control": "no-store", "x-content-type-options": "nosniff" } },
  );
}

const SEARCH_PATH = "/api/search";
const SEARCH_BYTES = 2048;

/** A search runs a model, so each visitor gets a few a minute. The address only keys the count here. */
async function search(request, env, target) {
  if (env.SEARCH_LIMIT) {
    const { success } = await env.SEARCH_LIMIT.limit({ key: request.headers.get("cf-connecting-ip") ?? "unknown" });
    if (!success) return failure(429, "too many searches, try again in a minute");
  }
  const body = await request.text();
  if (body.length > SEARCH_BYTES) return failure(400, "too long");
  let answer;
  try {
    answer = await fetch(target, {
      method: "POST",
      headers: { accept: "application/json", "content-type": "application/json" },
      body,
      redirect: "manual",
      signal: AbortSignal.timeout(8000),
    });
  } catch {
    return failure(502, "the server cannot be reached");
  }
  return new Response(answer.body, {
    status: answer.status,
    headers: { "content-type": "application/json", "cache-control": "no-store", "x-content-type-options": "nosniff" },
  });
}

export default {
  async fetch(request, env) {
    const url = new URL(request.url);
    if (!url.pathname.startsWith("/api/")) return env.ASSETS.fetch(request);
    const searching = url.pathname === SEARCH_PATH;
    const allowed = searching ? request.method === "POST" : request.method === "GET" || request.method === "HEAD";
    if (!allowed) return failure(405, "method not allowed");
    if (!env.API_ORIGIN) return failure(503, "no server configured");

    // The path and the time window only: any other query would get around the cache for nothing.
    // API_ORIGIN may carry a path (`/dashboard` behind the gateway), so it is joined, not resolved.
    const target = new URL(env.API_ORIGIN.replace(/\/+$/, "") + url.pathname);
    for (const name of ["from", "to"]) {
      const value = url.searchParams.get(name);
      if (value !== null) target.searchParams.set(name, value);
    }
    if (searching) return search(request, env, target);
    let answer;
    try {
      answer = await fetch(target, {
        method: request.method,
        headers: { accept: "application/json" },
        redirect: "manual",
        cf: { cacheEverything: true, cacheTtlByStatus: { "200-299": CACHE_SECONDS, "300-599": 0 } },
        signal: AbortSignal.timeout(8000),
      });
    } catch {
      return failure(502, "the server cannot be reached");
    }

    const headers = new Headers({ "x-content-type-options": "nosniff" });
    for (const name of ["content-type", "etag"]) {
      const value = answer.headers.get(name);
      if (value) headers.set(name, value);
    }
    // Set here and not copied: Cloudflare rewrites the server's header to the zone's browser cache time (hours).
    headers.set("cache-control", answer.ok ? `public, max-age=${CACHE_SECONDS}` : "no-store");
    return new Response(answer.body, { status: answer.status, headers });
  },
};
