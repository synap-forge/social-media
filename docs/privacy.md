# Privacy rules

A hard requirement of the demo, enforced by types and tests, not by care.

## The rules

- **Extract first, then drop.** Collectors keep only derived fields: place, topic, language, counts, times, and the official data of the alert, weather and earthquake sources. The text of a post is looked at once, in memory, and then dropped.
- **Never store or log** post text, handles, DIDs, IP addresses, post ids (record keys, content ids), links or author names. This holds for Fluss tables, log lines, metrics and files.
- A cursor (the Jetstream time, the newest alert file minute, the newest earthquake update time) is a number, not an identifier of a person.

## What enforces it

1. **The types have no field for it.** `event-model` defines `PostEvent`, `AlertEvent`, `ObservationEvent` and `QuakeEvent`. Every text-like value is a checked newtype (place id, topic code, language code, alert id, event name, quake id) with a private inner string. There is no `String` that could carry a sentence.
2. **A field-name test.** `crates/event-model/tests/privacy.rs` fails if any field of the event types is called like text, handle, did, ip, content or body.
3. **A schema test.** `crates/event-model/tests/schema.rs` compares the event types with the DDL in `schemas/fluss/`, so a column cannot appear on one side only.
4. **A DDL check.** `schemas/check-privacy.sh` rejects any table definition with a column that could hold text, handles, DIDs, IPs or post ids. `schemas/apply.sh` runs it first, so a table that fails it is never created.
5. **A log-privacy test.** `crates/collector-runtime/tests/log_privacy.rs` scans every logging call in the workspace and fails if a field name contains text, handle, did, ip, content, body, author, username, user, email, comment, uri, url, rkey, cid or link.
6. **Parsers read only what they need.** The USGS reader does not deserialize the free-text `place` field; the Jetstream reader passes the text to the extractor and nothing else.
7. **An end-to-end canary test.** `collectors/tools/e2e-replay` runs the real binaries on recorded input that carries a DID, a record key, a content id and a handle, with the posts' own sentences as canaries (54 strings). It fails if any canary appears in any column of any table or in any log of the binaries.

## Checking it by hand

```sh
cd jobs/social-media
schemas/check-privacy.sh
cd collectors && cargo test --workspace --locked
```

## Public page

The public dashboard must say in plain words what is stored (derived counts per place and topic; no text, no handles) and credit every source (task #364).
