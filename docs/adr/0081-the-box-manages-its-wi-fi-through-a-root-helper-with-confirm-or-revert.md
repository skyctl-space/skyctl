# 0081. The box manages its Wi-Fi through a root helper, with confirm or revert, and a dual mode on the Raspberry Pi only

- Status: Accepted (built: the root helper, routes, simulator and Settings section are on main; every question of the design decided by the owner on 2026-12-20; simulators only)
- Date: 2026-12-20
- Related: [0056](0056-box-level-settings-live-in-a-settings-modal-opened-from-the-header.md) (the Settings modal), [0057](0057-the-box-never-depends-on-a-connected-client.md) (the box never depends on a client), [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) to [0067](0067-the-audit-log.md) (password, roles, reset, audit), [0069](0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) (the root helper started through systemd and polkit), [0021](0021-use-profiles.md) (greyed with a reason)
- Design: [docs/project/wifi-hotspot-and-client.md](../project/wifi-hotspot-and-client.md)

## Context

In a field the box is reached over Wi-Fi: its own hotspot (`skyctl-hotspot`, a shell script run with `sudo`, one radio switched between
client and access point with a fall-back timer) or a base station such as a phone's Personal Hotspot. The owner wants both at the same
time, configured from the app, with the automatic way back after N minutes. On an iPhone hotspot `<name>.local` did not resolve and he
fixed the box's address by hand with `nmcli`.

Changing the network of a box that is reached over that network can lock its owner out in a field, with no screen and no keyboard.
The app runs as an unprivileged account; changing NetworkManager's system profiles needs root. ADR 0069 set the pattern for root work:
a helper started as a systemd template unit that a polkit rule lets the service account start, and nothing else.

Measured on the owner's Pi 5 (2026-12-20, kernel 6.18, NetworkManager 1.52): the built-in radio offers one client and one access point
on one channel (`#{ managed } <= 1, #{ AP } <= 1, ... #channels <= 1`); with the client on 2.4 GHz a virtual `ap0` hosted the hotspot
while the client kept its connection and internet; with the client on a 5 GHz radar (DFS) channel the access point was refused
(`not allowed for AP mode, flags: NO-IR RADAR`). Public reports add a firmware crash of that mode on trixie with one kind of client.

## Decision

1. **Wi-Fi control is a Settings section for any box** whose Wi-Fi NetworkManager manages (`#settings/wifi`, group *Box*), with one row in
   More's *Setup* group that opens it: the addresses of the box (each with its network, and the one this page uses), the mode of the
   one managed radio, the networks to join with a write-only password and an optional fixed address (*Always use this address here*), the hotspot
   (name, password, band, when it starts, on for a duration), the country.
2. **Dual mode** (a hotspot and a base-station connection at once) **is offered on a Raspberry Pi only**, behind a capability check the
   server computes: the device tree names a Raspberry Pi, its **one built-in radio** offers a client and an access point together, and
   the client is on a channel that allows an access point. The hotspot runs on a virtual `ap0` that the helper creates (at boot too, and
   again if it vanishes), activated only once NetworkManager lists it as disconnected, on the client's channel; the base-station connection always wins (the hotspot follows a channel change or waits), and *Lock this
   network to 2.4 GHz* is ticked by default because a radar channel cannot host the hotspot. Elsewhere dual mode is greyed
   with its reason in words, never hidden.
3. **Every change goes through a root helper**, `skyctl-wifi-helper` (a small Rust binary of its own crate), started as
   `skyctl-wifi@<verb>.service`; the polkit rule written by `skyctl-user` lets the service account start exactly those instances. Unlike
   ADR 0069's helper it reads one request file, from a tmpfs directory owned by the service account (no symlink, owner checked, size
   capped, read once and deleted, a closed schema; never a command line, path or interface name). Reads (`nmcli -t` without secrets,
   `iw`, `ip`, `rfkill`) are done by the app without root. The app never runs `nmcli` changes as itself.
4. **Confirm or revert.** Before a change that touches the live network the helper copies the keyfiles it will touch (the last known
   good), schedules the way back first (a transient systemd timer, default 5 minutes), then applies. *Keep* from any device that reaches
   the box makes the change the new last known good; no *Keep* restores it. Deadlines are monotonic and tied to the boot id, never the
   wall clock. **A reboot during a trial counts as not kept**: a oneshot that runs before NetworkManager at every boot restores the last
   known good. The hotspot's duration (on for N minutes, then off and, without dual mode, back to the network) is a separate timer.
5. **Never locked out**: the server and the helper refuse a plan that leaves no way in (no network to join, no hotspot that starts by
   itself, no Ethernet link); a rescue hotspot starts when no connection is up 90 s after boot (default on once a hotspot exists).
6. **Security**: every change has the tag `security` (Admin), takes an `Idempotency-Key` and writes an audit record (ADR 0067). Passwords
   live only in NetworkManager's root-only keyfiles; no answer, log, journal event, audit record or diagnostics file carries one, except
   the hotspot password once after it is made and on an explicit, audited Admin *Show*. Changes are refused during a recording, except
   *Keep*, *Go back*, *Turn off* and *Extend*.
7. **One radio is managed**: on a Pi the built-in one, identified by its permanent MAC, never by its interface name; every profile the
   helper writes is bound to that MAC (the virtual `ap0` by the name the helper gave it on that radio). **No USB Wi-Fi dongle is
   supported**: a second radio is listed read-only, "not used by SkyCtl", and never touched. Only keyfile profiles in `/etc/NetworkManager/system-connections` are
   changed; one made by netplan is shown read-only with its reason.
8. **No routing on the box.** A phone on the hotspot reaches only the box. The hotspot profile is `ipv4.method manual` with
   `10.42.0.1/24` and `never-default`, not NetworkManager's `shared` (which always forwards and NATs); the helper runs its own `dnsmasq`
   for that interface with no DNS server, no router and no DNS in the lease, and drops forwarded traffic to and from the hotspot
   interface in an `nftables` table of its own. An iPhone then keeps its mobile data for the internet; the page says it may show
   *No Internet Connection*, and that this is expected.
9. **`skyctl-hotspot` is retired**, removed in the release that ships the Settings section and not before. Access-point profiles it (or
   an older version) made are adopted through *Use this hotspot*, keeping their network name and password. Over ssh the helper's own
   units (`sudo systemctl start skyctl-wifi@revert.service`) and plain `nmcli` remain; there is no new command.
10. **The owner's other choices** (2026-12-20): the rescue hotspot is on by default; the confirm window is 5 minutes; the hotspot is
   2.4 GHz and WPA2 only in the first build; the country is set from the section and the hotspot is greyed until it is; no hidden
   network name; a fixed address both by *Always use this address here* and by typed fields; no "share the box's internet" switch.

## Alternatives considered

- **Grant the service account NetworkManager's polkit actions and run `nmcli` as the app**: no new root code, but the account could
  rewrite any profile (Ethernet included) with no last known good, and the way back would depend on the app being alive.
- **A USB Wi-Fi dongle for the hotspot** (no shared-channel limit, no 5 GHz restriction): the owner declined any dongle support; one
  known radio is what we build and test.
- **Keep the helper input-free like ADR 0069** (parameters in the unit's instance name): a password would appear in unit names, the
  journal and `systemctl` output.
- **A socket-activated root daemon** (a Unix socket with peer credentials): equally safe, but a long-lived root process and a second
  pattern next to ADR 0069's; the template units are already understood and tested.
- **Dual mode on every computer**: we neither know nor test other machines' radios and drivers; the control is general, the dual mode is
  where we can stand behind it.
- **Same-radio dual mode not offered at all**: the measurement shows it works on 2.4 GHz and non-radar channels; offering it with the
  channel rule and greyed reasons gives both at once on the one radio we support.
- **Fixed addresses for known phone hotspots** (an iPhone `/28` written into the app): Apple does not document it; the box freezes the
  lease the network gave instead.
- **NetworkManager's `shared` mode plus a firewall rule that drops forwarding**: no routing, but the phone would still be given a
  gateway and a DNS server that lead nowhere, so it would try to use the hotspot for the internet; `ipv4.forwarding no` (NetworkManager
  1.54) is ignored for `shared` and is not in Debian 13's 1.52 anyway.
- **Keep `skyctl-hotspot` as a wrapper over the helper**: the owner chose one way to manage Wi-Fi, the Settings section.
- **A wall-clock deadline for the revert**: a Pi without a clock battery may come back hours off after a power cut.

## Consequences

- A person can switch networks, run a hotspot and fix an address from a phone without ssh, and a mistake undoes itself.
- A phone on the hotspot has no internet through the box, by design; a phone that leaves a Wi-Fi without internet loses the box (a
  hardware row).
- A new root binary, three units (the helper, the boot check, the hotspot's DHCP), a polkit rule and a package dependency on `iw` to
  build and test (fake `nmcli`/`iw` on `PATH`, a simulator mode for the browser tests).
- Dual mode depends on the base station's channel: a 5 GHz base station is used on 2.4 GHz while dual mode is on; the page explains it
  in words, and channel changes briefly drop the hotspot's phones. With no dongle there is no other hardware to fall back to: if the
  built-in radio cannot hold dual mode for a night, the person switches between client and hotspot.
- Unverified on hardware: a phone joining the same-radio hotspot, our own `dnsmasq` there, the behaviour across a channel change and a
  reboot (the steps are in the design, 9.1), Bluetooth coexistence with the AM3 on the built-in chip, and avahi answering per interface; listed as hardware-checklist rows.

## Addendum (2026-12-21): the hotspot's dnsmasq answers the box's own names only

Decision 8 ("no routing on the box"; `port=0`, no DNS server and no DNS in the lease) stays true in what matters: a phone on the hotspot reaches only the box, and nothing is routed or forwarded. One thing changes, for the Secure address ([ADR 0085](0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md)), decided by the owner on 2026-12-21: with no internet in the field a phone cannot resolve `<id>.<dedicated-domain>`, so the helper's own `dnsmasq` for the hotspot interface becomes a DNS server for the box's own names only.

- It answers the box's own names (`<id>.<dedicated-domain>` and the IP-encoding names under it, and the box's `.local` name) with the hotspot address `10.42.0.1`, and **refuses every other query** (REFUSED, not an empty or invented answer). That includes `captive.apple.com`: the box must not look like a captive portal, so it is refused, never spoofed.
- **No forwarding and no resolv file**: `no-resolv`, no `server=` line, no upstream. `dnsmasq` listens on the hotspot interface only (`interface=`, `bind-dynamic`).
- **Still no routing**: no router (option 3 stays empty), the `nftables` table that drops forwarded traffic stays, `ipv4.never-default` stays. Only DHCP option 6 changes, to `10.42.0.1`, and only while the Secure address is turned on; with it off, the hotspot is exactly as decided before (`port=0`, no DNS in the lease).
- The helper writes the names from the box's own configuration, never from a request's free text, and validates them like every other value it takes.
- **How it is built (slice H4, tested on simulators and unit tests only, not on a Pi).** A new app verb `own-names` (in the polkit rule's list) carries up to two names; each must be exactly one lower-case label under `skyctl.link` (`validate_own_name`), so a request can never make the box answer for any other name. The helper saves them in its own root folder (`own-names.json`) and, when a hotspot is running, rewrites the DHCP/DNS configuration and restarts that one unit; a hotspot started later (at boot, by a rescue) reads the same file. With no names the configuration is the old one, byte for byte (`port=0`). With names it adds `port=53`, `domain-needed`, `dhcp-ignore-names` (a phone's own name is never answered), one `address=/<name>/10.42.0.1` per name (which also covers names under it), `dhcp-option=6,10.42.0.1`; there is still no `server=`, no router and the forwarding drop is unchanged. The app tells the helper from the Secure address task: its name while the Secure address is on, none after it is turned off or forgotten, again later after a failure, and not at all on a box that never had it. The box's `.local` name is not in this DNS: mDNS answers it.
- **Unverified on hardware**: whether iOS uses a DNS server handed out on a Wi-Fi network that has no router (it may ignore it), whether an iPhone with mobile data then resolves the name through the box or through the mobile network (either answer is `10.42.0.1` only if the relay published that address; see O3 of ADR 0085), and what the captive-portal sheet does. These are hardware-checklist rows; nothing here changes until they are run.

## Addendum (2026-12-29): the unit makes the request folder

On a SkyCtl OS box (Debian 13, package 1.0.0~beta3) the app said "Wi-Fi not available" (`error.wifi.no_run_dir`): after a normal boot `/run/skyctl-wifi-dhcp` (root's, from the same `tmpfiles.d` file) existed and `/run/skyctl-wifi` (the account's) did not. The `tmpfiles.d` file was right (checked: with the account present, `systemd-tmpfiles --create` makes it on Debian 13, systemd 257), so the account's line was skipped at that boot; the exact reason on that image was not found (not reproduced). The folder no longer depends on that one line: `skyctl.service` has `RuntimeDirectory=skyctl-wifi`, `RuntimeDirectoryMode=0700` and `RuntimeDirectoryPreserve=yes`, so systemd, as root, creates it for whatever `User=` the unit has (also after `skyctl-user pi`, which changes it by a drop-in) before the app starts, and sets the owner again at every start. The trust model is unchanged: root sets the owner, the helper trusts it, mode 0700. The `tmpfiles.d` line stays (it also makes the folder before the app starts, for the helper's boot units). Not run on hardware.

Second cause, found the same day: `helper::Real::detect()` decided once, when the app started, whether the request folder existed, and a missing folder made the backend `none` (`Absent`) until the next restart, although `Real::unavailable()` already looks again at every call. Now only a missing helper is settled at start; the folder is checked at every call, so a folder that appears late (or is made by hand) makes Wi-Fi available without a restart.
