# Camera tab

![Camera tab](../img/manual/camera.png)

!!! note "Screenshot"
    The picture is from 2026-11-21: it has no profile picker, optical setup line, colour histogram, HCG marks or cooler section. The text is current.

At the top of the tab (once the camera is open) is the profile picker, *What are you imaging?* (see [profiles](profiles.md)), and, when an optical setup is in use, a line naming it that opens the setups dialog.

Open the camera, then set up the picture.

## Exposure and gain

Exposure and gain take typed values or the slider. The exposure slider is logarithmic, so a few milliseconds are easy to hit. You can also choose the bit depth.

Use the **histogram**: the bright part of the disc should sit clear of the right edge. A *Clipping* warning means too much exposure or gain.

With the **Planet** profile the histogram is drawn for the planet only: a planet is a tenth of a percent of the frame on black sky, so the sky (nearly every pixel) would hide everything else. The sky is the tall bar at the left, the counts are on a log scale, and the brightness axis stops where the planet's pixels stop ("from 0 to 58% of full scale", said under the plot): the right-most pixels are the brightest part of the planet, and they should sit clear of full scale. With a **colour camera** the histogram shows three curves, red, green and blue, drawn over each other in their own colours. Each channel is counted from its own photosites of the raw mosaic, so a red curve pushed against the right edge means the red channel is clipping even when the picture looks fine. A coloured marker at the right edge appears for every channel that clips, and the message names them (*R 1.2%, B 0.4%*). A mono camera shows the single blue-grey histogram as before. On the Planet profile, clipping means the brightest part of the picture (the planet) reaches full scale; see [profiles](profiles.md).

Under the gain slider, **HCG** and **Unity** marks show where the camera's high conversion gain switches on and where one electron equals one count, when the [device catalog](../reference/hardware.md) knows them for your camera (the ZWO ASI533MC Pro: both at gain 100). Gain at or above the HCG mark gives much lower read noise, which suits short exposures of the Sun, Moon and planets. The mark's tooltip says where the number comes from.

### Long exposure

The switch beside the round record button (on every tab) chooses **Video** (the live view as always: short exposures, many pictures a second) or **Still**, for stars. **In Still mode the camera does not expose all the time.** The record button becomes **Expose**: each press takes one picture at the current exposure (a ring around the button fills while it is exposed), shows it stretched so faint stars are visible, and the camera then rests until the next press. Until the first exposure the picture area says *Still mode: nothing exposed yet*, and the last picture stays on the screen until the next one. The picture is shown, not saved (use it to look at the star field and to focus); **Plate solve** uses it too. **Save**, where Snap is in Video mode, keeps the picture of the last exposure as a FITS file with the camera's settings in its header (and, if you plate solved that picture, its [WCS and the solution](plate-solving.md#what-goes-into-the-saved-picture)), without exposing again. The presets (2, 5, 10, 20, 30, 60 s) and the FITS button are under the exposure and gain on the Camera tab.

- Each mode keeps **its own exposure and stretch, remembered per camera** (in this browser): choosing **Still** puts back what that camera used last time in Still (10 s and auto-stretch on the first time), choosing **Video** puts back its video exposure and stretch, and the live view runs again. Changing the exposure while in a mode changes that mode's setting only.
- A **Still exposure progress** widget on the picture shows how far into the exposure you are. **Snap** is only there in Video mode; in Still mode it is **Save**.
- **Save** (beside Expose) is the only way a long exposure reaches the disk: a recording or a sequence started from the Record tab exposes as usual whatever the mode.
- Tracking and guiding need the live picture: Still mode is refused while they run (stop tracking first), and starting tracking or autofocus takes the live picture back.
- The program stays responsive during a long exposure: a mount STOP, a change of settings, or leaving the mode acts at once (the camera is asked for the picture in short slices). A camera counts as failed only when no picture has come for twice the exposure plus ten seconds.
- The exposure is not tracked or guided: the mount has to track well, and a longer exposure shows fainter stars but trails if it drifts.

The mode is a screen choice, remembered in this browser; the server follows it. Used with **Plate solve** (the rail, for the Moon, Planet and Other profiles): see [Plate solving](plate-solving.md).

## Cooler (cooled cameras)

A camera with a thermoelectric cooler (for example the ZWO ASI533MC Pro) gets a **Cooler** section. It has:

- the **Cooler** switch and a **Target temperature** slider (the range comes from the camera), with the sensor temperature, the **cooler power** in percent and a short history graph (about ten minutes, dashed line is the power);
- **Fan** and **Anti-dew heater** switches, shown only when the camera has them.

Cooling helps long exposures; for the few milliseconds of a Sun or planet frame it changes little, so leaving it off is fine. Set the target first, then switch on: the camera needs a few minutes to get there and the power readout settles when it has.

**Switching off is immediate.** The switch turns the camera's cooler off at once; RustFlare does not warm the sensor first (modern sealed sensors do not need it, [ADR 0040](../adr/0040-switch-the-cooler-off-at-once.md)). If your camera's maker recommends warming it gradually, raise the target in steps by hand first, then switch off. A sensor that is still cold mists its window if you cover or open the camera: let it reach room temperature first. The cooler is not switched on by itself and its target is not changed by itself, and closing the camera in RustFlare leaves it as it was.

The simulator has a cooled colour camera ("Simulated cooled colour camera (RGGB)") for trying it out; its sensor moves about a degree a second.

## Frame size

**Frame size** reads out only the centre 75, 50 or 25 % of the sensor. That gives a higher frame rate for the same USB bandwidth, for example about 150 fps instead of 57 on one Player One camera (see [Performance](../reference/performance.md)). It works on Player One and ZWO ASI cameras. Tracking restarts when you change it. The presets are centred; for any other window use **Region...**.

### Binning

Under **Frame size**, a camera that can bin offers **Binning**: it adds up 2×2 (or 3×3, 4×4) neighbouring pixels in the camera. The picture is smaller, each pixel collects more light (useful for faint stars, a Moon at a long focal length, or plate solving) and the frame rate is higher. What to know:

- The picture scale in the [optical setup](more.md#optical-setup) follows by itself: a 2×2 binned picture has twice the arcseconds per pixel.
- **Regions stay in sensor pixels**: the whole sensor is still the whole sensor, a 50 % region is still half of it.
- Changing it reads the whole sensor again, restarts tracking, and darks and flats must be retaken (a master made at another binning is marked as different).
- **A colour camera and binning:** a ZWO colour camera averages the pixels of the *same* colour, so the binned picture is still a colour mosaic (half or a third the size, with the same colours): the colour, the white balance and the debayer work as before. A camera that mixes the colours when it bins gives a monochrome picture instead; the picture says which (the colour controls are greyed when it is monochrome). Measured on the ZWO ASI533MC Pro and the Player One Uranus-C Pro (2x2, 3x3 and 4x4: the four colour phases keep their levels and the noise falls as 1/N); other colour models are not measured.
- Not while a recording runs. A camera that cannot bin does not show the control; the binning number in the optical setup is then only for telling the app what you did elsewhere.

Tested on the simulators; the real cameras are in the [hardware checklist](../project/hardware-checklist.md).

### Choosing a region

**Region...** (here, and the **Region** icon in the rail) lets you drag the window you want on the picture:

1. The camera switches to its whole sensor (the earlier region is remembered) and a box appears over the picture, starting where the earlier region was, or as the centred half.
2. Drag the box to move it (the offset). Drag a corner or an edge handle to resize it; the handles have 44 px touch areas. The area outside is dimmed and a label gives the size and offset in sensor pixels. With a keyboard: arrows move the box by the camera's step, Shift+arrows resize it, Enter applies, Escape cancels.
3. Under the picture (beside it on a phone held sideways) the **X, Y, Width and Height** fields show the same numbers and take typed ones. A number snaps to what the camera can do (for example a ZWO ASI takes widths in steps of 8 and an even corner) and a line says what changed. **Aspect lock** keeps a shape: *Keep current shape*, *Sensor shape*, 1:1, 4:3, 3:2, 16:9 or 2:1. A locked corner keeps its opposite corner and the shape; an edge handle keeps the opposite edge and resizes the other direction about the middle; typing a width changes the height and the other way round. The shape is exact up to one step.
4. The line above **Apply region** says what you will get ("Will read 1504 x 1504 at 752, 752; about 4x less data per frame"). **Centre** centres the box, **Full frame** selects the whole sensor, **Cancel** (or leaving the tab) puts the earlier region back.
5. **Apply region** sets it and leaves selection mode. A line says what was set and has a **Full frame** button. The picture's size label shows the offset when the region is not centred ("1504x1504 at 100, 752").

Region... is greyed, with the reason, while recording or calibrating and on a camera that cannot read out part of its sensor. Flats and darks must be retaken for the new size.

## Flats

The Camera tab has one row, **Flats and darks**, with one line of status (*Flat applied · Dark applied · both match*, or *Dark differs: exposure*) and a **Manage** button. Manage opens a sheet (full screen on a phone, a panel on a tablet) with two segments, *Flats* and *Darks*. Each lists the masters in this camera's library with the date, the number of frames each is the average of and the settings they were taken with, and a tag against the camera as it is now: *Matches*, or *Differs: exposure, gain...*. The top line, **Automatic: best match** on the Darks segment (the nearest sensor temperature, then the newest) and **Automatic: newest flat that fits** on the Flats segment (a flat does not depend on temperature, so the newest one whose settings fit is used), names the master the recorder will use for recordings and stacks: the same choice it makes for every burst, so what you read here is what is applied. The chosen one carries the tag *Automatic pick* (darks) or *Newest that fits* (flats). A near match is shown, tagged, and never applied to a stack, except a dark that differs only in temperature, which is applied. Below the list are the live-view switch and the steps to take new ones, and a *Storage* block (see [Only the master is kept](#only-the-master-is-kept)). The *Flat* and *Dark* lines in the picture's Status overlay open the same sheet.

1. Open *Manage*, segment *Flats*, press *Start flats...*.
2. Put the flat cap or a diffuser on and check the level.
3. Press *Capture*.

The *Target level (%)* field says its range under it: at least 10 % and at most 90 % of full scale. A value outside it (for example 2, as another program's tolerance may be written) is moved into the range as soon as you leave the field, and a line says so ("2 % is below the lowest target level (10 to 90 %): raised to 10 %."). The same is done when you press *Start flats...*.

The exposure is found automatically (about 50 % of full scale; with a dim diffuser it may be seconds: take [flat darks](#flat-darks) afterwards). The master flat is written and applied to the live view, and the Status overlay shows *Flat: applied*. Recordings stay raw. A switch (*Apply flat to the live view*) turns the correction of the live view on or off, and the master flat is remembered across restarts. While flats or darks are taken the sheet closes and the status bar shows the progress. Details: [Capture formats](../reference/capture-formats.md#flats).

### Flat darks

A flat is often a long exposure of a dim diffuser (seconds, where the Sun frames are milliseconds), so it carries the dark current, hot pixels and amp glow of *that* exposure, and the Sun frames do not. Dividing by it leaves a fixed pattern in every stack. A **flat dark** is a dark taken at the flat's own exposure, gain and offset: it is taken off the flat before the flat is made into a correction. It is optional; without one the stack works as before.

1. After the flats finish, the *Flats* segment offers **Take flat darks (cap on)...**.
2. Put the cap on. The exposure is set to the flat's own (with the same gain and offset; if they differ from the flat's it says so and does nothing), and put back when it is done. 20 frames are enough for a dark.
3. Press *Capture*.

The flat dark is saved in this camera's `darks` folder, with the flat it was taken for named in its note, and with its settings in its name. It is an ordinary dark too wherever its settings match a recording (a flat taken at the imaging exposure, say), but it never becomes the live-view dark. Each flat row in the sheet says **Flat dark: matches** or **Flat dark: none: the flat carries its dark current**. The recorder picks it for the flat with the same rules as every master: exposure within 3 percent, the same gain and offset, the nearest temperature, the newest; a near match is not applied. The live view's flat uses it as soon as it exists, and the *Flats* segment says so. A stack's FITS header says `FLATDARK = T` when the flat was dark-corrected, and its manifest note says so too (or that the flat carries its own dark current).

## Darks

Cap on, the same exposure and gain as on the Sun, then *Capture darks*. The master dark is subtracted from the live view (before the flat). The Status overlay shows *Dark: applied*, or *mismatch* if the camera's settings changed since; the Darks segment then says which setting differs (camera, region, bit depth, gain, offset, exposure or sensor temperature). Each camera keeps its own master dark and flat, remembered across restarts, and a master flat also names the optical setup it was taken with. Recordings stay raw.

### Only the master is kept

A flat, a dark or a flat dark is saved as its **stacked master**: the average of its frames, as a 32-bit float picture (`..._master.fits`, beside a small preview `..._master.png` and the note `.json`). The header says how many frames it is the average of, the exposure, gain, offset, sensor temperature, region, binning, camera and optical setup, and for a flat dark the flat it belongs to. The individual frames are deleted as soon as the master has been saved and read back and found identical; if saving the master fails, the frames stay and a message says so. A recording is never touched: only calibration frames are discarded. The sheet shows *master of 30 frames* for each entry.

If you stop a flat, dark or flat-dark run (or it fails) after at least 8 frames, the frames taken become the master, saved and checked like any other and marked *interrupted, N frames* in its note, and a message says so; it is not applied to the live view by itself. With fewer than 8 frames the file is removed and the message says so, and a file with no frame is always removed. Raw calibration files with no master and no note that a stopped run left behind in an earlier version are removed at start-up when they are more than a day old (the list is written to the event log first); nothing outside the calibration library and nothing that has a master or a note is ever removed.

The *Storage* block of the sheet has a switch, **Keep the individual frames of new flats and darks** (off by default), for when you want to look at the frames of a flat you doubt. A master cannot be rebuilt once its frames are gone: if a cloud crossed a flat or dust sat on the diffuser, take it again.

Flats and darks taken before this change still have their frames and work as before. When the sheet finds some, *Storage* offers **Check what converting would free**, which changes nothing and says how many entries would become masters and how much space that frees, and then **Make masters, keep the frames** or **Make masters and delete the frames**. Look at one master (`rustflare-stack` reads it, and so does the live view) before you delete the frames. Nothing converts by itself, and conversion is refused while something is recording. See [ADR 0033](../adr/0033-keep-only-the-master-of-flats-and-darks.md).

## QHY cameras (supported, untested)

A QHY camera (USB vendor `1618`) is listed under its model name (`QHY5III585C`, two of a kind with the end of their serial numbers) once the app has uploaded its firmware, which a blank QHY camera needs: plug it in and wait a few seconds, then press the camera list's refresh. It opens like any other camera: exposure, gain and offset, *USB traffic* (higher is slower) and *Transfer speed* where the camera has them, 8 or 16 bits, binning, a region, and the colour pattern of a colour model. Exposures up to a second stream; longer ones are taken one at a time. A camera with several **read modes** (QHY268, QHY294 and other CMOS models) has a **Read mode** select at the top of *Frame size*, with the maker's own names (*Photographic*, *High Gain*, *Extended Full Well*, ...): the camera starts again when you change it, the frame size, the noise and the gain range can change, the region goes back to the whole sensor and tracking, darks and flats start over. The choice is remembered for that camera and applied again when it opens; it does not change while a recording runs (the select is greyed and says so), and a camera with a single mode shows it greyed. A camera that lists none shows no select. **This is built from QHY's SDK header and INDI's behaviour and has never run on a real QHY camera**: if something does not work, open an issue and say which model it was. **A cooled QHY camera has the usual Cooler section** (switch, target, power, history; an anti-dew heater switch only if the camera's library lists one; QHY cameras have no fan switch). **The cooler is yours**: RustFlare never switches it on or changes its target by itself and writes nothing to it until you switch it on in that section, with the target shown there. While it is on, the app sends your target to the camera again once a second (QHY's library needs that call to keep regulating) and again after the camera restarts its setup (a change between exposures above and below one second does that); with the cooler off it sends nothing. *Off* (or the switch *Switch the camera's cooler off when the recording finishes by itself*) is immediate: the power goes to zero at once, with no gradual warm-up. After the camera opens the app reads and logs the cooler's state; QHY's own library may start a cooler by itself after connecting, which RustFlare leaves as it is and shows (the section says *on* with the power it reads): switch it off there if you do not want it. If the camera is unplugged or the app restarts, switch the cooler on again. [Details and the checks a tester can make](../reference/hardware.md#qhy-cameras).

## Colour cameras

Colour cameras show a colour live view (half resolution) with white balance (Camera tab > Colour: **Auto** makes the bright disc neutral, **Manual** sets red and blue gains, **Off** shows the sensor's own colours). A single-frame PNG from a colour camera is saved twice: `..._raw.png` (the mosaic) and a debayered, white-balanced 16-bit colour `.png`. Recordings stay raw (undemosaiced, with the Bayer pattern in the file), which is what stacking software such as AutoStakkert, PIPP and Siril expects; RustFlare's own stacker makes a colour stack (three planes, not white balanced) from them too ([Stacking](stacking.md#colour-cameras)). Do not use hardware binning with a colour camera. See [Capture formats](../reference/capture-formats.md#colour-cameras).

## Filter wheel and flat cover

The **Filter wheel**, **Rotator** and **Flat cover** sections are on the Camera tab whether or not a camera is open, and each connects on its own. The **Filter wheel** section connects a wheel (a ZWO EFW, a ToupTek EFW or a Player One filter wheel), names the filters and sets the slot count; the buttons that turn it, one per slot, are in a **Filter wheel** card that opens from the rail (the button is there only while a wheel is connected); a FITS file carries the filter in `FILTER`. A recording or each HDR lane can choose its filter on the Record tab ([Filters](record.md#filters)). A **flat belongs to its filter**: take a flat through each filter you record with (the sheet's list says *through Ha* or *no filter recorded*, and a flat taken through another filter shows *Differs: filter*); a dark does not depend on the filter. A flat with no filter recorded (made with no wheel, or before filters existed) still serves a camera without a wheel. A ToupTek EFW turns one way only, so going back one slot takes it round through the others; a ZWO EFW turns the shortest way unless it was set to one way only in ZWO's own software. A ZWO wheel and a Player One wheel tell the app how many slots they have, and both libraries ship in the package. **A QHY filter wheel on a QHY camera's own filter wheel port** (QHYCFW2, QHYCFW3 on the 4-pin cable, the wheels built into some models; supported, untested) is driven through the camera: open the camera first, press the wheel list's refresh, and the list offers *QHY filter wheel (N slots) on <camera>*; with no QHY camera open, or none that reports a wheel, there is no such entry (and the rail button is there only while a wheel is connected). The wheel goes away when the camera is closed or lost and comes back when the camera does. It takes up to 25 s to turn all the way round; the names are kept for the camera it hangs from. If the camera tells the app 9 slots (which is also its answer when it does not know) the section lets you set 5, 7 or 9. A Player One wheel turns to its first position by itself the first time it is plugged in. **The names (and the slot count) belong to the wheel**: they are kept under its serial number (hold the line *In the light path* to read it), so two wheels do not share names, and a wheel keeps its names when you unplug it or use another USB port. A wheel that has no serial number is told apart by its model only (two wheels of one model without serials share names). After you unplug a wheel and plug it in again it is found again by itself. The names you typed before this was so go to the first wheel you connect after the update ([ADR 0043](../adr/0043-filter-names-belong-to-the-wheel.md)).
The **Rotator** section connects a camera rotator (a ZWO CAA): it turns the camera, so the picture turns with it. Plug it in, open the section, press *Rescan* if it is not listed (*none found* says so) and *Connect rotator*. It is remembered and connected again by itself after a restart or a USB drop. As soon as one is connected a **Rotator** button appears in the rail beside the picture (and goes away again when it is disconnected or lost; nothing else on the screen moves). The button opens a floating dial with the **sky angle**, the angle the picture is at, and under it *Turn by* buttons (-90, -10, -1, +1, +10, +90), *Angle (degrees)* with *Go to angle* (pressing the dial fills in that angle), *Halt*, *Reverse direction* and *Set sky angle...*: type which sky position angle the picture is at now (nothing turns) and the app keeps the difference for this rotator and writes it into every recording (FITS `OBJCTROT`; `ROTATANG` is the rotator's own angle). A CAA has end stops, so it cannot turn through 0 and 360 (a button that would go past is greyed). The rotator does not turn while a recording runs (a frame taken while the picture turns is spoiled) and says so; *Halt* always works. The *Name* box names it. If it never says it arrived the section offers *Halt rotator* and *Reconnect rotator*.

The **Flat cover** section connects a motorised cap such as a **Gemini flip-flat** (tried on one Pro). Choose its serial port, *Gemini flip-flat (USB port ...)*, and press *Connect flat cover*: it beeps as it restarts and the section shows the cap (*Closed*, *Open*, *Opening...*) and the light. The controls are in a **Flat cover** card that opens from the rail (there only while a cover is connected). *Open cap* and *Close cap* take about 20 s; the cap stops where the device's own settings say, so if it presses at the end of its travel, set its limits with the maker's software. *Light on*, *Light off* and the brightness (0 to 255) switch the flat light. Neither the wheel, nor the cap, nor the light changes while a recording runs.

## Reconnecting

*Reconnect camera and mount at startup* (Settings > Advanced > Startup) makes RustFlare reopen the last devices after a restart. See [Getting started](getting-started.md#what-the-service-does-by-itself).

## USB link

On a Raspberry Pi the app reads how a ZWO or Player One camera is attached. If it runs slower than USB 3 (480 Mbit/s instead of 5000), the status bar shows the note **Camera on USB 2**: a cooled ASI533MC Pro gave 4.5 fps at full frame on USB 2 and 19.9 fps on USB 3. Plug it into a blue USB 3 port with its own USB 3 cable (a USB 2 cable, or a cable that cannot carry the SuperSpeed pairs, makes it fall back). Cameras that are USB 2 only (the ASI120 family) are not flagged.

## Focus assist

Focus tab > Focus assist helps you focus by hand, which is hard to judge by eye on a bright day. Switch it on and turn the focuser slowly. A **score** appears over the live image together with a small **history graph**, and again in the Focus tab with a larger graph, the best score so far and how long ago you reached it.

- The score is a sharpness measure of the Sun's **surface detail** (filaments, plage, granulation) inside the disc. The limb is left out, because turning a focuser shifts the Sun a little and the limb would move through the window and fool the score. The window stays where the Sun was when you switched focus assist on. The score does not change with exposure or gain.
- **Planets** (profile *Planet*): a planet a few tens of pixels across has no surface texture to score, so the planet profile scores the planet itself. It is found in the frame by brightness (it does not depend on the tracker), and the score is the sharpness of its **limb, bands and ring edges** together, divided by its brightness above the sky, so exposure and gain do not change it, and it does not matter where in the frame the planet sits. Keep it from clipping: a flat white planet scores lower than it should. The number depends on the planet's size and your sampling, so compare only within one session (or between sessions at the same setup).
- Seeing makes single frames jump, so each burst of about 2.5 seconds is summarised by the mean of its **sharpest 12 %** of frames (at least three), with the scatter of those frames as an **error**. One point of the graph is one burst, and the grey band around the line is its error: a difference smaller than the band is noise, and the app says "same (within noise)" instead of sharper or softer.
- The grey band is the larger of two things: how far the best frames of one burst differ from each other, and how much neighbouring bursts differ from each other (the seeing), measured from the last 12 bursts with a steady climb or fall taken out. On the real Sun the second is about four times the first, so it is the one you see.
- The dashed **best** line is the peak of the *smoothed* curve, so one lucky burst does not win. Turn towards the top of the curve, pass it, and come back to the best line; "you are at the best" appears when you are within the noise of it. **Reset history** starts a new session, for example after changing the filter or after a Go to (the window is placed again).
- Keep solar tracking on, so the Sun stays roughly in place, and keep the Sun in view with the cap off. If nothing bright is in view, or the Sun has left the window, the panel says so.
- The simulator has a *Sim defocus* control for trying it without a telescope (it blurs the Sun and the planet scene).

Status: tested on the simulator; the score has not yet been tuned on real solar data (see the hardware checklist).

**Disconnect camera** asks first when a recording, a calibration or guiding is running, and says what disconnecting will end. Every device is disconnected the same way: a quiet **Disconnect** in its own section (the filter wheel, rotator and flat cover here, the focuser on the Focus tab, the mount on the Aim tab).

If a device stops answering in the middle of a command (a USB serial adapter on a flat cover, focuser or mount that is pulled out or loses power), RustFlare gives up on it after a moment, says in the status bar that it stopped answering and reconnects it by itself when it is back. If the whole app stops answering instead, the status bar shows "The engine has not answered for N s: the last values below are old" and the values on the page are old: that line cannot be dismissed, goes away by itself when the app turns again, and means a device call is stuck (unplug and replug the device that was just used; restart RustFlare if it stays). It is never restarted for you, so a recording is not cut short by it.

## Focuser (ZWO EAF, Gemini EAF, QHY Q-Focuser)

**Two focusers are supported.** The **ZWO EAF** (a USB HID device; uses ZWO's library, which ships with the package) and the **Gemini Astro focuser** (Gemini EAF, about $75; a USB serial device, a CH340 adapter, found among the serial ports, by its place on the USB bus when two such adapters are plugged in, for example *Gemini EAF (USB port 4.1)*; **tried on one unit, and the Focus tab says so while it is connected**: it beeps as the port opens and answers a few seconds later; it speaks the MyFocuserPro2 protocol that INDI's driver for it uses; if it does not answer, `scripts/probe-gemini-eaf.py` and issue #185 say what to send back). Everything below is the same for both.

**The QHY Q-Focuser** (a USB serial device) is offered as *QHY Q-Focuser (...)* in the same list, and a **QHY CFW3 filter wheel in its USB mode** as *QHY CFW3 in USB mode (...)* in the Filter wheel list (switch the wheel to USB mode first; plugged into the camera's 4-pin cable it is driven through the camera instead, see [QHY cameras](#qhy-cameras-supported-untested)). **Both are supported but untested**: nobody on the project has either, and their serial speed (9600 is assumed) and USB ids are not known; if yours is not listed or does not answer, open an issue and see [Hardware](../reference/hardware.md#focusers) for the settings that name the port and the speed. The Q-Focuser has no backlash or beep setting.

The **Focus** tab also holds the electronic focuser when one is connected (it is found by itself when plugged in; otherwise choose it in the *Focuser* list and press *Connect focuser*, the same as a camera, and *Rescan* looks again).

- The position is shown as *N of maximum*. The **−** and **+** buttons move by the chosen step (10, 50, 200 or 1000 steps); *Go to position* goes to a number; **Stop** halts a move.
- **Save position for this setup** remembers where the focuser was in focus with the active optical setup (More, Optical setup). **Go to N** returns there when you press it. A setup is never moved to its position by itself.
- *Focuser settings* holds the maximum position, backlash, direction, the beep and *Set the present position as zero*.
- **Autofocus** moves the focuser through nine positions either side of where it is (choose ±200 to ±1600 steps), scores the picture at each with the focus assist, fits the peak and goes there, always arriving from below so the backlash does not matter. A small graph shows the score at each position with the chosen one marked. Have the Sun (or planet) in view, tracking, the cap off and the exposure right, and start close to focus: if the sharpest point is at the end of the range, it says so and you run it again from there. It stops if a recording starts. It takes about a minute. When the top of the curve is flat (the best points are within each other's error bars, which happens on a planet in poor seeing), press **Finer pass**: it sweeps ±100 around the result with six scores averaged at each point instead of two.
- The focuser does not move while a recording runs, because the focus would change under the frames: the controls are greyed with the reason, and the server refuses too.

## The rail beside the picture

At the left of the picture, on every tab, a rail of icons (with a word under each when there is room; there is no separate Tools menu):

- **Slew**, **Solve** (Moon, Planet and Other profiles), **Go to** and **Focus** open a card. The cards float: drag one by the strip at its left edge (it holds the name and **Close ✕**) anywhere on the screen, close it with ✕, Escape or its icon. A card never covers the header, the tab bar or the status line, and on a short phone it scrolls inside itself. The browser remembers where you put each card (a double tap on the strip puts it back).
- **Zoom +**, **Zoom −**, **Stretch**, **Prominence** (the Sun's disc blacked out, to judge the exposure for prominences), **Overlays** (crosshair, rings and Sun marks) act at once. **Region** starts choosing a part of the sensor; **Display** opens the Display card on the picture. **Widgets** opens the list of overlay widgets (the status, histogram, mount position and the others: see [the screen](screen.md)) with the one **Overlay opacity** slider for every widget and card.
- An icon that does not apply stays, greyed: **Go to** and **Slew** until a mount is connected, **Focus** until a ZWO EAF is, **Zoom −** while the picture is not zoomed. Touch it and it says why.
- On a small screen the rail scrolls; an arrow at its top or bottom says there is more.
- The **Focus** card moves the EAF in and out by 10 to 1000 steps and stops it; autofocus and the saved position are on the Focus tab.
