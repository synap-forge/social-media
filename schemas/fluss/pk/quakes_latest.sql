-- Current version of every earthquake. Upserted by the quake poller, so a revision replaces the row.
CREATE TABLE IF NOT EXISTS quakes_latest (
  quake_id       STRING NOT NULL,
  event_time     TIMESTAMP_LTZ(3) NOT NULL,
  updated_time   TIMESTAMP_LTZ(3) NOT NULL,
  ingest_time    TIMESTAMP_LTZ(3) NOT NULL,
  magnitude      DOUBLE,
  magnitude_type STRING,
  depth_km       DOUBLE,
  latitude       DOUBLE NOT NULL,
  longitude      DOUBLE NOT NULL,
  place_id       STRING,
  distance_km    DOUBLE,
  PRIMARY KEY (quake_id) NOT ENFORCED
) WITH (
  'bucket.num' = '3'
);
