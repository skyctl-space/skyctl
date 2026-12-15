#!/bin/sh
# Read-only health check of a computer running SkyCtl (a Raspberry Pi, or an x86-64 Linux computer): is it set up the way docs/guide/pi-setup.md
# (and, for a laptop or a mini PC, docs/guide/linux-computer.md) describes?
#   skyctl-check                (installed with the package; or scripts/pi-check.sh from a checkout; no changes are made)
# Prints OK, WARN (works, but see the guide) or FAIL for each item; the exit status is 1 if anything failed.
FAIL=0; WARN=0
ok()   { printf 'OK    %s\n' "$1"; }
warn() { printf 'WARN  %s\n' "$1"; WARN=$((WARN+1)); }
bad()  { printf 'FAIL  %s\n' "$1"; FAIL=$((FAIL+1)); }
have() { command -v "$1" >/dev/null 2>&1; }
active() { systemctl is-active --quiet "$1" 2>/dev/null; }
API=${SKYCTL_API:-${RUSTFLARE_API:-https://localhost:8443}} # rustflare-legacy: the old name works until 0.27
# With a password the box answers nobody without a credential, loopback included (there is no exemption for the machine itself). The box writes a
# read-only token for its own tools at each start (<state>/local-read-token, 0600, readable by root and the service account): it is tried first, then
# SKYCTL_TOKEN, then SKYCTL_PASSWORD (environment or /etc/default/skyctl). The credential goes to curl on its standard input (-K -), never on the
# command line where `ps` would show it.
setting() { eval "v=\${$1:-}"; [ -n "$v" ] || v=$(sed -n "s/^$1=//p" /etc/default/skyctl 2>/dev/null | tail -n 1 | tr -d "\"'"); printf '%s' "$v"; }
STATE_DIR=$(setting SKYCTL_STATE_DIR); STATE_DIR=${STATE_DIR:-/var/lib/skyctl}
LOCAL=$(cat "$STATE_DIR/local-read-token" 2>/dev/null || sudo -n cat "$STATE_DIR/local-read-token" 2>/dev/null || true)
TOKEN=$(setting SKYCTL_TOKEN); PASSWORD=$(setting SKYCTL_PASSWORD)
esc() { printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'; }
auth_config() {
  if [ -n "$LOCAL" ]; then printf 'header = "Authorization: Bearer %s"\n' "$(esc "$LOCAL")"
  elif [ -n "$TOKEN" ]; then printf 'header = "Authorization: Bearer %s"\n' "$(esc "$TOKEN")"
  elif [ -n "$PASSWORD" ]; then printf 'user = "skyctl:%s"\n' "$(esc "$PASSWORD")"; fi
}
status() { auth_config | curl -sk -m 8 -K - "$API/api/status" 2>/dev/null || auth_config | curl -s -m 8 -K - http://localhost:8080/api/status 2>/dev/null; }

echo "== Services"
active skyctl && ok "recorder service is running" || bad "skyctl.service is not running"
if active skyctl-stack; then ok "stacker service is running"; else warn "skyctl-stack.service is not running (stacking is off)"; fi
systemctl is-enabled --quiet skyctl 2>/dev/null && ok "recorder starts at boot" || bad "recorder is not enabled at boot"

echo "== Memory"
TOTAL=$(awk '/MemTotal/{print int($2/1024)}' /proc/meminfo)
if grep -qw memory /sys/fs/cgroup/cgroup.controllers 2>/dev/null; then ok "memory cgroup controller is on (the stacker's MemoryMax is enforced)"
else warn "memory cgroup controller is off: MemoryMax is ignored. On a Raspberry Pi run: sudo skyctl-memcg, then reboot"; fi
BUF=$(status | python3 -c 'import sys,json; print(json.load(sys.stdin)["capture"]["buffer_mb"])' 2>/dev/null)
if [ -n "$BUF" ]; then
  if [ "$BUF" -gt $((TOTAL * 60 / 100)) ]; then warn "RAM buffer is ${BUF} MB of ${TOTAL} MB: more than 60 % leaves little for the system, the stacker and the page cache (4096 suits an 8 GB Pi)"
  else ok "RAM buffer is ${BUF} MB of ${TOTAL} MB"; fi
else warn "could not read the buffer size from the recorder"; fi
SW=$(cat /proc/sys/vm/swappiness); [ "$SW" -le 20 ] && ok "vm.swappiness is $SW" || warn "vm.swappiness is $SW: under memory pressure the kernel may swap the recording buffer to compressed RAM; 10 is advised"

echo "== Priorities"
P=$(pgrep -x skyctl-serve | head -1)
if [ -n "$P" ]; then
  NI=$(ps -o ni= -p "$P" | tr -d ' '); [ "$NI" -lt 0 ] && ok "recorder runs at nice $NI" || warn "recorder runs at nice $NI (the package sets -5: reinstall the package or check a unit override)"
  OOM=$(cat /proc/$P/oom_score_adj); [ "$OOM" -lt 0 ] && ok "recorder is protected from the out-of-memory killer ($OOM)" || warn "recorder's OOM score adjustment is $OOM"
fi
S=$(pgrep -x skyctl-stack | head -1)
if [ -n "$S" ]; then
  A=$(awk '/Cpus_allowed_list/{print $2}' /proc/$S/status); ALL=$(cat /sys/devices/system/cpu/online 2>/dev/null)
  PINF=/etc/systemd/system/skyctl-stack.service.d/10-cpu-pinning.conf
  tr -d '\0' < /proc/device-tree/model 2>/dev/null | grep -q '^Raspberry Pi' && ISPI=1 || ISPI=0
  if [ -e "$PINF" ]; then
    [ "$A" != "$ALL" ] && ok "stacker is confined to cores $A (the drop-in $PINF)" || warn "$PINF is there but the stacker may run on every core ($A): sudo systemctl daemon-reload && sudo systemctl restart skyctl-stack"
  elif [ "$ISPI" = 1 ]; then
    warn "stacker is not pinned to cores: the package writes $PINF on a Raspberry Pi with four cores (see /usr/share/skyctl/); deleted on purpose?"
  else
    ok "stacker is not pinned to cores (the default on this machine: only a Raspberry Pi is pinned)"
  fi
fi
GOV=$(cat /sys/devices/system/cpu/cpu0/cpufreq/scaling_governor 2>/dev/null); [ -n "$GOV" ] && ok "CPU governor: $GOV"

echo "== Power, heat, clock"
if have vcgencmd; then
  T=$(vcgencmd get_throttled 2>/dev/null | cut -d= -f2)
  [ "$T" = "0x0" ] && ok "no under-voltage or throttling since boot" || warn "firmware reports $T since boot (0x1/0x10000 under-voltage: use the official 27 W supply; 0x4/0x40000 throttled; 0x8/0x80000 soft temperature limit)"
  vcgencmd measure_temp 2>/dev/null | sed 's/^/OK    CPU /'
fi
[ "$(timedatectl show -p NTPSynchronized --value 2>/dev/null)" = yes ] && ok "clock is synchronised" || warn "clock is not synchronised (Go to Sun and the pointing use it); wait a minute after boot, or check the network"

echo "== Storage"
J=/var/lib/skyctl/skyctl.json
[ -r "$J" ] || J=/var/lib/skyctl/rustflare.json # rustflare-legacy: a box that has not started the new version yet
if [ -r "$J" ]; then
  DIR=$(python3 -c 'import json; print(json.load(open("'$J'")).get("data_dir",""))' 2>/dev/null)
  UUID=$(python3 -c 'import json; print(json.load(open("'$J'")).get("data_dir_uuid") or "")' 2>/dev/null)
  [ -n "$UUID" ] && ok "capture drive is remembered by its UUID ($UUID)" || warn "storage has no UUID (an internal folder, or a drive selected by an old version: select it again in More > Storage)"
  if [ -d "$DIR" ]; then
    FS=$(findmnt -no FSTYPE -T "$DIR" 2>/dev/null); FREE=$(df -Pm "$DIR" | awk 'NR==2{print $4}')
    ok "capture folder $DIR is there ($FS, ${FREE} MB free)"
    case "$FS" in vfat) warn "the drive is FAT32: files split at 4 GB (works, but exFAT or ext4 avoids it)";; esac
    case "$DIR" in /media/*|/mnt/*|/run/media/*) :;; *) warn "the capture folder is on the Pi's own SD card, not a drive";; esac
  else bad "capture folder $DIR does not exist (drive not mounted?)"; fi
else warn "no settings file yet ($J)"; fi

echo "== Services that are not needed for observing"
for u in apt-daily.timer apt-daily-upgrade.timer; do systemctl is-enabled --quiet $u 2>/dev/null && warn "$u is enabled: package work can start in the middle of a session (guide: Services)"; done
active packagekit && warn "PackageKit is running (package manager of the desktop; not needed)"
active nfs-blkmap && warn "nfs-blkmap is running and not needed unless you use NFS"
active rpcbind && warn "rpcbind is listening on the network and is not needed unless you use NFS"
active bluetooth && ok "bluetooth is on (needed for the ZWO AM3 over Bluetooth)" || warn "bluetooth is off (needed only for the AM3 over Bluetooth)"
active avahi-daemon && ok "avahi is on (the <name>.local address works)" || warn "avahi is off: <name>.local will not resolve, use the IP address"

echo
echo "$FAIL failed, $WARN warnings"
[ "$FAIL" = 0 ]
