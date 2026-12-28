-- City voices: every post deletion, so the history can drop posts that Fluss has already aged out.
CREATE TABLE IF NOT EXISTS bsky_post_deletes (
  event_time   TIMESTAMP_LTZ(3) NOT NULL,
  author_key   STRING NOT NULL,
  post_key     STRING NOT NULL
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '7d'
);
