-- Resume points of the readers (the cursor store). One row per source, for example 'jetstream'.
-- The Jetstream cursor is a time in microseconds. Only needed if the cursor store uses Fluss, not a local file.
CREATE TABLE IF NOT EXISTS cursors (
  source        STRING NOT NULL,
  cursor_value  BIGINT NOT NULL,
  updated_at    TIMESTAMP_LTZ(3) NOT NULL,
  PRIMARY KEY (source) NOT ENFORCED
) WITH (
  'bucket.num' = '1'
);
