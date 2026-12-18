#!/bin/sh
# Tests packaging/skyctl-remote (ADR 0069, P6.S3.3): the helper runs as root and may be started by the service account, so it must refuse every verb but its
# two, take no extra argument, and pin Tailscale's apt source to the systems the project names. Nothing is installed and nothing touches the network: the
# verb check runs before anything else, and the source functions are cut out of the helper (between the tailscale-source markers) and run as they are.
# Run by the CI job "Docs, translations and script checks" and, with the installed copy, by the amd64 install test.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
helper="${1:-$here/../packaging/skyctl-remote}"
tmpd=$(mktemp -d)
trap 'rm -rf "$tmpd"' EXIT
fail=0
expect() { [ "$1" = "$2" ] || { echo "FAIL: $3 (expected '$2', got '$1')"; fail=1; }; }

# 1. every other verb, no verb, two verbs, odd spellings: exit 64 and one line on stderr, before the root check (this test does not run as root)
for v in "" install operator tailscale-up tailscale-install-x TAILSCALE-INSTALL "tailscale-install " "tailscale-install;id" '$(id)' "../tailscale-install" -h --help rm; do
    sh "$helper" "$v" >"$tmpd/out" 2>"$tmpd/err"; expect "$?" 64 "verb '$v' is refused"
    [ -s "$tmpd/err" ] || { echo "FAIL: the refusal of '$v' says nothing"; fail=1; }
done
sh "$helper" >/dev/null 2>&1; expect "$?" 64 "no verb is refused"
sh "$helper" tailscale-install tailscale-operator >/dev/null 2>&1; expect "$?" 64 "two verbs are refused"
sh "$helper" tailscale-signin tailscale-install >/dev/null 2>&1; expect "$?" 64 "signin with another verb is refused"
sh "$helper" tailscale-install extra >/dev/null 2>&1; expect "$?" 64 "an extra argument is refused"
# the three verbs are accepted by the check, and then ask for root (77) when run by anyone else
if [ "$(id -u)" != 0 ]; then
    sh "$helper" tailscale-install >/dev/null 2>&1; expect "$?" 77 "tailscale-install is a verb (then wants root)"
    sh "$helper" tailscale-operator >/dev/null 2>&1; expect "$?" 77 "tailscale-operator is a verb (then wants root)"
    sh "$helper" tailscale-signin >/dev/null 2>&1; expect "$?" 77 "tailscale-signin is a verb (then wants root)"
fi

# 2. the helper reads nothing from the caller: no "$@" use after the verb, no eval, no environment-driven path
grep -nE '\beval\b|\$@|\$\*' "$helper" >"$tmpd/bad" && { echo "FAIL: the helper uses more than its one argument or an eval:"; cat "$tmpd/bad"; fail=1; }
grep -q '^set -eu' "$helper" || { echo "FAIL: the helper does not start with set -eu"; fail=1; }

# the sign-in verb refuses a box that is not signed out, and sets the operator in the same command as the sign-in
grep -q 'BackendState.*NeedsLogin' "$helper" && grep -q 'tailscale up --operator=' "$helper" \
    || { echo "FAIL: tailscale-signin does not check NeedsLogin or does not set the operator with the sign-in"; fail=1; }
# 3. Tailscale's source is pinned
sed -n '/# tailscale-source:begin/,/# tailscale-source:end/p' "$helper" > "$tmpd/fn.sh"
[ -s "$tmpd/fn.sh" ] || { echo "FAIL: markers not found in the helper"; exit 1; }
. "$tmpd/fn.sh"
for pair in debian:bookworm debian:trixie raspbian:bookworm ubuntu:jammy ubuntu:noble ubuntu:resolute; do
    expect "$(tailscale_source "${pair%%:*}" "${pair##*:}")" "${pair%%:*} ${pair##*:}" "$pair is supported"
done
for pair in debian:bullseye debian:sid ubuntu:focal ubuntu:bionic ubuntu:noble-x fedora:40 arch: :noble ubuntu: "ubuntu:jammy;id" linuxmint:wilma; do
    expect "$(tailscale_source "${pair%%:*}" "${pair##*:}")" "" "$pair is refused"
done
expect "$(tailscale_arch amd64)" amd64 "amd64"
expect "$(tailscale_arch arm64)" arm64 "arm64"
for a in armhf i386 riscv64 "" "amd64;id"; do expect "$(tailscale_arch "$a")" "" "architecture '$a' is refused"; done
expect "$(tailscale_apt_line ubuntu noble arm64)" \
    "deb [signed-by=/usr/share/keyrings/tailscale-archive-keyring.gpg arch=arm64] https://pkgs.tailscale.com/stable/ubuntu noble main" "the apt line"
expect "$(tailscale_apt_line debian bookworm amd64)" \
    "deb [signed-by=/usr/share/keyrings/tailscale-archive-keyring.gpg arch=amd64] https://pkgs.tailscale.com/stable/debian bookworm main" "the apt line of Debian 12"

# 4. the unit and the polkit rule name exactly the three instances
unit="$here/../packaging/skyctl-remote@.service"
grep -q '^ExecStart=/usr/lib/skyctl/skyctl-remote %i$' "$unit" || { echo "FAIL: the unit does not pass its instance name to the helper"; fail=1; }
grep -q 'skyctl-remote@tailscale-install.service' "$here/../packaging/skyctl-user" && grep -q 'skyctl-remote@tailscale-operator.service' "$here/../packaging/skyctl-user" \
    && grep -q 'skyctl-remote@tailscale-signin.service' "$here/../packaging/skyctl-user" \
    || { echo "FAIL: the polkit rule does not name the three instances"; fail=1; }
[ "$(grep -c 'skyctl-remote@' "$here/../packaging/skyctl-user")" = 1 ] || { echo "FAIL: the polkit rule names another instance"; fail=1; }

[ "$fail" = 0 ] && echo "ok: the remote-access helper takes three verbs and refuses the rest; its apt source is pinned"
exit $fail
