# Assumptions to verify

From the VERIFY markers in [`../workspace.dsl`](../workspace.dsl). Mark each item only after a spike proves it, and link the evidence.

- [ ] 1. Fluss uses ZooKeeper for cluster metadata.
- [ ] 2. The Live API can subscribe to Fluss table changes.
- [ ] 3. Flink SQL Gateway (HiveServer2 endpoint) can query Fluss tables for Superset.
- [x] 4. Environment Canada alerts can be consumed through AMQP (otherwise poll the alerts API). Proven 2026-12-20: anonymous public broker, notifications point to public CAP files fetched over HTTPS; see [spikes/ec-alerts.md](spikes/ec-alerts.md). Numbered 5 in `workspace.dsl`.
- [x] 5. Open-Meteo free API terms allow this use (non-commercial, attribution required). Settled 2026-12-20: allowed while the demo has no ads or subscription; about 83 places every 15 minutes fit the free daily limit; values are model data, not measurements: [spikes/open-meteo.md](spikes/open-meteo.md). (Numbered 6 in `workspace.dsl`.)
- [x] 6. fluss-rs covers log append, primary-key upsert, reconnect and burst behavior and matches the pinned Fluss server. Fallback: Java client. Proven 2026-12-18 with `fluss-rs` 1.0.0 against Fluss `1.1-jdk25.2` on K3s: [spikes/fluss-rs.md](spikes/fluss-rs.md). (Numbered 7 in `workspace.dsl`; this file is renumbered in task #348.)
- [ ] 7. Watchlist, keyword lists and table schemas are shared as data files and Fluss DDL.
