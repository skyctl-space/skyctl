# 0069. Remote access is Tailscale only, through a loopback listener that always authenticates

- Status: Accepted (built; tested on simulators and a fake `tailscale` command, and remotely on a real box by the owner on 2026-12-22; [0085](0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) is an exception to it)
- Date: 2026-12-15
- Related: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md) (the password, sessions, "no loopback exemption"), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (roles, Host and Origin rules), [0066](0066-a-lost-password-is-reset-by-someone-at-the-box.md) (reset), [0067](0067-the-audit-log.md) (audit), [0016](0016-optional-https-and-password.md) (HTTP on the LAN)
- Plan: `docs/project/setup-track-plan-2026-12-15.md`, slice 3, decision 11. The plan called this ADR 0100; the ADRs of the track were numbered 0060 to 0068 when they were written, so this is the next free number, 0069.

## Context

A box on a telescope pier or in a garden is used from somewhere else: another room, another town. The ways to reach it from outside are
all ways to put a machine that moves a telescope on the internet, and the owner's decision of 2026-12-15 is that SkyCtl has one:
**Tailscale**. A tailnet is a private network of the owner's own devices; the box joins it and nothing is opened on the router.
Cloudflare Tunnel (a public address, a domain, video terms that an MJPEG live view and multi-gigabyte downloads would break) is dropped.

`tailscale serve` is the way a program on the box is given HTTPS on its tailnet name: it ends the TLS and forwards plain HTTP to a local
port. That has two consequences the design must not get wrong. Every remote request then reaches the app from `127.0.0.1`, so
"loopback is trusted" would trust the whole tailnet and, with a funnel, the internet (ADR 0064 has no loopback exemption for this reason).
And Tailscale offers, for free, a statement of WHO is calling: it adds `Tailscale-User-Login` (the person's login) to what it forwards,
after removing whatever the client sent. That is useful (no second password on the phone) and dangerous (a header anyone can type).

## Decision

1. **Tailscale is the only remote path.** No Cloudflare, no `cloudflared`, no UPnP or NAT-PMP, no router port, no relay of our own, no
   service run by the project. A person who wants another way (WireGuard, reverse SSH) uses it outside SkyCtl; the docs do not teach it.
2. **No Funnel, ever by default, and never by SkyCtl.** SkyCtl never calls `tailscale funnel`. It reads `tailscale serve status --json` and
   a funnel found on is shown as a warning (`GET /api/remote`: `funnel: true`). A funnel also drops the identity header, so it cannot
   silently turn the login rules below into "anyone".
3. **A second listener, on loopback, that always authenticates.** `127.0.0.1:8081` (`SKYCTL_REMOTE_BIND`, `--remote-bind`; `off` turns
   it off; only a loopback address is accepted, anything else is refused at start with a log line and no remote listener). It is the
   same application behind the same middleware, with these differences:
   - **No password, no service.** While the box has no password it answers 503 `error.remote.needs_password` to every request except
     `GET /api/hello`. An open box is open to the LAN (ADR 0064) and never to the tailnet.
   - **It never trusts "from loopback".** Every request needs a session, a token, or a mapped tailnet identity (decision 5), except the
     `public` routes (sign-in, pairing, hello) and the page's own files, exactly as on the LAN.
   - **Its connections count as HTTPS**: Tailscale ended the TLS. The session cookie is `Secure`, a request's `Origin` is compared as
     `https://<host>`.
   - **The simulator-only `test` routes are not served on it**, whatever `SKYCTL_TEST_ROUTES` says.
   - **The caller's address** for the rate limits and the audit log is the last `X-Forwarded-For` entry when it is an address of the
     tailnet's range (100.64.0.0/10, fd7a:115c:a1e0::/48), else the connection's own, so the devices of a tailnet are not all "127.0.0.1".
4. **HTTPS comes from `tailscale serve`**, on the tailnet name (`https://<box>.<tailnet>.ts.net`), which gives the page a secure context
   (location in place, wake lock, notifications, a service worker). The MagicDNS names (`Self.DNSName` and `CertDomains` of
   `tailscale status --json`, read at start and every 30 s) are added to the `Host` allow list of ADR 0065. Turning `serve` on and
   installing Tailscale are the install helper's (slice 3.3) and only ever happen after the owner's tap; the box never installs or signs in
   by itself.
5. **The identity rules.** A tailnet identity is something a caller PROVES, and it is a role only through an explicit table:
   - **Source A, the remote listener**: the `Tailscale-User-Login` header, exactly one value, a plausible login (no spaces or control
     characters, not the placeholder `tagged-devices`). It is believed ONLY on that listener.
   - **Source B, the LAN listener** (ports 80 and 8080): the header is ignored, always, from any address. A tailnet peer that connects
     straight to the box's tailnet address is recognised only when (a) the address the connection ARRIVED AT is one of the box's own
     tailnet addresses (`TailscaleIPs` of `tailscale status`), (b) the peer's address is in the tailnet's range, and (c) `tailscale whois
     --json <peer>` answers about exactly that address with a user. An address in 100.64.0.0/10 proves nothing by itself: it is also
     carrier-grade NAT space, and a LAN or a mobile network can hand it out.
   - **The table**: `tailscale_identities: {login: role}` in `auth.json` (0600), set by an admin with `PUT /api/remote/identities`, the
     whole table at once, at most 50 logins, the roles of ADR 0065 (`device` or `admin`). Logins are compared in lower case. **An
     unmapped login, a device with tags (it has no user), and a request with no identity get nothing**: they are anonymous, as if the
     header were absent, and every route that needs a role answers 401.
   - **A password reset clears the table** (the reset code, the boot-file reset and a removed password). A role that is taken away, or a
     login that is removed, closes the sockets and live views that login had open within a second, like a revoked session.
   - **A tailnet identity is an ambient credential**: like a cookie, a browser attaches it to whatever page asks. A state-changing request
     with it must carry the box's own `Origin` (never `null`, never another site, and not missing); scripts use a token.
   - **The password is still required before remote access is on** (the owner's answer to question 4 of the plan): it is the reset anchor,
     the way in for a person who is not in the table, and what makes the 503 above meaningful. `PUT /api/remote/identities` on an open box
     is 409.
6. **What SkyCtl reads of Tailscale, and how.** Only the `tailscale` command found on `PATH` (no command on `PATH` is "not installed"),
   `tailscale status --json`, `tailscale serve status --json` and `tailscale whois --json <ip>`, each with a 5 s limit, in `remote/tailscale.rs`.
   The reading is tolerant: a key that is missing or of another type is "unknown", never a guess; an error is shown as the reason. The
   states are `not_installed`, `needs_login` (with the sign-in link), `needs_machine_auth`, `stopped`, `starting`, `running`, `no_state`,
   `unknown`. Nothing here changes Tailscale. A `whois` answer is remembered for a minute (15 s when there was none).
7. **Routes.** `GET /api/remote` (tag `read`, `min_role: admin`: it shows the box's tailnet name and who may sign in) and
   `PUT /api/remote/identities` (tag `security`). `api-routes.json` gets an optional per-route `min_role`, which can only raise what the tag
   asks for; the table of ADR 0065 stays the rule.
8. **Every change of the table is audited** (`security.tailnet_identities_changed`, who and how many, never which logins); the logins of
   callers appear in the audit log as the label of the caller (the audit folder is never in a diagnostics bundle). The diagnostics and
   `skyctl.json` never hold a login.

## Alternatives considered

- **Cloudflare Tunnel with Access** (the proposal's second path): needs a domain, puts a public address on the box, and its video terms
  fit an MJPEG live view and gigabyte downloads badly. Dropped by the owner.
- **Trust `Tailscale-User-Login` everywhere, or any 100.64.0.0/10 peer**: the first lets anyone on the LAN type a header and be Admin;
  the second trusts carrier-grade NAT. Both are the exact failures the rules above exist for.
- **Trust loopback**: rejected by ADR 0064; `tailscale serve` and a funnel make all remote traffic look local.
- **Map a login to a role automatically** (for example the login that signed the box in becomes Admin): the owner decides, one tap, in
  Settings (slice 3.4); the server never invents a mapping.
- **No password when the tailnet identity is used**: the password is also the reset anchor and the way in for the person who is not in the
  table; keeping it required costs one password and removes a way to lock oneself out.
- **Listen on the tailnet address with `tailscaled`'s own userspace TLS**: would need the app to hold certificates and speak TLS; `serve`
  already does that and renews them.

## Consequences

- A remote box has three layers a stranger must pass: the tailnet (the owner's own devices, and Tailscale's access rules, which the page
  explains how to tighten with a tag and an allow rule, and to share the machine rather than add a friend to the tailnet), the password
  or a mapped login, and the role.
- **A process on the box can forge the header** by connecting to 127.0.0.1:8081 itself. That is the same trust as being logged in on the
  box (such a process can read `skyctl.json` and the local read token), and the reason this listener refuses to bind anything but
  loopback. A funnel would let the internet reach `serve`, which drops the header, so a funnel cannot forge one; it can reach the
  password sign-in, which is rate limited like any other.
- **The LAN rule leans on Tailscale's firewall**: a LAN host could send a packet with a 100.x source to the box's tailnet address; the
  packet filter that `tailscaled` installs drops tailnet-range sources that did not arrive on the tailnet interface. If that filter is
  absent, `whois` still names nobody for an address that is not a peer, so such a packet gets nothing. Both are checked by the owner on
  the Pi (the plan's list).
- **Unverified until the owner runs it with a real Tailscale** (the plan, section 5): the exact output of `tailscale status --json`,
  `serve status --json` and `whois --json` on the installed version (the tests use recorded-shape, made-up samples); that
  `tailscale serve` forwards `X-Forwarded-For` and `Tailscale-User-Login` as assumed; the MJPEG live view and the status socket through
  `serve`; the identity header; `serve` persisting across a reboot.
- The audit and the table record logins, which are personal data: they stay on the box (0600), are not sent anywhere, and are not in a
  diagnostics bundle.

## Addendum (2026-12-15): the first sign-in is done by the helper, with the operator (issue #576)

The operator preference (`tailscale set --operator=<account>`) belongs to a tailscaled **profile**. `tailscale login` always creates a new profile, so
the permission set at install time was lost at the first sign-in, and the app's Sign in (run as the service account) failed with "profiles access
denied" on a fresh box; run on a signed-in node, `tailscale login` also signed it out. Decision:

- The helper has a **third fixed verb**, `tailscale-signin` (unit `skyctl-remote@tailscale-signin.service`, named in the polkit rule): as root it runs
  `tailscale up --operator=<service account> --timeout=15m`, so the operator is set in the same command as the sign-in. The app starts the unit without
  waiting and reads the link from `tailscale status --json` (`AuthURL`). The verb list stays fixed and nothing but the verb is read from the caller.
- **A login never runs on a node that is signed in.** The helper refuses `tailscale-signin` (exit 69) unless `BackendState` is `NeedsLogin`, and the app
  refuses `login` (409 `error.remote.signin_refused`) in any state but `NeedsLogin` (`Running` answers "already signed in"). A second press while a
  sign-in waits returns the same link. The app no longer runs `tailscale login` itself, except as a fallback when the helper's unit cannot be started
  at all (a package whose polkit rule predates the unit).
- After `tailscale set --operator` and after `up --operator`, the helper reads `tailscale debug prefs` and fails (exit 70, the page's
  `error.remote.operator_failed`) when `OperatorUser` is not the account: the set command used to report success whatever happened next.
- The commands shown when the install cannot run are now `curl ... | sh` and `sudo tailscale up --operator=<account>` (sign in and permission in one).

Tested on a stand-in `tailscale` only; the real flow (the link in `status --json` while `up` waits, `debug prefs` output, a second press) is a Pi check.

## Addendum (2026-12-21): one exception for the Secure address

Decision 1 ("no relay of our own, no service run by the project") was written for remote access and still holds for it. For local use only, [ADR 0085](0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) allows one project-run service that publishes DNS records for boxes' private addresses and the ACME DNS-01 challenge, with no logs. Remote access stays Tailscale only.
