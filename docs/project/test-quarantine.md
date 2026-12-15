# Test quarantine

Tests that fail on a loaded machine for a reason that is not (only) the test's timing leave the gate and run in the job *Quarantined tests (not blocking)* of `.github/workflows/ci.yml`. They are never deleted. How to quarantine one and how to bring it back: [Development guide, Flaky tests: the rules](development.md#flaky-tests-the-rules).

A Playwright test is quarantined by `@quarantine` in its title; a Rust test by `#[ignore = "quarantined: why"]` and its name on the *Rust tests in quarantine* line of the job. Each entry below has the issue that is to be opened (the pull request that introduced this page does not open it).

## Quarantined now

### 1. `eclipse_tests::stop_ends_the_search_for_the_sun_inside_a_flip_at_once` and `eclipse_tests::a_flip_that_misses_the_sun_looks_round_the_aim_and_goes_on_when_it_finds_it` (Rust, since 2026-12-14)

**Why.** They did not fail because of timing. They pass only while the engine has been running for under a minute. The flip's search for the Sun starts only when the picture is *not* judged dark (`step_flip`, `!self.dark_now`); the test pushes the Sun out of the frame, and what is left is a picture with a quarter of the light or less of the Sun's. The darkness judge compares with a light reference (`bright_ref`) that is only trusted once it is above a floor and settles at 0.998 per analysed frame, about a minute. Early on the reference is below the floor, the picture is not called dark and the search starts: the tests pass. Once it has settled the picture is dark, the search is never started and the flip gives up after 20 s with "the Sun is not in view after the flip". A loaded runner passes it later in the first minute, or runs the analysis at a lower rate, and the outcome moves with it.

**Minimal repeat** (`crates/server/src/eclipse_tests.rs`): in `stop_ends_the_search_for_the_sun_inside_a_flip_at_once` put `tokio::time::sleep(Duration::from_secs(90)).await` before `StartFlip`; the test then fails every time (2 of 2, on a quiet machine), with `flip None` and `last flip "the Sun is not in view after the flip: put it back in its framing by hand ..."` and the error "tracking lost: the picture went dark".

**What it means for the product.** A flip that lands further off than the field (the case the search was written for, ADR 0047 point 6) on a mount that has been running for a while meets a picture that is dark by the cloud rule, so the search does not start. A decision for the owner: let the flip search start when the picture is dark *and* the Sun was lost by a slew (the pointing, not a cloud, is the likely cause), or keep the cloud rule and say so in the flip's message. Until then the two tests cannot be written without depending on how long the engine has been up.

**Issue to open:** "The flip's search never starts when the Sun is out of the frame and the light reference has settled" (labels: bug, flip).

## Back in the gate

### `Video and Still each keep their own exposure, remembered per camera` (Playwright, `picture-controls.spec.ts`; quarantined 2026-12-14, back in the gate by the pull request for #474)

**Cause (a real race in the page, not in the test).** After a camera is opened the server starts in Video, and `ModeSwitch` (`web/src/components/LongExposure.tsx`) pushes the page's remembered mode (Still) to it. A press of *Video* while that push was still on its way found the status equal to the page (both Video), so the press cleared the push state; the push then landed, the server went to Still, and after the 2.5 s wait the page *adopted* the server's mode: the page showed Still and the user's press was lost (the server stayed in Still for the whole poll). **Rule now:** the user's last press is the last word. While a push is in flight the status is not judged (no adopting), and when a push is answered and the page wants another mode by now, the page's mode is sent at once, until the server has it. It was not reproduced on a Mac (no Playwright frames here); the fix is argued from the code, so the pull request must show the test passing in CI several times.

If this test fails again, the quarantine comes back (tag `@quarantine`, entry above) and #474 is reopened.

## What was looked at and not quarantined

Everything else that failed in the last three days was fixed in the test or its isolation (the list and the evidence are in the pull request that made this page): the Rust engine tests wait on conditions with a scaled deadline and take turns for the CPU, the browser tests start from a reset that clears what an earlier test left in the status bar, the layout checks poll, and the eclipse checks watch the page instead of looking at it every 450 ms. The same pull request records which tests it did not touch because another change is rewriting them.
