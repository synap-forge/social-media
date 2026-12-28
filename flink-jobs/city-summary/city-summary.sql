-- City voices, streaming. What is said about each tracked city, per minute and per hour, with its weather.
-- Run through submit.sh, which fills SOURCE_DB and TARGET_DB and registers post_words and top_terms.
-- Each insert writes its own columns of city_activity (a partial update), so nothing is joined or held for a join.
-- A deleted post is taken out of its window while the window's state is kept (26 hours after the last post).

SET 'table.local-time-zone' = 'UTC';
SET 'table.exec.state.ttl' = '26 h';
-- Results change at most every 5 seconds per window.
SET 'table.exec.mini-batch.enabled' = 'true';
SET 'table.exec.mini-batch.allow-latency' = '5 s';
SET 'table.exec.mini-batch.size' = '1000';
SET 'table.exec.sink.upsert-materialize' = 'NONE';
SET 'table.exec.sink.require-on-conflict' = 'false';

EXECUTE STATEMENT SET
BEGIN
INSERT INTO fluss.TARGET_DB.city_activity
  (place_id, window_start, window_minutes, post_count, hashtag_matches, author_count, lang_counts)
SELECT place_id, window_start, 1, COUNT(*), COUNT(*) FILTER (WHERE matched_by <> 'text'),
  COUNT(DISTINCT author_key), top_terms(langs, author_key, 10, 1)
FROM (SELECT place_id, FLOOR(event_time TO MINUTE) AS window_start, author_key, matched_by, langs
      FROM fluss.SOURCE_DB.city_posts)
GROUP BY place_id, window_start;

INSERT INTO fluss.TARGET_DB.city_activity
  (place_id, window_start, window_minutes, post_count, hashtag_matches, author_count, lang_counts, top_hashtags, top_words)
SELECT place_id, window_start, 60, COUNT(*), COUNT(*) FILTER (WHERE matched_by <> 'text'),
  COUNT(DISTINCT author_key), top_terms(langs, author_key, 10, 1),
  top_terms(post_words(hashtags), author_key, 10, 3), top_terms(post_words(text), author_key, 20, 3)
FROM (SELECT place_id, FLOOR(event_time TO HOUR) AS window_start, author_key, matched_by, langs, hashtags, text
      FROM fluss.SOURCE_DB.city_posts)
GROUP BY place_id, window_start;

INSERT INTO fluss.TARGET_DB.city_activity
  (place_id, window_start, window_minutes, temperature_c, precipitation_mm, wind_speed_kmh, weather_code)
SELECT place_id, FLOOR(observed_at TO HOUR), 60, temperature_c, precipitation_mm, wind_speed_kmh, weather_code
FROM fluss.SOURCE_DB.observations /*+ OPTIONS('scan.startup.mode'='earliest') */;

INSERT INTO fluss.TARGET_DB.city_activity (place_id, window_start, window_minutes, alert_count)
SELECT place_id, FLOOR(sent_time TO HOUR), 60, CAST(COUNT(DISTINCT alert_id) AS INT)
FROM fluss.SOURCE_DB.alerts /*+ OPTIONS('scan.startup.mode'='earliest') */
WHERE msg_type <> 'Cancel'
GROUP BY place_id, FLOOR(sent_time TO HOUR);

INSERT INTO fluss.TARGET_DB.city_activity (place_id, window_start, window_minutes, quake_count)
SELECT place_id, FLOOR(event_time TO HOUR), 60, CAST(COUNT(DISTINCT quake_id) AS INT)
FROM fluss.SOURCE_DB.quakes /*+ OPTIONS('scan.startup.mode'='earliest') */
WHERE place_id IS NOT NULL
GROUP BY place_id, FLOOR(event_time TO HOUR);
END;
