#!/usr/bin/env bash
# The server's unit and integration tests, split over several CI runners with no test lost (docs/project/development.md, "CI tiers").
#
#   scripts/ci-test-parts.sh run K N [--skip NAME ...]   part K of N: list every test, take every N-th name of the sorted list, run exactly those
#   scripts/ci-test-parts.sh check DIR N                 DIR holds the files of all N parts: same list everywhere, no name twice, none missing
#
# The split is by name and round robin, so the slow tests spread over the parts and nothing has to be kept up to date. Each part is one `cargo test`
# process, so the engine's `real_time_turn()` still limits the wall-clock tests (cargo-nextest, one process per test, would not). A part fails when the
# number of tests it ran is not the number it was given. Files go to $TEST_PARTS_DIR (default target/test-parts).
set -u
export LC_ALL=C
here="$(cd "$(dirname "$0")" && pwd)"
dir="${TEST_PARTS_DIR:-target/test-parts}"
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"
die() { echo "ci-test-parts: $*" >&2; exit 1; }

slowest() { # files of "seconds name" lines
  echo "### The 20 slowest server tests"
  echo
  echo "| Seconds | Test |"
  echo "|---:|---|"
  cat "$@" | sort -rn | awk 'NR <= 20 { print "| " $1 " | `" $2 "` |" }'
}

case "${1:-}" in
run)
  k="${2:?part}"; n="${3:?number of parts}"; shift 3
  mkdir -p "$dir" || die "cannot make $dir"
  list="$dir/list.raw"
  cargo test -p skyctl-server -- --list --format=terse "$@" > "$list" || die "listing the tests failed"
  sed -n 's/: test$//p' "$list" | sort > "$dir/all-$k.txt"
  [ -s "$dir/all-$k.txt" ] || die "no tests listed"
  [ -z "$(uniq -d "$dir/all-$k.txt")" ] || die "a test name is in two test binaries: $(uniq -d "$dir/all-$k.txt")"
  awk -v k="$k" -v n="$n" '(NR - 1) % n == k - 1' "$dir/all-$k.txt" > "$dir/part-$k.txt"
  total=$(wc -l < "$dir/all-$k.txt" | tr -d ' '); mine=$(wc -l < "$dir/part-$k.txt" | tr -d ' ')
  echo "part $k of $n: $mine of $total tests"
  names=()
  while IFS= read -r t; do names+=("$t"); done < "$dir/part-$k.txt"
  # --report-time needs a nightly-only flag; the variable is given to the test binaries only (the runner), so nothing is compiled differently
  host="$(rustc -vV | sed -n 's/^host: //p' | tr 'a-z-' 'A-Z_')"
  export "CARGO_TARGET_${host}_RUNNER=env RUSTC_BOOTSTRAP=1"
  log="$dir/run-$k.log"
  "$here/ci-rust-tests.sh" -p skyctl-server -- --exact -Zunstable-options --report-time "${names[@]}" 2>&1 | tee "$log"
  status=${PIPESTATUS[0]}
  sed -n 's/^test \([^ ]*\) .*\.\.\. [A-Za-z]* <\([0-9.]*\)s>$/\2 \1/p' "$log" > "$dir/times-$k.txt"
  { echo "Part $k of $n: $mine of $total server tests."; echo; slowest "$dir/times-$k.txt"; } >> "$summary"
  [ "$status" -eq 0 ] || exit "$status"
  # the first run only: a retry prints its own result lines after the "running them once more" line
  ran=$(awk '/^=== .* running them once more/ { exit } /^test result:/ { for (i = 1; i < NF; i++) if ($(i+1) ~ /^(passed|failed|ignored);/) s += $i } END { print s + 0 }' "$log")
  echo "part $k ran $ran of the $mine tests it was given"
  [ "$ran" = "$mine" ] || die "part $k ran $ran tests, not $mine"
  ;;
check)
  d="${2:?dir}"; n="${3:?number of parts}"
  for k in $(seq 1 "$n"); do
    [ -s "$d/all-$k.txt" ] && [ -f "$d/part-$k.txt" ] || die "the files of part $k are missing"
    cmp -s "$d/all-1.txt" "$d/all-$k.txt" || die "part $k listed other tests than part 1"
  done
  parts=(); times=()
  for k in $(seq 1 "$n"); do parts+=("$d/part-$k.txt"); [ -f "$d/times-$k.txt" ] && times+=("$d/times-$k.txt"); done
  dup="$(cat "${parts[@]}" | sort | uniq -d)"
  [ -z "$dup" ] || die "in two parts: $dup"
  cat "${parts[@]}" | sort | cmp -s - "$d/all-1.txt" || die "the parts together are not the whole list"
  line="The $n parts hold $(cat "${parts[@]}" | wc -l | tr -d ' ') server tests; the whole list has $(wc -l < "$d/all-1.txt" | tr -d ' '). None missing, none twice."
  echo "$line"
  { echo "$line"; echo; [ ${#times[@]} -gt 0 ] && slowest "${times[@]}"; } >> "$summary"
  [ ${#times[@]} -gt 0 ] && slowest "${times[@]}"
  true
  ;;
*) die "usage: run K N [--skip NAME ...] | check DIR N" ;;
esac
