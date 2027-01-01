#!/usr/bin/env python3
"""Splits the browser tests of the full suite into shards of about the same duration (docs/project/testing.md, "Decided 2026-12-31", item 5).

Playwright's own `--shard=k/n` splits by the number of tests, and the tests differ by a factor of a thousand (1,600 of them take under 2 s, a few take a
minute), so the shards came out at 17.5 to 24.5 minutes. Here the unit is the spec FILE, with the seconds it took on every project it runs in (the sum over
the phone, the desktop and the others): files are placed, longest first, in the shard that is shortest so far. A shard then runs
`npx playwright test e2e/a.spec.ts e2e/b.spec.ts ...` (every project that has those files).

  ci-browser-shards.py plan [N]        print the shards as the JSON list the workflow's matrix reads: [{"id","name","args"}] (N defaults to 5)
  ci-browser-shards.py check [N]       fail when a spec file is in no shard or in two (run by the docs job; a file the table does not know gets the median)
  ci-browser-shards.py update DIR...   rewrite web/e2e/durations.json from the Playwright JSON reports found under the folders (the artifacts
                                       `playwright-report-*` of a full run: `gh run download <run> -p 'playwright-report-*'`)
  ci-browser-shards.py show [N]        print each shard's seconds, for a look at the balance

Keep durations.json fresh by running `update` after a full run when the balance has drifted (`show` says); a stale table only makes the shards uneven, never
drops a test, because `check` proves that every file on disk is in exactly one shard.
"""
import json, os, sys, glob, statistics

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
E2E = os.path.join(ROOT, "web", "e2e")
TABLE = os.path.join(E2E, "durations.json")
DEFAULT_SHARDS = 5


def spec_files():
    return sorted(os.path.relpath(p, os.path.join(ROOT, "web")) for p in glob.glob(os.path.join(E2E, "*.spec.ts")))


def load():
    try:
        with open(TABLE) as f:
            return json.load(f).get("seconds", {})
    except FileNotFoundError:
        return {}


def plan(n):
    files = spec_files()
    known = load()
    median = statistics.median(known.values()) if known else 1.0
    weight = {f: float(known.get(os.path.basename(f), median)) for f in files}
    bins = [{"files": [], "seconds": 0.0} for _ in range(n)]
    for f in sorted(files, key=lambda f: (-weight[f], f)):
        b = min(bins, key=lambda b: (b["seconds"], len(b["files"])))
        b["files"].append(f)
        b["seconds"] += weight[f]
    return bins


def shards(n):
    out = []
    for k, b in enumerate(plan(n), 1):
        out.append({"id": str(k), "name": f"part {k} of {n}", "args": " ".join(sorted(b["files"]))})
    return out


def check(n):
    files = spec_files()
    seen = {}
    for s in shards(n):
        for f in s["args"].split():
            if f in seen:
                sys.exit(f"{f} is in two shards")
            seen[f] = s["id"]
    missing = [f for f in files if f not in seen]
    if missing or len(seen) != len(files):
        sys.exit(f"not in a shard: {missing}")
    print(f"ci-browser-shards: {len(files)} spec files in {n} shards, each once")


def update(dirs):
    total = {}
    reports = [p for d in dirs for p in glob.glob(os.path.join(d, "**", "report.json"), recursive=True)]
    if not reports:
        sys.exit("no report.json found")

    def walk(suite):
        for sp in suite.get("specs", []):
            for t in sp.get("tests", []):
                sec = sum(r.get("duration", 0) for r in t.get("results", [])[-1:]) / 1000.0  # the run that counted, not the retry's earlier tries
                total[sp["file"]] = total.get(sp["file"], 0.0) + sec
        for c in suite.get("suites", []):
            walk(c)

    for p in reports:
        for s in json.load(open(p)).get("suites", []):
            walk(s)
    table = {os.path.basename(f): round(v, 1) for f, v in sorted(total.items())}
    with open(TABLE, "w") as f:
        json.dump({"note": "Seconds per spec file over every project, from the Playwright reports of a full CI run. Read by scripts/ci-browser-shards.py; refresh with its `update` command.", "seconds": table}, f, indent=1)
        f.write("\n")
    print(f"{len(table)} files, {sum(table.values()) / 60:.1f} minutes in {len(reports)} reports")


def main(argv):
    cmd = argv[1] if len(argv) > 1 else "plan"
    if cmd == "update":
        return update(argv[2:])
    n = int(argv[2]) if len(argv) > 2 else DEFAULT_SHARDS
    if cmd == "plan":
        print(json.dumps(shards(n), separators=(",", ":")))
    elif cmd == "check":
        check(n)
    elif cmd == "show":
        for k, b in enumerate(plan(n), 1):
            print(f"part {k} of {n}: {b['seconds'] / 60:5.1f} min, {len(b['files'])} files")
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main(sys.argv)
