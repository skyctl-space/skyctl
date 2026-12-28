# Collimation aid: design and mockups (2026-12-28)

**Status: design approved by the owner on 2026-12-28 (decisions in section 8); nothing here is built.** The idea is [issue #562](https://github.com/skyctl-space/skyctl/issues/562) by phil1789: a defocused star averaged over a short fast video, two circle fits, and a live arrow from the disc's centre to the secondary shadow's. The owner's emphasis (2026-12-28): *"One of the harder things with collimation is knowing what screw to turn."* So this design is built around **naming the screw, the direction and the amount**, with the arrow as the fallback.

Mockups: [mockups-collimation-2026-12-28/](mockups-collimation-2026-12-28/) (HTML and PNG; `gen.py` writes the HTML from the focus mockups' helpers and tokens, `render.mjs` the PNG).

| Picture | What it shows |
|---|---|
| [c01-phone-start.png](mockups-collimation-2026-12-28/c01-phone-start.png) | A: start, the defocus hint on a boiling single frame. B: the ring at a good size, averaged, both fits, the first number |
| [c02-phone-teach.png](mockups-collimation-2026-12-28/c02-phone-teach.png) | C to F: teach the screws (mark them with tape, turn A, turn B, learned) |
| [c03-phone-live.png](mockups-collimation-2026-12-28/c03-phone-live.png) | G: "Turn B a quarter turn clockwise, 4.2 → 1.1 %". H: the turn checked, the next one. I: the star drifted off the axis (an SCT) |
| [c04-phone-done.png](mockups-collimation-2026-12-28/c04-phone-done.png) | J: done, before and after, saved, the lock check. K: measure only, the arrow and a guessed one on the tube |
| [c05-states.png](mockups-collimation-2026-12-28/c05-states.png) | L: the Focus tab row in each case (greyed on the Sun profiles and during a recording), the status-bar messages |
| [c06-desktop.png](mockups-collimation-2026-12-28/c06-desktop.png) | M: desktop, the live view |
| [c07-phone-sides.png](mockups-collimation-2026-12-28/c07-phone-sides.png) | N: the type question and the RC as measure only. O: a Newtonian's check on the other side of focus. P: the average is not near zero (back to the first side), and a ring of the wrong size (decisions 12 to 15) |

## 1. What collimation adjusts (research, and the assumptions taken)

| Telescope | What the star test adjusts | Screws | Notes |
|---|---|---|---|
| **Newtonian** | the **primary** (the secondary is set by day with a laser or a Cheshire, as #562 says: this is the fine step) | three collimation knobs at 120° on the back of the primary cell, with three **locking** screws between them; some cells are push-pull (six) | loosen the locks first, tighten them at the end, and that can move the mirror; on a star "it may be necessary to move at least two" screws |
| **Schmidt-Cassegrain** | the **secondary** (the primary has no adjustment) | three screws on the secondary's housing at the front | turns of a tenth of a turn at most; the star moves when a screw is turned and must be re-centred, since off the axis the reading lies; never loosen all three |
| **Refractor** | usually nothing (some lens cells have push-pull screws) | none, or a maker-specific cell | the measure still says whether the cone is tilted; no screw names are offered |
| **Maksutov** | maker-specific (some have push-pull screws on the back) | varies | measure only (owner, decision 7) |

Sources: Sky at Night, [How to collimate a Newtonian telescope](https://www.skyatnightmagazine.com/diy/how-to-collimate-a-newtonian-telescope) and [How to collimate a Schmidt-Cassegrain](https://www.skyatnightmagazine.com/advice/how-to-collimate-your-telescope); Astronomy, [How to collimate your telescope](https://www.astronomy.com/observing/how-to-collimate-your-telescope/); Celestron, [How do I collimate my telescope by using the stars?](https://celestron.com/blogs/knowledgebase/how-do-i-collimate-my-telescope-by-using-the-stars-1), [SCT and EdgeHD collimation guide](https://www.celestron.com/blogs/knowledgebase/sct-edgehd-collimation-guide), [How do I collimate my SCT?](https://www.celestron.com/blogs/knowledgebase/how-do-i-collimate-my-schmidt-cassegrain-telescope-sct); Starizona, [Collimating a Schmidt-Cassegrain](https://starizona.com/blogs/tutorials/collimating-a-schmidt-cassegrain); the Orion and Meade manuals on ManualsLib (three collimation screws and three locks; the secondary's three tilt screws).

None of these sources gives a rule from "where the shadow is" to "which screw, which way" that holds on every rig, and that is the point: the picture is turned and maybe mirrored against the tube by the camera's angle in its holder, a diagonal or a mirror in the train, and the side of focus. So **the screws' effect is learned on the person's own rig** (section 4), and a rule of thumb is offered only as a marked guess (section 5).

**Assumptions:** the type of telescope is the optical setup's (`setups.rs`, `DRAWING_TYPES`: refractor, sct, maksutov, newtonian), which decides the drawing of the tube end and the default (Newtonian: the primary, three knobs and three locks; SCT: the secondary, three screws). Right-hand threads: clockwise as seen from the screw's head tightens. The screws sit at about 120°; the app does not need to know at which angles, because it learns them.

## 2. Where it lives

**A row "Collimation" on the Focus tab, under Find focus and Refocus and above Setup** (a task, not a setting), opening collimation mode in the same tab. While it runs the Focus tab leads with its block (like Find focus's progress block), the picture shows the averaged ring and its overlays, and a chip says it on every tab.

- **Why the Focus tab:** collimation is done with the focuser (the defocus), on the same picture and in the same step of a session, before the first focus. The Focus tab is where a person already is when they turn knobs by hand. A rail card would hide most of a phone's picture, which is the thing being judged, and the rail is already full (ui-guidelines: "a new rail button is not free"). The tab panel has the room for one big instruction and a tube drawing.
- **Profiles (ADR 0021):** available on Planet, Moon, Deep sky and Other; on the **Sun profiles the row is greyed with its reason** written under it ("Collimation measures a defocused star. Pick the Planet, Moon, Deep sky or Other profile (More › Profile) to use it"), never hidden. The API refuses nothing because of the profile.
- **During a recording:** greyed with its reason (it takes the camera for its own fast video). The other way round, **Start is greyed while collimation runs**, with "End collimation first" (decision 11).
- **No mount and no focuser needed.** A manual focuser and an untracked mount work: the defocus hint is words and a size, the star is followed in the window by the per-frame recentring, and "re-centre" says to nudge by hand when there is no mount. With a mount the warning offers the slew pad; a "Defocus to 120 px" button for a motorised focuser comes later (decision 5).
- **Fixed screen (ADR 0022):** nothing moves the controls. "Star off the axis", "defocus more" and "collimated" are chips on the picture and status-bar messages; the panel's block keeps its place and changes content.

## 3. The flow and its states

```
Focus tab › Collimation row
   → Start (A, B): find the star, defocus hint, averaged ring, the first number
        → Teach the screws (C to F)        → Live: next turn (G, H) ⇄ off the axis (I) → Done (J) → End collimation
        → Measure only (K): arrow + guess  → Teach the screws instead, or Done / End
```

| State | Panel leads with | Picture | Chip / status bar |
|---|---|---|---|
| **Finding** | "Centre a bright star" | live frame | `Collimation: no star found in the window` |
| **Defocus** (A) | "Defocus more / less", the ring's size against a band (default 100 to 160 px across) | live frame (boiling), the target size dashed | `Collimation · defocus more` |
| **Measuring** (B) | the offset `9.8 % ± 0.3`; Teach the screws (primary), Measure only | the averaged ring, both fitted circles, the arrow | `Collimation · 9.8 %` |
| **Teaching** (C to F) | step N of 4: mark, turn A, turn B, (turn C); each learned screw in words | the averaged ring, the shadow's trail during a turn, the letters as they are learned | `Collimation · teaching 2/4` |
| **Live** (G, H) | **"Turn B a quarter turn clockwise"**, tighten or loosen, the offset it should leave, then what the last turn did; the offset with its history | the letters on the ring, the one to turn in ember | `Collimation · 4.2 % · turn B` |
| **Off the axis** (I) | "Move the star back to the centre", the slew pad, the number greyed with its reason | the on-axis zone dashed | warn chip `Star off the axis: re-centre it` |
| **Done** (J) | the offset, before and after rings (saved), on a Newtonian the lock check and Measure again | the ring | `Collimation · 0.4 % · collimated` |
| **Measure only** (K) | the arrow, a guessed tube arrow from the angle the person gives, the badge GUESS | the arrow | `Collimation · 9.8 %` |

"Collimated" means under the goal (default 1 % of the radius, or the noise when that is larger) for three rolling windows in a row; it is a word on a badge, not a stop: the person decides when to end. **A Newtonian is different** (decisions 12 to 14, section 9): its goal is judged on the average of the two sides of focus, never on one side.

**End collimation** leaves the focuser and everything else as they are (the person refocuses with Find focus). It names its object (ui-guidelines: Stop is only for the recording).

## 4. Naming the screw: the learning, in plain words

**What is learned.** For each screw, the **move of the shadow** (relative to the disc's centre, in % of the disc's radius, in picture directions) that **a quarter turn clockwise** causes. Call it the screw's *vector*: an arrow on the picture with a length. Turning the other way gives the opposite arrow; half as much gives half the arrow (small turns are close to proportional, which is why the steps stay small).

**How it is learned (C to F).**
1. The person puts tape A, B, C by the three knobs, in any order: the app never sees the screws, the tape is how it names them.
2. "Turn A a quarter turn clockwise." The app has taken the offset before; it sees the shadow move and then stay still (1.5 s steady), and takes the offset after. The difference is A's vector. A **Turned it** button is the fallback when the change is too small to see by itself.
3. The same for B.
4. **C is predicted** as minus (A + B): turning all three equally pushes the mirror along its axis, which changes focus and not tilt, so the three vectors add up to about nothing. The prediction is checked the first time C is used. On an SCT (where turning one screw moves the star a lot) the app asks for C too.

A turn that moved the shadow less than three times the noise is not trusted: the app asks for a half turn instead. The teaching turns are part of the work: the live mode corrects whatever they did.

**How the next turn is chosen (G).** The offset now is an arrow *o*. For each screw, the turn *t* (in quarter turns, + is clockwise) that brings the offset closest to the centre is the projection of −*o* on the screw's vector: *t* = −(*o* · *v*) / (*v* · *v*). The leftover offset is *o* + *t v*. The app picks **the one screw whose leftover is smallest** (one screw at a time is what people can follow and what the check below needs), **caps the turn at a quarter turn** (small steps, measured each time) and rounds it to an eighth. It says the letter, the amount, clockwise or anticlockwise, tighten or loosen, and the offset to expect: "Turn B a quarter turn clockwise (tighten), then about 4.2 → 1.1 %". In the mockups these numbers come out of this rule (`gen.py`).

With three screws at 120° any offset can be cancelled by tightening only, or loosening only, with two screws. That matters on an SCT (never loosen too far) and on a Newtonian with locks; the owner decided tightening only on an SCT, both directions on a Newtonian (decision 3).

**Every turn is checked (H).** After a turn settles, the app compares what it saw with what it predicted. Agreement makes the learning surer (the screw's vector is refined: a running average of what each turn showed, weighted by its size); a turn that did something else updates that screw's vector, and **two misses in a row** for the same screw say "Teach again". The badge says how sure it is: *learned · good* (the last three turns within 25 % of the prediction), *learned · unsure*, or *teach again*.

**When the learning stops being true.** It belongs to the optical setup and the camera's angle on the tube; it is kept per optical setup (with the date) so a next session can start from it after one checking turn.
- **The camera rotated in its holder**, a diagonal added or taken out: the app cannot know, so it asks "Did anything in the imaging train turn since?" when a kept learning is reused, and the first turn checks it anyway.
- **A rotator moved:** the vectors are turned by the rotator's angle (the direction of the turn comes from the learned layout: A → B → C clockwise or anticlockwise on the picture tells whether the picture is mirrored), and the first turn checks it.
- **The meridian flip** does not change it: the camera turns with the tube.
- **The other side of focus** turns the defocused picture round, so on an **SCT** all vectors point the other way: if two turns in a row both went the opposite way, the app flips the learning and says so ("Other side of focus? Learning flipped"). **Not on a Newtonian** (decision 13): its shadow moves differently on the two sides (a reporter measured about 1.8 % per mm on one side and 5.9 % on the other), so "the vectors flip" does not hold; two turns the other way are two misses and it asks to teach again.

## 5. Without learning: the arrow, and a marked guess (K)

**Measure only** shows the arrow in picture directions (always right) and the offset. To help someone who will not teach, the tube drawing can show where the shadow should go, mapped with what the person tells it: which knob is toward the top of the picture (A, B, C or "?"), and whether a mirror (a diagonal) is in the train. It is drawn dashed in yellow with the badge **GUESS** and a sentence saying why it may be wrong. It never names a screw to turn, only a direction on the tube; **Teach the screws instead** stays offered.

## 6. What is measured (from #562)

- **The window:** a region of interest of about 400 × 400 px around the star (the camera's ROI where the driver has one, for a fast frame rate on USB 2 as in #562; a crop otherwise), recentred when the star drifts.
- **The averaged ring:** 1.5 s of frames (about 60 to 100), each **recentred on the disc** (the centroid of the bright pupil, then a sub-pixel shift) and averaged, which removes most of the seeing: the ring stops boiling and its edges become clean (#562 point 2, the same idea as the focus assist's aligned burst). **Rolling:** a new average every 0.5 s over the last 1.5 s, so a turn shows within a second and settles in two.
- **Two circle fits:** the outer edge of the disc and the edge of the secondary's shadow, each from edge points around the ring with outliers dropped (RANSAC), the spider's vanes masked on a Newtonian. Outputs: both centres and radii.
- **The offset:** the shadow's centre minus the disc's centre, as **% of the disc's radius**, with its noise (the scatter of the last few windows) shown as `± 0.3`.
- **On the axis only:** the star's distance from the frame's centre; above a fixed 60 px (decision 6) the number is greyed with its reason and the next-turn instruction stops. Turning a screw moves the star, an SCT's especially.
- **Defocus:** the ring's diameter against a band (default 100 to 160 px): "defocus more" or "defocus less", and "the shadow edge is too soft" when the fit is poor. A large ring is easy to measure but less sensitive; a smaller one is the fine check.
- **Exposure:** a clipped ring is said ("Lower the gain or the exposure"), since a flat-topped ring moves the fitted edges.
- **History:** the offset after each turn (the sparkline, a turn that made it worse is a yellow dot), the turns (screw, amount, seen against predicted) in the session log as events.
- **Saved:** the averaged ring at the start ("before"), at Done ("after") and on **Save ring**, as FITS (float, with the offset, both fits, the screw learning and the setup in the header) and PNG, under `collimation/<local date>/<local time> before.fits` (names local, metadata UTC: ADR 0031). Raw frames are not kept (decision 8).

## 7. What it reuses

| Need | Exists | Where |
|---|---|---|
| Circle fit with outliers | the limb's RANSAC circle | `crates/tracking/src/tracker/reference.rs` (`ransac_circle`, `limb_points`) |
| Sub-pixel shift and stacking a burst | the stacker's aligner | `crates/stack/src/align.rs` (`Aligner::shift`, `accumulate_shifted`) |
| A seeing-robust score from short bursts | the focus assist | `crates/tracking/src/focus.rs` (#78) |
| The star's centroid and size | the star measures | `crates/server/src/starhfr.rs` |
| The telescope type | the optical setup | `crates/server/src/setups.rs` (`DRAWING_TYPES`), the telescope drawing (`web/src/drawing/`) |
| A region of interest | the Region rail tool and the camera drivers' ROI | `web/src/components/Rail.tsx`, the drivers |
| A task with progress in the Focus tab, a chip, a status-bar line | Find focus, Refocus | `FocusOps.tsx`, `StatusStrip.tsx` (`chipsFor`), `messages.ts` |
| The slew pad, greyed without a mount | Slew card | `Rail.tsx` |
| Saving a FITS on the drive | `SaveLastExposure`, the capture crate | `crates/capture` |

New: the ring's two-circle measure (a pure function, testable on synthetic rings, as the owner's comment on #562 says), the screw learning (pure, tested with made-up vectors, a turned and a mirrored camera, the other side of focus), a server task that owns the camera's fast video while collimation runs (like Find focus, through engine commands), its routes in `api-routes.json` (`session` tag: it takes the camera), the Focus tab block, the tube-end drawings (Newtonian primary cell, SCT front), keys for every text (ADR 0053), a tour step and the glossary terms *collimation*, *secondary shadow*, *on axis*.

Tests that can run without a sky: synthetic defocused rings (a disc, an offset shadow, vanes, seeing as a random shift and blur per frame, noise), a simulated "screw" that moves the shadow by a hidden vector per quarter turn (the simulator camera could serve them), and a closed loop that teaches and then reaches the goal in a bounded number of turns.

## 8. Owner's decisions (2026-12-28)

The owner answered every open question of the first version of this page on 2026-12-28. They are binding for the build.

1. **Where:** the **Focus tab row**, as drawn (not a rail item with a floating card).
2. **How many screws are taught:** **two on a Newtonian** (C predicted as minus (A + B), checked the first time it is used) and **three on an SCT**. **"Teach C too" is always offered.**
3. **Turn direction:** **tightening only on an SCT**, both directions on a Newtonian.
4. **Turn size:** **at most a quarter turn per step**; the finest step was an eighth, now a sixteenth (decision 14).
5. **With a motorised focuser:** a "Defocus to 120 px" button that moves it and returns at the end comes **later**. The first version only says "defocus more / less".
6. **On the axis:** within a **fixed 60 px** of the centre; it can be made tunable later.
7. **Maksutovs, and refractors with push-pull cells:** **measure only** for now.
8. **Saved files:** **only the averaged rings** (before, after, Save ring), no raw frames.
9. **The goal:** **under 1 % of the disc's radius**.
10. **Kept learning:** reused in a later session **after one checking turn**.
11. **Start during collimation:** **greyed**, with the reason "End collimation first" on the button (dashed, its second line; the strip stays 58 px). Pressing it does not end collimation. Every collimation state in the mockups shows it greyed.

What was not tested: everything. These are drawings with made-up numbers; the measure, the learning and the screws' behaviour are untried on a real star and a real telescope.

## 9. Changes after the issue reporter's review, owner's decisions (2026-12-28, later the same day)

The reporter of #562 pointed out four things about real Newtonians and RCs. The owner decided:

12. **A Newtonian is done on the average of both sides** (decision 9 stands for the SCT and the rest). A well collimated Newtonian reads about 3 % on one side, not 0, because its secondary is offset on purpose. The "done" check is the **average of the inside-focus and outside-focus offsets** (picture directions, at the same ring size), and its goal is near zero (`Kind::two_side_goal_pct`, 1 % or the noise). "Collimated" on a Newtonian therefore comes only from that check. One side alone never says it.
13. **A Newtonian is taught and corrected on ONE side of focus, at the same ring size.** Before every reading the ring size is checked against the size the readings started at (12 % tolerance); a reading at another size is not taken and the panel says "Bring the ring back to the same size" (warn `ring_size`). The other side is used only for the final two-side check: a button **Check the other side** (while collimating) asks to defocus to the other side at the same size, **Measure this side** takes the reading (refused while the ring is the wrong size, the star is off the axis or the reading still moves). If the average is not near zero the first side's goal moves (the first reading less the average: the secondary's own offset stays, the rest is the miscollimation), the panel says "Defocus back to the first side", and the person carries on turning there. "The vectors flip" is dropped for Newtonians.
14. **Turn steps are a quarter, an eighth or a sixteenth of a turn**, picked from the learned sensitivity (`TURN_STEPS`, `Kind::snap_turn`): the nearest to what the screw needs, at most a quarter turn, nothing under half a sixteenth. Decision 4 (at most a quarter turn per step) stands; "rounded to an eighth" is replaced.
15. **Ritchey-Chrétien is a type of its own, measure only** (many have both mirrors adjustable, so naming only the secondary's screws could mislead). **A type that was only guessed from the setup's name is asked about once** ("Is this a Ritchey-Chrétien?", one radio group of the six types), kept per optical setup, before anything is taught; a setup with an explicit drawing type is not asked.

**The analysis comes from elsewhere.** The ring averaging, the two circle fits, the two-side average and the screw learning are the issue reporter's draft crate (`crates/collimation`). This branch builds everything around it (routes, the engine's session, the simulator, the page, the docs) against a small seam and carries a **stand-in** for the analysis: `crates/tracking/src/collim.rs` (the ring measure) and `collimlearn.rs` (the learning), which only `crates/server/src/engine/collim.rs` imports. Swapping means replacing those two modules' uses in that one file. The numbers that the owner's decisions move are parameters of `Kind` (goal, turn steps, the two-side goal), not constants in the flow.

The mockups c01 to c06 are redrawn for 12 to 15 (c04 done on the average of two sides, c05 the type question and the ring-size message, c07 the type question, the other-side check, back to the first side); see `mockups-collimation-2026-12-28/`.
