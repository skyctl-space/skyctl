#!/bin/sh
# Tests the packaging of the Wi-Fi helper (ADR 0081): the units, the polkit rule that lets the app's account start the helper's app verbs and nothing else,
# the request folder, and that the package scripts never change the network. The helper's own behaviour is tested in crates/wifi-helper (cargo test).
# Run by the CI job "Docs, translations and script checks". POSIX sh; nothing here needs root or touches a network.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
pk="$here/../packaging"
tmpd=$(mktemp -d)
trap 'rm -rf "$tmpd"' EXIT
fail=0
ok() { [ "$1" = "$2" ] || { echo "FAIL: $3 (expected '$2', got '$1')"; fail=1; }; }
has() { grep -q -- "$2" "$1" || { echo "FAIL: $3"; fail=1; }; }
hasnt() { grep -q -- "$2" "$1" && { echo "FAIL: $3"; fail=1; }; return 0; }

# 0. the app's unit makes the request folder itself (the helper trusts its owner: root-set, the account's, 0700), besides the tmpfiles line
has "$pk/skyctl.service" '^RuntimeDirectory=skyctl-wifi skyctl-update$' "skyctl.service makes /run/skyctl-wifi"
has "$pk/skyctl.service" '^RuntimeDirectoryMode=0700$' "the request folder is closed to others"
has "$pk/skyctl.service" '^RuntimeDirectoryPreserve=yes$' "a restart of the app keeps the request folder"
if command -v systemd-analyze >/dev/null 2>&1; then
    systemd-analyze verify "$pk/skyctl.service" 2>&1 | grep -i "RuntimeDirectory" && { echo "FAIL: systemd-analyze objects to the RuntimeDirectory lines"; fail=1; }
fi

# 1. the template passes the instance name as the helper's one argument, and nothing else
has "$pk/skyctl-wifi@.service" '^ExecStart=/usr/lib/skyctl/skyctl-wifi-helper %i$' "the template's ExecStart is the helper with %i only"
hasnt "$pk/skyctl-wifi@.service" '^\[Install\]' "the template is never enabled"
has "$pk/skyctl-wifi@.service" '^Type=oneshot' "the template is a oneshot"
# 2. the boot check runs before NetworkManager reads its files; it and the start unit are the only enabled ones
has "$pk/skyctl-wifi-boot.service" '^Before=.*NetworkManager.service' "the boot check runs before NetworkManager"
has "$pk/skyctl-wifi-boot.service" '^ExecStart=/usr/lib/skyctl/skyctl-wifi-helper boot$' "the boot check runs the boot verb"
has "$pk/skyctl-wifi-start.service" '^After=.*NetworkManager.service' "the start unit runs after NetworkManager"
hasnt "$pk/skyctl-wifi-dhcp.service" '^\[Install\]' "the hotspot's DHCP is started by the helper, never enabled"
has "$pk/skyctl-wifi-dhcp.service" 'conf-file=/run/skyctl-wifi-dhcp/dnsmasq.conf' "the DHCP server reads the helper's own file"

# the follower of the dual hotspot is started by the helper only; stopping it (removing the package) changes no network
hasnt "$pk/skyctl-wifi-follow.service" '^\[Install\]' "the follower is started by the helper, never enabled"
has "$pk/skyctl-wifi-follow.service" '^ExecStart=/usr/lib/skyctl/skyctl-wifi-helper follow$' "the follower runs the follow verb"
has "$pk/prerm" 'systemctl stop skyctl-wifi-follow.service' "prerm does not stop the follower"

# 3. the polkit rule lists exactly the app verbs of the helper (model.rs), the account, "start", and no system verb
sed -n '/^pub const APP_VERBS/,/^\];/p' "$here/../crates/wifi-helper/src/model.rs" | grep -o '"[a-z-]*"' | tr -d '"' | sort > "$tmpd/app_verbs"
sed -n '/^pub const SYSTEM_VERBS/,/;$/p' "$here/../crates/wifi-helper/src/model.rs" | grep -o '"[a-z-]*"' | tr -d '"' | sort > "$tmpd/sys_verbs"
[ -s "$tmpd/app_verbs" ] && [ -s "$tmpd/sys_verbs" ] || { echo "FAIL: cannot read the verbs from model.rs"; exit 1; }
export SKYCTL_ROOT="$tmpd/root"
mkdir -p "$SKYCTL_ROOT/etc/polkit-1/rules.d" "$SKYCTL_ROOT/etc/tmpfiles.d"
cat > "$tmpd/systemctl" <<'F'
#!/bin/sh
exit 0
F
sh -c ". /dev/stdin; write_polkit_rules phil" <<EOT
ROOT="$SKYCTL_ROOT"
$(sed -n '/# wifi-tmpfiles:begin/,/# wifi-tmpfiles:end/p;/# rules:begin/,/# rules:end/p' "$pk/skyctl-user")
EOT
rule="$SKYCTL_ROOT/etc/polkit-1/rules.d/50-skyctl-wifi.rules"
[ -s "$rule" ] || { echo "FAIL: no wifi rule was written"; exit 1; }
sed -n 's/^    var verbs = \[\(.*\)\];$/\1/p' "$rule" | tr ',' '\n' | tr -d ' "' | sort > "$tmpd/rule_verbs"
cmp -s "$tmpd/app_verbs" "$tmpd/rule_verbs" || { echo "FAIL: the rule's verbs differ from the helper's app verbs"; diff "$tmpd/app_verbs" "$tmpd/rule_verbs"; fail=1; }
while read -r v; do
    grep -qx "$v" "$tmpd/rule_verbs" && { echo "FAIL: the rule lets the app start the system verb $v"; fail=1; }
done < "$tmpd/sys_verbs"
has "$rule" 'subject.user == "phil"' "the rule names the account"
has "$rule" 'action.lookup("verb") == "start"' "the rule allows start only"
has "$rule" 'manage-units' "the rule is about starting units"
hasnt "$rule" 'stop\|restart\|kill' "the rule never lets the app stop or restart"
# the time rule (the clock is set with automatic time off, then on again): exactly the three timedated actions, the account, nothing else
trule="$SKYCTL_ROOT/etc/polkit-1/rules.d/50-skyctl-time.rules"
[ -s "$trule" ] || { echo "FAIL: no time rule was written"; exit 1; }
for a in set-time set-timezone set-ntp; do has "$trule" "org.freedesktop.timedate1.$a\"" "the time rule lacks $a"; done
[ "$(grep -o "action.id == \"[^\"]*\"" "$trule" | wc -l | tr -d " ")" = 3 ] || { echo "FAIL: the time rule names other actions"; fail=1; }
has "$trule" 'subject.user == "phil"' "the time rule names the account"
has "$pk/postrm" '50-skyctl-time.rules' "postrm removes the time rule"
# the request folder belongs to the account; the DHCP folder to root
tm="$SKYCTL_ROOT/etc/tmpfiles.d/skyctl-wifi.conf"
has "$tm" '^d /run/skyctl-wifi 0700 phil ' "the request folder is the account's, closed to others"
has "$tm" '^d /run/skyctl-wifi-dhcp 0755 root root' "the DHCP folder is root's"
# running it again changes nothing
cp "$rule" "$tmpd/rule1"; cp "$tm" "$tmpd/tm1"
sh -c ". /dev/stdin; write_polkit_rules phil" <<EOT
ROOT="$SKYCTL_ROOT"
$(sed -n '/# wifi-tmpfiles:begin/,/# wifi-tmpfiles:end/p;/# rules:begin/,/# rules:end/p' "$pk/skyctl-user")
EOT
cmp -s "$rule" "$tmpd/rule1" && cmp -s "$tm" "$tmpd/tm1" || { echo "FAIL: writing the rule twice changes it"; fail=1; }

# 4. the package scripts never change a network: no nmcli, iw, ip, rfkill or NetworkManager in them, the Wi-Fi units are only ENABLED (never started), and only the two boot-time ones
for s in postinst prerm postrm preinst; do
    f="$pk/$s"
    grep -v '^[[:space:]]*#' "$f" | grep -nE '(^|[^a-z-])(nmcli|iw|ip|rfkill|ifconfig|wpa_cli|dhclient)[[:space:]]|NetworkManager|networking' > "$tmpd/net" && { echo "FAIL: $s touches the network:"; cat "$tmpd/net"; fail=1; }
    grep -v '^[[:space:]]*#' "$f" | grep -E 'systemctl[[:space:]]+(start|restart|reload|try-restart|reload-or-restart|stop|kill|mask)[[:space:]].*skyctl-wifi' \
        | grep -v 'systemctl stop skyctl-wifi-follow\.service' > "$tmpd/st" && { echo "FAIL: $s starts or stops a Wi-Fi unit:"; cat "$tmpd/st"; fail=1; }
done
grep -v '^[[:space:]]*#' "$pk/postinst" | grep -E 'systemctl[[:space:]]+enable.*skyctl-wifi' | grep -vE 'skyctl-wifi-(boot|start)\.service' && { echo "FAIL: postinst enables a Wi-Fi unit other than the boot check and the start unit"; fail=1; }
has "$pk/postinst" 'systemctl enable skyctl-wifi-boot.service' "the boot check is enabled"
# the units that must never be enabled by the package
grep -v '^[[:space:]]*#' "$pk/postinst" | grep -E 'enable.*(skyctl-wifi@|skyctl-wifi-dhcp)' && { echo "FAIL: the template or the DHCP unit is enabled"; fail=1; }
# the polkit rule and the tmpfiles file are removed with the package, the state folder is not (the last known good stays)
has "$pk/postrm" '50-skyctl-wifi.rules' "postrm removes the wifi rule"
hasnt "$pk/postrm" 'skyctl-wifi/\|/var/lib/skyctl-wifi' "postrm leaves the helper's state alone"

# 5. the package carries the helper and its units, and needs iw
cargo_toml="$here/../crates/server/Cargo.toml"
for a in 'target/release/skyctl-wifi-helper", "usr/lib/skyctl/", "755"' 'skyctl-wifi@.service", "lib/systemd/system/", "644"' 'skyctl-wifi-boot.service' 'skyctl-wifi-start.service' 'skyctl-wifi-dhcp.service' 'skyctl-wifi-follow.service'; do
    has "$cargo_toml" "$a" "the package does not list $a"
done
grep -E '^depends = ' "$cargo_toml" | grep -q ', iw,' || { echo "FAIL: the package does not depend on iw"; fail=1; }
grep -E '^depends = ' "$cargo_toml" | grep -q 'dnsmasq-base' && grep -E '^depends = ' "$cargo_toml" | grep -q 'nftables' || { echo "FAIL: dnsmasq-base and nftables must be Depends (without them the hotspot and the rescue cannot start)"; fail=1; }
# the helper's own unit names are not the names of packaged units (systemd refuses a transient unit that has a packaged one's name)
for t in skyctl-wifi-revert skyctl-wifi-hotspot skyctl-wifi-rescue; do
    [ -e "$pk/$t.service" ] || [ -e "$pk/$t.timer" ] && { echo "FAIL: $t is also a packaged unit"; fail=1; }
    grep -q "\"$t\"" "$here/../crates/wifi-helper/src/infra.rs" || { echo "FAIL: $t is not a timer name of the helper"; fail=1; }
done
# the prerm puts a pending change back in the keyfiles only
has "$pk/prerm" 'skyctl-wifi-helper revert-files' "prerm does not revert a pending trial's keyfiles"
# the start unit must not hold multi-user.target while the rescue waits
has "$pk/skyctl-wifi-start.service" '^Type=simple' "the start unit is Type=simple"
has "$here/build-deb.sh" 'cargo zigbuild --release -p skyctl-wifi-helper' "build-deb.sh builds the helper"
# the old command is retired (ADR 0081, decision 9): it is not in the package and no script or package file installs or calls it
grep -q 'packaging/skyctl-hotspot"' "$cargo_toml" && { echo "FAIL: skyctl-hotspot is still in the package"; fail=1; }
[ -e "$pk/skyctl-hotspot" ] && { echo "FAIL: packaging/skyctl-hotspot still exists"; fail=1; }
grep -rIl 'usr/bin/skyctl-hotspot\|sudo skyctl-hotspot' "$pk" "$here/build-deb.sh" 2>/dev/null | grep . && { echo "FAIL: a package file still names the old skyctl-hotspot command"; fail=1; }

[ "$fail" = 0 ] && echo "ok: the Wi-Fi helper's units, rule and package scripts"
exit $fail
