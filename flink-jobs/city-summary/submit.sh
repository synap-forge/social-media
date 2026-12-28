#!/usr/bin/env bash
# Submits the streaming city summary to the Flink session cluster through the SQL gateway.
# Usage: flink-jobs/city-summary/submit.sh <source_db> <target_db> [savepoint_path]     (production: social social)
# The tables must exist (schemas/apply.sh <db>). Needs JAVA_HOME set to a Java 25 JDK, and Maven.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
src="${1:-}"; dst="${2:-}"; savepoint="${3:-}"
for db in "${src}" "${dst}"; do
  [[ "${db}" =~ ^[a-z][a-z0-9_]*$ ]] || { echo "usage: $0 <source_db> <target_db> [savepoint_path]" >&2; exit 2; }
done
[[ -z "${savepoint}" || "${savepoint}" =~ ^file:/[A-Za-z0-9_./-]+$ ]] || { echo "not a savepoint path: ${savepoint}" >&2; exit 2; }
name="city-summary-${src}-to-${dst}"

running="$(kubectl get --raw /api/v1/namespaces/flink/services/flink-session-rest:8081/proxy/jobs/overview \
  | python3 -I -c 'import json,sys; print(sum(j["name"]==sys.argv[1] and j["state"] not in ("FINISHED","CANCELED","FAILED") for j in json.load(sys.stdin)["jobs"]))' "${name}")"
[[ "${running}" == 0 ]] || { echo "${name} is already running; stop it first with stop.sh" >&2; exit 1; }

mvn -q -B -f "${here}/pom.xml" package
gateway=(kubectl -n flink exec -i deploy/flink-sql-gateway -c sql-gateway --)
"${gateway[@]}" sh -c 'cat > /tmp/city-summary.jar' <"${here}/target/city-summary.jar"

sql="$(mktemp)"; trap 'rm -f "${sql}"' EXIT
{
  echo "SET 'execution.target' = 'remote';"
  echo "SET 'rest.address' = 'flink-session-rest';"
  echo "SET 'execution.runtime-mode' = 'streaming';"
  echo "SET 'execution.checkpointing.interval' = '60s';"
  echo "SET 'parallelism.default' = '1';"
  echo "SET 'pipeline.name' = '${name}';"
  [[ -z "${savepoint}" ]] || echo "SET 'execution.state-recovery.path' = '${savepoint}';"
  echo "ADD JAR '/tmp/city-summary.jar';"
  echo "CREATE TEMPORARY FUNCTION post_words AS 'dev.synapforge.social.summary.PostWords';"
  echo "CREATE TEMPORARY FUNCTION top_terms AS 'dev.synapforge.social.summary.TopTerms';"
  echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124');"
  sed -e "s/SOURCE_DB/${src}/g" -e "s/TARGET_DB/${dst}/g" "${here}/city-summary.sql"
} >"${sql}"
output="$("${gateway[@]}" sql-client.sh gateway --endpoint http://localhost:8083 <"${sql}" 2>&1)" || { echo "${output}" >&2; exit 1; }
if grep -q '\[ERROR\]' <<<"${output}"; then
  grep -A20 '\[ERROR\]' <<<"${output}" >&2
  exit 1
fi
grep -E 'Job ID' <<<"${output}"
