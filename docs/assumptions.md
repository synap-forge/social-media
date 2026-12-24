# Assumptions to verify

The eleven assumptions in the header of [`../workspace.dsl`](../workspace.dsl), with the same numbers. Tick an item only after a spike or a measurement proves it, and link the evidence. Last checked 2026-12-23.

**Read path decision (owner, 2026-12-23):** `Browser (GPUI, WASM) --HTTPS/JSON--> Dashboard server (axum + fluss-rs) --> Fluss`. It replaces the Flink Query Service and its query cluster: every request there was a Flink batch job of about 5 to 10 seconds (measured in #359), and the page only reads small precomputed results. Items 2, 3, 4 and 9 were rewritten for it.

- [x] 1. Fluss uses ZooKeeper for cluster metadata. The coordinator on K3s is configured with `zookeeper.address: zk-zookeeper.fluss.svc.cluster.local:2181` and `zookeeper.path.root: /fluss`, and a ZooKeeper StatefulSet runs next to it (checked 2026-12-21).
- [ ] 2. The dashboard server can read the Fluss result tables with `fluss-rs` (change logs of primary-key tables, lookups). #361.
- [ ] 3. Answering from memory takes milliseconds, and Fluss load does not grow with visitors. #360.
- [ ] 4. Public safety: only the dashboard server is public, Fluss is internal, routes are fixed. A design rule, proven when the server (#362) and the deployment (#367) are tested from outside.
- [x] 5. Environment Canada alerts can be consumed through AMQP. Proven 2026-12-20: anonymous public broker; notifications point to public CAP files fetched over HTTPS; HTTP directory listing as the catch-up path. [spikes/ec-alerts.md](spikes/ec-alerts.md). Running in the soak since 2026-12-21 (#352).
- [x] 6. Open-Meteo free API terms allow this use (non-commercial, attribution required). Settled 2026-12-20: allowed while the demo has no ads or subscription; 115 places every 1,500 s is 6,670 calls a day against the free limit of 10,000: [spikes/open-meteo.md](spikes/open-meteo.md).
- [x] 7. `fluss-rs` covers what the collectors need and matches the pinned Fluss server. The model text now says 1.0.0. Proven 2026-12-18 with `fluss-rs` 1.0.0 against Fluss `1.1-jdk25.2` on K3s: [spikes/fluss-rs.md](spikes/fluss-rs.md); all four collectors and the watchlist loader have since used it live.
- [ ] 8. Watchlist, keyword lists and table schemas are shared as data files and Fluss DDL. **Collector side done:** `data/` and `schemas/fluss/` are read by the collectors, and `watchlist-loader` (#350) writes the places into the Fluss `watchlist` table. **Flink side not proven:** the enricher has to read that table (#354), which depends on #349.
- [ ] 9. The server rebuilds its view from Fluss after a restart in acceptable time and memory. #361.
- [ ] 10. History is tiered to Apache Paimon. Needs the Paimon version of the pinned Fluss release and a storage that works (#366, depends on #349).
- [ ] 11. GPUI in the browser is good enough for the page (charts, both renderers, mobile, bundle size, accessibility). #375.

Not in the model's list, but recorded: the USGS earthquake feed ([spikes/usgs.md](spikes/usgs.md)). The terms page could not be read by an automated client; the owner reads it before the demo goes public (#364).
