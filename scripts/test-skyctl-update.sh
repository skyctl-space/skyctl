#!/bin/sh
# Static checks of the update helper's package parts (ADR 0098): the template unit, the polkit rule, the request folder, the package assets. The helper's own
# behaviour is tested in crates/update-helper (cargo test).
set -eu
here="$(cd "$(dirname "$0")" && pwd)"
pk="$here/../packaging"
fail=0
has() { grep -Eq "$2" "$1" || { echo "FAIL: $3"; fail=1; }; }
hasnt() { grep -Eq "$2" "$1" && { echo "FAIL: $3"; fail=1; }; return 0; }
has "$pk/skyctl-update@.service" '^ExecStart=/usr/lib/skyctl/skyctl-update-helper %i$' "the template's ExecStart is the helper with %i only"
has "$pk/skyctl-update@.service" '^Type=oneshot' "the template is a oneshot"
hasnt "$pk/skyctl-update@.service" '^\[Install\]' "the template is never enabled"
has "$pk/skyctl-update@.service" '^NoNewPrivileges=yes' "the helper cannot gain privileges"
has "$pk/skyctl.service" '^RuntimeDirectory=skyctl-wifi skyctl-update$' "skyctl.service makes /run/skyctl-update"
# the polkit rule names exactly the app verbs of the helper, and only "start"
verbs="$(grep '^pub const APP_VERBS' "$here/../crates/update-helper/src/model.rs" | grep -o '"[a-z-]*"' | tr -d '"' | sort | tr '\n' ' ')"
rule="$(sed -n '/UPDATE_RULE=/,/^RULE$/p' "$pk/skyctl-user" | grep -o 'var verbs = \[.*\]' | grep -o '"[a-z-]*"' | tr -d '"' | sort | tr '\n' ' ')"
[ "$verbs" = "$rule" ] || { echo "FAIL: the polkit rule's verbs ($rule) are not the helper's app verbs ($verbs)"; fail=1; }
has "$pk/skyctl-user" 'action.lookup\("verb"\) == "start" &&' "the rule allows start only"
has "$pk/skyctl-update-boot.service" '^ExecStart=/usr/lib/skyctl/skyctl-update-helper boot-check$' "the boot unit runs the helper's boot-check"
has "$pk/postinst" 'systemctl enable skyctl-update-boot.service' "postinst enables the boot check (never starts it)"
for a in 'skyctl-update-boot.service", "lib/systemd/system/", "644"' 'target/release/skyctl-update-helper", "usr/lib/skyctl/", "755"' 'skyctl-update@.service", "lib/systemd/system/", "644"'; do
  grep -q "$a" "$here/../crates/server/Cargo.toml" || { echo "FAIL: Cargo.toml does not install $a"; fail=1; }
done
has "$here/build-deb.sh" 'cargo zigbuild --release -p skyctl-update-helper' "build-deb.sh builds the helper"
has "$pk/postrm" '50-skyctl-update.rules' "postrm removes the polkit rule"
[ "$fail" = 0 ] && echo "ok: the update helper's unit, rule and package parts"
exit "$fail"
