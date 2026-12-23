-- Baseline scorer (Tasklane #355). job.sh replaces SOURCE_DB, TARGET_DB and OUTPUT_HOURS and adds the session
-- settings. Rules: docs/baseline.md.

-- Hours in which the post collector wrote anything, anywhere. An outage gives no hours, so it is not read as quiet.
-- The first hour is dropped (collection started part way through it), as is the hour still running.
CREATE TEMPORARY VIEW hours AS
  SELECT hour_start FROM (
    SELECT hour_start, MIN(hour_start) OVER () AS first_hour FROM (
      SELECT DISTINCT FLOOR(event_time TO HOUR) AS hour_start
      FROM fluss.SOURCE_DB.classified_events WHERE origin = 'chatter'
    )
  )
  WHERE hour_start > first_hour AND hour_start < FLOOR((CURRENT_TIMESTAMP - INTERVAL '5' MINUTE) TO HOUR);

CREATE TEMPORARY VIEW counts AS
  SELECT place_id, topic, FLOOR(event_time TO HOUR) AS hour_start, COUNT(*) AS posts
  FROM fluss.SOURCE_DB.classified_events WHERE origin = 'chatter'
  GROUP BY place_id, topic, FLOOR(event_time TO HOUR);

-- Every place, topic and hour, so hours without posts count as zero.
CREATE TEMPORARY VIEW grid AS
  SELECT w.place_id, t.topic, h.hour_start, COALESCE(c.posts, 0) AS posts,
         CONVERT_TZ(DATE_FORMAT(h.hour_start, 'yyyy-MM-dd HH:mm:ss'), 'UTC', COALESCE(w.timezone, 'UTC')) AS local_time
  FROM hours AS h
  CROSS JOIN fluss.SOURCE_DB.watchlist AS w
  CROSS JOIN (VALUES ('storm'), ('wind'), ('rain'), ('snow'), ('heat'), ('cold'), ('fog'), ('flood'), ('quake')) AS t(topic)
  LEFT JOIN counts AS c ON c.place_id = w.place_id AND c.topic = t.topic AND c.hour_start = h.hour_start;

CREATE TEMPORARY VIEW keyed AS
  SELECT place_id, topic, hour_start, posts,
         DAYOFWEEK(CAST(local_time AS TIMESTAMP(3))) * 24 + HOUR(CAST(local_time AS TIMESTAMP(3))) AS hour_of_week
  FROM grid;

-- Sums over the window include the scored hour; it is subtracted below.
CREATE TEMPORARY VIEW by_week AS
  SELECT *, COUNT(*) OVER w - 1 AS week_n, SUM(posts) OVER w - posts AS week_sum,
         SUM(posts * posts) OVER w - posts * posts AS week_sq
  FROM keyed
  WINDOW w AS (PARTITION BY place_id, topic, hour_of_week ORDER BY hour_start ROWS BETWEEN 8 PRECEDING AND CURRENT ROW);

CREATE TEMPORARY VIEW by_recent AS
  SELECT *, COUNT(*) OVER r - 1 AS recent_n, SUM(posts) OVER r - posts AS recent_sum,
         SUM(posts * posts) OVER r - posts * posts AS recent_sq
  FROM by_week
  WINDOW r AS (PARTITION BY place_id, topic ORDER BY hour_start ROWS BETWEEN 72 PRECEDING AND CURRENT ROW);

CREATE TEMPORARY VIEW chosen AS
  SELECT place_id, topic, hour_start, posts,
         CASE WHEN week_n >= 3 THEN 'hour_of_week' WHEN recent_n >= 24 THEN 'recent' ELSE 'not_enough_history' END AS baseline,
         CASE WHEN week_n >= 3 THEN week_n ELSE recent_n END AS samples,
         CASE WHEN week_n >= 3 THEN week_sum ELSE recent_sum END AS total,
         CASE WHEN week_n >= 3 THEN week_sq ELSE recent_sq END AS total_sq
  FROM by_recent;

CREATE TEMPORARY VIEW stats AS
  SELECT place_id, topic, hour_start, posts, baseline, samples,
         CASE WHEN baseline <> 'not_enough_history' THEN CAST(total AS DOUBLE) / samples END AS mean_posts,
         CASE WHEN baseline <> 'not_enough_history'
              THEN SQRT(GREATEST(CAST(total_sq AS DOUBLE) / samples - POWER(CAST(total AS DOUBLE) / samples, 2), 0e0)) END AS stddev
  FROM chosen;

INSERT INTO fluss.TARGET_DB.chatter_scores
SELECT place_id, topic, CAST(hour_start AS TIMESTAMP_LTZ(3)), posts, baseline, samples, mean_posts, stddev,
       (posts - mean_posts) / GREATEST(stddev, 1e0)
FROM stats
WHERE TIMESTAMPDIFF(HOUR, CAST(hour_start AS TIMESTAMP_LTZ(3)), CURRENT_TIMESTAMP) <= OUTPUT_HOURS;
