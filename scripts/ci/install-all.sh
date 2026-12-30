#!/usr/bin/env bash
# Runs scripts/ci/install-test.sh in each of the clean images, one after the other, and says which failed at the end (every image runs, as the three jobs it
# replaces did). The images are mirrored to ghcr.io by mirror-ci-images.yml and pinned here by digest (docs/project/ci-base-images.md: how to refresh).
# Needs docker, the repository as the current directory and the package in ./dist. env: CI_EVENT (the workflow's event name)
set -u
images=(
  "debian:12 ghcr.io/skyctl-space/ci-debian-12@sha256:bcaa875e17c4f1b71b5713e1ae5ae9ae71d1c4613ddd356fce7a6f5c27b6a82e"
  "ubuntu:22.04 ghcr.io/skyctl-space/ci-ubuntu-22-04@sha256:9040fa528ca1bf83869d9572c53fa2047335e980ac5606774b369d3363d97591"
  "ubuntu:24.04 ghcr.io/skyctl-space/ci-ubuntu-24-04@sha256:2cdbdced2e493da98397988c0b9d4da21e8d4e4294a9bda51ee17d2df95e246a"
)
failed=""
for entry in "${images[@]}"; do
  name="${entry%% *}"; image="${entry#* }"
  docker run --rm -e CI_EVENT="${CI_EVENT:-push}" -v "$PWD":/w -w /w "$image" bash scripts/ci/install-test.sh
  rc=$?
  if [ "$rc" != 0 ]; then echo "::error::the install tests failed on $name"; failed="$failed $name"; fi
done
if [ -n "$failed" ]; then echo "failed on:$failed"; exit 1; fi
echo "the install tests passed on every image"
