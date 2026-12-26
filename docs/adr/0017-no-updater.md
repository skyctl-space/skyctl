# 0017. No updater: debs and the signed apt repository

- Status: Accepted
- Date: 2026-11-22

## Context

[ADR 0010](0010-debian-package-and-updates.md) added `rustflare-update`, a script (with a systemd service and timer) that read the latest GitHub release, verified its SHA-256 from the same release and installed the package. It was one more program to maintain and to document, it duplicated what `apt` does, and a checksum published next to the file it protects does not defend against a compromised release. The signed apt repository ([apt-repository.md](../project/apt-repository.md)) already gives `apt upgrade` with signature verification.

## Decision

Remove `rustflare-update`, its service and timer, the `RUSTFLARE_REPO` and `RUSTFLARE_GITHUB_TOKEN` settings and the mock release server. RustFlare is distributed as:

- the arm64 `.deb` and `SHA256SUMS` attached to each GitHub release (install with `sudo apt install ./file.deb`), and
- the signed apt repository (`apt upgrade`).

Nothing on the Pi checks for or installs updates by itself.

## Consequences

- Less to maintain and nothing running on a timer on an observing machine.
- Pis that had the updater lose the command when they install the next package (the package no longer ships it); an enabled `rustflare-update.timer` goes with it.
- Updating needs a person or `apt upgrade`. Development builds still go through `scripts/pi-deploy.sh`.

## Addendum 2026-12-24: the Windows app offers updates

This ADR is about the Linux box, where nothing changes. The experimental Windows app ([windows-app.md](../project/windows-app.md), [ADR 0094](0094-windows-is-experimental-and-never-costs-linux.md)) uses Tauri's updater: it looks at most once a day, installs only on the person's click while the server is idle, and accepts only an installer signed with the project's update key. A build made without the key has no updater.

## Addendum 2026-12-25: the macOS app offers updates the same way

The experimental macOS app ([macos-app.md](../project/macos-app.md)) uses the same updater with the same rules and the same update key; it reads its own file, `latest-macos.json`, so that neither app's release can break the other's updates.
