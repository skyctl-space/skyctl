#!/usr/bin/env bash
# Sample cases for scripts/ci-tag-covered.py: a release commit that changes only the version and the notes is covered by main's run; any other change is not.
set -u
here="$(cd "$(dirname "$0")" && pwd)"
w="$(mktemp -d)"; trap 'rm -rf "$w"' EXIT
cd "$w" && git init -q . && git config user.email t@example.org && git config user.name t
mkdir -p docs/release-notes docs crates/server/src web
printf '[workspace.package]\nversion = "1.0.0-beta5"\nedition = "2021"\n[workspace.dependencies]\nserde = { version = "1" }\n' > Cargo.toml
printf '[[package]]\nname = "serde"\nversion = "1.0.1"\n\n[[package]]\nname = "skyctl-core"\nversion = "1.0.0-beta5"\n\n[[package]]\nname = "skyctl-server"\nversion = "1.0.0-beta5"\ndependencies = [\n "serde",\n]\n' > Cargo.lock
printf '{"name":"web","version":"0.1.0","dependencies":{"a":"1"}}\n' > web/package.json
printf '{"name":"web","version":"0.1.0","packages":{"":{"version":"0.1.0"},"node_modules/a":{"version":"1.0.0"}}}\n' > web/package-lock.json
echo '{"version":1}' > docs/reference.json; echo 'fn main() {}' > crates/server/src/main.rs; echo x > README.md; touch docs/release-notes/.keep
git add -A && git commit -qm base && base="$(git rev-parse HEAD)"
fail=0
case_() { # expected 0|1, name, then a command that edits the tree
  local want="$1" name="$2"; shift 2
  git reset -q --hard "$base"; "$@"; git add -A; git commit -qm c --allow-empty
  python3 -I "$here/ci-tag-covered.py" decide "$base" HEAD >/dev/null; local got=$?
  if [ "$got" != "$want" ]; then echo "FAIL: $name expected $want, got $got"; fail=1; python3 -I "$here/ci-tag-covered.py" decide "$base" HEAD; fi
}
bump() { perl -pi -e 's/1.0.0-beta5/1.0.0-beta6/' Cargo.toml Cargo.lock; echo notes > docs/release-notes/v1.0.0-beta6.md; echo '{"version":2}' > docs/reference.json; }
case_ 0 "a version-only bump" bump
case_ 1 "a bump and a code change" bash -c "$(declare -f bump); bump; echo 'fn x() {}' >> crates/server/src/main.rs"
case_ 0 "a docs-only change" bash -c "echo more >> README.md; echo n > docs/release-notes/a.md"
case_ 1 "a code-only change" bash -c "echo 'fn x() {}' >> crates/server/src/main.rs"
case_ 1 "a dependency version in Cargo.toml" perl -pi -e 's/serde = \{ version = "1" \}/serde = { version = "2" }/' Cargo.toml
case_ 1 "a third-party crate's version in Cargo.lock" perl -pi -e 's/version = "1.0.1"/version = "1.0.2"/' Cargo.lock
case_ 1 "a new dependency of our crate in Cargo.lock" perl -pi -e 's/ "serde",/ "serde",\n "evil",/' Cargo.lock
case_ 0 "the web version" perl -pi -e 's/"version":"0.1.0"/"version":"0.2.0"/' web/package.json
case_ 1 "a web dependency" perl -pi -e 's/"a":"1"/"a":"2"/' web/package.json
case_ 1 "a lock entry of a web dependency" perl -pi -e 's/"version":"1.0.0"/"version":"1.0.1"/' web/package-lock.json
case_ 1 "a new file outside docs" bash -c "echo x > newfile.sh"
case_ 0 "a new release notes file" bash -c "echo x > docs/release-notes/new.md"
[ "$fail" = 0 ] && echo "ci-tag-covered: all cases pass"
exit "$fail"
