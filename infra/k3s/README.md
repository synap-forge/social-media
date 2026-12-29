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

## Dashboard server and public API

Public address: `https://api.cognitivebridge.ai/dashboard` (routes under `/api`), on the cluster's Traefik, ports
already open. It is the web Worker's `API_ORIGIN` and the desktop app's `DASHBOARD_URL`.

1. Point `api.cognitivebridge.ai` at the cluster's public addresses in DNS (`kubectl -n kube-system get svc traefik`).
   The certificate comes from the `letsencrypt-prod` issuer and needs that record.
2. Publish the images (workflow "Collectors images"; `bins` takes `all` or names such as `dashboard-server`) and put the `dashboard-server` index digest in `dashboard.yaml`.
3. `infra/k3s/dashboard.sh plan`, read it, then `infra/k3s/dashboard.sh apply`.

Roll back with `kubectl -n social-media rollout undo deploy/dashboard-server`, then put the previous digest back in
`dashboard.yaml`. To close public access: `kubectl delete -f infra/k3s/ingress.yaml`.

### Other services on api.cognitivebridge.ai

- Take your own first path segment (`/<service>/...`) and strip it with your own middleware.
- Leave out `tls` and the cert-manager annotation: the dashboard's Ingress owns the certificate. Removing that Ingress
  removes the certificate from all of them, so once a second service arrives, move the certificate to the platform
  repository (`k3-platform-deploy/cluster/base`).

## The fingerprint secret

The Jetstream reader stores authors and posts only as fingerprints made with a secret key. Create it once, before the
first deployment, and keep it: with a new key, later deletions no longer match earlier posts.

```bash
kubectl -n social-media create secret generic jetstream-fingerprint --from-literal=key="$(openssl rand -hex 32)"
```

The reader collects post text from the moment it starts. Deploy it only after the privacy page, the contact address and
the terms check of task #399 are done.
