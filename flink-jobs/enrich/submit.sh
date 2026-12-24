#!/usr/bin/env bash
# Submits the enrich job to the Flink session cluster through the SQL gateway.
# Usage: flink-jobs/enrich/submit.sh <source_db> <target_db> [savepoint_path]     (production: social social)
# With the savepoint path printed by stop.sh, the job resumes where it stopped instead of reading everything again.
# The target table must exist (schemas/apply.sh <target_db>). Run it once: a second run starts a second job.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
src="${1:-}"; dst="${2:-}"; savepoint="${3:-}"
[[ -z "${savepoint}" || "${savepoint}" =~ ^file:/[A-Za-z0-9_./-]+$ ]] || { echo "not a savepoint path: ${savepoint}" >&2; exit 2; }
for db in "${src}" "${dst}"; do
  [[ "${db}" =~ ^[a-z][a-z0-9_]*$ ]] || { echo "usage: $0 <source_db> <target_db>" >&2; exit 2; }
done
sql="$(mktemp)"; trap 'rm -f "${sql}"' EXIT
{
  echo "SET 'execution.target' = 'remote';"
  echo "SET 'rest.address' = 'flink-session-rest';"
  echo "SET 'execution.runtime-mode' = 'streaming';"
  echo "SET 'execution.checkpointing.interval' = '60s';"
  echo "SET 'pipeline.name' = 'enrich-${src}-to-${dst}';"
  [[ -z "${savepoint}" ]] || echo "SET 'execution.state-recovery.path' = '${savepoint}';"
  echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124');"
  sed -e "s/SOURCE_DB/${src}/g" -e "s/TARGET_DB/${dst}/g" "${here}/enrich.sql"
} >"${sql}"
output="$(kubectl -n flink exec -i deploy/flink-sql-gateway -c sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${sql}" 2>&1)" || { echo "${output}" >&2; exit 1; }
if grep -q '\[ERROR\]' <<<"${output}"; then
  grep -A20 '\[ERROR\]' <<<"${output}" >&2
  exit 1
fi
grep -E 'Job ID' <<<"${output}"
