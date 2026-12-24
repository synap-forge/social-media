#!/usr/bin/env bash
# Deploys the dashboard server and its public route.   Usage: dashboard.sh plan|apply
# Needs the collectors deployed first (namespace and ConfigMap) and a published server image.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ns=social-media
manifest="${here}/dashboard.yaml"
ingress="${here}/ingress.yaml"

case "${1:-}" in
  plan)
    rc=0
    kubectl diff -f "${manifest}" -f "${ingress}" || rc=$?
    [[ "${rc}" -le 1 ]] || exit "${rc}" # 1 only means there are differences
    ;;
  apply)
    if grep -q REPLACE_WITH_RELEASE_DIGEST "${manifest}"; then
      echo "put the dashboard-server digest from the image release record into dashboard.yaml first" >&2
      exit 1
    fi
    kubectl apply -f "${manifest}"
    kubectl -n "${ns}" rollout status deploy/dashboard-server --timeout=5m
    kubectl apply -f "${ingress}"
    kubectl -n "${ns}" get pods,ingress
    ;;
  *)
    echo "usage: $0 plan|apply" >&2
    exit 2
    ;;
esac
