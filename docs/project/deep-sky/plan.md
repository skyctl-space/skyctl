# The plan

No calendar estimates: none has been measured. Panel status lives in [panels.md](panels.md).

## Where it stands (2026-12-23)

* **Code:** the deep-sky screen is on `main` behind `SKYCTL_DEEPSKY=1`, off by default. What each screen does is in [panels.md](panels.md); what the sequencer does, and which test holds it, is in [sequencer-matrix.md](sequencer-matrix.md). This page does not repeat them.
* **Releases:** 0.32.0 has the planning screens (Targets, Frame, Night), the run fixes, the stored guide settings and the mosaic server. The sky limits screens, the Guiding Assistant and the mosaic screens are merged after it and not released.
* **Hardware:** no plan run has been made on real hardware.

## The first deep-sky release (owner's decision of 2026-12-23)

| In it | State |
|---|---|
| The fixes of the run and the flip | merged ([#1127](https://github.com/skyctl-space/skyctl/pull/1127), [#1120](https://github.com/skyctl-space/skyctl/pull/1120), [#1130](https://github.com/skyctl-space/skyctl/pull/1130)); two found since are open: [#1137](https://github.com/skyctl-space/skyctl/issues/1137), [#1138](https://github.com/skyctl-space/skyctl/issues/1138) |
| A test that the dry run and the real run agree | merged ([#1127](https://github.com/skyctl-space/skyctl/pull/1127)) |
| Dec backlash compensation and a Guiding Assistant | merged ([#1121](https://github.com/skyctl-space/skyctl/pull/1121), [#1129](https://github.com/skyctl-space/skyctl/pull/1129)), simulators only |
| Mosaic | merged ([#1119](https://github.com/skyctl-space/skyctl/pull/1119), [#1134](https://github.com/skyctl-space/skyctl/pull/1134)), simulators only; two small pieces open: [#1140](https://github.com/skyctl-space/skyctl/issues/1140) |
| A first night on real hardware | **pending**: [#1139](https://github.com/skyctl-space/skyctl/issues/1139), with the plate solve [#225](https://github.com/skyctl-space/skyctl/issues/225) |

The open items carry the label [`deep-sky-release-1`](https://github.com/skyctl-space/skyctl/labels/deep-sky-release-1).

**Not in it, for later:** the panels designed but not built (Meridian flip card, Safety and weather, Target planner, Ready, Topology and sync group, Guide log, Roof or dome, Switches and power box, Connect equipment, Uploads, Saved targets and import, Decision log; the flip itself is in the run); step timeouts; darks at the end of the night; more FITS cards; a rotator cable guard; refusing an AM5 in alt-az mode; a read-only SMB share of the capture drive (off by default); the rebuilt task sheets (after 0.32.0). Managing several telescopes ([multiscope](multiscope/README.md)) is being built now behind `SKYCTL_FLEET` and ships after this release; the multi-head mount is a design on paper.

## Stages

| Stage | What | Needs from the server or engine | Can run in parallel with |
|---|---|---|---|
| 1. Shell and placeholders | Slots, densities, size classes, registry, every panel registered (the ones not built were taken out of the registry on 2026-12-26), Settings sections, the mode choice on first run; Live view and Stop motion real | `SKYCTL_DEEPSKY` gating of the mode only | 2 |
| 2. An unguided night by hand | Target name in folders and FITS headers (merged), sequence from Still mode (merged, #515), longer presets, faint-object stretch, FITS sequences; plate solve checked on real stars ([#225](https://github.com/skyctl-space/skyctl/issues/225)) | engine | 1 |
| 3. Aiming | solve, sync, re-centre loop on coordinates; Park and Set park position ([#718](https://github.com/skyctl-space/skyctl/issues/718), safe path [#430](https://github.com/skyctl-space/skyctl/issues/430)); Mount, Last solve, Target card, planner | new routes and engine | 4 |
| 3b. Polar alignment | [three-point polar alignment](polar-alignment.md): the pure fit, a simulator with a polar axis, the engine operation, the task sheet | a new engine operation; needs stage 3 (solve on real stars, safe moves). The pure fit and the simulator can start early | 4 |
| 4. Focus | star detection with HFR, autofocus on stars, Focus and Image history | processing and engine | 3 |
| 5. Night safety | flip by coordinates (no disc needed), end at dawn or altitude, then Park or Send home and cooler off; dither between frames; Meridian flip, Safety | engine | after 3 |
| 6. Sequencer | document and schema, validation, run state and resume, dry run, form, tree, Run state actions | a new engine subsystem | the pure core (document, validation, dry run) can start early |
| 7. Framing and planning | sky map layers, numbers panel, plan store, mosaic, framing check | plan and framing routes | 3 to 6 |
| 8. Native guiding | multistar guider with primary replacement, Guiding panel, calibration on the sky | a new guider; proof against PHD2 | UI can be built on a fixture |
| 9. Unattended | alerts and channels, safety sources, Review and reports | new routes | after 6 |
| Later | fleet, joined scopes, scheduler, live stack, roof, uploads | | |

The order 2 to 5 (unguided first, guiding later) is the owner's, and so is polar alignment right after stage 3, before focus (2026-12-17). What the first release contains is in the section above (the stages are the order of building, not the release); each panel's release is in [panels.md](panels.md). The order after stage 5 is a proposal.

## Plate solve on real stars: the check ([#225](https://github.com/skyctl-space/skyctl/issues/225))

On a clear night, with the owner:

1. Mount polar aligned and tracking at the sidereal rate, camera focused on stars, index files for the focal length downloaded (Settings, plate solving).
2. Solar screen, Still mode: Expose 5 s (up to 30 s if few stars show), then Plate solve. Note whether it solves and how long it takes, at every focal length in use (and 2800 mm if available).
3. In the log event `plate_solve`, compare `offset_arcmin` with `offset_arcmin_if_mount_is_j2000`: the smaller one tells which epoch the mount reports (AM3, HAE69C).
4. Sync and go to: the next Go to should land closer. Note the offset before and after.
5. Save the solved exposure as FITS and open it in Siril or PixInsight: the annotated stars must lie on the stars (a factor of two off means the Bayer 2x2 scaling is wrong).
6. Then a short run from the Target form (10 x 60 s, FITS per frame): stars round in the corners and the centre, `OBJECT`, `EXPTIME`, `GAIN`, `FILTER` in the headers.

## Working in parallel

* One agent owns `web/src/shell/`. Others add panels as registrations; they do not edit the shell for one feature.
* A panel with no backend yet is not registered (*not started* in panels.md); it may be built against a fixture before its route exists, and is registered once it works against the simulators.
* The engine split's move window ([ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md)) is closed (2026-12-16); engine work follows the normal review rules.
* A new route goes in `api-routes.json` with its tag, the OpenAPI file and `docs/reference/api.md`.

## Keeping status current

* The pull request that changes a panel changes its row in [panels.md](panels.md) (status, missing backend). A test fails if a registered panel is not listed with a status.
* Status words: `not started` (not in the registry on main), `on simulators` (works without hardware; say what is partial), `on hardware` (verified on a real device, with the evidence linked).
* User-facing behaviour also updates `docs/guide/`.
