#!/usr/bin/env bash
# The baseline scorer: a Flink batch job run through the SQL gateway.
# Usage: flink-jobs/baseline/job.sh run|plan|apply <source_db> <target_db>     (production: social social)
#   run    score once, now
#   plan   show what apply would change
#   apply  create the hourly CronJob (namespace flink)
# The target table must exist (schemas/apply.sh <target_db>). OUTPUT_HOURS (default 48) is how far back rows are written.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mode="${1:-}"; src="${2:-}"; dst="${3:-}"; hours="${OUTPUT_HOURS:-48}"
usage() { echo "usage: $0 run|plan|apply <source_db> <target_db>" >&2; exit 2; }
for db in "${src}" "${dst}"; do [[ "${db}" =~ ^[a-z][a-z0-9_]*$ ]] || usage; done
[[ "${hours}" =~ ^[0-9]{1,4}$ ]] || usage

render() {
  echo "SET 'execution.target' = 'remote';"
  echo "SET 'rest.address' = 'flink-session-rest';"
  echo "SET 'execution.runtime-mode' = 'batch';"
  echo "SET 'table.local-time-zone' = 'UTC';"
  echo "SET 'table.dml-sync' = 'true';"
  echo "SET 'execution.batch-shuffle-mode' = 'ALL_EXCHANGES_PIPELINED';"
  echo "SET 'jobmanager.scheduler' = 'default';"
  echo "SET 'parallelism.default' = '1';"
  echo "SET 'pipeline.name' = 'baseline-${src}-to-${dst}';"
  echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='coordinator-server-hs.fluss.svc.cluster.local:9124');"
  sed -e "s/SOURCE_DB/${src}/g" -e "s/TARGET_DB/${dst}/g" -e "s/OUTPUT_HOURS/${hours}/g" "${here}/score.sql"
}

sql="$(mktemp)"; trap 'rm -f "${sql}"' EXIT
render >"${sql}"
case "${mode}" in
  run)
    output="$(kubectl -n flink exec -i deploy/flink-sql-gateway -c sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${sql}" 2>&1)" || { echo "${output}" >&2; exit 1; }
    if grep -q '\[ERROR\]' <<<"${output}"; then grep -A25 '\[ERROR\]' <<<"${output}" >&2; exit 1; fi
    echo "scored ${src} into ${dst}"
    ;;
  plan|apply)
    image="$(kubectl -n flink get deploy flink-sql-gateway -o jsonpath='{.spec.template.spec.containers[0].image}')"
    [[ "${image}" == *@sha256:* ]] || { echo "gateway image is not pinned by digest: ${image}" >&2; exit 1; }
    manifests() {
      kubectl -n flink create configmap baseline-scorer --from-file=score.sql="${sql}" --dry-run=client -o yaml
      echo '---'
      sed "s|FLINK_IMAGE|${image}|" "${here}/cronjob.yaml"
    }
    if [[ "${mode}" == plan ]]; then manifests | kubectl diff -f - || [[ $? -eq 1 ]]; else manifests | kubectl apply -f -; fi
    ;;
  *) usage ;;
esac
