#!/usr/bin/env bash
# Submits the streaming category job (DataStream + Flink Agents) to the Flink session cluster.
# Usage: flink-jobs/post-category/submit.sh <source_db> <target_db> [savepoint_path]     (production: social social)
# Needs: the post_labels table (schemas/apply.sh <db>), the trained model in training/out, JAVA_HOME set to a Java 25
# JDK, Maven, and once per machine fluss-connector.sh. The session needs --add-exports=java.base/jdk.internal.vm=ALL-UNNAMED
# and enough TaskManager memory for the model; the jar carries everything else.
set -euo pipefail
here="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
src="${1:-}"; dst="${2:-}"; savepoint="${3:-}"
for db in "${src}" "${dst}"; do
  [[ "${db}" =~ ^[a-z][a-z0-9_]*$ ]] || { echo "usage: $0 <source_db> <target_db> [savepoint_path]" >&2; exit 2; }
done
[[ -z "${savepoint}" || "${savepoint}" =~ ^file:/[A-Za-z0-9_./-]+$ ]] || { echo "not a savepoint path: ${savepoint}" >&2; exit 2; }
name="post-category-${src}-to-${dst}"

running="$(kubectl get --raw /api/v1/namespaces/flink/services/flink-session-rest:8081/proxy/jobs/overview \
  | python3 -I -c 'import json,sys; print(sum(j["name"]==sys.argv[1] and j["state"] not in ("FINISHED","CANCELED","FAILED") for j in json.load(sys.stdin)["jobs"]))' "${name}")"
[[ "${running}" == 0 ]] || { echo "${name} is already running; stop it first with stop.sh" >&2; exit 1; }

# The model is not in Git. Without it Maven would still build a jar, and the job would fail at its first post.
for f in model.int8.onnx tokenizer.json; do
  [[ -f "${here}/../../training/out/${f}" ]] || { echo "no training/out/${f}: run training/train.py, then parity.py" >&2; exit 1; }
done
mvn -q -B -f "${here}/pom.xml" package
jobmanager=(kubectl -n flink exec -i deploy/flink-session -c flink-main-container --)
"${jobmanager[@]}" sh -c 'cat > /tmp/post-category.jar' <"${here}/target/post-category.jar"
# "remote" goes straight to the session's REST port. The default target asks the Kubernetes API for the service, which the
# flink service account may not read.
# The client shares the JobManager's memory limit, so its heap is capped.
"${jobmanager[@]}" env JVM_ARGS=-Xmx256m flink run -t remote -Drest.address=flink-session-rest -d ${savepoint:+-s "${savepoint}"} -c dev.synapforge.social.category.PostCategoryJob \
  /tmp/post-category.jar "${src}" "${dst}"
