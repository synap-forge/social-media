#!/usr/bin/env bash
# Checks the running city filter on the trial database with invented posts: a match appears in city_posts, and an
# account deletion removes it. Usage: flink-jobs/city-filter/smoke.sh      (first: submit.sh city_trial city_trial)
set -euo pipefail
db=city_trial
run="smoke-$(date +%s)"
sql() {
  { echo "SET 'execution.target' = 'remote';"
    echo "SET 'rest.address' = 'flink-session-rest';"
    echo "SET 'table.dml-sync' = 'true';"
    echo "SET 'sql-client.execution.result-mode' = 'tableau';"
    echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124');"
    cat
  } | kubectl -n flink exec -i deploy/flink-sql-gateway -c sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 2>&1
}
matches() {
  echo "SET 'execution.runtime-mode' = 'batch';
SELECT post_key, place_id, matched_by FROM fluss.${db}.city_posts LIMIT 1000;" | sql | grep -c -E "\| +${run}-" || true
}
expect() {
  local n=0
  for _ in $(seq 10); do n="$(matches)"; [[ "${n}" == "$1" ]] && { echo "OK: $2"; return; }; sleep 3; done
  echo "FAILED: $2 (found ${n} rows, expected $1)" >&2; exit 1
}

echo "SET 'execution.runtime-mode' = 'streaming';
INSERT INTO fluss.${db}.bsky_posts VALUES
 ('${run}', '${run}-1', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'Snow in Tokyo tonight', ARRAY['en'], ARRAY['vancouver']),
 ('${run}', '${run}-2', CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, 'nothing about a place', ARRAY['en'], ARRAY['cats']);" | sql >/dev/null
expect 2 "one post matched Tokyo by text and Vancouver by hashtag; the other matched nothing"

echo "SET 'execution.runtime-mode' = 'streaming';
INSERT INTO fluss.${db}.bsky_account_deletes VALUES (CURRENT_TIMESTAMP, '${run}');" | sql >/dev/null
expect 0 "the account deletion removed its posts from city_posts"
