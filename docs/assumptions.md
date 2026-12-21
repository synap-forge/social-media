# Assumptions to verify

The ten assumptions in the header of [`../workspace.dsl`](../workspace.dsl), with the same numbers. Tick an item only after a spike or a measurement proves it, and link the evidence. Last checked 2026-12-21.

- [x] 1. Fluss uses ZooKeeper for cluster metadata. The coordinator on K3s is configured with `zookeeper.address: zk-zookeeper.fluss.svc.cluster.local:2181` and `zookeeper.path.root: /fluss`, and a ZooKeeper StatefulSet runs next to it (checked 2026-12-21).
- [ ] 2. The Flink Query Service can submit bounded batch jobs to a Flink session cluster over REST and read Fluss result tables. **Partly known:** Flink SQL batch reads of the log tables work (every live test of the collectors read its rows back this way). Batch reads of primary-key tables fail once a snapshot exists (platform task #349, tracked here as #353). The service itself is not built or run yet (#359).
- [ ] 3. Every query is a Flink batch job: expect seconds. Measure under concurrent visitors (#360). A simple count over a small log table takes a few seconds through the SQL gateway; there are no measurements for the real queries yet.
- [ ] 4. Public safety: only the Next.js app is public; the Query Service is internal with one bearer token; route handlers own the SQL. A design rule, proven when the dashboard server side (#362) and the deployment (#367) exist and are tested from outside.
- [x] 5. Environment Canada alerts can be consumed through AMQP. Proven 2026-12-20: anonymous public broker; notifications point to public CAP files fetched over HTTPS; HTTP directory listing as the catch-up path. [spikes/ec-alerts.md](spikes/ec-alerts.md). Running in the soak since 2026-12-21 (#352).
- [x] 6. Open-Meteo free API terms allow this use (non-commercial, attribution required). Settled 2026-12-20: allowed while the demo has no ads or subscription; 115 places every 1,500 s is 6,670 calls a day against the free limit of 10,000: [spikes/open-meteo.md](spikes/open-meteo.md).
- [x] 7. `fluss-rs` covers what the collectors need and matches the pinned Fluss server. The model text now says 1.0.0. Proven 2026-12-18 with `fluss-rs` 1.0.0 against Fluss `1.1-jdk25.2` on K3s: [spikes/fluss-rs.md](spikes/fluss-rs.md); all four collectors and the watchlist loader have since used it live.
- [ ] 8. Watchlist, keyword lists and table schemas are shared as data files and Fluss DDL. **Collector side done:** `data/` and `schemas/fluss/` are read by the collectors, and `watchlist-loader` (#350) writes the places into the Fluss `watchlist` table. **Flink side not proven:** the enricher has to read that table (#354), which depends on #349.
- [ ] 9. Gate for the query path: if batch queries are too slow for concurrent visitors, add a serving store (needs the owner's approval). Decided by #360.
- [ ] 10. History is tiered to Apache Paimon. Needs the Paimon version of the pinned Fluss release and a storage that works (#366, depends on #349).

Not in the model's list, but recorded: the USGS earthquake feed ([spikes/usgs.md](spikes/usgs.md)). The terms page could not be read by an automated client; the owner reads it before the demo goes public (#364).
