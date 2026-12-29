-- City voices: the category of each city post, written by the Flink post-category job. No text: join city_posts for it.
CREATE TABLE IF NOT EXISTS post_labels (
  author_key   STRING NOT NULL,
  post_key     STRING NOT NULL,
  place_id     STRING NOT NULL,            -- watchlist place id
  event_time   TIMESTAMP_LTZ(3) NOT NULL,
  category     STRING NOT NULL,            -- training/categories.py
  score        DOUBLE NOT NULL,            -- the model's probability for that category, 0 to 1
  PRIMARY KEY (author_key, post_key, place_id) NOT ENFORCED
) WITH (
  'bucket.num'               = '3',
  'bucket.key'               = 'author_key',
  'table.log.ttl'            = '7d',
  'table.kv.ttl'             = '7d',
  'table.kv.ttl.time-column' = 'event_time'
);
