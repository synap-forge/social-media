-- City voices: every new Bluesky post, as the collector received it (architecture page in Quiet, task #400).
-- It holds post text. It holds no handle, DID, name, link or post id: author_key and post_key are keyed
-- fingerprints (HMAC-SHA256), so that a deleted post or account can be found again.
-- The key starts with author_key so that all posts of a deleted account can be found by a prefix lookup.
CREATE TABLE IF NOT EXISTS bsky_posts (
  author_key   STRING NOT NULL,            -- fingerprint of the author
  post_key     STRING NOT NULL,            -- fingerprint of the author and the record key
  event_time   TIMESTAMP_LTZ(3) NOT NULL,  -- when Jetstream saw the post
  ingest_time  TIMESTAMP_LTZ(3) NOT NULL,
  text         STRING NOT NULL,
  langs        ARRAY<STRING>,              -- languages declared on the post
  hashtags     ARRAY<STRING>,
  PRIMARY KEY (author_key, post_key) NOT ENFORCED
) WITH (
  'bucket.num'               = '3',
  'bucket.key'               = 'author_key',
  'table.replication.factor' = '1',        -- one copy (owner's decision, 2026-12-28)
  'table.log.ttl'            = '7d',
  'table.kv.ttl'             = '7d',
  'table.kv.ttl.time-column' = 'event_time'
);
