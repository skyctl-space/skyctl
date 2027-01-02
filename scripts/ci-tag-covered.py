#!/usr/bin/env python3
"""Decides what the CI run of a release tag has to run again (the job "Which checks are needed" in .github/workflows/ci.yml).

A release commit usually changes only the version and the release notes, and main already ran every check on the commit before it. So a tag does not run
those again when main passed on a commit that differs from the tag only in files that cannot change what the checks see (owner's decision of 2026-12-30):

  find HEAD          prints the newest commit at or before HEAD that has a successful CI run of a push to main with the full set of jobs (unit tests, the app,
                     the browser tests, both packages, the install tests), or nothing. Needs `gh` and GH_TOKEN, GITHUB_REPOSITORY.
  decide BASE HEAD   prints what changed between the two and `covered` (exit 0) when every changed file is allowed, else `not covered: <why>` (exit 1).

Allowed: docs/ (the release notes, the API description), every Markdown file, the version lines of Cargo.toml (a `version = "..."` line and nothing else) and
of Cargo.lock (the version of a skyctl crate and nothing else), the top-level version of web/package.json, web/package-lock.json and a tauri.conf.json.
Anything else, a file added or removed outside docs/, or any doubt: the complete suite.
"""
import json, os, re, subprocess, sys


def git(*a):
    return subprocess.run(["git", *a], check=True, capture_output=True, text=True).stdout


def show(rev, path):
    return git("show", f"{rev}:{path}")


def lines_ok(diff, pattern):
    for l in diff.splitlines():
        if l[:1] in "+-" and not l.startswith(("+++", "---")) and not re.fullmatch(pattern, l[1:]):
            return False
    return True


def cargo_toml_ok(base, head, path):
    return lines_ok(git("diff", "-U0", base, head, "--", path), r'version = "[^"]*"\s*')


def cargo_lock_ok(base, head, path):
    # -U1: the line before a version is the package's name; only the version of one of our own crates may change
    name = None
    for l in git("diff", "-U1", base, head, "--", path).splitlines():
        if l.startswith(("+++", "---", "diff ", "index ", "@@")):
            continue
        if l[:1] == " ":
            m = re.fullmatch(r' name = "([^"]*)"', l)
            if m:
                name = m.group(1)
            continue
        if l[:1] in "+-":
            if not re.fullmatch(r'[+-]version = "[^"]*"', l) or not (name or "").startswith("skyctl"):
                return False
    return True


def json_version_ok(base, head, path):
    def load(rev):
        d = json.loads(show(rev, path))
        d.pop("version", None)
        if isinstance(d.get("packages"), dict) and isinstance(d["packages"].get(""), dict):
            d["packages"][""].pop("version", None)
        return d
    return load(base) == load(head)


ALWAYS = re.compile(r"^docs/|\.md$")
RULES = [
    (re.compile(r"^(crates/[^/]+/)?Cargo\.toml$"), cargo_toml_ok, "more than the version line changed"),
    (re.compile(r"^Cargo\.lock$"), cargo_lock_ok, "more than the version of our own crates changed"),
    (re.compile(r"^web/package(-lock)?\.json$|(^|/)tauri\.conf\.json$"), json_version_ok, "more than the version field changed"),
]


def decide(base, head):
    status = git("diff", "--name-status", base, head).splitlines()
    print(f"base {base}, tag commit {head}: {len(status)} changed files")
    why = []
    for l in status:
        st, _, path = l.partition("\t")
        print(f"  {st} {path}")
        if ALWAYS.search(path):
            continue
        rule = next((r for r in RULES if r[0].search(path)), None)
        if rule is None:
            why.append(f"{path} is not a version or a document")
        elif st != "M":
            why.append(f"{path} was added or removed")
        elif not rule[1](base, head, path):
            why.append(f"{path}: {rule[2]}")
    if why:
        print("not covered: " + "; ".join(why))
        return 1
    print("covered")
    return 0


FULL_JOBS = ("Unit tests (", "Build the app", "Browser tests, ", "Build Raspberry Pi package", "Build Linux computer package", "Install the amd64 package")


def find(head):
    repo = os.environ["GITHUB_REPOSITORY"]
    def gh(path):
        return json.loads(subprocess.run(["gh", "api", path], check=True, capture_output=True, text=True).stdout)
    runs = gh(f"repos/{repo}/actions/workflows/ci.yml/runs?branch=main&event=push&status=success&per_page=50")["workflow_runs"]
    for r in runs:
        sha = r["head_sha"]
        if subprocess.run(["git", "merge-base", "--is-ancestor", sha, head], capture_output=True).returncode != 0:
            continue
        jobs = gh(f"repos/{repo}/actions/runs/{r['id']}/jobs?per_page=100&filter=latest")["jobs"]
        ok = {j["name"] for j in jobs if j["conclusion"] == "success"}
        if all(any(n.startswith(p) for n in ok) for p in FULL_JOBS):
            print(sha)
            return 0
    return 0


if __name__ == "__main__":
    if len(sys.argv) == 3 and sys.argv[1] == "find":
        sys.exit(find(sys.argv[2]))
    if len(sys.argv) == 4 and sys.argv[1] == "decide":
        sys.exit(decide(sys.argv[2], sys.argv[3]))
    sys.exit(__doc__)
