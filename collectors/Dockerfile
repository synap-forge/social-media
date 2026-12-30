# One image per collector binary. Build from jobs/social-media (the data files live next to collectors/):
#
#   docker build -f collectors/Dockerfile --build-arg BIN=jetstream-reader -t jetstream-reader:dev .
#
# BIN is one of: jetstream-reader, alerts-reader, weather-poller, quake-poller, dashboard-server.
# The binary is static (musl), runs as a non-root user and works with a read-only root file system: it writes nothing
# to disk (the Fluss cursor store is the default; CURSOR_STORE=file needs a writable STATE_DIR).
# Both base images are pinned by digest of their multi-arch index (linux/amd64 and linux/arm64). Build natively on
# each architecture (the workflow uses one runner per platform) and join the results into an index.

ARG RUST_IMAGE=docker.io/library/rust:1.100.1-bookworm@sha256:ee8a3230f0354f37138a93947f3e75893448215e160623e125340aa2da114b1d
ARG RUNTIME_IMAGE=gcr.io/distroless/static-debian12:nonroot@sha256:afa5c872c891853ca7fcf1f12c3edb23f7eeef36189728842dd51042ff57f7ab
ARG PYTHON_IMAGE=docker.io/library/python:3.12-slim-bookworm@sha256:632b142d1919e68b62ff253ce73cec78dc0ea7ae7809f096f50e36311ac3d0b2

# The search model, for dashboard-server only: the published model at the revision export_embedder.py names, exported
# here so that no model file is kept in Git. The other binaries get an empty folder.
FROM ${PYTHON_IMAGE} AS model
ARG BIN
WORKDIR /export
COPY training/export_embedder.py .
RUN set -eux; \
    mkdir -p /model; \
    if [ "${BIN}" = dashboard-server ]; then \
      pip install --no-cache-dir --index-url https://download.pytorch.org/whl/cpu torch==2.16.0; \
      pip install --no-cache-dir transformers==5.27.1 onnx==1.24.0 onnxruntime==1.32.0 sentencepiece==0.2.3; \
      python export_embedder.py /export/all; \
      cp /export/all/query.int8.onnx /export/all/tokenizer.json /model/; \
    fi

FROM ${RUST_IMAGE} AS build
ARG BIN
RUN test -n "${BIN}" || (echo "pass --build-arg BIN=<binary name>" >&2; exit 1)
RUN apt-get update \
 && apt-get install -y --no-install-recommends musl-tools \
 && rm -rf /var/lib/apt/lists/*
WORKDIR /src
COPY collectors/Cargo.toml collectors/Cargo.lock collectors/rust-toolchain.toml ./
COPY collectors/crates crates
COPY collectors/bins bins
COPY collectors/tools tools
RUN set -eux; \
    case "$(uname -m)" in \
      x86_64) target=x86_64-unknown-linux-musl ;; \
      aarch64) target=aarch64-unknown-linux-musl ;; \
      *) echo "unsupported architecture $(uname -m)" >&2; exit 1 ;; \
    esac; \
    rustup target add "${target}"; \
    cargo build --release --locked --target "${target}" -p "${BIN}"; \
    cp "target/${target}/release/${BIN}" /collector

FROM ${RUNTIME_IMAGE}
# Places, keywords and thresholds are versioned with the image; DATA_DIR can point at a mounted copy instead.
COPY data/watchlist /data/watchlist
COPY data/keywords /data/keywords
COPY data/thresholds /data/thresholds
COPY --from=build /collector /collector
COPY --from=model /model /model
ENV DATA_DIR=/data MODEL_DIR=/model
USER 65532:65532
EXPOSE 8080
ENTRYPOINT ["/collector"]
