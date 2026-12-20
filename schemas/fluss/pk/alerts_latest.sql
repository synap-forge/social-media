-- Current state of every alert per place. Upserted by the alerts reader; a Cancel message sets is_active to false.
CREATE TABLE IF NOT EXISTS alerts_latest (
  alert_id     STRING NOT NULL,
  place_id     STRING NOT NULL,
  sent_time    TIMESTAMP_LTZ(3) NOT NULL,  -- of the last message seen
  ingest_time  TIMESTAMP_LTZ(3) NOT NULL,
  msg_type     STRING NOT NULL,
  event        STRING NOT NULL,
  severity     STRING,
  urgency      STRING,
  certainty    STRING,
  effective    TIMESTAMP_LTZ(3),
  expires      TIMESTAMP_LTZ(3),
  is_active    BOOLEAN NOT NULL,           -- false after a Cancel or once expires has passed
  PRIMARY KEY (alert_id, place_id) NOT ENFORCED
) WITH (
  'bucket.num' = '3'
);
