#!/usr/bin/env bash
# Build the harness: PHD2's algorithm files whole and unmodified (copied byte for byte next to our
# shim so that "phd.h" is ours), the verbatim extracts, and harness.cpp.
set -euo pipefail
here="$(cd "$(dirname "$0")" && pwd)"
src="$here/.cache/phd2/src"; out="$here/.cache/build"
"$here/fetch.sh"
mkdir -p "$out"
for f in guide_algorithm guide_algorithm_identity guide_algorithm_hysteresis guide_algorithm_lowpass \
         guide_algorithm_lowpass2 guide_algorithm_resistswitch guide_algorithm_zfilter guiding_stats zfilterfactory; do
  cp "$src/$f.cpp" "$src/$f.h" "$out/"
done
cp "$here/shim/phd.h" "$here/harness.cpp" "$here/vectors_output.h" "$here/world.cpp" "$out/"
"$here/extract.sh"
cxx="${CXX:-c++}"
# -ffp-contract=off: Rust never fuses multiply-add, so neither do we.
flags="-std=c++17 -O2 -ffp-contract=off -Wno-format-security -Wno-non-pod-varargs -Wno-mismatched-tags -I."
cd "$out"
pids=""
for f in guide_algorithm guide_algorithm_identity guide_algorithm_hysteresis guide_algorithm_lowpass \
         guide_algorithm_lowpass2 guide_algorithm_resistswitch guide_algorithm_zfilter guiding_stats zfilterfactory harness world; do
  $cxx $flags -c "$f.cpp" -o "$f.o" &
  pids="$pids $!"
done
for p in $pids; do wait "$p"; done
# two programs share the compiled PHD2 objects: the vector generator (harness.o) and the lockstep world (world.o,
# which includes harness.cpp under another name for main)
libs=$(ls ./*.o | grep -v -e '/harness.o' -e '/world.o')
$cxx $flags -o "$here/.cache/phd2-golden" $libs ./harness.o
$cxx $flags -o "$here/.cache/phd2-world" $libs ./world.o
echo "built $here/.cache/phd2-golden and phd2-world"
