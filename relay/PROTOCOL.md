# Relay wire format, version 1

This is what a box (slice H2) implements. `test-vectors.json` holds signed examples and answers that both sides must reproduce; the relay's tests read it and the box's tests should too. Base URL: the relay's HTTPS address (decided at deployment). Server to server only: there is no CORS.

## Keys, ids, encodings

- The box makes one Ed25519 key pair and keeps the private key (never sent anywhere). The public key is the 32 raw bytes, written as **base64url without padding** (43 characters). The text must be canonical (re-encoding the decoded bytes gives the same text).
- **id**: 12 characters `[a-z2-7]`, chosen by the relay at random on registration. The box's full name is `<id>.<box-zone>` (the zone is returned by registration in `name`).
- **nonce**: 16 to 32 random bytes as base64url without padding (22 to 43 characters, canonical), new for every request.
- **timestamp**: Unix seconds in decimal ASCII, no sign, no fraction. Must be within 300 s of the relay's clock (either way).
- **signature**: Ed25519 over the UTF-8 bytes of the canonical string, base64url without padding (86 characters).

## Request

Every request except `GET /v1/health` carries these headers:

| Header | Value |
| --- | --- |
| `X-Skyctl-Id` | the box id, or `-` for `POST /v1/register` |
| `X-Skyctl-Timestamp` | as above |
| `X-Skyctl-Nonce` | as above |
| `X-Skyctl-Signature` | as above |
| `Content-Type` | `application/json` exactly, on every request that is not a DELETE |

No query string, no fragment. Bodies are at most 1024 bytes of UTF-8 JSON, one object with exactly the listed keys (an extra or missing key is `bad_request`).

### The canonical string

Seven lines joined by `\n` (no trailing newline):

```
SKYCTL-RELAY-V1
<METHOD, upper case>
<PATH, e.g. /v1/address>
<timestamp text as sent>
<nonce text as sent>
<id text as sent, or ->
<lower-case hex SHA-256 of the exact body bytes (of the empty string when there is no body)>
```

The body that is hashed is the byte string sent on the wire, so sign what you send.

## Calls

| Call | Body | Success | Notes |
| --- | --- | --- | --- |
| `POST /v1/register` | `{"box_pubkey":"<43 chars>"}` | 201 `{"id","name"}` (200 with the same answer when this key is registered already) | Signed with the key being registered (id `-`): proves possession. Rate limited per source address and globally. |
| `PUT /v1/address` | `{"ip":"192.168.1.20"}` | 200 `{"name","ttl"}` | Publishes the A record `<id>.<zone>`. IPv4 dotted quad only, in 10/8, 172.16/12, 192.168/16 (100.64/10, the carrier-NAT and Tailscale range, is refused on purpose); anything else is `ip_not_allowed` (IPv6 is refused in version 1). TTL 120. |
| `PUT /v1/challenge` | `{"token":"<43 chars base64url>"}` | 200 `{"name","ttl","expires_in"}` | Sets TXT `_acme-challenge.<id>.<zone>`. The token is the DNS-01 value (base64url SHA-256, 43 characters). At most 2 values; a third removes the oldest. Values vanish after 600 s. |
| `DELETE /v1/challenge` | none | 200 `{"ok":true}` | Remove the box's TXT values (call it after the order, valid or not). |
| `DELETE /v1/box` | none | 200 `{"ok":true}` | Removes every record and the registration; the id is never reused. |
| `GET /v1/health` | none, unsigned | 200 `{"ok":true,"v":1}` | For the delegation monitor. |

All answers are JSON with `Cache-Control: no-store`.

## Errors

`{"error":"<code>"}` with these statuses. The box must not retry a 4xx except `rate_limited` (wait for `Retry-After`) and `clock_skew` (fix the clock, see ADR 0023).

| Status | Code | Meaning |
| --- | --- | --- |
| 400 | `bad_json`, `bad_request` | not one JSON object with exactly the keys; bad query; bad public key |
| 401 | `unauthorized` | missing or malformed header, unknown id, wrong key, bad signature (all the same answer) |
| 401 | `clock_skew` | timestamp more than 300 s off |
| 401 | `replay` | this nonce was used already (valid signature, repeated request) |
| 404 / 405 | `not_found`, `method_not_allowed` | |
| 413 | `too_large` | body over 1024 bytes |
| 415 | `bad_content_type` | |
| 422 | `ip_not_allowed`, `bad_token` | the value is well formed JSON but not allowed |
| 429 | `rate_limited` | `Retry-After: 3600` |
| 502 | `upstream_error` | the DNS host failed; try again later |
| 503 | `try_again` | no free id found (practically never) |

## Order of checks (the box can rely on it)

Size, content type, headers, clock, key lookup, signature, nonce (stored only after a valid signature), per-box rate limit, body schema, value rules, DNS write.
