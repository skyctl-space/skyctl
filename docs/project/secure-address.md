# The Secure address: a trusted HTTPS name for the box (design, 2026-12-21)

Status: design. The direction and the exception to ADR 0069 are decided by the owner (2026-12-21) in [ADR 0085](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md); the hotspot's own-names DNS is the [addendum to ADR 0081](../adr/0081-the-box-manages-its-wi-fi-through-a-root-helper-with-confirm-or-revert.md). Nothing of the Secure address itself is built yet. This is the options note of the same day, trimmed. **Unverified** marks what was not tested or is only remembered.

## 1. The problem, and what was measured (2026-12-21)

- **Cause (measured 2026-12-19, morning note):** Safari 27 runs JavaScript and WebAssembly without its JIT on a plain `http://` page that is not loopback. Sky map frames 70 to 97 ms against 17 ms; a WebAssembly loop 20 times slower.
- **Apple's answer (read today):** WebKit bug 324968 is closed **RESOLVED INVALID: "intended behaviour"**. It is part of a WebKit feature called **Enhanced Security** that "applies certain hardening policies when navigations occur that we wish to protect further. Requests relating to plaintext HTTP are one such scenario". Apple says the details "are subject to change", so they may not be documented. A WebKit engineer also rejected treating `.local` or private-network origins as trustworthy, because an attacker on the network could inject content to attack the JIT. The reporter says it affects all of WebKit, so **Chrome on iOS is affected too**. The only off switch is a feature flag, "Enable EnhancedSecurity Heuristics", meant for testing.
- **The trigger in WebKit's source** (PR 58044): `if (currentRequestURL.protocolIs("http"_s) && !isLocalExemptURL(currentRequestURL))`. The exemption covers localhost and loopback only (PR 54700 and PR 58044). The test is on the **scheme**. So an `https://` page is not caught by this rule, whatever its certificate. That last point is an inference from the code, unverified for a certificate that was clicked through (see option 3).
- **Stickiness** (PR 54700, "only a UI-initiated navigation exits it"), **measured 2026-12-21** in Safari 27.0.1 on the Mac. Test page: a 20-million-iteration JS loop and the same loop in WebAssembly, served by a throwaway Python server.

| How the page was reached | isSecureContext | JS loop | wasm loop |
| --- | --- | --- | --- |
| Typed `http://127.0.0.1:port` | true | 10 ms | 9 ms |
| Typed `http://<Mac's private LAN IP>:port` | false | 290 to 330 ms | 220 to 300 ms |
| A link from that LAN page to loopback http | true | 11 to 17 ms | 9 to 11 ms |
| A link from that LAN page to `https://example.com` | true | about 1000 ms | n/a |
| An http 301 redirect from a LAN address to `https://example.com` | true | about 290 ms | n/a |
| The same https page after `location.reload()` | true | still slow (1100 to 1800 ms) | n/a |
| A `target=_blank rel=noopener` link from the LAN page to https | true | about 290 ms | n/a |
| `https://example.com` typed into the address bar | true | 9 to 21 ms | n/a |

  (The JS loop on example.com was run through the automation tool's evaluate. Its absolute numbers are higher than on the test page, so compare only within the https rows.)

  **The consequence for design:** being **sent** from the http page to the https address does not help. That covers a redirect, a link, a button that opens a new tab, and a reload. The https page stays in the interpreter. The person must **open** the secure address themselves: type it, use a bookmark, or use a Home Screen icon made from it. A QR code scanned with the camera probably counts too, but that is unverified on iOS. Every option below has to be judged with this in mind.

## 2. Why the private-certificate HTTPS was removed (2026-12-14)

The addendum to ADR 0016 (#449, commit 7400d343) and ADR 0062 ("the phone had to install a certificate, which defeated the point") give the reasons. Setup meant a script on the Pi, a certificate profile to install and trust on every phone, and different steps on iPhone, Android and computers. The plan at the time was for "a secure page" to come from a remote link (Tailscale), not from a certificate on the Pi. The owner's concern now is the same: onboarding, not the feature.

## 3. The options

Steps are counted from "box powered on, person has the box's address" to "map is fast", for the first device. A dash means the option does not help in that situation.

### 1) Tailscale HTTPS (`tailscale serve`), already built
- **What exists:** Settings > Remote access runs `install`, `login`, `serve` (`tailscale serve --bg --https=443` to the loopback listener `127.0.0.1:8081`, ADR 0069). It answers 409 `error.remote.https_off` when the tailnet has no HTTPS certificates. The owner confirmed on an iPhone that it is faster.
- **Requirements** (Tailscale KB 1153, KB 1312): a Tailscale account, the app on each phone, MagicDNS and HTTPS Certificates enabled in the admin console's DNS page, and accepting that machine names go to the public Certificate Transparency log. `tailscale serve` "prompts you to allow Tailscale to enable HTTPS on your behalf" through a web consent page. So the box can **start** the consent from Settings (pass that link to the UI), but the owner of the tailnet must approve it in a browser. It cannot be done silently. That serve renews its own certificate is from memory and unverified.
- **Steps:** 1 create the account, 2 install the phone app, 3 sign the phone in, 4 Remote access > Install on the box, 5 sign the box in (link), 6 set a password (ADR 0069 requires it), 7 Turn on HTTPS (consent page), 8 open `https://<box>.<tailnet>.ts.net` and add it to the Home Screen. About **8 steps and two accounts' worth of concepts**, once per person; later devices need steps 2, 3 and 8.
- **Situations:** home LAN yes (Tailscale finds the direct path). Away yes. Hotspot or field with no internet: **unverified and probably fragile**. The control plane is unreachable, so it relies on a cached network map, a running VPN on the phone and the endpoints known before.
- **Security:** good. Real certificate, identity header, loopback listener. The password is encrypted in transit.
- **Cost:** none to the project. The user needs a free Tailscale plan.

### 2) Private CA plus a profile on each device (what was removed)
- **iOS steps:** open the box's page, download the profile, Allow, then Settings > Profile Downloaded > Install > passcode > Install > Install > Done. Then Settings > General > About > Certificate Trust Settings > toggle full trust > Continue. Then open the https address. That is **about 12 taps over 3 screens of Settings, per device** (from memory; the screen names are unverified for iOS 27).
- **Other platforms:** Android: Settings > Security > Encryption and credentials > Install a certificate > CA certificate > "Install anyway" > PIN, about 7 taps. Chrome on Android honours user CAs (from memory). macOS: Keychain Access > Always Trust > admin password. Windows: import into "Trusted Root Certification Authorities". Firefox may keep its own store.
- **Situations:** works offline in all four, because nothing outside the box is involved.
- **Security:** a root installed on the phone can sign any site, unless the CA carries **name constraints** (only `.local` and private IPs; whether iOS honours them in this case is unverified). It teaches people to install roots. An 825-day ceiling on iOS forces renewals and re-trust.
- **Verdict:** rejected once already, for the same reason onboarding is still the concern.

### 3) Self-signed certificate and "visit this website anyway"
- **Steps:** open `https://<box>`, see "This Connection Is Not Private", then Show Details > visit this website > confirm. About 4 taps per device, again whenever the exception is forgotten (how long Safari on iOS keeps it is unverified).
- **Secure context and JIT:** unverified. The WebKit trigger is the scheme (`protocolIs("http")`), which points to "JIT on". The MDN secure-context rules do not cover certificate errors. In Chrome, a page with a bypassed certificate error is reported to block service workers (MSW docs, a Dean Hume post). Whether `isSecureContext` is true there is unverified. It was not tested today, because clicking through on the Mac changes the keychain.
- **Security:** poor. It trains people to click through warnings, and an active attacker on the network sees the same prompt. The password is encrypted only against passive listening.
- **Verdict:** a cheap experiment, not a product. It is worth one test on the owner's iPhone, because it decides whether an "advanced" escape hatch helps at all.

### 4) A real public certificate for a name that points to the box's private address (the Plex and Home Assistant model)
- **How it works:** the box makes its own key and a random id. A small relay service, run by the project, owns a dedicated domain (`skyctl.link`, a dedicated domain, separate from the project site). The relay:
  - (a) answers DNS for `<id>.skyctl.link`, and for IP-encoded names `10-42-0-1.<id>.skyctl.link` (synthesised, private ranges only, so it is not a free certificate service for public hosts);
  - (b) publishes the `_acme-challenge` TXT record that the box asks for, with the request signed by the box's registration key.
  The box obtains a Let's Encrypt certificate for `*.<id>.skyctl.link` by DNS-01. The private key never leaves the box. On the hotspot the box's own dnsmasq answers the same names, so no internet is needed at use time. A wildcard keeps the box's IPs out of the Certificate Transparency log, which shows only the id.
- **Let's Encrypt limits** (rate-limits page, updated 2026-08-05): 50 new certificates per **registered domain** per 7 days, across all accounts, with overrides on request. 5 per exact identifier set per 7 days, with no overrides. Renewals through ARI are exempt from all limits. So a project domain allows about **50 new boxes a week**. More needs an override, or a Public Suffix List entry so that each `<id>` counts as its own registered domain. Checked on the PSL today: `ui.nabu.casa` (Home Assistant) and `ts.net` are listed; `plex.direct` is not.
- **Lifetime** (LE profiles page): classic 90 days today, with a 45-day `tlsserver` profile available. The industry maximum falls to 100 days on 2027-03-15 and to 47 days on 2029-03-15. **The box needs internet about once a month**, and from 2029 about every 3 weeks. If it goes without, the certificate expires: the browser blocks the https address and the person uses the http address (slow Safari, but working). The Settings page warns 3 weeks before expiry. The box's clock (no RTC, ADR 0023) does not decide validity, because the phone checks it. The box only needs a roughly right time to schedule renewals and to talk to ACME, and it has that whenever it has internet.
- **DNS rebinding protection** blocks public names that resolve to private addresses:
  - on by default in Fritz!Box (AVM's own knowledge base) and in pfSense (Netgate docs); OpenWrt's `rebind_protection` is believed on by default (from memory);
  - also in Pi-hole, NextDNS or AdGuard setups that block private answers.
  - The share of home routers that do this is **not quantified** (no source found). Most ISP routers are believed not to (unverified).
  - **Workarounds:** a per-name exception in the router (a Fritz!Box takes host names), or the box's page checks reachability first. The http page fetches `https://<name>/api/hello` (allowed from http to https) and offers the secure address only when it answers. Otherwise it falls back to http.
- **Hotspot detail (ADR 0081, `wifi-hotspot-and-client.md` 3.3):** today the box's hotspot sends **no DNS server and no router** (`port=0`, empty options 3 and 6).
  - A phone with cellular data then resolves the name through the mobile network, gets `10.42.0.1` from the public DNS, and reaches the box over Wi-Fi. That should work, but it is unverified.
  - In a field with no signal, the box must serve DNS: dnsmasq on port 53 answering only its own names and refusing the rest, with option 6 pointing at the box. Whether iOS uses a Wi-Fi DNS server on a network that has no default route is **unverified**, and this is the riskiest point of the option.
- **Captive portal:** iOS will mark the hotspot "No Internet Connection". The design already tells the person to stay connected. With DNS on the box, its answers must not look like a portal, so it refuses `captive.apple.com` rather than spoofing it. Unverified on iOS 27.
- **The address problem:** a bookmark or Home Screen icon is tied to one host name, and origin storage is per host. A stable `<id>.skyctl.link` that points to the home address in public DNS and to `10.42.0.1` in the box's hotspot DNS gives one icon that works in both places. It fails only on the hotspot with cellular DNS and no box DNS. Still open (O3 below).
- **Steps for the person:** 1 open `http://<name>.local:8080` (as today), 2 Settings > Secure address > Turn on (the box registers and gets its certificate in a minute or so; needs internet once), 3 open the shown `https://<id>.skyctl.link` by QR code or by typing it, 4 Add to Home Screen. That is **3 to 4 steps, no accounts, nothing installed on the phone**, and later devices need only steps 3 and 4. If it is on by default at first run, step 2 disappears.
- **Privacy:** the relay learns the box id, the box's registration key, the public IP of each registration and renewal call (keep no logs beyond a short-lived rate-limit counter), and DNS queries arriving from resolvers (the ISP or a public resolver, not the phone). Whether it learns the home private IP depends on Q4. It learns no site, no password and no traffic. Certificate Transparency shows the count of ids and when they renew.
- **Security:**
  - A real certificate. The password and cookie are encrypted, and cookies become `Secure`.
  - The relay is a new trust anchor. If it were compromised, an attacker could point names elsewhere or get certificates for an id, but would still have to be on the person's network to use them. The relay holds a DNS-provider token scoped to `skyctl.link` only.
  - Abuse: names resolve only to private ranges, and registrations are rate-limited per source IP.
  - **This is an exception to ADR 0069 decision 1** ("no relay of our own, no service run by the project"), decided 2026-12-21 in [ADR 0085](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md).
- **Implementation size:**
  - server: an ACME client (the `instant-acme` crate, or similar), a TLS listener with rustls and hot certificate reload, back on 443 (the box already binds 80), the reachability route, Host and Origin lists (ADR 0065);
  - web: the Settings section, the QR code, the "faster here" offer;
  - packaging: dnsmasq DNS on the hotspot;
  - a service: authoritative DNS plus a small signed-request API (for example a serverless DNS API behind a function that holds the token);
  - an ADR. Roughly 3 to 5 weeks of agent work plus the service.
- **Cost and ops:** the domain (about 10 to 15 USD a year, from memory), DNS hosting (free to a few USD a month), and somebody on call when the relay or its DNS breaks. If it breaks, no new boxes and no renewals, but boxes keep working until their certificates expire.

### 5) A public certificate for `<name>.local`
Impossible. `.local` is a special-use name (RFC 6762) that no public CA may issue for, and a private IP cannot be in a public certificate either (Let's Encrypt's IP certificates are for public addresses). Stated from memory; not re-checked today.

### 6) Not fixing it: document it, and make the map cheaper in the interpreter
- **Facts:** Chrome and Firefox on desktop and Android are fine on http. Safari and every iOS browser are slow. The cure is Tailscale, or option 4.
- **What skyview already has** (the skyview crate): it draws only when `needs_render()`, the device pixel ratio is capped at 3 (`resize(w, h, dpr)`), and it has `set_mag_limit`, `set_layers` (surveys and tiles can be turned off) and `set_view_mode`. There is **no frame-rate or quality knob**. The CPU cost per frame with the JIT is 5 to 7 ms (`docs/testing.md`, 2026-12-17), so in the interpreter it is about 100 to 140 ms.
- **What a "slow engine" mode could do:**
  - detect slowness by timing a tiny loop at start, not by user agent;
  - draw at most every other frame while a finger moves (coalesce `pointer_move`);
  - drop labels and survey tiles during a gesture and redraw them fully on release;
  - set a lower automatic magnitude limit;
  - cap the device pixel ratio at 1.5.

  This makes the map usable, not fast: a likely 2 to 4 times gain, unmeasured. Each item is a skyview change plus a host option; the work is about 1 week.
- **Steps:** zero. Works in all situations. No security change. The password is still plain text on the LAN, as today.

### 7) Add to Home Screen from an http address
It is still `http:`, and the WebKit check is on the request's scheme, so the JIT is almost certainly still off. Unverified on a device: an owner check, one minute. A Home Screen icon made **from an https address** is the good path for options 1 and 4: it is a navigation the person started, so it is outside the stickiness.

### 8) A header, flag or permission that turns the JIT back on for an http origin
None found. The WebKit bug names only the testing flag "Enable EnhancedSecurity Heuristics" (Mac: Develop > Feature Flags; whether an iOS user can reach it in Settings > Safari > Advanced > Feature Flags is unverified). It is not something to ask users to change, and it may disappear. No response header, Permissions-Policy, HSTS or manifest key appears in the PRs that were read. Apple's "subject to change" points the other way.

### Rejected in passing
- **The page served from the project's https site, talking to the box over http:** blocked as mixed content (and by Chrome's local-network rules).
- **Shared-key services** (local-ip.sh style, which publish the wildcard key): anyone can impersonate. sslip.io and nip.io give names but no certificate.


## 4. Summary table

| Option | Steps (first device) | a home LAN | b hotspot, phone has cellular | c away | d field, no internet | Safari fast | Password encrypted | Project runs a service |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| 1 Tailscale serve | about 8, two apps, an account | yes | unverified | yes | unverified, fragile | yes (owner saw it) | yes | no |
| 2 Private CA profile | about 12 per iPhone | yes | yes | - | yes | yes | yes | no |
| 3 Self-signed, click through | about 4 per device, repeats | yes | yes | - | yes | unverified | partly | no |
| 4 Public cert, private IP, DNS-01 relay | 3 to 4, no accounts | yes, unless rebind protection | likely yes, unverified | via Tailscale | only if box DNS works on iOS, unverified | yes (by the scheme rule; verify) | yes | **yes** |
| 5 Public cert for `.local` | impossible | - | - | - | - | - | - | - |
| 6 Document + slow-engine mode | 0 | slower | slower | via Tailscale | slower | better, not fast | no | no |
| 7 Home Screen on http | 1 | no gain (expected) | no gain | - | no gain | no (unverified) | no | no |
| 8 Header or flag | - | none exists | - | - | - | - | - | - |

## 5. The chosen design (2026-12-21)

1. **Now:** option 6, the slow mode for Safari on http (slice H0, building), and option 1 made one tap (H7, building).
2. **Primary path: option 4, the "Secure address"**, a project-run DNS relay that publishes only DNS records. Opt-in in Settings first, the default later (proposed, O4). The names live in their own registered domain, `skyctl.link` (decided 2026-12-21, replacing the delegated subdomain that Cloudflare's free plan refuses; the setup is in [secure-address-owner-setup.md](secure-address-owner-setup.md)).
3. **Remote and fallback: option 1, Tailscale serve.**
4. **Never redirect** from http to https: it does not help (section 1) and a broken certificate would lock people out. The UI offers the address with a QR code and a typed name, checks it is reachable first, and says "add it to your Home Screen". The plain http listener on :8080 is never replaced.
5. Options 2 and 3 stay out. Option 3 gets one iPhone test for the facts only.

### Open questions (not decided)

| | Question | Proposed |
| --- | --- | --- |
| O1 | Which domain | **decided 2026-12-21:** a separate registered domain, `skyctl.link`, its own Cloudflare zone (no delegation; `.link` is not HSTS-preloaded, `.app`/`.dev`/`.page` are); ADR 0085, addendum |
| O2 | Who runs and pays for the relay | **host decided 2026-12-21:** a free DNS zone plus a serverless function (Cloudflare free tier assumed), the owner's account and a zone-only token. **Open:** the long-term operator and a handover; a status line in Settings when the relay is unreachable |
| O3 | Is the home private IP published under one stable name `<id>.skyctl.link`, or only IP-encoding names | the stable name, the IP-encoding names as fallbacks shown in Settings |
| O4 | Opt-in first, default later | opt-in for one release, then the first-run wizard once tested on iPhones and two kinds of home router |
| O5 | The iPhone and router hardware checks (section 6) | run them before the default changes |

### The TLS listener and the address that changes (H3)

* **One listener, only with a good certificate.** The box binds 443 (else 8443) when, and only while, the store has a certificate that is valid by its clock, names exactly its name and matches its key; otherwise it serves nothing on https and the plain addresses go on. Port 443 needs no new capability: the unit's `CAP_NET_BIND_SERVICE` is for every port below 1024 (it is what port 80 uses).
* **Sign-in.** The secure address is another origin than `http://<name>.local`: a session made on one does not exist on the other, so the person signs in again there (a device pairing does the same). The cookie is `__Host-skyctl_session`, and the listener accepts no other session cookie. **Decision for the owner (O6):** the box could offer to carry the sign-in over (a one-use ticket in the link), but that is a new way in and is not built.
* **When the address changes.** The box reads its private address every 60 seconds (`Config::poll`), compares it with the one the relay was last told, and sends the new one at once when they differ (and again every 12 hours whatever happens). The relay publishes it with a DNS TTL of 120 seconds. So after the router hands the box a new address, the name points at the old one for up to about 60 seconds plus 120 seconds, and a phone that cached the answer longer (some resolvers ignore a short TTL) may need a minute more; plain http by `.local` is unaffected meanwhile. No operating-system network-change event is used: the code has no such event to listen to, and a timer is simple and cannot be missed. A failure backs the next look off (5 minutes, then three times longer, 6 hours at most); a box whose address changes while it is backing off waits for that, which is the one slow case, and turning the setting off and on again (or "Issue now") skips the wait. The certificate names the box's name, not its address, so a changed address never needs a new certificate.

## DNS propagation wait

The relay answers `PUT /v1/challenge` before the record reaches the public resolvers Let's Encrypt asks. A real test against Let's Encrypt staging (2026-12-21) showed the order rejected as `unauthorized` (no TXT record found) when the box marked the challenge ready 1 to 3 seconds after the write; both values were visible about 8 seconds after it. So after publishing the values the box looks them up itself (`securename/dns.rs`: DNS-over-HTTPS to Cloudflare and Google, both values must show on every resolver that answers, at least one must) and marks the challenge ready only then.

* First look after 3 s, then every 3 s, a hard cap of 90 s, then a 5 s settle (resolvers differ). The relay keeps a value for 10 minutes, so the whole wait is far below that.
* At the cap the order is not marked ready, the published values are removed (the existing cleanup), the status says `error.secure_address.dns_propagation` and the box tries again in 2 minutes. This is not a refusal, so the 300 s, 900 s, 2700 s back-off ladder is not climbed; a real rejection by Let's Encrypt still climbs it.
* The lookup is a trait (`DnsProbe`); tests use a fake resolver and milliseconds. The certificate names (the name and its wildcard) are unchanged by design: they keep boxes' addresses out of the CT logs.

## Let's Encrypt's rate limit (owner decision of 2026-12-22)

The request to Let's Encrypt for a higher rate limit for `skyctl.link` is **shelved**. The default of 50 new certificates per registered domain per week is accepted: about 50 new boxes a week. In return the box says CLEARLY when the limit has been hit:

* The ACME client tells a rate limit (problem type `urn:ietf:params:acme:error:rateLimited`, or HTTP 429) from every other failure (`AcmeFail::RateLimited`). The state is `rate_limited` and `status.secure_address.retry_at` is the time the box tries again by itself. Let's Encrypt names it in the problem's detail ("retry after 2026-12-28 12:00:00 UTC"), which is what is read: the library does not hand over a `Retry-After` header on an error response. With no time named the wait is the next rung of the back-off ladder (300, 900, 2700 s); a named time is waited out, at least 5 minutes and at most 7 days, kept over a restart. It does not count as a propagation failure.
* `POST /api/secure-address/issue` ("Try again now") answers 409 `rate_limit_wait` until `retry_at`: every try counts against the limit.
* Settings, Secure address, shows a plain message with the time and three choices (keep using the normal address, Tailscale, a computer or an Android device). On an iPhone or iPad it does NOT say that another browser helps (every browser there uses Safari's engine): the choices are waiting, Tailscale or another device. The status bar shows an info message pointing to the section instead of the iPhone offer.
* The server logs and journals one keyed notice (`notice.secure_address_rate_limited`, `{when}`).
* Not tested: a real Let's Encrypt answer (tests use the fake authority) and an iPhone.

## 6. What an agent can test, and what needs hardware

| Test | Who |
| --- | --- |
| Stickiness and JIT on Mac Safari (repeat today's table in CI-like scripts with a WebKit build; Playwright's WebKit may not carry Enhanced Security, unverified) | agent on the Mac |
| ACME DNS-01 against Let's Encrypt **staging**, the relay's signed TXT API, synthesised names, the private-range-only rule, rate limits | agent |
| rustls listener, certificate hot reload, expiry warning, Host and Origin lists, reachability route, Playwright on `https` | agent |
| dnsmasq on the hotspot answering only the box's names (in a container or network namespace) | agent |
| Slow-engine mode: frame times with Safari on a LAN http address against loopback | agent on the Mac |
| iPhone and iPad: is the https Home Screen icon fast; is a QR-scanned address fast; is a self-signed exception fast; is a Home Screen icon from http slow | owner (iPhone or iPad) |
| iPhone on the box's hotspot with and without cellular: does the name resolve, does iOS use the box's DNS with no router, captive-portal sheet | owner, with the Pi |
| The home router: does it block a public name pointing to a private IP (rebind protection) | owner |
| Tailscale serve with no internet on the hotspot | owner, with the Pi |

## 7. Slices

| Slice | What | State |
| --- | --- | --- |
| H0 | Skyview slow mode (timing detection, gesture-time simplification, caps) and a guide paragraph | building |
| H1 | The relay service: DNS zone, synthesised private-range answers, signed registration and TXT API, rate limits, Let's Encrypt staging tests, and the domain | unlocked 2026-12-21: relay code built in `relay/` (wire format `relay/PROTOCOL.md`, vectors `relay/test-vectors.json`), not deployed; deployment by the owner ([secure-address-owner-setup.md](secure-address-owner-setup.md)); the long-term operator is still open |
| H2 | Box: key and id, registration, ACME DNS-01 (Let's Encrypt staging first, then production, ARI renewals), certificate storage mode 0600 | built (`crates/server/src/securename/`, [api.md](../reference/api.md#the-secure-address-adr-0085-slice-h2-the-boxs-side-the-tls-listener-is-h3)) against an in-process fake relay and ACME server and, opt-in, Pebble (`scripts/sim/secure-address-pebble.sh`); the wire format is `relay/PROTOCOL.md`, and `securename/proto.rs` reproduces `relay/test-vectors.json` byte for byte; renewal by age (no ARI yet) |
| H3 | Box: a TLS listener on a second port next to http :8080 with hot reload, the Host and Origin lists, `Secure` cookies on it, the reachability route, the expiry warning. Plain http is never replaced | built (`securename/tls.rs`, [api.md](../reference/api.md#the-secure-address-adr-0085-slices-h2-and-h3-the-boxs-side-and-its-tls-listener)): 443 else 8443, hot reload, `__Host-` cookie, status `https_port`; tested with real handshakes against a fake authority, never on a Pi. The reachability route and the expiry warning belong to H5 (they need the page) |
| H4 | Hotspot DNS for the box's own names (root helper, ADR 0081 addendum) | after the addendum; Pi test |
| H5 | Web: Settings > Secure address, QR code and typed name, reachability check, "add to Home Screen", no redirect | built (`web/src/boxsettings/secure/`, `web/e2e/secure-address.spec.ts`, tested with the routes stubbed in the browser; never with a real certificate or an iPhone). The page's policy names this box's own secure address, `https://<id>.skyctl.link:<port>`, in `connect-src` (by name, no wildcard, only while the box has one; the header is built per answer from the live state) so that the plain page can ask `/api/hello` of it; the status bar offers the address loudly on iOS over plain http only |
| H6 | Docs and onboarding: guide, first-run wording | after H5 |
| H7 | Tailscale: the HTTPS consent link from `serve` to the UI as one tap | building |
| H8 | The iPhone, iPad and router hardware checks, then the default in the wizard | after H5 and H4 |

## Security review of 2026-12-22: the fixes

| Fix | What changed | Needs |
| --- | --- | --- |
| F1 | The relay checks the registration signature before it counts anything; the per-source limit counts an IPv6 /64 as one source; the global limit counts created boxes only | relay deploy by the owner |
| F2 | The relay no longer accepts 100.64/10 (carrier NAT, Tailscale); the box never sent it | relay deploy |
| F7 | `DELETE /v1/challenge` and the sweep remove every TXT at the box's challenge name, also one the store lost track of | relay deploy |
| F3 | The relay writes less per call (the key once, the challenge marker when it changes, an unchanged address is a no-op for a day); the box climbs the back-off ladder after three propagation timeouts in a row instead of retrying every two minutes for ever | relay deploy, then the app release |
| F4 | Every box has a last-seen time (kept to the day); the scheduled run removes boxes not seen for 120 days, with their records (4 a run). A removed box gets 401 until the box-side re-registration on 401 (F5) lands | relay deploy |
| F5 | The box registers again when the relay answers `401 unauthorized` to a signed call: it forgets its id, name and address (it keeps its key), waits one rung of the back-off ladder, registers, and orders the certificate again for the new name (a certificate for another name is not used) | app release |
| F8 | The default relay may name only `skyctl.link` (`DEFAULT_ZONE`); a relay set by `SKYCTL_SECURE_RELAY_URL` may name its own zone | app release |
| F9 | The secure name is a Host only on the TLS listener; on a plain listener it is `421` | app release |
| F10 | On the TLS listener a request that is neither public nor a page, from another site or a sibling name (`Sec-Fetch-Site: cross-site` or `same-site`), is `403`; same-origin, a typed address and clients that send no such header (tools, tokens) are as before. The plain page's reachability check (a cors fetch of the public `/api/hello`) is unaffected and tested | app release |
| I5 | The stale comment in `web/src/boxsettings/secure/api.ts` | nothing |
| I1 | wrangler is pinned in `relay/package.json` (4.176.2); the README uses `npx wrangler` | nothing |

No wire change: an old box works with the new relay and a new box with the old relay. **The owner deploys the relay** (nothing in this repository talks to Cloudflare): `cd relay && git pull && npm ci && npm run check && npx wrangler deploy`, then `GET https://relay.skyctl.link/v1/health` answers `{"ok":true,"v":1}`. No secret, variable or KV change is involved. Until it is deployed the old relay keeps the old weaknesses (availability only, see the review).

## Sources opened on 2026-12-21

- https://bugs.webkit.org/show_bug.cgi?id=324968, 303389 and 307158; WebKit pull requests 54700 and 58044
- https://letsencrypt.org/docs/rate-limits/ and https://letsencrypt.org/docs/profiles/
- https://tailscale.com/kb/1153/enabling-https and https://tailscale.com/kb/1312/serve
- https://developer.mozilla.org/en-US/docs/Web/Security/Secure_Contexts
- https://publicsuffix.org/list/public_suffix_list.dat
- Search results only, pages not opened (unverified): the AVM Fritz!Box rebind-protection article, the Netgate pfSense DNS-rebinding docs, the Pi-hole rebinding FAQ, notes on service workers with self-signed certificates. The Plex support page refused automated fetches.
