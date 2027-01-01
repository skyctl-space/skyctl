# Frame tags

A frame that was taken while something was off carries a **tag**. Raw data is the product: a doubtful frame is kept and tagged, never dropped, and nothing is left out unless you ask for it. The tags say what to look at when a stack looks wrong, and a stacker can leave tagged frames out by choice.

## Where a tag is

* **In the FITS header**, in the card `SKYFLAGS`: a comma list of the tags, with no spaces, for example `SKYFLAGS= 'focus_suspect,tracking_gap'`. A frame with nothing wrong has no such card. The card's name is eight characters, the most FITS allows. A list too long for one card continues on `CONTINUE` cards (the long-string convention: the text ends with `&`), which a program that does not know it reads as unknown cards.
* **In the run journal**, on the frame's `frame_accepted` line, as `flags` (a list). It is read back from the file, so the journal and the file never disagree. A level tag that is switched on or off also has a `tag` line (`{"tag": "focus_suspect", "on": true}`).
* SER recordings have no header per frame: a night run writes FITS, and only FITS carries tags.

## The tags

| Tag | What it says | Kind | Switched on | Switched off |
|---|---|---|---|---|
| `focus_suspect` | The last autofocus failed, twice (the second try is 60 s after the first), so the frames are at a focus nobody checked | level | both tries failed | the next autofocus that works, or the run's end |
| `pointing_unverified` | A flip or a target's centring could not be confirmed by a solve: the frames are at the Go to's aim | level | the re-centre failed | the next re-centre that works |
| `tracking_gap` | The mount was seen not tracking for 2 seconds or more during the frame, and tracking came back before the run gave up (8 seconds ends the run, `tracking_lost`); the frame is probably trailed | once | seen during the exposure | belongs to that frame |
| `unguided` | The run guides and the guider had no lock while the frame was exposed (no stars, calibrating, no guider) | once | seen during the exposure | belongs to that frame |
| `guide_snr_low` | The guider was locked on a faint star (its signal to noise under the guider's own minimum, 6): its corrections for that frame were poor | once | seen during the exposure | belongs to that frame |
| `mount_unknown` | The link to the mount was down during the frame: where it points and whether it tracks is not known | once | seen during the exposure | belongs to that frame |
| `cooler_off_target` | The cooler is on and the sensor is more than 1 degree from its target | once | seen during the exposure | belongs to that frame |

A **once** tag is looked for four times a second while a frame is exposed and is written with that frame (and the next, if it is raised in the last moment before the first is written: the writer reads the tags when it writes the file, within a fraction of a second of the end of the exposure). A **level** tag stays on for every frame until it is switched off. Tags are cleared when a run begins and when it ends, so a frame taken by hand afterwards carries none.

The tags the design names and nothing raises yet: `guide_suspect` (a frame whose own stars are trailed), `guide_camera_lost`. They will use the same card.

## Leaving tagged frames out

Nothing is left out by default. The live stack ([`POST /api/live-stack/start`](api.md)) takes `skip_tagged: true`: a frame with any tag is not added to the stack (the file stays on the drive), and `status.live_stack.frames_skipped_tagged` counts them. The page has no switch for it yet.

## Reading the tags

```sh
grep -a -o "SKYFLAGS= '[^']*'" frame_000012.fits
```

or in Python, with astropy: `fits.getheader(path).get("SKYFLAGS", "")`, whose value is the comma list (astropy joins the `CONTINUE` cards).
