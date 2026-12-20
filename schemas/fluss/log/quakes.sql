-- Earthquakes: every version of an event seen in the USGS summary feed (a quake is revised after the first report).
-- The current version of each quake is in quakes_latest.
CREATE TABLE IF NOT EXISTS quakes (
  event_time     TIMESTAMP_LTZ(3) NOT NULL,  -- origin time
  updated_time   TIMESTAMP_LTZ(3) NOT NULL,  -- USGS 'updated' of this version
  ingest_time    TIMESTAMP_LTZ(3) NOT NULL,
  quake_id       STRING NOT NULL,            -- USGS event id
  magnitude      DOUBLE,
  magnitude_type STRING,
  depth_km       DOUBLE,
  latitude       DOUBLE NOT NULL,
  longitude      DOUBLE NOT NULL,
  place_id       STRING,                     -- nearest watchlist place within the configured distance, if any
  distance_km    DOUBLE                      -- distance to that place
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '30d'
);
