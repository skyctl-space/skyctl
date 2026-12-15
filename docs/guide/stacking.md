# Stacking

SkyCtl can stack your recordings into sharper still images, on the Pi, without disturbing a recording. It is a separate program, `skyctl-stack`, that works on the raw SER files and writes FITS stills; the recordings themselves are never changed.

!!! note "Status"
    Tested on the simulators and on real field-day recordings (disc and prominence lanes, on a Pi 5 and a Mac). Not yet run for hours alongside a real recording, and not yet compared with AutoStakkert or Siril on the same data.

See also [After each burst](recording-modes.md): the recorder can stack bursts straight from memory and skip the video.

## What it does

For each recording (a burst of frames), it applies your dark and flat, aligns every frame, keeps the best ones (25 % by default), averages them, and writes a 32-bit float FITS file. The alignment is **multi-point**: besides one shift per frame it measures a shift for many small patches, because seeing bends the picture differently a few arcseconds apart, and each patch keeps its own best frames. On a field-day disc burst this gave visibly crisper detail than a single shift per frame. A 100-frame burst of 1944x1472 takes about 8 seconds on two cores of a Pi 5.

## The page: More > Stacking

More > Stacking shows what the stacker is doing (stacking a recording, paused and why, nothing to do), how many stacks there are with an **Open the stacks in Files** button (the stacks themselves, with thumbnails, previews and downloads, are looked at in the [file manager](record.md#files-file-manager), in the `stacks` folder), and, under *Stacker settings*, the same options as `stack.json`: on/off, when to stack, frames kept, multi-point, and the black disc of prominence stacks. A *Calibration* card above them is read-only: the dark and flat the library gives for the camera now, and the dark and flat the last stack used with the manifest's reason. The old *Flat* and *Darks* pickers are a collapsed *Fixed dark or flat* fallback, used only when no library master matches exactly. The main ones (on/off, multi-point, frames kept, the black disc and its size) are also on the Record tab, under *After each burst > Stacker settings* (the options are on the Record tab as well as in More), so they can be set while you set up a recording. If the stacker service is not running (unusual: it is enabled with the package), SkyCtl starts it again by itself, after 20 s and then with growing pauses, and the page says how many times it tried and why a try failed (the package installs a polkit rule, for the account the recorder runs as, that lets it start that one service). Until it is back, bursts are saved as video, and the Start button says so.

## Prominence stacks and the black disc

A prominence lane recorded with **Save the disc position with every prominence frame** keeps its frames raw: the Sun's disc is saturated, not blacked out. The recorder saves where its Sun model put the disc in each frame. After stacking, the stacker moves those positions by each kept frame's alignment, takes the median, fits a circle to the disc's edge in the stack itself, and draws a black disc of 100 % of that radius (a recorded position, used when the edge cannot be found, gets at least 103 % because it is only known to a few tens of pixels). A real prominence recording showed why the margin is small: at 103 % most of a prominence's base was hidden, at 101 % it was complete, and 100 % gave the best result by eye. Doing it once on the stack, instead of frame by frame, removes the jumping disc and the rings it left at the limb. If the edge cannot be found (a cloud, the Sun out of view) the recorded position is used and the manifest says so.

In More > Stacking, **Black disc on prominence stacks** switches the drawing off (the stack then keeps the disc as recorded, with its position in the FITS header as `DISCX`, `DISCY`, `DISCR`) and sets its size. The setting applies to stacks made from now on. To change an existing stack, open it in **Files** and press **Re-stack**: the stack is deleted and made again from its recording with the current settings. Prominence recordings made before 0.6 have the disc blacked out in the recording itself, so re-stacking them cannot undo it.

## Why a stack can be dark, and what the grade means

The stacker keeps the best 10 to 25 % of the frames of a burst, and "best" means sharpest, not brightest: the score is taken per unit of brightness, because the light changes during a burst and a dimmer frame is scaled up to the level of the kept ones. Inside a burst that works. What it cannot see is a burst that was dark **as a whole**: a cloud, a tree's shadow across the telescope, the Sun low behind haze. Its best frames are all dark, so its stack is dark, soft or nearly black, and as a file it looks like any other.

So each stack is measured once, when it is made (older ones when you press **Measure** in Files, or `skyctl-stack measure <folder>` by hand): its **level** (the median of the Sun's disc), its **sharpness** (detail a few pixels wide on the disc in proportion to its brightness, measured after a light blur so that pixel-scale noise and a flat's or dark's fixed pattern do not count), its **noise** (grain in a flat patch at the centre, in proportion to the level), whether one side is darker than the other (a **shadow** across part of the picture) how bright the kept frames were next to the burst's best, and how **patchy** the picture is (below). The numbers are written in the FITS header (`STKLEVEL`, `STKSHARP`, `STKNOISE`, `STKGRAD`, `KEPTBRIT`, `STKQUILT`, `STKQRAW`, `STKQIMG`, `STKQBORD`, `STKQGRID`, `STKQBIMG`) and in `stacks/manifest.json`; the pixels are never touched.

The grade is made when a folder is listed, from those numbers and the folder's other stacks of the same exposure and gain (at least three), so it follows the folder: the same stack is good in a thin-haze day and dark among bright neighbours. A stack is **dim** below 70 % of the folder's median level, **dark** below 35 % (or when it is almost all noise), **soft** below half of the median sharpness, **noisy** above twice the median noise, **patchy** when the tiles of the picture differ in brightness (next section), and **dim** also when one side is much darker than the other or the kept frames were under 70 % of the burst's best light. The quality number is the weakest of those parts. Stacks with a black disc drawn over the Sun (prominence lanes) are measured but not graded. Details: [ADR 0036](../adr/0036-grade-stacks-against-their-folder.md).

### A patchy stack: squares and a band of different brightness

Multi-point stacking gives every alignment point its own best frames and adds that point's square box of each of them into the picture. When the light changes during the burst in a way that is **not the same over the whole picture** (the shadow of a palm tree or a cloud's edge sweeping across, a partial haze), the frames each point picks differ in light, and every square carries its own frames' light level: neighbouring squares then differ in brightness and show as a **quilt**, mostly where the light changed most. The frame-by-frame brightness matching cannot help: it gives a whole frame one gain, and the change was not the same everywhere. Sharpness is not affected; the squares are only a difference of level, but they look bad and they spoil any measurement on the picture.

Since 2026-12-11 the stacker also brings **each box to the light the kept frames had at that place** (the mean of the kept frames' light there, which is what the global stack under the boxes has too, so the boxes and their surroundings agree): the gain of a frame's box is that light over the box's own, between 0.5 and 2, and the first 0.5 % of a difference is left alone, so a burst of even light stacks exactly as before. Cost: a few hundredths of a second for a 300-frame burst. Switch it off with `--no-level-match` only to see what it does.

The stacker also **measures** how uneven the tiles' light still is: per alignment point the mean light of the frames chosen for it over the kept frames' light there, and the spread (95th minus 5th percentile) of that over all the points. It is written as `STKQUILT` (what the finished stack has, normally 0.2 to 1 %) and `STKQRAW` (what it would have been without the matching, up to 15 % in a shadowed burst). A stack with `STKQUILT` above 3 % is graded **Patchy**. Stacks made before this have no such number, and their raw bursts are not kept: **Measure** (or `skyctl-stack measure`) therefore also estimates the steps **from the finished picture** (`STKQIMG`): the level of each tile of the grid against its neighbours', robustly. A smooth picture gives about 1 % (granulation); a patchwork 2 to 3 % and more. On the 539 stacks of one day this flagged 12, among them the one that showed the squares; they are only **marked** (the picture's detail may be fine), never picked by *Select the poor stacks*. The estimate assumes the default grid (24 px boxes, 2x binning) and is only a hint.

Two more things can show in a multi-point stack, in a picture stretched to its local contrast: a **straight band** along the edge of the area the tiles cover (the top, left and right edges of the picture, a few percent lighter or darker, a hundred pixels long and more), and **hard-edged squares** at the tiles' pitch (72 px). Both are where one tile's frames or light differ from the next tile's or from the global stack that the picture fades into. Since 2026-12-11 the tiles are blended with windows twice the pitch wide (so they hand over to each other over a whole 72 px and not 24) and fade into the global stack over 72 px at the edge of their area, instead of stepping; the stacker measures what is left (`STKQBORD`: the step in light across the edge of the area; `STKQGRID`: how much steeper the picture is across the lines between tiles than at their centres) and grades **Patchy** above 1.5 % and 0.6 %. Older stacks get `STKQBIMG` from **Measure**: the step in light across the outline of the default grid laid on the picture, patchy above 4 % and 1.4 times the folder's median (the limb gives about 3 %). On the 34 stacks of one day the owner had picked out as patchy, with 458 others, the two estimates together flag 28 of the 34 and 4 of the others (three of them show the band when looked at). Stacks made with other multi-point settings than the default grid are not seen by the picture's estimates.

## Seeing: which bursts were the best, and stacking the best ones together

Some bursts are sharper than others because the seeing was better for a few seconds. The stacker already reads every frame of a burst to rank it, and since 2026-12-13 it keeps a short summary of that ranking for each burst, so you can compare the bursts of a day without opening them ([ADR 0050](../adr/0050-seeing-per-burst-and-stacking-the-best-bursts.md)):

- **Seeing score**: how much detail the sharpest quarter of the burst's frames had. It is the same measure the stacker ranks the frames with, made comparable between bursts. In Files it is shown as a percentage of the **typical burst of that folder** (100 % is typical, 150 % has half as much detail again in its best frames). It is only compared with bursts of the same exposure and gain, and only when there are at least three of them: otherwise the line says "not compared yet".
- **Frames good**: how many frames reach 80 % of the burst's best-quarter detail. A burst that was sharp all the way has many; one with a single lucky moment has few.
- **Wobble**: how much the picture jumped between frames, in pixels (a steady drift does not count, a single failed alignment does not either). It is the seeing's tip and tilt; it is shown beside the score and does not change it, because the stacker aligns the wobble away.

A burst's summary is written when it is stacked (the stacker's list, `stacks/manifest.json`, and the stack's header: `STKSTOP`, `STKSMED`, `STKSGOOD`, `STKSJIT`). For recordings made before, or never stacked, press **Look at them** in Files (Best bursts), or run `skyctl-stack seeing <folder>`: the stacker reads each recording once, at low priority and only while nothing is recording, and keeps the result in `stacks/seeing.json`. Nothing is stacked and no file changes.

In Files, open a folder of recordings and press **Best bursts**: the recordings are listed best first with their score. Under the list, **Stack the best N** (N is 5, or a tenth of the bursts if that is more; change it in the box) asks the stacker to rank the frames of those bursts **as one list** and to stack the best part of it into one still, `stack_best5_<name of the first burst>.fits`, in the day's stacks. That is different from stacking each burst: the best frames of all of them compete. Only bursts taken with the same exposure, gain and orientation stack together (the screen says how many it left out), the recordings are not changed, and the button waits while a recording is under way. A burst that exists only as a stack (the recording mode *Stack only*) has its numbers but no raw frames to combine. By hand: `skyctl-stack combine <file.ser>...`.

## Colour cameras

A recording from a one-shot colour camera (a SER with a Bayer pattern: ZWO ASI533MC, ASI2600MC Pro, ASI715MC and the like) is stacked in colour, for planets, the Moon and the white-light Sun, in every mode (*Stack only*, *Best frames + stack*, a stack after the recording, `skyctl-stack`). The stack is a FITS with **three planes** (red, green, blue) and a *Colour* tag in Files with a colour thumbnail.

How it is made ([ADR 0041](../adr/0041-stack-colour-recordings-as-three-planes.md)): the dark and the flat are applied to the raw mosaic, as the sensor recorded it, before anything is turned into colour; the flat is divided **per colour position** (each of the four photosites of the 2x2 block is normalised to its own mean), so a flat taken under a coloured panel does not change the balance between red, green and blue. Ranking the frames and aligning them use the 2x2 mean of the mosaic (a luminance picture at half the size, so the binning is always at least 2 and even). Only the frames that are kept are turned into colour (bilinear), each shifted by its own sub-pixel shift, and averaged, one colour at a time. Multi-point alignment, sigma clipping, `--rank`, `--keep`, `--global` and the other options work as for mono.

- **The stack is not white balanced.** It keeps the sensor's own colours (a raw one-shot-colour picture looks greenish); the thumbnail is balanced for display only, and the white balance you chose in the Camera tab does not touch a stack. Balance and stretch it in your own tool (Siril, PixInsight, Photoshop read the three planes as RGB; the header has `BAYERPAT`, `COLORTYP = 'RGB'`, `DEMOSAIC = 'bilinear'` and `WBALANCE = F`).
- **The grade and the measures use the luminance**, (R + 2 G + B) / 4, so a colour stack is graded against the other stacks of its folder like any other.
- **Darks and flats** of a colour camera are mosaics too: take them as usual in the Camera tab. A dark must be taken with the same pattern (the same camera and region), which the library's matching already requires.
- **It costs more.** A colour stack takes about twice the time of a mono one of the same frame size, and a colour camera's frames are usually bigger. Measured on a Mac (a Pi 5 is about nine times slower): 0.018 s per frame at 1944 x 1472, 0.06 s at 3008 x 3008 (ASI533MC), 0.25 s at 6248 x 4176 (ASI2600MC Pro, with the stacker held to one thread so it stays under 1.6 GB). On a Pi 5 that is about 50 s for a 300-frame burst of 1944 x 1472, so a burst every 30 s may not be stacked in time and is then written as video with a notice (fewer frames per burst, or a smaller region of interest, fixes it; a planet does not need the whole frame). A full-frame 2600MC burst does not fit the Pi's stacker: use a region of interest, or keep the video and stack on a computer. Not yet run on a real colour camera or the Pi.

## Running it by hand

```sh
skyctl-stack stack burst.ser                       # one recording, FITS in stacks/ next to it
skyctl-stack session /media/pi/DRIVE/skyctl/2026-11-22/prominence_...   # every recording under a folder, into stacks/
```

**Which dark and flat a stack gets.** Nothing needs to be set in `stack.json`, and the Camera tab's *Flats and darks > Manage* shows the choice before you record (*Automatic: best match* for darks, *Automatic: newest flat that fits* for flats). For a recording on disk the stacker reads the recorder's `catalog.json` in the folder; for a burst stacked straight from memory (*Stack only*) the recorder sends, with the burst, the library dark and flat that fit the camera's settings exactly (camera, picture size, exposure, gain, offset, 16 bit, temperature, optical setup, binning and, for a flat, the filter). What you chose in the Darks and flats sheet decides first: **Skip** applies no master for that step (the note says *skipped by choice*), and a master you **chose** is applied only while it fits these settings, otherwise none is (the note says it was chosen but does not fit; no other master takes its place). With *Automatic*, a *nearest* match (something differs) is never applied, with one exception: a dark with the right exposure, gain and offset that was taken at another sensor temperature is still applied (the sensor warms up during a session, and a dark a few degrees off is far better than none); a dark that differs in anything else ranks after it, and the stack's note says the dark differs in temperature. Either way the stack's FITS header says `DARKCORR` and `FLATCORR`, and the manifest note says which file was used or why none was. `FLATDARK = T` says the flat was dark-corrected: the catalog (and the burst's `calibration`) also names a **flat dark**, a dark taken at the flat's own exposure, gain and offset (Camera tab, [Flat darks](camera.md#flat-darks)), and the stacker subtracts it from the flat master before normalising it. `FLATDARK = F` with a flat means the flat carries the dark current of its own exposure, which shows as a fixed pattern when the flat was a long exposure; take flat darks. Before 0.19.1 a burst stacked from memory used only the `flat` and `darks` set in `stack.json`, which are empty by default, so those stacks had no calibration.

With a flat and darks (made in the Camera tab: each is a saved master, `..._master.fits`, a 32-bit float picture of the average of its frames; older ones that still have their raw frames `.ser` are averaged by the stacker as before, and when both exist the master is used; the 16-bit PNG copies are previews and are never read). A stack's manifest note names the file it used:

```sh
skyctl-stack session <folder> --flat flat_083838.ser --dark dark_082435.ser --dark dark_082433.ser
```

A dark is applied only if its exposure (within 3 %) and gain match the recording's; otherwise it is left out and the manifest says so. Other options: `--keep 10` (percent of frames), `--global` (one shift per frame, faster), `--clip 2.5` (sigma clipping; uses global alignment), `--u16` (16-bit FITS instead of float), `--threads N`. `skyctl-stack` without arguments lists them all.

## Tuning the stacker

The defaults suit the recordings made so far, and most people never change them. This section is for comparing the stacker with another program (Siril, AutoStakkert) or for a recording that stacks badly. Each option is a flag of `skyctl-stack stack` and `skyctl-stack session`; the three marked *(setting)* are also keys in `stack.json` and in `PUT /api/stack/config`, so a running stacker uses them. The others are command-line only.

| Option | Default | What it does, and when to change it |
|---|---|---|
| `--keep PERCENT` | 25 | The share of frames kept, the best first. Fewer is sharper and noisier; more is smoother. Also a setting (*Keep best*). |
| `--no-level-match` | on | Multi-point only: leave each box at its own frames' light instead of bringing it to the light the kept frames had at that place. Only to see what the matching does (a patchwork of squares in a burst of uneven light). |
| `--global` | multi-point | One shift per frame instead of one per alignment point: faster, a little less sharp. Also a setting (*Multi-point alignment*). Use it to see what multi-point gains: the report prints the detail measure of both. |
| `--ap-half N` *(setting `ap_half`)* | 24 | Half the width of an alignment point's box, in binned pixels (the points are spaced 1.5 times this apart). Smaller boxes follow local distortion more finely but have less detail to lock onto; larger boxes have more, but average over a larger patch. The default has not been tuned beyond the recordings so far. |
| `--search N` *(setting `search`)* | 14 | How far, in binned pixels, a point may move away from the frame's global shift. A larger range can follow a picture that wobbles more, at the cost of more work and more chance of a point locking onto the wrong detail; a smaller one does the reverse. Not tested against bad seeing. |
| `--min-structure F` *(setting `min_structure`)* | 0.05 | A point is used only if its detail is at least this fraction of the 90th percentile of all candidate points. Higher drops points on smooth areas (a glow around a prominence, a featureless disc); lower keeps more, weaker points. The comparison folder for the disc used 0.01. |
| `--register PERCENT` | 50 | The share of the frames, the best by global score, whose points are measured. The rest of the frames are described in the stacker's own notes; the default has not been tuned. |
| `--refine PERCENT` | 10 | **Global alignment only** (`--global`, or `--clip`). After the first alignment, align a second time against the mean of the best PERCENT of the frames; 0 turns the second pass off. With multi-point alignment (the default) there is no second global pass, so the report says it moved 0.00 px: the alignment points do the fine work. On the one recording tried with `--global`, the second pass moved the frames by 0.4 px and made no measurable difference to the detail. |
| `--clip SIGMA` | off | Sigma-clip the mean: pixels further than SIGMA standard deviations from the mean are left out (2.5 is a good start). It works on the global-shift stack, so it turns multi-point off. |
| `--rank reference\|laplacian\|order\|worst` | `reference` | How the best frames are chosen. `reference` correlates each aligned frame's detail with the mean; the others exist for comparison and tests (`laplacian` is noise-sensitive, `order` takes the first frames, `worst` the worst). |
| `--bin N` | 2 | Binning of the images used for ranking and alignment (not of the stack). 1 works on the full-size frames: slower. Not compared. |
| `--whiten F` | 0.7 | 0 is a plain cross-correlation, 1 a full phase correlation. 0 is a plain cross-correlation, 1 a full phase correlation, which weighs fine detail more and brightness gradients less. The default has not been tuned against other values. |
| `--integer-shifts` | off | Shift by whole pixels only: no resampling blur, but up to half a pixel of misalignment. |
| `--no-align` | off | No alignment at all (for a mount that tracked perfectly, or for a test). |
| `--u16` | float | Write unsigned 16-bit FITS instead of 32-bit float. Also a setting (`float`). |

To compare settings on one recording, run the stacker into separate folders and open the FITS files side by side:

```sh
skyctl-stack stack disc.ser --out out-default
skyctl-stack stack disc.ser --out out-global --global
skyctl-stack stack disc.ser --out out-structure --min-structure 0.01
```

Each run prints the **split-half detail** of the multi-point result and of the global-shift stack of the same frames, which says whether the points helped. It does not replace looking at the pictures: check the borders between alignment points for steps, and the noise in smooth areas. Change one option at a time.

## Running on the Pi as it records

Nothing to start: the package installs the stacker as a service and **enables it**, so it is always ready. It runs at the lowest CPU and disk priority with a CPU and memory ceiling, as the same account as the recorder, and starts again by itself after a reboot or a crash. (To switch it off, use the switch in More > Stacking; `sudo systemctl disable --now skyctl-stack` stops the service itself.)

It only stacks **recordings made after it was installed**, the ones the recorder has marked finished. Older recordings on the drive are left alone unless you turn on *Also stack older recordings* in More > Stacking (or `"include_unmarked": true` in `stack.json`), or run `skyctl-stack session <folder>` by hand. The recorder writes a small `capture.state` file and a `.ready` marker beside each finished recording; the stacker reads those and stacks every finished recording, oldest first. Results go to `stacks/` on the same drive (the folder structure is mirrored, with a `manifest.json`).

Settings are in `/var/lib/skyctl/stack.json` (all optional):

| Key | Default | Meaning |
|---|---|---|
| `policy` | `between_bursts` | `when_idle`: only when nothing is recording. `between_bursts`: also in the gaps of a recording that waits for its next burst (when the gap is long enough, see `min_gap_s`). `always`: whenever there is work. It never starts while frames are being written, except with `always`. |
| `min_gap_s` | 15 | The shortest gap in which `between_bursts` starts a stack. |
| `keep_percent` | 25 | Frames kept, the best first. |
| `multipoint` | true | Alignment points; false is faster and a little less sharp. |
| `ap_half`, `search`, `min_structure` | 24, 14, 0.05 | Multi-point tuning, see [Tuning the stacker](#tuning-the-stacker). Kept to 8 to 64, 4 to 40 and 0 to 1. |
| `threads` | 2 | |
| `flat`, `darks` | none | Raw SER recordings, absolute or relative to the storage folder. |
| `include_unmarked` | false | Also stack older recordings that have no finished-marker. |
| `telemetry` | true | Keep the behaviour log described above. |
| `enabled` | true | |

Progress is in `/var/lib/skyctl/stack-status.json` (state, what it is working on, how many are waiting). If the Pi is turned off, the stacker carries on with whatever is not stacked yet the next time it runs.

## Telemetry: how it behaves next to a recording

The stacker keeps a record of its own behaviour so you can review later how it coexisted with a real recording. It is on by default (`"telemetry": false` in `stack.json` turns it off) and written as JSON lines to `/var/lib/skyctl/logs/<date>/stack.jsonl`, next to the recorder's logs (same size and age limits; the debug API serves them: *More > Logs and folder names* and [Debugging](../reference/debugging.md)):

- **start:** the limits it was given (cgroup `cpu.max`, `cpu.weight`, memory limit, the cores it may run on, nice value, systemd's CPU quota, I/O class and weight), and the config.
- **state:** every change between idle, working and paused, with the reason and what the recorder was doing at that moment.
- **job:** per recording: wall time, CPU seconds (user and system) and how many cores that is on average, CPU throttling by its quota (periods and seconds), busy percentage of every core, memory and I/O pressure stalls, the time in each phase, and a summary of 2-second samples during the job (temperature, clock, firmware throttle flags, memory, which cores its threads ran on, and whether the recorder was writing frames).
- **irq / cores:** how many USB, SD-card and network interrupts fired on each core during the job, next to the busy percentage of each core, so a stacker job on a core that also serves the camera's USB interrupts would show.
- **sample** every 2 s during a job, **idle** once a minute between jobs.

`scripts/analysis/stack_telemetry.py /var/lib/skyctl/logs` (or `http://<pi>:8080`) prints the limits, a table of jobs, the pauses and anything that looks like interference (throttling, high temperature, an I/O stall, a job that ran while the recorder was writing). A first run is in [the telemetry run of 2026-11-22](../project/stacker-telemetry-run-2026-11-22.md).

## What to expect

- Stacks are **derived data**: the SER files stay the product. Delete `stacks/` any time to start again.
- The stack is as sharp as the seeing allows. It does not sharpen; apply wavelets or deconvolution in your own tool.
- A colour (one-shot colour) camera's recordings are stacked as colour, see the next section. A mono camera's stacks are made exactly as before.
