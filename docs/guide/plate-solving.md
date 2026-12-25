# Plate solving: where is the telescope really pointing?

*Not in the experimental Windows app ([what is supported](windows.md#features)).*

A Go to sends the mount to a position it computes from its own model, and the model is only as good as the polar alignment and the last sync. **Plate solving** checks the result against the sky itself: it takes the picture on the screen, recognises the stars in it, and works out exactly where the telescope points. SkyCtl then tells you how far the mount is from that, and you decide what to do: **Sync** the mount to the real position, or **Sync and go to** the Moon or a planet.

Nothing moves by itself. The **Solve** icon in the rail is there for the Moon, Planet and Other profiles (the Sun has no stars to solve with, and it has its own sync).

!!! note "Status"
    Built on the simulators and tested against synthetic star fields made from real star positions; not yet tried under a real sky. The first real test is in the [hardware checklist](../project/hardware-checklist.md).

## What it needs

1. **The solver program**, `solve-field` from astrometry.net (free, BSD licensed). The SkyCtl package recommends it, so `sudo apt install skyctl` brings it in on Debian and Ubuntu; otherwise `sudo apt install astrometry.net`.
2. **Index files**: the star patterns it matches against. They are big, and the longer your focal length the more you need, because a long focal length sees a small piece of sky. SkyCtl downloads them for you in the background, from *More, Plate solving*.
3. **Stars in the picture.** Take a **long exposure**, 5 to 30 seconds, with the gain up: the live view at video exposures shows no stars. Aim at a part of the sky with some stars, not at the Moon's glare.

## Choose how much to install

In *More, Plate solving* give two numbers:

- **Longest focal length (mm)**, with any Barlow: it sets the smallest picture you will solve (a 2800 mm telescope with the ASI533 sees about 14 arcminutes, 6000 mm about 6.5).
- **Storage for index files (GB)**: the most the files may take.

It shows the picture size, the bands of index files that come to, what they take, and tells you if the storage limit leaves out bands that would help. **Download the index files** starts the download in the background. It:

- fetches one file at a time and **continues where it stopped** (after a lost network, a restart of the program or of the computer);
- **pauses while a recording runs**, so it never competes with the disk or the network;
- stops with a message if the disk would be left with less than 2 GB free;
- skips what is already installed, so choosing a bigger limit later only fetches the difference.

| Longest focal length (ASI533) | Picture | Index files that matter | Size |
|---|---|---|---|
| 1000 mm | 39′ | wide bands | under 1 GB |
| 2800 mm | 14′ | 4202 to 4205 (4201 helps) | 10 GB (19 GB) |
| 6000 mm | 6.5′ | 4201 to 4203 (4200 helps) | 17 GB (31 GB) |

The numbers are for the whole sky; you cannot see the part below your horizon, so more is downloaded than any one night uses. The files are in the `astrometry` folder next to the settings file.

## What to expect at a long focal length

**A picture under about 10 arcminutes** (4125 mm on an ASI533 is 9.4′) rarely solves, because so few stars fit: the card says so before you press Solve (take the multiplier off, or use a longer still exposure). When a solve fails for lack of stars, the message says how many stars were detected and that about 10 are needed, and the search over the whole sky (which can take up to 120 s) is skipped when that cannot work: fewer than 5 stars, or a small field with fewer than 10. With a small field and enough stars it is shortened to 30 s.

The limit is the **stars in the picture**, not the program. Tested on the Pi with synthetic pictures made from real Gaia star positions (a 5 to 30 second exposure, with and without Moon glow), each solve took about 2 seconds and landed within an arcsecond:

- **2800 mm (14′):** solved everything, including a sparse patch of sky away from the Milky Way with only 18 stars detected.
- **6000 mm (6.5′):** solved everywhere in the Milky Way region, and **failed in the sparse patch** (only about twenty catalogue stars in the whole picture). Point at a richer part of the sky for the solve, sync there, then go to the object.

A first real sky at about 6500 mm (the edge of M42, a 6 arcminute picture) did not solve, and the reason is the same: the picture held only 6 stars that the star catalogue also lists, 2 of them bright. The solver needs about **8 or more stars** that it can match; with 6 it fails even when every one of them is measured exactly. What can be done about it:

- **Aim at a richer field** for the solve, as above, and sync there. A 6 arcminute picture far from the Milky Way holds only 1 to 4 stars down to magnitude 12 to 13 (about what a 5 to 30 second exposure shows), too few to solve.
- **Lengthen the exposure** (10 to 30 seconds, the gain so that the sky background stays well below the bright stars' saturation) or take a few and use the best: the picture above had 6 stars in 5 seconds and about 14 in the sum of eight.
- **A shorter focal length for the solve**: with a focal reducer or without the Barlow the picture is 2 to 3 times wider and holds 4 to 10 times the stars. Sync with that, then put the Barlow back.
- A bright star in the picture does not help by itself: the quads the solver matches need four stars close together.

SkyCtl's own star finder helps with one thing: at a long focal length the stars are 8 to 14 pixels wide, and the sensor has fixed bright spots (hot pixels, 2 to 3 pixels wide) that `solve-field` ranks among the best stars. The solver is therefore first given a list of the stars found here, without anything much narrower than the brightest stars, and looks at the picture itself only if that list does not solve (see [the M42 note](../project/2026-12-07-plate-solve-m42-6500mm.md)).

## Using it

1. Point near the target, choose **Still** beside the record button (5 to 30 seconds), and press **Expose**: one picture with stars.
2. Tap **Plate solve** on the picture. Choose **Solve**. After a few seconds the card says where the picture points and how far the mount is from that.
3. **Sync** tells the mount where it really is (a confirmation says by how much its model changes; it moves nothing). **Sync and go to the Moon** (or a planet, chosen in the list) does that, then a Go to: the mount **moves**, and the confirmation says so.

While it solves, the card counts the seconds against the limit (for example *Solving… 12 s of 120 s*) and has a **Cancel** button that stops the solver at once. A cancelled solve says *Cancelled* and is not a failure; press **Solve** to try again (a longer exposure, or the focal length checked). In **Video** mode the **Solve** button is greyed with the reason written under it: the live picture is a short exposure that rarely shows enough stars, so choose **Still** and press **Expose** first.

The solver is given what the app knows and not more than it is worth. The **scale range** comes from the optical setup (focal length, pixel size, binning; a colour camera's picture is solved at half size, so the range is for twice the arcseconds per pixel), plus or minus 15 percent, and when an earlier plate solve measured the scale that is covered too. The **position** is where the mount says it points, but only as a first guess: a mount without absolute encoders can be several degrees off after a Go to, which is exactly when you need a solve. So the search around the mount (5 degrees) is given a short first pass of 18 seconds when the scale is known (a mount that is far off never answers, and waiting longer only delays the next step), and the card says so: *Looking near where the mount points (up to 18 s, then over the whole sky with the scale)*. Then comes *Looking over the whole sky with the scale* with the rest of the 120 seconds: quick, because the scale narrows the search to a few index files (a few seconds in a case where the mount was 72 degrees off). When the optical setup is not known (or you ticked the box below) there is no scale and no short first pass, so the radius is widened first (*Looking wider around where the mount points*, 25 degrees) and then the whole sky (*Looking over the whole sky*, slow). Cancel works at every step.

When the answer is a degree or more from the mount, the card says it plainly, for example *Solved in 6 s: the mount is 6.0° from where it believes it points*, and still offers **Sync** and **Sync and go to**: that is the correction a lost mount needs. If none of the searches solves, the failure says that both searches failed and that the mount's reported position may be far off (the likely cause for a mount without absolute encoders that another program or a hand moved), and what to do: point the telescope roughly at the target and Sync, or set the position by hand. When the mount was synced a moment ago (and has not moved far since), the message does not blame its position: it says both searches ran, how many stars were found, and that a crowded field (the core of a cluster) or soft stars can fail even with the right position, and suggests a field next to it with fewer, sharper stars or a check of the focus. After the mount reconnects (a power cycle, a cable) a notice says that tracking is off: turn it on before you solve, or the stars trail in a long exposure. The `plate_solve` events (`GET /api/debug/events`) name what each solve was given: the camera's model, the optical setup, the scale range, and the kind of search.

A solution is good for 15 minutes and only while the mount has not moved since the picture was taken. After a sync, solve again before the next one.

If it fails, the card says why: *only N stars* (lengthen the exposure), *did not match* (check the focal length in the optical setup, and that the index files for this picture size are installed), or no answer in two minutes (after looking near the mount and then over the whole sky).

## The mount's coordinate epoch

Every solve is logged as a `plate_solve` event with the offset **read two ways**: `offset_arcmin` (the mount's reading taken as the equinox of date, how the app and most mounts use it) and `offset_arcmin_if_mount_is_j2000`. The offset the card reports is computed like with like: the solver's J2000 centre is brought to the equinox of date (precession, about 22 arcminutes in 2026: roughly 1.5 minutes of right ascension and 8 arcminutes of declination at 9h52m +19°) before it is compared with the mount's reading, and the hint given to the solver is the mount's reading brought back to J2000. A few solves with a good polar alignment tell which one the mount uses: the right one is small; the wrong one is about 22 arcminutes today. This is how an unknown epoch (the ZWO and iOptron documents do not say) can finally be measured.

## Limits

- **Binning** (*Camera, Frame size*) gives the solver more light per pixel: use it at a long focal length. A one-shot-colour picture that is not binned is added up in 2×2 blocks for the solver anyway.
- The solver needs the optical setup (focal length and pixel size) to know the picture's scale; without it the search has no scale range and is slower.
- Only astrometry.net is supported.

## If you do not know the focal length (or it is wrong)

Tick **Solve without the focal length** on the Plate solve card. The solver is then given no scale at all and finds it from the stars (slower, and the index files you downloaded must cover the picture: they do as long as the real focal length is no longer than the maximum you set in More, Plate solving). Every solve, blind or not, reports the picture's scale in arcseconds per pixel (a colour camera's mosaic is solved in 2×2 blocks and the scale is given for the picture itself), and from it the **effective focal length** the telescope really has.

That is offered as a correction in the same way the size of the Sun or Moon in the picture offers one: in More, Optical setup and under the solve's result, *Use measured 0.55×* (the Barlow or reducer factor on the focal length you entered) or *Set the focal length to 1551 mm*. With no focal length entered it offers to set the effective focal length. When the stars and the setup agree it says *Barlow/reducer matches the stars in the plate solve*. If a solve has measured the scale it is preferred to the size of a disc (it needs none, and it is more exact); the measurement is kept per pixel of the sensor, so changing the binning does not spoil it, and it is forgotten when another camera is opened.

## What goes into the saved picture

When you press **Save** after a plate solve of the same picture (Still mode: Expose, Solve, Save), the FITS file carries the solution: the standard **WCS** cards (`CTYPE1/2 RA---TAN / DEC--TAN`, `CRVAL`, `CRPIX`, `CD`, `EQUINOX 2000`) so that other programs (PixInsight, Siril, DS9, astrometry tools) know where every pixel points, plus `COMMENT` lines saying what was measured and what the mount said: the solved centre (equinox of date), the position the mount reported, how far apart they were, and how many stars the solver used. The WCS is of the saved file's own pixels (a colour camera's mosaic is solved in 2x2 blocks; the solution is scaled back). A picture that was not solved, or was solved and then replaced by a newer exposure, is saved without them; a simulated solve has no WCS, only the comments.
