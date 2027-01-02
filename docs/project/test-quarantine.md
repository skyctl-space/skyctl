# Test quarantine

Tests that fail on a loaded machine for a reason that is not (only) the test's timing leave the gate and run in the job *Quarantined tests (not blocking)* of `.github/workflows/ci.yml`. They are never deleted. How to quarantine one and how to bring it back: [Development guide, Flaky tests: the rules](development.md#flaky-tests-the-rules).

A Playwright test is quarantined by `@quarantine` in its title; a Rust test by `#[ignore = "quarantined: why"]` and its name on the *Rust tests in quarantine* line of the job. Each entry below has the issue that is to be opened (the pull request that introduced this page does not open it).

## Quarantined now

Nothing. (Issue #555 is closed by the pull request that brought the last one back.)

## Back in the gate

### `box-page.spec.ts`: *the name is edited, discarded and saved; the list row and the box agree* (Playwright; quarantined 2026-12-15, issue #555; back in the gate 2027-01-01)

**Cause.** Two things, found by running it 75 to 150 times per try under a load of two to four times the cores, on fresh servers. (1) The page (`BoxPage.tsx`): the effect that copies the status's name into the field ran again whenever `dirty` turned false, so after a save (or a Discard) it put the status's OLDER name back over the field for as long as the status was late, and an edit typed in that window was lost (seen: after a save, `fill('')` left `Roof scope` in the field, Save greyed, no "Give it a name."; 1 failure in about 75 runs, twice). The effect now runs only when the status's own name changes. The answer to `PUT /box` also no longer overwrites a draft the person changed while it was on its way. (2) The test's isolation: a failed run left the name it had saved, and the next test's `fill` of the same text fires no input event, so Save stayed greyed and every test after it failed too (5 of 6 failures in one run). The spec now sets the box name before and after each test. **Result.** Before: 1 failure in 75 and 1 in 100 runs. After: 150 of 150 (phone and desktop) under a load of three times the cores.

### `polar-run.deepsky.spec.ts`: *the cross-hair is drawn on the live picture, and a far target says so in a chip* (Playwright; flaky on #1398 twice and on main's run for #1402, issue #555's list)

**Cause (the test).** The page dims a cross-hair and says "The cross-hair waits for the solve of the new picture." once the camera has delivered a picture newer than the overlay's (`useCrosshair`, by design). The test rewrites the status with a fixed overlay but leaves the simulator's real frame counter running, so any frame that arrived between the page's first render and the check made the chip say that instead of "3.7°". Reproduced: 1 failure in 20 under a load of three times the cores. **Fix.** The test holds the picture count still in the rewritten status (as a run has between two solves); no expectation changed. Passed 25 of 25 per viewport afterwards.

### (left quarantine 2026-12-15) `eclipse_tests::stop_ends_the_search_for_the_sun_inside_a_flip_at_once` and `eclipse_tests::a_flip_that_misses_the_sun_looks_round_the_aim_and_goes_on_when_it_finds_it`

Both depended on how long the engine had been up: the flip's search did not start in a dark picture, and a settled light reference calls a Sun out of the frame dark. The owner decided on 2026-12-15 (issue #473) that the search starts in the dark, within limits ([ADR 0047, addendum](../adr/0047-learn-the-mounts-pointing-offset-per-pier-side.md)). The two tests were rewritten with that pull request: they now settle the light reference first (a test hook, no waiting) so the picture is judged dark, and they pass with the engine up for any time. Four new tests cover the dark limit, the total limit and the hold after giving up.

### `the panel does not cover the control it lights, on every step of the first guide` (Playwright, `tour.spec.ts`; quarantined 2026-12-15, issue #555; back in the gate by the pull request "Stabilize: the tour panel")

**Not a flake: it failed every time on desktop** (step 10, the Security section of Settings; it was reported as step 11 in some runs, and #555 had it as "flaky on the phone"). **Cause (the page).** The lit control is a whole section of Settings, 598 px wide in the middle of a 1280 px screen; the panel is 480 px wide, so no place beside, above or below was free and the panel took the one that covered least (23 px of the section). **Fix.** `Tour.tsx` narrows the panel to the room beside the lit control (at least 300 px) when that is the only way to keep clear of it. On a phone a section of Settings fills the screen and no free place exists: the test no longer asks for one there (the panel covers the least it can and can be dragged). The test also polls for the settled boxes instead of waiting 450 ms.

### `Video and Still each keep their own exposure, remembered per camera` (Playwright, `picture-controls.spec.ts`; quarantined 2026-12-14, back in the gate by the pull request for #474)

**Cause (a real race in the page, not in the test).** After a camera is opened the server starts in Video, and `ModeSwitch` (`web/src/components/LongExposure.tsx`) pushes the page's remembered mode (Still) to it. A press of *Video* while that push was still on its way found the status equal to the page (both Video), so the press cleared the push state; the push then landed, the server went to Still, and after the 2.5 s wait the page *adopted* the server's mode: the page showed Still and the user's press was lost (the server stayed in Still for the whole poll). **Rule now:** the user's last press is the last word. While a push is in flight the status is not judged (no adopting), and when a push is answered and the page wants another mode by now, the page's mode is sent at once, until the server has it. It was not reproduced on a Mac (no Playwright frames here); the fix is argued from the code, so the pull request must show the test passing in CI several times.

**Failed again 2026-12-16 (#474 reopened), two more causes, both fixed.** (1) The test cleared `localStorage` and reloaded: the first page wrote the old exposure back into the memory, the second put it on the camera 90 ms after the test had set 3000 (seen in the trace of run 49774808705: the page's `PUT camera/control` of 2000 right after the test's 3000), so Video came back at 2000. The page is now cleared by an init script before it runs, and the test waits for the page to know the camera and to remember 3000. (2) A real race in the page: the status can still show the mode before a push the server has just answered; a press of Video in that window found the status equal to it, sent nothing, and the page adopted the server's Still after 2.5 s (instrumented run, 1 in 30 under load). A push answered in the last 2.5 s now counts as what the server has (`acked` in `ModeSwitch`).

If this test fails again, the quarantine comes back (tag `@quarantine`, entry above) and #474 is reopened.

## What was looked at and not quarantined

Everything else that failed in the last three days was fixed in the test or its isolation (the list and the evidence are in the pull request that made this page): the Rust engine tests wait on conditions with a scaled deadline and take turns for the CPU, the browser tests start from a reset that clears what an earlier test left in the status bar, the layout checks poll, and the eclipse checks watch the page instead of looking at it every 450 ms. The same pull request records which tests it did not touch because another change is rewriting them.
