#!/usr/bin/env bash
# Checks the running city summary on the trial database with invented rows: posts and weather land in one hourly row.
# Usage: flink-jobs/city-summary/smoke.sh      (first: submit.sh city_trial city_trial)
set -euo pipefail
db=city_trial
place="smoke-$(date +%s)"
log="$(mktemp)"; trap 'rm -f "${log}"' EXIT
sql() {
  { echo "SET 'execution.target' = 'remote';"
    echo "SET 'rest.address' = 'flink-session-rest';"
    echo "SET 'table.dml-sync' = 'true';"
    echo "SET 'sql-client.execution.result-mode' = 'tableau';"
    echo "SET 'table.display.max-column-width' = '200';"
    echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124');"
    cat
  } | kubectl -n flink exec -i deploy/flink-sql-gateway -c sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 2>&1
}

{ echo "SET 'execution.runtime-mode' = 'streaming';"
  echo "INSERT INTO fluss.${db}.city_posts VALUES"
  for a in 1 2 3; do
    echo " ('${place}-${a}', '${place}-${a}', '${place}', CURRENT_TIMESTAMP, 'text', 'snowfall downtown', ARRAY['en'], ARRAY['winter'])$([[ $a == 3 ]] && echo ';' || echo ',')"
  done
  # Every column: an insert that leaves some out did not arrive in this log table.
  echo "INSERT INTO fluss.${db}.observations VALUES (CURRENT_TIMESTAMP, CURRENT_TIMESTAMP, '${place}', -5.5,"
  echo " CAST(NULL AS DOUBLE), CAST(NULL AS INT), CAST(NULL AS DOUBLE), 71, CAST(NULL AS DOUBLE),"
  echo " CAST(NULL AS DOUBLE), CAST(NULL AS DOUBLE), CAST(NULL AS INT));"
} | sql >"${log}"
if grep -q '\[ERROR\]' "${log}"; then grep -A10 '\[ERROR\]' "${log}" >&2; exit 1; fi

query="SET 'execution.runtime-mode' = 'batch';
SELECT place_id, window_minutes, post_count, author_count, top_words, top_hashtags, temperature_c FROM fluss.${db}.city_activity LIMIT 1000;"
for _ in $(seq 20); do
  rows="$(echo "${query}" | sql | grep -E "\| +${place} \|" || true)"
  if grep -E '\| +60 +\| +3 +\| +3 +\|.*snowfall.*winter.*-5\.5' <<<"${rows}" >/dev/null && grep -E '\| +1 +\| +3 +\| +3 +\|' <<<"${rows}" >/dev/null; then
    echo "${rows}"; echo "OK: the minute row and the hour row, with words, hashtags and weather"; exit 0
  fi
  sleep 3
done
echo "${rows}"; echo "FAILED: the expected rows did not appear" >&2; exit 1
