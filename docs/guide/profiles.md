# What are you imaging? (profiles)

SkyCtl began as a solar imaging server, so most of its words and tools assume the Sun. The **profile** tells it what you are imaging, so the words fit and the tools that make no sense for the target are switched off.

In the first-run setup, choosing **Deep sky** also sets the Deep sky profile (your own choice, made there) when the computer is still on a Sun profile. On a deep-sky computer, choose it in **Equipment**, in the **Camera** row's Inspector (*What are you imaging?*): a computer still on a Sun profile says so there and offers **Switch to Deep sky** in one tap. SkyCtl never switches the profile by itself, and your own choice is never overwritten. On the solar screen choose it in the **Imaging** row at the top of the **Setup** group of the **Camera** tab (*What are you imaging?*, one compact list; **What is this?** shows the longer sentence). The profile never changes a tracking mount's rate. One default: with the **Deep sky** profile, a mount that is not tracking is shown at the **Star** rate and gets it when you switch tracking on, until a rate is chosen (by you or a Go to) after the mount was connected; nothing is sent to the mount before that switch. Otherwise, on **Aim**, when the profile's natural rate (Lunar for the Moon, Star for planets) differs from the mount's, one tap offers to switch it. Choosing a rate there changes the rate only: tracking stays on or off as it was.

On the solar screen of a computer that offers the deep-sky screens, choosing **Deep sky** shows a line under the profile: the computer still shows the solar screen, with **Switch to the deep-sky screen** (the computer's *Mode* in Settings, Computer). It never switches by itself.

| Profile | For | What changes |
|---|---|---|
| **Sun, H-alpha** (default) | the Sun through an H-alpha telescope | nothing: the application as it was |
| **Sun, white light** | the Sun with a white-light filter | the same tools |
| **Moon** | the Moon, whole or in part | "Moon" in the words; Prominence view and the prominence recording are greyed (they black out the Sun's disc); the tracker explains that it fits the Moon's bright edge, not the terminator; the expected size is the Moon's from its distance; the meridian flip follows the Moon; an unnamed recording is called `Moon`; FITS files say `OBJECT = Moon` |
| **Planet** | a planet (a small bright disc) | also greyed: the disc-edge and full-disc trackers (a planet has no edge to fit) and HDR lanes; the edge circle; white balance Auto is explained as turning a planet grey. **Planet centroid** tracking is on (and the default), the engine marks the planet in the picture, clipping is judged by the brightest part of the picture and auto-stretch is set by it, the flip follows the planet last gone to; FITS says `OBJECT = Planet` |
| **Deep sky** | faint objects at night, through the deep-sky screens | nothing of the Sun is assumed: no solar tracking, no Sun flat advice (the flat is advised for the telescope as it images, on a twilight sky or a panel), the Sun detector does not run, the automatic flip is greyed, the Sun outline and prominence tools are greyed, stars are what the picture holds (Plate solve, star size and autofocus apply), and the tracking rate on Aim is offered as *Star*. FITS `OBJECT` and the folder name follow the last named Go to. **The Sun safety guard is not part of the profile: it stays on whatever the profile**, and a Go to near the Sun is asked about as before. |
| **Other** | anything else | nothing assumed; the Sun detector does not run (no outline, no "No Sun found"); the automatic flip is greyed (it has no body to follow); FITS has no `OBJECT` unless the mount still points at the last named Go to |

**Choosing Deep sky does two more things for the camera.**

* **16-bit output** is switched on (with a notice) if the camera has it, and switched back when you choose another profile. If you switch it off yourself under Deep sky, your choice is kept. Nothing changes while something records or takes darks or flats, and the cooler is never touched.
* **Gain and offset** are never changed. A gain or offset that was last set under another profile (the Sun's, say) is pointed out: in **Equipment** under the camera, in the **Darks and flats** sheet, and as a warning in the plan's **Check** when a block leaves them to the camera. Set them, or press **Keep for Deep sky**.

What does not apply is **greyed, not hidden**, with the reason written under the control (a phone has no hover). The page lists the same controls in every profile, and the HTTP API refuses nothing: the profile adapts the screen and the headers, it is not a lock. One exception: the **Solve** icon on the rail is absent on the Sun profiles, which never have stars. The profile in use is named in the line under the picker on the Camera tab (with the optical setup in use), and the status API reports it as `status.profile` and the target as `status.target`.

The profile is never changed by itself. **Go to** the Moon (or a planet, or the Sun) while another profile is chosen shows a line with a button to switch.

## The meridian flip follows the target

The **automatic meridian flip** and the **flip assist** follow what the profile images: the Sun on the Sun profiles, the Moon on the Moon profile (it crosses the meridian about 50 minutes later each day, and the time shown is computed at the Moon's own rate), the planet you last used **Go to** on for the Planet profile (until you have gone to one, the flip is greyed and says so). After the mount has turned over, the tracking rate is put back to the target's (solar, lunar or sidereal), not always solar. The recorded position names its target, so *Restore after a manual flip* keeps working if you change the profile in between. Re-centring needs the target in the picture (the Moon disc, or the planet found by the planet locator) and a calibration. The image still turns by about 180 degrees after a flip: recalibrate if you were guiding.

## A telescope carries its profile

A saved [optical setup](more.md#optical-setup-your-telescopes) (a telescope with its reducer or Barlow) carries the profile it is used for: *Lunt LS50 + Barlow* with Sun, H-alpha, *C11 + reducer* with Moon. Applying the setup switches the profile along with the focal length, so changing telescope is one step. It still never moves the mount or starts anything, and you can change the profile afterwards by hand: the setup then shows as *modified* until you revert it (or save the new values over it with Edit in Manage...). A setup saved with *Keep the current profile* leaves the profile alone.

## Moon or planets with a colour camera

Use **Colour** (Camera tab) set to **Manual** or **Off** for a planet, because Auto makes the bright part neutral. Use *Frame size* to crop to the planet for frame rate. The recording is the raw mosaic, either kept as **SER video** (which AutoStakkert, PIPP and Siril debayer and stack) or stacked here as colour under *After each burst* ([Stacking](stacking.md#colour-cameras): three planes, not white balanced). The live view is a half-resolution preview.

### Tracking a planet

With the Planet profile the engine looks for the brightest small disc on a dark sky, marks it, and **Planet centroid** (Track tab) follows its centre. It needs the planet to stand out clearly (about 8 times the sky noise and half a percent of full scale above the sky) and to be at least a few pixels across; a star or a hot pixel is rejected, and a disc larger than a tenth of the frame is not a planet (use Disc edge or Feature). Seeing moves a small planet by several pixels, so the one model of where the target is accepts steps of up to 8 pixels for this profile, however small the planet. Put the planet in the frame with the slew pad first; the tracker only searches near where the planet last was, so a bright moon or star elsewhere cannot take over.

The [Darks and flats](record.md#darks-and-flats) line starts with the **flat skipped** on the Planet profile (a small disc rarely shows dust shadows; *Take a flat after all* undoes it with one tap), and its dark should be taken in the same region of the sensor. The other profiles start with every step to do.

For the planet, *clipping* means the brightest part of the picture reaches full scale (the mean and the saturated fraction cannot see a planet that is a tenth of a percent of the frame), and the auto-stretch is set by that brightest part so the planet is not blown out.

### The Moon with a phase

The Moon's bright edge is found well when it is nearly full. With a terminator the detector takes the **lit part** for the disc: the marked centre moves toward the lit side and the circle is smaller than the Moon. That is why the Moon profile explains that the terminator is not used. Hold a crescent or quarter Moon by hand or with **Feature** on a crater.

What is not there yet, from the [proposal](../project/proposal-use-profiles.md): per-channel levels, the dead band in arcseconds, and recording defaults (frames, seconds) per profile. Nothing in this section has been tried on a real Moon or planet yet, only on the simulators.
