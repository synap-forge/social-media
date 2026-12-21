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
