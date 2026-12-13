# Record tab

![Record tab](../img/manual/record.png)

!!! note "Screenshot"
    The picture is from 2026-11-21 and shows an older layout (before the single Record form, After each burst, Stills and Files, and before the recording bar moved out of this tab). The text is current.

This tab opens with one card, *Start will record: 300 frames, every 60 s, 600 times* (with when it ends and the size of a burst), and one row for each decision: **What to record**, **How much and how often**, **After each burst**, **Saving to**, **Advanced** and **Single frame, prominence pair**. Each row shows its value and opens a sheet with only that decision's fields; **Done** closes it. Everything below that describes a field is in the sheet of the row named above it. This tab is for setting up a recording. Pause, Stop and everything that changes while it runs are on the [recording bar](#the-recording-bar) under the picture, on every tab, and the warnings and hints are short, dismissable messages in the [status bar](screen.md#the-status-bar). While a recording runs the form is greyed with one line, *Locked while recording. These settings apply to the next recording.*

Frames go into a RAM buffer and are written to disk in the background, so the camera does not slow down for the disk until the buffer is full. Under **After each burst** you can also have each burst stacked from memory, and choose whether the video is kept: see [After each burst](recording-modes.md).

## What to record

One form covers everything you record. Pick the kind at the top:

- **Sequence**: frames at the current exposure, stopped by frame count and/or duration. Fill in **Repeat every (s)** to turn it into repeated recordings, for example "100 frames every 30 s" (start to start), with a number of repeats (blank means until you press Stop). Live view and guiding keep running between repeats.
- **+ Prominence**: two lanes alternate, the disc at your current exposure and a longer exposure (a multiple you choose) for the prominences. Nothing is combined or stretched: every lane and cycle is its own short raw SER video in its own folder, inside a `prominence_...` session folder, ready for lucky-imaging stacks that become the frames of a time-lapse. Turn on **Save the disc position with every prominence frame** to get a black disc on the prominence stacks: both lanes are saved raw, the Sun's position is saved with every frame of the prominence lane, and the stacker draws the black disc on the finished stack (it needs the Sun in view; the disc is found in the stack itself, so it does not jump around).
- **HDR lanes**: for eclipses and the Moon. Define 2 to 6 lanes, each with a name, exposure, optional gain, a frame count and, with a filter wheel, a filter (presets for partial phase, diamond ring and totality). They are cycled in order for the number of cycles you give; "Repeat a cycle every" sets a steady time-lapse cadence. Every lane and cycle is its own short raw video in an `hdr_...` session folder, one sub-folder per lane. Stack each video into one frame; the stacks of a lane, in cycle order, make a time-lapse, and the lanes merge into HDR frames.

![Disc lane and prominence lane](../img/real/disc-and-prominence.jpg)

*One cycle of a prominence recording, straight from a RustFlare session in H-alpha (colour added for display): the disc lane (left) and the long-exposure lane with the coronagraph mask (right).*

**Frames** and **or seconds** both stop a plain recording: it ends at whichever comes first. When a recording or a snap ends, the status bar says **Saved** with the file name, its size and **Open in Files**, for five minutes.

The file names and the day folders are in the **Pi's local time** (`seq_201747.ser` was started at 20:17:47 by the Pi's clock, in the folder of that local date, so an evening session stays in one folder; a recording that runs past midnight stays in the folder where it started). There is no `Z` and no offset in the name. Set the Pi's time zone (`sudo timedatectl set-timezone <Region/City>`); with none set the Pi is on UTC and the names are UTC without a `Z`. When the clock goes back an hour in autumn and the same second comes round again, the name gets `-2` (`seq_013000-2.ser`) instead of overwriting. Everything inside the files stays UTC (SER and FITS timestamps, `start_utc`, the log lines). Files made by an older version end in `Z` (`seq_051747Z.ser`, a UTC time in a UTC-dated folder): they are never renamed, and the file manager says under each one what time that was in your device's zone. In a folder with both kinds the file manager lists them by file time, not by name.

### Filters

With a [filter wheel](camera.md#filter-wheel-and-flat-cover) connected, the **What to record** sheet has a **Filter** choice (and each HDR lane has its own, *Lane 1 filter*...). Choose a filter and the wheel is turned to it and read back before the first frame; *No change* leaves the wheel where it is. In a lane recording the wheel turns between lanes only when their filters differ. The turn is not part of the recording: the status line says *turning the filter wheel to Ha*, no frame is kept meanwhile, the burst's seconds start after the wheel has arrived, and the two frames after a turn are thrown away. Guiding and tracking do not judge the picture while the wheel turns. A wheel that does not arrive stops the recording before its first frame, with a message (disconnect it and connect it again, then start again). Without a wheel the choice is greyed and says so; a filter chosen earlier stays visible so you can clear it, and the recording will not start while it is chosen and no wheel is connected. Choose a filter through which the Sun can be measured for the lane with the shortest exposure, since guiding judges that one.

The filter is in the FITS `FILTER` card, in the notes beside each file and in the file name after the time (`seq_100901_Ha.ser`, `lane-corona1/corona1_Ha_c001.ser`); a stack's name carries it too. A sequence that is resumed after a camera drop or a restart turns the wheel back to its filter first.

For both lane kinds your exposure and gain are restored at the end, and the frames right after each exposure change are discarded. The file manager shows these sessions as their own kinds, with a per-lane list and a filter.

**Stills** (below the form; *Snap* is the button): a single frame as PNG, and the prominence pair, a disc PNG, a long-exposure PNG and a composite for a quick look. Judge the exposure first with the [Prominence view](screen.md#prominence-view). For data you will process, use the + Prominence recording instead.

## When will it end, and sending the mount home

With a number of repeats or cycles set (or a single recording), the summary card shows **Ends about HH:MM (in 1 h 12 min)**, from the frame rate and exposures; while it records, the bar shows the same estimate from what has really happened. It is approximate: a recording that runs until you stop it has no end time.

**Send the mount home when the recording finishes** (the first switch under *When the recording finishes by itself*, below the recording rows on the Record tab, off by default, needs the mount connected; it stays on while *Power off the Pi* is armed, because the Pi powers off only after the mount is home): when the recording ends by itself, guiding stops and the mount slews to its home position, which suits an unattended plan. Stopping the recording, pausing it, or an error never moves the mount, and it does nothing for a recording that runs until stopped. Keep the cables and counterweight clear.

## The recording bar

While anything records, the bar under the picture (on every tab, the Record tab included) shows the ring with the stop square, the frames done, the burst, the time to the next burst and when it ends. The ring fills with the share of the whole plan when the number of bursts is known. **Pause** is beside it; Pause and Resume never ask.

- **Stop** (the ring) asks first, on the bar itself: *Stop recording?* with **Keep recording** (the default) and **Stop**. The frames taken so far are saved; the bursts still to come are not taken. If you do nothing it goes back to *Keep recording* after 8 seconds. Stopping flats or a snap does not ask.
- **Pause** stops writing and remembers what was left: the cycles or bursts not yet done. **Resume** carries on with the next burst: the same name and folder, the burst numbers carry on after the burst that was cut off (no `-resumed` in the names), and each burst's note says it was resumed after a pause. **Discard** (it asks too) forgets the rest of the paused recording; what was recorded is kept.
- **Stopping** takes a moment when the RAM buffer still holds frames or stacks are queued: the bar says *Stopping: writing 38 frames* or *Stopping: stacking 2 bursts*, counting down, and goes back to Start when it is done. Nothing is lost, and no new burst starts.

The automatic [meridian flip](aim.md#meridian-flip) pauses a running recording the same way and resumes it by itself after a clean flip: the same name and folder, the burst numbers carried on, and each burst after it says in its note that it was resumed after the flip (`resumed_after`: `flip`, with the gap in seconds). Older recordings (up to 0.21.0) have the `…-after-flip` suffix in their names; they are never renamed.

## A sequence that carries on by itself

A sequence (bursts, lanes, a long recording) that a **camera drop** or a **restart of the app** (an update, a crash, a service restart) cut off starts again by itself. Its plan is kept on the Pi's own disk (not on the capture drive, which may be what dropped) and removed when you press **Stop**, when the sequence ends, when you Pause or when you Cancel.

- When the camera is back (and, if the Sun was being tracked, tracking is back), the bar says *Resuming in 10 s* with **Cancel**, and a chip on the picture says the same. Then the next burst starts: the same name and folder, the numbers carry on (`b045` after `b044`), the total does not shrink. The burst that was cut off stays as the partial it is. Each resumed burst's note says `resumed_after` (`camera_drop` or `restart`) and `gap_s`.
- After a restart it resumes only if the sequence was running (not stopped by you), was last seen running within 15 minutes (More, *Sequences*, can change that), and the camera and the drive are back and above the reserve. Otherwise nothing starts and a notice says why.
- **A Stop by you is never resumed.** At most 6 resumes in an hour: after that it stops and says so (a camera that keeps dropping should be looked at: cable, port, supply, see [Troubleshooting](troubleshooting.md)). A failed start is tried again after a short wait, up to 4 times.
- More, *Sequences*, has the switch *Resume an interrupted sequence by itself* (on by default).
- Nothing here moves the mount. Tracking and guiding come back only as they did before ([after a camera drop](troubleshooting.md), [after a restart](updating.md#tracking-and-guiding-after-an-update-or-a-restart)); if the tracker does not come back, the recording is not started either.

## Format

- **SER** video (default), **PNG** or **FITS** (under **Advanced**, *File format*; the lane recordings offer SER and FITS). PNG and FITS write one file per frame into a folder. FITS headers carry time, exposure, gain and instrument.
- *If the disk cannot keep up* (under **Advanced**, with the format and the send-the-mount-home switch): **Never lose frames** (a fast camera slows to disk speed once the RAM buffer is full) or **Keep camera speed**, which keeps the camera at full speed and counts the dropped frames, shown in the buffer overlay and the notes file; a recording that lost frames also leaves a message in the status bar (*3 frames lost*) until you dismiss it.

The buffer size (default 1 GB) is set in More. The plan line names a burst larger than the buffer, and the status bar says when the drive is too slow for full speed; while recording, the picture's *Buffer* readout shows how full it is, and the status bar warns (*Buffer 85%: the drive is too slow*) only when it is nearly full. File layout and sizes: [Capture formats and storage](../reference/capture-formats.md).

**Will the drive keep up?** Under the frame count the plan line says how big the recording is and, in amber, a burst larger than the buffer. When the drive is too slow for full speed, the status bar says so while the Record tab is open (*Drive too slow: buffer full after 40 s*; the drive's speed is read from its USB link: about 28 MB/s on USB 2, an estimate of 250 MB/s on USB 3). Then the camera slows to the drive's speed (*Never lose frames*) or frames are dropped (*Keep camera speed*). 8-bit, a smaller region or shorter bursts avoid it.

**The drive.** The *Saving to* line shows the drive, its free space and a one-word tag (*USB 3* or *USB 2*, the drive's link speed). The advice itself is in the status bar, short: *USB trouble: the camera dropped 2 times in the last hour* (only when it was seen; tap it for what was seen and what to try), *Drive is FAT32: files split at 4 GB*, *Saving to the SD card: short bursts only*, *Drive not available*. Start's second line turns amber with the same reason.

## One Start button

## Power off the Pi when the recording finishes

The **Power off the Pi when the recording finishes by itself** switch (Record tab, under the rows) is for a night when you go to bed before the recording ends. When a recording with a set number of repeats, cycles, frames or time finishes **by itself**: the mount goes home, the stacking and the writing of the files finish, a **60 second countdown** starts (a chip on the picture says *Power off in N s*, and switching the switch off cancels it) and the Pi powers off.

There is also a separate switch, **Switch the camera's cooler off when the recording finishes by itself** (shown with a cooled camera): the cooler is switched off at once, and the Pi stays on. Pressing Stop leaves the cooler as it is.

- It is armed for **one** recording (and switches itself off after a day): it is not remembered, so a forgotten switch never powers the Pi off a week later.
- It does **not** power off when you press **Stop**, when the recording fails (a camera that drops, a full drive) or when a new recording starts during the countdown; it says so.
- **A cooler that is on is switched off first**, at once, like the Camera tab's switch (the Pi does not wait for the sensor to warm). The mount then goes home.
- The mount goes home first even if *Send the mount home* is off (a Pi that powers off with the mount tracking is not what anyone wants); a parked mount counts as home. If the mount has not reached home in 10 minutes, the Pi stays on.
- The Pi **cannot be switched on again from here**: use its power button (or the plug).
- The switch needs the permission the package installs (a polkit rule for the recorder's account that allows powering off and nothing else: no reboot); without it the switch is greyed with the reason.

There is a single **Start** button, a round red record control with the **Video / Still** switch beside it. While a recording or a sequence runs the circle becomes a stop square inside a ring that fills with the share of the whole sequence done; tap it to stop. It sits under the live picture on every tab, so a recording can be started from where you are, and it always starts the recording set up on this tab. Its second line says what happens to the frames: *Keep video*, *Video + stack*, *Stack only* or *Best frames + stack*. If the mode needs the stacker and the stacker is not running it turns amber and says *Stacker off, saves video*. It is greyed while the mount calibrates. In Video mode the strip also has **Snap**, which saves a single frame (see [The screen](screen.md#the-start-strip-and-the-recording-bar)). Site and optics, which rarely change, are in More; flats and darks are in the Camera tab (*Flats and darks > Manage*); Go to and recording are on their tabs.

## Files (file manager)

**Files** shows the whole drive one folder at a time. The path across the top (**Captures › stacks › 2026-11-22**) takes you back up; on a wide screen a folder tree sits beside the list.

- **Where things are:** each day's recordings are in a folder named for the day, and inside it one folder per target, camera and optical setup (`saturn_ASI533MC-Pro_c11-barlow2x`), so a folder copied to a laptop says what it holds. Darks and flats are in **calibration**, one folder per camera, with the settings in their names. Each recording folder has a `catalog.json` that names the dark and flat for each recording ([formats](../reference/capture-formats.md#catalogjson)); **Export with calibration** (in that folder) copies those darks and flats into it, so the folder is complete when you copy it to a laptop. When a day holds more than one target, camera or setup, chips above the list (*Target*, *Camera*, *Setup*) narrow it to one with a tap. Finished stacks are in **stacks**, grouped by the day of their recording, with a thumbnail, how many frames were kept and whether a dark or flat was applied. Logs and debug files are in **logs**.
- **Recording ↔ stack:** a recording that has been stacked shows **Stacked, show**, which jumps to its stack. A stack says which recording it came from.
- **Download all** on a folder (or **Download this folder** in the bar) gives you everything in it as one file that macOS, Windows and Linux open directly. It is streamed from the Pi, so nothing extra is written to the drive. Folders other than `stacks` are refused while a recording is running.
- **Stack thumbnails:** in a folder of stacks the **Thumbnails** view (the default) shows a grid. Tap one for a larger preview with **Previous**, **Next** (or the arrow keys) and a download button; the preview is stretched for display, the FITS has the data. Tick the corner box to select. **List** shows rows with the details instead. A folder shows 120 items at a time, with a **Show N more** button.
- **Download selection:** with items ticked, **Download N selected items** gives just those as one `.tar`, however many (hundreds are fine). The Pi checks the selection first: if it cannot be downloaded (a recording is running, two items with the same name) the reason appears in the Files window and nothing is saved. When you tick everything in a folder, the whole folder is downloaded.
- **Check** reads a recording's header and samples frames: size, frame count, measured fps, duration and brightness. It flags **Mostly dark** (cap left on, or the Sun out of view) and **Incomplete** (cut off). **Check N recordings** does every recording in the folder. In a folder of stacks **Re-stack** deletes a stack so the stacker makes it again with the current settings (see [Stacking](stacking.md)).
- **Filter** narrows the folder by name; **Sort** by name, newest or largest. In a folder of stacks that have been measured it can also sort by **Quality**, **Brightness** or **Sharpness**, the worst first (the button beside it flips to the best first). With two letters or more typed, **Search all folders** looks for that text in the name of every file and folder on the drive (the newest 200 matches, each with the folder it is in); open one to select or delete in its folder.
- **Stack quality:** a stack is graded against the other stacks of its folder that were made the same way (same exposure and gain), never against a fixed number, because a good stack is darker in a thin haze or at a low Sun. A small number (0 to 100) sits on each row, and a tag says what is wrong when something is: **Dark** or **Dim** (the picture is much darker than its neighbours: cloud, a shadow over the whole burst), **Soft** (blurrier), **Noisy** (grainier), **Patchy** (squares of different brightness, from light that changed unevenly during the burst; marked only). The reason is written under the name ("level 34 % of this folder's median") and is the tag's tooltip. **Select the poor stacks** ticks every dark, dim and soft stack of the folder; the usual **Delete** button then asks, with the size, before anything goes (a noisy stack is only marked: a long exposure is grainy by nature). A folder needs three stacks of the same kind before it can grade any. Stacks made before this existed show **N stacks here are not measured yet** with a **Measure** button: the stacker reads them one at a time when nothing is recording, and the list updates as it goes. How the grade is made: [Stacking](stacking.md#why-a-stack-can-be-dark-and-what-the-grade-means).
- **Hour chips:** a folder with 30 files or more from more than one hour shows a row of hours in your own time (`09:00 · 12`), each with its number of files; tap one to show only that hour, and again to show all. Handy for a day with hundreds of stacks.
- **Times:** file names are in the Pi's local time (`burst_085232` is 08:52:32). Older names end in `Z` (`burst_145232Z` is 14:52:32 UTC) and the line under such a file also gives the time in your device's zone (`08:52:32 AM MST your time · named in UTC: 14:52:32 UTC`) when the file is in a day folder.
- **Delete** works on files and folders (several at once) and asks first, with the number of files and the size. It removes the notes file too. The day folders, `stacks` and `logs` themselves, and the stacker's `manifest.json` and `manifest.jsonl` (two copies of its list, so a dropped drive cannot lose it), cannot be deleted. Deleting a stack does not make the stacker redo it.

## Recording to the Pi's own SD card

More > Storage > *Save to* lists **Internal storage (SD card)** (on a computer that does not boot from an SD card, such as a mini PC, just **Internal storage**) next to your USB drives. It is useful when you need a short event at high speed without a drive, or when the drive misbehaves. It is slower than a good USB drive (roughly 30 to 90 MB/s), so a full-rate recording fills the RAM buffer in seconds and then drops frames or slows the camera; stack-only and best-frames modes need almost no disk. **Keep this much free** (8 GB by default) is never used by a recording: it will not start without it and stops itself before using it. Choosing a USB drive again switches back.

## Safe eject

Use **Eject drive** (More > Storage, beside the drive's name and free space) before pulling a USB drive. It flushes and unmounts the drive; when it is done the section says **Safe to unplug** and keeps saying it until the drive is back. It is refused with a one-line reason while a recording runs or frames are still being written or stacked (stop the recording first). RustFlare closes its own session log first; if something else still has the drive open, the message names the program.
