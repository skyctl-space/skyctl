# Sky-Watcher Wave 150i on the beta driver: two trials (2026-12-09 and 10)

An unloaded Wave 150i at a northern site, on USB (STM32 virtual COM port) to an amd64 computer running local builds of the `toupcam-efw-wave` branch. The owner watched the mount through a webcam and drove the web UI. The commands and replies are taken from `GET /api/debug/mount`, and the positions come from read-only `GET /api/debug/mount-query` samples every 2 s. Times are UTC.

## The board

| Query | Reply | Meaning |
|---|---|---|
| `:e1`, `:e2` | `034245` | firmware 3.66 (0x42 = 66), mount type code 0x45 |
| `:a1` / `:a2` | `002E3B` / `00CA35` | 3 878 400 / 3 525 120 counts per revolution |
| `:b1` | `809FD5` | timer 14 000 000 Hz |
| `:g1`, `:g2` | `01` | high speed ratio 1 |
| `:X10002` / `:X20002` | `00ECB800` / `00D72800` | 15 513 600 / 14 100 480: exactly 4 times `:a` (GSS's resolution factor 4) |
| `:X10005` | `45034200` | the same mount code and firmware as `:e1` |

At power-on and after each restart of the server, `:X0003` divided by 4 matched `:j` minus 0x800000, which means both read-outs share the same zero. Once, after a restart, the RA read-outs differed by 256 counts (0.02 degrees). The driver absorbs any such difference at connection, and the difference was gone by the next Send home.

## Trial 1 (2026-12-09, the patch as it came, classic command set)

- **The RA direction was right.** The counts rise at 44.96 counts/s while the mount tracks (45.01 expected), and rising counts swing the counterweight east, which moves the telescope west. `RA_SIGN = +1` and `TRACK_DIR = '0'` are therefore right.
- **The pad's E and W were swapped**, because the driver took primary positive as west while the pad sends E as positive.
- **The tracking state was guessed from the board's status.** After a slow pad move, tracking was started on release even though it had been off. After a fast move (high speed mode), tracking was not resumed even though it had been on.
- **800x ran 2.2 times too fast** in the board's high speed mode, while 400x was right.

## The changes

- **Command sets chosen as Green Swamp Server (GSS) does**, using the same version threshold (above 0x032200, except the Star Adventurer and an AZ-GTi before 3.40). This board takes the advanced set: `:X02` velocity, `:X0504` stop and `:X04` Go to an absolute target.
- **Directions as in the ZWO driver and the pad.** Primary positive is east, against the tracking. North moves towards Dec count 0 (the pole), on either side of the pier.
- **Tracking is the driver's own state.** A pad move ends in the tracking the mount had before it.
- **Pier side fixed during trial 2.** `DEC_SIGN` went from +1 to -1 (see below).

## Trial 2 (2026-12-10, advanced command set)

| Action | Commands | Measured | Owner (webcam) |
|---|---|---|---|
| Send home from RA +15.2, Dec -3.3 deg | `:X104` and `:X204` with absolute targets, speed 0 | both axes on count 0 within 4.4 s | both axes turned, bar down |
| W 400x, 10 s | `:X102 0000000004654B74`, then `:X10504` | +16.8 deg at 18 000 counts/s; stopped 0.4 s after release | bar east |
| E 400x, 10 s | `:X102 FFFFFFFFFB9AB48C`, then `:X10504` | -15.4 deg | bar back down |
| S 400x, 6 s | `:X202 0000000003FECAEC` | Dec 0 to +10.0 deg (away from the pole) | hard to see on a bare saddle |
| N 400x, 6 s | `:X202 FFFFFFFFFC013514` | back to -0.2 deg | the saddle swung east as it came back |
| W 800x, 5.4 s | `:X102 0000000008CA96EC` (twice the 400x value) | **80 800 counts/s, 2.24 times the 36 000 expected**; 1.3 s to stop | bar east |
| E 800x | `:X102 FFFFFFFFF7356914` | 1.3 s and about 4 deg of travel after `:X10504` | bar back; the mount kept turning about 1 s after release |
| S 800x, 4 s | `:X202 FFFFFFFFF8026A28` | Dec -0.2 to -30.5 deg | the saddle tipped **east** |
| N 800x, two presses | `:X202 0000000007FD95D8` both times | -30.5 to -0.1 deg, then on through the pole to +15.6 deg | back, and past the pole |
| Tracking on | `:X102 000000000002D030` (184 368: the sidereal rate exactly) | **45.01 counts/s** over 70 s | — |
| W 800x while tracking | release sends `:X102 ...2D030` directly, with no stop | 45.01 counts/s afterwards, still tracking | tracking resumed |
| E 400x while tracking | the same | 45.02 counts/s | tracking resumed |
| Tracking off, then W 400x | `:X10504`, the move, `:X10504` | stays stopped, tracking off | tracking off |
| Go to Mars (hour angle +3.0 h, Dec +12) | `:X104`, `:X204`, two RA refinements, then tracking | RA -45.0 deg in < 7 s, Dec +78.0 deg in < 11 s; Dec exact, RA 0.035 deg (2 arcmin) behind | bar and saddle west |
| Send home from there | `:X104`, `:X204` to count 0 | exact; *At home* shown in the Aim tab | bar down |

### The side of the pier

The pointing model puts home at hour angle -6 h, which means that turning the Dec axis from home tips the telescope east, on the counts' side that `DEC_SIGN` names. On this Wave, falling Dec counts tip the saddle east. The owner saw it during the N move back from positive counts, and saw it again when predicted, during S into negative counts. So `DEC_SIGN` must be -1. With +1, every Go to would have aimed 12 h of hour angle away from its target. The pad's N and S do not depend on this sign, because it appears twice in their formula and cancels out. With the fix, the Go to Mars took the shorter way and ended with the telescope east of the pier, looking west, with the counterweight west.

### 800x

The velocity sent for 800x is exactly twice the 400x one, and the board runs it 2.24 times too fast. Trial 1 measured the same excess with the classic set in high speed mode. GSS's `AxisSlew_Advanced` works out the same value as this driver: rad/s × 1024, converted to steps with the `:a` ratio, times the resolution factor. The excess therefore comes from the board, above some rate between 400x and 800x that has not been found yet. The stop that follows takes about 1.3 s. The owner sees the same run-on with NINA and with INDI (EQMod).

## Open

- **The 800x excess.** Since 2026-12-11 the pad stops at 400x on this board (mount type `45`), as the project asked: 800x is no longer offered. Still open: where the excess starts, with speeds between 400x and 800x, which would let the pad go up to the highest right speed.
- **The RA lag after a Go to.** The last refinement comes 8 s before the tracking starts, which leaves RA 2 arcmin behind. The driver could aim where the target will be on arrival, or start tracking sooner.
- **N at the pole.** A press takes its direction when it starts, so a press that starts at the pole carries on through it. Should N stop at the pole instead?
- **Not yet tried:** the classic set on a real board (the owner will try an HEQ5), guide pulses, Sync, a loaded mount, and a night sky.


## Addendum, 2026-12-18: the Go to speed field of `:Xn04` made Home run away (issue #678)

In 0.29.0 SkyCtl sent a speed in the last 64-bit field of the advanced Go to, `:Xn04<target 32 bit><speed 64 bit>`: the Go to top speed setting, 400x by default on this board, in the unit assumed to be that of the velocity of `:Xn02`. A contributor's Home on a Wave 150i (firmware 3.66) sent `:X104000000000000000004654B74` (0.27.0: `:X104000000000000000000000000`). The mount did not stop at count 0: it turned RA at the board's own full Go to speed (about 7.5 degrees per second) for 27 s to +199 degrees (counts 8,594,237), through the counterweight-up half, until he stopped it with the pad; the tube was scratched. His reading is that the board takes the field as part of the target (0x04654B74 = 73,747,316 counts, about 4.75 turns). Not checked against the board's documentation. The meaning of this field is **unknown**: only 0 (the board's own speed, what 0.27.0 sent) is known to work. Since the fix every `:Xn04` carries 0, the setting is greyed, and the API refuses a non-zero value. Never send anything else there before a real board has been tried as in [the hardware checklist](hardware-checklist.md).

## Addendum, 2026-12-27: the pad speed limit is 700x

A contributor measured a real Wave 150i (firmware 3.66, RA unloaded, 1.0.0-beta2) with the debug speed test (issue #367). The rate sent via `:X102` is the hand pad's and the board holds it exactly up to 700x: `steady_multiple` was 400.1, 450.0, 499.8, 600.2 and 700.0 for 400, 450, 500, 600 and 700x, with a stop overrun of 0.22, 0.27, 0.34, 0.49 and 0.66 degrees. At 750x and 800x the board keeps accelerating to a plateau near 1795x (2.24 times too fast at 800x). The pad on this board therefore stops at 700x, no longer 400x. The text above is the report of 2026-12-10 as written.
