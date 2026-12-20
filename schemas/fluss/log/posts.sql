-- Weather chatter: one row per Bluesky post that matched a watchlist place and a weather topic.
-- The collectors keep only derived fields. There is no column for post text, handle, DID, link or IP,
-- and no post id (a post id would let a row be traced back to its author); see docs/privacy.md.
-- Resuming after a restart can write a few rows twice; Flink counts per window, so that is tolerated.
CREATE TABLE IF NOT EXISTS posts (
  event_time   TIMESTAMP_LTZ(3) NOT NULL,  -- when Jetstream saw the post
  ingest_time  TIMESTAMP_LTZ(3) NOT NULL,  -- when the collector wrote the row
  place_id     STRING NOT NULL,            -- watchlist place id
  topic        STRING NOT NULL,            -- weather topic code from data/keywords (storm, wind, heat, ...)
  lang         STRING NOT NULL             -- ISO 639-1 code, 'und' when it could not be detected (not named 'language': reserved in Flink SQL)
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '3d'                   -- chatter is high volume and replayable only for a short time
);
