# File formats

Every file SkyCtl writes or reads, what is in it and what reads it. Written for people who process the data with their own tools (AutoStakkert, PIPP, Siril, PixInsight, Python) and for anyone who wants to build on the files. The controls are in the [Record](../guide/record.md) and [Stacking](../guide/stacking.md) guides; the capture options and storage rules are in [Capture formats and storage](capture-formats.md).

## Where things are

```
<storage>/                           the drive's skyctl/ folder (Settings > Storage)
  <local date>/                      2026-11-22
    seq_<local time>[_name].ser        a sequence (or burst_<time>_<name>_b001.ser, one per burst)
    seq_<local time>[_name].json       its notes (sidecar)
    seq_<local time>[_name].ser.ready  "complete" marker
    hdr_<time>_<name>/  prominence_<time>_<name>/       a lane session
      session.json                       what the lanes were
      lane-<lane>/<lane>_c001.ser (+ .json, .ready)      one recording per lane and cycle
    flat_<time>_master.fits / .json / _master.png      flats;  dark_<time>_master.fits / .json / _master.png   darks   (the .ser frames only in older libraries, or when the keep-frames setting is on: ADR 0033)
    frame_<time>.png (+ .json)                 single frames
  stacks/                            the stacker's output, mirroring the day folders
    <local date>/stack_<recording>.fits
    <local date>/<session>/lane-<lane>/stack_<lane>_c001.fits
    manifest.json                      one entry per finished stack
    .thumbs/                           preview pictures made by the app (cache, safe to delete)
  logs/<local date>/                 events.jsonl, mount.jsonl, stack.jsonl, session_*.png, lost/, debug/
```

Dates and times in names are the Pi's local time (`090204`, no `Z`, [ADR 0031](../adr/0031-name-files-in-local-time.md)); files from before that end in `Z` (`150204Z`) and are UTC. Times inside files are UTC. The app's **Files** screen shows this tree and downloads a folder as one `.tar` ([API](api.md)).

Settings and state live apart from the data, in the service's settings folder (`/var/lib/skyctl` on a Pi): `skyctl.json` (the app's settings), `stack.json` (the stacker's), `capture.state`, `stack-status.json`, `stack.sock` and `tls/`. They are not on the drive and not part of a download.

## SER recordings

The raw product: one file per burst, mono, 8 or 16 bits, uncompressed, nothing applied (no dark, flat, debayer or stretch). Layout of the SER format (version 3):

| Offset | Size | Content |
|---|---|---|
| 0 | 14 | `LUCAM-RECORDER` |
| 14 | 4 | camera series id (0) |
| 18 | 4 | colour id: 0 mono, 8 to 11 Bayer RGGB, GRBG, GBRG, BGGR (raw mosaic, not debayered) |
| 22 | 4 | endianness flag: 0, and the pixels are **little-endian** (as other recorders write it, despite the spec) |
| 26, 30 | 4, 4 | width, height |
| 34 | 4 | bits per pixel plane: 8 or 16 (a 12-bit camera is stored in 16 with the values in the low 12 bits) |
| 38 | 4 | frame count (kept up to date every 50 frames, so a cut-off file still opens) |
| 42, 82, 122 | 40 each | observer (empty), instrument (camera name), telescope |
| 162, 170 | 8, 8 | local time, UTC at the start, in ticks of 100 ns since 0001-01-01 |
| 178 | w·h·bytes per frame | the frames, one after the other |
| after the frames | 8 per frame | timestamps, ticks of 100 ns since 0001-01-01 (UTC), little-endian |

A file that would pass 4 GB on a FAT32 stick is split into `name.ser`, `name_part2.ser`, … each a valid SER; the stacker reads them as one. Frame counts and fps can be checked in the app (**Check** in Files). A prominence-lane recording with the coronagraph is raw like the others: the Sun's disc is saturated, not blacked out (before 0.6 it was blacked out in the file).

## Notes file (sidecar) `<recording>.json`

Written when a burst ends. Keys: `kind` (`burst`, `sequence`, `lane`, `flat`, `dark`, `frame`, `lane-session`), `written_utc`, `camera`, `controls` (every camera control: `exposure_us`, `gain`, `offset`, …), `mount`, `mount_tracking`, `tracking` (mode, Sun centre `x`, `y` and `radius` in pixels), and `details`:

| `details` key | Meaning |
|---|---|
| `name`, `burst`, `of`, `frames`, `format` | what was asked for and how many frames were captured |
| `dropped_frames`, `stopped_early`, `duration_s` | losses and why a recording ended early (null when fine); `duration_s` runs from the start of the first frame's exposure (a one-frame 10 s recording says about 10, not the 0.05 s after the frame arrived) to the last frame |
| `filter`, `filter_turn_s`, `lane` | the filter the wheel was at (read back) and the seconds the wheel took to turn to it before the burst (null when it did not turn); a lane's name. `filter` is also at the top level of the note, with `filter_wheel` (model, slot, slots), and in `calibration_key` |
| `stack` | when the burst was stacked from memory: the stack's file and numbers |
| `disc_track` | prominence lane with the coronagraph: one `[x, y, radius]` per frame, in pixels of the recorded frame, from the Sun model; radius 0 where the Sun was not in view. Frame *i* of the SER is entry *i* |
| `flip_rotation` | null, or `{rotated180: true, flip_unix, flip_utc, turned_over_from}` when the burst's frames were turned 180 degrees after a meridian flip turned the mount over (issue #81, the Aim tab option, off by default): the flip's finish time (Unix seconds and UTC) and how the turn-over was known (`the picture`, or `assumed`). The SER colour id and the FITS `BAYERPAT` of a turned colour burst name the turned pattern; a turned FITS burst also carries a COMMENT card saying so |

The stacker reads `controls.exposure_us` and `controls.gain` to pick the matching dark.

## `.ready` marker

`<recording>.ready` is written last, after the file is complete and flushed: `{"frames":100,"parts":1}`. The stacker only touches recordings that have one.

## Lane session `session.json`

Same top-level keys as a notes file; `details.kind` is `hdr` or `prominence`, `details.cycles`, and `details.lanes[]` with `name`, `exposure_us`, `gain`, `frames`, `seconds`, `filter` (the lane's filter, null when none was chosen) and `mask_disc` (the lane that carries `disc_track`).

With a filter chosen, the FITS header has `FILTER` and the file names carry it after the time: `seq_100901_Ha_name.ser`, `lane-corona1/corona1_Ha_c001.ser`; a flat's name carries it after the optical setup. See [ADR 0042](../adr/0042-filter-per-recording-and-per-lane-and-flats-by-filter.md).

## Stacks `stack_*.fits`

FITS images from `skyctl-stack` (mono, or colour with three planes, below): 32-bit float (`BITPIX -32`) by default, or unsigned 16-bit (`BITPIX 16`, `BZERO 32768`) with `float: false`. Big-endian as FITS requires. **Rows run bottom-up** (`ROWORDER = 'BOTTOM-UP'`, the first row is the bottom of the picture, as in the recorder's FITS); tools that follow `ROWORDER`, such as Siril and PixInsight, show it upright. Values are on the camera's 16-bit scale (0 to 65535), averaged, with nothing stretched.

| Key | Meaning |
|---|---|
| `STACKED`, `NFRAMES`, `KEEPFRAC` | frames averaged, frames in the recording, fraction kept (best first) |
| `ALIGNED`, `SIGCLIP` | phase-correlation alignment on; sigma clip (0 = off) |
| `MULTIPT`, `ALIGNPTS` | multi-point alignment used; number of alignment points (0 = global alignment) |
| `FLATCORR`, `DARKCORR` | a master flat / dark was applied (T or F) |
| `ORIGFILE` | the source recording's file name |
| `DATE-OBS`, `DATE-END` | UTC: the start of the first frame's exposure, and the end of the last frame's exposure. For a recording made before the stamps were fixed the stacker moves the first stamp back by the exposure (the comment of the card says so); see [What time a file carries](../guide/record.md#what-time-a-file-carries) |
| `EXPTIME`, `GAIN` | seconds per frame and camera gain, from the notes file |
| `DISCX`, `DISCY`, `DISCR` | prominence lane: the Sun's disc centre and radius **in this stack**, in pixels counted from 0 (x to the right, y counted from the **top** of the picture as the app shows it) |
| `DISCHOW` | `'fitted'` (a circle fitted to the disc's edge in the stack) or `'recorded'` (the recorder's positions, when the edge could not be found) |
| `DISCMASK`, `DISCSCAL` | a black disc was drawn (T), and its radius as a multiple of `DISCR`. When F the picture is as recorded, disc included |
| `SWCREATE` | `skyctl-stack` |

**Colour stacks** (from a one-shot-colour camera, [ADR 0041](../adr/0041-stack-colour-recordings-as-three-planes.md)) have `NAXIS = 3` and `NAXIS3 = 3`: the planes are red, green, blue (each stored bottom-up like a mono stack), with `BAYERPAT` (the source recording's pattern: `RGGB`, `GRBG`, `GBRG` or `BGGR`), `COLORTYP = 'RGB'`, `CTYPE3 = 'RGB'`, `DEMOSAIC = 'bilinear'` (how each stacked frame was turned into colour, after the dark and the flat were applied to the mosaic), `WBALANCE = F` (not white balanced: the sensor's own colours) and `LUMINANC = '(R+2G+B)/4'`: the `STK*` and `KEPTBRIT` cards and the disc cards describe that luminance. A tool that reads only the first plane sees the red channel.

The stack is a one-recording product: its frames can be recomputed any time from the SER, so deleting a stack loses no data (use **Re-stack** in Files to have it made again).

## `stacks/manifest.json`

A JSON array, one object per stack: `source` and `output` (paths relative to the data folder and to `stacks/`), `frames`, `kept`, `signal`, `shift_rms_px`, `refine_change_px`, `clipped_fraction`, `exposure_us`, `gain`, `dark_applied`, `flat_applied`, `notes` (what was left out and why, for example "no dark matches …", "the disc's edge could not be found"), `seconds`, `phases` (time per step), `colour: true` and `bayer` (`RGGB`, `GRBG`, `GBRG`, `BGGR`) for a colour stack (both absent for mono) and, for prominence lanes, `disc` (`x`, `y`, `r`, `how`, `masked`, `scale`). A recording with an entry is not stacked again, whether or not its FITS still exists. Do not edit it by hand: the app's Re-stack removes entries and files together.

A stack that has been measured (ADR 0036) also has `measure`: `{level, sharp, noise, gradient, masked, kept_brightness_rel?, quilt?, quilt_raw?, quilt_img?, border?, grid?, border_img?}` (absolute numbers; the grade is not stored). The same numbers are in the stack's FITS header as `STKLEVEL`, `STKSHARP`, `STKSHVER` (the sharpness method, now 2: a stack with another version reads as not measured and **Measure** redoes it), `STKNOISE`, `STKGRAD`, `KEPTBRIT` and, for the patchwork of squares a multi-point stack can have in light that changed unevenly during the burst (ADR 0036, 2026-12-11): `STKQUILT` (multi-point stacks made by the stacker: the spread, 95th minus 5th percentile over the alignment points, of the mean light of the frames chosen for a point relative to the kept frames' light there, after the level matching; 0.01 = tiles differ by 1 %; above 0.03 the stack is graded `patchy`), `STKQRAW` (the same without the level matching) and `STKQIMG` (estimated from the finished picture alone: the robust spread of each grid tile's level around its neighbours', for any stack on the default grid, so older stacks get one when measured), and, for the band along the edge of the area the tiles cover and the seams between tiles (ADR 0036, second amendment of 2026-12-11): `STKQBORD` (multi-point stacks made by the stacker: the step in light across the outline of the covered area, the finished picture against the global stack it fades into, as a fraction of the level; above 0.015 graded `patchy`), `STKQGRID` (how much steeper that ratio is across the lines where tiles hand over than across the tile centres, in the same unit; above 0.006 `patchy`) and `STKQBIMG` (estimated from the picture alone, for any stack on the default grid: the log-level step across the outline of the default grid laid on the picture, the median over its straight stretches; above 0.04 and 1.4 times the folder's median `patchy`). Exponents are written with an upper-case `E`. Deleting a stack leaves its entry in the manifest, so the stacker does not make it again.

## `stack.json` (stacker settings)

`enabled`, `policy` (`when_idle`, `between_bursts`, `always`), `min_gap_s`, `keep_percent` (1 to 100), `multipoint`, `threads` (1 to 4), `float`, `flat` and `darks` (raw recordings, relative to the data folder), `include_unmarked`, `telemetry`, `disc_mask` (draw the black disc on prominence stacks, default on) and `disc_scale` (0.8 to 1.2, default 1.0; a disc taken from the recorded positions gets at least 1.03). Missing keys take their defaults. Changing a setting affects stacks made afterwards.

## Single frames and image sequences

`frame_….png`: 8 or 16-bit grayscale PNG (colour cameras also write `_raw.png` and a debayered 16-bit colour PNG). Image-sequence recordings are a folder of `frame_000001.png` or `.fits`; FITS frames carry `DATE-OBS`, `EXPTIME`, `GAIN`, `INSTRUME`, `IMAGETYP` (`Light Frame`), `OFFSET`, `XBINNING` and `YBINNING`, `XPIXSZ` and `YPIXSZ` (pixel size times binning, when the camera or the optics say it), `FOCALLEN` (effective focal length in mm, when entered in the optics), `OBJECT` and, for colour cameras, `BAYERPAT` (with `FILTER`, the temperatures and the rotator angles where there are such devices). While the mount's position is known (a read less than a minute old) the frame also carries `RA` and `DEC` (degrees), `OBJCTRA` and `OBJCTDEC` (`HH MM SS.ss`, `+DD MM SS.s`), as the mount reports them; the site's coordinates are never written. A frame taken during a night run while something was off also has `SKYFLAGS`, a comma list of tags ([frame tags](frame-tags.md)). With a focuser, `FOCUSPOS` (steps) and, if it has a sensor, `FOCUSTEM` (Celsius). All of it is metadata read when the burst or the single starts. `OBJECT` is the name of the last Go to to a named object or point while the mount still points within 1 degree of it, else what the profile says is imaged (none for Other). With the profile Other the session folder is named for that same name too (`M-31_<camera>_<setup>`, else `other_...`). The name is kept in memory only: after a restart, do the Go to again. Flat and dark `_master.png` files are 16-bit means for display only. The master is `_master.fits`: 32-bit float (`BITPIX -32`, rows bottom-up like the other FITS files), the plain mean of the frames, with `IMAGETYP` (`Master Dark` or `Master Flat`), `NFRAMES` (frames it is the mean of), `NREJECT` (frames left out: 0, nothing is clipped), `COMBINE` (`mean`), `EXPTIME` (seconds, of each frame), `GAIN`, `OFFSET`, `CCD-TEMP`, `XORGSUBF`, `YORGSUBF`, `ROIW`, `ROIH`, `XBINNING`, `YBINNING`, `HIGHBITS` (`T` when the camera was in its high bit depth mode), `INSTRUME`, `SETUP` (optical setup), `FLATFOR` (a flat dark: the flat's entry), `MADEBY` (`capture` or `migration`) and `DATE` (UTC). The raw frames of a calibration entry are deleted once it was written and read back ([ADR 0033](../adr/0033-keep-only-the-master-of-flats-and-darks.md)); the entry's `.json` note stays and gets `details.master_fits` and `details.frames_kept`.

## Logs `logs/<date>/`

| File | Content |
|---|---|
| `events.jsonl` | one JSON object per line: `event`, UTC time, state and the details of what happened (recording started, frames dropped, Sun held, lane changed, …) |
| `mount.jsonl` | every mount command and reply |
| `stack.jsonl` | the stacker's telemetry |
| `session_<time>_f00001.png` | the session log's thumbnails of the live view |
| `lost/`, `debug/` | frames saved when tracking was lost; snapshots with their state (`.json` + `.png`) |

See [Debugging and logs](debugging.md).

## Folder download `.tar`

`GET /api/files/archive?path=<folder>` streams a standard ustar archive, entries named from the folder down (`lane-disc/stack_disc_c001.fits`), files stored as they are on the drive, with the size known up front. Any `tar`, Finder, Explorer or 7-Zip opens it. Hidden files and the thumbnail cache are left out.
