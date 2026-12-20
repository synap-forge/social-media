-- Official alerts: every CAP message (issue, update, cancel), one row per alert and affected place.
-- Append-only history. The current state of each alert is in alerts_latest.
CREATE TABLE IF NOT EXISTS alerts (
  sent_time    TIMESTAMP_LTZ(3) NOT NULL,  -- CAP <sent>
  ingest_time  TIMESTAMP_LTZ(3) NOT NULL,
  alert_id     STRING NOT NULL,            -- CAP <identifier>
  place_id     STRING NOT NULL,            -- watchlist place the alert covers
  msg_type     STRING NOT NULL,            -- CAP msgType: Alert, Update or Cancel
  event        STRING NOT NULL,            -- official event name, for example 'wind warning'
  severity     STRING,                     -- CAP: Minor, Moderate, Severe, Extreme (may be absent)
  urgency      STRING,
  certainty    STRING,
  effective    TIMESTAMP_LTZ(3),
  expires      TIMESTAMP_LTZ(3)
) WITH (
  'bucket.num'    = '3',
  'table.log.ttl' = '30d'                  -- low volume, and needed to score how early chatter was
);
