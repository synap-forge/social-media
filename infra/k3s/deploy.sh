#!/usr/bin/env bash
# Deploys the collectors to namespace social-media.   Usage: deploy.sh plan|apply
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ns=social-media
apps="jetstream-reader alerts-reader weather-poller quake-poller"

# Two weather pollers would pass the Open-Meteo daily limit (about 6,670 calls each, limit 10,000).
check_soak_stopped() {
  running="$(kubectl -n collectors get deploy weather-poller --ignore-not-found -o jsonpath='{.spec.replicas}')"
  if [[ -n "${running}" && "${running}" != 0 ]]; then
    echo "the soak weather-poller is still running: kubectl -n collectors scale deploy --all --replicas=0" >&2
    return 1
  fi
}

# The Jetstream reader cannot start without it (task #401).
check_fingerprint_secret() {
  if [[ -z "$(kubectl -n "${ns}" get secret jetstream-fingerprint --ignore-not-found -o name)" ]]; then
    echo "the secret jetstream-fingerprint is missing; see infra/k3s/README.md" >&2
    return 1
  fi
}

case "${1:-}" in
  plan)
    check_soak_stopped || true
    check_fingerprint_secret || true
    if [[ -z "$(kubectl get namespace "${ns}" --ignore-not-found -o name)" ]]; then
      echo "namespace ${ns} does not exist yet; everything below will be created:"
      kubectl apply --dry-run=client -f "${here}/collectors.yaml" -f "${here}/watchlist-loader-job.yaml"
    else
      rc=0
      kubectl diff -f "${here}/collectors.yaml" || rc=$?
      [[ "${rc}" -le 1 ]] || exit "${rc}"   # 1 only means there are differences
    fi
    ;;
  apply)
    check_soak_stopped
    check_fingerprint_secret
    kubectl apply -f "${here}/collectors.yaml"
    for app in ${apps}; do kubectl -n "${ns}" rollout status "deploy/${app}" --timeout=5m; done
    kubectl -n "${ns}" delete job watchlist-loader --ignore-not-found
    kubectl apply -f "${here}/watchlist-loader-job.yaml"
    kubectl -n "${ns}" wait --for=condition=complete job/watchlist-loader --timeout=5m
    kubectl -n "${ns}" logs job/watchlist-loader
    kubectl -n "${ns}" get pods
    ;;
  *)
    echo "usage: $0 plan|apply" >&2
    exit 2
    ;;
esac
