#!/usr/bin/env bash
# The fleet (ADR 0093) on two simulator boxes: box B gets a password and a pairing code, box A names it, the code gives a key bound to A's page,
# the key reads B's glance from A's origin and no other, and revoking it ends both. Needs a release server and curl.
#   scripts/sim/fleet.sh [path/to/skyctl-server]     ports: FLEET_PORT (19641) and the next one
set -euo pipefail
BIN=${1:-./target/release/skyctl-server}
P=${FLEET_PORT:-19641}
A=http://127.0.0.1:$P
B=http://127.0.0.1:$((P + 1))
D=$(mktemp -d)
pids=()
cleanup() { for p in "${pids[@]}"; do kill "$p" 2>/dev/null || true; wait "$p" 2>/dev/null || true; done; rm -rf "$D"; }
trap cleanup EXIT
for n in 0 1; do
  SKYCTL_FLEET=1 SKYCTL_REMOTE_BIND=off "$BIN" --bind 127.0.0.1:$((P + n)) --data-dir "$D/$n/data" --config-file "$D/$n/cfg.json" >"$D/$n.log" 2>&1 &
  pids+=($!)
done
for u in "$A" "$B"; do for _ in $(seq 100); do curl -fs "$u/api/hello" >/dev/null 2>&1 && break; sleep 0.1; done; done
field() { sed -n "s/.*\"$1\":\"\([^\"]*\)\".*/\1/p"; }
code_of() { curl -s -o /dev/null -w '%{http_code}' "$@"; }
want() { [ "$2" = "$1" ] || { echo "FAIL: $3: got $2, wanted $1"; exit 1; }; echo "ok: $3"; }
json=(-H 'content-type: application/json')

curl -fs -c "$D/cookie" -X PUT "$B/api/auth/password" "${json[@]}" -H "origin: $B" -d '{"new":"correct horse battery"}' >/dev/null
curl -fs -X POST "$A/api/fleet/peers" "${json[@]}" -d "{\"origin\":\"$B\"}" >/dev/null
want 1 "$(curl -sD - -o /dev/null "$A/" | grep -ci "connect-src 'self' $B;")" "A's policy names B"
CODE=$(curl -fs -b "$D/cookie" -X POST "$B/api/auth/pairing" "${json[@]}" -H "origin: $B" -d '{"label":"fleet"}' | field code)
want 403 "$(code_of -X POST "$B/api/auth/pair" "${json[@]}" -H 'origin: https://example.com' -d "{\"code\":\"$CODE\",\"token\":true}")" "a public page cannot pair"
KEY=$(curl -fs -X POST "$B/api/auth/pair" "${json[@]}" -H "origin: $A" -d "{\"code\":\"$CODE\",\"label\":\"A\",\"token\":true}" | field token)
want 200 "$(code_of "$B/api/glance" -H "origin: $A" -H "authorization: Bearer $KEY")" "A's page reads B's glance"
want 403 "$(code_of "$B/api/glance" -H 'origin: http://other.local' -H "authorization: Bearer $KEY")" "another page with the same key is refused"
want 401 "$(code_of "$B/api/glance")" "no key, no glance"
want 403 "$(code_of -X POST "$B/api/mount/park" "${json[@]}" -H "origin: $A" -H "authorization: Bearer $KEY" -d '{}')" "the key cannot move the mount"
want 403 "$(code_of "$B/api/status" -H "authorization: Bearer $KEY")" "the key cannot read the status"
want 204 "$(code_of -X DELETE "$B/api/fleet/key" -H "origin: $A" -H "authorization: Bearer $KEY")" "the key ends itself"
want 401 "$(code_of "$B/api/glance" -H "authorization: Bearer $KEY")" "the ended key reads nothing"
echo "fleet: all checks passed"
