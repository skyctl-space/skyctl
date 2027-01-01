# Sky ideas: design step (2026-12-31)

Mockups and design notes for the issues approved on 2026-12-31: skyctl [#1387](https://github.com/skyctl-space/skyctl/issues/1387) (night strip), [#1388](https://github.com/skyctl-space/skyctl/issues/1388) (where to look), [#1389](https://github.com/skyctl-space/skyctl/issues/1389) (coming up), [#1390](https://github.com/skyctl-space/skyctl/issues/1390) (terminator), [#1391](https://github.com/skyctl-space/skyctl/issues/1391) (sky darkness) and skyview [#87](https://github.com/skyctl-space/skyview/issues/87) (lower detail on a slow device). Nothing here is product code, and nothing is built until the owner approves these pictures.

The ideas come from the MIT-licensed project [roofless](https://github.com/SeeSharpist/roofless). We used ideas only: none of its code, data or pictures.

**How these were made.** The pages are static, self-contained HTML in the approved language: [DESIGN.md](../../../DESIGN.md), the tokens and parts of [deep-sky/visual](../deep-sky/visual/), and the Targets page of [deep-sky/planning](../deep-sky/planning/). `gen.py` runs the planning generator's helpers and draws every page from them (`python3 gen.py`). `shots.mjs` renders `shots/` (`PLAYWRIGHT_BROWSERS_PATH=<dir> node shots.mjs <path to web/>`).
- Deep sky is drawn at iPad landscape (1180 x 820). The solar and planetary Sky sheet is drawn at phone size (390 x 844), and Settings at 1180 x 780.
- Every shot also exists in the strict red theme (`*-red.png`). The new parts have no pixel with green or blue above 8. What is left over comes from the approved parts these pages reuse: the object card's thumbnail and the old night strip shown for comparison on page 01.
- Dates, times, sky positions and Moon phases are **illustrative, not computed**.
- Not checked: a real iPad or Safari, the day theme, long translations.

Open `index.html`. Each page ends with its own notes.

## #1387 The sky map's time as a night strip (`01-night-strip`)

**Design.** The map's time slider becomes the **sky strip**. It is the approved `NightStrip` with these additions:
- the sky's tones, from the Sun's altitude every 10 minutes (day, civil, nautical, astronomical, dark);
- the Moon's altitude as a line;
- dots on top for sunset, dark, Moonrise and Moonset, and the selected object's highest point;
- a handle that is the map's time;
- a white line for now.

On deep sky, the night's targets are thin bars in their colours along the foot. It sits where the slider is today: at the foot of Targets > Sky, and over the solar Sky sheet's map. The keyboard works like a slider: arrows step 10 minutes (one hour with Shift), Home and End jump to dusk and dawn, Page Up and Page Down go one night back or forward.

| Shot | What |
|---|---|
| `shots/01-night-strip-1.png` (`-red`) | Deep sky, Targets, Sky, with the strip |
| `shots/01-night-strip-2.png` | The strip enlarged, with a legend |
| `shots/01-night-strip-3.png` | The Sun profiles' day strip, and the approved strip for comparison |
| `shots/01-night-strip-4.png`, `-5.png` | Phone: Moon or planet profile (noon to noon); Sun profile (the day) |

**Decisions for the owner**
1. **One component**: the Monitor's and the Night's strips take the sky tones too, so every strip reads the same. *Recommended: yes.* Alternative: only the map's strip gets them, and the others stay a flat gradient.
2. **Axis.** *Recommended:*
   - deep sky: the same axis as the List and Night (sunset less 15 minutes to sunrise plus 15), so that every strip lines up;
   - Sky sheet, night profiles (Moon, planet, other): noon to noon;
   - Sun profiles: midnight to midnight, with the **Sun's** altitude as the line.

   Alternative: noon to noon on every profile.
3. **Date control.** *Recommended:* on deep sky, the toolbar's night picker sets the date and the strip has none of its own. On the Sky sheet, ‹ › step a day; this replaces today's three-day scrub. Alternative: keep the three-day scrub and draw it in sky tones.
4. **The five sky tones** (`--sky-day` to `--sky-dark`, blue-grey) are colours of the picture, like the map's own, not UI tokens. They get red-theme overrides as luminance in red. *Recommended: accept them as picture colours.* Alternative: use only the existing grey-violet of the night clock.
5. **Server.** `/api/sky/night` adds the Moon's altitude (and on the Sun profiles the Sun's) every 10 minutes. This is a small change, and it touches the golden API shapes.

## #1388 Where to look, in words (`02-where-to-look`)

**Design.** One line on the object card: a 44 px dial (north up, an arrow for the direction) and a sentence such as *"East-south-east, about three fists up"*, with the azimuth and altitude in degrees under it. It goes under the picture on deep sky's card and under the name on the Sky sheet's card. It follows the map's time when the strip is moved (*"At 23:40 on the map's time"*), and otherwise uses now. Special cases:
- low: "under one fist", with a note about trees and roofs;
- nearly overhead;
- below the horizon: the rise time and its direction.

| Shot | What |
|---|---|
| `shots/02-where-to-look-1.png` (`-red`) | Deep-sky card, now |
| `shots/02-where-to-look-2.png` | The map's time moved to 23:40 |
| `shots/02-where-to-look-3.png` | Phone, Sky sheet card |
| `shots/02-where-to-look-4.png` | Low, overhead, down |

**Decisions for the owner**
1. **Units.** *Recommended:* fists (one fist is about 10 degrees, minimum one, over 80 degrees "nearly overhead"), with the degrees always under them. Alternative: degrees only, in words ("34 degrees up").
2. **Directions.** *Recommended:* 16 points in the sentence (ESE). Alternative: 8, as the card's verdict line has today; that line loses its compass word in either case.
3. **Where.** *Recommended:* the object card only (deep sky and the Sky sheet), not the rows of Tonight. Alternative: a short form in the Tonight rows ("ESE, 3 fists"), which adds 20 more numbers to a list.
4. **i18n** (ADR 0053): one key per height band with `{direction}`, a `_one`/`_other` plural for fists, and 16 direction keys. No decision needed; this is the rule.

## #1389 Coming up in the sky (`03-coming-up`)

**Design.** A list of the next **eight weeks** of events.
- **Deep sky:** it sits in the night picker beside the month, which already shows the Moon per evening; a dot marks a day with an event.
- **Sky sheet:** it sits in the Solar system tab, under the bodies.

A tap sets the night (deep sky ranks for it) or the map's date and time, and a chip on the map says what is shown, with a way back. Go to stays greyed while the map shows another date, with its reason.

| Shot | What |
|---|---|
| `shots/03-coming-up-1.png` (`-red`) | The night picker, open |
| `shots/03-coming-up-2.png` | After a tap |
| `shots/03-coming-up-3.png` | Phone, planet profile |
| `shots/03-coming-up-4.png` | Phone, after a tap |

**In scope (first release):**
- the Moon's four phases;
- the Moon within 3 degrees of a bright planet;
- two planets within 1 degree;
- oppositions, Mars to Neptune;
- greatest elongations of Mercury and Venus;
- the peaks of eight major meteor showers (Quadrantids, Lyrids, Eta Aquariids, Southern Delta Aquariids, Perseids, Orionids, Leonids, Geminids), from a small static table of our own: peak dates by solar longitude and rates as published facts from the International Meteor Organization's calendar (owner's decision of 2026-12-31: the IAU Meteor Data Center's pages could not be fetched, so the IMO calendar is the source; NOTICE.md credits it);
- lunar and solar eclipses, dates only. Each links to the eclipse work of #141 and duplicates nothing there.

**Out of scope:** equinoxes and solstices, perigee Moons, occultations, comets, satellites.

An event that cannot be seen from the site (below the horizon, or an eclipse whose path misses it) is shown dimmed, with its reason. New route: `GET /api/sky/events?from=&days=` (tag `read`), cached per night like Tonight.

**Decisions for the owner**
1. **Where.** *Recommended:* the deep-sky night picker plus the Sky sheet's Solar system tab. Alternatives:
   - a chip on the map ("Coming up: 3"), which is one more chip to keep in place under ADR 0022;
   - a Coming-up card on deep sky's Targets List.
2. **Horizon.** *Recommended:* eight weeks, eight rows shown, the rest in the month view. Alternative: 12 months.
3. **The profile orders and filters, and never hides.** *Recommended:*
   - planet: planets first;
   - Moon: phases first;
   - Sun: eclipses first;
   - deep sky: new Moons and dark windows first;
   - meteor showers left out on the Sun and planet profiles, and the list says how to show them (ADR 0021).

   Alternative: the same list on every profile.
4. **What a tap does on the Sky sheet.** *Recommended:* it moves the map to that date and time; Go to is greyed until **Back**. Alternative: it only selects the body and keeps the map's time.

## #1390 Moon profile: on the terminator tonight (`04-moon-terminator`)

**Design.** A block in the Sky sheet's Solar system tab, under the Moon row. It is open on the Moon profile and folded to one line on the others (greyed with its reason, ADR 0021). It has:
- a small drawing of the Moon (north up) with the sunrise or sunset line and numbered marks;
- the five or six features nearest the line that are in good light now, best first. A feature counts as best when the line has passed it by 1 to 4 degrees of longitude: low Sun, long shadows.

It is computed from the Sun's **selenographic colongitude** (Meeus, chapter 53), using the Sun and Moon models the computer already has. It follows the strip's time, so tomorrow evening shows tomorrow's terminator.

| Shot | What |
|---|---|
| `shots/04-moon-terminator-1.png` (`-red`) | Phone, Moon profile |
| `shots/04-moon-terminator-2.png` | Wider sheet, six features |
| `shots/04-moon-terminator-3.png` | Folded on another profile |

**Feature table: source and licence.** *Recommended:* the **Gazetteer of Planetary Nomenclature** (IAU Working Group for Planetary System Nomenclature, published by the USGS Astrogeology Science Center). For each feature it gives:
- the IAU name;
- the selenographic latitude and longitude;
- the diameter;
- the feature type.

It is a work of the US government (public domain), and the names are the IAU's. The plan:
- filter it down to some 300 features (craters of 40 km and more, plus every named mare, mons, montes, rupes and rima);
- credit it in NOTICE.md;
- write our own one-line descriptions for about 40 notable features.

Not recommended: the "Lunar 100" list (Sky & Telescope, a copyrighted selection), Wikipedia text (CC BY-SA, share-alike), and roofless's table (not ours to take, and it uses the Moon's age, which is less exact).

**Decisions for the owner**
1. **Source.** *Recommended:* the USGS gazetteer, as above. Alternative: a hand-made list of about 60 features with coordinates from the same gazetteer.
2. **Where.** *Recommended:* the Sky sheet block only for now. Alternatives, both later and both needing the picture's angle, scale and the Moon's libration:
   - labels on the live picture;
   - a chip on the Moon picture ("Terminator: Rupes Recta, Plato").
3. **Number of features.** *Recommended:* 5 on a phone and 6 on a wider sheet, best first, with tomorrow's first feature as the last row. Alternative: a fixed list of 8.

## #1391 Sky darkness refines Tonight's ranking (`05-sky-darkness`)

**Design.** A box-level setting with the site (ADR 0056), in Settings > Site and clock: **Sky darkness**, with five choices:
- Not set (the default);
- City;
- Suburb;
- Rural;
- Dark.

Each has a one-line description that a person can judge by eye. An optional SQM reading replaces the choice. First-time setup asks for it once after the site, and the question can be skipped. Targets' ranking line names the sky (*"ranked for a 99 % Moon and a suburb sky"*), and a row that the sky pushes down says *"faint, suburb"* in amber.

| Shot | What |
|---|---|
| `shots/05-sky-darkness-1.png` (`-red`) | Settings, Site and clock |
| `shots/05-sky-darkness-2.png` | Targets, List, with the ranking line |
| `shots/05-sky-darkness-3.png` | Phone |

**Levels and model**
- Each level is a zenith sky brightness in magnitudes per square arcsecond: City 18.0, Suburb 19.5, Rural 21.0, Dark 21.7. An SQM reading is used as given.
- An object's mean surface brightness comes from its catalogue magnitude and size: `SB = m + 2.5 log10(pi/4 * a * b)`, with the sizes in arcseconds. An object with no size counts as a point.
- The light-pollution penalty is `lp = s(kind) * clamp((SB - sky + 2) / 4, 0, 1) * 0.8`. Here `s(kind)` is the Moon penalty's own sensitivity table (`moon_sensitivity` in `skytonight.rs`: narrowband 0.3, clusters 0.5, broadband 1.0).
- The Moon's penalty and `lp` combine as two separate losses: `1 - (1 - moon)(1 - lp)`.
- With **Not set**, `lp = 0`, so the ranking is exactly today's. A test pins that.

**Decisions for the owner**
1. **Levels.** *Recommended:* four named levels plus Not set, and an optional SQM number. Alternatives:
   - the nine-level Bortle scale (more exact, but few people know their class);
   - SQM only.
2. **Ask during first-time setup?** *Recommended: yes, one skippable question after the site.* Alternative: Settings only.
3. **Show the effect.** *Recommended:* the ranking line plus "faint, {sky}" on a row whose penalty is over 0.5. Alternative: rank silently.
4. **Solar and planetary profiles are untouched**, because planets and the Moon are far brighter than any sky. *Recommended: yes.*

## skyview #87 The map lowers its detail on a slow device (`06-detail-hint`)

**Design.** This is a change in skyview's render loop. When 40 moving frames in a row take over 45 ms, the map:
- lowers its pixel ratio one step at a time (2, then 1.5, then 1);
- turns the costly effects off (glow, the full-resolution Milky Way picture).

After 5 seconds of fast frames at rest it steps back up. It never changes **what** is drawn (objects, labels, layers); that stays the job of today's slow mode. skyview emits `sky-detail`, and the app shows one chip at the top centre of the map: *"Drawn less finely to keep up on this device"*, with **Why** (the guide's slow-mode section) and a close button. The chip shows once per visit, and never together with slow mode's chip (slow mode's chip wins). Settings > Sky > Slow mode covers both: **Automatic** lets both happen, **Always** also starts at the lower detail, **Never** turns both off. Only its hint text changes.

| Shot | What |
|---|---|
| `shots/06-detail-hint-1.png` (`-red`) | iPad |
| `shots/06-detail-hint-2.png` | Phone |
| `shots/06-detail-hint-3.png` | Settings > Sky |

**Decisions for the owner**
1. **Hint.** *Recommended:* a chip, once per visit, that can be closed. Alternatives:
   - no hint at all (silent);
   - a line in Settings > Sky only.
2. **Thresholds.** *Recommended:* 40 frames over 45 ms to step down, 5 seconds fast at rest to step up, measured on a throttled Chromium (CPU 6x) and on Safari over plain HTTP before they are fixed.
3. **Control.** *Recommended:* Slow mode's three choices cover the new behaviour; there is no new setting. Alternative: a separate "Lower detail when slow" switch.

## Order of building (recommended)

1. skyview #87: small, and it makes the map usable where it struggles today.
2. #1388: small, card only.
3. #1387: the strip, with the server's altitude samples.
4. #1391: a setting plus the ranking, and a test that pins the unset ranking.
5. #1389: new route and list.
6. #1390: data table, licence, NOTICE.
