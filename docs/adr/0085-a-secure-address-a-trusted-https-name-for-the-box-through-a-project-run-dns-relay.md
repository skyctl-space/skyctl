# 0085. A Secure address: a trusted HTTPS name for the box, through a project-run DNS relay

- Status: Accepted for the exception to 0069 and for the design direction. Built: slices H1 to H6 are on main (the relay code, the box's side, the TLS listener, the hotspot DNS, Settings, the guide page); the domain was decided 2026-12-21 and moved to its own box-name domain (addendum). The relay worker is deployed (2026-12-22); the run with a real certificate and who operates it long term (O3, O4) are still open.
- Date: 2026-12-21
- Related: [0069](0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) (this is an exception to its decision 1), [0016](0016-optional-https-and-password.md) (addendum: the private-certificate HTTPS was removed 2026-12-14), [0062](0062-the-location-hop.md), [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (Host and Origin lists), [0066](0066-a-lost-password-is-reset-by-someone-at-the-box.md), [0067](0067-the-audit-log.md), [0081](0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md) (addendum of the same day), [0023](0023-mount-site-and-time-sync.md) (the box's clock)
- Design and measurements: [docs/project/secure-address.md](../project/secure-address.md)

## Context

Safari, and every iOS browser, runs JavaScript and WebAssembly without its JIT on a plain `http://` page that is not loopback (measured 2026-12-19 and 2026-12-21; WebKit bug 324968 is closed as intended behaviour, part of Enhanced Security). The sky map is 5 to 6 times slower there. Chrome and Firefox are not affected. The trigger is the scheme, so an `https://` page is outside the rule; but being sent to https from the http page (a redirect, a link, a new tab, a reload) does not help, so the person must open the secure address themselves (type it, bookmark it, a Home Screen icon, probably a scanned QR code, unverified).

A private CA on each phone was tried and removed (0016 addendum, 0062) because of onboarding. Tailscale HTTPS works today (0069) and is the answer away from home, but it needs two accounts' worth of concepts and does not obviously work in a field with no internet. The owner's concern is onboarding, not the feature.

## Decision

1. **A Secure address**: the box gets a real, publicly trusted certificate for a name under a delegated subdomain of the project's domain, `<id>.<box-zone>` (working name `box.skyctl.space`, the owner confirms; `<box-zone>` below), that resolves to the box's own private address. A phone needs nothing installed and no account. The box's private key never leaves the box.
2. **A project-run DNS relay is allowed**, as an exception to 0069 decision 1 ("no relay of our own, no service run by the project"; that decision was written for remote access, and this is local use). The relay is as small as it can be:
   - it publishes **DNS records only**: the box's A record for `<id>.<box-zone>` (and synthesised IP-encoding names, private ranges only) and the `_acme-challenge` TXT record of the DNS-01 challenge, on a request signed by the box's registration key;
   - **private address ranges only** (10/8, 172.16/12, 192.168/16, and the other private and link-local ranges): it is never a certificate or naming service for public hosts;
   - it **keeps no logs** beyond a short-lived rate-limit counter; it learns the box id, the registration key and the public IP of each call, and DNS queries that reach it from resolvers; it learns no site, password or traffic;
   - it holds a DNS-provider token scoped to the dedicated domain only.
3. **The certificate** is a wildcard for `*.<id>.<box-zone>` from Let's Encrypt by DNS-01 (so the box's addresses stay out of Certificate Transparency; the log shows only the id), requested by the box, tested against the Let's Encrypt staging environment first.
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

- **A new service to run.** If the relay or its DNS breaks, no new boxes can register and none can renew; boxes keep working until their certificates expire, and plain http keeps working. Someone must be on call (the long-term operator is still open, O2). The ADR 0069 line "no service run by the project" now has this one exception.
- **Let's Encrypt limits** (rate-limits page, read 2026-12-21): 50 new certificates per registered domain per 7 days across all accounts (overrides on request); 5 per exact identifier set per 7 days (no override); renewals through ARI are exempt. About 50 new boxes a week per domain; more needs an override or a Public Suffix List entry so each id counts as its own registered domain (`ts.net` and Home Assistant's `ui.nabu.casa` are listed; `plex.direct` is not).
- **Certificates get shorter.** 90 days now; the industry maximum falls to 100 days on 2027-03-15 and 47 days on 2029-03-15. The box needs the internet about once a month, and from 2029 about every three weeks. Without it the certificate expires, the browser blocks the https address and the person uses the http address (slow in Safari but working). Settings warns three weeks before expiry. The phone judges validity, so the box's clock (0023) only has to be roughly right to schedule renewals and talk to ACME, which it has whenever it has internet.
- **DNS rebinding protection** on some routers (Fritz!Box and pfSense by default, per their documents; OpenWrt believed; Pi-hole and similar setups) blocks a public name that resolves to a private address. The share of such routers is unknown. The reachability check falls back to http; a per-name exception in the router fixes it; Tailscale is the other answer.
- **The relay is a new trust anchor.** If it were compromised an attacker could point names elsewhere or get certificates for an id, but would still have to be on the person's network. Abuse is limited by the private-range rule and per-source rate limits.
- **No redirect means the UI must do the work**: the address with a QR code, the check first, "add it to your Home Screen".
- A bookmark or Home Screen icon is tied to one host name and origin storage is per host; whether one stable name serves home and hotspot is open question O3.
- Public DNS names for private addresses are a small privacy leak of the home network's private address if the stable name is chosen (O3).

## Consequences of the delegated subdomain (decided 2026-12-21)

The box names live under `<box-zone>`, a subdomain of `skyctl.space` that the owner delegates by NS record (registrar: Namecheap) to the relay's DNS zone. `skyctl.space` is also the live project site and the apt repository, and it was hijacked once, in December 2026, through a dangling Netlify DNS record (fixed 2026-12-14). So sharing the registered domain has costs, and these mitigations are **required**, not optional:

- **(a) A host-only cookie.** The box's session cookie on the secure address is `__Host-` prefixed: `Secure`, `Path=/`, no `Domain`. Another box, or the site, can then neither plant nor override it (cookie tossing across `*.<box-zone>` and `*.skyctl.space`).
- **(b) Let's Encrypt limits are shared.** The 50 new certificates per registered domain per week count `skyctl.space` as a whole, with the site and apt names (renewals are exempt). Plan an override request to Let's Encrypt and a Public Suffix List entry for `<box-zone>` (a `_psl` TXT proof and a pull request; the review time is unknown, so the launch must not depend on it; the entry also makes each box its own registered domain and isolates cookies between boxes). Until then roll out in stages and cache.
- **(c) Delegation takeover.** Never delete the relay's DNS zone before removing the NS record in Namecheap: that is the December hijack's failure class. A periodic check (a scheduled GitHub Actions job, or the relay's own health route) confirms that `<box-zone>` still resolves to our nameservers and that the zone exists. Both rules are in the runbook [secure-address-owner-setup.md](../project/secure-address-owner-setup.md).
- **(d) Random box ids.** Ids are random, not serials and not derived from a name or a place, because every certificate name is public in Certificate Transparency logs (the wildcard keeps the box's addresses out, the id is still visible).
- **(e) Verify before relying.** Unverified: that Namecheap Advanced DNS accepts NS records on a subdomain host (the owner checks in the dashboard; if it does not, the delegation needs the domain's nameservers moved, or a separate domain). Also unverified: what HSTS `skyctl.space` sends (GitHub Pages: `includeSubDomains` or `preload`?); it must not break the plain-http fallback of a box under `<box-zone>`.
- **(f) One constant.** Changing the zone later costs a release (boxes learn the name from a config constant), so the zone is a single constant in the code and nowhere else.

## Open questions (not decided; the proposal is from the options note)

- **O1. Which domain. Decided 2026-12-21:** a delegated subdomain of `skyctl.space` (working name `box.skyctl.space`, the owner confirms), delegated by NS record at Namecheap. The consequences and required mitigations are above.
- **O2. Who runs and pays for the relay. Decided 2026-12-21 (the host):** a free DNS zone plus a serverless function (Cloudflare's free tier is the working assumption); the owner creates the account and an API token scoped to that zone only; the project never holds his registrar login. **Still open:** who operates it in the long term and what happens if the owner is unavailable (a second maintainer with access, and a written handover); a status line in Settings when the relay is unreachable stays proposed.
- **O3. Whether the home private IP is published under one stable name** `<id>.<box-zone>` (one Home Screen icon for home and hotspot) **or only IP-encoding names** (nothing stored, one address per network). Proposed: the stable name, the IP-encoding names as fallbacks shown in Settings.
- **O4. Opt-in first and the default later.** Proposed: opt-in for one release, then the first-run wizard once tested on iPhones and two kinds of home router.
- **O5. Hardware checks, not run yet** (the rows are in the hardware checklist): a Home Screen icon made from the https address is fast; a QR-scanned address is fast; a self-signed exception is fast (for the facts only); the hotspot name resolves with and without mobile data; iOS uses the box's DNS server on a Wi-Fi with no router; the captive-portal sheet; the home router's rebinding protection.

## Addendum, 2026-12-21: the box names live in their own domain, `skyctl.link`

**What happened.** Cloudflare's free plan refuses a zone for a subdomain (`box.skyctl.space`): it takes registered root domains only. The delegated-subdomain plan above (NS records at Namecheap, the consequences (b), (c), (e)) is therefore replaced. The text above is kept as it was decided; where it disagrees, this addendum wins.

**Decision (owner, chat, 2026-12-21).** The box names live in a separate registered root domain, `skyctl.link`, registered at Cloudflare. It is its own Cloudflare zone: no Namecheap delegation, no NS records, and `skyctl.space` (the site and the apt repository) is not involved. A box name is `<id>.skyctl.link`; the relay Worker is served at `relay.skyctl.link` (a Workers custom domain in the same zone). The box's default relay address is `https://relay.skyctl.link` (`SKYCTL_SECURE_RELAY_URL` still overrides); the feature stays off by default and on Let's Encrypt staging by default.

**Why `.link`.** `.app`, `.dev`, `.page` and the other Google-run top-level domains are on the HSTS preload list: every browser would then refuse plain http for every name under them, and the box's plain-http fallback (the whole point of never replacing the :8080 listener) would break. `.link` is not preloaded, so http stays possible. (`skyctl.app`, already owned by the owner, was rejected for that reason and is kept for the landing page.)

**Consequences.**

- **No delegation or takeover class of risk.** There is no NS record at another registrar to leave dangling, so consequence (c) (the December hijack's failure class) no longer applies to the box names. The rule stays: never delete the zone while any name still points at it.
- **Its own Let's Encrypt limit.** The 50 new certificates per registered domain per week now count `skyctl.link` alone, not the website and the apt names (consequence (b)). An override request is still worth making; renewals stay exempt.
- **A dedicated zone, a narrow token.** The relay's DNS token is scoped to the one zone, which holds only box names and the relay's own host. A leaked token cannot touch the site.
- **The Public Suffix List** entry becomes a straightforward request for the registered domain `skyctl.link` (a `_psl` TXT proof and a pull request), which also gives each box its own cookie jar; the launch does not wait for it. The `__Host-` cookie rule (a) is unchanged.
- **Reserved labels.** The relay's own hostname is in the same zone, so the relay must never build or accept a name that is not a box. The reserved labels are `relay`, `www`, `api`, `mail`, `_psl`, `_acme-challenge`, `_dmarc`, anything starting with `_`, and every label that is not a random id. Checked in `relay/`: `BoxDns` builds names only from a validated id (`^[a-z2-7]{12}$`, random), `parseOwnName` accepts nothing else, `isId` also refuses the reserved labels, and a test (`relay/test/names.test.ts`) proves that none of them can be an id or reach the DNS provider.
- **Verify before relying** (replaces (e)): that `skyctl.link` can be registered at Cloudflare at the owner's price and is not HSTS-preloaded (`curl -sI https://skyctl.link | grep -i strict` after the first deploy). The renewal of the domain is a recurring cost and a single point of failure: auto-renew on, and a calendar note.
- O1 is decided as above; O2 (who runs the relay) is unchanged.
