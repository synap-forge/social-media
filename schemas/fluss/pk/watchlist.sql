-- The places the demo tracks. Loaded from data/watchlist (the same files the collectors read), so the Flink
-- enricher joins against exactly the list the extractor used. A dimension table: small, replaced as a whole.
CREATE TABLE IF NOT EXISTS watchlist (
  place_id      STRING NOT NULL,           -- stable id from the watchlist files
  name          STRING NOT NULL,
  country_code  STRING NOT NULL,           -- ISO 3166-1 alpha-2
  admin_area    STRING,                    -- province or state
  latitude      DOUBLE NOT NULL,
  longitude     DOUBLE NOT NULL,
  timezone      STRING,
  population    BIGINT,
  geonames_id   BIGINT,                    -- source row, kept for the GeoNames attribution
  PRIMARY KEY (place_id) NOT ENFORCED
) WITH (
  'bucket.num' = '1'
);
