#!/usr/bin/env bash
# Sample cases for scripts/ci-test-parts.sh, against a fake cargo and rustc: the parts add up to the whole, and a lost test or a short run fails.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
mkdir -p "$tmp/bin"
cat > "$tmp/bin/cargo" <<'EOF'
#!/usr/bin/env bash
if [[ " $* " == *" --list "* ]]; then for i in $(seq 1 10); do echo "m::t$i: test"; done; exit 0; fi
n=0; for a in "$@"; do [[ $a == m::* ]] && { n=$((n+1)); echo "test $a ... ok <0.${n}00s>"; }; done
echo "test result: ok. $((n - ${FAKE_LOSE:-0})) passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s"
EOF
printf '#!/bin/sh\necho "host: x86_64-unknown-linux-gnu"\n' > "$tmp/bin/rustc"
chmod +x "$tmp/bin/cargo" "$tmp/bin/rustc"
fail=0
parts() { PATH="$tmp/bin:$PATH" TEST_PARTS_DIR="$tmp/p" GITHUB_STEP_SUMMARY=/dev/null "$here/ci-test-parts.sh" "$@" > "$tmp/out" 2>&1; }
ok() { parts "$@" || { echo "FAIL: ci-test-parts $* should pass"; cat "$tmp/out"; fail=1; }; }
no() { if parts "$@"; then echo "FAIL: ci-test-parts $* should fail"; fail=1; fi; }
for k in 1 2 3; do ok run $k 3; done
ok check "$tmp/p" 3
FAKE_LOSE=1 no run 1 3
cp "$tmp/p/part-2.txt" "$tmp/keep"; sed 1d "$tmp/keep" > "$tmp/p/part-2.txt"; no check "$tmp/p" 3
cat "$tmp/keep" "$tmp/p/part-1.txt" > "$tmp/p/part-2.txt"; no check "$tmp/p" 3
rm "$tmp/p/part-2.txt"; no check "$tmp/p" 3
[ "$fail" = 0 ] && echo "ci-test-parts: all cases pass"
exit "$fail"
