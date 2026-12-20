-- Measured weather: one row per place and poll (Open-Meteo "current" values).
CREATE TABLE IF NOT EXISTS observations (
  observed_at           TIMESTAMP_LTZ(3) NOT NULL,  -- observation time reported by the source
  ingest_time           TIMESTAMP_LTZ(3) NOT NULL,
  place_id              STRING NOT NULL,
  temperature_c         DOUBLE,
  apparent_temperature_c DOUBLE,
  relative_humidity_pct INT,
  precipitation_mm      DOUBLE,
  weather_code          INT,                         -- WMO weather code
  pressure_hpa          DOUBLE,
  wind_speed_kmh        DOUBLE,
  wind_gust_kmh         DOUBLE,
  wind_direction_deg    INT
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '14d'
);
