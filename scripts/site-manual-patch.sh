#!/usr/bin/env bash
# Corrects the released manual before the Site workflow builds it (.github/workflows/apt-repo.yml). /manual/ is built from the latest release tag, and a tag
# is never moved or edited, so a page of it that tells a new user to do something that no longer works is rewritten here, in the checkout, and nowhere else.
#
# The one correction (owner's decision of 2026-12-23): v0.31.0 gives the apt address https://skyctl-space.github.io/skyctl, on which `apt update` fails
# (GitHub redirects it to plain http, which apt refuses). Only the two places of the install commands are rewritten to https://apt.skyctl.app: the key's URL
# (.../skyctl.gpg) and the source line (... stable main). Other uses of the old address (the manual's own links, the command that moves an old box to the
# new address) stay. A newer release has neither text, so this then changes nothing and can be removed.
#
#   site-manual-patch.sh <docs folder of the release checkout>
# Runs on macOS bash 3.2 and Linux; scripts/test-site-manual-patch.sh holds the cases.
set -eu
docs="${1:?usage: site-manual-patch.sh <docs folder>}"
[ -d "$docs" ] || { echo "site-manual-patch.sh: no folder $docs" >&2; exit 1; }
old='https://skyctl-space\.github\.io/skyctl'
find "$docs" -type f -name '*.md' | while IFS= read -r f; do
  grep -Eq "$old(/skyctl\.gpg| stable main)" "$f" || continue
  sed -E "s#$old(/skyctl\.gpg| stable main)#https://apt.skyctl.app\1#g" "$f" > "$f.patched"
  cat "$f.patched" > "$f"
  rm "$f.patched"
  echo "apt address corrected in $f"
done
