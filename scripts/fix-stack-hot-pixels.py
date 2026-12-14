#!/usr/bin/env python3
"""Repair single bright pixels in SkyCtl stack FITS files (2026-12-09 stacks made with a flat whose dark-corrected value was ~0 at a pixel).

Usage: python3 fix-stack-hot-pixels.py <fits files or folders...>   (needs numpy, scipy, astropy)
Writes <name>_fixed.fits next to each input; the originals are never touched. A pixel more than 1.5 times the 99.9th percentile of the
disc (and above the sensor's 16-bit range if the stack is 16-bit scaled) is replaced by the median of its 3x3 neighbours.
"""
import sys, glob, os
import numpy as np
from astropy.io import fits
from scipy import ndimage as ndi

def files(args):
    for a in args:
        if os.path.isdir(a):
            yield from sorted(glob.glob(os.path.join(a, "*.fits")))
        else:
            yield a

for path in files(sys.argv[1:]):
    if path.endswith("_fixed.fits"):
        continue
    with fits.open(path) as hdul:
        hdu = hdul[0]
        a = hdu.data.astype(np.float32)
        plane = a if a.ndim == 2 else a[0]
        disc = plane > 0.5 * np.percentile(plane, 95)
        limit = 1.5 * np.percentile(plane[disc], 99.9)
        bad = a > limit
        n = int(bad.sum())
        if n:
            med = ndi.median_filter(a, size=(3, 3) if a.ndim == 2 else (1, 3, 3))
            a[bad] = med[bad]
        out = path[:-5] + "_fixed.fits"
        hdr = hdu.header.copy()
        hdr["HISTORY"] = f"fix-stack-hot-pixels: {n} pixel(s) above {limit:.0f} replaced by the 3x3 median"
        fits.PrimaryHDU(a.astype(hdu.data.dtype), header=hdr).writeto(out, overwrite=True, output_verify="silentfix")
        print(f"{os.path.basename(path)}: {n} pixel(s) repaired -> {os.path.basename(out)}")
