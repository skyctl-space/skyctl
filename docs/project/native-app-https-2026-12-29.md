# HTTPS between the phone apps and the box: proposals (2026-12-29)

A proposal for the owner and Alejandro. **Nothing here is decided.** It recommends; the owner decides, and an ADR is written then (a draft is at the end).

Related: [ADR 0085 (Secure address)](../adr/0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) and its design [secure-address.md](secure-address.md); [ADR 0016](../adr/0016-optional-https-and-password.md) (the private-certificate HTTPS, removed 2026-12-14); [ADR 0065](../adr/0065-roles-come-from-the-route-tags-and-pairing-by-a-qr-code-or-a-6-digit-code.md) (pairing, Host and Origin lists); [ADR 0069](../adr/0069-remote-access-is-tailscale-only-through-a-loopback-listener-that-always-authenticates.md) (Tailscale); [ADR 0070](../adr/0070-go-to-a-coordinate-the-server-is-the-authority.md) (CSP). The apps: [skyctl-ios](https://github.com/skyctl-space/skyctl-ios) (Swift, `WKWebView`), [skyctl-android](https://github.com/skyctl-space/skyctl-android) (Kotlin, `WebView`, Android 13 and later).

## 1. What the problem really is

There are three separate reasons to want https in the apps. They have different answers, so they are kept apart here.

| Reason | Who is hit | Is it solved today? |
| --- | --- | --- |
| **Speed.** WebKit runs JavaScript and WebAssembly without its JIT on a plain `http://` page that is not loopback (measured in Safari 2026-12-19 and 2026-12-21: a WebAssembly loop about 20 times slower, sky map frames 70 to 97 ms against 17 ms; WebKit bug 324968, closed by Apple as intended, see [secure-address.md](secure-address.md) section 1). Chrome and Firefox were not affected in those tests. | iPhone and iPad (every iOS browser and `WKWebView` use WebKit). Android `WebView` is Chromium: not expected to be hit, **not measured**. | **iOS app: worked around, simulator only.** The app serves the box's page from `http://127.0.0.1:<port>` through its own loopback relay (`SkyCtl/Core/Relay.swift`), because loopback is exempt from the rule. Measured on the iOS 27.2 simulator: 6 to 12 times slower without it. **Not measured on a real iPhone.** |
| **Secure-context features.** Geolocation, clipboard write, service workers, Web Share, the Wake Lock and others exist only on a secure context. | Every browser on `http://<box>.local`. | **iOS app: yes in principle**, because `http://127.0.0.1` is a secure context (loopback is "potentially trustworthy"). **Android app: no** on `http://<box>.local` or an IP: the page is not a secure context. The probe reports it (`secure`, `geolocation`, `wakeLock`). |
| **Privacy and integrity on the network.** On plain http anyone on the same Wi-Fi can read the password at sign-in, the session cookie and every picture, and an active attacker can change the page (and through it, move the mount). | Everyone on a shared Wi-Fi (a club, a star party, a campsite). The box's own hotspot is WPA2, so this matters most on other people's networks. | **No.** The loopback relay keeps the network leg in plain http. Only the Secure address (ADR 0085) and Tailscale give https today, and both need internet at some point. |

So the speed case on iOS may already be closed by the relay, the secure-context case is open on Android, and the privacy case is open on both. **The first step is to measure on real phones** (option 0), because the answer decides how much of the rest is needed.

## 2. What exists today

- **The box:** plain http on 8080 (and 80). A TLS listener exists for the Secure address only (`crates/server/src/securename/tls.rs`): rustls with the `ring` provider, port 443 or else 8443, served only while it holds a valid publicly trusted certificate for `<id>.skyctl.link`, the same router behind it (access layer, CSP, `nosniff`), a `__Host-skyctl_session` cookie there (`Secure`, `Path=/`, no `Domain`), no HSTS, never a redirect from http. `rcgen` is already a dependency (for the ACME client).
- **Pairing:** `POST /api/auth/pairing` answers a 6-digit code and a `qr_url` of the form `http://<host>/#pair=<id>.<secret>`, the secret in the fragment only, valid 5 minutes, once; refused while the box has no password. `GET /api/hello` is public and answers the box id and version.
- **iOS app:** finds boxes by Bonjour (`_skyctl._tcp`), address, Tailscale name, Secure address or QR code; ranks addresses (Secure, local name, local IP, Tailscale); puts the loopback relay in front of every plain-http address. The relay accepts only requests that carry a random per-session cookie and rewrites `Host` and the page's own `Origin` to the box's. The independent review (skyctl-ios issue #1) notes that the multi-box (fleet) page probably breaks behind the relay (the origin is `127.0.0.1:<port>`), to verify.
- **Android app:** the same addresses and ranking, no relay; `network_security_config` allows cleartext in general and the app itself refuses plain http to anything that is not a private address (`BoxAddress.kt`). No `onReceivedSslError` handler (so a certificate error is a refusal, the default).
- **Speed test:** `probe.js` in both apps (the same loops as `web/src/sky/jitProbe.ts`) reports `js_ms`, `wasm_ms`, `ref_ms`, `ratio`, `slow` (ratio 5 or more, the threshold of `jitProbe.ts`), `secure`, whether the WebSocket and `/api/hello` work, and the user agent. The iOS `Spike` app opens an address directly (no relay) and has a **Measure** button; the iOS app's debug build runs it with `-probe <file>`; the Android debug build runs it after each page load and logs it under `SkyCtlProbe`.

## 3. The options

### 0) Measure first (no code)

Run the probe on a real iPhone and a real Android phone, on the same box, in these cases. Each case: open, wait for the page, measure three times, keep the worst and the best.

| Case | iOS | Android |
| --- | --- | --- |
| a. `http://<box>.local:8080` loaded directly | `Spike` app, Address `http://<box>.local:8080`, **Measure** | debug app, `adb shell am start -n local.skyctl.mobile/.MainActivity --es open <box>.local:8080`, `adb logcat -s SkyCtlProbe` |
| b. the same box through the app as shipped | SkyCtl app debug build with `-probe` (loopback relay, `http://127.0.0.1:<port>`) | same as a. (no relay) |
| c. `https://` with a public certificate | `Spike`, the Tailscale name `https://<box>.<tailnet>.ts.net` or the Secure address | the app, same address |
| d. Safari / Chrome on the phone, `http://<box>.local:8080` | Safari, with the sky map open: the slow-mode chip shows or not | Chrome |

What to report per case: `origin`, `secure`, `js_ms`, `wasm_ms`, `ref_ms`, `ratio`, `slow`, `ws`, and the phone model and OS version. The decision rule: **a ratio of 5 or more is slow** (`SLOW_RATIO` in `jitProbe.ts`).

What the answers decide:
- iOS a. slow and b. fast: the relay works on a device; the speed case is closed for the app; the rest of this note is about privacy and Android's secure context.
- iOS b. slow: the relay does not help on a device; https inside the app (A or B) becomes the speed fix too, and urgent.
- Android a. fast: no speed case on Android (expected); `secure: false` there confirms the secure-context gap.

Effort: an hour with a phone and a box. Store risk: none (debug builds).

### A) A per-box self-signed certificate, pinned by the app

**What it is.** The box makes its own key and a self-signed certificate once (rcgen, already a dependency), keeps the key on its own disk (0600, like the Secure address key) and serves it on a TLS port. The app learns the certificate's **SPKI SHA-256 fingerprint** at pairing and from then on accepts **that key and nothing else** for that box. Browsers are not involved: for them the box stays plain http (and the Secure address where set up).

**How the app learns the pin.**
- **QR code (best):** the pairing `qr_url` gains the pin in its fragment, e.g. `#pair=<id>.<secret>&spki=<base64url>`. The QR is read off the box's own screen by the person, so the pin is as trustworthy as the screen it came from.
- **6-digit code, Bonjour or a typed address:** the app reads the pin from `GET /api/hello` over plain http, which an attacker on the network could change. So the app shows a short form of it ("box key ends 7K3Q-…") on first use, the box shows the same on its Settings > Pair a device screen, and the person confirms (trust on first use, the SSH model). A box with no password cannot pair today; for those, first use is the only check.
- **Rotation:** the box keeps the same key for its life (no reason to rotate a self-signed key on a schedule; the certificate's dates are not what the app checks). A deliberate reset (Settings, "make a new key") means every app pairs again; the app says "this box's key changed" and refuses until then, never silently accepts.

**Where the pin is checked: two ways.**
- **A1, in the web view.** iOS: `WKNavigationDelegate.webView(_:didReceive:completionHandler:)` with `NSURLAuthenticationMethodServerTrust`, compare the leaf's SPKI hash, answer `.useCredential` or `.cancelAuthenticationChallenge`. Android: `WebViewClient.onReceivedSslError`, compare `error.certificate` (its X.509 form) with the pin, `handler.proceed()` only on a match, `handler.cancel()` otherwise. See section 4 for what the stores and the engines say about each.
- **A2, in the iOS loopback relay (recommended for iOS).** The web view keeps talking plain http to `127.0.0.1` (which is what makes it fast and a secure context), and the **relay** connects to the box over TLS with `NWParameters(tls:)` and a verify block (`sec_protocol_options_set_verify_block`) that checks the pin. The web view never sees a certificate, so there is no web-view trust override at all, no question about JIT or secure context, and WebSocket and downloads go through the same pinned pipe. The change is in `Relay.swift` only (`NWParameters(tls: nil, ...)` today). Android has no relay; A1 is its path (or a relay of its own, a bigger change).

**Box side.**
- **Port:** the same TLS listener and port as the Secure address (443, else 8443), choosing the certificate by SNI in the rustls `ResolvesServerCert`: the Secure address name gets the public certificate, everything else (a `.local` name, an IP address, no SNI at all) gets the self-signed one. One port, no new firewall rule, and a box with no Secure address still has https for the apps.
- **Names in the certificate (SAN):** `<hostname>.local`, `localhost`, and the box's current IP addresses are optional, because the pin, not the name, is what the app checks. Keep the SAN to the `.local` name and leave IPs out (they change; a pinned check ignores them anyway). A1 on iOS needs care here: answering the challenge with the server trust skips the name check only if the app builds the credential itself after its own check.
- **Coexistence:** plain http on 8080 and 80 stays, unchanged, for browsers; never a redirect. A browser that opens `https://<box>.local:443` by hand sees a certificate warning, which is expected and documented ("use the app, the Secure address, or http").
- **Cookies:** the TLS listener already marks requests as `Https` and issues `__Host-skyctl_session`. On the self-signed side that is right for A1 (the page origin is `https://<box>.local`). Under A2 the page origin is `http://127.0.0.1:<port>` and the cookie the web view sees must stay a plain one: the relay must strip or rename `Secure`/`__Host-` on the way in, or the box must know the connection is the app's relay. This is the one real design point of A2; it is small but needs a test.
- **CSP and same-origin:** unchanged under A2 (the page's origin is the relay's, as today). Under A1 the page is `https://<box>.local:443`: `connect-src 'self'` covers `wss://` to the same host and port; downloads are same-origin; mixed content is not an issue as long as nothing on the page names an `http://` URL of the box itself (the fleet's peer list does: peers on http from an https page are blocked as mixed content, so the fleet page would need peers on https too).

**What the person sees.** Nothing new if they pair by QR. With the 6-digit code or Bonjour: one extra line on first use, "Check that the box shows the same key: 7K3Q-…" with Yes / No. Later: nothing, unless the key changes.

**Offline in a field:** works fully, no internet ever. This is A's main strength over B and C.

**Effort:** box side about 2 to 3 days (key and certificate at first start, SNI choice in the resolver, the pin in `/api/hello` and the pairing QR, the Settings line, tests); iOS A2 about 1 to 2 days (TLS in the relay, the pin store, the cookie point, tests); Android A1 about 1 to 2 days; a hardware check on each phone.

### B) A public certificate through the Secure address (`skyctl.link`)

**What it is.** ADR 0085, already built: the box gets a Let's Encrypt wildcard for `*.<id>.skyctl.link` by DNS-01 through the project's relay, and serves it on 443 or 8443. The apps already know this address kind (`.skyctl.link`, ranked first).

- **For:** standard trust, nothing special in the apps; the same address works in Safari and is fast there; it is the answer for browsers either way.
- **Against:** needs the internet to register and about once a month to renew (every three weeks from 2029); an expired certificate locks the https address and the person falls back to http; some home routers block a public name that resolves to a private address (DNS rebinding protection); depends on a service the project runs and the owner pays for; opt-in today; production certificates, a Pi and an iPhone are not tested yet (plan-1.0 L11).
- **Offline in a field:** works with the box's hotspot (it answers DNS for its own names, ADR 0081 addendum) as long as the certificate is still valid. A box that has been offline for three months does not have one.
- **Store risk:** none.
- **Effort:** none in the apps beyond what is built; the server side is built.

### C) Tailscale HTTPS

**What it is.** `https://<box>.<tailnet>.ts.net` with Tailscale's Let's Encrypt certificate (ADR 0069; the one-tap consent is in Settings > Remote access). The apps already know the address kind.

- **For:** built, standard trust, works away from home.
- **Against:** two apps and an account on the phone, about 8 steps; the phone's Tailscale must be on; with no internet in a field, a direct connection between two devices that already know each other may still work, but it is not something to promise.
- **Store risk:** none. **Effort:** none.

### D) A custom scheme served by the app (`skyctl://`) — why not

`WKURLSchemeHandler` (iOS) or `shouldInterceptRequest` (Android) can serve the page under a scheme the app owns. Not proposed:
- a custom scheme is not a secure context on WebKit (only `https`, `wss`, `file` and loopback are, unless the app registers it, which WebKit does not offer publicly), and whether WebKit runs the JIT there is unknown;
- WebSockets do not go through a scheme handler at all (`/api/ws` would still go to the box on `ws://`), and Android's `shouldInterceptRequest` cannot see request bodies, so POSTs would break;
- the origin would be `skyctl://...`, which the box's Host, Origin and CSRF rules would all need to learn.

The iOS loopback relay already gives the good half of this idea (a local origin that is a secure context) with none of these problems.

## 4. Store and engine rules (what the documents say)

Read 2026-12-29. Where a point comes from reading WebKit's or Chromium's source on `main`, not from a document, it says so; a shipped iOS or WebView version may differ.

**Apple (iOS).**
- **Custom trust is a documented use.** Apple's "Performing manual server trust authentication" names the case: "You want to accept server credentials that would otherwise be rejected by the system. For example, ... a development server that uses a self-signed certificate." No App Store rule against custom trust evaluation was found (a negative, so unverified). One limit: "You cannot loosen server trust requirements for an ATS-protected domain"; a `.local` name or a private IP falls under `NSAllowsLocalNetworking`, which the app already sets.
- **What needs a justification in review:** `NSAllowsArbitraryLoads`, `...ForMedia`, `...InWebContent`, `NSExceptionAllowsInsecureHTTPLoads` and `NSExceptionMinimumTLSVersion` ("Preventing insecure network connections"). `NSAllowsLocalNetworking` is not on that list. The app's `NSExceptionDomains` entries with `NSExceptionAllowsInsecureHTTPLoads` are, so plain http to private IPs already needs one sentence in review; A does not change that (http stays for the relay's first contact and for boxes not yet upgraded).
- **IP addresses since iOS 17:** Apple's `NSAllowsLocalNetworking` page says "In iOS 17 ... ATS no longer allows connections to IP addresses by default. Add individual IP addresses and ... CIDR ranges in the NSExceptionDomains dictionary." This answers a doubt in skyctl-ios issue #1 (item 2: the CIDR keys may be ignored): Apple documents CIDR ranges there. Still worth one device test.
- **JIT and https with custom trust (from source):** the trigger of the JIT-less mode is `response.url().protocolIs("http") && !isLocalHostOrLoopbackIPAddress(host)` (`NetworkResourceLoader.cpp`). The certificate plays no part, so an `https://` page reached with custom trust (A1) is not caught by it, and a loopback http page (the relay) is not either. `isSecureContext` on an A1 page is probably true (WebKit decides it from the scheme), unverified.
- **A public switch exists** since iOS 26.4: `WKWebpagePreferences.securityRestrictionMode`; its `MaximizeCompatibility` mode lists "JavaScript JIT compilation disabled (interpreter-only execution)". Whether setting another mode keeps the http heuristic off is **unverified**, and worth one test in option 0 because it would be the cheapest fix of all for speed (it does nothing for privacy).
- **WebSocket under A1 (from source):** WebKit `main` hands `wss` challenges to the navigation delegate (`NetworkSessionCocoa.mm`). Older reports say it did not (Apple developer forum thread 120869, WebKit bug 140197). Under A2 the question does not arise.

**Google (Android).**
- **Play's rule on `onReceivedSslError`** ("Remediation for unsafe implementation of WebViewClient.onReceivedSslError handler"): "It is not safe to ignore most SSL errors"; an app "may be flagged if it does not contain sufficient checks for certificate validity"; "just checking the return value of getPrimaryError is not sufficient". The fix Google gives: "invoke SslErrorHandler.proceed() whenever the certificate presented by the server meets your expectations, and invoke SslErrorHandler.cancel() otherwise." **A pin check before `proceed()` is what that text asks for.** The API reference is stricter in tone ("should always call cancel() and never proceed past errors"), and the Play scanner is automatic, so there is some review risk: low, not zero.
- **WebView remembers the decision:** "The decision to call proceed() or cancel() may be retained". In Chromium it is kept per host and **exact certificate**, in memory (`AwSSLHostStateDelegate`), so later requests do not reach the handler; `WebView.clearSslPreferences()` clears it. Because it is tied to the certificate, proceeding only on a pin match stays safe.
- **Subresources** go through the same handler or the remembered decision (from source). **`wss`:** probably the same path, unverified.
- **Service workers fail** on a page with a bypassed certificate error ("An SSL certificate error occurred when fetching the script", `service_worker_loader_helpers.cc`). So A1 on Android gives no service worker. SkyCtl does not use one today; it rules out an offline page cache later.
- **`network_security_config` does reach WebView's certificate check**: Chromium's `android_webview/SECURITY.md` says WebView "inherits certain security policies from the Android OS and the application, particularly regarding network-security-config.xml"; it checks through `X509TrustManagerExtensions` with the host name. But a trust anchor there must be a certificate shipped in the APK, and each box has its own, so it does not fit A. Whether `domain-config` matches `.local` names or IPs, and whether `pin-set` is enforced in WebView, is unverified. There is no `androidx.webkit` API for custom server trust (a negative, unverified).
- **`isSecureContext` after `proceed()`:** unverified, probably true (it is decided from the origin).

**Consequence for the design.** A2 (the pin in the iOS relay) needs no web-view trust override, so none of the iOS points above apply to it. A1 is allowed by the words of both stores; on Android it costs the service worker and carries a small scanner risk.

## 5. Decision table

| | 0 Measure | A2 Pin in the iOS relay | A1 Pin in the web view | B Secure address | C Tailscale | D Custom scheme |
| --- | --- | --- | --- | --- | --- | --- |
| Privacy on the Wi-Fi | - | yes | yes | yes | yes | no |
| Fast on iOS | tells us | yes (the relay) | to check | yes (Home Screen icon in Safari; in the app through the relay or directly) | yes | unknown |
| Secure context in the app | tells us | yes (loopback) | to check | yes | yes | no |
| Works offline in a field | - | yes, always | yes, always | while the certificate is valid | not promised | yes |
| Needs internet or an account | no | no | no | to register and renew | Tailscale account | no |
| Depends on a project service | no | no | no | yes (`relay.skyctl.link`) | no | no |
| Browsers benefit | - | no | no | yes | yes | no |
| Store-policy risk | none | none (no web-view override) | iOS low; Android low (Play's text allows a checked `proceed()`; the scanner is automatic) | none | none | low |
| Effort | 1 hour | box 2-3 d + iOS 1-2 d | box 2-3 d + 1-2 d per app | built | built | 1-2 weeks, and breaks WebSockets |
| What the person sees | - | nothing (QR) or one "same key?" line | the same | a different address to open | install Tailscale, sign in | nothing |

## 6. Recommendation

1. **Do option 0 first** (this week, on real phones). Add one case to it on iOS if cheap: the `Spike` app with `securityRestrictionMode` set explicitly, on plain http.
2. **If iOS through the relay is fast on a device: lean A, as A2 on iOS** (the pin in the relay; the web view stays on `http://127.0.0.1`, fast and a secure context, no trust override for review to question) **and A1 on Android** (a pin check in `onReceivedSslError`, `cancel()` on anything else). The box side is shared: a self-signed key made at first start, served on the Secure address's port by SNI, the pin in the pairing QR and in `/api/hello`, a "same key?" line on first use when it did not come from the QR. It works offline, needs no account and no service, and costs about a week in all.
3. **If the relay is slow on a device:** A1 on iOS too (the JIT trigger is the scheme, so a pinned `https://` page should be fast; to measure), and fix or drop the relay.
4. **Keep B (the Secure address) for browsers**, and C (Tailscale) for away from home. The apps already rank both above plain http; nothing changes there.
5. **Not D.**

Nothing found contradicts leaning A: both stores' documents allow a checked trust decision, and WebKit's JIT rule looks at the scheme, not the certificate. The two points that could still change the answer are a device result for the relay, and Play's automatic scanner.

## 7. Open questions

For the owner:
1. Is privacy on a shared Wi-Fi (a club, a star party) a goal for the first store release, or is "speed and secure context" enough for now? If only speed, the iOS relay may already be enough after option 0, and A can wait.
2. Should the box's own key be created on every box at first start (so the apps can always pin), or only when a phone app pairs?
3. A box without a password cannot pair (ADR 0065). For pinning, is trust on first use with a "same key?" line on both screens acceptable, or should pinning need pairing?
4. Should Settings > Pair a device show the key's short form permanently (so a person can check it at any time), or only during pairing?

For Alejandro:
5. Option 0 on a real iPhone and a real Android phone (the issue linked from the pull request has the steps).
6. The cookie under A2 (`__Host-` on a TLS leg while the page is `http://127.0.0.1`): rewrite in the relay, or a box-side rule for the app's relay? A preference?
7. Android: a relay like iOS's (one design for both apps, and an http loopback origin that is a secure context on Chromium too), or A1 in `onReceivedSslError`?
8. The fleet page behind the relay (skyctl-ios issue #1, item 4): fix it in the same change or separately?

## 8. ADR draft (to be numbered and written only when the owner decides)

> **NNNN. The phone apps reach the box over TLS pinned to the box's own key**
>
> - Status: Proposed (draft in docs/project/native-app-https-2026-12-29.md)
> - Related: 0016, 0065, 0069, 0070, 0085
>
> **Context.** The apps show the box's own page. On plain http the network leg is readable and changeable by anyone on the same Wi-Fi; on iOS a non-loopback http page also runs without its JIT. The Secure address (0085) needs internet to register and renew; Tailscale needs an account. A field has no internet.
>
> **Decision (proposed).** (1) Every box makes its own key and a self-signed certificate at first start, keeps the key on its disk, and serves it on the Secure address's TLS port for any name that is not its Secure address (SNI). (2) The pairing QR and `/api/hello` carry the key's SPKI SHA-256; the app pins it at first use, confirmed by the person when it did not come from the QR, and refuses any other key for that box. (3) iOS checks the pin in its loopback relay, the web view keeps `http://127.0.0.1`; Android checks it in `onReceivedSslError` (or a relay of its own). (4) Plain http stays for browsers, never redirected; the Secure address stays the browsers' https.
>
> **Consequences.** Works offline and needs no service. Browsers do not benefit. A key reset means pairing again. The relay must handle the `Secure` cookie on a loopback origin.

## Sources

Read 2026-12-29 unless said otherwise.

- Apple, Performing manual server trust authentication: https://developer.apple.com/documentation/foundation/performing-manual-server-trust-authentication
- Apple, Preventing insecure network connections (ATS exceptions and review justifications): https://developer.apple.com/documentation/security/preventing-insecure-network-connections
- Apple, `NSAllowsLocalNetworking`: https://developer.apple.com/documentation/bundleresources/information-property-list/nsapptransportsecurity/nsallowslocalnetworking
- Apple, `WKNavigationDelegate.webView(_:didReceive:completionHandler:)`: https://developer.apple.com/documentation/webkit/wknavigationdelegate/webview(_:didreceive:completionhandler:)
- Apple, `WKWebpagePreferences.securityRestrictionMode`: https://developer.apple.com/documentation/webkit/wkwebpagepreferences
- WebKit bug 324968 (JIT off on http, resolved invalid, intended): https://bugs.webkit.org/show_bug.cgi?id=324968; the trigger in `NetworkResourceLoader.cpp`: https://github.com/WebKit/WebKit/blob/main/Source/WebKit/NetworkProcess/NetworkResourceLoader.cpp
- Google Play, unsafe `onReceivedSslError` handler: https://support.google.com/faqs/answer/7071387
- Android, `WebViewClient` reference: https://developer.android.com/reference/android/webkit/WebViewClient
- Android, Network security configuration: https://developer.android.com/privacy-and-security/security-config
- Chromium, Android WebView security notes: https://chromium.googlesource.com/chromium/src/+/main/android_webview/SECURITY.md; the remembered decision: https://chromium.googlesource.com/chromium/src/+/main/android_webview/browser/aw_ssl_host_state_delegate.cc
- Tailscale, Enabling HTTPS: https://tailscale.com/kb/1153/enabling-https
- Let's Encrypt, challenge types (DNS-01): https://letsencrypt.org/docs/challenge-types/
- In this repository: [secure-address.md](secure-address.md) (the Safari measurements), `web/src/sky/jitProbe.ts`, `crates/server/src/securename/tls.rs`. In the app repositories: `SkyCtl/Core/Relay.swift`, `Spike/probe.js` (skyctl-ios), `BoxActivity.kt`, `res/xml/network.xml` (skyctl-android), and the review issues skyctl-ios #1 and skyctl-android #1.
