# CI base images on ghcr.io

## What

The job "Install the amd64 package" in `.github/workflows/ci.yml` runs in clean Debian 12, Ubuntu 22.04 and Ubuntu 24.04 containers. The workflow
`.github/workflows/mirror-ci-images.yml` copies those three images (linux/amd64 only) from Docker Hub, by digest, to:

- `ghcr.io/skyctl-space/ci-debian-12`
- `ghcr.io/skyctl-space/ci-ubuntu-22-04`
- `ghcr.io/skyctl-space/ci-ubuntu-24-04`

Each gets two tags, `<YYYY-MM-DD>` and `latest`. The images are the unchanged base images: nothing is added, so the install test still proves a clean
install (curl, git and the package's dependencies come from apt inside the job).

## Why

Docker Hub rate-limits and has outages, and every run pulled three images from it. ghcr.io is next to the runners and needs no login for a public package.
(apt mirrors are a separate cause of flakes: `scripts/ci/apt-retry.sh` retries those.)

## Public packages

A package that a workflow creates is private at first. The three packages were set to **Public** once in the organisation's package settings
(github.com/orgs/skyctl-space/packages, Package settings, Change visibility), so pull requests from forks and anonymous pulls work. A new package
would need the same click.

## Where the pins live

The install job runs `scripts/ci/install-all.sh`, whose list of `name image` pairs holds each `ghcr.io/skyctl-space/ci-...@sha256:...`; the update-helper job
(`update-apt`) names the Ubuntu 24.04 one in `.github/workflows/ci.yml`. The digest sits there and nowhere else. A copy that is overwritten under `latest` cannot change a CI run by itself.

## Refresh

1. Run the workflow: Actions, "Mirror the CI base images", Run workflow (or `gh workflow run mirror-ci-images.yml`). It also runs every Monday to keep the
   copies fresh; that changes nothing CI uses.
2. Read the new digests from the job summaries (`pin in ci.yml: ghcr.io/skyctl-space/ci-...@sha256:...`; the source digest of Docker Hub is logged too).
3. One pull request replaces the digests in `scripts/ci/install-all.sh` (and the one in the `update-apt` job). The install job is its test.

The first mirror was run on 2026-12-16 and the three packages are public.

## apt

`scripts/ci/apt-retry.sh` retries apt on a mirror or network message only (see its header); the install job, the jobs that install libclang, `release.yml`
and `apt-repo.yml` use it (`sudo scripts/ci/apt-retry.sh install ...` on a runner). `scripts/ci/test-apt-retry.sh` tests it.
