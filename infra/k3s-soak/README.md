# K3s soak run (Tasklane #352)

A 24-hour run of `jetstream-reader`, `alerts-reader` and `weather-poller` from the published `0.1.0` images (#346), to finish the last
step of #341 and #344. It is a test, not the demo's deployment (that decision is #347). The images are pinned by index
digest in `soak.yaml`; change them only from a release record.

Everything writes to the Fluss database **`soak`**, so `social` stays clean.

## Before you start

- The three GHCR packages must be public (an anonymous pull of `0.1.0` must answer 200), or the cluster needs an image
  pull secret. The manifests have none.
- Create the tables in a new database (needs the Flink SQL gateway and the DDL in `schemas/`):

  ```bash
  cd jobs/social-media/schemas && ./apply.sh soak
  ```

## Start

```bash
kubectl apply --dry-run=server -f jobs/social-media/infra/k3s-soak/soak.yaml   # check first, creates nothing
kubectl apply -f jobs/social-media/infra/k3s-soak/soak.yaml
kubectl -n collectors get pods -w
```

## Check (log tables only: Flink cannot read the `_latest` tables once Fluss has snapshotted them, #349)

```bash
kubectl -n collectors get pods                       # RESTARTS column
kubectl -n collectors top pods                       # memory and CPU
kubectl -n collectors logs deploy/jetstream-reader --tail=20
kubectl -n collectors port-forward deploy/jetstream-reader 18080:8080   # then: curl localhost:18080/metrics
```

Row counts: `SELECT COUNT(*) FROM soak.posts;` and the same for `soak.alerts` through the Flink SQL gateway.

Midway, restart the reader once and check that it resumes: `kubectl -n collectors rollout restart deploy/jetstream-reader`.
A restart of `alerts-reader` re-appends the last 6 hours of alerts (#351), so expect duplicate `alerts` rows after it.

## Tear down

```bash
kubectl delete namespace collectors
```

The `soak` database stays until it is dropped on purpose (`DROP DATABASE soak CASCADE`).

## Image 0.1.1: quake-poller and the watchlist loader (#369)

`quake-poller.yaml` and `watchlist-loader-job.yaml` are separate files because their images do not exist until
version 0.1.1 is published. Both carry an all-zero placeholder digest on purpose (the pod then stays in
`ImagePullBackOff`). `soak.yaml` still pins 0.1.0 for the three running services; `alerts-reader` 0.1.1 also contains the
restart fix from #351, so move the other three to 0.1.1 only after the current 24-hour run has been read out.

1. Publish: GitHub, Actions, "Collectors images", run with `image-version` 0.1.1 and `publish` ticked (from `main`).
2. Take the `index` digests from the `release-record-0.1.1` artifact and put them into the two files:

   ```bash
   cd jobs/social-media/infra/k3s-soak
   sed -i '' 's/sha256:0\{64\}/sha256:<quake-poller index digest>/' quake-poller.yaml
   sed -i '' 's/sha256:0\{64\}/sha256:<watchlist-loader index digest>/' watchlist-loader-job.yaml
   ```

   (or edit the line by hand; the digest must start with `sha256:` and have 64 hex characters).
3. Check, then apply:

   ```bash
   kubectl apply --dry-run=server -f quake-poller.yaml -f watchlist-loader-job.yaml
   kubectl apply -f quake-poller.yaml
   kubectl apply -f watchlist-loader-job.yaml
   kubectl -n collectors logs job/watchlist-loader      # expect: created=115 (first run), then 0 changes
   ```

The loader writes to the database in `collectors-common` (`soak`). Its log shows counts only. Running it again after a
change of `data/watchlist/` needs a new image version (the places are baked in); delete the finished Job first
(`kubectl -n collectors delete job watchlist-loader`).

