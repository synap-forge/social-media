#!/usr/bin/env bash
# Puts our released Fluss Flink connector (github.com/synap-forge/fluss/releases) into the local Maven repository as
# org.apache.fluss:fluss-flink-2.3:<release>. The release publishes it only inside its container image, so the jar is
# taken from there, by digest: the same jar the cluster loads. Needs skopeo, and access to the image on ghcr.io.
set -euo pipefail
version=1.1-jdk25.2
# Keep equal to "connector" in k3-platform-deploy/releases/platform.json.
image=ghcr.io/synap-forge/fluss-flink-connector@sha256:c58ab9c2a8bc9ef14bc69457c448ce4e4e1b39383be1e04571995562e16bdad3

work="$(mktemp -d)"; trap 'rm -rf "${work}"' EXIT
skopeo copy --override-os linux --override-arch arm64 "docker://${image}" "dir:${work}/image"
mkdir "${work}/files"
for layer in "${work}"/image/*; do
  # Layers are gzipped tars; the manifest and config are not. Only the connector folder is taken.
  tar -xzf "${layer}" -C "${work}/files" connector 2>/dev/null || true
done
jar="${work}/files/connector/fluss-flink-2.3.jar"
[[ -f "${jar}" ]] || { echo "no connector jar in ${image}" >&2; exit 1; }
mvn -q -B org.apache.maven.plugins:maven-install-plugin:3.1.4:install-file -Dfile="${jar}" \
  -DgroupId=org.apache.fluss -DartifactId=fluss-flink-2.3 -Dversion="${version}" -Dpackaging=jar
echo "installed org.apache.fluss:fluss-flink-2.3:${version}"
