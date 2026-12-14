# 0033. Keep only the master of flats and darks

- Status: Accepted (simulators and unit tests with synthetic frames; not yet run on a camera or on the Pi)
- Date: 2026-12-09
- Changes: the "raw frames are the product" part of [0009](0009-capture-formats-and-flats.md) and [0024](0024-file-layout-and-calibration-catalog.md) for calibration frames only. Recordings stay raw.

## Context

A flat or dark was saved as the raw frame sequence (`.ser`, 57 to 114 MB per flat, 30 darks of 6.8 ms about 170 MB, a 4.3 s flat dark about 115 MB) next to a 16-bit `_master.png` and a `.json` note. The owner's calibration library was 1.6 GB after two days and is copied with the recordings. Only the average of the frames is ever used. The stacker did not read the PNG: it averaged the raw frames again for every stack, because a 16-bit picture rounds the average (and the flat after its flat dark is taken off), which is too coarse to calibrate with.

## Decision

1. **The master is a 32-bit float FITS**, `<stem>_master.fits` beside `<stem>.json`. It holds the plain mean of the frames in float, the same numbers the stacker built from the raw frames (`calib::mean_of`), so a stack calibrated with it is the same stack. No frame is left out (no clipping, no median), and the header says so: `NFRAMES` (the number it is the mean of), `NREJECT` (0), `COMBINE = 'mean'`. The header also has `IMAGETYP`, `EXPTIME`, `GAIN`, `OFFSET`, `CCD-TEMP`, the region (`XORGSUBF`, `YORGSUBF`, `ROIW`, `ROIH`), `XBINNING`, `YBINNING`, `HIGHBITS` (the camera's high bit depth mode), `INSTRUME`, `SETUP`, for a flat dark `FLATFOR` (its flat), `MADEBY` (`capture` or `migration`) and `DATE`. The 16-bit `_master.png` stays as a preview.
2. **The frames are deleted after the master is saved and read back.** The master is written to a temporary name, flushed, read again and compared with what was meant to be written (size, every pixel as float bits, the frame count), and only then renamed into place and the frames deleted. If anything fails, the frames are kept and a notice says so: the raw frames are the only copy until a master has been verified. The note records `details.master_fits` and `details.frames_kept`.
3. **A setting keeps the frames** (`PUT /api/calibration/keep-frames`, config key `calibration_frames.keep`, default off; a switch in the Flats and darks sheet) for finding a problem with a master.
4. **Readers read masters.** The stacker (`rustflare_stack::calib`) reads the master when one is there (named directly, or beside the `.ser` it is asked for, or in place of a `.ser` that was deleted) and averages the frames when there is none, so a library of frames alone works exactly as before. With both, the master is used. The recorder's catalog names the master as the library file when there is one; an older `catalog.json` that names a deleted `.ser` is still found, because the stacker and the catalog export fall back to the master of the same entry. The live view reads the float master and rounds it to 16 bits for its integer pipeline, with the picture as the fallback. The library scan, `GET /api/calibration` and the sheet show the master and its frame count; `catalog::choose` and `choose_flat_dark` are unchanged and compare the settings in the notes, as before. A flat dark names its flat by library entry (the file name without `.ser` or `_master.fits`), so a flat dark made before the flat's frames were deleted still finds it.
5. **Migration, only on request.** `POST /api/calibration/masters` (`{"dry_run"?, "remove_frames"?}`; the Storage block of the sheet) turns the existing `.ser` calibration files into masters. `dry_run` defaults to true: it changes nothing and reports each entry and the space it would free (frames deleted minus masters written). `remove_frames` deletes the frames of the entries whose master was written and read back, or already exists and has the size and frame count of the frames. A real run is refused while something is being recorded. Nothing runs it by itself, and a deploy never touches an existing library.

## Alternatives considered

- Keep the 16-bit PNG as the master: rounds the average and the flat after the flat dark is subtracted; rejected.
- A clipped or median master: the stacker never did either, and the issue asked to reproduce what it builds today. The header has `NREJECT` and `COMBINE` so a later change can say what it did; the raw frames can be kept with the setting.
- Compress the FITS or store 16-bit with a scale: smaller, but another format to read and a loss of the exact mean. A float master is 4 bytes a pixel, twice a 16-bit frame, so a full-frame 533 flat of 20 frames is about 36 MB instead of 360 MB, and a flat of 3 frames is no smaller than its frames: the saving is in the number of frames, not in each one.
- Migrate by itself at start: no. The raw frames are the only way to rebuild a master if a frame turns out bad, so the owner looks at one master first and then asks.

## Consequences

- The library is the size of its masters. A dark of 30 frames at 1248 x 1248 is 6 MB.
- A master built from a bad frame (a cloud over a flat, dust on the diffuser) cannot be rebuilt from its frames once they are deleted. Retake it, or switch the setting on before taking flats you doubt.
- An old reader that looks for `<stem>.ser` of a library entry finds nothing once the frames are deleted: `rustflare-stack` reads the master, other tools must read `_master.fits`.
- Deleting a `.ser` from the file manager keeps the entry's note when its master exists.
- Hardware: not run on a camera. The 8-bit path (scaled by 257, as the SER reader does) is covered by the same arithmetic but has no test with real 8-bit frames.

## Addendum: a stopped run, and orphan raw files (issue #436)

A flat, dark or flat-dark run that is stopped (or fails) used to leave its raw `.ser` in the library with no master, and a run stopped before its first frame left a file whose header says 0 frames. Now: with at least `MIN_INTERRUPTED_FRAMES` (8) frames taken, the stop builds the master from them, with the same save and read back as a finished run, and only then deletes the frames; the note says `interrupted: true` and `interrupted, N frames`, and a notice tells the owner. With fewer frames the raw file is deleted at once (a mean of a few frames is a poor flat and a poor dark, and the notice says so); the setting that keeps calibration frames keeps those few frames too, except a file with no frame at all, which is always removed. A master that cannot be saved leaves the frames, as before.

Eight is a judgement: it is enough to average away most of the noise of a flat or dark and few enough that a run stopped early is still worth keeping; a stopped flat or dark is never made the live-view flat or dark (the owner did not finish it), it only enters the library.

A sweep removes orphan raw files, at start-up and after each run: a `.ser` in `calibration/<camera>/darks|flats/` that has no master and no note of the same stem (every finished run, and every library from before the masters, has a note) and was last written more than a day ago, never the entry being written now. Before it removes anything it logs an event `calibration_orphans_removed` listing the files. It never looks outside the calibration library, never touches a `.ser` that has a master or a note (a library from before the masters still needs its frames), and a file in doubt stays.
