#!/usr/bin/env bash
# The fast gate's proof for a change to the workflows or the scripts that decide what runs: every workflow parses as YAML, has jobs, every job's `needs` names a
# job of the same file, and the shell scripts of CI parse (bash -n). Cheap (a second), needs only python3 with PyYAML (a runner has it).
set -u
cd "$(dirname "$0")/.."
python3 - <<'PY' || exit 1
import glob, sys, yaml
bad = 0
for f in sorted(glob.glob(".github/workflows/*.yml")):
    try:
        d = yaml.safe_load(open(f))
        jobs = d["jobs"]
        assert isinstance(jobs, dict) and jobs, "no jobs"
        for name, j in jobs.items():
            needs = j.get("needs", [])
            for n in ([needs] if isinstance(needs, str) else needs):
                assert n in jobs, f"job {name} needs {n}, which is not a job"
    except Exception as e:
        print(f"FAIL: {f}: {e}"); bad = 1
sys.exit(bad)
PY
rc=0
for f in scripts/ci-scope.sh scripts/test-ci-scope.sh scripts/ci/*.sh scripts/ci-rust-tests.sh scripts/ci-test-parts.sh scripts/test-ci-tag-covered.sh; do
  bash -n "$f" || { echo "FAIL: $f does not parse"; rc=1; }
done
python3 -I -m py_compile scripts/ci-tag-covered.py || rc=1
[ "$rc" = 0 ] && echo "check-workflows: all parse"
exit "$rc"
