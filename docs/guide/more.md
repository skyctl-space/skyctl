# More tab

![More tab](../img/manual/more.png)

!!! note "Screenshot"
    The picture is from 2026-11-21. The tab now starts with a *Ready to record?* card, then has these sections, each a line that opens, under four headings. *Before you start (set once)*: Optical setup, Site and clock, Storage, Stacking, Plate solving. *This session*: Eclipse and Sequences. *Computer*: Power and computer (only where there is something to show) and Advanced. *Help and records*: Guides and glossary, and Logs and folder names. The picture's display settings are no longer here: they are the Display card on the picture. The text below is current.

Settings you change rarely. The section you opened last stays open. Switches and choices apply as soon as you touch them; fields with numbers (the site, the RAM buffer, plate solving) have a **Save** button and say *Saved* when it worked. The phone's Auto-Lock hint is one line in the Ready card until you tap *Got it*, and stays in Guides and glossary.

## Ready to record?

The tab starts with a card of one line per thing that is set once: *Optical setup*, *Site and clock*, *Storage* and *Calibration*, each with its state in words (the setup in use, whether the clock is synchronised, free space on the drive, whether the library's dark and flat match the camera). A dot says whether it is fine or worth a look; tap a line to open its section. Warnings such as a FAT32 drive, a USB connection that may drop, no flat or a clock that is not synchronised show here and not only inside the section. The section lines below it read the same way: the state first (*212 GB free*, *log off*).

## Site

Type your latitude and longitude in degrees, east positive (a site west of Greenwich has a negative longitude), and save. It stays on the Pi and is used by **Go to Sun**. The section also shows whether the Pi's clock is synchronised to a time server, which Go to Sun needs.

*Use this device's location* works only on a secure page (browsers share a location only with HTTPS), and RustFlare serves plain `http://`, so the button is not offered: type the latitude and longitude, and a line says so (see [Phone setup](phone-setup.md)). A remote link (Tailscale or Cloudflare, planned) will serve a secure page.

## Optical setup

Choose the optical setup (below), or make one with the telescope's native focal length and, if you use one, the Barlow or reducer factor. RustFlare shows the effective focal length, the image scale and how large the Sun should be in pixels, and tells you when the measured Sun disagrees.

### Power and computer

Shown only where the machine has something to show: a **Raspberry Pi** (its supply), a **computer with a battery**, or one that **can sleep**. A Pi without anything of those, a server or a virtual machine has no such section.

- **A Raspberry Pi's supply.** The input voltage (a Pi 5 reports it; the official supply gives about 5.1 to 5.25 V) and whether the Pi is **under-voltage now** or has been since it booted. A Pi 5 also says its **USB current limit**: *default* (600 mA for all ports together, until the Pi knows the supply gives 5 A) or *lifted* (`usb_max_current_enable=1`, 1.6 A); lifting it is only safe with a verified 5 V / 5 A supply, see [Troubleshooting](troubleshooting.md#raspberry-pi-5-the-usb-current-limit). An under-voltage is said once per episode (a notice and a chip on the picture, *Under-voltage 4.50 V*), counted, and written to the event log and to every recording's note, so a damaged recording can be explained. The usual causes are a weak supply or cable, and a camera and a drive drawing from the same supply (a powered USB hub helps). By default it only warns; you can ask for a recording to be **stopped and saved after 10 or 60 seconds** of continuous under-voltage, though that does not make a weak supply safer.
- **A battery** (a laptop, some UPS boards). The percentage, whether it is charging, and the time left. It is warned about at 15% and 10% while discharging. **Stop and save a recording when the battery is nearly empty** (on by default where there is a battery): at 5, 10 or 15% **while it is discharging** (never on the mains, and not on a single noisy reading: three in a row), the recording is stopped and flushed to the drive so the file is not lost. *Then power the computer off* (off by default) does so 20 seconds later and is cancelled if the power comes back. A camera's own voltage is not shown: no camera driver reports one.
- **Keep the computer awake** (only on a machine that can sleep or has a lid): *While recording or tracking* (the default: held only while a recording, tracking or guiding is busy, so it costs nothing the rest of the time), *Always while running*, or *Never*. It stops the computer sleeping, or closing the lid putting it to sleep, in the middle of a recording. It does not stop the power button, a battery that runs flat, or a desktop that darkens its own screen. A chip, *Kept awake*, shows while it is held. A Pi cannot sleep, so it does not show the choice.

### Sampling report

Under **Optical setup**, the **Sampling report** says whether your camera and telescope are **under-sampled, about right or over-sampled** for what you are imaging and the seeing you have tonight, and what would change it. It is written to be encouraging, not strict: the *about right* band is wide, over-sampling is described as a cost and not a fault, and nothing in it changes anything for you.

- **Choose the seeing**: *good* (about 1 arcsecond), *average* (about 2) or *poor* (about 3.5). The report remembers it. Short exposures that are stacked beat the long-exposure figure, so every profile but *Other* counts the seeing at 0.6 of it.
- **What it works out**: the image scale (arcseconds per pixel) and the focal ratio, the smallest detail you can hope for (the larger of what the telescope's own diffraction allows and what the air allows), and how many **pixels fall across that detail**: under 1.6 is *under-sampled*, 1.6 to 5 *about right*, 5 to 8 *a little over-sampled*, above 8 *well over-sampled*. Two to three is what the detail needs.
- **The field of view and the target**: whether the Sun, the Moon or the planet fits the frame. At the focal length of a Schmidt-Cassegrain the Sun does not (the report says so, and what would help: a reducer, or a mosaic).
- **Options that would change it** (only when they would): a Barlow or reducer of a common factor, binning in the camera, or a camera from the catalogue with another pixel size, each with the new scale, focal ratio and what it does to the verdict. Nothing is suggested when the setup is already about right.
- **The telescope's own limit** needs the **aperture** (put it in the saved optical setup); without it the report runs on the seeing alone and says so. For planets it also shows the rule of thumb (a focal ratio of about 3 to 5 times the pixel size in micrometres) as a second opinion.

It needs the focal length and a pixel size (the camera's, or one you enter). The same numbers are at `GET /api/optics/sampling?seeing=average`. The thresholds are rules of thumb: the air usually decides.

### Optical setup (your telescopes)

If you use more than one telescope, or one telescope with several reducers and Barlows, save each as a **named optical setup** (for example *Lunt LS50 + Barlow* for the Sun in H-alpha, *C11 + reducer* for the Moon and planets). A setup holds the focal length, the Barlow or reducer factor, the pixel size, the binning, an optional aperture (it shows the f-ratio) and notes, **the profile it is used for**, and the master flat and dark that were in use when it was saved. Nothing is created for you: an install that never saves a setup behaves as before.

The page has three things and nothing else:

- **Optical setup**, a dropdown of your saved setups. Choosing one **applies it at once**: the optics and the profile change together (so the expected size and the tracker follow), and its flat and dark are selected again. One line says what you now have, for example *“Lunt + Barlow” applied: 800 mm · 0.97″/px · Sun, H-alpha*. A flat or dark that is gone is reported there and everything else is still applied. Applying never moves the mount and never starts a recording or tracking. While a recording runs the dropdown is greyed with the reason under it, because the optics and the profile are written into the files being recorded.
- **Manage...**, which opens the *Optical setups* dialog (below).
- A read-only line of what is in use: *800 mm (400 × 2) · f/16 · 0.97″/px · expected Sun radius 540 px · Sun, H-alpha*.

When the optics in use match no saved setup the dropdown shows **Custom (not saved)** first. If you change the optics or the profile after applying a setup, the dropdown shows *name (modified)* with a small **Revert** link that goes back to the saved values. Nothing is overwritten by itself.

**The Optical setups dialog** (a full-screen sheet on a phone, a centred panel on a computer; Escape or the close button leaves it and puts you back on Manage...; in the New or Edit form, Escape does nothing while you have typed something, and says so, so that a slip of the key does not lose it: use Save, or Cancel to drop the changes) lists the saved setups with their values and profile and marks the one in use. Each row has:

- **Edit**, which opens the one form below.
- **Duplicate**, which adds a copy named *name copy*; Edit renames it.
- **Delete**, which asks in the row (*Delete “name”? Its values, profile, flat and dark names are forgotten.* Cancel, then Delete). The values in use stay as they are.

**New setup...** opens the same form, filled from the optics in use, so *Custom (not saved)* can be kept under a name in one step. The form has the name (1 to 40 characters, unique, no slash), focal length, Barlow or reducer factor, pixel size override (blank: the camera's), binning, aperture (the f-ratio shows as you type), the profile for this setup (*Keep the current profile* leaves the profile alone), notes, and shows the image scale and expected radius it gives. It also shows the flat and dark that are stored with it; *Include the current flat and dark* is on by default. Problems are written under the field. **Save** keeps it (renaming it in place when you changed the name; if it is the setup in use, the new values are applied too), **Save and use** (new setups) keeps it and applies it. If you just want values in use without keeping them, make a setup called *Custom*.

Nothing is created for you: an install that never saves a setup behaves as before. The setup in use is shown as *In use: name* on the Camera tab (tap it to open the dialog) and under the profile picker. A greyed control always has its reason written under it.

## Storage

The drive is remembered by its **filesystem UUID**, not by the name it was mounted under. Desktop auto-mounting names a drive after its label and appends a number when a stale mount point is left (`ASTRODRIVE`, then `ASTRODRIVE1`); RustFlare finds the drive again wherever it is mounted, and settings saved by older versions follow a renamed mount by themselves when exactly one mount fits.

Pick the drive for captures under **Save to** (a USB stick appears automatically) and press *Use*; the choice is remembered. It shows how much is *Used*, the free space and the recording time left at the current frame rate. **Internal storage (SD card)** is in the same list, with a **Keep this much free (GB)** reserve (see [Record](record.md#recording-to-the-pis-own-sd-card)). A computer with another partition of its own disk (a small system partition and a big `/home`, for example) lists it too as **Internal disk /home**: the entry points at a `rustflare` folder in the home of the account the recorder runs as when that home is on the partition, so it works without a command; where the folder cannot be made (a place that belongs to root) the entry is greyed and shows the one command that makes it. Any other folder of the computer can be typed under **Or a folder on this computer** (for example `/home/rustflare`); the line under the bar says how much the folder holds now, counted at most once a minute. A folder on the system's own filesystem keeps the same reserve as the internal storage. The switch *Write recordings directly to the drive* uses direct writes (`O_DIRECT`) instead of the page cache; it is for comparing speeds and is refused if the drive does not allow it.

- A removed drive is never silently replaced by the SD card: recording refuses to start until it is back.
- FAT32 sticks work, but a file cannot exceed 4 GB, so long recordings continue in `_part2`, `_part3` files.
- Use a USB 3 (blue) port for the stick and a different blue port for a USB 3 camera, so they do not share a controller.
- **Eject drive** (beside the drive's name) flushes and unmounts the stick (and powers it off) before you pull it.

## Sequences

The switch *Resume an interrupted sequence by itself* (on by default) lets a sequence that a camera drop or a restart of the app cut off start again by itself, and *Resume only within (minutes)* (default 15) says how long after it was last seen running it may. It never moves the mount. See [Record](record.md#a-sequence-that-carries-on-by-itself).

## Display

The display settings are not in More any more: **Display** on the picture's rail opens a card on the picture (so the picture stays in view while you adjust it) with stretch, brightness, contrast, gamma, tint, bullseye, the overlays and the preview rate. See [The screen](screen.md#overlays).

## Stacking

The settings of the separate stacker program (on or off, when it runs, how many frames it keeps, the black disc on prominence stacks) and how many stacks there are. A **Calibration** card says which dark and flat the library gives for the camera now, and what the last stack used and why (its manifest notes). A collapsed **Fixed dark or flat** (summary *off · the library decides*, or *on* when something is set, with a Clear button) is only a fallback for recordings with no exact match; the recorder's own choice wins over it. The stacks themselves are looked at and downloaded in **Files**. See [Stacking](stacking.md).

## Plate solving

The longest focal length you will solve at and the storage you can spare for the star index files, what that comes to, and a **background download** that continues where it stopped, pauses during a recording and picks up after a restart. How plate solving works and how to use the button on the picture: [Plate solving](plate-solving.md).

## Advanced

Defaults that rarely need a change, in one row; its line reads the state (*RAM buffer 1024 MB · reconnects at startup*). A change applies when you press its button or leave the field.

### RAM buffer

The size of the RAM buffer that recordings pass through (default 1 GB, at most 70 % of the free memory), how many frames it holds at the current frame size, and whether the stacker is connected. It cannot be changed while a recording runs.

### Startup

*Reconnect camera and mount at startup* (on by default): the service reopens the last camera and mount after a restart. Mount tracking is never switched on automatically.

Guiding settings (how strongly the guider corrects) are on the [Track](track.md) tab, under *Guiding settings*.

## Eclipse

More, Eclipse holds how the app handles an eclipse of the Sun and the trace to keep for afterwards.

- **Next eclipse at your site, and a checklist.** With the site set (More, Site) the top of this section says when the next eclipse of the Sun that is above your horizon is, what kind (partial, total or annular), how much of the Sun it covers, how long totality lasts and the Sun's height, with the contact times in your device's own time and in UTC. They are good to about a minute (checked against NASA's published times for 2024), not to the second: use a published table for your exact spot for those. Below it is a checklist: what the app checks itself (the site, the mount's clock, a Sun profile, the optical setup, the camera, Hold position, the eclipse mode and the debug trace) and what only you can tick (the solar filter, the exposure and gain plan for the partial phase and totality, free space, power). The ticks are kept on the Pi; *Clear my ticks* starts again for the next eclipse.
- **Rehearse an eclipse.** With the *Simulated solar camera* open (Camera tab), *Rehearse an eclipse* plays a simulated Moon across the simulated Sun (total, annular with a ring left, or partial) through the real tracker, guider and Moon model, so you can practise before the day: the chip, the checklist and the debug trace all work as on the day. Choose a total eclipse (with 1 to 6 minutes of totality) or a partial one (covering 10 to 90% at the middle), and a speed from 1× to 60×. The simulated Moon moves at one pace from first to last contact, as the real one does, so a long totality has long partial phases around it (4 minutes of totality sits in about 84 minutes of eclipse): the speed shortens the whole of it. There are 20 s before first contact and 40 s after the Moon has gone, in real time, for the tracker to settle and the end to be seen. *Stop the rehearsal* ends it at once. A partial rehearsal is the one that matters most: a shallow bite is the hardest to see.
- **Eclipse mode.** *Auto* fits the Moon across the Sun whenever the Sun is in view and draws it once three fits in a row agree (so one bad frame, a cloud edge or a shadow never starts an eclipse). *Off* never fits or draws it and shows no eclipse chip: the safe choice on an ordinary day. *Force* draws from the first fit and also works with the Other and Moon profiles (never the planets): for a filter, a partial Moon or a test.
- **The chip on the picture** says what the app believes and on what grounds: *Eclipse possible (about N%)* when the ephemeris says one can be going on, *Eclipse N% covered* when the Moon is measured across the Sun, *Eclipse: Moon carried on M:SS* when it has not been measured for a while (totality) and its place is carried on at its speed. Press it for the grounds: the ephemeris' separation and cover, the measured cover, and a warning when the two disagree (the picture shows a Moon and the ephemeris says there is no eclipse: is the clock and the site right? The Moon is drawn anyway).
- **The ephemeris needs the site** (More, Site) and the Pi's clock to be right. It is good to about a minute in time and 0.01 degree in position: a gate and a depth, not a measurement of the edge.
- **Collect a debug trace (recommended, on by default).** When an eclipse becomes possible the app starts a session log by itself (a line a second: what the tracker, the guider, the Moon model, the ephemeris and the darkness rule saw and believed, and a small picture every 5 s) and keeps key frames at full resolution, each with a note, at first contact, when the Moon is carried on, when it is measured again and every 90 s (at most 24). It stops 5 minutes after the eclipse. A session log you started yourself is never stopped by it. **After an eclipse, keep the trace and send it if anything looked wrong**: it is the only record of what the software saw. It is in the `logs` folder of the day on the capture drive (Files, the drive, `logs`, then download the day as a zip); [debugging](../reference/debugging.md#an-eclipse-post-mortem) says what is in it.

## Logs and folder names

One row for the two things that are about records of a session: the session log and the folder names.

### Session log

An opt-in log of what the tracker and guider saw, plus small frames. Useful when reporting a problem. It writes into a `logs` folder on the capture drive and stops at 200 MB. Every guide pulse in it says whether frames were being recorded at that moment (`capturing`) and in which burst. Nothing identifying is logged.

## Language

The language of the page: **Automatic** (the language of the browser on this device, English when it is not one we have), **English**, **Español** or **Français**. The choice is kept in the browser of this device, not on the Pi, so a phone and a laptop on the same Pi can use different languages. A small **EN / ES / FR** control in the header, on every screen, changes it as well. The page changes at once.

Words about the sky and the camera (*stack*, *flat*, *dark*, *gain*, *seeing*...) stay in English in every language, in italics where the language has no word of its own of the same kind. A text that has not been translated yet shows in English. The Spanish translation is an automatic translation (see [#452](https://github.com/ddompe/rustflare/issues/452)) and so is the French one, made on 2026-12-14 (see [#453](https://github.com/ddompe/rustflare/issues/453)); this manual is still in English. The Pi's logs, the files' notes, the session log and the API stay in English in every language. How the translations are made, and how to help: [Translating the interface](../project/translating.md).

## Version

There is no Updates section: RustFlare does not update itself. The installed version is shown at the right of the status bar at the bottom of every screen. See [Updating](updating.md).

## About

The last line under *Help and records*, **About**, shows the version and the **acknowledgements**. Today there are two: *ToupTek SDK (libtoupcam), version 60.33015.20261024, (c) ToupTek, used to drive ToupTek and compatible cameras.* ToupTek's library ships in the package; ToupTek asked for this acknowledgement and for the version, and the version shown is the one of the library actually loaded (the packaged one before it is loaded). The licences and notices of the libraries in the package are in `/usr/share/doc/rustflare/` on the computer. The second is *QHY SDK (libqhyccd), version 26.07.28, (c) QHYCCD, used to drive QHY cameras (not yet tried on a real QHY camera).* QHY's SDK has no licence text; its library and firmware ship in the package anyway ([Hardware](../reference/hardware.md#qhy-cameras)), and the same line names the version of the library actually loaded.


### Folder names

More > **Logs and folder names** lists the short tags that go into folder and file names, one per camera and one per optical setup: a recording of Saturn with the ASI533MC Pro on the setup "C11 + Barlow 2x" goes to `saturn_ASI533MC-Pro_C11-Barlow-2x`. The app makes a tag the first time it sees a name (the camera's name without the maker, the setup's name as a short slug) and keeps it. Type another and press Save or Enter: letters, digits and dashes, up to 24, and not one that another camera or setup uses. A rename applies to new folders and files only; the ones already on the drive keep their names.
