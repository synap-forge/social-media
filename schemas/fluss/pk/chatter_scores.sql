-- Baseline scores: written hourly by the Flink baseline job (flink-jobs/baseline), one row per place, topic and hour.
-- A primary-key table, so scoring an hour again replaces its row instead of adding one.
CREATE TABLE IF NOT EXISTS chatter_scores (
  place_id   STRING NOT NULL,
  topic      STRING NOT NULL,
  hour_start TIMESTAMP_LTZ(3) NOT NULL,
  posts      BIGINT NOT NULL,     -- weather posts for this place and topic in this hour
  baseline   STRING NOT NULL,     -- hour_of_week, recent or not_enough_history (docs/baseline.md)
  samples    BIGINT NOT NULL,     -- earlier hours the score is compared with
  mean_posts DOUBLE,              -- NULL when there is not enough history
  stddev     DOUBLE,
  zscore     DOUBLE,
  PRIMARY KEY (place_id, topic, hour_start) NOT ENFORCED
) WITH (
  'bucket.num' = '3'
);
