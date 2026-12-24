# Spike: reading the result tables from Rust (assumptions 2 and 9)

Task: Tasklane #361. Date: 2026-12-24. Result: **go**, using a whole-table scan plus the change log, not point lookups.

## What was tested

- Client: `fluss-rs` 1.0.0, built for `linux/arm64` (musl). Program: [`fluss-read-spike/`](fluss-read-spike/). Read-only.
- Server: Fluss `1.1-jdk25.2` on K3s, database `social`, tables written by the Flink jobs and the collectors. Run from a temporary pod in `social-media`.

## Results

| Check | Result |
|---|---|
| Change log of `gap_scores` from the start | 18,718 records (`+I`, `-U`, `+U`) to 2,266 rows in 0.22 s; about 5 MB resident memory |
| Bounded scan of each bucket (`limit`), current rows | `gap_scores` 2,266 in 0.33 s, `chatter_scores` 27,945 in 0.92 s, `quakes_latest` 34, `alerts_latest` 45, `watchlist` 115 |
| Following the change log for an hour | The 01:25 UTC scoring run arrived as 4,635 records (2,266 rows rewritten, 103 new), giving 2,369 rows; memory stayed about 5 MB |
| Scan and change log agree | Same row count for `gap_scores` (2,266) |
| Prefix lookup by `place_id` | **Not possible:** the bucket key is the whole primary key |
| Point lookups | **Wrong in 1.0.0:** 470 of 1,000 found (see below) |
| Point lookup time | About 155 ms one at a time (the client waits up to 100 ms to batch); 1,000 concurrent in 0.55 s |

## Client bug: bucket hash (#376)

For the bytes left over after 4-byte blocks, Java hashes each byte as signed; `fluss-rs` hashes it as unsigned. Keys with a byte of 0x80 or higher there (timestamps, non-ASCII text) are looked up in the wrong bucket. With the cast changed to `*byte as i8 as i32 as u32` in a scratch copy, 1,000 of 1,000 lookups found their row.

The collectors write only ASCII string keys, so their data is not affected.

## Chosen read pattern for the dashboard server (#362)

1. Note the latest change-log offset of each bucket.
2. Load the current rows with the bounded per-bucket scan.
3. Follow the change log from the noted offsets; applying a change twice is harmless.

Each hourly run rewrites every row in its window, so the change log grows much faster than the table. That is another reason to start from the scan.

This needs no point lookup, so #376 does not block it, and it does not depend on the change log's retention: rows written once (the watchlist) are still in the scan.

A restart rebuilds the view in a few seconds at today's size.

## Not covered

- A tablet server restart while following.
- Scan behaviour with far more rows per bucket.
