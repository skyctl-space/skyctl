# The plan

No calendar estimates: none has been measured. Panel status lives in [panels.md](panels.md).

## Where it stands (2026-12-17)

* **Design:** written and merged (this folder); the polar alignment screens approved.
* **Code:** a preview behind `SKYCTL_DEEPSKY=1` is on `main` (`web/src/deepsky/`, #714), with further preview screens and shell lint rules in open pull requests (#717, #725). The shell of [shell.md](shell.md) (stage 1, `web/src/shell/`) is being built and is not on `main`.
* **Stage 2 built on the simulators:** target name in folders and FITS headers, sequences from Still mode, longer exposure presets (to 600 s), the faint-object screen stretch, FITS per frame, and the Live view, Target form and Run state panels that drive them. Left: the plate solve on real stars (below).
* **Known gaps of stage 2:** `DATE-OBS` in a FITS frame is when the frame was read out, not when its exposure began (off by the exposure time); stacking does not care, photometry would. No dithering (no guider), no disk space estimate before Start.
* **Hardware:** nothing of deep sky is verified on real hardware.

## Stages

| Stage | What | Needs from the server or engine | Can run in parallel with |
|---|---|---|---|
| 1. Shell and placeholders | Slots, densities, size classes, registry, every panel registered (real or *Coming soon*), Settings sections, the mode choice on first run; Live view and Stop motion real | `SKYCTL_DEEPSKY` gating of the mode only | 2 |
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

The order 2 to 5 (unguided first, guiding later) is the owner's, and so is polar alignment right after stage 3, before focus (2026-12-17). Which stages the first release contains is not defined here; each panel's release is in [panels.md](panels.md). The first release may ship unguided, with guiding shown as *Coming soon* (2026-12-17). The order after that is a proposal.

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
* A panel with no backend yet is *coming soon*; a panel may be built against a fixture before its route exists, and stays *coming soon* until it works against the simulators.
* The engine split's move window ([ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md)) is closed (2026-12-16); engine work follows the normal review rules.
* A new route goes in `api-routes.json` with its tag, the OpenAPI file and `docs/reference/api.md`.

## Keeping status current

* The pull request that changes a panel changes its row in [panels.md](panels.md) (status, missing backend). A test fails if a registered panel is not listed with a status.
* Status words: `not started` (not in the registry on main), `coming soon` (registered placeholder), `on simulators` (works without hardware; say what is partial), `on hardware` (verified on a real device, with the evidence linked).
* User-facing behaviour also updates `docs/guide/`.
