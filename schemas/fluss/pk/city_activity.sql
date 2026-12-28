-- City voices: what was said about a city in one time window, with its weather. Holds counts, never a post.
-- Written by the city summary job in parts (post counts, weather, alerts, quakes), so only the key is NOT NULL.
-- Weather, alerts and quakes are on the 60-minute rows. alert_count: alerts issued in the window.
CREATE TABLE IF NOT EXISTS city_activity (
  place_id         STRING NOT NULL,
  window_start     TIMESTAMP_LTZ(3) NOT NULL,
  window_minutes   INT NOT NULL,              -- 1 or 60
  post_count       BIGINT,                    -- null in an hour that has weather but no post
  hashtag_matches  BIGINT,                    -- posts that named the city in a hashtag
  author_count     BIGINT,                    -- different authors, so one busy account is visible
  lang_counts      STRING,                    -- JSON: language to count
  top_hashtags     STRING,                    -- JSON: hashtag to count, above the minimum count
  top_words        STRING,                    -- JSON: word to count, above the minimum count
  temperature_c    DOUBLE,
  precipitation_mm DOUBLE,
  wind_speed_kmh   DOUBLE,
  weather_code     INT,                       -- WMO weather code
  alert_count      INT,
  quake_count      INT,
  PRIMARY KEY (place_id, window_start, window_minutes) NOT ENFORCED
) WITH (
  'bucket.num'               = '3',
  'table.log.ttl'            = '7d',
  'table.kv.ttl'             = '7d',
  'table.kv.ttl.time-column' = 'window_start'
);
