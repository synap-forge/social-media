-- Classified events: written by the Flink enrich job (flink-jobs/enrich), read by the scorers.
-- One row per source event and topic. It holds derived fields only, like the tables it is built from.
CREATE TABLE IF NOT EXISTS classified_events (
  event_time      TIMESTAMP_LTZ(3) NOT NULL,  -- when it happened (post seen, alert sent, weather observed, quake origin)
  ingest_time     TIMESTAMP_LTZ(3) NOT NULL,  -- when the collector wrote the source row
  classified_time TIMESTAMP_LTZ(3) NOT NULL,  -- when the job wrote this row
  place_id        STRING NOT NULL,
  country_code    STRING,                     -- from the watchlist
  timezone        STRING,                     -- from the watchlist, for hour-of-week baselines
  origin          STRING NOT NULL,            -- chatter, alert, measured or quake
  topic           STRING NOT NULL,            -- topic code as in data/keywords, or 'other'
  severity        INT,                        -- 0 to 4 (docs/classification.md); NULL for chatter, which is counted
  ref_id          STRING,                     -- alert or quake id, to group repeated versions
  WATERMARK FOR event_time AS event_time - INTERVAL '5' MINUTE
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '30d'
);
