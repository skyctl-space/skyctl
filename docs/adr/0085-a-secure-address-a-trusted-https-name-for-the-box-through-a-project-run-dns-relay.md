# 0085. A Secure address: a trusted HTTPS name for the box, through a project-run DNS relay

- Status: Accepted for the exception to 0069 and for the design direction; the open questions at the end are not decided. Nothing is built yet.
- Date: 2026-12-21
- Related: [0069](0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) (this is an exception to its decision 1), [0016](0016-optional-https-and-password.md) (addendum: the private-certificate HTTPS was removed 2026-12-14), [0062](0062-the-location-hop.md), [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (Host and Origin lists), [0066](0066-a-lost-password-is-reset-by-someone-at-the-box.md), [0067](0067-the-audit-log.md), [0081](0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md) (addendum of the same day), [0023](0023-mount-site-and-time-sync.md) (the box's clock)
- Design and measurements: [docs/project/secure-address.md](../project/secure-address.md)

## Context

Safari, and every iOS browser, runs JavaScript and WebAssembly without its JIT on a plain `http://` page that is not loopback (measured 2026-12-19 and 2026-12-21; WebKit bug 324968 is closed as intended behaviour, part of Enhanced Security). The sky map is 5 to 6 times slower there. Chrome and Firefox are not affected. The trigger is the scheme, so an `https://` page is outside the rule; but being sent to https from the http page (a redirect, a link, a new tab, a reload) does not help, so the person must open the secure address themselves (type it, bookmark it, a Home Screen icon, probably a scanned QR code, unverified).

A private CA on each phone was tried and removed (0016 addendum, 0062) because of onboarding. Tailscale HTTPS works today (0069) and is the answer away from home, but it needs two accounts' worth of concepts and does not obviously work in a field with no internet. The owner's concern is onboarding, not the feature.

## Decision

1. **A Secure address**: the box gets a real, publicly trusted certificate for a name under a dedicated domain, `<id>.<dedicated-domain>`, that resolves to the box's own private address. A phone needs nothing installed and no account. The box's private key never leaves the box.
2. **A project-run DNS relay is allowed**, as an exception to 0069 decision 1 ("no relay of our own, no service run by the project"; that decision was written for remote access, and this is local use). The relay is as small as it can be:
   - it publishes **DNS records only**: the box's A record for `<id>.<dedicated-domain>` (and synthesised IP-encoding names, private ranges only) and the `_acme-challenge` TXT record of the DNS-01 challenge, on a request signed by the box's registration key;
   - **private address ranges only** (10/8, 172.16/12, 192.168/16, and the other private and link-local ranges): it is never a certificate or naming service for public hosts;
   - it **keeps no logs** beyond a short-lived rate-limit counter; it learns the box id, the registration key and the public IP of each call, and DNS queries that reach it from resolvers; it learns no site, password or traffic;
   - it holds a DNS-provider token scoped to the dedicated domain only.
3. **The certificate** is a wildcard for `*.<id>.<dedicated-domain>` from Let's Encrypt by DNS-01 (so the box's addresses stay out of Certificate Transparency; the log shows only the id), requested by the box, tested against the Let's Encrypt staging environment first.
4. **The box serves TLS on a second port next to plain http :8080. Plain http is never replaced** (a broken or expired certificate must not lock anyone out). No redirect from http to https, ever: it does not help (above). The UI offers the Secure address with a QR code and the typed name, checks first that the phone can reach it (the http page fetches `https://<name>/api/hello`, allowed from http to https), and says to add it to the Home Screen. The Host and Origin lists (0065) learn the name; cookies on that listener are `Secure`.
5. **On the hotspot** the box answers DNS for its own names only (addendum to 0081), so the name works with no internet at use time.
6. **Opt-in first** in Settings > Secure address; the default at first run only later, and only after the hardware checks (see open questions).
7. **Order of work**: the Safari slow mode (H0) and the one-tap Tailscale HTTPS consent (H7) go first and need none of this; the lane is L11 of [plan-1.0.md](../project/plan-1.0.md).

## Alternatives considered

- **A private CA and a profile per device** (the removed option): about 12 taps over 3 Settings screens per iPhone, and a root that can sign any site unless name-constrained. Rejected twice.
- **A self-signed certificate and "visit anyway"**: trains people to click through warnings; whether the page is a secure context for the JIT is unverified. One iPhone test for the facts only.
- **Tailscale HTTPS only**: built and kept as the remote path and the fallback, but about 8 steps and two accounts, and fragile with no internet.
- **A public certificate for `<name>.local`** is impossible (RFC 6762; no public CA issues it).
- **Shared-key services** (a published wildcard key): anyone can impersonate the box.
- **Only the slow mode and documentation**: shipped now (H0) as a floor, not fast.
- **A header or flag that turns the JIT on for http**: none exists.

## Consequences

- **A new service to run.** If the relay or its DNS breaks, no new boxes can register and none can renew; boxes keep working until their certificates expire, and plain http keeps working. Someone must be on call (open question O2). The ADR 0069 line "no service run by the project" now has this one exception.
- **Let's Encrypt limits** (rate-limits page, read 2026-12-21): 50 new certificates per registered domain per 7 days across all accounts (overrides on request); 5 per exact identifier set per 7 days (no override); renewals through ARI are exempt. About 50 new boxes a week per domain; more needs an override or a Public Suffix List entry so each id counts as its own registered domain (`ts.net` and Home Assistant's `ui.nabu.casa` are listed; `plex.direct` is not).
- **Certificates get shorter.** 90 days now; the industry maximum falls to 100 days on 2027-03-15 and 47 days on 2029-03-15. The box needs the internet about once a month, and from 2029 about every three weeks. Without it the certificate expires, the browser blocks the https address and the person uses the http address (slow in Safari but working). Settings warns three weeks before expiry. The phone judges validity, so the box's clock (0023) only has to be roughly right to schedule renewals and talk to ACME, which it has whenever it has internet.
- **DNS rebinding protection** on some routers (Fritz!Box and pfSense by default, per their documents; OpenWrt believed; Pi-hole and similar setups) blocks a public name that resolves to a private address. The share of such routers is unknown. The reachability check falls back to http; a per-name exception in the router fixes it; Tailscale is the other answer.
- **The relay is a new trust anchor.** If it were compromised an attacker could point names elsewhere or get certificates for an id, but would still have to be on the person's network. Abuse is limited by the private-range rule and per-source rate limits.
- **No redirect means the UI must do the work**: the address with a QR code, the check first, "add it to your Home Screen".
- A bookmark or Home Screen icon is tied to one host name and origin storage is per host; whether one stable name serves home and hotspot is open question O3.
- Public DNS names for private addresses are a small privacy leak of the home network's private address if the stable name is chosen (O3).

## Open questions (not decided; the proposal is from the options note)

- **O1. Which dedicated domain.** Proposed: a new, cheap domain, not the project site's, so it can go on the Public Suffix List later.
- **O2. Who runs and pays for the relay.** Proposed: one maintainer's account on a managed DNS with an API, the small function in its free tier, one person on call, a status line in Settings when the relay is unreachable.
- **O3. Whether the home private IP is published under one stable name** `<id>.<dedicated-domain>` (one Home Screen icon for home and hotspot) **or only IP-encoding names** (nothing stored, one address per network). Proposed: the stable name, the IP-encoding names as fallbacks shown in Settings.
- **O4. Opt-in first and the default later.** Proposed: opt-in for one release, then the first-run wizard once tested on iPhones and two kinds of home router.
- **O5. Hardware checks, not run yet** (the rows are in the hardware checklist): a Home Screen icon made from the https address is fast; a QR-scanned address is fast; a self-signed exception is fast (for the facts only); the hotspot name resolves with and without mobile data; iOS uses the box's DNS server on a Wi-Fi with no router; the captive-portal sheet; the home router's rebinding protection.
