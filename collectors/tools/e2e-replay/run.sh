#!/usr/bin/env bash
# End-to-end test of the collector path on the K3s cluster: recorded inputs -> the real collector binaries -> Fluss ->
# Flink SQL, plus the privacy check on every table and every log.
#
# Usage (from jobs/social-media/collectors):
#   tools/e2e-replay/run.sh [--skip-build] [--keep]
#
# What it does:
#   1. builds linux/arm64 binaries with Podman (unless --skip-build) into target-linux/
#   2. creates the Fluss database e2e (schemas/apply.sh e2e) and a scratch pod in the fluss namespace
#   3. runs `e2e-replay` in the pod: mock Jetstream, CAP and Open-Meteo servers feed the real jetstream-reader,
#      alerts-reader and weather-poller, which write into e2e.*; it writes expected.json and canaries.txt
#   4. reads the tables back through the Flink SQL gateway and compares them with expected.json
#   5. searches every table and every log for the canaries (a DID, a record key, a content id, a handle and the text
#      of every post); any hit fails the test
#   6. drops the database and deletes the pod (unless --keep)
#
# It needs a kubectl context for the cluster, Podman (for the build) and python3. It deploys nothing: the pod and the
# database are scratch and are removed at the end. Fluss is not reachable from outside the cluster, so the replay runs
# in the pod.
set -euo pipefail

here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
collectors="$(cd "${here}/../.." && pwd)"
social="$(cd "${collectors}/.." && pwd)"
db="e2e"
pod="e2e-replay"
bootstrap="coordinator-server-hs.fluss.svc.cluster.local:9124"
skip_build=0
keep=0
for arg in "$@"; do
  case "${arg}" in
    --skip-build) skip_build=1 ;;
    --keep) keep=1 ;;
    *) echo "unknown option ${arg}" >&2; exit 2 ;;
  esac
done

status=0
out="$(mktemp -d)"
cleanup() {
  if [[ "${keep}" -eq 0 ]]; then
    kubectl -n fluss delete pod "${pod}" --wait=false >/dev/null 2>&1 || true
    drop="$(mktemp)"
    {
      echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='${bootstrap}');"
      echo "USE CATALOG fluss;"
      echo "DROP DATABASE IF EXISTS ${db} CASCADE;"
    } >"${drop}"
    kubectl -n flink exec -i deploy/flink-sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${drop}" >/dev/null 2>&1 || true
    rm -f "${drop}"
  fi
}
trap cleanup EXIT

if [[ "${skip_build}" -eq 0 ]]; then
  echo "== building linux/arm64 binaries with Podman"
  podman machine start >/dev/null 2>&1 || true
  (cd "${collectors}" && podman run --rm --platform linux/arm64 -v "${PWD}:/work" -w /work \
    -e CARGO_TARGET_DIR=/work/target-linux docker.io/library/rust:1-bookworm \
    cargo build --release -p jetstream-reader -p alerts-reader -p weather-poller -p e2e-replay)
  podman machine stop >/dev/null 2>&1 || true
fi
bins="${collectors}/target-linux/release"
for b in jetstream-reader alerts-reader weather-poller e2e-replay; do
  [[ -x "${bins}/${b}" ]] || { echo "missing ${bins}/${b}; run without --skip-build" >&2; exit 1; }
done

echo "== creating the database ${db} and the scratch pod"
"${social}/schemas/apply.sh" "${db}"
kubectl -n fluss delete pod "${pod}" --ignore-not-found --wait=true >/dev/null
kubectl -n fluss run "${pod}" --image=docker.io/library/debian:bookworm-slim --restart=Never --command -- sleep 1800 >/dev/null
kubectl -n fluss wait --for=condition=Ready "pod/${pod}" --timeout=180s >/dev/null
kubectl -n fluss exec "${pod}" -- mkdir -p /tmp/e2e/bin /tmp/e2e/out
for b in jetstream-reader alerts-reader weather-poller e2e-replay; do
  kubectl -n fluss cp "${bins}/${b}" "${pod}:/tmp/e2e/bin/${b}"
done
kubectl -n fluss cp "${collectors}/fixtures" "${pod}:/tmp/e2e/fixtures"
kubectl -n fluss exec "${pod}" -- chmod +x /tmp/e2e/bin/jetstream-reader /tmp/e2e/bin/alerts-reader /tmp/e2e/bin/weather-poller /tmp/e2e/bin/e2e-replay

echo "== replaying the fixtures through the real binaries"
kubectl -n fluss exec "${pod}" -- env BIN_DIR=/tmp/e2e/bin DATA_DIR=/tmp/e2e/fixtures/data FIXTURES=/tmp/e2e/fixtures \
  OUT_DIR=/tmp/e2e/out FLUSS_BOOTSTRAP="${bootstrap}" FLUSS_DATABASE="${db}" /tmp/e2e/bin/e2e-replay
for f in expected.json canaries.txt texts.txt jetstream-reader.log alerts-reader.log weather-poller.log; do
  kubectl -n fluss cp "${pod}:/tmp/e2e/out/${f}" "${out}/${f}"
done

echo "== reading the tables back through Flink SQL"
sql="${out}/read.sql"
{
  echo "SET 'sql-client.execution.result-mode' = 'tableau';"
  echo "SET 'execution.target' = 'remote';"
  echo "SET 'rest.address' = 'flink-session-rest';"
  echo "SET 'rest.port' = '8081';"
  echo "SET 'execution.runtime-mode' = 'batch';"
  echo "CREATE CATALOG fluss WITH ('type'='fluss','bootstrap.servers'='${bootstrap}');"
  echo "USE CATALOG fluss;"
  echo "SELECT author_key, post_key FROM ${db}.bsky_posts LIMIT 1000;"
  echo "SELECT post_key FROM ${db}.bsky_post_deletes;"
  echo "SELECT author_key FROM ${db}.bsky_account_deletes;"
  echo "SELECT COUNT(*) AS n FROM ${db}.observations;"
  echo "SELECT COUNT(*) AS n FROM ${db}.alerts;"
} >"${sql}"
kubectl -n flink exec -i deploy/flink-sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${sql}" >"${out}/read.txt" 2>&1 || true

# Every table, in full, for the privacy search. A primary-key table that Fluss has already snapshotted cannot be read
# from Flink (task #349); that is reported, not hidden.
all="${out}/all-tables.txt"
: >"${all}"
unreadable=""
for t in bsky_posts bsky_post_deletes bsky_account_deletes observations alerts quakes alerts_latest observations_latest quakes_latest cursors watchlist; do
  one="${out}/dump-${t}.sql"
  {
    head -7 "${sql}"
    echo "SELECT * FROM ${db}.${t}$([[ "${t}" == bsky_posts ]] && echo " LIMIT 1000");"
  } >"${one}"
  res="$(kubectl -n flink exec -i deploy/flink-sql-gateway -- sql-client.sh gateway --endpoint http://localhost:8083 <"${one}" 2>&1 || true)"
  if grep -q '\[ERROR\]' <<<"${res}"; then
    unreadable="${unreadable} ${t}"
    echo "!! ${t}: not readable: $(grep -m1 -A2 '\[ERROR\]' <<<"${res}" | tr '\n' ' ' | cut -c1-200)"
  fi
  [[ "${t}" == bsky_posts ]] && { echo "${res}" >"${out}/bsky_posts.txt"; continue; }
  echo "--- ${t}" >>"${all}"
  echo "${res}" >>"${all}"
done

python3 -I - "${out}" "${unreadable}" <<'PY' || status=$?
import json, re, sys
out, unreadable = sys.argv[1], sys.argv[2].split()
expected = json.load(open(f"{out}/expected.json"))
read = open(f"{out}/read.txt").read()
failures = []

# The five result tables of read.sql, in order. A table has a header row and one or more data rows.
blocks = re.findall(r"\+[-+]+\+\n(.*?)\n\+[-+]+\+\n(.*?)\n\+[-+]+\+", read, re.S)
if len(blocks) < 5:
    failures.append(f"expected 5 result tables in the read-back, found {len(blocks)}; first lines: {read[:300]!r}")
else:
    def data(block):
        return [[c.strip() for c in l.strip().strip("|").split("|")] for l in block[1].splitlines() if l.startswith("|")]
    got = {
        "bsky_posts": len(data(blocks[0])),
        "post_deletes": len(data(blocks[1])),
        "account_deletes": len(data(blocks[2])),
        "observation_rows": int(data(blocks[3])[0][0]),
        "alert_rows": int(data(blocks[4])[0][0]),
    }
    for name, n in got.items():
        if n != expected[name]:
            failures.append(f"{name}: {n} rows, expected {expected[name]}")
    print("rows:", got)

# Privacy: no identity canary in any table or log; post text only in bsky_posts.
canaries = [l for l in open(f"{out}/canaries.txt").read().splitlines() if l]
texts = [l for l in open(f"{out}/texts.txt").read().splitlines() if l]
elsewhere = open(f"{out}/all-tables.txt").read()
for name in ("jetstream-reader", "alerts-reader", "weather-poller"):
    elsewhere += "\n" + open(f"{out}/{name}.log").read()
posts_table = open(f"{out}/bsky_posts.txt").read()
leaks = [c for c in canaries if c in elsewhere or c in posts_table] + [t for t in texts if t in elsewhere]
if leaks:
    failures.append(f"{len(leaks)} canary strings found where they must not be (first has {len(leaks[0])} characters)")
else:
    print(f"privacy: {len(canaries)} identity canaries in no table or log; {len(texts)} post texts only in bsky_posts")
if unreadable:
    print("note: not readable through Flink SQL (see task #349):", ", ".join(unreadable))
    bad = [t for t in unreadable if t not in ("alerts_latest", "observations_latest", "quakes_latest", "cursors", "watchlist")]
    if bad:
        failures.append(f"log tables not readable: {bad}")
if failures:
    print("FAILED:")
    for f in failures:
        print(" -", f)
    sys.exit(1)
print("PASSED")
PY
echo "outputs kept in ${out} (read.txt, all-tables.txt, the three logs)"
exit "${status}"
