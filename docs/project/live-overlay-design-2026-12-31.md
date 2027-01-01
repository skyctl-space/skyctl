# Live overlay: names on the camera picture (design, 2026-12-31)

**Status: Approved as recommended by the owner (2026-12-31); building in the order of section 7.8 (Jupiter's moons first, then the Moon's features, Saturn, Mars).** Design, mockups and a simulator spike (pull request #1412, closed in favour of the real one). The owner's idea (2026-12-31): when the computer knows where the telescope points and how the picture lies on the sky, it can write names over the live picture: the Moon's features (the 307 IAU Gazetteer features of [#1397](https://github.com/skyctl-space/skyctl/pull/1397), `/api/sky/moon`, `crates/sky/src/moonterm.rs`), and beside a planet its moons when they are visible: Jupiter's four Galilean moons with their transits and shadows, Saturn's brighter moons and its rings' tilt, Mars' central meridian.

- Mockups: [mockups-live-overlay-2026-12-31/](mockups-live-overlay-2026-12-31/) (real simulator frames in the running app, night and red themes, phone and desktop; open `index.html`; the list is in section 9).
- Spike: draft pull request [#1412](https://github.com/skyctl-space/skyctl/pull/1412), off by default and not for merging (section 8): Jupiter's moons end to end on the simulators, with the ephemeris checked against JPL Horizons.

## 1. What it is, and what it must never be

**A display layer, like the Sun outline.** It is an SVG over the picture in the page, the same kind of thing as the tracking cross and the collimation rings today (`LiveView.tsx`, `CollimOverlay.tsx`).

It is **never**:

- **in a file.** Not in a SER or FITS frame, not in the MJPEG stream, not in a Snap or a stack. Raw data is the product (AGENTS.md); the overlay is drawn by the browser over an `<img>`, so a recording cannot contain it even by mistake. A test pins that the stream's bytes do not change when the layer is on.
- **an input to anything that acts.** The tracker, the guider, the coronagraph mask, a Go to, a flip, a plate solve, focus and the stacker's grading never read it. It reads the one model of the disc (`sunmodel.rs`, `status.sun`) and the orientation; nothing reads it back. "Never act on a single measurement" is kept trivially: the overlay does not act.
- **a measurement.** It names what is there to about a percent of the disc's radius (section 5). It does not say where a feature *is* to the pixel, and the guide says so.

## 2. Geometry

Every label is placed in three steps: **where on the body** (ephemeris), **where on the sky** (position angles), **where on the frame** (the disc model and the orientation).

### 2.1 The disc: the tracker's model, never a second one

The centre and the radius come from `status.sun` (the tracker's model, used for the Sun, the Moon and the planets alike). The overlay estimates nothing of its own. Consequences:

- **No disc, no labels.** Without a tracked disc (the tracker is off, lost, or the picture shows only part of the Moon with no limb), nothing is placed, and the chip says why ("Names need the disc in the picture: start tracking on the Track tab").
- **A Moon larger than the frame** is placed from the limb fit (`partial`), as the mask is today. With no limb in the frame at all (zoomed into a crater field) there is no centre, so there are no labels. This is a limit, and it is not faked.
- **The plate scale for the moons off the disc** comes from the same model: pixels per radian = the disc's radius in pixels over its angular radius from the ephemeris (`bodies::angular_radius_arcsec`). This is better than the optical setup's focal length and pixel size, because it is measured on this picture with this Barlow. The optics' scale (`skyctl_sky::setup::fov`) is the fallback only when the tracker has no radius.
- **Jupiter is flattened** (polar radius 0.935 of the equatorial one). The tracker fits a circle, about 3 % smaller than the equator. The overlay uses the equatorial radius for the moons and says nothing about it. The error is at most 3 % of a moon's distance, about 0.8 radius for Callisto, a few pixels. It is still inside the label's circle.

### 2.2 The orientation: where sky north is on the picture, and whether the picture is mirrored

Two numbers: the **position angle of the picture's top edge** (the convention of `/api/sky/framing` and the rotator) and the **parity** (normal, or mirrored by a diagonal, an odd number of mirrors, or a flip of the display). They come from these sources, in order, each marked in the answer (`orientation.source`):

1. **The guiding calibration** (`Calibration::primary_dir`, `secondary_dir`: the RA and Dec axes in pixels). The Dec axis is the north-south line; the calibration's pier side (ADR 0037) and the mount's axis conventions give which end is north; the handedness of the two axes (the sign of their cross product) gives the parity. This is the best source on a solar and planetary rig, because the guider calibrates anyway, and it follows a flip (the flipped calibration is saved turned over). Accuracy: the calibration's axes are good to about 1 degree. **Open question:** the sign conventions of "positive primary" and "positive secondary" per driver are not written down anywhere today, so each driver gets a simulator test and a hardware-checklist row before this source is trusted (decision 2).
2. **The rotator's sky angle** (`RotatorStatus::sky_pa_deg`, ADR 0045). It is exact once the person has synced the offset. It says nothing about parity, which is taken from 1, 4 or 5.
3. **The last plate solve** (`solve.rotation_deg`, and its parity). This is rare on the Moon and the planets, but exact when it exists (deep-sky users with a second camera, or a solve of the stars near a planet).
4. **The lit limb against the computed bright-limb position angle** (Moon: Meeus chapter 48, `chi`; Venus, Mercury and Mars the same way). The tracker already knows where the limb is lit. The direction from the disc's centre to the middle of the lit limb is a sky position angle the ephemeris gives. This fixes the rotation to a few degrees once the parity is known, but **only as a check**: it needs a phase far from full (over 10 % dark), and it is averaged over many frames (never one). When it disagrees with source 1, 2 or 3 by more than 10 degrees, the chip says "Names may be turned: check the orientation" and the layer dims. It never sets the orientation alone, because a flip of the display or a cloud edge would turn every name.
5. **A one-time answer from the person.** A small card (over the picture's foot on a desktop; in the panel under the picture on a phone, so the picture stays whole): "Which way is north?", with a compass the person turns with a finger until N points at a feature they know (the card names two easy ones, such as Mare Crisium and Tycho), and a **Mirrored** switch. It is kept per optical setup and pier side (the rotator's way of keeping an offset per serial number), and it is asked again only when the camera was turned (the calibration's "unchecked" signal, a rotator move) or after a flip without a calibration.

**While the orientation is unknown** the Moon gets **no labels** (a wrong name is worse than none), and the chip offers the card. A planet's moons are drawn **dimmed with "north assumed"**. The moons lie along the belts, so a wrong side is obvious at a glance, and the person can flip it with the Mirrored switch (decision 3).

### 2.3 Where on the body

| Body | What | Theory | Cost |
|---|---|---|---|
| **Moon** | the position angle of the axis `P`, the optical libration `l`, `b` (and the physical libration, under 0.04 degree) | Meeus chapter 53, the same Moon (ELP2000-82B) and Sun as `moonterm.rs`; the topocentric libration (the parallax adds up to 1 degree) | tens of microseconds |
| | each feature: orthographic projection of its selenographic latitude and longitude onto the disc `x = cos b sin(l - l0)`, `y = sin b cos b0 - cos b sin b0 cos(l - l0)`, visible when `cos c > 0` | | 307 features, a few microseconds |
| | lit or not: the Sun's height over the feature (`moonterm::sun_alt_deg`); dark features are not labelled, terminator ones come first | | |
| **Jupiter** | the four Galilean moons: `x`, `y` in Jupiter radii, in front of or behind the disc, eclipsed, and the shadow on the disc | Meeus chapter 44, low-accuracy method, seen from the Earth and from the Sun (**spike, measured** in section 5). Lieske's E5 (chapter 44's second method) or the IMCCE's L1 theory (published, free to use with credit) if transit times to the minute are wanted | 7 microseconds for all four, the pole and the states |
| | Jupiter's pole position angle `P` | IAU 2015 pole of Jupiter, taken to the equator of date with `apparent.rs` | inside the 7 µs |
| | the central meridian (System II), for a later Great Red Spot line | Meeus chapter 43 | |
| **Saturn** | Titan, Rhea, Tethys, Dione, Iapetus (and Enceladus and Mimas, rarely visible on a small picture, left out) | Meeus chapter 46 | small |
| | the rings: their tilt `B` and position angle `P`, drawn as a thin ellipse | Meeus chapter 45 | |
| **Mars** | the central meridian and the tilt of the pole, with the phase | Meeus chapter 42 | later |
| **Uranus, Neptune** | nothing in the first release (their moons are too faint for these cameras) | | |

**Which planet?** The `planet` profile does not say which. The server takes the body of the last Go to, else the planet nearest the mount's pointing (within 2 degrees), else the person picks it on the chip (decision 5).

### 2.4 Moons outside the frame, transits and shadows

- **Outside the frame:** an arrow on the picture's edge toward the moon, with its name and distance in Jupiter radii ("Callisto · 24 R ›"). This has to cope with the common case of a planetary camera whose frame holds only the disc and Io.
- **Transit:** a thin ring on the disc where the moon is, and its name with "(in front)". The moon itself is often invisible on the disc; the ring says where to look.
- **Shadow:** a small filled dot where the shadow falls, labelled "{moon}'s shadow". This is usually the most visible event on the disc.
- **Behind the disc, or eclipsed** in Jupiter's shadow: the name is dimmed at its place, with "(behind)" or "(in Jupiter's shadow)". A missing moon then has an explanation.
- **Timing chip** (Jupiter only): "Io's shadow on the disc until about 22:40". The times are marked "about", because the theory is good to about 1 minute for Io and about 20 for Callisto (decision 6).

## 3. The Great Red Spot

**Recommended: leave it out of the first release.** Its longitude drifts (by about 20 degrees a year in System II lately, and not smoothly), so any built-in value is wrong within months, and a label in the wrong place is worse than none. If the owner wants it later: a **manual longitude entry** (System II, with a link to where amateur observers publish the current value) and a line on the disc from the central meridian (Meeus chapter 43), labelled "GRS (your longitude, {date})", so that the person owns the number.

## 4. The interface

Mockups in section 9. The rules follow [ui-guidelines.md](ui-guidelines.md), [DESIGN.md](../../DESIGN.md), ADR 0021 (profiles), ADR 0022 (fixed screen, chips) and ADR 0053 (i18n).

- **Switch:** a row **Names on the picture** in the Display card, beside Disc edge and Disc centre. The card is where overlays are chosen today, and the rail's **Overlays** master switch hides it with all the others. The row has a **Few / More** choice (the density). It is not a new rail button (the rail is full) and not a setting in Settings (it is per session, like the Sun outline).
- **Per profile (ADR 0021):**
  - Moon profile: the features.
  - Planet profile: the moons (and later Saturn's rings and Mars' meridian).
  - Sun profiles, Other and Deep sky: the row is **greyed with its reason** ("Names are for the Moon and the planets: pick the Moon or Planet profile"). Nothing is hidden, and the API refuses nothing.
- **Chips (ADR 0022):** a chip appears only when something needs saying:
  - "North assumed: set it" (opens the card of 2.2.5);
  - "Names may be turned: check" (the limb check disagrees);
  - "Names need the disc in the picture";
  - Jupiter's timing chip.

  When all is well there is no chip: the names are the state.
- **Density and fading.**
  - **Moon:** at most 8 labels on a phone and 20 on a desktop at zoom 1. More appear as the person zooms in (the budget is per screen area, and the features are ranked by size and by the terminator). Terminator features (the `best` of `/api/sky/moon`) come first and are full strength. Lit features far from the terminator (flat light, little to see) are dimmed. Features on the dark side are not labelled. **Few** means terminator and maria only; **More** adds the large craters.
  - **Planet:** every moon that exists is drawn (at most 4 on Jupiter, 5 on Saturn).
- **Placement.**
  - The label sits beside its point with a 1 px leader. It never overlaps another label: the lower one moves a line down, and if there is no room the smaller feature is dropped.
  - **Labels avoid the disc's edge:** within 4 % of the radius of the limb, a label is pushed inward. On a planet, labels go outside the disc, away from it.
  - The text is **12 px at least, in screen pixels, at every zoom.** The spike drew in frame pixels, and its phone labels came out about 6 px (see `spike-phone.png`), which is why this is a rule. The text has a 3 px halo of the background colour so that it reads over the Moon's bright surface.
- **Themes:**
  - night: white ink (`--fg`) with a dark halo (`--bg`);
  - day: the same;
  - red: pure red ink `#ff0000` on a `#060000` halo (G = B = 0, as the red theme requires for the whole app).

  The markers are outlines, never filled colours, so nothing else is needed for the red theme.
- **Phone and desktop:** the same layer. On a phone the Few density is the default, and the labels follow the picture's zoom and pan.
- **During a recording:** the layer stays on if the person wants it. It is the page, and it cannot reach the file. The Display card row says so under the switch: "Drawn on the screen only: never in the recording". Nothing about the layer is greyed during a recording.
- **The tour and the glossary:** a glossary term "Names on the picture". No tour step (it is not a first-session control).
- **i18n:** feature and moon names are IAU names, the same in every language, and come from the server as data (they are not sentences). Every word around them is a key ("{name} (in front)", "{name}'s shadow", "{moon} · {radii} R").

## 5. Accuracy expected

| What | Error | On the picture |
|---|---|---|
| Galilean moons, Meeus 44 low accuracy (**spike, measured** against JPL Horizons, 40 cases 2026 to 2028) | Io 0.014, Europa 0.076, Ganymede 0.058, Callisto 0.140 Jupiter radii at worst | at 20 arcseconds of radius and 0.15 arcsecond a pixel: 2 (Io) to 19 (Callisto) pixels; inside the label's circle |
| The same, seen from the Sun (shadows, eclipses) | 0.014, 0.075, 0.057, 0.133 radii | the same |
| Jupiter's pole position angle (spike, against Horizons) | 0.014 degree | nothing visible |
| Transit and shadow times | about 1 minute (Io), 6 to 7 (Europa, Ganymede), 20 (Callisto) | "about" in the chip |
| Moon libration and axis (Meeus 53) | about 0.01 degree | nothing visible |
| **Orientation** (the dominant error) | about 1 degree from a guiding calibration; a few degrees from the lit limb | 1 degree at the limb of a 900 px Moon is 16 px: a label lands on its crater, but a 5 km craterlet could take its neighbour's name. Hence the label budget: only features of 20 km and more below zoom 2 |
| The disc model | a few pixels (the tracker's gates) | negligible |

## 6. Server and page: who computes what

- **The server** computes the body-frame geometry: each feature's or moon's offset **on the sky** in units of the disc's radius (east and north), its state (lit, terminator, transit, behind, eclipsed), shadows, the orientation with its source, and the planet's pole and rings. It is cheap (7 µs for Jupiter in the spike; the Moon's 307 projections are tens of microseconds), and it stays on the `sky` pool like the other sky routes.
- **The page** turns those offsets into frame pixels **on every render**, from the live `status.sun` (centre and radius) and the orientation: 8 to 40 affine placements, measured at 0.2 µs for Jupiter's 8 points. The labels therefore follow the disc between two answers of the server, and the status is not made bigger.
- **Route (recommended): `GET /api/overlay`** (tag `read`), asked **every 5 seconds** while the layer is on, and never while it is off. Jupiter's fastest moon moves about a pixel a minute on a typical planetary picture, and the Moon's terminator moves 0.5 degree an hour. Answer:

  ```
  {t, body, orientation {top_pa_deg, mirrored, north_deg, source, checked_by_limb},
   disc_note, features|moons [{name, kind, east_radii, north_radii, state, rank, shadow?}], rings?, chips [...]}
  ```

  **Not a field in the status:** the status is sent several times a second to every page and is pinned by its golden shape. The overlay is wanted by one page at a time, and rarely (decision 7).
- **Nothing in the engine.** The route reads the status (`st.engine.status.borrow()`), as `/api/sky/setup` does. It sends no command and touches no device.

## 7. Decisions for the owner

1. **Where it is switched on.** *Recommended:* a row in the Display card (Names on the picture, Few/More), with chips only for problems. Alternative: its own rail button, which is more visible but takes a place the rail does not have.
2. **Orientation sources and their order** (2.2). *Recommended:* guiding calibration, rotator, plate solve, then the person's one-time answer; the lit limb only ever checks. Each driver's axis signs are proven on the simulators and put on the hardware checklist before the calibration is trusted. Alternative: the person's answer only (simplest, always asked once per setup).
3. **Before the orientation is known.** *Recommended:* the Moon shows no labels; a planet's moons are drawn dimmed, marked "north assumed", with a Mirrored switch. Alternative: nothing at all until it is known.
4. **The Great Red Spot.** *Recommended:* leave it out. Alternative: a manual System II longitude entry and a labelled line.
5. **Which planet on the planet profile.** *Recommended:* the last Go to's body, else the planet within 2 degrees of the mount's pointing, else the person picks it on the chip. Alternative: always ask.
6. **Galilean theory.** *Recommended:* Meeus 44's low-accuracy method for the first release (names to a few pixels, transits "about" a minute to 20 minutes). Alternative: Lieske's E5 or L1 for timings to the minute (more code and tables, and L1 needs its credit).
7. **Server route or status field.** *Recommended:* `GET /api/overlay` every 5 s while the layer is on. Alternative: a field in the status (simpler for the page, heavier for everyone).
8. **Order of building.** *Recommended:*
   1. Jupiter's moons (the spike's path, with the arrows, transits, shadows and timing chip);
   2. the Moon's features (the geometry is the same, and the density rules are the new work);
   3. Saturn's moons and rings;
   4. Mars' meridian.

   Alternative: the Moon first (the features already exist, but it needs the orientation to be trusted, so decision 2 comes first).
9. **Saturn's rings as an orientation check.** Later, not in the first release: the ellipse of the rings (and Jupiter's belts) gives the picture's rotation modulo 180 degrees from the picture itself, as a second check like the lit limb. *Recommended: note it, build it only if source 1 turns out unreliable on real mounts.*

## 8. The spike (draft pull request, not merged)

The spike is on the branch `live-overlay-spike`, as **draft pull request [#1412](https://github.com/skyctl-space/skyctl/pull/1412) that is not meant to be merged**. Everything in it is off unless the server runs with `SKYCTL_DEV_OVERLAY=1` **and** the browser has `localStorage['skyctl.devOverlay'] = '1'`.

- `crates/sky/src/galilean.rs`: Meeus 44 seen from the Earth and from the Sun; the transit, behind, eclipsed and shadow states; Jupiter's pole angle.
- `crates/sky/src/overlay.rs`: from a sky offset to frame pixels for a top-edge position angle and a parity, and the edge arrows.
- `GET /api/overlay`: `404` `error.overlay.off` by default. It reads `status.sun` and the orientation (the query, then the rotator, then the plate solve, then north up, marked as such).
- `web/src/components/MoonsOverlay.tsx`: the layer, placed from `status.sun` on every render, with the labels stacked when two moons meet.
- `crates/sky/tests/galilean.rs`:
  - Meeus' example 44.a to 0.01 radius;
  - 40 JPL Horizons cases, seen from the Earth and from the Sun (`tests/fixtures/galilean-horizons.json`, made by `tools/gen_galilean_fixture.py`; check values only, nothing from Horizons is shipped or read at run time);
  - the depth against Horizons' distances;
  - two years of states and shadows;
  - the cost.

**Measured.**
- **Ephemeris:** as in section 5.
- **Cost:** 7.4 µs of computation per instant (release build, four moons with their states and shadows, and the pole). The route answers in 17 to 35 µs inside the server, measured on the simulators with tracking on. The page's placement is 0.2 µs per render.
- **Pipeline proven on the simulators:** the planet profile, the simulated planet tracked (`mode: planet`), the labels following the tracker's disc, an arrow for Callisto outside the frame, and Io and Ganymede close together with their labels stacked.
- **Found by the spike:**
  - labels sized in frame pixels are unreadable on a phone (hence the 12 px screen rule);
  - an arrow's label has to sit well inside the frame;
  - the simulator draws two fixed moon dots that the ephemeris of course does not match. A simulated scene whose moons follow the ephemeris is needed before the browser tests can check placement (part of build step 1).

## 9. Mockups

All of them are on real simulator frames (the simulated Moon at a waxing phase, and the simulated Jupiter), in the running app, with the layer drawn by `mockups-live-overlay-2026-12-31/overlay-mock.js`. The positions in the mockups are **illustrative**: the Moon's features are projected from their Gazetteer coordinates onto the simulator's featureless sphere, and Jupiter's moons are placed on the simulator's two dots, with a transit, a shadow and an arrow added to show those states.

| Picture | What |
|---|---|
| `o01-moon-desktop.png` (`-red`) | Moon, desktop: terminator features at full strength, the maria, the dimmed flat-lit craters, nothing on the dark side |
| `o02-moon-phone.png` (`-red`) | Moon, phone, Few: eight labels at 12 px, pushed in from the limb |
| `o03-jupiter-desktop.png` (`-red`) | Jupiter, desktop: Io and Europa named, Ganymede in transit with its shadow, Callisto's arrow, the timing chip |
| `o04-jupiter-phone.png` (`-red`) | Jupiter, phone |
| `o05-north-chip-phone.png`, `o05-north-phone.png` | The orientation is not known: the moons dimmed with the "North assumed" chip; the one-time card it opens (compass, Mirrored), in the panel under the picture |
| `o06-controls-moon.png`, `o06-controls-sun.png` | The Display card's row: on (Few/More) with the recording note; greyed on the Sun profile with its reason |
| `spike-desktop.png`, `spike-phone.png`, `spike-desktop-red.png` | The spike itself, computed positions, running on the simulators |
