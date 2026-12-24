# Sequencer functionality matrix

What the deep-sky sequencer does, compared with NINA, ASIAIR and Ekos, and which test holds each row. Comparison columns come from [the NINA parity list](../deep-sky-nina-parity-2026-12-17.md) and the research of 2026-12-14 (not re-checked against those tools; `?`: our notes did not record it). **Every SkyCtl row is simulator-only: no deep-sky plan run has been made on real hardware** ([hardware checklist](../hardware-checklist.md)).

**Implemented:** *yes* (server and screen), *API* (server and API, no web control yet: the UI follows from approved mockups), *partly*, *no*, *later* or *dropped*. **Tested:** the Rust test (module::name, shortened) or the browser spec (`web/e2e/`).

| Capability | NINA | ASIAIR | Ekos | Implemented | Tested |
|---|---|---|---|---|---|
| Several targets in order | yes | yes | yes | yes | `planrun::a_plan_runs_its_targets_in_order`; `plan-workspace`, `sequence-night` |
| Plan start time | yes | yes | yes | yes | `seq_tests::a_plan_started_early_waits_for_its_start_time`; `sequence-inspector` |
| Target start: as soon as possible, at a time, above an altitude | yes | yes | yes | yes | `planrun::a_start_time_waits`; `seq_tests::a_target_that_waits_to_be_high_enough`; `sequence-inspector`; `sequence-inspector` |
| Long wait: tracking off, survives a restart | ? | ? | ? | yes | `seq_tests::a_plan_started_early...`, `...a_run_cut_while_waiting_for_its_start` |
| Wait for dark, end at dawn, end by clock or altitude | yes | ? | ? | yes | `plannight`, `night::the_chosen_time_ends_a_plan` |
| Minimum altitude | yes | ? | ? | yes | `night::a_target_that_is_too_low` |
| Max altitude, custom horizon | yes | ? | ? | yes | `seq_tests::the_maximum_altitude_and_the_custom_horizon`; `plannight::the_moon_the_maximum_altitude_and_the_horizon`; `limits` |
| Moon distance, also while running | yes | ? | ? | yes | `night::the_run_ends_a_target_whose_moon_limit_closes`; `seq_tests::a_target_the_moon_stays_too_close_to`; `dry-run` |
| Moon illumination, Moon down | yes | ? | ? | yes | `plannight::the_moon_the_maximum_altitude_and_the_horizon`; `limits` |
| Blocks: filter, exposure, count, gain | yes | partly | yes | yes | `night::a_plan_takes_each_filter_in_turn`; `block-filter` |
| Offset and binning per block | yes | ? | ? | yes | `seq_tests::a_blocks_binning_and_offset`; `sequence-inspector` |
| Dither, settle | yes | yes | ? | yes | `night::a_dither_nudges`, `engine/tests/star_guide_tests` |
| Guiding start, calibrate, stop with the run | yes | no | yes | yes | `seq_tests::a_run_starts_guiding`, `..._calibrates_the_guider`; `sequence-inspector` |
| Guiding stopped before the flip, restored after | yes | ? | yes | yes | none of its own: the flip path calls the same start and stop (`runguide`); `sequence-inspector` |
| Guide stars lost: keep exposing, say Unguided | ? | ? | ? | yes | `runsignals`; `runbar`, `phone-status` |
| Wait or skip after N unguided minutes | ? | ? | ? | yes | `night::a_run_that_wants_guiding_and_has_none`; `sequence-inspector` |
| Hold without stars, go on when they return, alert | yes | ? | ? | yes | `seq_tests::frames_without_stars_hold_the_run`; `sequence-inspector` |
| Dec backlash compensation, one-way Dec guiding, Guiding Assistant (not sequencer steps) | ? | ? | ? | yes | `engine/tests/star_guide_tests` |
| Safety monitor, weather | yes | ? | yes | no | none |
| Autofocus at start, every N frames | yes | yes | yes | yes | `night::the_plan_refocuses_after_every_n_frames`; `starfocus` |
| Autofocus after a time, on temperature, on filter change | yes | ? | yes | yes | `runtriggers::each_autofocus_trigger`; `seq_tests::a_filter_change_focuses`; `sequence-inspector` |
| Autofocus after the meridian flip | yes | ? | yes | yes | `night::the_focus_is_found_again_after_the_flip`; `sequence-inspector` |
| Autofocus on HFR rise | yes | ? | yes | no | none |
| Alert when the star size (HFR) grows | ? | ? | ? | yes | `runsignals::stars_that_grow`; `seq_tests::stars_that_grow_during_a_run`; `limits` |
| Focus offsets per filter, learned, forgettable | yes | no | ? | yes | `runtriggers::offsets_are_learned`; `seq_tests::a_filter_change_focuses` (learning is simulator-only); `sequence-inspector` |
| Go to, solve and centre at start | yes | yes | yes | yes | `recentre`; `plan-start` |
| Re-centre after drift | yes | ? | ? | yes | `night::a_drifted_target_is_centred_again`; `sequence-inspector` |
| Rotator to the plan's angle | yes | ? | ? | yes | `seq_tests::the_rotator_is_turned` |
| Meridian flip with re-centre | yes | yes | yes | yes | `night::the_plan_flips`, `..._the_flip_centres` |
| Camera reconnect after a drop | yes | ? | ? | yes (always in plan runs) | `night::a_camera_that_drops_is_brought_back` |
| Cool at start, cooler off at end | yes | ? | ? | yes | `planrun`, `night::a_plan_ends_at_its_time` |
| Pause (finishes the frame), resume | yes | ? | ? | yes | `runcontrol::pause_holds_the_run`; `seq_tests::pause_of_a_recording_finishes_the_frame_first` |
| Pause until a time | ? | ? | ? | yes | `seq_tests::a_pause_until_a_time`; `sequence-inspector` |
| Skip target, end night, abort | yes | ? | ? | yes | `runcontrol`; `runbar` |
| Edit while running, undo | yes | ? | ? | yes | `runedit`; `plan-run-edit` |
| If it fails: skip to End, skip, wait | yes | ? | ? | yes | `planrun` (three tests) |
| Attempts and retry delay | yes | ? | ? | yes | `seq_tests::a_failing_target_is_tried_again`; `sequence-inspector` |
| Timeout per step | yes | ? | ? | no | none |
| Validation and dry run | yes | ? | ? | yes | `plannight`; `dry-run`, `tonight` |
| The dry run and the run agree (order, waits, skips) | ? | ? | ? | yes | `planrun::the_dry_run_and_the_run_agree_on_order_waits_and_skips`; `run-night` |
| Unpark at start | yes | ? | ? | yes | `seq_tests::a_parked_mount_is_unparked_only_when`; `sequence-inspector` |
| Cover and panel light at start and end | yes | ? | ? | yes | `seq_tests::the_cover_is_opened`; `sequence-inspector` |
| End: park, home, tracking off | yes | ? | ? | yes | `night`, `planrun` |
| Panel flats at the end | yes | ? | ? | yes | `seq_tests::panel_flats_are_taken`; `sequence-inspector` |
| Sky flats at the zenith in twilight | yes | ? | ? | yes | `seq_tests::sky_flats_go_to_the_zenith`, `..._skipped_with_their_reason`; `sequence-inspector` |
| Darks at the end | yes | ? | ? | no | none |
| Switch off after park | yes | ? | ? | yes | `seq_tests::sky_flats_go_to_the_zenith`; `sequence-inspector` |
| Resume after a power cut; go back to the plan | NINA no | ? | ? | yes | `runresume`, `unattended`; `run-recovery` |
| Alerts to the phone | yes | ? | ? | yes | `notify`; `alerts` |
| Multi-night goals, scheduler | yes | ? | yes | partly | `progress`; `projects` |
| Mosaic | yes | ? | ? | yes (the Logs lane is not cut into panels) | `mosaic` |
| Templates, containers, variables | yes | no | ? | later | none |
| Roof, dome | yes | ? | yes | dropped (first release) | none |
