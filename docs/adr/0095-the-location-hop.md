# 0095. The location hop

- Status: Proposed (nothing is built; the code comes with the setup track, slice 1, P6.S1.4)
- Date: 2026-12-15
- Refines: [0094](0094-a-box-has-a-name-and-a-first-run-setup-kept-on-the-box.md) (the wizard's location step)
- Research: `docs/project/first-run-and-pairing-ux-2026-12-14.md` (section 5), `docs/project/setup-track-plan-2026-12-15.md` (P6.S1.4)

## Context

The wizard wants the observing site from the phone in the person's hand. A browser gives a page the phone's location only on a secure page
(HTTPS or `localhost`), and the box serves plain HTTP on the local network, so the box's own page cannot ask. The site (latitude, longitude)
is the most private thing the box learns, and it must not pass through anything that keeps it.

## Decision

1. **A hop through a project-hosted static page.** The box's page opens, by a top-level navigation, one static HTML file in the project's GitHub
   Pages build (`https://skyctl-space.github.io/skyctl/location/`, pinned as a constant in the page's code, never configurable, until the
   project's own domain is verified). That page, a secure context, asks the phone for its position and sends the person back to the box.
   Typing the numbers stays open at every point: setup never depends on the hop.
2. **The handshake nonce.** `POST /api/site/handshake` makes a random nonce, kept in the box's memory only, single use, valid 10 minutes, lost
   at restart on purpose, and answers `{nonce, expires_in: 600, return_urls[]}` (the box's name URL and its IP URL). The nonce, the return
   addresses and the box's name travel to the static page in the URL's **fragment**, so no request to the project's host carries them.
3. **The return and the confirm.** The static page navigates back with the position in the fragment of the box's own address
   (`#site=lat,lon,accuracy&n=<nonce>`), so it reaches the box's page and not its server. The box's page removes the fragment from the address
   bar at once, asks `POST /api/site/handshake/check {nonce}` (single use) and shows what it got, drawn on the box with no map tiles and no
   request to a map server. **Nothing is applied until the person taps `Use`**, which calls the existing `PUT /api/site`. A link with no valid
   nonce is ignored.
4. **The return address rule.** The static page navigates only to a URL that, parsed with the `URL` class and checked after parsing, is `http:`,
   has no user-info, has the path `/`, and has a host that is a name ending in `.local`, a private, link-local or tailnet IPv4 address (10/8,
   172.16/12, 192.168/16, 169.254/16, 100.64/10), an IPv6 address in fc00::/7 or fe80::/10, or `localhost`. Anything else is refused and no
   coordinates leave the phone. The page prints the target in large type before the tap. A list of hostile URLs is a test that runs in CI.
5. **What the helper page may learn: nothing it keeps.** It is one readable file with no server code, no analytics, no cookies and no storage
   (`localStorage`, `sessionStorage` and IndexedDB are never touched). It reads the fragment, calls the phone's geolocation (the permission
   prompt is the browser's) and navigates. It never sends the coordinates, the nonce or the box's address anywhere. All the project's host can
   see is what any visit shows: a phone fetched a static page, and nothing of the box. It must not log, store, send, embed a third-party
   script or fetch a map; a change to that file is reviewed like a change to the box.
6. **A fallback in view before the tap**: the IP address as a second button (for a phone that cannot resolve `.local`) and a `Copy` button for
   the numbers. When the page cannot be reached (a box with no internet), the hop is greyed with that reason and typing is the way.
7. **One sentence on the screen and on the static page**: "The coordinates go from the phone to this box only. The project page does not store
   or send them."

## Alternatives considered

- HTTPS on the box with a private certificate. Removed on 2026-12-14: the phone had to install a certificate, which defeated the point.
- Ask the browser anyway. Browsers refuse on a plain-HTTP page.
- An automatic redirect once the position arrives. A failed navigation would lose the numbers; one tap back keeps them on the page.
- A hosted service that relays the position. It would hold the coordinates, which the design exists to avoid.
- The Tailscale HTTPS name. It needs the remote-access slice and a tailnet; the wizard comes first.

## Consequences

The hop adds a project-hosted dependency that is a trust anchor: whoever controls the static page could change where it sends the person (the
return rule limits that to private addresses that the person reads on the page). The page lives in the repository and changes by pull request.
A Home Screen app on iOS leaves for Safari on the hop, so setup is done in the browser tab and the Home Screen is added after. A top-level
navigation from HTTPS to HTTP is allowed by iOS Safari and Android Chrome; the owner checks both phones. A box on a public address cannot use
the hop by the rule; typing works.
