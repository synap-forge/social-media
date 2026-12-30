-- City voices: the meaning of each city post as a vector, for semantic search. Written by the Flink post-embedding job.
-- No text: join city_posts for it.
CREATE TABLE IF NOT EXISTS post_vectors (
  author_key   STRING NOT NULL,
  post_key     STRING NOT NULL,
  place_id     STRING NOT NULL,            -- watchlist place id
  event_time   TIMESTAMP_LTZ(3) NOT NULL,
  model        STRING NOT NULL,            -- only vectors of the same model can be compared
  embedding    BYTES NOT NULL,             -- 384 signed bytes: a unit vector times 127/0.25, clipped to -127..127
  PRIMARY KEY (author_key, post_key, place_id) NOT ENFORCED
) WITH (
  'bucket.num'               = '3',
  'bucket.key'               = 'author_key',
  'table.log.ttl'            = '7d',
  'table.kv.ttl'             = '7d',
  'table.kv.ttl.time-column' = 'event_time'
);
