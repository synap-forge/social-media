#!/usr/bin/env bash
# Creates the Fluss database and every table in schemas/fluss through the Flink SQL gateway on K3s.
# Usage: schemas/apply.sh [database]     (default: social)
# Safe to run twice: every statement is CREATE ... IF NOT EXISTS. Changing a table needs DROP TABLE first.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
db="${1:-social}"
if [[ ! "${db}" =~ ^[a-z][a-z0-9_]*$ ]]; then
  echo "invalid database name '${db}'" >&2
  exit 1
fi
"${here}/check-privacy.sh"

sql="$(mktemp)"
trap 'rm -f "${sql}"' EXIT
{
  echo "CREATE CATALOG fluss WITH ('type' = 'fluss', 'bootstrap.servers' = 'coordinator-server-hs.fluss.svc.cluster.local:9124');"
  echo "USE CATALOG fluss;"
  echo "CREATE DATABASE IF NOT EXISTS ${db};"
  echo "USE ${db};"
  cat "${here}"/fluss/log/*.sql "${here}"/fluss/pk/*.sql
  echo "SET 'sql-client.execution.result-mode' = 'tableau';"
  echo "SHOW TABLES;"
} >"${sql}"

output="$(kubectl -n flink exec -i deploy/flink-sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${sql}" 2>&1)" || {
  echo "${output}" >&2
  echo "the SQL client failed; see the output above" >&2
  exit 1
}
if grep -q '\[ERROR\]' <<<"${output}"; then
  echo "${output}" >&2
  echo "a statement failed; see the [ERROR] lines above" >&2
  exit 1
fi
expected=$(find "${here}/fluss" -name '*.sql' | wc -l | tr -d ' ')
missing=0
for f in "${here}"/fluss/log/*.sql "${here}"/fluss/pk/*.sql; do
  table="$(basename "${f}" .sql)"
  if ! grep -Eq "\|[[:space:]]*${table}[[:space:]]*\|" <<<"${output}"; then
    echo "table '${table}' is missing from SHOW TABLES" >&2
    missing=1
  fi
done
if [[ "${missing}" -ne 0 ]]; then
  exit 1
fi
echo "OK: ${expected} tables exist in database '${db}'"
