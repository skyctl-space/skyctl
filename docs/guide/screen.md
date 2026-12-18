# The screen

The **live view** is on top with its overlays. The six **tabs** are at the bottom and the controls of the selected tab sit in between. The tabs follow a session:

1. [Camera](camera.md): open the camera, set exposure and gain, flats and darks (*Flats and darks > Manage*, or the *Darks and flats* row of the Record tab).
2. Focus (see [Focus assist and the focuser](camera.md#focus-assist)): the focus score, the electronic focuser and autofocus.
3. [Aim](aim.md): connect the mount, Go to Sun, meridian flip.
4. [Track](track.md): follow the Sun and correct drift.
5. [Record](record.md): single frames, sequences, bursts, files.
6. [More](more.md): the *What is set* card, optical setup, stacking, plate solving, eclipse and sequences.

The box-level items (site and clock, storage, power, language, advanced settings, help and records) are in [Settings](settings.md), behind the gear in the header.

A mark on a tab shows whether that step is ready (a check), needs attention (a warning) or has a problem; a recording shows on the Record tab. See [Under the picture](#under-the-picture).

The page itself never scrolls: the header, the picture and the tab bar stay where they are, and only the controls of the selected tab scroll. Nothing moves when a message appears.

!!! note "Screenshots"
    The pictures on the manual pages (`docs/img/manual/`) were taken on 2026-11-21 and are out of date: the old Tools sheet (now the rail), the notes chip, the Start strip, the optical setup dropdown, the colour histogram and the cooler section are newer than they are. The text is current.

## Overlays

Overlays (widgets) float on the **stage**, the area beside the rail, with the controls shown or hidden, so they are never over the rail, the status line or the buttons of *Hide controls*. A widget keeps the place you gave it; only when a chip or another widget is there does it move to the nearest free place, and it goes back when the place is free. The cards opened from the rail (Slew, Solve, Go to, Focus, Rotator, Filter wheel, Flat cover, Display, Widgets) float over the **whole page**. Each card has a narrow strip at its **left edge** with its name written upright and a **Close** (✕) button at the top, so the controls get the card's full height. The strip is the handle: drag it with a mouse or a finger, or focus it (Tab) and move the card with the arrow keys (Shift for bigger steps). A **double tap** on the handle puts the card back where it opens. Escape or ✕ closes it. A card can go anywhere on the screen except over the header, the tab bar and the status line, so you can always change tab or read the status; it never goes off the screen, and the page never scrolls. On a small phone a card is as tall as the room between the header and the tab bar and scrolls inside itself when it needs more; it opens below the *Start* button when the picture is too short, and you can drag it over the picture instead. Each card remembers where you put it (in this browser) and keeps it after a reload and when you turn the phone. While a card is open the *Set up* chip steps aside. Tap a widget to shrink it to one line. The **Widgets** icon in the rail switches each widget on or off; its **Overlay opacity** slider sets the transparency of every widget and card at once.

- **Status**: camera fps, screen fps (the preview rate your phone receives), disk MB/s while recording, exposure, gain, sensor temperature, mount state, and whether a flat or dark is applied (the dark reads *applied* in green, *differs* in amber when a setting differs; on a camera without a cooler, a sensor that has warmed since the dark was taken still reads *applied · 4 °C warmer than the dark*, in green, see [Camera](camera.md)).
- **Recording** and **RAM buffer and storage**: appear while recording.
- **Guiding error**: the average error and a one-minute graph while guiding.
- **Histogram**.
- **Still exposure progress**: how far into the picture being exposed, in Still mode.
- **Prominence mask size**: with the Prominence view on, a slider for the size of the black disc (90 to 120 % of the Sun's radius). It starts over the middle of the picture, which the mask blacks out anyway; drag it elsewhere if you like. The same size is used for a prominence lane that records with the coronagraph.
- **Focus score**: with Focus assist on, the score, the best so far and a short history. On a phone it starts as one line; tap it for the graph.
- **Mount position**: where the mount says it points (right ascension and declination, with altitude and azimuth once the site is saved) and how long until it crosses the meridian, which is when the flip comes. It is on every tab and with the controls hidden, starts as a one-line countdown on a phone (tap it for the rest) and turns to the warning colour when the meridian is under 10 minutes away, or passed with no automatic flip armed.
- **Meridian flip**: appears when the automatic flip is on and the Sun is within 15 minutes of the meridian, and while it flips. It says what is going on and whether a recording is paused.

**Overlays** (rail) hides every drawn overlay (crosshair, rings, Sun marks) so you see the bare image. In display settings the Sun edge circle and the centre dot with its arrow are separate switches.

**Display** (rail) opens the Display card on the picture: auto-stretch, brightness, contrast, gamma, colour tint and bullseye. These change only what you see, never what is recorded.

## Prominence view

**Prominence** (rail) (the Prominence view) blacks out the Sun's disc (display only). Raise exposure or gain and watch the faint structure at the limb appear, so you can judge the exposure you want for prominences. It does not stretch the image, so what you see is the real brightness. Turn on **Stretch** if you want it brightened: it is in the Tools sheet and has a switch in the Display card, and both show the same setting for everyone watching. [Record > + Prominence](record.md#what-to-record) then captures the disc and a longer exposure together.

## Hide controls

![Hide controls](../img/manual/hide-controls.png)

**Hide controls** (top right of the header) hides the header, the panel, the tabs and the Start strip so only the live view and its tools remain. The status bar stays at the bottom (a lost Sun or a message you have not dismissed must not be hidden), and while a recording runs a red **Recording · Stop** button stays too (it asks *Stop recording?* first, like the bar, and goes back to *Keep recording* after 8 seconds). **Show controls** brings everything back. Rotate the phone to landscape for the largest picture, and pinch to zoom.

## The status bar

One line at the bottom of the screen, always there, so a message appearing never moves the controls. It is where warnings and advice live: no tab carries a paragraph of them. It shows the worst message first (camera error, lost target, drive not available, frames lost, a recording stopped early; then a warning such as *USB trouble: the camera dropped 2 times in the last hour*, *Stacker off: bursts saved as video*, *Camera on USB 2: frame rate limited*, *Buffer 85%: the drive is too slow*; then good-to-know notes such as *Drive is FAT32: files split at 4 GB*, *Saving to the SD card: short bursts only* (or *Saving to the internal storage: a reserve stays free* on a computer with an SSD or a disk instead of an SD card) (these two while the Record tab is open) and *Saved seq_051747Z.ser, 1.9 GB*), or what the meridian flip is doing. The colour says how serious it is (red: data may be lost, amber: do something, blue-green: good to know). Tap the bar to read all of it: each message with its longer explanation and its own action (*How*, *Open in Files*); a chevron at its right edge turns over while it is open, and a small count shows when it holds more than one message. Every message can be dismissed with *Dismiss* (beside the bar, and in the opened bar), also after a reload; a dismissed message stays away until its condition changes (another drive, a worse buffer) or ends and happens again. When there is nothing to say it reads *Ready*. At its right edge it shows the software version (for example `v0.8.2`; a build made on a computer adds `local` and the commit it was built from). See [Troubleshooting](troubleshooting.md). A dark or flat that fitted and no longer does (a changed gain, exposure or region) gives *The dark no longer fits: gain* with a **Change** button that opens the [Darks and flats](record.md#darks-and-flats) sheet; a step that was only to do never gives a message.

**When the connection to SkyCtl is lost** (a tunnel, a Wi-Fi drop, a restart), the picture, the panel and the tabs are dimmed and the bar says *Connection lost: what you see is N s old*: nothing you press is sent while it is dimmed. The page reconnects by itself. When it is back, the bar says *While you were away: N things happened* and, opened, sums them up in a few sentences, one per kind of event, serious ones first (for example *Guiding lost the target and stopped 2 times (first at 10:17, last at 10:52)*, *A recording failed*, a warning the box raised in its own words, *3 stacks finished*), up to eight, then *and N more*. Routine events (frame gaps, memory, the mount's tracking switching) are not listed. *Dismiss* clears it. If SkyCtl itself was restarted meanwhile, the bar says so and lists what it has recorded since.

The connection is built so that SkyCtl never depends on the page being there. The Pi stops a pad move by itself if the page stops answering, it sends a small signal down the connection every few seconds so that a tunnel does not cut it for being quiet, and every button press carries a one-time key: when the answer to a press is lost on a bad link, the page sends the press again and the Pi, which already did it, answers without doing it a second time (a lost *Go to* is never sent twice). A request that gets no answer for 20 seconds is given up and the bar says so.

## Header: guides, Files, theme, Settings and Hide controls

The header has the mark and name, whether the page is online, the camera's name, and then, from left to right: the **?** (guides), **Files**, the theme button, the **gear** (Settings) and **Hide controls**.

**Files** opens the [file manager](record.md#files-file-manager) from any tab. The theme button cycles through three themes: the **daylight theme** (light, high contrast, for bright sun on a phone screen), the **night theme** (dark, the default) and the **red theme**, which draws everything in pure red on black (no green or blue light at all: even the greys are red), with filled buttons drawn as outlines and only the Stop button filled, to keep your eyes dark-adapted at the eyepiece; in the red theme a warning or an error is told from a normal message by its words, its icon and the style of its line, not by colour. The button shows the theme it will switch to and its name says so. The live picture is the camera's image in all three: its own look is set in the Display card (which has a red colour map of its own), and the red theme does not change what the picture shows. The **gear** opens [Settings](settings.md): the box-level items (site and clock, storage, language, power, advanced settings, help and records). It is an icon at every width; its name for a screen reader is *Settings*. **Hide controls** shows the image only. On a narrow portrait phone (a small phone, or an enlarged display setting) the left rail is narrower (400 px wide or less), the Start button reads *Start · 100 frames* (440 px or less; it wraps rather than being cut at 320 px), at 480 px or less the **?**, **Files**, theme, gear and **Hide controls** buttons are 40 px icons without words, and at 340 px or less the wordmark's text goes as well, so the five buttons always fit.

Hide controls hides the header, so the gear is hidden with it; Settings still opens from a message in the status bar (a drive notice) and then closes back to the full-screen picture.

## The Start strip and the recording bar

On every tab, below the picture, while the camera is open and nothing is recording, **Start** starts the recording exactly as set up on the [Record tab](record.md) (sequence, prominence or HDR lanes; the button says which, and how many frames) and **Snap** saves a single frame. While recording, the same place shows the [recording bar](record.md#the-recording-bar) on every tab, the Record tab included: the ring is Stop (it asks *Stop recording?* first), Pause is beside it.

## Under the picture

- **Start** is always there with one line saying what it keeps (*Keep video*, *Video + stack*, *Stack only*, *Best frames + stack*, or *Stacker off, saves video*). It is greyed with its reason while the mount calibrates.
- Warnings that matter stay as their own chips (clipping, No Sun found, Mount parked, Calibrating). Other things worth knowing (a planet not found yet, a mount clock that differs) are folded into one chip that leads with the key words (*Clock off 3 min*, or *2 notes: clock, sun*) and is drawn as a warning when any of its notes is one. The chips sit on the picture, top left, so they never change the picture's size when they come and go.
- **The rail** (left of the picture, on every tab) has an icon for every picture tool: *Zoom in*, *Zoom out*, *Stretch*, *Prominence*, *Overlays*, *Region...* ([choose the part of the sensor to read out](camera.md#choosing-a-region)), *Display* and *Widgets*, and for the panels *Slew*, *Solve*, *Go to* and *Focus*, and *Rotator*, *Filters* and *Cover*, which are there only while a rotator, a filter wheel or a flat cover is connected ([Camera tab](camera.md#filter-wheel-and-flat-cover)). An icon that does not apply is greyed and says why when touched. See [The rail beside the picture](camera.md#the-rail-beside-the-picture). On a phone held upright there is room for only a few icons, so the rarely used ones (*Prominence*, *Overlays*, *Region*, *Display*, *Widgets*, *Solve*, and the devices that are connected: *Rotator*, *Filters*, *Cover*) sit under one **Tools** button at the end of the rail: it opens a small grid of them over the picture, and a tap on one opens its card and closes the grid. *Slew*, *Go to*, *Focus*, the zoom buttons and *Stretch* stay on the rail. A tablet or a phone on its side shows them all.
- **Every chip can be discarded** with the × beside it (a dark disc with a light ring, so it shows on any picture, with a 44 px tap target). A discarded chip stays away (also after a reload of the page, until the browser tab is closed) until its condition has ended and happens again; the notes chip also returns when a different note arrives. The status line, the tab marks and the screen reader still carry the warning.
- The mark on each tab says whether its job is done and, in its tooltip and for screen readers, why: Camera (open, no clipping), Aim (mount connected, tracking, clock matches; a warning for a parked mount, a lost link, a differing clock or tracking off), Track (a check while locked; a warning for off target, settling for more than a minute or a failed calibration; a problem when the target is lost).

## The sky sheet

**Search the sky** (the quiet row under Go to on the Aim tab and on the Go to card) opens the sky as a full-screen sheet over the app: the web address becomes `#sky`. It has three parts that never change height: the head (**Camera** to go back, the search box, the **?** guides), the body (search results or the object card) and the app's own status bar, which stays visible under it. While the mount moves for a Go to, a 64 px strip at the foot of the sheet shows where it is going, how far is left and a big red **STOP**; when it stops or arrives the strip offers **Show the camera**. While a recording runs its red bar with Stop is pinned at the top of the sheet. The page under the sheet does not scroll or resize and the live picture keeps running. See [The sky](sky.md).

## Guides and the glossary

The **?** in the header opens the guides: short tours that dim the screen and light up the control being explained, in order of complexity (start with *Capture a video*; the others build on it). The first time the app opens it asks what you want to do and starts the matching ones. A word with a small **i** after it opens a one-sentence meaning. The same text is in the manual: [walkthrough](walkthrough.md) and [glossary](glossary.md), both generated from the app's content so they stay in step.

The panel that explains each step opens on the side of the lit control that has room, so it does not cover it. You can drag it by the bar at its top (with the keyboard: focus that bar and use the arrow keys; a double tap puts it back), and it keeps the place you gave it for the rest of the guide. The **✕** at its top right closes the guide, like **Skip** and Escape; you can start it again from the **?**.

The bar at the very bottom (messages and the version) keeps its text centred in the part of it you can see: the area under it that the iPad and iPhone keep for the home indicator is only half reserved, and the tabs above it no longer reserve it a second time.
