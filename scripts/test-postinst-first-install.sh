#!/bin/sh
# Tests issue #511 without a Pi: (1) the postinst's first-install decision (the function is cut out of packaging/postinst between the first-install
# markers), (2) packaging/skyctl-user run on a fake root (SKYCTL_ROOT) with fake id/usermod/systemctl: a first install picks the person's account,
# `skyctl-user skyctl` puts it back, an upgrade run from a normal login keeps it, and the polkit rules always name the account that runs the service.
# Run by the CI job "Docs, translations and script checks". POSIX sh.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
tmpd=$(mktemp -d)
trap 'rm -rf "$tmpd"' EXIT
fail=0
ok() { [ "$1" = "$2" ] || { echo "FAIL: $3 (expected '$2', got '$1')"; fail=1; }; }

sed -n '/# first-install:begin/,/# first-install:end/p' "$here/../packaging/postinst" > "$tmpd/fn.sh"
[ -s "$tmpd/fn.sh" ] || { echo "FAIL: markers not found in packaging/postinst"; exit 1; }
. "$tmpd/fn.sh"

# fake commands: id (uid 0 for no argument; 1000 for pi and phil; 0 for root; unknown otherwise), usermod, systemctl, getent
mkdir -p "$tmpd/bin"
cat > "$tmpd/bin/id" <<'F'
#!/bin/sh
case "$1" in
    -u) [ -z "${2:-}" ] && { echo 0; exit 0; }; case "$2" in pi|phil) echo 1000;; root) echo 0;; skyctl) echo 999;; *) exit 1;; esac;;
    -gn) echo "$2";;
    pi|phil|skyctl|root) exit 0;;
    *) exit 1;;
esac
F
for c in usermod chown; do printf '#!/bin/sh\nexit 0\n' > "$tmpd/bin/$c"; done
printf '#!/bin/sh\nexit 1\n' > "$tmpd/bin/getent"
# systemctl: `show -p User --value skyctl.service` reads the fake drop-in like systemd would; the rest does nothing
cat > "$tmpd/bin/systemctl" <<'F'
#!/bin/sh
if [ "$1" = show ]; then sed -n 's/^User=//p' "$SKYCTL_ROOT/etc/systemd/system/skyctl.service.d/user.conf" 2>/dev/null; fi
exit 0
F
chmod +x "$tmpd/bin/"*
export PATH="$tmpd/bin:$PATH"

D="$tmpd/none"
# (1) the decision
ok "$(first_install_user '' "$D" phil)" phil "first install by a normal login picks it"
ok "$(first_install_user '0.28.0-1' "$D" phil)" "" "an upgrade does not"
ok "$(first_install_user '' "$D" '')" "" "no sudo user"
ok "$(first_install_user '' "$D" root)" "" "root"
ok "$(first_install_user '' "$D" nobody)" "" "an unknown account"
touch "$tmpd/dropin"
ok "$(first_install_user '' "$tmpd/dropin" phil)" "" "a drop-in is there already"

# (2) the whole story on a fake root
export SKYCTL_ROOT="$tmpd/root"
mkdir -p "$SKYCTL_ROOT/etc/polkit-1/rules.d" "$SKYCTL_ROOT/etc/tmpfiles.d" "$SKYCTL_ROOT/var/lib/skyctl"
SUF="$here/../packaging/skyctl-user"
su() { sh "$SUF" "$@"; }
DROP="$SKYCTL_ROOT/etc/systemd/system/skyctl.service.d/user.conf"
rules_for() { # the account named by every rule
    n=0; for f in "$SKYCTL_ROOT"/etc/polkit-1/rules.d/50-skyctl-*.rules; do n=$((n+1)); grep -q "subject.user == \"$1\"" "$f" || { echo "FAIL: $f does not name $1"; fail=1; }; done
    ok "$n" 9 "nine rules are there (the time rule included)"
}
postinst_step() { # what the postinst does with $1 = previous version, SUDO_USER = $2
    u=$(first_install_user "$1" "$DROP" "$2")
    [ -n "$u" ] && su --no-restart "$u" >/dev/null
    su --write-rules
}
postinst_step '' phil
ok "$(su)" phil "first install: the service runs as the person"
rules_for phil
su skyctl >/dev/null
ok "$(su)" skyctl "skyctl-user skyctl: back to the service account"
rules_for skyctl
postinst_step '0.28.0-1' phil
ok "$(su)" skyctl "an upgrade from a normal login keeps skyctl (issue #511)"
rules_for skyctl
postinst_step '0.28.0-1' phil
su pi >/dev/null
rules_for pi
postinst_step '0.29.0-1' ''
ok "$(su)" pi "an unattended upgrade keeps pi"
rules_for pi
ok "$(cat "$SKYCTL_ROOT/etc/systemd/system/skyctl-stack.service.d/user.conf" | sed -n 's/^User=//p')" pi "the stacker follows"
# a computer without polkit: nothing written, no error
rm -rf "$SKYCTL_ROOT/etc/polkit-1"; su --write-rules; ok "$?" 0 "no polkit is no error"
[ "$fail" = 0 ] && echo "ok: only a first install picks the account; the polkit rules follow the account"
exit $fail
