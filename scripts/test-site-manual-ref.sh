#!/usr/bin/env bash
# Cases for scripts/site-manual-ref.sh (which ref builds /manual/ of the Site workflow).
set -eu
cd "$(dirname "$0")"
fail=0
check() { # expected, then the arguments
  want="$1"; shift
  got="$(./site-manual-ref.sh "$@")"
  if [ "$got" != "$want" ]; then echo "FAIL: site-manual-ref.sh $* -> '$got', wanted '$want'"; fail=1; fi
}
check v0.31.0 workflow_run v0.31.0 v0.31.0 v0.30.0                       # a release run builds its own tag
check v0.30.0 workflow_run v0.31.0-beta.1 v0.31.0-beta.1 v0.30.0         # a beta tag is skipped, the latest stable one is shown
check v0.30.0 workflow_run "" v0.30.0                                    # no tag known (head branch empty)
check v0.30.0 push main v0.30.0 v0.29.0                                  # a push to main shows the latest release
check v0.30.0 workflow_dispatch main sky-colour-1.2 v0.30.0 v0.29.0      # other release names are skipped
check v0.30.0 push main v0.30.0-rc.1 v0.30.0 v0.29.0
check v0.30.0 push main v0.30.0.1 v0.30.0                                # not the stable shape: skipped
check v1.0.0-beta1 workflow_run v1.0.0-beta1 v1.0.0-beta1 v0.37.0       # a beta that is a release of its own shows its manual
check v1.0.0-beta1 push main v1.0.0-beta1 v0.37.0
check v1.0.0 push main v1.0.0 v1.0.0-beta1
check main push main                                                     # no release yet
check main workflow_dispatch main sky-colour-1.2 v0.1.0-beta.1           # only skipped tags
check main workflow_run v0.1.0-beta.1 v0.1.0-beta.1
check main push                                                          # fewer arguments than expected
[ "$fail" = 0 ] && echo "site-manual-ref: all cases pass"
exit "$fail"
