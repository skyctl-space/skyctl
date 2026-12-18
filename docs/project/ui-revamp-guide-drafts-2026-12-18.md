# Guide drafts for the revamped UI (after the revamp)

Not yet true of the app: these texts describe screens that are not built. Each UI pull request moves its part into `docs/guide/` when the screen exists.

Drafts to put into `docs/guide/` in the PR that builds each part (see the build order in the audit (see ui-revamp-decisions-2026-12-18.md)). They describe the mockups **as corrected by the audit**: after a clean flip the offset and the calibration are already done, the strip has one height, and the vitals are a fixed strip. Text in [brackets] waits for an owner's decision (the number is in audit.md's list). Remove it once decided. English only; the tour and glossary texts are translated through the catalogs, these pages are not.

The names used: **Start guiding**, **Stop guiding**, **Learn now**, **Forget**, **End** (accessible name *End recording*), **Stop** (the recording) and **STOP** (the mount).

---

## 1. The vitals strip

*Goes in: `screen.md`, a new section after "Under the picture". It replaces the Status, Recording, RAM buffer and Mount position items of "Overlays".*

Five cells lie along the bottom edge of the picture, on every tab. Each one shows a mark, a word and a number. They take no room from the picture or from the controls.

| Cell | Says | Not well when | A tap opens |
| --- | --- | --- | --- |
| **Guide** | the guiding error, averaged, in pixels; *off*, *drift*, *paused* | the error grows, the target is lost | Track |
| **Buffer** | how full the RAM buffer is while recording; *idle* otherwise | above about 80 % | Record |
| **Drops** | frames dropped in this recording | any | Record |
| **Free** | free space on the capture drive | less than a few bursts | Record |
| **Flip** | minutes to the meridian flip; the step while it flips | under 10 minutes with no flip armed | Aim |

**All well** is a check mark in every cell. A cell that needs you changes its mark (a triangle, or a diamond for a problem), its border and its word, so you can read it in the red theme and in sunlight without telling colours apart.

A cell that does not apply stays in place with a dash: Guide with no mount, Flip with no site, with an alt-az mount or with the flip off. Tap it to read why.

[decision 3: on a wide screen too.]

---

## 2. During a recording

*Goes in: `record.md`, replacing "The recording bar"; and `screen.md` "The Start strip and the recording bar".*

**The bar under the picture** is the same height in every state, so the controls below never move:

- **Recording**: the ring (Stop), the frames of this burst, the burst out of how many, the next burst and the end time. **Pause** is beside it.
- **Stop recording?**: **Keep recording** (the default; the bar goes back to it after 8 seconds) or **Stop**. Everything recorded so far is saved. The bursts still to come are not taken. A stop does not send the mount home or power the Pi off.
- **Paused · by you**: **Resume** carries on with the next burst, with the same name and folder. **End** finishes the recording at once and asks nothing, because nothing is lost.
- **Paused · meridian flip**: it starts again by itself after a clean flip. **End** is there if you want to finish instead.
- **Saving**: frames still on their way to the drive, or a stack being made from memory. Do not unplug the drive until the bar is back to Start.

The Record tab's mark turns into a dot while recording and two bars while paused.

**The Record tab while recording** starts with *This recording*: how fast the drive writes compared with what the camera makes, the RAM buffer, the frames dropped and in which burst, the free space and how many more bursts it holds, and the file being written. The two switches for when it finishes by itself (**Send the mount home**, **Power off the Pi**, and on a cooled camera **Switch the cooler off**) are under it. You can still change them. **Files** follows.

The plan comes next, under *Plan for the next recording*. [decision 21: "It is locked until the recording ends." or "Changes apply to the next recording."]

**When something is wrong** the vitals show it first: Buffer and Drops turn, and the status bar says what to do (*12 frames dropped: slow drive*, with **Change**).

---

## 3. The pointing offset

*Goes in: `aim.md`, replacing "The mount's pointing offset". Glossary `pointing-offset` gets the button's name.*

A mount's own coordinates are not the sky's. Polar alignment shifts them, and a meridian flip shifts them the other way. The pointing offset is that difference, kept **for each side of the pier**. Go to and the flip add it, so the object lands in the picture.

**It is on the Aim tab, under Go to.** The block shows which side it is for, how old it is and the two numbers.

- **It learns by itself.** Once the Sun (or the Moon or a planet) has been steady near the middle of the picture for a few seconds, it is learned. After a flip it learns the new side within seconds. Usually you do nothing.
- **Learn now**: frame the object as you like it, then press. The object must be within about 8 % of the sensor from the middle, and the mount must be still. The chip *Sun framed? Learn now* on the picture does the same after a Go to or a flip that did not centre it.
- **Forget** clears it for this side.

When the block shows a triangle and *other side* or *old*, the offset was worked out from the other side of the pier, or learned long ago. Frame the object, then press **Learn now**.

*Learn now* is not *Sync*. **Sync to what is in view** corrects the mount's own pointing model. **Learn now** only changes what SkyCtl adds to a Go to and a flip.

---

## 4. The meridian flip

*Goes in: `aim.md`, the start of "Meridian flip" (before "What it tells you afterwards"). Glossary `meridian-flip`: drop "so it must be recalibrated".*

**Before:** Aim tab > **Meridian flip**. The row says whether the automatic flip is armed and when (*auto · armed · in 41 min*). Open it for **Flip automatically** and its two times (when to save the position, how long after the meridian to flip), **Record position**, **Flip and re-centre**, **Restore after a manual flip** and **Turn recordings over after a flip**. The flip needs your site.

**While you wait:** the **Flip** cell of the vitals counts down on every tab. [decision 14: from N minutes before,] a pill appears at the top of the picture: six dots and the step in words.

**When it flips you do nothing**, except check once that the cables are clear on both sides. In order:

1. **Position saved** (about 5 minutes before the meridian).
2. **The Sun crosses the meridian.**
3. **Mount turns over** (about 1 minute after). A running recording pauses. The bar says *Paused · meridian flip*.
4. **Find the Sun.** If it is not in the picture where the mount aimed, the mount looks around that spot one step at a time. The search map is drawn on the picture.
5. **Back to its framing.** The guider brings the Sun back to where it was before the flip. If it was guiding, it calibrates for the new side first: the picture moves a little for a few seconds, and that is expected.
6. **Recording resumes**, at the next burst. The status bar names the gap (*Flip done · gap 3 min 40 s*).

**STOP** in the flip block halts the mount at once. [decision 16: **Skip this flip**, beside the countdown, leaves the mount where it is for this crossing.]

**After a clean flip** the offset and the guiding calibration for the new side are already done: the Aim and Track rows say *west side*. Nothing is left to do.

**If it did not finish** (the Sun not found, cloud during the search, the mount did not turn over), the recording stays paused, and the flip block lists what to do, in order:

1. Put the Sun back on the ring with the **Slew** pad.
2. **Start guiding** (it calibrates first if it needs to).
3. **Resume** the recording on the bar, or **End** it.

If the mount did not turn over, it is still on the old side and stops tracking at its own limit (about 19 minutes past the meridian on a ZWO AM3). Check the cables, then use **Flip and re-centre**.

---

## 5. Widgets on the picture

*Goes in: `screen.md` "Overlays" (renamed "Widgets and overlays").*

The vitals carry the numbers. Four widgets remain, and each shows only with its mode:

- **Guiding graph**: one minute of guiding error, on a wide screen. Off until you switch it on.
- **Histogram**: to watch the exposure from another tab. Off until you switch it on.
- **Focus score**: with Focus assist on. The score, the best so far and a short history. On a phone it starts as one line.
- **Mask size**: with the Prominence view on, the slider for the black disc.

Drag a widget to move it; it keeps its place. **Widgets** in the rail switches them on and off and sets their opacity.

The **Meridian flip** pill is not a widget: it sits at the top of the picture and cannot be moved.

**Overlays** in the rail is something else: it hides the marks drawn on the picture (crosshair, rings, the Sun's outline).

[decision 13 and 19: where RA, Dec, altitude and azimuth now show.]

---

## 6. Guiding

*Goes in: `track.md`, replacing "Hold position" and moving "Aggressiveness" under "Guiding settings". Glossary `guiding`: term "Guiding".*

Once tracking follows the target and the guider is calibrated, **Start guiding** keeps the target where it is now. It corrects slow drift and averages out the seeing. The first block of the Track tab then shows:

- the state in a word: **Guiding**, **Guiding by drift** (the target is hidden, so guiding carries on from the measured drift; just wait), **Off target**, **Guiding paused** or **Lost**;
- the error, averaged, in pixels, as a big number;
- one line on the pulses;
- **Stop guiding**.

Below it, one line each: **Tracking** (following, or lost), **Mount tracking**, **Calibration** (its side of the pier and how good it is).

**Guiding settings** (a closed row that names the level, e.g. *Balanced · 10 s · 3 px*) holds **Aggressiveness**, from Gentle to Firm, and **Windy night**. It applies at once, also while guiding, and is kept for each profile. The row also holds the numbers behind it and **Pause corrections while recording**.

**Centre the disc instead** starts guiding after moving the disc centre to the middle of the frame.

---

## 7. More

*Goes in: `more.md`, replacing the intro and "What is set".*

More holds rows only. Each row says its state, so you rarely need to open one.

- **This session**: Eclipse, Sequences.
- **Set once**: Optical setup, Stacking, Plate solving.

What belongs to the box (site, storage, power, language, security, remote access, help and version) is in **Settings**, the gear in the header.

---

## 8. The status bar

*Goes in: `screen.md` "The status bar", the first paragraph.*

When nothing needs you, the bar says where the session stands in one sentence: *Ready to record*, *Recording*, *Paused by you*. [decision 10: whether it repeats the burst count; the audit recommends not.] A warning replaces it. A warning is one short sentence that ends with what to do (*Sun hidden: guiding by drift, just wait*). Tap the bar for the long form and the other messages. Counting down is left to the pill and the vitals.
