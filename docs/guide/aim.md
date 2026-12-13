# Aim tab

![Aim tab](../img/manual/aim.png)

!!! note "Screenshot"
    The picture is from 2026-11-21 and predates the driver choice, *Find my mount*, *Mount time and place* and the Go to selector. The text is current.

## Connect the mount

Choose the **driver**: *zwo* (the AM3 and AM5 family), *ioptron* (CEM70 series and relatives, the HAE69C) or *simulator*.

- **ZWO:** choose USB cable or Bluetooth. For Bluetooth, close the ZWO phone app first and press the mount's pairing button, then use *Scan for mounts* and pick the mount in the list. See [Troubleshooting](troubleshooting.md#mount-bluetooth-does-not-connect).
- **USB (either brand):** press **Find my mount**. It asks each serial port a read-only question of each protocol and names the model that answered (a ZWO mount, or an iOptron one such as `iOptron HAE69C`); pick it and connect. If nothing answers, switch the mount on, check the cable, and pick the driver by hand. A device path can also be typed.
- **Sky-Watcher (EQ6, HEQ5, AZ-EQ6, the Wave and relatives):** connect the mount's USB port to the Pi; **Find my mount** asks the motor board its version at 115200 and then 9600 baud. The driver speaks Sky-Watcher's motor controller protocol (the one EQMOD uses), for a German equatorial mount only. The board has no clock or site, so the app's are used for the pointing (it sends them before a Go to). The pointing model is simple: switch the mount on **at its home** (counterweight down, the telescope at the pole) or centre an object by hand and press **Sync**. Go to is refused below 5 degrees of altitude. Tried so far on one unloaded Wave 150i: on that mount 800x ran about twice too fast and carried on for about a second after the button was let go, so on a Wave 150i the pad stops at 400x. If you have another Sky-Watcher mount (an HEQ5 or EQ6-R in particular), the hardware checklist says what to check and report.
- **OnStep (the ML Astro SAL, the JUWEI-17 and other mounts that run an OnStep controller):** connect the controller's USB port to the Pi. **Find my mount** asks `:GVP#` (the answer is *On-Step*) at 9600 baud and then 115200. Go to, Sync, tracking at the sidereal, lunar and solar rates, guide pulses, the slew pad, Send home and the mount's time and place work through the OnStep command set. **Mounts that run the same OnStepX firmware are told apart by what the controller says about itself**: its hardware (the pinmap, `SAL-XB1` for the ML Astro SAL) and the product description its maker set; both show in the mount's name on this tab and decide which catalogue entry (the specs card) it gets. A mount the app does not know yet is shown by those two strings: send them, and it gets its own entry. Not yet tried on a real mount: the first things to check are the baud rate and the guide rate (see the hardware checklist).
- **iOptron:** connect the mount's USB port (or its RS-232 port through an adapter) to the Pi. The 115200 baud setting is applied for you. The HAE69C was seen to answer some commands (tracking, stop) in 300 to 600 ms, so the driver waits up to 2 seconds for a reply.

The state tags show the link and what the mount reports.

## Mount time and place

Go to is computed from the site and the time the **mount** holds, not only from the Pi's. Open **Mount time and place** to see what the mount says next to the Pi's, with a one-line summary in exact words, for example "time matches · place not reported" or "time differs by 3 min · place differs by 1100 km" (the clock may differ by 5 seconds and the place by 0.05 degrees; a mount that does not report its place is never called a match). Times are shown in the Pi's local time first and UTC second. When something that can be compared differs, it is one line in the notes chip on the picture, with **Send now** and **Show on Aim** (which opens this section). While this section is open on Aim, the notes chip offers neither: it points to **Send site and time to the mount** here, so there is one Send control on screen. It is a note, not a warning: Go to sends the Pi's site and time itself first, and its confirmation says so. **Send site and time to the mount** sends the Pi's saved site and clock; it moves nothing, and it is greyed with the reason when no site is saved (tap *Use my location* or set it in More > Site), the mount is parked or it is moving. The Pi's own clock matters first: the block says when it is not synchronised to a time server, and then the Pi should be fixed before anything is sent. A mount that cannot report its site and time shows no comparison; if it can take them (a Sky-Watcher board, which has no clock of its own) the summary says when the Pi last sent them ("sent by the Pi at 10:09 · not reported by the mount", or "not sent yet") and **Send site and time to the mount** stays available, otherwise it is greyed with the reason. A ZWO mount reports its place too when it answers `:GMGE#` in a format the driver understands; otherwise the place shows as not reported. The switch **Send them by themselves when connecting** (on by default) makes the Pi send its site and time once after connecting, when they differ (or always, to a mount that cannot report its own, such as a Sky-Watcher), the Pi's own clock is synchronised, a site is saved and the mount is not moving. It is for mounts without a clock battery: the iOptron HAE69C restarts from 2017-01-01 14:00 UTC every time it is switched on.

## Go to the Moon or a planet looks twice

A Go to is computed once, at the start, and the Moon moves about half an arcsecond every second against the stars: after a two-minute slew it has moved about an arcminute. So when the mount stops after a Go to the **Moon or a planet**, RustFlare reads where the mount says it points, works out where the target is *now*, and if the two differ by more than **15 arcseconds** sends the Go to again (at most twice, then tracking starts as usual). This also corrects a mount that stopped short of what it was asked. It does **not** correct the mount's own pointing error (its model, its polar alignment, its clock): the same coordinates land in the same place, which is what **Sync** below is for. The Sun is not looked at twice: it moves too little to matter. A reading more than 2 degrees from the target is not believed and nothing is sent. Each look is in the event log (`goto_residual`: the difference in arcseconds and whether it was sent again), so you can see how close your mount lands. Tested on the simulator only.

## Sync the mount to what is in view

When a Go to lands off the object, **Sync the mount to what is in view** (under Go to, for a mount whose driver can do it: the iOptron mounts and the ZWO AM3 and AM5) corrects the mount's pointing model so that later Go to's land closer. Centre the object in the picture (the pad, or Hold position), choose it in the list (the Sun, the Moon or a planet; the list starts where your profile points, and for the Planets profile with nothing chosen) and press **Sync**. The panel shows how far from the object the mount says it points, and the sync moves nothing.

- **The object must be on the optical axis**, the middle of the *sensor* (a region of interest is not the axis): the panel says how far off it is and greys the button until it is within 8% of the sensor.
- **The positions come from the ephemeris**: the Sun and the Moon to under an arcminute, the planets to a few arcminutes. A sync on a planet is therefore a rough correction: better than a Go to that is far off, not better than a good one.
- **ZWO's own rules** (serial protocol v2.1, `:CM#`): the mount refuses a sync while it moves, below the horizon or its height limit, without time and place, after tracking past the meridian (error 8) and when the object and where it points are on different sides of the meridian (error 9); the refusal reason is shown. Not yet tried on a real AM3.
- **iOptron's own rules** (RS-232 command language, `:CM#`): it is ignored while the mount slews, it assumes the mount is on the right side of the pier for the object, and it should not be used after the mount has tracked across the meridian. The app refuses a sync while the mount moves or is parked, when the object is below the horizon, and when the mount has tracked across the meridian since the Go to that positioned it (do a Go to again: it chooses the side). There is **no limit on how far off the mount was**: a mount that is degrees away is exactly what a sync is for, and the notice says how far it was. A sync with no Go to since connecting is allowed, with the side unknown.
- It undoes with another sync, or with *Search home*.

## Where the telescope really points: plate solving

For the Moon, planets and Other, the **Plate solve** button on the picture solves a long-exposure star picture, says how far the mount is from where it really points, and offers **Sync** and **Sync and go to**. See [Plate solving](plate-solving.md).

## Go to Sun

**Go to Sun** sends your site and the time to the mount, slews to where the Sun is now and then switches on solar tracking by itself. It asks for confirmation, and **STOP** cancels. It needs:

- your site set in [More > Site](more.md#site),
- the Sun above the horizon,
- a Pi clock that is synchronised (it warns you if not).

### The Moon and the bright planets

The selector starts where your profile points (never at a target you used before, because the button moves the mount): the Sun with the Sun profiles and Other, the Moon with the Moon profile, and with the Planets profile no target at all (it says *Choose a planet…* and the button stays off until you do, so the Sun is not assumed). The app only suggests switching profile after you choose a target that does not match it. The selector above the button lists the Sun, Moon, Mars, Jupiter and Saturn with their altitude now ("Saturn · 34° up", or "below horizon"). Pick one and the button reads *Go to Saturn*; the rest is the same: confirmation, **STOP** cancels, and tracking starts on arrival at the **lunar** rate for the Moon and the **sidereal** rate for planets (the Sun gets the solar rate). The selector always starts at the Sun, so the button cannot surprise you.

- **Below the horizon:** the target is marked *not up (below the horizon)* and the button is greyed with the reason; the screen never sends the mount below the horizon (the HTTP API can, for the Moon and planets, with `allow_below_horizon`). Under 15 degrees it warns about trees, buildings and poor seeing.
- **Accuracy:** positions are computed on the Pi (planets from approximate orbital elements, the Moon from a short series with parallax for your site), good to a few arcminutes. That puts the target in the field of a narrow camera; centre it by hand with the N/S/E/W pad.
- The Moon is large: with a long focal length you see only part of it, so aim for the limb or a crater and use short exposures.

**Send home** goes to the mount's home (zero) position, with confirmation. Mounts whose driver can do it also show **Search home...** (the iOptron): the mount moves both axes until its home sensors find the mechanical zero and **makes that its new zero**. It is not the same as Send home; use it only when the zero is wrong, with someone at the mount.

## The mount's pointing offset

A mount's own coordinates are not the sky's: its polar alignment shifts them, and a meridian flip shifts them again the other way (about a degree and a half on the AM3 and the Lunt 50, several frames). That is why the first Go to of a morning lands the Sun a little off and why a flip can lose it. With the Sun (or the Moon, or a planet) centred, RustFlare keeps *where the mount says it points minus where the object really is*, for the side of the pier the mount is on. It learns by itself once the object has been centred for a few seconds, or when you press **Remember where it is now** under the Go to button (the object must be within 8 percent of the sensor from its middle and the mount not moving). The next Go to and the meridian flip add the offset to their target, and the line under the button says when one is in use and how old it is. Once both sides of the pier have been learned in one set-up, the part that reverses with the flip is kept as well, and the offset for the other side is worked out from it. **Forget it** clears it, and so does a Sync (a Sync changes the mount's own model). Not tried on a real mount yet; [ADR 0047](../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md).

## Watching a Go to

The **Go to** icon in the rail opens the same control as this tab in a card (the target list, the button and the questions it asks), so a Go to can be started with the controls hidden. While a Go to runs, the card opens on the stage with **From**, **Now**, **To** and **Left** (how far the mount's own reading is from the target) and a wide **STOP**. **Close** hides the card without stopping the slew; the **Go to** icon in the rail shows the distance left and opens it again. The icon is always there: grey, with its reason when touched, until the mount is connected. A mount that is sent a second time to correct a miss says *step 2 of 2*. When it stops the card says how far from the target it is (*Off by*) and closes by itself after a few seconds. A mount that reads its position slowly (the iOptron, every 30 s) updates *Now* and *Left* that slowly.

## The tracking rate after a restart

The Tracking switch and the *Solar, Lunar, Sidereal* buttons show the rate the mount holds. A ZWO and an iOptron mount are asked for it when they connect. A Sky-Watcher or OnStep mount cannot say, so RustFlare keeps the last rate it set for that mount and shows it again after a restart, with a note that it is RustFlare's own record: a hand controller may have changed the rate meanwhile. Choose a rate and the note goes. A record older than a week is not used.

## Move by hand

The **Slew** icon in the rail at the left of the picture (on every tab) opens the N/S/E/W pad as a card that floats on the stage; drag it by the strip at its left edge, or close it with its ✕. A direction moves the mount while held; release to stop. Arrow keys work too, even with the pad closed. The Aim tab has an **Open the slew pad** button as well. Closing the pad never leaves the mount moving, and the pad is greyed with its reason while the mount is parked or a Go to runs. The **Slew speed** list comes from the mount's driver (a ZWO mount offers its own speeds; an iOptron offers 1x to 512x sidereal and its maximum, which depends on the model) and the choice is remembered. **STOP** always cancels motion. The tracking switch follows what the mount itself reports, and its label says the rate (*Solar*, *Lunar* or *Star*). Three buttons under it choose the rate. A Go to leaves the rate of its target on, and switching tracking off and on again keeps it; only an explicit choice (or Go to Sun, or a meridian flip, which is for the Sun) changes it.

## Meridian flip

![Meridian flip](../img/manual/meridian-flip.png)

Aim tab > Meridian flip. The panel shows how long until the Sun crosses the meridian (it needs the site set).

**Flip automatically** does it for you. About 5 minutes before the meridian it records where the mount points and where the Sun sits in the picture; about 1 minute after the meridian (or as soon as the mount stops tracking by itself) it flips. Both times are measured from the **mount's own** meridian (its hour angle), not the Sun's: if you frame the limb of a Sun larger than the frame, the mount points minutes away from the Sun's centre, and it is the mount that stops tracking and turns over. The flip:

**Switch it on before the meridian.** It only acts when it recorded the position beforehand. If you switch it on after the Sun has crossed (more than the flip delay past the meridian), it says so and does nothing until the next crossing, because the mount cannot tell which side of the pier it is on: a mount you already flipped by hand would be turned back, and the Sun lost.

1. **pauses a running recording** (it resumes by itself after a clean flip),
2. sends the mount to the recorded pointing, which turns it over,
3. switches solar tracking on and brings the Sun back to its recorded place, allowing for the image turning 180 degrees,
4. recalibrates the guider if it was guiding, and goes back to guiding.

The status bar and the **Meridian flip** overlay say which step it is on. Both timings can be changed under the switch. If anything goes wrong the recording is *not* resumed and the status bar says why.

**What it tells you afterwards.** The message and a notice say whether the mount turned over, and what happened to the guiding calibration: turned over (both directions reversed, so guiding works at once), measured again, or unchanged. If the Sun is in view the picture decides whether the mount turned over (the Sun is where the 180-degree rotation says). If the mount did not turn over, the automatic flip tries again 2 minutes later, up to three tries, then raises an error notice (flip by hand; the recording stays stopped). If the Sun is **not in view** 8 seconds after the mount has settled (the mount points more than a field away, cloud), the flip **looks for it**: it sends the mount a short way round where it aimed, a step at a time (a little under one picture, nearest first, out to 1.8 degrees, about 3 seconds at each step), and stops at the first step where the Sun is found; the overlay says *searching, step N of M*. The search is part of the flip you asked for and **STOP ends it at once**. When the Sun is found the flip goes on as usual, and the app learns how far the mount was off, so the next flip aims better ([pointing offset](#the-mounts-pointing-offset)). If the picture goes dark, the mount stops answering, a step cannot be reached, or the whole radius is searched without finding the Sun, the flip stops, sends the mount back to where it aimed, says so (*the Sun was not found within 1.8 degrees ... centre it by hand, then press Hold position*), does not resume the recording, and assumes the mount turned over when it was past its meridian (it says "assumed"). The guiding calibration is turned over in that case too, so Hold position works after you centre the Sun by hand.

The mount's own pier-side flag is not decoded: the ZWO `:GU#` text is kept in `last_flip.mount_flags_before/after` and in `/api/debug/state` as `mount_flags`, to find out which character changes. A mount that points a degree or two away after turning over (a Dec zero or cone error) is not corrected by the flip; this is not learned or compensated yet.

**Keeping one orientation after the flip** (off by default). Switch on **Turn recordings over after a flip** and every frame recorded after a flip that turned the mount over is rotated 180 degrees before it reaches the disk, so the whole session keeps the orientation it had before the flip (stacking and time lapses across the flip then line up). The turn is a lossless pixel reversal: nothing is resampled, and a colour recording's Bayer pattern turns with the picture (RGGB becomes BGGR), which the SER colour id and the FITS `BAYERPAT` header say. Turning costs processing time on every frame and may reduce the frame rate on a big sensor; if a turned burst drops frames, the app says so in a notice. Each burst's note (`details.flip_rotation`) holds the flip time and that the frames were turned. It applies from a flip done with this panel (automatic, **Flip and re-centre**, or **Restore after a manual flip**) while the app is running; a plain *Go to Sun* that turns the mount over does not count, and restarting the app in the middle of a session starts unturned again: nothing is turned until the next flip in the new run. A second turned-over flip puts the raw picture back as it was, so the turning stops with it. **Also turn the live view over** turns the picture on screen the same way (with its Sun outline); it is display only, and tracking and guiding keep the sensor's coordinates. Two things to know: the turn only ever lasts one flip (the mount turning over rotates the image by exactly 180 degrees), and a dark or flat taken before the flip is fixed to the sensor: the stacker turns a copy of it 180 degrees when it stacks a turned burst, and says so in the stack's note, so a pre-flip master still lines up. The masters themselves are never turned. Built and tested on the simulator; the first real flip still has to be checked (see the [hardware checklist](../project/hardware-checklist.md)).

Without the automatic mode:

- **Record position** saves the pointing, the Sun's place and the time.
- **Flip and re-centre** does the same steps as above on demand.
- **Restore after a manual flip** does the re-centring after you flipped with another app.

A [guider calibration](track.md#calibrate) is needed for the re-centring. How far the mount keeps tracking past the meridian is the mount's own setting (ZWO app). If it stops, it stops tracking at its limit and the Sun drifts away, so flip before that. A plain *Go to Sun* sent after the meridian also makes the mount turn over; expect to centre the Sun by hand afterwards, because the mount's pointing is less accurate on the other side. The image then turns by about 180 degrees: recalibrate.

!!! note "Status"
    Built and tested on the simulator. The first real flip is still to be done (see the [hardware checklist](../project/hardware-checklist.md)). On 2026-11-22 the mount turned over on a Go to Sun after it had stopped at its limit, and the calibration afterwards showed the image rotated by about 209 degrees.

## Where the mount points

A **Mount position** overlay on the picture (top right) shows the coordinates the mount itself reports (right ascension and declination), with altitude and azimuth once your site is saved, and how long until that position crosses the **meridian**: that is when the flip comes. It is on every tab and with the controls hidden, starts as one line on a phone (tap it to open) and can be dragged, minimised or switched off in the Display card like the other overlays. It turns to the warning colour when the meridian is under 10 minutes away, or already passed with no automatic flip armed. The mount is asked every few seconds (every 30 seconds for an iOptron, whose replies are slow).
