# Test quarantine

Tests that fail on a loaded machine for a reason that is not (only) the test's timing leave the gate and run in the job *Quarantined tests (not blocking)* of `.github/workflows/ci.yml`. They are never deleted. How to quarantine one and how to bring it back: [Development guide, Flaky tests: the rules](development.md#flaky-tests-the-rules).

A Playwright test is quarantined by `@quarantine` in its title; a Rust test by `#[ignore = "quarantined: why"]` and its name on the *Rust tests in quarantine* line of the job. Each entry below has the issue that is to be opened (the pull request that introduced this page does not open it).

## Quarantined now

### 1. `eclipse_tests::stop_ends_the_search_for_the_sun_inside_a_flip_at_once` and `eclipse_tests::a_flip_that_misses_the_sun_looks_round_the_aim_and_goes_on_when_it_finds_it` (Rust, since 2026-12-14)

**Why.** They did not fail because of timing. They pass only while the engine has been running for under a minute. The flip's search for the Sun starts only when the picture is *not* judged dark (`step_flip`, `!self.dark_now`); the test pushes the Sun out of the frame, and what is left is a picture with a quarter of the light or less of the Sun's. The darkness judge compares with a light reference (`bright_ref`) that is only trusted once it is above a floor and settles at 0.998 per analysed frame, about a minute. Early on the reference is below the floor, the picture is not called dark and the search starts: the tests pass. Once it has settled the picture is dark, the search is never started and the flip gives up after 20 s with "the Sun is not in view after the flip". A loaded runner passes it later in the first minute, or runs the analysis at a lower rate, and the outcome moves with it.

**Minimal repeat** (`crates/server/src/eclipse_tests.rs`): in `stop_ends_the_search_for_the_sun_inside_a_flip_at_once` put `tokio::time::sleep(Duration::from_secs(90)).await` before `StartFlip`; the test then fails every time (2 of 2, on a quiet machine), with `flip None` and `last flip "the Sun is not in view after the flip: put it back in its framing by hand ..."` and the error "tracking lost: the picture went dark".

**What it means for the product.** A flip that lands further off than the field (the case the search was written for, ADR 0047 point 6) on a mount that has been running for a while meets a picture that is dark by the cloud rule, so the search does not start. A decision for the owner: let the flip search start when the picture is dark *and* the Sun was lost by a slew (the pointing, not a cloud, is the likely cause), or keep the cloud rule and say so in the flip's message. Until then the two tests cannot be written without depending on how long the engine has been up.

**Issue to open:** "The flip's search never starts when the Sun is out of the frame and the light reference has settled" (labels: bug, flip).

### 2. `Video and Still each keep their own exposure, remembered per camera` (Playwright, `picture-controls.spec.ts`, since 2026-12-14)

**Why.** Failed in CI in 5 runs on 4 branches in two days (desktop four times, phone once), each time on both attempts of its run (so Playwright's own retry did not help; 3 of the runs passed on a re-run of the job, 2 stayed red); passes 10 of 10 on a quiet machine. The failing line is the one after pressing *Video* on a camera that has just been opened (the server then stays in Still for 30 s). The sequence involves the page's own re-sync of the mode after a camera is opened (`ModeSwitch` in `web/src/components/LongExposure.tsx`: it either pushes the page's mode to the server or adopts the server's, and a press in that window can be undone). It was not reproduced here, so it is a suspected race in the page, not a proven one.

**What was tried.** Waiting for the page and the server to agree for 3.5 s before pressing *Video*: on this machine the page and the server did not agree for 30 s in 11 of 16 runs, which is itself a sign of the same desynchronisation (the test is kept as it was, and not made to wait).

**Issue to open:** "After a camera is opened the exposure mode of the page and of the server can disagree" (labels: bug, ui).

## What was looked at and not quarantined

Everything else that failed in the last three days was fixed in the test or its isolation (the list and the evidence are in the pull request that made this page): the Rust engine tests wait on conditions with a scaled deadline and take turns for the CPU, the browser tests start from a reset that clears what an earlier test left in the status bar, the layout checks poll, and the eclipse checks watch the page instead of looking at it every 450 ms. The same pull request records which tests it did not touch because another change is rewriting them.
