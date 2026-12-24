#!/usr/bin/env bash
# The Rust unit tests for CI, with one visible retry of the tests that failed (docs/project/development.md, "Flaky tests: the rules").
#
#   scripts/ci-rust-tests.sh [cargo test arguments]     (default: --workspace)
#
# The whole suite runs once. When it fails, only the tests that failed run again, once, alone (so a loaded runner is not the reason they fail a
# second time). If they all pass the job passes, and the job summary names each of them: a flaky test is a bug to fix, not a pass to ignore, and
# the list is how it is seen. If one fails again the job fails. A failure that is not a test (a build error, a panic outside a test) is never retried.
set -u
args=("$@")
[ ${#args[@]} -eq 0 ] && args=(--workspace)
log="$(mktemp)"
summary="${GITHUB_STEP_SUMMARY:-/dev/null}"

cargo test "${args[@]}" 2>&1 | tee "$log"
status=${PIPESTATUS[0]}
[ "$status" -eq 0 ] && { rm -f "$log"; exit 0; }

# "test engine::roi_tests::x ... FAILED" lines name the failed tests
failed=()
while IFS= read -r line; do failed+=("$line"); done < <(sed -n 's/^test \(.*\) \.\.\. FAILED\( <.*\)\{0,1\}$/\1/p' "$log" | sort -u)
if [ ${#failed[@]} -eq 0 ]; then
  echo "The run failed without a failed test (a build error or a crash): not retried."
  exit "$status"
fi

echo
echo "=== ${#failed[@]} test(s) failed; running them once more, alone ==="
printf '  %s\n' "${failed[@]}"
exact=()
for t in "${failed[@]}"; do exact+=("$t"); done
# the retry names the failed tests itself: only cargo's arguments are kept, not the filters after `--`
cargo_args=()
for a in "${args[@]}"; do [ "$a" = -- ] && break; cargo_args+=("$a"); done
if cargo test "${cargo_args[@]}" -- --exact "${exact[@]}"; then
  {
    echo "### Flaky Rust tests (failed once, passed alone on the retry)"
    echo
    for t in "${failed[@]}"; do echo "- \`$t\`"; done
    echo
    echo "Each one is a timing or isolation bug in the test, or a race in the app: see docs/project/development.md, \"Flaky tests: the rules\"."
  } >> "$summary"
  for t in "${failed[@]}"; do echo "::warning title=Flaky Rust test::$t failed once and passed on the retry"; done
  exit 0
fi
exit 1
