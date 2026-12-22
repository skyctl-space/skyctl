# 16. Optional HTTPS (private CA) and password (HTTPS removed 2026-12-14)

Date: 2026-11-21
Status: Accepted, partly superseded: the private-CA HTTPS part is gone; the password part is refined by [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md); trusted HTTPS is [0085](0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md) (the private-certificate HTTPS was removed 2026-12-14; the password is refined by [0064](0064-sessions-and-an-argon2id-password-replace-http-basic.md); trusted HTTPS is now [0085](0085-a-secure-address-a-trusted-https-name-for-the-box-through-a-project-run-dns-relay.md))

## Context

The server had no access control and only plain HTTP. Browsers (iOS in particular) only share geolocation over a secure context, and a password over plain HTTP is not protected. The target is a Pi on a field Wi-Fi, used from an iPhone Home Screen app.

## Decision

- **Password**: optional (`RUSTFLARE_PASSWORD`), enforced by a middleware using HTTP Basic (any user name), compared in constant time. Basic needs no login page, works for the `<img>` live view and the WebSocket, and the browser remembers it.
- **HTTPS**: optional; enabled when `server.crt`/`server.key` exist in the TLS folder. `rustflare-tls` creates a private CA and a server certificate signed by it (SAN: host names and IPs, 800 days because iOS rejects more than 825). rustls with the `ring` provider (no C toolchain beyond what cross-compiling already uses). The plain-HTTP port then only serves the CA certificate and redirects the rest, so a phone can bootstrap trust.
- A bare self-signed certificate was rejected: iOS warns on every visit and location permission is unreliable with it. A public certificate needs a domain and internet access in the field.

## Consequences

- Default behaviour is unchanged (plain HTTP, no password).
- The phone must trust the CA once (documented in docs/guide/phone-setup.md).
- Not an internet-facing design: no rate limiting, one shared password.

## Addendum 2026-12-14: the HTTPS part is removed, the password stays

The private-certificate HTTPS setup (`rustflare-tls`, the HTTPS listener on port 8443, the certificate download and the redirect, and the `axum-server` and `rustls` dependencies) was removed. The owner found it far too cumbersome for a regular user: a script on the Pi, a certificate profile to install and trust on every phone, and different steps on iPhone, Android and computers. Existing installs are not migrated and there is no deprecation period: a folder of old certificates is ignored, and the app serves plain HTTP only, on its normal address (port 8080).

- **The password stays** and does not change: HTTP Basic, any user name. Over plain HTTP it is not encrypted, so the documentation and the setting's hint say so: use it on a network you trust. A session and login design is planned separately.
- **The phone's location** is not offered: a browser shares it only on a secure page. The screen says so and asks for the latitude and longitude.
- **A secure page** will come from a remote link (Tailscale or Cloudflare, planned), not from a certificate on the Pi.

**Now (ADR 0059):** the password is set in `/etc/default/skyctl` as `SKYCTL_PASSWORD` (`RUSTFLARE_PASSWORD` still works until 0.27, and a box that had it is migrated by the package). The text above says what it said when it was decided.
