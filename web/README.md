# City voices web app

A world map with one dot per city, and a live dashboard for the chosen city: gauges, indexes, hourly and per-minute
charts, the words, hashtags and languages people use, and the weather. Next.js (static export), ECharts. It reads only
`/api/cities`, `/api/cities/{id}` and
`/api/cities/{id}/posts` from [`dashboard-server`](../collectors/bins/dashboard-server/), every 5 seconds,
and lists recent posts without
author or link.

```sh
npm ci
npm run dev        # http://localhost:3000, against the public API; set API_ORIGIN to use another server
npm test
npm run typecheck
npm run build      # static files in out/
```

In production a Cloudflare Worker (`cloudflare/worker.js`, `wrangler.jsonc`) serves `out/` and passes `/api/*` on to
the server.
