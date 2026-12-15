# 0063. The box answers on port 80 and 8080 and has a unique host name

- Status: Proposed (nothing is built; the code comes with the setup track, slice 1)
- Date: 2026-12-15
- Refines: [0010](0010-debian-package-and-updates.md) (the package and its service), [0060](0060-a-box-has-a-name-and-a-first-run-setup-kept-on-the-box.md) (the box name)
- Research: `docs/project/remote-and-security-proposal-2026-12-14.md` (4.10), `docs/project/setup-track-plan-2026-12-15.md` (P6.S1.7, P6.S1.8)
- Decided by the owner on 2026-12-15: port 80 as well as 8080, with the host-name rename, in slice 1.

## Context

A phone is told to open `http://astropi.local:8080`. A port number is the first thing a first-time user mistypes, and every Pi ships with the
host name `raspberrypi`, so two boxes on one network (or one box and an unrelated Pi) answer to the same name. The wizard's own address is the
first thing a person types, so it must be short and unique.

## Decision

1. **The service binds port 80 and port 8080**, same application, no redirect. 8080 stays for every bookmark and script that exists.
   `SKYCTL_BIND` (and `--bind`) still wins: when it is set, only what it names is bound.
2. **Port 80 needs `CAP_NET_BIND_SERVICE`**, given to the service unit alone (`AmbientCapabilities=` and `CapabilityBoundingSet=` with that one
   capability); the process still runs as the `skyctl` user and nothing else becomes privileged.
3. **When port 80 is taken** (another web server on the machine, `EADDRINUSE`) or refused, the box logs one `port_fallback` line and serves on
   8080 alone. `ports` in `/api/hello` and `/api/box` lists what it actually holds, and an address the page shows carries the port only when it
   is not 80. A box never fails to start because of port 80.
4. **A unique name, with the person's consent.** If the host name is the default `raspberrypi`, or another host on the network already answers
   to it, the wizard offers `Use <name> as the network name too`, on by default in those two cases only and off otherwise. Accepting calls
   `PUT /api/box/hostname`, which renames through `org.freedesktop.hostname1` (a polkit rule added by the package allows the `skyctl` service
   user that one action). The host name is the box name made into one (lower case, letters, digits, hyphens), or `skyctl-<4 characters of
   box_id>` when the person did not choose. It is never changed without that tap and never during a recording.
5. **Discovery.** The box announces `_skyctl._tcp` and `_http._tcp` through avahi's D-Bus interface, with a TXT record of box id, version, API
   version, mode, setup state and path, and never the site, a serial number or an address. The in-process `mdns-sd` responder is used only
   where avahi's bus name is absent, never both. If avahi renamed the machine after a conflict (`astropi-2.local`), the name it holds is what
   `status.box.mdns_name` and the page show.
6. **After a rename the page reloads at the new name** and tells the person to use it from now on; the page says, before the tap, that the old
   name stops answering.

## Alternatives considered

- Port 80 only. It would break every bookmark and script at 8080, and fail on a machine where 80 is in use.
- A redirect from 80 to 8080. It needs a second listener anyway and the address bar would show the port again.
- Renaming the host name silently. The person chose it in Raspberry Pi Imager; a rename that surprises is worse than a duplicate.
- A reverse proxy (nginx, Caddy) in front. One more package and one more thing to configure, for what a capability does.

## Consequences

`http://<name>.local` works with no port on a fresh install. The unit file and the package scripts change, so the clean-container install tests
and the owner's Pi check matter more than the unit tests. A phone that cannot resolve `.local` names (an Android 11 phone, a VPN on) still needs
the IP, which the page shows beside the name. The tailnet name of the later remote-access slice is a third address, not a replacement.

## Addendum (2026-12-15): a box upgraded from an old package

Old packages wrote an active `SKYCTL_BIND=0.0.0.0:8080` (before 0.25 `RUSTFLARE_BIND`, which the 0.25 move copied to that line) into `/etc/default/skyctl`, a conffile that
`apt` keeps on an upgrade. By decision 2 an explicit `SKYCTL_BIND` wins, so such a box never took port 80. The postinst now comments that line out, once,
when it is EXACTLY `SKYCTL_BIND=0.0.0.0:8080` (spaces and quotes allowed) and is the only active bind line, with a comment saying the package did it and why; it logs one
line. Any other value (another port or address, a second line, a `RUSTFLARE_BIND`) is the person's choice and is left alone, and the marker comment keeps the
migration from running twice (a person who sets the old value again afterwards keeps it). The service is restarted by the postinst as for any upgrade.
`scripts/test-postinst-bind-migration.sh` runs the function on temporary files in CI. Not yet tried through `apt` on a real Pi.
