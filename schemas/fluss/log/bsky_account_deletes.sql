-- City voices: every account deletion. A Flink job removes that author's posts.
CREATE TABLE IF NOT EXISTS bsky_account_deletes (
  event_time   TIMESTAMP_LTZ(3) NOT NULL,
  author_key   STRING NOT NULL
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '7d'
);
