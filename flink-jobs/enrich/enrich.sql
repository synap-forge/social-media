-- Enrich and classify (Tasklane #354). submit.sh replaces SOURCE_DB and TARGET_DB and adds the session settings.
-- Rules: docs/classification.md. The job keeps no state: repeated source rows give repeated output rows, so the
-- scorers count chatter per window and take the highest severity per alert or quake (ref_id).
CREATE TEMPORARY VIEW src_posts AS
  SELECT * FROM fluss.SOURCE_DB.posts /*+ OPTIONS('scan.startup.mode'='earliest') */;
CREATE TEMPORARY VIEW src_alerts AS
  SELECT * FROM fluss.SOURCE_DB.alerts /*+ OPTIONS('scan.startup.mode'='earliest') */;
CREATE TEMPORARY VIEW src_observations AS
  SELECT * FROM fluss.SOURCE_DB.observations /*+ OPTIONS('scan.startup.mode'='earliest') */;
CREATE TEMPORARY VIEW src_quakes AS
  SELECT * FROM fluss.SOURCE_DB.quakes /*+ OPTIONS('scan.startup.mode'='earliest') */;

CREATE TEMPORARY VIEW measured_levels AS
  SELECT observed_at, ingest_time, place_id,
    CASE WHEN wind_gust_kmh >= 120 THEN 3 WHEN wind_gust_kmh >= 90 THEN 2 WHEN wind_gust_kmh >= 60 THEN 1 ELSE 0 END AS wind_level,
    CASE WHEN weather_code BETWEEN 51 AND 67 OR weather_code BETWEEN 80 AND 82 THEN CASE WHEN precipitation_mm >= 5 THEN 3 WHEN precipitation_mm >= 2 THEN 2 WHEN precipitation_mm >= 0.5 THEN 1 ELSE 0 END ELSE 0 END AS rain_level,
    CASE WHEN weather_code IN (75, 86) THEN 3 WHEN weather_code = 73 THEN 2 WHEN weather_code IN (71, 77, 85) THEN 1 ELSE 0 END AS snow_level,
    CASE WHEN weather_code IN (96, 99) THEN 3 WHEN weather_code = 95 THEN 2 ELSE 0 END AS storm_level,
    CASE WHEN weather_code IN (45, 48) THEN 1 ELSE 0 END AS fog_level,
    CASE WHEN apparent_temperature_c >= 43 THEN 3 WHEN apparent_temperature_c >= 38 THEN 2 WHEN apparent_temperature_c >= 32 THEN 1 ELSE 0 END AS heat_level,
    CASE WHEN apparent_temperature_c <= -35 THEN 3 WHEN apparent_temperature_c <= -25 THEN 2 WHEN apparent_temperature_c <= -15 THEN 1 ELSE 0 END AS cold_level
  FROM src_observations;

CREATE TEMPORARY VIEW events AS
  SELECT event_time, ingest_time, place_id, 'chatter' AS origin, topic,
         CAST(NULL AS INT) AS severity, CAST(NULL AS STRING) AS ref_id
  FROM src_posts
UNION ALL
  SELECT sent_time, ingest_time, place_id, 'alert',
         CASE
           WHEN LOWER(event) LIKE '%winter storm%' OR LOWER(event) LIKE '%snow%' OR LOWER(event) LIKE '%blizzard%' THEN 'snow'
           WHEN LOWER(event) LIKE '%flood%' THEN 'flood'
           WHEN LOWER(event) LIKE '%thunderstorm%' OR LOWER(event) LIKE '%tornado%' OR LOWER(event) LIKE '%hurricane%' THEN 'storm'
           WHEN LOWER(event) LIKE '%rain%' THEN 'rain'
           WHEN LOWER(event) LIKE '%wind%' THEN 'wind'
           WHEN LOWER(event) LIKE '%fog%' THEN 'fog'
           WHEN LOWER(event) LIKE '%heat%' THEN 'heat'
           WHEN LOWER(event) LIKE '%cold%' OR LOWER(event) LIKE '%frost%' OR LOWER(event) LIKE '%freez%' THEN 'cold'
           ELSE 'other'
         END,
         CASE
           WHEN msg_type = 'Cancel' OR urgency = 'Past' THEN 0
           WHEN severity = 'Extreme' THEN 4
           WHEN severity = 'Severe' THEN 3
           WHEN severity = 'Moderate' THEN 2
           ELSE 1
         END,
         alert_id
  FROM src_alerts
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'wind', wind_level, CAST(NULL AS STRING) FROM measured_levels WHERE wind_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'rain', rain_level, CAST(NULL AS STRING) FROM measured_levels WHERE rain_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'snow', snow_level, CAST(NULL AS STRING) FROM measured_levels WHERE snow_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'storm', storm_level, CAST(NULL AS STRING) FROM measured_levels WHERE storm_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'fog', fog_level, CAST(NULL AS STRING) FROM measured_levels WHERE fog_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'heat', heat_level, CAST(NULL AS STRING) FROM measured_levels WHERE heat_level > 0
UNION ALL
  SELECT observed_at, ingest_time, place_id, 'measured', 'cold', cold_level, CAST(NULL AS STRING) FROM measured_levels WHERE cold_level > 0
UNION ALL
  SELECT event_time, ingest_time, place_id, 'quake', 'quake',
         CASE WHEN magnitude >= 6 THEN 4 WHEN magnitude >= 5 THEN 3 WHEN magnitude >= 4 THEN 2 ELSE 1 END,
         quake_id
  FROM src_quakes
  WHERE place_id IS NOT NULL;

-- Lookup joins need a processing-time column, so it is added after the union.
CREATE TEMPORARY VIEW events_pt AS SELECT *, PROCTIME() AS lookup_time FROM events;

INSERT INTO fluss.TARGET_DB.classified_events
SELECT e.event_time, e.ingest_time, CURRENT_TIMESTAMP, e.place_id, w.country_code, w.timezone,
       e.origin, e.topic, e.severity, e.ref_id
FROM events_pt AS e
LEFT JOIN fluss.SOURCE_DB.watchlist FOR SYSTEM_TIME AS OF e.lookup_time AS w ON w.place_id = e.place_id;
