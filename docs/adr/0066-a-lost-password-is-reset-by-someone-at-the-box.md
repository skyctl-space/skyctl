# 0066. A lost password is reset by someone at the box

- Status: Proposed (nothing is built; the code comes with the setup track, slice 2)
- Date: 2026-12-15
- Related: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) (the password), [0067](0067-the-audit-log.md) (audit)

## Context

The box has no e-mail, no account with the project and often no internet. Its owner will forget the password. A reset must not be
something a person on the same Wi-Fi, or anyone on the internet once remote access is on, can do. What proves the right to reset is being
at the box: a shell on it (a keyboard, or SSH, which needs the box's own account) or the card in your hand.

## Decision

1. **The command, first, on every box.** `sudo skyctl-server --reset-password` (root, so it needs the box's own account) writes
   `/var/lib/skyctl/reset-code.json` (owned by `skyctl`, 0600, the hash of a code and its expiry) and prints the code. The code is valid
   15 minutes and works once: the sign-in page's `Forgot the password?` accepts it in `PUT /api/auth/password {reset_code, new}`. It works
   over SSH, on a Pi and on an x86-64 mini PC alike.
2. **On a Pi, a file on the boot partition.** An empty file named `skyctl-reset` in the card's boot folder (`/boot/firmware/`), put there
   from any computer, resets at the next start. A root oneshot unit, `skyctl-reset.service` (`Before=skyctl.service`,
   `ConditionPathExists=/boot/firmware/skyctl-reset`), handles it, because the service user cannot delete a file on that partition: it
   moves the file away first (so a failure never loops), then resets.
3. **What a reset erases.** The code (once the new password is set) and the boot file both revoke every session and token. The boot file
   also clears the password, so the box is open again with the chip of ADR 0064 showing, and clears the tailnet identity mappings and
   `tailscale serve` (`tailscale serve reset` when Tailscale is installed), so no remote path survives with the old grants. The code path
   sets the new password at once and clears the same remote state. The code is consumed only after the new password is hashed and stored:
   a busy or failed save leaves the code usable. `SKYCTL_PASSWORD` is not imported again after a reset (ADR 0064, the import marker), so
   a reset meant to open the box, or to get rid of a known password, never brings the old one back.
4. **Root does as little as possible.** Both commands do only the root parts as root (moving the boot file away, `tailscale serve
   reset`); then they drop to the uid and gid of the state folder's owner (supplementary groups cleared) before opening any file in
   `/var/lib/skyctl/`, so they never hand a file to the service account or write through a link planted there. Files in that folder are
   opened without following symbolic links, and temporary files are created new under a random name. The unit runs with
   `ProtectHome=yes`, `PrivateTmp=yes` and `NoNewPrivileges=yes`.
5. **What a reset never touches.** Recordings, calibration masters, settings in `skyctl.json`, the box's name and id, and the Tailscale
   connection itself: neither path runs `tailscale down` or `tailscale logout`, because that would cut an SSH session that came over the
   tailnet, the one way back to a remote box.
6. **It is recorded.** The audit log (ADR 0067) gets `security.reset_code_issued` (when the command runs), `security.reset_by_code` or
   `security.reset_by_file`, with what was revoked (counts, never secrets). The journal gets the one-line mirror.

## Alternatives considered

- A reset by e-mail or a project-hosted account. No mail, no account, often no internet; and a central account would be a target.
- A hardware button. A Pi has none that every owner can find; an x86 box has none we control.
- Holding a recovery key printed at setup. People lose it, and a photo of it on the phone is as good as the password.
- Letting the reset run `tailscale down` to be safe. It would lock out an owner who reached the box over the tailnet.

## Consequences

An owner who can reach a shell, or take out the card, is never locked out; someone on the network alone cannot reset. Slice 3's guide
says, before the owner leaves a box for remote use, that the reset over the tailnet needs SSH to work. A box without a reachable shell and
without a boot partition (an x86 box with no keyboard) can only be reset by attaching one. The boot-file path is readable by anyone who
holds the card, and that is the point: holding the card already means holding the box.
