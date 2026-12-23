#!/usr/bin/env bash
# Builds the gap scorer and schedules it on K3s (namespace flink).
# Usage: flink-jobs/gap-scorer/job.sh plan|apply|once <source_db> <target_db>     (production: social social)
#   plan   show what apply would change
#   apply  create or update the hourly CronJob
#   once   run it one time as a throwaway Job (its own ConfigMap), wait, print the log and remove both
# The target table must exist (schemas/apply.sh <target_db>). Needs JAVA_HOME set to a Java 25 JDK, and Maven.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
mode="${1:-}"; src="${2:-}"; dst="${3:-}"
usage() { echo "usage: $0 plan|apply|once <source_db> <target_db>" >&2; exit 2; }
[[ "${mode}" =~ ^(plan|apply|once)$ ]] || usage
for db in "${src}" "${dst}"; do [[ "${db}" =~ ^[a-z][a-z0-9_]*$ ]] || usage; done

mvn -q -B -f "${here}/pom.xml" package
gateway() { kubectl -n flink get deploy flink-sql-gateway -o jsonpath="{.spec.template.spec.$1[0].image}"; }
flink="$(gateway containers)"; connector="$(gateway initContainers)"
for image in "${flink}" "${connector}"; do
  [[ "${image}" == *@sha256:* ]] || { echo "image is not pinned by digest: ${image}" >&2; exit 1; }
done
name=gap-scorer
[[ "${mode}" == once ]] && name="gap-scorer-once-$(date +%s)"

manifests() {
  kubectl -n flink create configmap "${name}" --from-file="${here}/target/gap-scorer.jar" --dry-run=client -o yaml
  echo '---'
  sed -e "s|CONNECTOR_IMAGE|${connector}|" -e "s|FLINK_IMAGE|${flink}|" -e "s/SOURCE_DB/${src}/g" -e "s/TARGET_DB/${dst}/g" \
      -e "s/name: gap-scorer$/name: ${name}/" "${here}/cronjob.yaml"
}

case "${mode}" in
  plan) manifests | kubectl diff -f - || [[ $? -eq 1 ]] ;;
  apply) manifests | kubectl apply -f - ;;
  once)
    # A suspended copy of the CronJob is the template for one Job; everything made here is removed on exit.
    trap 'kubectl -n flink delete job,cronjob,configmap "${name}" --ignore-not-found >/dev/null' EXIT
    manifests | sed 's/^  schedule: .*/&\n  suspend: true/' | kubectl apply -f - >/dev/null
    kubectl -n flink create job "${name}" --from="cronjob/${name}" >/dev/null
    if ! kubectl -n flink wait --for=condition=complete "job/${name}" --timeout=5m >/dev/null; then
      kubectl -n flink logs "job/${name}" --tail=80 >&2; exit 1
    fi
    kubectl -n flink logs "job/${name}" --tail=15
    ;;
esac
