-- City voices, streaming. Run through submit.sh, which fills SOURCE_DB and TARGET_DB and registers match_cities
-- (the one Java piece: src/main/java, rules in cities.tsv).
--   1. City filter: posts about a tracked city go to city_posts. A deleted post arrives as a delete and leaves
--      city_posts too; a row that only ages out sends nothing.
--   2. Account deletions: that author's posts are deleted from bsky_posts, and statement 1 removes them from
--      city_posts.

-- Neither insert may keep posts in Flink state to reorder them.
SET 'table.exec.sink.upsert-materialize' = 'NONE';
SET 'table.exec.sink.require-on-conflict' = 'false';

-- A prefix lookup: author_key is the bucket key and the first column of the primary key of bsky_posts.
CREATE TEMPORARY VIEW departed AS
SELECT 'DELETE' AS op, p.author_key, p.post_key, p.event_time, p.ingest_time, p.text, p.langs, p.hashtags
FROM (
  SELECT author_key, PROCTIME() AS looked_at
  FROM fluss.SOURCE_DB.bsky_account_deletes /*+ OPTIONS('scan.startup.mode'='earliest') */
) AS d
JOIN fluss.SOURCE_DB.bsky_posts FOR SYSTEM_TIME AS OF d.looked_at AS p ON p.author_key = d.author_key;

EXECUTE STATEMENT SET
BEGIN
INSERT INTO fluss.TARGET_DB.city_posts
SELECT p.author_key, p.post_key, m.place_id, p.event_time, m.matched_by, p.text, p.langs, p.hashtags
FROM fluss.SOURCE_DB.bsky_posts AS p, LATERAL TABLE(match_cities(p.text, p.hashtags)) AS m;

INSERT INTO fluss.SOURCE_DB.bsky_posts
SELECT author_key, post_key, event_time, ingest_time, text, langs, hashtags
FROM FROM_CHANGELOG(input => TABLE departed, op_mapping => MAP['DELETE', 'DELETE']);
END;
