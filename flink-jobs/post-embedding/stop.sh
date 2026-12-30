#!/usr/bin/env bash
# Stops the running embedding job with a savepoint and prints the savepoint path, to resume with submit.sh.
# Usage: flink-jobs/post-embedding/stop.sh <source_db> <target_db>
set -euo pipefail
src="${1:-}"; dst="${2:-}"
[[ -n "${src}" && -n "${dst}" ]] || { echo "usage: $0 <source_db> <target_db>" >&2; exit 2; }
rest=/api/v1/namespaces/flink/services/flink-session-rest:8081/proxy
field() { python3 -I -c "import json,sys; d=json.load(sys.stdin); $1"; }

job="$(kubectl get --raw "${rest}/jobs/overview" | field "print(' '.join(j['jid'] for j in d['jobs'] if j['name']=='post-embedding-${src}-to-${dst}' and j['state']=='RUNNING'))")"
[[ "${job}" =~ ^[0-9a-f]{32}$ ]] || { echo "expected exactly one running post-embedding-${src}-to-${dst} job, found: '${job}'" >&2; exit 1; }
trigger="$(echo '{"drain":false,"targetDirectory":"file:///opt/flink/checkpoints/savepoints"}' \
  | kubectl create --raw "${rest}/jobs/${job}/stop" -f - | field "print(d['request-id'])")"
for _ in $(seq 60); do
  result="$(kubectl get --raw "${rest}/jobs/${job}/savepoints/${trigger}" | field "
o=d.get('operation') or {}
print(d['status']['id'], o.get('location') or 'FAILED' if d['status']['id']=='COMPLETED' else '')")"
  case "${result}" in
    "COMPLETED file:"*) echo "stopped ${job}"; echo "savepoint: ${result#COMPLETED }"; exit 0 ;;
    COMPLETED*) echo "the savepoint failed; check the job in the Flink UI" >&2; exit 1 ;;
  esac
  sleep 2
done
echo "no result after 2 minutes; check the job in the Flink UI" >&2
exit 1
