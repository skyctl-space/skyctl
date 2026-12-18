# Field day runbook: one clear day, everything pending, tested together (2026-12-16)

**Status: a plan, nothing in it has been run.** It is written so that the owner decides every step; the agents' part ended with the branches and CI. Everything marked FIELD-DAY in a pull request stays unmerged until the owner has tested it on real hardware here.

## What is on the box that day

The integration branch `fd-field-day` (rebuilt by `scripts/field-day-branch.sh`, never merged, no pull request): current main (the mount-port move, `stop_now()` with the EAF and rotator halts, the STOP-settle fix of ADR 0030, the red theme, the CSP and the other changes since 0.27.0) plus:

| Piece | Branch | Where it is proven first |
|---|---|---|
| PR 22c: the ZWO driver's real-length solar guide pulses, **switched off by default** (`SKYCTL_ZWO_REAL_LENGTH_PULSES=1` turns it on) | `fd-timed-pulse` | mock-I/O tests in CI; the field step 7 and 9 below |
| Spike P probe: `scripts/probe-zwo-pulse.py` (a script on the computer next to the mount, not part of the package) | `fd-probe-pulse-script` | its tests with a fake mount in CI |
| The camera thread (spike C / PR 27, off by default: `SKYCTL_CAMERA_THREAD=1`) | `fd-camera-thread-27b` (PR 26, 27a, 27b stacked) | [camera-thread-field-test.md](camera-thread-field-test.md) (written by another agent; follow it as it stands, it is not repeated here) |
| The motion-intent record, PR 28 | already on main (#666, `origin/p4.7-pr28-motion-intent` merged) | step 8b below |

PR 22b (`Mount::pulse_guide`, the required primitive) is already on main (#594): nothing to test but that nothing changed.

## Before the day (at the computer, 20 minutes)

1. `scripts/field-day-branch.sh` (look at what it merged and what it skipped), then `scripts/field-day-branch.sh --push`. CI runs on the branch (an extra commit makes a push to `fd-field-day` run the workflow; the package is the artifact `skyctl-arm64-deb`). Wait for green; a red job is read, not ignored: a failed job is run once more for the known load-sensitive tests (issue #599).
2. `gh run download <run id> -n skyctl-arm64-deb -D dist/` (the run id: `gh run list --branch fd-field-day`). The CI package shows the plain version (no `(local <commit>)` in the status bar): write the commit in the notes yourself.
3. Keep the 0.27.0 package for the way back: `gh release download v0.27.0 -p '*arm64.deb' -D dist-0.27.0/`.
4. Phone: charge it; on the iPhone, note whether the SkyCtl Home Screen app is installed (step 6).
5. Take the checklist ([hardware-checklist.md](hardware-checklist.md), the section for issue #649) and this page, on paper or on a second screen.

## The day, in this order

Who presses what: **O** is the owner (the only one who touches the mount, the power switches and the deploy), **A** is an agent session at the computer (reads logs, writes the numbers down, never sends a command to hardware). A hand stays near the mount's power switch from step 3 to the end.

| # | Step | Who | What to look at |
|---|---|---|---|
| 1 | **Deploy.** Nothing recording. `scripts/pi-deploy.sh user@host --no-build` installs the newest `dist/skyctl_*_arm64.deb` (it refuses while a recording runs; the build step is skipped because CI built the package). Switch the session log on again after the restart. | O | `systemctl is-active skyctl`; the version at the right of the status bar; `GET /api/debug/events` shows a clean start (no `engine_stalled`). With nothing set, the new switches are OFF (22c, camera thread). |
| 2 | **Red theme on the phone in the dark** (IR). Phone, dark place, night mode on. Every screen of the app, the Settings gear, a notice, the Slew pad, the status bar. | O | Nothing but red: no white, no grey that glows, no blue link, no green dot. Photograph anything that is not red. |
| 3 | **STOP while a pad move runs, then stop motion with the focuser and the rotator moving** (issue #649 step 9, `stop_now()`). Mount: the HAE69C first. Start a focuser move (EAF) and a rotator move, then press STOP (the red button). | O + A | Time from the press to each device's halt: the debug events (`mount_stop_confirmed`, the focuser's and the rotator's halt) with their times. Numbers to bring back: press-to-halt for the mount, the EAF and the rotator. A device that does not halt is the finding; stop it by hand. |
| 4 | **Issue #649 steps 1 and 2.** (1) HAE69C: STOP while it slews, with the mount log on (`GET /api/debug/mount`): does `:Q#` ever time out; if it does, did `:qR#` and `:qD#` follow (the stop now sends all three) and does a `mount_stop_retry` appear. (2) AM3 AND HAE69C, each in turn: Stop guiding during a correction, then a pad press from the phone, then the phone in flight mode: a stop within the pad's lease and `pad_lease_expired` (before the fix the mount kept slewing). | O + A | The mount log lines with their times; [ioptron-hae69c-stop-behaviour.md](../reference/ioptron-hae69c-stop-behaviour.md) says what each number means. |
| 5 | **The STOP-settle fix** (#661, ADR 0030: a stop of ours given while the picture settles is confirmed). On the Sun, while a pulse or a settle runs (just after a guide correction), press STOP. | O + A | `mount_stop_confirmed` (or `mount_stop_unconfirmed` and then what was sent), the 1.5 s settle after a pulse. Before the fix a stop in that window was not confirmed. |
| 6 | **The iPhone Home Screen app under the new CSP** (ADR 0070, #659). Open the app from the Home Screen icon (not Safari): the live picture, the Settings gear, the pad, a notice, the language list. Close it fully and open it again once. | O | A blank or half-drawn page, a missing picture or a dead button is a CSP violation: on a computer open `http://<pi>.local:8080` and read the browser console; the server's own test `web/e2e/csp.spec.ts` only covers the browser it runs. Write down the iOS version. |
| 7 | **Spike P, the ZWO probe** (the real mount, AM3 or AM5, the owner present). See the next section. About 45 minutes. | O | The CSV and the summary file. |
| 8 | **The rest of issue #649, each step by its number.** (3) HAE69C, a Sync: the mount log between `sync` and the read-back: is any command sent in those 400 ms (`:GEP#`, `:GLS#`); is `after_arcmin` small; repeat with the automatic flip on and with a plate-solve Sync (the path that still sleeps). (4) AM3 over Bluetooth, the same Sync (60 ms per command, moves with no reply): the read-back at 400 ms plus a frame still reads the new model. (5) AM3, STOP while tracking: does `:Q#` end tracking, and for how long does `:GU#` say so (the 10 s of `own_stop_until`); this is also the open question in the AM3 section of the hardware checklist, together with whether the fourth digit after `GM` is the guide flag and what `guide_pulse_stuck` says in a session. (6) Any mount: STOP during a camera drop, then re-plug the camera: guiding must NOT start again by itself. (7) Pad held on one device, Go to on another, release, on the AM3 and the HAE69C: does the slew finish on both axes. | O + A | Follow the issue's wording; do not skip a step because it looks like another one. |
| 8b | **The motion-intent record, PR 28 (issue #649 step 8; only if its branch is in the integration branch: `origin/p4.7-pr28-motion-intent`).** On the Pi: the time of the record's write before a pad press (the event log's request latency); then `kill -9` of the service during a pad move, during a Go to and during a flip (one at a time, hand on the power switch, mount slow), and after each restart what the new start sends (it must stop what was ours and send nothing otherwise; read `GET /api/debug/mount` from the restart on). | O + A | The request latency in ms; per case: what moved, what the restart sent, how long until the mount was still. |
| 9 | **Issue #649 step 10: a normal Sun session** (one hour: tracking, guiding, a burst recording) with the new build, nothing switched on. Then, **only if spike P passed** (the summary's R8 line says so), stop the service, set `SKYCTL_ZWO_REAL_LENGTH_PULSES=1` (a drop-in: `sudo systemctl edit skyctl`, `[Service]` `Environment=SKYCTL_ZWO_REAL_LENGTH_PULSES=1`), restart, recalibrate, guide for 30 minutes. | O + A | `guide_response` events and `guide_pulse_stuck` counts, off against on; the plan's rule: nothing worse than the session before. Remove the drop-in afterwards. |
| 10 | **The camera thread**, last, because it changes the engine's loop. Follow [camera-thread-field-test.md](camera-thread-field-test.md) exactly. | O + A | The numbers that file asks for. |

Stop the day at any red result that moves the mount in a way nobody ordered: power switch first, then the notes.

## Spike P with the probe (step 7)

**Today's mount is the ZWO AM3** (the owner, 2026-12-18), so the probe and the setting apply as written.

**Already proven on a real AM3** (the roadmap): USB serial connect, solar tracking, automatic calibration and guiding ran.

**Never run on a real mount:** the stuck guide pulse seen 2026-12-15 (a 0.4 s pulse that ran 14 s, issue #539) and the driver's pulse-end confirmation that answers it (read at +0.4 s, resend the stops, `guide_pulse_stuck`); real-length `:Mg` pulses (PR 22c, #664, switched off by default); whether `:Q#` also stops tracking; Bluetooth and Wi-Fi in the probe script.

**For a different mount (not today).** The probe and the setting were written for the AM3, the only ZWO mount whose protocol was ever checked (firmware 1.8.8, over USB and Bluetooth). An AM5 (or AM5N) answers `:GVP#` as `AM5`; the app's driver (`crates/mount/src/zwo.rs`) accepts it and treats it like the AM3, and the probe's commands are the same, but **nobody has run the probe or the real-length setting on an AM5**: whether an AM5 keeps the same 3-second cap, the same guide flag (the digit after `GM`) and the same pulse timing is unknown. The probe prints the model in its first step and says so if it is not an AM3. On an AM5 the numbers are the first ever taken: valid as data, not as a check of old data, and a pass there is a pass for that mount only. If the mount is an AM5, say so in every note that comes back.

**Which links.** Three exist in the probe; the app has two.

| Link | Probe | The SkyCtl app | Note |
|---|---|---|---|
| USB serial (the mount's USB cable to the computer or the Pi; `/dev/ttyACM0` on Linux, `/dev/cu.usbmodem...` on a Mac) | yes | yes | The one that matters most: the app uses it on the Pi. |
| Bluetooth (`ble://<name the mount advertises>`, `AM3_...` or `AM5_...`; needs `pip install bleak`) | yes, never run on a real mount | yes | The mount accepts one Bluetooth client: close the phone app and stop the service. |
| Wi-Fi, TCP port 4030 (`tcp://<mount address>:4030`) | yes, never run on a real mount, and the port is from ZWO's published protocol, unchecked | **no** (SkyCtl has no Wi-Fi driver) | Optional. A result here proves nothing for the app: skip it unless USB and Bluetooth are done. |

**What the owner plugs in and does, in order.** The probe needs no camera and no picture: it reads the mount's own position. With an H-alpha telescope on the Sun there is no risk to the camera and none from the probe (it moves the mount by arcseconds at most, with the telescope's own filter in place); a telescope without a solar filter must be capped or pointed away from the Sun.

1. Read the top of `scripts/probe-zwo-pulse.py`. On the computer first `python3 scripts/probe-zwo-pulse.py --dry-run` (a fake mount: nothing moves; it shows every prompt) and `python3 scripts/test_probe_zwo_pulse.py`.
2. **Stop the service** so nothing else talks to the mount (`sudo systemctl stop skyctl` on the Pi; close the phone app too). The mount tracking, cables clear, a hand near the power switch.
3. On the machine that has the mount's USB cable: `python3 scripts/probe-zwo-pulse.py /dev/ttyACM0 --out ~/probe-out` (USB). Then the same with Bluetooth: `python3 scripts/probe-zwo-pulse.py ble://<name> --out ~/probe-out`. The plan wants both.
4. Every group of commands is shown and waits for `y`. `q` at any time sends the four stops and ends. It never sends `:Q#`, a slew or a setting other than the guide rate. It starts with the shortest pulses and the declination axis.
5. What it measures: per length (10, 20, 50, 100, 200, 400, 1000, 2500 ms) the time the guide flag stays on, and the displacement per pulse against the expected one (rate x length), north and south, east and west. The right ascension is read to 15 arcsec, so only declination is judged; right ascension is shown.
6. Bring back: `zwo-pulse-<stamp>.csv` and the summary for each link (nothing in them places the mount; check by eye before you send them: no port, address or coordinate). If the first ratios are close to the limit, run once more with `--repeats 50 --lengths 20,50,100 --axes dec`.
7. **What a pass looks like in numbers (R8):** in the summary, for every length from 50 ms up, the Dec ratio (measured displacement divided by expected) is between 0.75 and 1.25 on both links, and no pulse left the guide flag on (the summary lists any that did). The summary prints a line `THIS RUN: every Dec ratio from 50 ms up is inside 0.75 to 1.25` when that holds. Below 100 ms a ratio far from 1 means the mount rounds a short pulse up or ignores it: that is a result, not a failure of the script. The owner decides; the setting stays off for one release in any case.

If a pulse does not end: `q`, then the power switch.

## The numbers to bring back (one list)

Press-to-halt for the mount, EAF and rotator (step 3); the HAE69C stop log lines and whether `:Q#` timed out (4); `mount_stop_confirmed` after a settle (5); every red-theme and iPhone finding with the iOS version (2, 6); the probe's two CSVs and summaries (7); the Sun session's `frame_gap`, dropped frames, `engine_stalled`, `guide_response` and `guide_pulse_stuck` with the switch off and on (9); the camera-thread file's numbers (10). Put them in `docs/project/hardware-checklist.md` as usual and comment the evidence on the issues.

## The way back

- **To 0.27.0:** `scp dist-0.27.0/skyctl_*_arm64.deb user@host:/tmp/` then `sudo apt-get install -y --allow-downgrades -o Dpkg::Options::=--force-confold /tmp/skyctl_*_arm64.deb`, then check `systemctl is-active skyctl`. The 22c and camera-thread switches are environment variables only: removing the drop-in (`sudo systemctl revert skyctl`) is enough for them on any build. Settings and calibrations are not changed by the deploy.
- A recording that was running must not be interrupted by any of this: deploy only when idle (the script refuses otherwise; `--force` is not for the field day).
- **After the day:** nothing from `fd-field-day` is merged. Each FIELD-DAY pull request is merged (or closed) on its own, by the owner, after its numbers are in.
