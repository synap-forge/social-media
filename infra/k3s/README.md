# Collectors on K3s (production, Tasklane #370)

The four collectors and the watchlist loader in namespace `social-media`, writing to the Fluss database `social`.
The soak run in `../k3s-soak/` is separate (namespace `collectors`, database `soak`).

## First deployment

Run from `jobs/social-media`:

```bash
schemas/apply.sh social                                 # creates the database and tables; safe to repeat
kubectl -n collectors scale deploy --all --replicas=0   # stop the soak first: one weather poller at a time
infra/k3s/deploy.sh plan
infra/k3s/deploy.sh apply
```

## Update to a new image version

1. Take the index digests from the release record: `gh run download <run> -n release-record-<version>`.
2. Put them in `collectors.yaml` and `watchlist-loader-job.yaml`.
3. `deploy.sh plan`, read the diff, then `deploy.sh apply`.

## Check

```bash
kubectl -n social-media get pods
kubectl -n social-media logs deploy/jetstream-reader --tail=20
```

Count rows in the log tables only (`social.posts`, `social.observations`, `social.alerts`, `social.quakes`): Flink
cannot read the `_latest` primary-key tables once Fluss has snapshotted them (#349). A SQL session must first set
`execution.target` and `rest.address` (see `flink-sql-fluss/session-init.sql` in `k3-platform-deploy`).

## Remove the soak

After production is checked: `kubectl delete namespace collectors`. The `soak` database stays.
