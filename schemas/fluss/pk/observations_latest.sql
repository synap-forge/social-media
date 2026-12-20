-- Latest measured weather per place. Upserted by the weather poller.
CREATE TABLE IF NOT EXISTS observations_latest (
  place_id              STRING NOT NULL,
  observed_at           TIMESTAMP_LTZ(3) NOT NULL,
  ingest_time           TIMESTAMP_LTZ(3) NOT NULL,
  temperature_c         DOUBLE,
  apparent_temperature_c DOUBLE,
  relative_humidity_pct INT,
  precipitation_mm      DOUBLE,
  weather_code          INT,
  pressure_hpa          DOUBLE,
  wind_speed_kmh        DOUBLE,
  wind_gust_kmh         DOUBLE,
  wind_direction_deg    INT,
  PRIMARY KEY (place_id) NOT ENFORCED
) WITH (
  'bucket.num' = '3'
);
