# More tab

![More tab](../img/manual/more.png)

!!! note "Screenshot"
    The picture is from 2026-11-21 and is older than the tab. The tab is rows only, each a line that opens: *This session* first (Eclipse and Sequences), then *Setup* (Optical setup, Stacking, Plate solving), then one line that says the site and clock, storage, power, language, help and the version are in [Settings](settings.md) (the gear in the header). The picture's display settings are the Display card on the picture. The text below is current.

What you set for an imaging session and leave alone. The section you opened last stays open. Switches and choices apply as soon as you touch them; fields with numbers (plate solving) have a **Save** button and say *Saved* when it worked. The tab holds session settings only (settings of the computer itself are in [Settings](settings.md)); the phone's Auto-Lock tip is in [Settings, Help and records](settings.md#help-and-records).

## Optical setup

Choose the optical setup (below), or make one with the telescope's native focal length and, if you use one, the Barlow or reducer factor. SkyCtl shows the effective focal length, the image scale and how large the Sun should be in pixels, and tells you when the measured Sun disagrees.

### Sampling report

Under **Optical setup**, the **Sampling report** says whether your camera and telescope are **under-sampled, about right or over-sampled** for what you are imaging and the seeing you have tonight, and what would change it. It is written to be encouraging, not strict: the *about right* band is wide, over-sampling is described as a cost and not a fault, and nothing in it changes anything for you.

- **Choose the seeing**: *good* (about 1 arcsecond), *average* (about 2) or *poor* (about 3.5). The report remembers it. Short exposures that are stacked beat the long-exposure figure, so every profile but *Other* counts the seeing at 0.6 of it.
- **What it works out**: the image scale (arcseconds per pixel) and the focal ratio, the smallest detail you can hope for (the larger of what the telescope's own diffraction allows and what the air allows), and how many **pixels fall across that detail**: under 1.6 is *under-sampled*, 1.6 to 5 *about right*, 5 to 8 *a little over-sampled*, above 8 *well over-sampled*. Two to three is what the detail needs.
- **The field of view and the target**: whether the Sun, the Moon or the planet fits the frame. At the focal length of a Schmidt-Cassegrain the Sun does not (the report says so, and what would help: a reducer, or a mosaic).
- **Options that would change it** (only when they would): a Barlow or reducer of a common factor, binning in the camera, or a camera from the catalogue with another pixel size, each with the new scale, focal ratio and what it does to the verdict. Nothing is suggested when the setup is already about right.
- **The telescope's own limit** needs the **aperture** (put it in the saved optical setup); without it the report runs on the seeing alone and says so. For planets it also shows the rule of thumb (a focal ratio of about 3 to 5 times the pixel size in micrometres) as a second opinion.

It needs the focal length and a pixel size (the camera's, or one you enter). The same numbers are at `GET /api/optics/sampling?seeing=average`. The thresholds are rules of thumb: the air usually decides.

### Optical setup (your telescopes)

If you use more than one telescope, or one telescope with several reducers and Barlows, save each as a **named optical setup** (for example *Lunt LS50 + Barlow* for the Sun in H-alpha, *C11 + reducer* for the Moon and planets). A setup holds the focal length, the Barlow or reducer factor, the pixel size, the binning, an optional aperture (it shows the f-ratio) and notes, **the profile it is used for**, and the master flat and dark that were in use when it was saved. **Guiding (deep sky only).** The same form asks how this train is guided: **Guide scope**, **Off-axis guider** or **None**, and the drawing follows. With an off-axis guider the guide camera looks through the telescope, so once the setup is in use it guides at the setup's focal length with its reducer or Barlow: the guide camera's card shows it and has no guide-scope focal length to enter.

**Guide camera offset.** A guide scope screwed on a tube cannot be lined up exactly with it. The form has two numbers, **East** and **North** (arcminutes), for where the main camera's centre lies from the centre of the guide camera's frame, kept with the setup (issue #1334). Measure them once: centre a bright star in the main camera (the middle of a defocused ring is enough), plate solve the guide camera's frame at the same moment, and take the difference (the API does the subtraction, `PUT /api/optics/setups/{name}/guide-offset`); measure again only when the guide scope is moved or remounted. A contributor measured 31.5 arcminutes for a guide camera of 2.4 arcsec per pixel, and a planet landed in the main camera the next morning at the first try. After a meridian flip the offset points the other way, and the server turns it by 180 degrees when it knows the pier side it was measured on. **Solving the guide camera's frame and placing the target with it is not built yet**: today the offset is kept per setup and `POST .../guide-offset/correct` applies it to a position you give. Not shown for a setup guided through the telescope (off-axis guider).

**The drawing (deep sky only).** On the deep-sky screen (Equipment, Optics, *Manage...*) the form also draws your telescope from the side. Choose **Drawing**: refractor, SCT, Maksutov or Newtonian. Until you tap one it is guessed from the name and the focal ratio. The aperture and focal length set the tube's proportions (**Drawing size** takes your own length and diameter when they look wrong), and the connected rotator, filter wheel and focuser motor are drawn behind it. A setup can also hold **a drawing of your own telescope** (the tile *My telescope*), made with an AI assistant as below. Choosing a built-in drawing and **Save** removes it. A drawing never changes the focal length or anything else of the optics.

**Make a drawing of my telescope (deep sky only).** Save the setup first, then edit it and tap **My telescope, with an assistant** (or **Make a drawing of my telescope…** when it already has one).

1. Type the telescope's model and your accessories (focuser motor, adapters, guiding, filter wheel, rotator, camera). You can give a link to a picture of your telescope: it is only written into the text for the assistant; SkyCtl never opens or stores it. If your assistant cannot open links, attach the picture to the chat.
2. **Copy the prompt** ([the English text](../project/deep-sky/visual/drawing-prompt.txt)), paste it into any AI assistant, and paste its answer back. The text around the code block does no harm.
3. The computer checks the answer. Problems are listed in words; **Copy the problems** makes a message you send back to the assistant so it fixes them. With no problems you see the drawing and its parts, as a picture or as lines.
4. **Save the drawing** keeps it for this setup. **Reset to the built-in drawing** removes it at any time.

The answer is data only (parts, millimetres and colour names from a fixed list), checked by the computer: never a picture file, a web page or a program. In the red theme it is drawn in red only. A drawing never changes the focal length or anything else of the optics. The format: [drawing schema](../project/deep-sky/visual/drawing-schema-v1.md).

Nothing is created for you: an install that never saves a setup behaves as before.

The page has three things and nothing else:

- **Optical setup**, a dropdown of your saved setups. Choosing one **applies it at once**: the optics and the profile change together (so the expected size and the tracker follow), and its flat and dark are selected again. One line says what you now have, for example *“Lunt + Barlow” applied: 800 mm · 0.97″/px · Sun, H-alpha*. A flat or dark that is gone is reported there and everything else is still applied. Applying never moves the mount and never starts a recording or tracking. While a recording runs the dropdown is greyed with the reason under it, because the optics and the profile are written into the files being recorded.
- **Manage...**, which opens the *Optical setups* dialog (below).
- A read-only line of what is in use: *800 mm (400 × 2) · f/16 · 0.97″/px · expected Sun radius 540 px · Sun, H-alpha*.

When the optics in use match no saved setup the dropdown shows **Custom (not saved)** first. If you change the optics or the profile after applying a setup, the dropdown shows *name (modified)* with a small **Revert** link that goes back to the saved values. Nothing is overwritten by itself.

**Forbidden positions (limits).** A train can hit its mount or catch a cable in some positions, and each train does it differently, so a setup can carry limits: the lowest altitude the telescope may point at, and the range of hour angle it may reach (east of the meridian is negative). There is no screen for them yet: they are set through the API (`PUT /api/optics/setups/<name>` with a `limits` object, see the [API reference](../reference/api.md)). A Go to, of the Sun, a planet, a catalogue object or a point, that would end outside them, or whose straight-line way from where the mount is would pass outside them, is refused with the setup's name and the number, and the check before the Go to says the same without moving anything. The slew pad, tracking and guiding are not limited yet, and there is no way past a limit for one Go to: change the setup's limits first.

**The Optical setups dialog** (a full-screen sheet on a phone, a centred panel on a computer; Escape or the close button leaves it and puts you back on Manage...; in the New or Edit form, Escape does nothing while you have typed something, and says so, so that a slip of the key does not lose it: use Save, or Cancel to drop the changes) lists the saved setups with their values and profile and marks the one in use. Each row has:

- **Edit**, which opens the one form below.
- **Duplicate**, which adds a copy named *name copy*; Edit renames it.
- **Delete**, which asks in the row (*Delete “name”? Its values, profile, flat and dark names are forgotten.* Cancel, then Delete). The values in use stay as they are.

**New setup...** opens the same form, filled from the optics in use, so *Custom (not saved)* can be kept under a name in one step. The form has the name (1 to 40 characters, unique, no slash), focal length, Barlow or reducer factor, pixel size override (blank: the camera's), binning, aperture (the f-ratio shows as you type), the profile for this setup (*Keep the current profile* leaves the profile alone), notes, and shows the image scale and expected radius it gives. It also shows the flat and dark that are stored with it; *Include the current flat and dark* is on by default. Problems are written under the field. **Save** keeps it (renaming it in place when you changed the name; if it is the setup in use, the new values are applied too), **Save and use** (new setups) keeps it and applies it. If you just want values in use without keeping them, make a setup called *Custom*.

Nothing is created for you: an install that never saves a setup behaves as before. The setup in use is shown as *In use: name* on the Camera tab (tap it to open the dialog) and under the profile picker. A greyed control always has its reason written under it.

## Sequences

The switch *Resume an interrupted sequence by itself* (on by default) lets a sequence that a camera drop or a restart of the app cut off start again by itself, and *Resume only within (minutes)* (default 15) says how long after it was last seen running it may. It never moves the mount. See [Record](record.md#a-sequence-that-carries-on-by-itself).

## Display

The display settings are not in More any more: **Display** on the picture's rail opens a card on the picture (so the picture stays in view while you adjust it) with stretch, brightness, contrast, gamma, tint, bullseye, the overlays and the preview rate. See [The screen](screen.md#overlays).

## Stacking

The settings of the separate stacker program (on or off, when it runs, how many frames it keeps, the black disc on prominence stacks) and how many stacks there are. A **Calibration** card says which dark and flat the library gives for the camera now, and what the last stack used and why (its manifest notes). A collapsed **Fixed dark or flat** (summary *off · the library decides*, or *on* when something is set, with a Clear button) is only a fallback for recordings with no exact match; the recorder's own choice wins over it. The stacks themselves are looked at and downloaded in **Files**. See [Stacking](stacking.md).

## Plate solving

The longest focal length you will solve at and the storage you can spare for the star index files, what that comes to, and a **background download** that continues where it stopped, pauses during a recording and picks up after a restart. How plate solving works and how to use the button on the picture: [Plate solving](plate-solving.md).

## Eclipse

More, Eclipse holds how the app handles an eclipse of the Sun and the trace to keep for afterwards.

- **Next eclipse at your site, and a checklist.** With the site set (Settings > Site and clock) the top of this section says when the next eclipse of the Sun that is above your horizon is, what kind (partial, total or annular), how much of the Sun it covers, how long totality lasts and the Sun's height, with the contact times in your device's own time and in UTC. They are good to about 3 seconds when the Pi's clock and your site are right (checked against NASA's published contact times and Besselian elements for 2024 and 2027: [how accurate the eclipse times are](../reference/eclipse-accuracy.md)), not to the second: the start and end of totality depend on the Moon's mountains and valleys, so use a published table for your exact spot, and trust the beads over any table. Below it is a checklist: what the app checks itself (the site, the mount's clock, a Sun profile, the optical setup, the camera, Guiding, the eclipse mode and the debug trace) and what only you can tick (the solar filter, the exposure and gain plan for the partial phase and totality, free space, power). The ticks are kept on the Pi; *Clear my ticks* starts again for the next eclipse.
- **Rehearse an eclipse.** With the *Simulated solar camera* open (Camera tab), *Rehearse an eclipse* plays a simulated Moon across the simulated Sun (total, annular with a ring left, or partial) through the real tracker, guider and Moon model, so you can practise before the day: the chip, the checklist and the debug trace all work as on the day. Choose a total eclipse (with 1 to 6 minutes of totality) or a partial one (covering 10 to 90% at the middle), and a speed from 1× to 60×. The simulated Moon moves at one pace from first to last contact, as the real one does, so a long totality has long partial phases around it (4 minutes of totality sits in about 84 minutes of eclipse): the speed shortens the whole of it. There are 20 s before first contact and 40 s after the Moon has gone, in real time, for the tracker to settle and the end to be seen. *Stop the rehearsal* ends it at once. A partial rehearsal is the one that matters most: a shallow bite is the hardest to see. In a total rehearsal the simulated Moon has a rough edge, so just before second contact (and after third) the last of the Sun breaks into Baily's beads, then one bright bead with a glare round it (the diamond ring) and a thin ring of chromosphere on the limb; at a high speed these last a fraction of a second.
- **Eclipse mode.** *Auto* fits the Moon across the Sun whenever the Sun is in view and draws it once three fits in a row agree (so one bad frame, a cloud edge or a shadow never starts an eclipse). *Off* never fits or draws it and shows no eclipse chip: the safe choice on an ordinary day. *Force* draws from the first fit and also works with the Other and Moon profiles (never the planets): for a filter, a partial Moon or a test.
- **The chip on the picture** says what the app believes and on what grounds: *Eclipse possible (about N%)* when the ephemeris says one can be going on, *Eclipse N% covered* when the Moon is measured across the Sun, *Eclipse: Moon carried on M:SS* when it has not been measured for a while (totality) and its place is carried on at its speed. Press it for the grounds: the ephemeris' separation and cover, the measured cover, and a warning when the two disagree (the picture shows a Moon and the ephemeris says there is no eclipse: is the clock and the site right? The Moon is drawn anyway).
- **The ephemeris needs the site** (Settings > Site and clock) and the Pi's clock to be right. It is good to about 3 seconds in time and a few arcseconds in position when the clock and the site are right ([how accurate](../reference/eclipse-accuracy.md)); it is still a gate and a depth, not a measurement of the edge.
- **Collect a debug trace (recommended, on by default).** When an eclipse becomes possible the app starts a session log by itself (a line a second: what the tracker, the guider, the Moon model, the ephemeris and the darkness rule saw and believed, and a small picture every 5 s) and keeps key frames at full resolution, each with a note, at first contact, when the Moon is carried on, when it is measured again and every 90 s (at most 24). It stops 5 minutes after the eclipse. A session log you started yourself is never stopped by it. **After an eclipse, keep the trace and send it if anything looked wrong**: it is the only record of what the software saw. It is in the `logs` folder of the day on the capture drive (Files, the drive, `logs`, then download the day as a zip); [debugging](../reference/debugging.md#an-eclipse-post-mortem) says what is in it.
