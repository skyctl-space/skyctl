#!/usr/bin/env python3
"""Rank bench: which frames does the stacker keep, and does brightness have anything to do with it?

    scripts/analysis/rank_bench.py recording.ser [--stacker target/release/skyctl-stack] [--keep 10]

Runs `skyctl-stack stack <ser> --keep N --json --shifts` (a temporary output folder, nothing is written next to the recording), reads its
two lines of output (the kept frames as `idx:dx,dy`, then the JSON report with `score` per frame), measures each frame's mean brightness
straight from the SER file, and prints a table: brightness against the recording's 90th percentile, score, kept or not, plus how the kept
frames' brightness compares with the rest (the number the stacker stores as `kept_brightness_rel`). Standard library only.

A recording with a shadow in it shows up as kept frames that are mostly in the dim part of the table: the frame score is per unit of
brightness on purpose (ADR 0036), so dimming alone neither attracts nor repels a frame.
"""
import argparse, array, json, os, struct, subprocess, sys, tempfile

HEADER = 178


def frame_brightness(path):
    """Mean of a strided sample of every frame, in the file's own units (SER, 8 or 16 bit, mono)."""
    with open(path, 'rb') as f:
        head = f.read(HEADER)
        if head[:14] != b'LUCAM-RECORDER':
            sys.exit(f'{path}: not a SER file')
        w, h, bits, n = struct.unpack('<4I', head[26:42])
        bpp = 1 if bits <= 8 else 2
        size = w * h * bpp
        out = []
        for i in range(n):
            f.seek(HEADER + i * size)
            raw = f.read(size)
            if len(raw) < size:
                break  # a cut file
            if bpp == 2:
                a = array.array('H')
                a.frombytes(raw)
                if sys.byteorder == 'big':
                    a.byteswap()
            else:
                a = array.array('B', raw)
            sample = a[::97]
            # the disc is what is above half of the 95th percentile (the same idea as the stack measure)
            s = sorted(sample)
            thr = 0.5 * s[int(0.95 * (len(s) - 1))]
            lit = [v for v in sample if v > thr]
            out.append(sum(lit) / len(lit) if lit else 0.0)
        return out


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('ser')
    ap.add_argument('--stacker', default=os.environ.get('SKYCTL_STACK', 'skyctl-stack'))
    ap.add_argument('--keep', type=float, default=10.0, help='percent of the frames to keep (default 10)')
    ap.add_argument('--global', dest='glob', action='store_true', help='global alignment only (faster)')
    ap.add_argument('--rows', type=int, default=0, help='print only this many rows of the table (default all)')
    a = ap.parse_args()

    with tempfile.TemporaryDirectory() as tmp:
        cmd = [a.stacker, 'stack', a.ser, '--keep', str(a.keep), '--json', '--shifts', '--out', tmp] + (['--global'] if a.glob else [])
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode != 0:
            sys.exit(f'{" ".join(cmd)}\n{r.stderr}{r.stdout}')
    lines = [l for l in r.stdout.splitlines() if l.strip()]
    json_line = next(l for l in reversed(lines) if l.startswith('{'))
    report = json.loads(json_line)
    kept = set(report['kept_frames'])
    score = report['score']
    bright = frame_brightness(a.ser)
    n = min(len(score), len(bright))
    ordered = sorted(bright[:n])
    p90 = ordered[int(0.9 * (n - 1))] or 1.0
    rows = sorted(range(n), key=lambda i: -score[i])
    print(f'{n} frames, kept {len(kept)} ({a.keep:g} %), brightness 90th percentile {p90:.1f}')
    print(f'{"rank":>5} {"frame":>6} {"bright %":>9} {"score":>11}  kept')
    for k, i in enumerate(rows[: a.rows or n]):
        print(f'{k + 1:>5} {i:>6} {100 * bright[i] / p90:>9.1f} {score[i]:>11.4e}  {"*" if i in kept else ""}')
    kb = sorted(bright[i] for i in kept if i < n)
    kept_med = kb[len(kb) // 2] if kb else 0.0
    dim = [i for i in range(n) if bright[i] < 0.7 * p90]
    print()
    print(f'kept frames: median brightness {100 * kept_med / p90:.1f} % of the 90th percentile (the stacker reports {100 * report.get("kept_brightness_rel", 0):.1f} %)')
    print(f'dim frames (under 70 %): {len(dim)} of {n}, of which kept: {len([i for i in dim if i in kept])}')
    print(f'split-half detail of the stack (signal): {report["signal"]:.5f}')


if __name__ == '__main__':
    main()
