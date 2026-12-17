# The plan

No calendar estimates: none has been measured. Panel status lives in [panels.md](panels.md).

## Where it stands (2026-12-17)

* **Design:** written and merged (this folder); the polar alignment screens approved.
* **Code:** a preview behind `SKYCTL_DEEPSKY=1` is on `main` (`web/src/deepsky/`, #714), with further preview screens and shell lint rules in open pull requests (#717, #725). The shell of [shell.md](shell.md) (stage 1, `web/src/shell/`) is being built and is not on `main`.
* **Stage 2 in part:** target name in folders and FITS headers, and sequences from Still mode, are merged.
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

## Working in parallel

* One agent owns `web/src/shell/`. Others add panels as registrations; they do not edit the shell for one feature.
* A panel with no backend yet is *coming soon*; a panel may be built against a fixture before its route exists, and stays *coming soon* until it works against the simulators.
* While the engine split's move window applies ([ADR 0068](../../adr/0068-the-engine-is-split-by-moves-first.md)), engine work follows its rules.
* A new route goes in `api-routes.json` with its tag, the OpenAPI file and `docs/reference/api.md`.

## Keeping status current

* The pull request that changes a panel changes its row in [panels.md](panels.md) (status, missing backend). A test fails if a registered panel is not listed with a status.
* Status words: `not started` (not in the registry on main), `coming soon` (registered placeholder), `on simulators` (works without hardware; say what is partial), `on hardware` (verified on a real device, with the evidence linked).
* User-facing behaviour also updates `docs/guide/`.
