# Celestron mounts: proposal (2026-12-24)

Research and design. Code was read on `origin/main` at `3cda8a46`. No mount was sent anything.

**Decided by the owner, 2026-12-24** (section 6): the hand control by serial cable first (no AUX bus, no WiFi yet); a 6SE that refuses timed guide pulses is shipped tracking-only, with guiding greyed with its reason (no guiding by Go to nudges); the Celestron equatorial models are in the same driver, marked untested. The tester is a volunteer with a NexStar 6SE and an EQ6 on Windows. Stage 3 waits for the real mount.

**Stage 0 is built** (tested on simulators only). What it did differently from section 4: the field does not rotate in the simulator (the guider holds a centre, which a turn about it does not move); the pointing offset is neither learned nor applied in alt-az; the star calibration store is left as it was, because star guiding is refused in alt-az; the Flip cell of the vitals strip still says the flip is off (its alt-az state waits for the mockup); the parallactic angle is not yet written to the recording's sidecar.

**The question:** "We need another agent to support Celestron mounts, some alt-az like the NexStar 6SE. For planetary, I guess our calibration would deal with it fine?"

**Short answer:**

- **The calibration's directions hold on an alt-az mount. Four other things do not:**
  - its azimuth gain changes with altitude;
  - the saved calibration is refused after the target crosses the meridian (the pier-side rule);
  - the altitude axis turns round at the meridian, where gear backlash shows;
  - nobody knows yet whether the 6SE's motors accept a timed guide pulse.

  All four are small and can be tested on a simulator, except the last, which only the real mount can answer (section 2.2).
- **The driver to write first talks to the hand control** (Celestron's NexStar serial protocol, 9600 bit/s, USB on a NexStar+ hand control).
  - The hand control keeps the alignment, does the Go to and tracks in alt-az.
  - The same driver covers Celestron's equatorial mounts (AVX, CGEM, CGX), mostly for free.
- **A tester exists:** a 6SE owner who runs Windows. The checklist in section 5 is written for a non-developer.

Marks used below: **[P1]** Celestron's NexStar Communication Protocol, **[AUX10]** Paquette's NexStar AUX Command Set 1.0 (2003), **[INDI]** the INDI drivers, described here and not copied. **UNVERIFIED** means no primary or well-known source was found.

---

**Stages 1 and 2 are built** (a fake hand control only). One 6SE was read with `tools/celestron-probe` on 2026-12-24 (nothing moved): hand control 5.36, model code 11 rather than 12, motor firmware 5.20, about 285 ms through the pass-through, and "guide pulse active" (0x27) answering 1 on both axes while idle. So the driver is **tracking only** unless started with `SKYCTL_CELESTRON_GUIDE=1`, never reads 0x27 (no `pulse_watch`, unlike section 3), and waits for a movement result before guiding is offered.

---

## 1. Protocols

### 1.1 Hand-control serial protocol (the one to use first)

The source for this section is P1 ([mirror](https://www.as.up.krakow.pl/rzeczy/1154108406_nexstarcommprot.pdf); nexstarsite says v1.2 covers hand controls up to 4.12: <https://nexstarsite.com/PCControl/ProgrammingNexStar.htm>). P1 covers the NexStar GPS, i-Series, SE, GT, CPC, SLT, Advanced GT and CGE.

**Link and replies**

- 9600 bit/s, 8N1, no flow control.
- Every reply ends with `#`. Allow up to 3.5 s for it (P1; INDI waits 5 s).
- A command sent before the last reply arrived is dropped or its reply is mismatched. So: one command at a time, and stray input is dropped before each command (as the iOptron driver does).

**Model and version**

| Command | What it does | Hand-control version |
|---|---|---|
| `V` | Version, 2 bytes | 1.2+ |
| `m` | Model, 1 byte (codes below) | 2.2+ |
| `K`x | Echo (a harmless probe) | 1.2+ |
| `P`,1,dev,0xFE,0,0,0,2 | Version of a device on the bus | |

Model codes:

- From P1: 4 i-Series SE, 11 4/5 SE, **12 6/8 SE**, 9 CPC, 7 SLT, 5 CGE, 6 Advanced GT.
- From INDI's longer table: 14 CGEM, 16 SkyProdigy, 17 CPC Deluxe, 20 AVX, 22 Evolution, 23 CGX, 24 CGX-L, 25 AstroFi.

**Alignment and Go to**

| Command | What it does | Hand-control version |
|---|---|---|
| `J` | Aligned? (a raw 0/1 byte) | 1.2+ |
| `L` | Go to in progress? (ASCII "0"/"1") | 1.2+ |
| `M` | Cancel the Go to | 1.2+ |
| `e` / `E` | Read RA/Dec (precise 32-bit / standard 16-bit) | 1.6+ / 1.2+ |
| `z` / `Z` | Read Az/Alt (precise / standard) | 2.2+ / 1.2+ |
| `r` / `R` | Go to RA/Dec (precise / standard); reply `#` | 1.6+ / 1.2+ |
| `b` / `B` | Go to Az/Alt (precise / standard) | 2.2+ / 1.2+ |
| `s` / `S` | Sync to RA/Dec | 4.10+ |

- **A Go to by RA/Dec does not work unless the mount is aligned.** Before alignment, RA/Dec means nothing and Az/Alt is relative to the power-on position.
- Positions are a fraction of one turn: 16-bit (`XXXX,YYYY#`, about 20″ a step) or 32-bit with the upper 24 bits used (about 0.08″).

**Tracking**

- `t` reads the mode and `T`+byte sets it (2.3+ to read, 1.6+ to set).
- Values: 0 off, 1 alt-az, 2 EQ North, 3 EQ South.
- Quirk: on CGE and Advanced GT hand controls 3.01 to 3.04, EQ North is 1 and EQ South is 2. **This is how the driver tells alt-az from equatorial (`MountState.alt_az`).**

**Slewing (for the pad)**

- Variable rate: `P`,3,dev,6 or 7,rateHi,rateLo,0,0. dev is 16 for Az/RA and 17 for Alt/Dec; 6 is positive and 7 negative; the rate is 4 × arcsec/s (1.6+).
- Fixed rate: `P`,2,dev,0x24 or 0x25,rate 0 to 9,0,0,0. Rate 0 stops.
- P1: a slew usually fights the tracking (turn tracking off, slew, turn it back on). The exception is an equatorial mount at fixed rates 1 and 2, which do not override tracking ("can simulate autoguiding").
- **So the pad on alt-az must save the tracking mode, set it off, slew, and set it back,** never leaving tracking off after a move of ours.

**Site and time**

- `W`/`w` set and read the site, `H`/`h` the time, all as binary bytes (2.3+).
- The hand control holds a UTC offset and a DST flag.
- `h`/`w` read the hand control's own values, not the GPS's.

**Park and other commands**

- **There is no park command in P1.** INDI parks by a Go to to a stored Az/Alt, then may hibernate.
- `x` hibernate, `y` wake and `p` pier side (equatorial only) are used by INDI from hand control 4.22 and 4.15. **UNVERIFIED** in any Celestron document.

**Solar and lunar rate on alt-az: no serial command was found.**

- AUX10's motor-controller "guide rate" command takes the special values 0xFFFF, 0xFFFE and 0xFFFD (sidereal, solar, lunar) on a single axis. That fits the RA axis of an equatorial mount.
- In alt-az the hand control computes both axis rates itself, from the rate chosen in its own menu.
- So on alt-az the driver says it cannot set the rate (`Unsupported`, with the reason "set Solar on the hand control"). **UNVERIFIED either way: a checklist item.**

### 1.2 Guide pulses and backlash (motor-controller commands through `P`)

**Timed guide pulse: `MC_AUX_GUIDE` 0x26**

- Sent as `P`,3,dev,0x26,rate,ticks,0,0.
- `rate` is a signed percent of sidereal. `ticks` are 10 ms, 0 to 255, so **2.55 s at most**: the same kind of ceiling as the ZWO AM3 (`MAX_PULSE_CHUNK`, 2.5 s, `crates/tracking/src/guiding.rs:56`).
- `0x27` reads "guide pulse active" (1 byte).
- `0x46`/`0x47` set and read the autoguide rate (percent = 100 × value / 256, AUX10).
- 0x26 and 0x27 are not in AUX10, so they are newer motor firmware. Source: INDI `celestrondriver.cpp`, `send_pulse` and `get_pulse_status`.
- **INDI's AUX driver uses 0x26 only when the mount is not alt-az.** On alt-az it turns the pulse into an RA/Dec offset of its own tracking target.
- **Whether the 6SE's motor controllers accept 0x26 at all is UNVERIFIED.** It is checklist item C3, the first thing that decides the guiding design (section 4, stage 2).
- The motor controllers do no sky conversion: a pulse moves one raw axis, azimuth or altitude. That is what our calibration measures anyway (section 2.2).

**Backlash (AUX10)**

- 0x10/0x11 set positive/negative backlash, 0x40/0x41 read them (8 bits each).
- 0xFC/0xFD read and set the Go to approach direction.
- On the hand control: Scope Setup > Anti-Backlash, per axis and per direction (<https://nexstarsite.com/OddsNEnds/Backlash.htm>).

**Gears**

- Celestron says the SE line uses **metal** gears (<https://www.celestron.com/blogs/knowledgebase/are-the-motors-and-gears-used-in-the-nexstar-se-line-the-same-as-those-used-in-the-nexstar-i>).
- nexstarsite says that only the CPC has worm drives, and that the other models use spur gears with "a good deal of backlash".
- **So the 6SE is not a worm drive: plan for large backlash.**

### 1.3 AUX bus (direct, or over WiFi): later, if at all

**Packet and line**

- Packet: `0x3B`, length (counts source, destination, id and data), source, destination, id, data, checksum. The checksum is the low byte of the two's complement of the sum from the length to the end of the data.
- The sender sees an echo of its own packet. Use source 0x03, because motor-controller firmware 3.0 always replies to 0x04 (AUX10).
- Line: TTL at 19200 bit/s, 8N1, with RTS/CTS. Pins: 1 CTS, 2 RX, 3 +12 V, 4 TX, 5 GND, 6 RTS. **A cable wired wrongly puts 12 V somewhere it should not be.**

**Device ids**

- AUX10: 0x01 main board, 0x04 hand control, 0x10 Az/RA motor, 0x11 Alt/Dec motor, 0xB0 GPS.
- INDI adds 0x0D NexStar+ hand control, 0x12 focuser, 0x20 app, 0xB5 WiFi, 0xB6 battery.

**Motor commands**

- 01 read position, 02 fast Go to, 04 set position, 06/07 rate.
- 13 slew done (0x00 not done, 0xFF done), 17 slow Go to, 24/25 move at rate 0 to 9, 38 to 3C cord wrap, FE version.
- An encoder turn is 2^24 counts. In alt-az the hand control recomputes each axis's rate every 30 s (AUX10).

**WiFi (SkyPortal WiFi module, Evolution's built-in WiFi)**

- INDI's default is TCP `1.2.3.4:2000` in the module's own access-point mode.
- **UNVERIFIED as official.** A forum user could not reach it, and no latency figures were found.

**Running without the hand control**

- INDI's AUX driver talks to the motors directly and does its own alignment; the hand control is "optional".
- Users report the hand control may interfere, and that it is needed once for the index.
- Whether a bare SE base runs with no hand control is **UNVERIFIED**.

**Why not first.** Going direct to the motors makes SkyCtl the owner of the pointing model, the alt-az tracking loop, the cord wrap and the slew limits: INDI's AUX driver is still "beta, no slew limits, not for unattended use" by its own README. That is weeks of work and a new class of safety risk (slews near the Sun) with no gain for planets.

### 1.4 Ports and cables (what the tester needs)

**Through the hand control (recommended)**

- A **NexStar+** hand control has a mini-USB port at its base, with a Prolific PL2303 USB-serial chip inside (<https://nexstarsite.com/PCControl/USBDrivers.htm>). A plain mini-USB cable is all that is needed. On Windows it shows up as a COM port.
- **UNVERIFIED:** whether Windows' current Prolific driver accepts that chip. Prolific's newer Windows drivers refuse some older or counterfeit PL2303 chips; this is common knowledge, not checked for Celestron.
- An older **NexStar** hand control (no USB port) needs Celestron's RS-232 cable (RJ-22 at the hand control's base to DB9) and a USB-serial adapter.

**Into the mount's AUX port**

- Celestron's knowledge base says the NexStar SE has **one** AUX port (<https://www.celestron.com/blogs/knowledgebase/what-are-the-aux-ports-on-my-computerized-telescope-for>).
- A SkyPortal WiFi module or a Celestron USB-to-AUX cable plugs in there. That is the AUX route, not the first version.
- The 6SE has no ST-4 autoguide port unless the separate "AUX/AG" board is fitted.

### 1.5 Open implementations and licences (nothing copied)

| Code | Licence | Use here |
|---|---|---|
| INDI `indi_celestron_gps` (celestrondriver) | LGPL-2.1+ | Read for behaviour only; no code taken |
| INDI `indi_celestron_aux` | LGPL-2.1+ | Read for behaviour only (beta by its own README) |
| `jochym/caux-simulator` (AUX simulator, used by INDI's tests) | GPL-3.0+ | Not vendored. It could run as an outside process in a manual test at most; we write our own fake (section 4) |
| `jochym/nexstar-evo`, `auxdrv`, `platini2/celestron-aux` | GPL-3.0 | No |
| Stellarium NexStar plugin | GPL-2.0+ | No |
| `circuitqed/nexstar` (Python) | MIT | May be read |
| Rust `nexstar_rust` 0.1.0 | MIT/Apache-2.0 | Too young to depend on (0.1.0, 33 downloads); may be read |
| ASCOM Celestron Unified (Chris Rowland) | Free binary; source and licence UNVERIFIED | No |
| CPWI (Celestron) | Free, closed | No. It cannot share the port with another driver |

The driver is written from P1 and AUX10, which are protocol descriptions.

---

## 2. Alt-az in this codebase

### 2.1 What already knows about alt-az (the ZWO AM3/AM5 can run alt-az)

- `MountState.alt_az` exists (`crates/core/src/mount.rs:90-91`).
  - ZWO fills it from the `Z` flag of `:GU#` (`crates/mount/src/zwo.rs:330`); OnStep from its status (`crates/mount/src/onstep.rs:430`).
  - It is published (`crates/server/src/engine/publish.rs:361`) and shown as an "Alt-az" chip (`web/src/components/AimTab.tsx:238`).
- **Park:** the mount's own park is refused in alt-az (`crates/server/src/engine/park.rs:93,106`). The box park stores an (hour angle, Dec) pair, which is a fixed place on the horizon at one latitude, so it is correct on alt-az too.
- **Polar alignment** refuses alt-az (`crates/server/src/engine/polar.rs:132`, `crates/server/src/polar.rs:681`, `web/src/components/PolarRun.tsx:251,268`).
- The docs say to recalibrate "in alt-az mode, periodically" (`docs/reference/tracking-and-guiding.md:51`). No code does it.
- Axis names are already neutral: `Axis::Primary` is "RA / azimuth", `Secondary` is "Dec / altitude" (`crates/core/src/mount.rs:8-13`).

### 2.2 Does the guiding calibration work on alt-az?

**How it works now.** The solar, lunar and planetary calibrator moves each axis at 0.5× sidereal for 4 s and measures the image's unit vector and gain per axis (`Calibration`, `crates/tracking/src/guiding.rs:11-44`). The guider inverts that matrix.

**The directions: yes.** The camera is fixed to the tube, and the tube to the altitude axis. A small azimuth move shifts the picture along the camera's own "horizontal", and an altitude move along its "vertical", wherever the target is. Those two directions stay put in the camera frame all night: no pier side, no flip, nothing turns them over.

Field rotation turns the planet or the Sun about its own centre. The guider holds a centroid (the one Sun model, `sunmodel.rs`), so it does not see the rotation.

**What must change:**

1. **Azimuth gain follows cos(altitude).**
   - An azimuth turn of θ moves the sky by θ·cos(alt). `Calibration.rate[0]` (px/s at 1×) is right only at the altitude it was measured at.
   - Calibrated at 30° (cos 0.87) and guided at 60° (cos 0.50), the guider believes each pulse does 1.7 times what it does. Its corrections are then too small: safe but slow.
   - The other way round, they are 1.7 times too large: overshoot and oscillation. The guider's divergence check may then stop guiding.
   - **The fix:** store the altitude in the calibration and scale `rate[0]` by cos(alt_now)/cos(alt_cal). The star guider already does exactly this for RA with cos(Dec) (`ra_rate_at`, `crates/tracking/src/starguide.rs:717-721`).
   - The equatorial path does not need it. In equatorial mode the RA gain goes with cos(Dec), which hardly moves during a solar or planetary session, and that is why the solar calibrator never scaled it.
2. **Near the zenith the azimuth gain goes to zero (the "keyhole").**
   - Above about 80° of altitude a sky correction of 1″ needs more than 5″ of azimuth, and the hand control's own tracking already struggles.
   - **The fix:** guiding pauses above a set altitude (proposed 80°) with a reason. Rule from the spec: never act on one measurement, never chase.
3. **The saved calibration's pier side breaks at the meridian.**
   - `calstore` stamps the calibration with the sign of the hour angle (`crates/server/src/engine/guide.rs:420,424`, `crates/server/src/calstore.rs:55-56`).
   - The restore refuses "made on the east side, now on the west side, with no meridian flip on record" (`calstore.rs:98-104`, called from `engine/guide.rs:565-580`). Without an equatorial mount there is no flip, so an alt-az user who calibrated before the transit loses the calibration after it, for no reason.
   - **The fix:** on `alt_az == Some(true)` save and restore with no side, and never turn the calibration over (`crates/tracking/src/flip.rs:21`). The star calibration store has the same rule (`crates/server/src/engine/star_calibrate.rs:192,232`).
4. **Backlash: the altitude axis turns round at the meridian.**
   - The altitude of any target rises, then falls. Near the transit the altitude rate passes through zero and the gears' play is taken up the other way: expect a stall or a jump of the altitude axis there.
   - Also: wherever the tracking rate of an axis is smaller than the guide rate (0.2×, 0.8× when far off), a correction against the tracking direction reverses the motor and meets the play. That always happens on altitude near the transit, and on azimuth low in the sky, where its rate is smallest.
   - On spur gears (section 1.2) the play is large.
   - What exists:
     - The solar calibrator clears Dec's backlash before measuring, **on the Moon only** (`clear_backlash`, `crates/tracking/src/guiding.rs:1407-1408,1783-1789`).
     - The star guider (deep sky) has Dec backlash compensation (`crates/tracking/src/starguide.rs:729-736`). The solar guider does not.
     - The Dec dead band (`guiding.rs:213-216`) applies to the secondary axis.
   - **The fixes:**
     - clear the secondary axis's play before measuring it on every profile when `alt_az`;
     - write the measured play to the calibration report;
     - set the hand control's own anti-backlash (stage 3);
     - test a transit on the alt-az simulator with a 10 to 30 px dead zone. Backlash compensation in the solar guider is a later step, only if the tester's numbers ask for it.
5. **"North and east" do not hold in alt-az.**
   - `guide_sky_signs` says what a positive guide pulse does on the sky (`crates/core/src/mount.rs:223-225`). The ZWO driver returns `(1, 1)` (east, north) even when its mount is in alt-az mode (`crates/mount/src/zwo.rs:502`). It is used by the pointing offset (ADR 0047).
   - **The fix:** `None` while `alt_az`, so nothing relies on it. This is a latent bug for the AM3/AM5 in alt-az today.
6. **The guide command itself.** On the 6SE it must be the motor's timed pulse (0x26), which is unverified (section 1.2). If the SE refuses it, `pulse_guide` must return `Unsupported` and never fall back to an open-ended slew (the trait's rule, `crates/core/src/mount.rs:229-238`). Guiding is then greyed with its reason, and section 4 says what to do.

**Verdict for planets:** yes, after items 1, 3, 5 and a pause near the zenith (2). These are small changes, testable on a simulator. Item 4 needs the real mount to size, and item 6 decides whether there is guiding at all on a 6SE.

### 2.3 Every other place that assumes an equatorial mount

| Area | Where | On alt-az | Proposed |
|---|---|---|---|
| Automatic meridian flip | `crates/server/src/engine/flip.rs:194-203` reads the mount's RA against sidereal time (`engine/mount.rs:67-73`) and does **not** look at `alt_az`. It is off by default (`engine/types.rs:43`), but an alt-az user who switches it on gets a "flip" at the transit | Wrong | Refuse and grey "Automatic flip" with its reason; the Flip cell of the vitals strip (ADR 0078) shows "no flip (alt-az)" |
| Manual flip, flip jump, turned-over calibration | `engine/flip.rs`, `crates/tracking/src/flip.rs:14-30`, `flipjump.rs` | Meaningless | Refuse with a reason |
| Pier side of the pointing offset | `calstore::pointing_side_of` (`calstore.rs:84-85`) | Meaningless; the offset flips side at the transit | No side when `alt_az` |
| Slew path limits | `crates/server/src/mountlimits.rs:5-7`: "a straight line in (hour angle, declination), the two axes of an equatorial mount turning together" | Wrong path model (the hand control drives Az and Alt) | Judge the target only when `alt_az` and say so; an Az/Alt path model is later |
| Sun guard | `crates/server/src/engine/goto_point.rs:12,101-128` judges the target's distance from the Sun | Correct (frame-free). The hand control's own path is not modelled, as for every other mount today | Unchanged; checklist item |
| Go to | `Mount::goto_equatorial` (`mount.rs:159`) | Correct: the hand control converts RA/Dec, but only after an alignment | Driver refuses with "align the mount on its hand control first" when `J` = 0 |
| Pointing offsets east/north | `crates/server/src/aim.rs:43` (RA + east/cos Dec) | Correct: sky frame, sent as RA/Dec | Unchanged |
| Sky flats at the zenith | `crates/server/src/runend.rs:133-137` | The keyhole: the azimuth must spin | Deep sky only, refused below |
| Star guider, star calibration, Guiding Assistant | `starguide.rs:717-721,1492` (RA rate by cos Dec), `starcal.rs:109`, `guideassist.rs:117` | Wrong axes and wrong gain law | Deep sky, refused below |
| Long exposures, deep sky | The deep-sky product as a whole; `docs/project/deep-sky/plan.md:23` already lists "refusing an AM5 in alt-az mode" as later | Field rotation smears exposures over a few seconds | **Refuse deep-sky runs, star guiding and polar alignment on `alt_az == Some(true)`, with the reason** (greyed, per ADR 0021). Already done for polar alignment |
| Stacking | `crates/stack/src/align.rs:1` (translation only); `multipoint.rs` (local shifts) | Field rotation is a turn about the target | See below |
| FITS rotation card | `crates/capture/src/fits.rs:18-21` (`OBJCTROT` from a rotator) | Not set without a rotator | Record `alt_az` and the parallactic angle at the start and end in the recording's sidecar, for a later derotation |
| Tracking rates | `Mount::set_tracking_rate` (`mount.rs:212-214`) | The hand control's own setting on alt-az (section 1.1) | Grey "Solar" and "Lunar" with "set it on the hand control" if C6 shows no serial command |
| Probing serial ports | `crates/mount/src/lib.rs:18-30`: ZWO's `:GVP#` goes first. On a NexStar hand control `V` and `P` are commands, and `P` swallows the next 7 bytes as a pass-through (to a device id that is not a motor: probably harmless, **UNVERIFIED**) | Risky | Put the Celestron probe (`K`x echo, then `V`, `m`) **first**. LX200-style and Sky-Watcher boards ignore bytes without a leading `:` |

**Field rotation, in numbers.** The rate is ω = Ω·cos(latitude)·cos(azimuth)/cos(altitude), with Ω = 15.04″/s. At latitude 40°, on the meridian:

| Altitude | Field rotation |
|---|---|
| 45° | about 16°/h |
| 70° | about 34°/h |

At 45°, over 60 s, that is 0.27°:

- **A planet** (Jupiter 45″ at 0.2″/px, a radius of about 110 px): about 0.5 px at the limb per minute. Planetary videos of 1 to 2 minutes are fine without derotation.
- **The Sun's full disc** (radius 1000 px): about 5 px at the limb per minute, about 1 px in a 15 s burst. Multi-point alignment absorbs that locally.
- **What is not fine:** solar time-lapses and animations (each burst turned), mosaics, and anything long. These need a derotation step in the stacker: a known turn about the disc centre, from the recorded parallactic angle. That is a later stage.

### 2.4 The Celestron equatorial mounts (AVX, CGEM, CGX, CGE Pro, CPC on a wedge)

**Almost free, with the same driver.**

- The hand-control protocol is the same.
- Tracking mode 2 or 3 says equatorial, so `alt_az` is `Some(false)` and everything equatorial in the app applies as it is: the pier side from the hour angle, the flip, the turned-over calibration.
- Guide pulses through 0x26 are what INDI uses on equatorial mounts.
- The solar and lunar rates have the special values 0xFFFE and 0xFFFD on the RA motor's rate command (AUX10).
- Sync needs hand control 4.10+.

**What is not free:**

- The pier side (`p`, 4.15+, **UNVERIFIED**) and `dec_guide_follows_pier`, unknown (the safe default `false` stays).
- The hand control's own meridian behaviour (CGX and AVX settings), which can turn the mount at a Go to without our flip.
- No native park, so the box park (ADR 0074) is used.

Nobody in reach has one, so equatorial support ships marked "untested" until a tester reports.

---

## 3. What the driver looks like

**Shape**

- A new `crates/mount/src/celestron.rs`, `Celestron<P: Port>`, generic over the port as `onstep.rs` is (its `Mock` in `onstep.rs:515-541` is the pattern).
- It is added to `DRIVERS` and `connect_with` (`crates/mount/src/lib.rs:15,47-73`).
- Pure Rust (the `serialport` crate), so no Cargo feature is needed.
- Windows uses COM ports through the same crate. The Windows work in progress owns `crates/core/src/serial.rs` (it uses the Unix `TTYPort` at line 31).

**State and connection**

- `info()`: "Celestron <model> (HC <version>)".
- `state()`:
  - tracking from `t`, with the mode kept;
  - slewing from `L`;
  - `alt_az` from `t` = 1;
  - park: `None` (box park).
- `equatorial()`: `e`.
- `link()`: usb.
- The probe is `K`x, then `V` and `m`. A hand control that answers `J` = 0 is connected but "not aligned". That is shown, and Go to and Sync are refused with the reason.

**Site, time, Go to, sync**

- `read_site_time` / `set_site_time`: `w`/`W`, `h`/`H` (binary). UTC offset and DST follow ADR 0023's comparison.
- `goto_equatorial`: `r`, only when aligned. `sync_equatorial`: `s`, hand control 4.10+.

**Tracking and the pad**

- `set_tracking`: `T` with the saved mode (1 on alt-az, 2/3 equatorial), never inventing the mode.
- `set_tracking_rate`: on equatorial, the RA motor's rate command with 0xFFFF, 0xFFFE or 0xFFFD; on alt-az, `Unsupported` until C6 says otherwise. `tracking_rate()`: `None` on alt-az.
- `slew` (the pad): the variable rate through `P` on dev 16/17.
  - On alt-az, tracking is set off for the move and back to the saved mode at the stop, as P1 asks.
  - `slew_speeds`: the hand control's nine fixed rates, about 2× to 3°/s (P1: rate 9 is 3°/s on GT models; per model: **UNVERIFIED**).
- `stop`: `M`, then rate 0 on both motors, then tracking restored. `stop_again`: the same, once.

**Guiding**

- `pulse_guide` / `guide_for`: 0x26 per axis, at most 2550 ms a command (the guider's 2.5 s chunks fit), the rate as a signed percent.
- `pulse_watch`: reads 0x27 after the expected end, like the ZWO driver's confirmation (AGENTS.md, 2026-12-15).
- `guide`: a 0x26 pulse of 2.5 s (bounded, never open-ended).
- If the motor refuses 0x26, all three return `Unsupported` with the reason.

**Everything else**

- `guide_sky_signs`: `None` on alt-az; on equatorial, set only after a checklist run.
- `position_starts_at_power_on`: `false`, but a hand control that lost its alignment (`J` = 0 after a reconnect) is treated like issue #600: the position is not trusted.

**Not used:** hibernate, AUX direct, WiFi, the hand control's own cord-wrap settings (read only, later), 16-bit commands (only on hand controls older than 1.6, which are refused with a reason).

---

## 4. Staged plan

Agent effort is in focused agent-days, review not counted. Every stage runs on simulators and mocks, and says "tested on simulators only" until the tester reports.

### Stage 0: alt-az correctness in shared code (about 3 days, `ci:full`: guiding, calstore, flip)

This benefits the ZWO AM3/AM5 in alt-az mode today, with no Celestron code.

1. Calstore and the star calstore: no pier side when `alt_az`, no turn-over (2.2 item 3).
2. The calibration keeps its altitude; the guider scales the primary gain by cos(alt) when `alt_az` (2.2 item 1). It is a new field with a serde default, so old files load with no scaling.
3. Guiding pauses above 80° altitude on alt-az, with its reason (2.2 item 2).
4. The calibrator clears the secondary axis's play on every profile when `alt_az` (2.2 item 4).
5. ZWO `guide_sky_signs`: `None` in alt-az (2.2 item 5).
6. The automatic and manual flip are refused on alt-az; the slew path check judges the target only, with a note in the reason.
7. Deep sky refuses a run, star guiding and the Guiding Assistant on alt-az, with the reason (polar alignment already does).
8. **The simulator gets an alt-az mode** (`SKYCTL_SIM_MOUNT_ALTAZ=1`). The primary axis's gain follows cos(alt), the secondary's tracking rate reverses at the transit with a set dead zone (`World.backlash` in the guiding tests shows how), the field rotates, and there is a keyhole. Closed-loop tests go in `guiding.rs`: a transit, a session from 30° to 70°, a restore after the transit. A `scripts/sim/altaz-planet.sh` scenario is added.
9. Docs: `docs/reference/tracking-and-guiding.md` (alt-az section), `docs/guide/track.md`.

### Stage 1: Celestron hand-control driver without guiding (about 3 to 4 days)

- What section 3 describes, without `pulse_guide`. Mock-I/O tests cover every command's bytes, the binary site and time encoding (negative longitude, UTC offset 256−n, DST), the 3.01 to 3.04 tracking-mode quirk, `J` = 0 refusals, the pad's tracking off and back on, a dropped reply, and stray input.
- **A protocol fake** (`crates/mount/tests/` or a `celestron_sim` test helper): a small hand-control state machine (aligned or not, tracking mode, Go to in progress for N polls, positions) written from P1, not from GPL simulators. The engine's scenario harness can run a whole session on it.
- The Celestron probe goes first in `detect()`.
- `docs/reference/hardware.md`, `docs/guide/` (connecting a Celestron: align on the hand control first, choose Solar on the hand control).

### Stage 2: guiding (about 2 days, then hardware)

- 0x26 / 0x27 as in section 3, with mock tests.
- **The decision point is checklist item C3.**
  - If the 6SE accepts 0x26, the solar and planetary guider runs as on the AM3, with stage 0's scaling.
  - If it refuses, guiding is greyed on that mount with "this mount's motors do not take guide pulses". Planetary short videos rely on the hand control's tracking plus the pad (decision 2).

### Stage 3: tuning on the real mount and the equatorial models (1 to 2 days, needs the tester)

- Size the backlash from C8 and decide whether the solar guider needs altitude backlash compensation. Read the hand control's anti-backlash values (0x40/0x41) into the debug state.
- Equatorial Celestron: 0x26, RA rate values, the pier side. Marked untested until someone reports.

### Later, not proposed now

- AUX direct and WiFi (section 1.3), weeks of work.
- Derotation in the stacker from the recorded parallactic angle.
- An Az/Alt slew-path model.

### UI changes (mockups first: ADR 0021, ADR 0078, the design guides)

All of these are greyed with the reason written under them, never hidden.

- The Flip cell and "Automatic flip": "Alt-az mount: no meridian flip."
- Go to and Sync while `J` = 0: "Align the mount on its hand control first."
- Solar and Lunar rate on alt-az: "Choose the rate on the hand control."
- Guiding when the motors refuse 0x26, and above 80°: "Too close to the zenith on an alt-az mount."
- Deep-sky Run and star guiding: "An alt-az mount turns the field during long exposures."

Also:

- A **field-rotation hint** on the Record tab for long recordings on alt-az (degrees per minute now). This one is new, needs a mockup, and the owner chooses whether it is a chip or a line.
- Strings go through keys (ADR 0053), with tour and glossary entries for "alt-az" and "hand control alignment".
- **Mockups needed before any UI pull request:** the Flip cell in the alt-az state, the not-aligned state of the Aim tab, and the field-rotation hint.

---

## 5. Hardware checklist (for the tester; no developer knowledge needed)

**What to have**

- A NexStar 6SE with its hand control.
- A computer running SkyCtl (Windows for this tester).
- **A cable.** Look at the bottom of the hand control:
  - **a small USB socket (mini-USB) means NexStar+**: one mini-USB to USB cable;
  - **no USB socket**: Celestron's RS-232 PC cable (the hand control's small socket to a 9-pin plug) and a USB-serial adapter.

  Do not use the mount's AUX port for this test.
- A full-aperture **solar filter** on the front of the tube, with the finder removed or covered, for anything with the Sun. **Never point at the Sun without it.**

**Rules for every step**

- Keep a hand near the mount's power switch. If the mount moves when you did not ask it to, or keeps moving after STOP, **switch it off** and write down what happened.
- After each step, save the mount log from the app (Settings > Help and records, or `http://<computer>:8080/api/debug/mount`) and note the time.

**The steps**

| # | Step | What to look for | Answers |
|---|---|---|---|
| C1 | Connect without aligning: switch on, skip the alignment on the hand control, connect in SkyCtl | The app names the mount (model, hand control version) and says "not aligned"; nothing moves. On Windows: does the cable show as a COM port, or does Windows say the driver does not support the chip? | Probe, `V`/`m`/`J`, the Prolific driver |
| C2 | Align on the hand control (two stars at night, or Solar System Align on the Sun with the filter on), then let SkyCtl read it | "Aligned"; the app's RA/Dec and Alt/Az match the hand control's; the "Alt-az" chip shows | `e`, `z`, `t`, `alt_az` |
| C3 | Daytime, aligned, filter on, a distant terrestrial target or the Sun in view: Track tab > **Calibrate** | Does the picture move on each axis? If the app says the mount does not take guide pulses, write that down: it is the main answer of this test | **0x26 on the SE** |
| C4 | The pad at each speed, then STOP | It moves the right way at each speed, stops on STOP, and **keeps tracking afterwards** (the picture does not drift away) | Variable-rate slew, tracking restored |
| C5 | Send site and time from the app, then compare on the hand control | Same place and time, the same time zone and summer time | `W`/`H` encoding |
| C6 | Choose Solar on the hand control's tracking-rate menu, and see what the app shows; then try the rate buttons in the app | Does the app read it? Do the app's buttons change it? | Rate on alt-az |
| C7 | Go to a planet or the Moon (night), and Go to the Sun (filter on, daytime) | Lands near; the Sun guard refuses a target near the Sun; STOP during the Go to stops it | `r`, `L`, `M` |
| C8 | Guide on a planet or the Sun for 30 minutes **across the meridian** (the target highest in the south) | Does the picture jump or stall around the meridian? Note the guider's error graph and how long it took to settle | Backlash on altitude, stage 0's scaling |
| C9 | Unplug the USB cable for 10 s and plug it back in | The app finds the mount again and says whether the alignment is still there | Reconnect, `J` after a reconnect |
| C10 | Switch the mount off and on (alignment lost), and connect | Go to is greyed with "align on the hand control first" | Position not trusted |

Unrelated: the tester's Sky-Watcher EQ6 is already covered by the `skywatcher` driver (an EQDIR / USB cable to the mount's port, not through the SynScan hand control), and is checked the same way.

---

## 6. Decisions (the owner accepted the three recommendations, 2026-12-24)

1. **Talk to the hand control first, not the AUX bus or WiFi.**
   - *Recommended: yes.* The hand control keeps the alignment, the Go to and the alt-az tracking, and the cable is a plain mini-USB.
   - AUX/WiFi would make SkyCtl own the pointing model and slew safety for weeks of work. It could be considered later for an Evolution or AstroFi owner (WiFi only).
2. **If the 6SE refuses timed guide pulses (C3), ship it tracking-only.**
   - *Recommended: yes.* Guiding is greyed with the reason; for planets, the hand control's tracking with short videos and the pad to re-centre are usable.
   - The alternative is guiding by small RA/Dec Go to offsets through the hand control (what INDI's AUX driver does in its own loop). It is slow (each Go to takes seconds and meets the approach backlash) and would be a new guiding mode. Build it only if the tester's drift shows it is needed.
3. **Build the Celestron equatorial models in the same driver now, marked untested, or wait for a tester?**
   - *Recommended: build them in the same driver (they cost about a day more), marked "untested on a real mount"* in `docs/reference/hardware.md` and in `info()`, the way the QHY camera driver was shipped.

Stage 0 (shared alt-az correctness) is proposed as the first pull request whatever is decided. It fixes today's ZWO alt-az mode as well.
