import { test } from "node:test";
import assert from "node:assert/strict";
import worker from "./worker.js";

const env = { API_ORIGIN: "https://server.example", ASSETS: { fetch: async () => new Response("page") } };
const ask = (path, init, using = env) => worker.fetch(new Request(`https://dash.example${path}`, init), using);

function upstream(t, answer) {
  const seen = [];
  t.mock.method(globalThis, "fetch", async (url, init) => {
    seen.push({ url: String(url), init });
    return answer();
  });
  return seen;
}

test("passes a read on, without other queries or the visitor's headers", async (t) => {
  const seen = upstream(t, () => Response.json([], { headers: { "set-cookie": "a=b", etag: '"1"' } }));
  const response = await ask("/api/world?x=1", { headers: { cookie: "secret", authorization: "secret" } });
  assert.equal(response.status, 200);
  assert.equal(seen[0].url, "https://server.example/api/world");
  assert.deepEqual(seen[0].init.headers, { accept: "application/json" });
  assert.equal(response.headers.get("etag"), '"1"');
  assert.equal(response.headers.get("set-cookie"), null);
});

test("cannot be pointed at another host", async (t) => {
  const seen = upstream(t, () => Response.json([]));
  await ask("/api//other.example/x");
  assert.equal(new URL(seen[0].url).host, "server.example");
});

test("refuses writes, reports a missing or unreachable server", async (t) => {
  upstream(t, () => {
    throw new Error("down");
  });
  assert.equal((await ask("/api/world", { method: "POST" })).status, 405);
  assert.equal((await ask("/api/world", {}, { ...env, API_ORIGIN: "" })).status, 503);
  assert.equal((await ask("/api/world")).status, 502);
});

test("everything else is a static file", async () => {
  assert.equal(await (await ask("/")).text(), "page");
});

test("keeps the path of the server's address", async (t) => {
  const seen = upstream(t, () => Response.json([]));
  for (const origin of ["https://api.example/dashboard", "https://api.example/dashboard/"]) {
    await ask("/api/world", {}, { ...env, API_ORIGIN: origin });
  }
  assert.deepEqual([...new Set(seen.map((s) => s.url))], ["https://api.example/dashboard/api/world"]);
});

test("sets how long an answer is kept, whatever Cloudflare made of the server's header", async (t) => {
  let status = 200;
  upstream(t, () => Response.json([], { status, headers: { "cache-control": "public, max-age=14400" } }));
  assert.equal((await ask("/api/world")).headers.get("cache-control"), "public, max-age=5");
  status = 404;
  assert.equal((await ask("/api/world")).headers.get("cache-control"), "no-store");
});

test("passes the time window on, in one order", async (t) => {
  const seen = upstream(t, () => Response.json([]));
  await ask("/api/cities/1?to=200&x=1&from=100");
  assert.equal(seen[0].url, "https://server.example/api/cities/1?from=100&to=200");
});

test("passes a search on as a POST, without the visitor's headers, and limits each visitor", async (t) => {
  const seen = upstream(t, () => Response.json({ data: {} }));
  const keys = [];
  let allowed = true;
  const limited = { ...env, SEARCH_LIMIT: { limit: async ({ key }) => (keys.push(key), { success: allowed }) } };
  const send = (body) => ask("/api/search", { method: "POST", body, headers: { cookie: "secret", "cf-connecting-ip": "192.0.2.1" } }, limited);
  const response = await send('{"q":"snow"}');
  assert.equal(response.status, 200);
  assert.equal(response.headers.get("cache-control"), "no-store");
  assert.equal(seen[0].url, "https://server.example/api/search");
  assert.equal(seen[0].init.body, '{"q":"snow"}');
  assert.deepEqual(seen[0].init.headers, { accept: "application/json", "content-type": "application/json" });
  assert.deepEqual(keys, ["192.0.2.1"]);
  assert.equal((await send("x".repeat(3000))).status, 400);
  allowed = false;
  assert.equal((await send('{"q":"snow"}')).status, 429);
  assert.equal((await ask("/api/search")).status, 405);
  assert.equal(seen.length, 1);
});
