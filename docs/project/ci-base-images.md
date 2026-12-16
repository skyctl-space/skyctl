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

## One click, once, by the owner

A package that a workflow creates is **private** at first. In the organisation's package settings (github.com/orgs/skyctl-space/packages, each of the three
packages, Package settings, Change visibility) set it to **Public**. Until then CI jobs of this repository may still pull it with the job's token only if the
package is linked to the repository; a pull request from a fork and any anonymous pull cannot. So the step that makes `ci.yml` use these images is a second
pull request that lands only after the three packages are public: until it lands, CI keeps pulling from Docker Hub and nothing is lost.

## First time and refresh

1. Run the workflow: Actions, "Mirror the CI base images", Run workflow (or `gh workflow run mirror-ci-images.yml`). It also runs every Monday.
2. Make the three packages public (above, first time only).
3. Read the digests from the job summary of each run (`pin in ci.yml: ghcr.io/skyctl-space/ci-...@sha256:...`) and write them in the matrix of the install job in
   `ci.yml` (`{name, image}`, so the digest sits in one place). A refresh is a pull request that changes those three digests; the weekly run only keeps the
   copies fresh and does not change what CI uses until a digest is replaced.
4. Because the matrix is pinned by digest, a copy that is overwritten under `latest` cannot change a CI run by itself.
