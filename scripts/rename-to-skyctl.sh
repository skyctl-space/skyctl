#!/usr/bin/env bash
# Renames RustFlare to SkyCtl in a checkout (ADR 0059). Run it from the repository root, on a clean checkout of main (or on the branch that
# carries it: it is idempotent, a second run changes nothing).
#
#   scripts/rename-to-skyctl.sh             rename: files with the name in their path (git mv), then the text of every tracked text file,
#                                           then Cargo.lock (cargo update -w --offline, so only the crate names move, no dependency is bumped)
#   scripts/rename-to-skyctl.sh --finalise  what the text rename cannot do alone: the i18n catalogues, the OpenAPI document, the guide pages
#   scripts/rename-to-skyctl.sh --check     print what still says RustFlare and is not allowed to; exit 1 if there is anything
#   scripts/rename-to-skyctl.sh --urls      Phase 3, AFTER the transfer: the repository and Pages addresses (the map's `url` lines)
#
# The rules are in scripts/rename-map.tsv: the substitutions in order, the protected paths (ADR bodies, dated reports, ...), and how a line,
# a block or a file says "this keeps the old name on purpose" (the marker `rustflare-legacy`). Bash 3.2 (the Mac) and 5 (CI); perl for the edits.
set -eu

MODE=rename
case "${1:-}" in
  "") ;;
  --check) MODE=check ;;
  --finalise|--finalize) MODE=finalise ;;
  --urls) MODE=urls ;;
  *) echo "usage: $0 [--check|--finalise|--urls]" >&2; exit 2 ;;
esac

cd "$(git rev-parse --show-toplevel)"
MAP=scripts/rename-map.tsv
[ -f "$MAP" ] || { echo "$MAP not found" >&2; exit 2; }
TMP=$(mktemp -d)
trap 'rm -rf "$TMP"' EXIT

# --- the protected globs ---------------------------------------------------------------------------------------------------------------
PROTECT=$(awk -F'\t' '$1=="protect"{print $2}' "$MAP")
is_protected() {
  local f="$1" g
  # (set -f: the globs must reach `case` as patterns, not be expanded against the disk)
  set -f
  for g in $PROTECT; do
    case "$f" in $g) set +f; return 0 ;; esac
  done
  set +f
  return 1
}

# --- the perl that does the editing and the checking -------------------------------------------------------------------------------------
# Reads the rules from the map (TSV lines of the kind in $ENV{KIND}), applies them to the files named on the command line, and skips
# marker lines and blocks. With CHECK=1 it prints what is left instead of editing.
cat > "$TMP/edit.pl" <<'PERL'
use strict; use warnings;
my ($kind, $check) = ($ENV{KIND}, $ENV{CHECK} || 0);
my (@rules, @allow);
open(my $m, '<', $ENV{MAP}) or die "map: $!";
while (<$m>) {
  chomp; next if /^#/ || !length; my @f = split /\t/;
  push @rules, [qr/$f[1]/, $f[2]] if $f[0] eq $kind;
  push @allow, [qr/$f[1]/, qr/$f[2]/] if $f[0] eq 'allow';   # a line of a file that says the old name on purpose and cannot carry the marker (JSON)
}
close $m;
my $left = 0;
for my $file (@ARGV) {
  open(my $in, '<', $file) or next; binmode $in; local $/; my $text = <$in>; close $in;
  next if $kind ne 'url' && $text =~ /rustflare-legacy:file/;   # (--urls only honours a marker on the line itself: the name and the address are separate questions)
  my ($in_block, $n, $out) = (0, 0, '');
  for my $line (split /(?<=\n)/, $text) {
    $n++;
    my $keep = $kind eq 'url' ? ($line =~ /rustflare-legacy/ ? 1 : 0) : ($in_block || $line =~ /rustflare-legacy/ || scalar(grep { $file =~ $_->[0] && $line =~ $_->[1] } @allow));
    $in_block = 1 if $line =~ /rustflare-legacy:begin/;
    $in_block = 0 if $line =~ /rustflare-legacy:end/;
    if ($check) {
      (my $t = $line) =~ s{ddompe/rustflare|ddompe\.github\.io/rustflare}{}g;
      if (!$keep && $t =~ /rustflare/i) { (my $l = $line) =~ s/^\s+//; chomp $l; $l = substr($l, 0, 150); print "$file:$n: $l\n"; $left++; }
      next;
    }
    unless ($keep) { for my $r (@rules) { $line =~ s/$r->[0]/$r->[1]/g; } }
    $out .= $line;
  }
  next if $check || $out eq $text;
  open(my $o, '>', $file) or die "$file: $!"; binmode $o; print $o $out; close $o;
}
exit($check && $left ? 1 : 0);
PERL

# the tracked text files that still mention the old name (git grep -I leaves binaries alone), minus the protected paths
files_with() { # $1 = pattern (extended regex, case-insensitive)
  git grep -lIiE -z "$1" 2>/dev/null | tr '\0' '\n' | while IFS= read -r f; do
    is_protected "$f" || printf '%s\n' "$f"
  done
}

run_perl() { # $1 = kind, $2 = 1 for check; the list of files is on stdin
  local list="$TMP/list"; cat > "$list"
  [ -s "$list" ] || return 0
  # xargs in chunks; each call reads the same map. (A check prints and returns 1 when something is left.)
  tr '\n' '\0' < "$list" | MAP="$MAP" KIND="$1" CHECK="${2:-0}" xargs -0 perl "$TMP/edit.pl"
}

case "$MODE" in
check)
  echo "Still saying RustFlare, not allowed (a line, block or file is allowed with the marker 'rustflare-legacy'; a path is allowed in $MAP):"
  rc=0
  files_with 'rustflare' | run_perl sub 1 || rc=$?
  echo
  echo "Allowed and kept on purpose:"
  echo "  protected paths ($(echo "$PROTECT" | wc -l | tr -d ' ') globs in $MAP): $(git grep -lIiE rustflare 2>/dev/null | while IFS= read -r f; do is_protected "$f" && echo "$f"; done | wc -l | tr -d ' ') files"
  echo "  marked lines/blocks/files: $(git grep -IiE 'rustflare-legacy' 2>/dev/null | cut -d: -f1 | sort -u | wc -l | tr -d ' ') files"
  echo "  addresses that change after the transfer (Phase 3, --urls): $(git grep -IiEh 'ddompe/rustflare|ddompe\.github\.io/rustflare' 2>/dev/null | wc -l | tr -d ' ') lines"
  echo "  file names with the old name: $(git ls-files | grep -ic rustflare || true)"
  for f in $(git ls-files | grep -i rustflare || true); do is_protected "$f" || { echo "  NOT RENAMED: $f"; rc=1; }; done
  [ "$rc" -eq 0 ] && echo && echo "Nothing left." || { echo; echo "Something is left (see above)."; }
  exit "$rc"
  ;;

urls)
  files_with 'ddompe/rustflare|ddompe\.github\.io/rustflare' | run_perl url 0
  echo "Addresses rewritten (marked lines kept). Check: git diff --stat; git grep -n 'ddompe/rustflare'"
  exit 0
  ;;

finalise)
  # the key of a catalogue string comes from its English text: after the rename the keys that carried the name changed with it, and the
  # catalogues have to be put in order; the OpenAPI document and the guide pages are generated from the code and the catalogues
  node web/scripts/check-i18n.mjs --sync
  UPDATE_OPENAPI=1 cargo test --offline -p skyctl-server openapi
  node web/scripts/gen-guide-docs.mjs
  echo "Finalised. Review: git status --short | head; node web/scripts/check-i18n.mjs"
  exit 0
  ;;
esac

# --- rename ------------------------------------------------------------------------------------------------------------------------------
# 1. files with the name in their path (the capture-drive folder is not a file in the tree; nothing else keeps the old path)
git ls-files | grep -i rustflare | while IFS= read -r f; do
  is_protected "$f" && continue
  d=$(dirname "$f"); b=$(basename "$f")
  nb=$(printf '%s' "$b" | sed -e 's/rustflare/skyctl/g' -e 's/Rustflare/SkyCtl/g' -e 's/RustFlare/SkyCtl/g')
  if [ -e "$d/$nb" ]; then echo "exists, not moved: $f -> $d/$nb" >&2; continue; fi
  git mv "$f" "$d/$nb"
  echo "git mv $f $d/$nb"
done
# (tracked, no longer shipped, no reference left: it is gone from main already; this keeps the script right on an older checkout)
git rm -q --ignore-unmatch -f packaging/rustflare-tls

# 2. the text: crate names and paths, the environment, units, packages, the product name, i18n keys, test names (rules in the map, in order)
files_with 'rustflare|app\.rust|app\.flare' | run_perl sub 0   # (the header wordmark's two keys are Rust + Flare: a file that only uses them has no old name in it)

# 3. the lockfile follows the crate names without bumping a dependency
if command -v cargo >/dev/null 2>&1; then
  cargo update -w --offline >/dev/null
else
  echo "cargo not found: run 'cargo update -w --offline' by hand so Cargo.lock follows the crate names" >&2
fi

echo
echo "Renamed. Next: scripts/rename-to-skyctl.sh --finalise   (catalogues, OpenAPI, guide pages), then --check."
