-- City voices: the posts about a tracked city, written by the Flink city filter. One row per post and city.
CREATE TABLE IF NOT EXISTS city_posts (
  author_key   STRING NOT NULL,
  post_key     STRING NOT NULL,
  place_id     STRING NOT NULL,            -- watchlist place id
  event_time   TIMESTAMP_LTZ(3) NOT NULL,
  matched_by   STRING NOT NULL,            -- text, hashtag or both
  text         STRING NOT NULL,
  langs        ARRAY<STRING>,
  hashtags     ARRAY<STRING>,
  PRIMARY KEY (author_key, post_key, place_id) NOT ENFORCED
) WITH (
  'bucket.num'               = '3',
  'bucket.key'               = 'author_key',
  'table.log.ttl'            = '7d',
  'table.kv.ttl'             = '7d',
  'table.kv.ttl.time-column' = 'event_time'
);
