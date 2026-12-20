# Spike: fluss-rs against our Fluss server (assumption: `fluss-rs` covers what the collectors need)

Task: Tasklane #330. Date: 2026-12-18. Result: **go**. The Rust client works against the Fluss we run.

## What was tested

- Client: `fluss-rs` **1.0.0** from crates.io (the model text still says 0.1.0). Built on `linux/arm64` (Debian bookworm, Rust stable) from [`fluss-rs-spike/`](fluss-rs-spike/).
- Server: Fluss `1.1-jdk25.2` on K3s (coordinator and 3 tablet servers, replication 3), reached as `coordinator-server-hs.fluss.svc.cluster.local:9124` from a temporary pod in the `fluss` namespace.
- Tables: database `spike`, log table `events` (id, ts, topic) and primary-key table `latest` (id, msg). All removed afterwards.

## Results

| Check | Result |
|---|---|
| Connect, create database and tables | 10 ms to connect, tables ready in about 120 ms |
| Log append, 10 rows | Written; log scan returned 10 rows from 3 buckets |
| Primary-key upsert, 10 keys written twice | One row per key; lookup returned the second value for 10 of 10 keys |
| Read back with a different client (Flink SQL through the gateway) | 10 log rows; 10 keys with the second value |
| Burst: 50,000 appends, then 500,000 | Flushed and acknowledged in about 0.5 s each (about 100k and 1M rows/s, in-cluster, 3 buckets) |
| Server count after the bursts | 550,000 rows, exactly 50,000 + 500,000 (the second run reused ids 0 to 49,999, so distinct ids are 500,000) |
| Tablet server restart while writing (`tablet-server-1` deleted during a 90 s write loop) | No error returned to the client. Writes stalled for about 13 s, then continued. 3,320 rows acknowledged; the server holds 3,320 rows and 3,320 distinct ids: **no loss, no duplicates** |

## From the Mac

Not possible against the K3s Fluss:

1. `kubectl port-forward` to the coordinator is refused ("connection refused" to `localhost:9124` inside the pod): Fluss listens only on the pod IP, not on loopback.
2. Even if it were forwarded, the tablet servers advertise `tablet-server-N.tablet-server-hs.fluss.svc.cluster.local:9124`, names that only resolve in the cluster. (Read from the live config; not reached by the test because the first point fails earlier.)

So collectors run in the cluster, or against a Fluss started locally (the model's Docker Compose development setup).

## Not covered

- Not tested: a coordinator restart; scans with a resumed offset after a client restart; partitioned tables; very large rows.
- Not tested: a Fluss started locally in Docker Compose. The server image `ghcr.io/synap-forge/fluss` is private, so a local start needs a registry login by the owner. This belongs to the development stack task (#347).
- The writer stalls for about 13 s during a tablet server restart. The writer crate needs its bounded buffer to absorb that (the model already asks for one): at 1,000 posts per second that is about 13,000 rows held, or dropped and counted.

## Decision

Use `fluss-rs` in the `fluss-writer` crate. Pin it to `1.0.0`. The Java client fallback is not needed.
