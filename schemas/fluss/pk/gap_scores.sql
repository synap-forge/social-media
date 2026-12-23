-- Gap scores: written hourly by the Flink gap job (flink-jobs/gap-scorer), one row per place, topic and hour that has
-- posts, an alert or a measurement above a threshold. Rules: docs/gap.md.
CREATE TABLE IF NOT EXISTS gap_scores (
  place_id          STRING NOT NULL,
  topic             STRING NOT NULL,
  hour_start        TIMESTAMP_LTZ(3) NOT NULL,
  posts             BIGINT NOT NULL,
  zscore            DOUBLE,             -- from chatter_scores; NULL while there is not enough history
  chatter_level     INT,                -- 0 to 4; NULL when it cannot be judged yet
  alert_severity    INT NOT NULL,       -- 0 to 4, strongest official alert active in the hour
  measured_severity INT NOT NULL,       -- 0 to 4, strongest measurement or quake
  gap               INT,                -- chatter_level minus the larger of the two severities
  verdict           STRING NOT NULL,    -- unexplained_chatter, quiet_warning, agreement, quiet or no_baseline
  lead_hours        INT,                -- positive: posts came first; NULL when the last 24 hours show no clear link
  correlation       DOUBLE,
  PRIMARY KEY (place_id, topic, hour_start) NOT ENFORCED
) WITH (
  'bucket.num' = '3'
);
