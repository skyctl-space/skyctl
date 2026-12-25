# Capture formats and storage

How recordings are stored and what is in them. For the controls, see the [Record tab](../guide/record.md). Decisions: [ADR 0009](../adr/0009-capture-formats-and-flats.md) (formats, flats), [ADR 0011](../adr/0011-storage-selection-and-safety.md) (storage), [ADR 0012](../adr/0012-burst-capture-and-ram-buffer.md) (bursts, buffer).

## Output

Every file format in detail (SER layout, notes file, stack FITS headers, manifest, logs): [File formats](file-formats.md).

Recordings: `<data-dir>/<local date>/<target>_<camera tag>_<setup tag>/<kind>_<local time>[_name].<ext>` (the Pi's local date and time when the recording starts, no `Z`, [ADR 0031](../adr/0031-name-files-in-local-time.md); older files end in `Z` and are UTC; the metadata inside the files is always UTC) with a `.json` sidecar (camera controls, mount and tracker state, the calibration key, details). The folder is named from what is active when the recording starts: the target is the profile (`sun_ha`, `sun_white`, `moon`, `other`) or the planet last gone to (`saturn`); the camera tag is the camera's name without the maker (`ASI533MC-Pro`); the setup tag is the named optical setup (left out when none is in use). Tags are short ASCII without spaces; two names that give the same tag get `-2`, `-3`. They are kept in the settings file (key `tags`), where one can be edited. Every folder with recordings holds a `catalog.json` (below). Folders from before this layout (ADR 0024: `<date>/<kind>_...` without the inner folder) are still read.

Calibration frames go to a library that is reused across nights: `<data-dir>/calibration/<camera tag>/darks/` and `.../flats/`. The file name carries what decides whether it fits: a dark is `dark_g100_o30_10p3ms_16bit_roi512_m10C_20261128_155306` (with `.ser`, or only `_master.fits`: see below) (gain, offset, exposure with `p` for the decimal point, bit depth, `full` or the region's size, sensor temperature with `m` for minus, date and time), a flat is `flat_c11-barlow2x_g100_o30_16bit_full_20261128_155306` (the optical setup instead of the exposure). The note beside it has the full key (see [calibration](../guide/camera.md#darks)).

## catalog.json

One per recording folder; it says which library dark and flat calibrate each recording, so a tool on a laptop does not have to guess. It is written after each recording (a finished burst rewrites it at most every 30 s, the end of a job always) and rebuilt from the files and their notes, so `POST /api/catalog/refresh` (`{"path"?}` a day or a folder, none for every day) gives the same result after new darks or flats were taken. Paths are relative to the folder, pointing into the library (nothing is copied).

```json
{"version": 1, "camera": {"tag": "ASI533MC-Pro", "name": "ZWO ASI533MC Pro"}, "setup": "C11 + Barlow 2x",
 "recordings": [{"file": "seq_041233.ser", "order": 1, "start_utc": "...", "frames": 9000, "profile": null,
   "settings": {"camera": "...", "roi": [1248, 1248, 512, 512], "exposure_us": 8000, "gain": 100, "offset": 30, "bit16": true, "temp_c": 18.4, "setup": "C11 + Barlow 2x"},
   "dark": {"file": "../../calibration/ASI533MC-Pro/darks/dark_....ser", "match": "exact", "differs": [], "size": 123456789},
   "flat": {"file": null, "match": "none", "differs": [], "size": null}}]}
```

`POST /api/catalog/export` (`{"path"}`, also *Export with calibration* in the Files screen) copies the dark and flat files the catalog names into `calibration/` inside the folder and points the catalog at the copies (`"exported": true`), so the folder is complete when copied to another computer; refreshing the catalog points it back at the library. The stacker (`skyctl-stack`) reads the catalog: it applies the dark and flat marked `exact`, names a `nearest` one in the stack's notes without applying it, and uses its configured darks and flat only when the catalog has nothing exact.

`match` is `exact` (nothing differs), `nearest` (the fewest differences, named in `differs`) or `none`. Of equal matches the closest sensor temperature and then the newest wins. A recording whose note has no settings (made before the key was written) is listed with `none` and a `why`.

| Kind | Files | Notes |
|---|---|---|
| `frame_…` | `.png` | 8 or 16-bit grayscale |
| `seq_…` | `.ser` *or* a folder of `frame_000001.png…` | one sequence; stop by frame count and/or duration |
| `burst_…_b001` | same | one per burst of a schedule |
| `flat_…` | `_master.fits`, `_master.png`, `.json` (and `.ser` in an older library or with the keep-frames setting) | the master flat: the float mean of the frames with the settings in its header (see [file formats](file-formats.md)), a 16-bit preview, and the note. The raw frames are deleted once the master was written and read back ([ADR 0033](../adr/0033-keep-only-the-master-of-flats-and-darks.md)) |
| `dark_…` | `_master.fits`, `_master.png`, `.json` (and `.ser` as above) | the master dark (a flat dark too, with `FLATFOR` in the header), built like the flat. Libraries made before ADR 0033 hold the raw frames; `POST /api/calibration/masters` converts them on request |
| `*.fits` | one file per frame in a folder | header has time, exposure, gain, instrument |

Download from the **Files** screen (see [Record](../guide/record.md#files-file-manager)); a folder can be downloaded as one `.tar` or `/files/<date>/<folder>/<name>`.

## Bursts and the RAM buffer

Frames are captured at camera speed into a **RAM buffer** and written to disk by a separate thread, so a slow USB stick does not limit the frame rate. **Record > Sequence > Repeat every (s)** schedules "100 frames every 30 s": *frames or seconds* per burst, *every* = start-to-start spacing, *bursts* = how many (blank = until you press Stop). Live view, tracking and guiding keep running between bursts.

- Buffer size (default 1 GB) is set in Settings > Advanced > RAM buffer and capped to 70 % of free memory. The Record tab shows whether a burst fits and the average disk load of the schedule; while recording it shows buffer fill and measured disk speed.
- If a burst is larger than the buffer, then once it is full capture either slows to disk speed (*Never lose frames*, no frame is lost) or keeps full speed and drops frames (*Keep camera speed*; Record > Advanced > *If the storage cannot keep up*): the oldest frames still waiting for the disk are overwritten by the camera and counted. A recording that lost frames says so in four places: the live count in the recording status, a note on the Record tab until the next recording starts, an entry in the event log (`frames_dropped`) and the burst's `.json` (`dropped_frames`, and `frames_written` next to the number captured).
- After the last burst the state is *flushing* until everything is on disk; storage changes and closing the camera wait for it. Stopping the service flushes first.
- **Formats:** *SER* (one file per burst), *PNG* or *FITS* images (a folder per burst). Each burst also gets a `.json` sidecar.

## Storage

Choose where captures go in **Settings > Storage** (*Save to*): detected USB drives are listed with free space and the recording time left at the current frame rate. The choice is saved.

- **On Windows (experimental)** recordings go to `Pictures\SkyCtl` unless you choose another folder, and ejecting is not supported: use *Safely Remove Hardware* ([Windows](../guide/windows.md)). The rest of this section describes Linux.
- **The Pi's own SD card** is offered in the Storage panel as *Internal storage (SD card)* (*Keep this much free*). Use it for a short, fast event or for the stack-only and best-frames modes, not for long full-rate recordings: it writes at roughly 30 to 90 MB/s, so the RAM buffer fills in seconds. A **reserve** (8 GB by default, 2 to 100 GB, *Keep this much free* in the panel) is always kept free for the system, its logs and settings: a recording will not start without it and stops cleanly before it would use it, counting the frames still in memory that have yet to be written (`PUT /api/storage/reserve`).
- A removed drive is **never silently replaced by the SD card**: captures refuse to start until it is back, and a running capture stops cleanly and keeps its frames.
- Capturing stops (cleanly) when less than 50 MB is free; starting needs 200 MB.
- **FAT32** (most factory-formatted sticks): a file cannot exceed 4 GB. SkyCtl detects this and **splits SER files into `_part2`, `_part3`…**; PNG folders are unaffected. For long sequences exFAT or ext4 is better (SkyCtl never formats a drive). A drive pulled without ejecting, or one the kernel mounted read-only after errors, is reported in words in the Storage panel with what to do.
- The service must be able to write to the drive: after `sudo apt install` it runs as the installing user, which owns auto-mounted drives. Otherwise: `sudo skyctl-user <your-login>`.

## Flats

1. Point at a uniform source (diffuser over the aperture, or defocused sky). Leave the optical train and focus as for your lights.
2. Choose frame count and target level (default 50 % of full scale).
3. SkyCtl stops tracking and guiding, then adjusts exposure, measuring the mean level and rescaling exposure, backing off hard if the frame clips, until the mean is within ±5 % of the target. Then it records the frames, writes the master, and **restores your previous exposure**.
4. If the level cannot be reached within the camera's exposure range it stops with an explanatory error (e.g. "too bright even at minimum exposure": add more diffusion or reduce gain).

The sidecar JSON records the flat exposure and final mean level so lights and flats can be matched (same gain/offset/format!).

## Sizes

Roughly `width × height × bytes` per frame: 1280×960 at 16-bit is 2.4 MB, so 1000 frames ≈ 2.4 GB. The Storage panel shows recording time left.

## HDR bracketing lanes

For eclipses and the Moon: Record tab > *HDR lanes* (or `POST /api/capture/lanes`). Define 2 to 6 lanes, each with a name, an exposure (and optionally a gain) and a frame count or duration. The engine cycles through them in order, repeating for the number of cycles you give (or until stopped). Each lane records into its own folder, `<session>/lane-<name>/<name>_c001.ser`: one short raw video per lane and cycle, with a notes file holding the exposure and UTC times. Stack each video with lucky imaging into one frame; the stacks of one lane, in cycle order, form a time-lapse, and the lanes merge into HDR frames. Add `cycle_interval_s` ("Repeat a cycle every (s)" in the app) for a steady cadence, for example a new cycle every 60 s. Sessions are saved as `hdr_<time>/` or, with `"kind":"prominence"`, `prominence_<time>/` (a `disc` lane and a longer `prominence` lane), each with a `session.json` describing the lanes. The first frames after each exposure change are discarded, and the exposure and gain you had are restored at the end. Presets for partial phase, diamond ring and totality are starting points; choose exposures at the eyepiece. Switching lanes costs a couple of frame times, so lanes are cycled rather than interleaved frame by frame.

```
curl -X POST localhost:8080/api/capture/lanes -H 'content-type: application/json' -d '{"name":"eclipse","cycles":10,"format":"ser","lanes":[{"name":"short","exposure_us":200,"frames":100},{"name":"long","exposure_us":20000,"frames":50}]}'
```

!!! note "Status"
    Built and tested on the simulator. Exposure-switch latency on a real camera and behaviour at full rate on a USB stick have not yet been measured.

## Filters

A recording (or a lane) can be taken through a filter of the filter wheel ([ADR 0042](../adr/0042-filter-per-recording-and-per-lane-and-flats-by-filter.md)). The filter is in the FITS `FILTER` card, in the note (`filter`, `filter_wheel`, `details.filter`, `details.filter_turn_s` and `calibration_key.filter`), in the lane's entry of `session.json` and in the file name after the time: `seq_100901_Ha_name.ser`, `lane-corona1/corona1_Ha_c001.ser`, `flat_c11_Ha_g100_...`. A flat belongs to its filter (the library compares it), a dark does not.

## Colour cameras

Colour cameras (Player One and ZWO ASI colour models report their filter layout) are handled as raw Bayer sensors:

- **Live view:** each 2x2 block of the mosaic becomes one colour pixel (a "superpixel" demosaic, no interpolation), so the preview is in colour at half the sensor resolution and costs about the same as the mono preview.
- **Recordings stay raw.** SER files are the undemosaiced mosaic with the Bayer pattern in the header (COLORID 8 to 11), which is what AutoStakkert, PIPP, Siril and others expect for planetary and lunar work; they debayer when stacking. FITS files carry `BAYERPAT`, `XBAYROFF` and `YBAYROFF`. A single-frame PNG is saved both raw (`_raw.png`) and as a debayered (bilinear), white-balanced 16-bit colour PNG.
- **Tracking and guiding** run on the raw mosaic (fine for a bright disc; the Sun is found by its edge).
- **Flats and darks** are per photosite on the raw mosaic, so they correct each colour separately.
- Do not use hardware binning with a colour camera: it destroys the pattern.
- The simulator has a colour camera ("Simulated colour camera (RGGB)", id `sim_osc`) for testing.

- **White balance** (Camera tab > Colour): **Auto** makes the bright disc neutral, **Manual** takes red and blue gains (0.25 to 4), **Off** shows the sensor's own colours (`PUT /api/colour`). It applies to the live view and to the debayered single-frame PNG, never to recordings.
- **Histogram:** a colour camera reports `histogram_rgb` and `saturated_rgb` next to the combined histogram, each channel counted from its own photosites.

Not available yet: a full-resolution interpolating demosaic for the preview (it is half resolution), and a debayered video. The stacker stacks a colour recording as three planes (red, green, blue, not white balanced), see [Stacking](../guide/stacking.md#colour-cameras) in the user guide; not yet run on a real colour camera (issue #369).
