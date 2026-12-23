# 0093. A fleet of independent boxes, seen from one page

- Status: Accepted (behind `SKYCTL_FLEET=1`, off by default; two simulator servers only; not run with two real boxes, in Safari or over Tailscale)
- Date: 2026-12-23
- Refines: [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md), [0065](0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (pairing and tokens), [0070](0070-go-to-a-coordinate-the-server-is-the-authority.md) (the page's policy), [0057](0057-the-box-never-depends-on-a-connected-client.md)
- Design: [deep-sky/multiscope](../project/deep-sky/multiscope/README.md)

## Context

Some people run several telescopes, each with a box of its own, and want to see them on one screen. The owner decided (2026-12-23) to build this
now, to ship it after the first deep-sky release, and that typing the second box's 6-digit code on the first box's page is what lets that page in.

## Decision

1. **The page aggregates, no box does.** The page is served by one box (the *home box*) and talks directly to each other box with a key for that
   box, kept in the browser. No box holds another's password or key, and none is a point of failure for the others.
2. **The flag.** Without `SKYCTL_FLEET=1` the fleet routes answer 404, no header differs, no preflight is answered that was not before, and a key
   bound to an origin gives its origin nothing.
3. **Pairing.** `POST /api/auth/pair` answers the preflight of a page on another box, and on the right code gives a **token, never a cookie**,
   bound to that page's `Origin`. The origin is not written into any list: a live token made for it is what allows it, so revoking the token
   (Settings > Security), letting it expire (30 days), changing or removing the password, or resetting the box ends it. Pairing again from the
   same page replaces the key.
4. **What an origin must look like** before it may ask to pair: a private, loopback, link-local or tailnet IPv4 address, a single-label name, or a
   name under `.local`, `.lan`, `.home.arpa`, `.internal`, `.skyctl.link`, or `.ts.net` of **this box's own tailnet**. A public web site cannot
   even try a code. An origin an admin listed in Security is also accepted.
5. **The home box's list.** An admin adds another box's origin (`POST /api/fleet/peers`, tag `security`); the page's `connect-src` names each
   one, never a wildcard, and only in answers to a signed-in caller (or on an open box). Only origins are stored. `img-src` is not widened:
   pictures of another box are fetched with the key and shown from a `blob:` URL. The policy belongs to a document, so a new peer needs a reload.
6. **The key is a Device key** (ADR 0065): *watch and drive*. *Watch only* (an Observer role) is drawn greyed and is later work.
7. **Nothing moves from the all-scopes view.** The page's fleet client sends only reads (`GET /api/glance`, `GET /snapshot.jpg`) to other boxes,
   and `DELETE /api/fleet/key` to end its own key. *Open* goes to that box's own page, where its own sign-in and confirmations apply, and a
   confirmation there names the box.
8. **Reading.** `GET /api/glance` is one small object, polled; it has no field for the site, a serial number, a path or an address (its alerts
   carry the box's own notice texts, which `/api/status` shows the same key). A status socket at a glance
   rate (proposed in the design) is not built: polling every few seconds is enough for cards, and it keeps `ws:` out of the policy.

## Threat model

What is protected: the other box's controls (the mount moves), its password, and the privacy of the site.

| Threat | What stands against it | What remains |
|---|---|---|
| A public web page, opened on the LAN, guesses pairing codes | the origin rule (4); the code lives 5 minutes, is burned after 5 wrong tries, and guesses are rate limited per address | a device or page *on the local network* can try, as it could already without a browser; it can burn a waiting code |
| Another page uses the pairing route to sign a browser in | only a token is given cross-origin, never a cookie; a request carrying the box's cookie from another origin is refused; `Access-Control-Allow-Credentials` is never sent | none known |
| CSRF with the victim's cookie or cached Basic | unchanged: only the box's own origin may use them | none known |
| A stolen key used from another web page | a bound token with another page's `Origin` is refused | a script that sends no `Origin` can use a stolen key, like any token |
| Script injected into the home page (XSS) reads the keys | the page's policy (no inline or foreign script), no HTML sinks, safe text for neighbours' names (ADR 0070) | **an XSS on the home box is an XSS on every paired box**: the keys are in that origin's local storage |
| Somebody sniffs the LAN | nothing new: plain HTTP (ADR 0064) | the key can be read off an untrusted network, like the session cookie; use the Secure address or Tailscale there |
| The wrong box answers at an address (a new DHCP lease) | the client checks `box_id` in `/api/hello` before it sends a key | an honest-mistake guard only; a hostile box can claim any id (pinning stays open) |
| DNS rebinding against a box | unchanged Host check | none known |
| A stranger reads the home page to learn the other boxes | the policy names peers only for a signed-in caller | any signed-in device sees them |

Tokens are never put in a URL or a log; the audit log records the origin a key was made for.

## Not decided here

The joined scope (two boxes, one mount), the Observer role, pinning a box's identity, and finding boxes other than by avahi.
