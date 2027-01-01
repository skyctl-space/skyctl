# Guide log, visualizer and replay tests: one design for the star guider

<!-- rustflare-legacy:file: a dated research note of 2026-12; its body keeps the name RustFlare and the rustflare-* crate names of the time -->

**Status (2027-01-01):** a design, not built as written. Main writes a guide log in PHD2's text format (`crates/tracking/src/guidelog.rs`) and keeps the session and event logs; there is no `rfgl` JSON Lines format, no replay harness with expectation files, no guide-log viewer and no `/api/guide/log` routes. Names in the text (`rustflare-*`, `RUSTFLARE_*`) are the old ones: read `skyctl-*`, `SKYCTL_*`.

Status: design research of 2026-12-14, not decided. Read with `deep-sky-idea-2026-12-14.md` and `phd2-port-research-2026-12-14.md`. Nothing here ran on a mount or a sky. The prototype is in `.local/research/guidelog-proto/` (section D.8).

**The idea in one paragraph.** The guide log is the product's memory, the test suite's input and the visualizer's file, so the three are designed as one thing: a versioned JSON Lines stream (`rfgl`, "RustFlare guide log") with one record per frame, one per calibration step, one per event and one per pulse acknowledgement, all on one monotonic clock. A test is a log plus a small TOML file of expectations at log steps; the harness replays the log through the guider and checks the expectations; adding a test means adding two files. The visualizer reads the same file live (a panel in the app) and offline (one static HTML file). PHD2 guide logs convert both ways, so PHD2's nine shipped logs are test data from day one and our logs open in PHD2 Log Viewer.

**What the prototype proved (numbers in D.8):** the 8 real PHD2 logs convert to the new format and back with **0 changed step rows out of 13,823**; replaying them through a Python port reproduces **exactly the 79 mismatches** the compiled PHD2 code gives (per log: 8, 0, 3, 13, 25, 30, 0, 0); on the way, **the real-log expectation caught two bugs in the port** that the synthetic tests had passed (Resist Switch kept updating its state after a veto; parameter changes reset the wrong state). A synthetic night with a broken meridian flip shows the failing expectation at the step where Dec runs away.

---

## (A) Requirements

### A.1 Who reads a guide log, and what they ask it

| Reader | How | The questions |
|---|---|---|
| **The guider's tests** (Rust, CI) | Replay the measurements, compare decisions | Does this guider make the same decisions as the logged one (or as PHD2)? Do the expectations at steps N, T, E hold? |
| **A human at the telescope** (phone or tablet, red light, cold) | Live panel in the app | Is it guiding well right now? Why did it stop? Is it the seeing or the mount? Can I start the next sub? |
| **An agent** over MCP or the REST API | `GET` a summary, a range, the analysis | Same as the human, as JSON: RMS, events, the "why" verdict with evidence step indices |
| **A user sending a log to the maintainer** | One file, attached to an issue | Everything needed to reproduce, nothing private |
| **The maintainer** (laptop, offline) | Standalone viewer, the replay CLI | Which step diverged first, which parameter, does the fix change it? |
| **The visualizer** | Parses the file | Needs a stable schema, times on everything, cheap to parse at 300k records |
| **PHD2 tooling** (PHD2 Log Viewer, forum helpers) | Exported PHD2-format text | Only PHD2's columns, PHD2's precision |

The questions, traced to the fields that answer them:

- *Why did it diverge?* Error by axis (`raw`), pulses (`cmd`, `a`), the calibration in force, each pulse's predicted effect (`exp_px`), star quality (`snr`, `mass`, `hfd`), algorithm state and veto reasons (`st`), pier side and flips. The 2026-12-13 Sun session is the cautionary tale: pulses and positions were in two files at two rates and the question could not be answered (`guidediag.rs` header).
- *Did the flip break the calibration?* The `flip` event (what was done to the calibration), then the sign agreement between Dec pulses and Dec error changes (computed by the analysis from raw material in the log).
- *Is the seeing the limit?* Total RMS against frame-to-frame RMS, the share of frames under min-move, the error's spectrum, HFD over time.
- *Is it periodic error?* The unguided RA reconstructed from error plus cumulative pulses (PHD2 Log Viewer's "undo RA corrections").
- *Is the mount answering?* Commanded versus acknowledged pulses and latency. *Lost frames?* `lost` steps with a reason; the gap-free `i` says whether the **log** lost lines.

### A.2 Constraints

- **Pi 5, long nights.** 8 h is 28,800 steps at 1 Hz, 288,000 at 10 Hz (short exposures; the solar guider's rate). Measured: **13 MB a night at 1 Hz, 135 MB at 10 Hz**, a quarter to a third gzipped (B.2).
- **The engine never waits on the SD card** (`asynclog.rs`), but `AsyncLog` drops lines when behind, and a log with a hole cannot be replayed. So: its own writer thread with a minute of buffer, a gap-free `i` in every record, a `gap` record on overflow; a replay refuses a range with a gap and says where.
- **Crash-safe streaming.** Append-only, one `write` per line, flush every second, `fsync` every 10 s and at close, an `end` record on a clean close. After a crash a reader skips the torn last line and reports the missing `end`. (PHD2 flushes every line; the SD card is slower.)
- **Privacy by default** (AGENTS.md): no site, serials, user-typed names, paths. **Subtle leaks:** hour angle + right ascension + UTC give the longitude; altitude + declination + hour angle give the latitude. So the header keeps hour angle and declination (Dec compensation, flips) and **not** RA, altitude or azimuth (PHD2 logs Alt/Az, `guidinglog.cpp:161`). `--with-pointing` adds them for the owner and marks `privacy:"full"`, which the sharing path refuses.
- **Names local, contents UTC** (ADR 0031): file name `guide_<local stamp>.rfgl.jsonl` in the local day folder; inside, a monotonic clock plus UTC anchors.
- **Backward and forward compatible** (fixtures live for years; a newer Pi sends logs to an older build), and **one format for the star guider, the PHD2 bridge and the solar guider**.

---

## (B) The log format

### B.1 Three candidates

| | JSON Lines, keyed records | Header + CSV (PHD2's way) | Binary columnar (Arrow IPC, Parquet, or our own) |
|---|---|---|---|
| Size, 8 h at 1 Hz (measured) | 13.5 MB raw, 3.9 MB gzip (full precision); 10.1 / 2.2 MB at 3 decimals | 2.5 MB raw, 0.8 MB gzip (PHD2's 18 columns only, 3 decimals) | about 3 MB raw estimated (25 float64 per step), 1.5-2 MB compressed |
| Streaming write, crash safety | Line per record, torn line detectable | Same | Needs row groups or a footer; a crash loses the open group unless framed |
| Nested data (algorithm state, pulse lists, events with details) | Natural | Free-text `INFO:` lines, positional columns; PHD2's `INFO` lines carry no time at all | Schema per record kind; awkward for events |
| Schema evolution | Add a field, readers ignore unknown ones | Adding a column breaks positional readers | Good with Arrow schemas, but a new dependency on the Pi, in the viewer and in tests |
| Human/agent readable | `grep`, `jq`, a text editor, an agent's context | Yes | No |
| Parse cost in a browser (measured) | 362k records in 214 ms on an M4 | Faster | Fastest |
| Precedent in RustFlare | `events.jsonl`, `mount.jsonl`, session logs | none | none |

**Recommendation: JSON Lines with keyed records, full precision for algorithm inputs, gzip after close.** The size difference is real (5x against PHD2's CSV) but irrelevant at 1 Hz and manageable at 10 Hz; the binary format's advantages only matter for analysis of many nights, and a converter to Arrow/Parquet can come later for that. A "positional array" variant (step records as arrays, columns declared in the header) was measured at 292 bytes per step (full precision): 37% smaller, and it is what to switch to if 10 Hz logs turn out to matter; the reader can support both from the start by keying on `k`.

**Precision is a correctness decision, not a size one.** PHD2 logs 3 decimals, and that is the documented cause of most of its replay mismatches (a logged 0.150 can be 0.1496, below a min-move of 0.15: phd2-port research, c.2). Our log writes the algorithm's inputs (`cam`, `raw`, star position) with Rust's shortest round-trip representation (exact f64), so a replay of our own log is **bit-exact**, and the PHD2-format export rounds to 3 decimals like PHD2.

### B.2 Measured sizes (prototype `gen_synth.py`, 8 h, one guide star, dithers every 5 min)

| Variant | Bytes/step | 8 h at 1 Hz | 8 h at 10 Hz | gzip -6 per step | zstd -3 per step |
|---|---|---|---|---|---|
| rfgl, full precision (inputs exact) | 467 | 13.4 MB | 134 MB | 134 | 142 |
| rfgl, 3 decimals | 352 | 10.1 MB | 101 MB | 75 | 80 |
| rfgl, positional arrays, full precision | 292 | 8.4 MB | 84 MB | 115 | |
| rfgl, positional arrays, 3 decimals | 177 | 5.1 MB | 51 MB | 59 | |
| PHD2 guide log text (export) | 86 | 2.5 MB | 25 MB | 28 | 29 |

(The synthetic log has ~1.1 pulse acks per step; the "10 Hz" run actually produced 6.6 steps/s, bytes per step were the same; the totals above are scaled to exactly 28,800 and 288,000 steps.)

Policy that follows: the Pi's own disk (like `events.jsonl`) for logs at up to 2 Hz, the capture drive above; a total cap (200 MB and 14 days, as for the other internal logs, `logs.rs`); gzip a log when it is closed (the viewer and the reader open `.jsonl.gz` too).

### B.3 Records

Every record is one JSON object on one line with three common fields:

- `k`: the kind (`hdr`, `s`, `c`, `e`, `a`, `clk`, `gap`, `end`; later `m` and `rpc`, below).
- `i`: the sequence number, from 0, gap-free within a file.
- `t`: seconds on the **monotonic** clock since the log started (f64, written to the microsecond). The algorithm sees only this time. UTC is derived from `hdr.t0_utc` and the `clk` records.

Unknown kinds and unknown fields are ignored by readers (forward compatibility). Field names are short because they repeat 30,000 times a night; the schema document spells each out.

#### `hdr`: the header (record 0, and again as a `hdr` with `"re": true` whenever guiding restarts with different settings)

```json
{"k":"hdr","i":0,"t":0.0,"fmt":"rfgl","v":1,"minor":0,
 "sw":"rustflare 0.25.0 (a1b2c3d)","run":"8f0c...uuid","guider":"native","profile":"deep_sky","privacy":"default",
 "t0_utc":"2026-12-14T21:03:12.413Z","clock":{"mono":"CLOCK_MONOTONIC","utc_src":"ntp","utc_synced":true,"utc_err_ms":4},
 "optics":{"focal_mm":240,"pixel_um":3.75,"binning":1,"scale_as_px":3.22,"scale_src":"computed"},
 "camera":{"driver":"zwo","model":"ASI120MM Mini","exp_ms":2000,"gain":60,"frame":[1280,960],"oag":false},
 "mount":{"driver":"zwo-am","model":"AM5","guide_rate_x":[0.5,0.5],"pier":"W","dec_deg":22.6,"ha_h":-1.8,"pulse_kind":"duration","max_chunk_ms":2500},
 "algo":{"ra":{"name":"hysteresis","p":{"min_move":0.15,"hysteresis":0.1,"aggression":0.7},"src":{"min_move":"smart_default","hysteresis":"default","aggression":"user"}},
         "dec":{"name":"resist_switch","p":{"min_move":0.2,"aggression":1.0,"fast_switch":true},"src":{}}},
 "output":{"max_ra_ms":2500,"max_dec_ms":2500,"dec_mode":"auto","dec_comp":true,"blc":{"on":false,"pulse_ms":0,"adaptive":true}},
 "star":{"search_px":15,"mass_check":{"on":true,"tol":0.5},"min_snr":3},"dither":{"mode":"random","px":3.0,"seed":12345},
 "settle":{"px":1.5,"time_s":10,"timeout_s":60},"watchdog":{"on":true,"growing_steps":5},
 "cal":{"x_angle_deg":31.0,"x_rate_px_ms":0.00466,"y_angle_deg":121.0,"y_rate_px_ms":0.00481,"parity":["+","+"],"pier":"W","from":"restored"},
 "faithful":"phd2-9174a180"}
```

Rules: every parameter the guider uses is in the header **with its effective value** (after clamping and smart defaults) and its source (`default`, `user`, `profile`, `smart_default`, `clamped`), so a replay never consults a config file; `faithful` names the PHD2 commit the native algorithms claim to match (absent for our own algorithms); `cal` is the calibration in force at the start (later changes arrive as events); the seeded dither RNG makes dithers reproducible. Device **models** are kept (they explain quirks: the HAE69C's slow replies, the AM3's 3 s pulses); **serials and user-typed names never**.

#### `s`: one per guide-camera frame (the step)

```json
{"k":"s","i":412,"t":838.214,"f":377,"tx":[836.150,2.000],
 "star":[613.8021744,446.9310921],"snr":38.4,"mass":24113,"hfd":2.61,"peak":0.42,
 "lock":[612.4,447.9],"cam":[1.4021744,-0.9689079],"raw":[1.6345211,0.2033911],
 "out":[0.9911,0.0],"st":{"ra":{"last":0.9911},"dec":{"side":0,"d":2,"veto":"not_compelling"}},
 "want":[[213,"W"]],"cmd":[[213,"W"]],"exp_px":[-0.83,-0.50],"lim":[false,false],
 "mode":"guiding","fl":["settling"]}
```

| Field | Meaning |
|---|---|
| `f`, `tx` | Camera frame index (gaps: dropped frames); exposure start and duration. `t` is when the guider decided |
| `star`, `snr`, `mass`, `hfd`, `peak` | The measurement, position at full precision; `peak` as a fraction of full scale |
| `lock` | Only when it changed (readers carry it forward) |
| `cam` | Star minus lock in camera pixels: the **raw measurement** |
| `raw`, `out` | Error on the mount axes, **the algorithm's input**, and its output (PHD2's Raw and Guide distances) |
| `st` | Algorithm state and veto reason after the step (Hysteresis `last`, Resist Switch `side`/`d`, BLC width): the decisions the port research says to compare |
| `want`, `cmd` | Pulses asked for by the algorithm, and commanded after Dec mode and caps (PHD2's Duration/Direction) |
| `exp_px`, `lim` | The calibration's predicted effect (today's `expected_px`); per axis, the cap cut the pulse |
| `mode` | `guiding`, `calibrating`, `recentre`, `paused`, `looping`, `dead_reckoning` |
| `fl` | `settling`, `lost`, `rejected_mass`, `rejected_jump`, `saturated`, `edge`, `recentre`, `capturing`, `warmup` |

A lost or rejected frame has `star` null or the rejected position, `fl:["lost"]`, `why_lost` (`snr<3`, `mass_change`, `jump`, `edge`, `no_star`), and no `out` unless an algorithm dead-reckons (Predictive PEC).

#### `a`: what the mount was actually asked and what it said

```json
{"k":"a","i":413,"t":838.241,"ref":412,"ax":"ra","dir":"W","ms":213,"sent":[[838.239,213]],"done":838.455,"ok":true,"lat_ms":2,"err":null}
```

Separate records because acknowledgements come after the step record, and a pulse can be chunked (the AM3 caps a guide command at 3 s, so `sent` lists the chunks), overlapped by the next step, stopped early or refused (`ok:false`, `err`). `ref` points to the step. For our solar guider, whose mounts take a speed and a duration (`GuideCommand`, `guide_for`), `a` carries `rate_x` (multiple of sidereal) and `secs` instead of `ms`. Mount command logs (`mount.jsonl`) stay where they are; `a` is the guider-level summary.

#### `c`: one per calibration step

```json
{"k":"c","i":31,"t":61.25,"dir":"N","n":6,"cam":[4.11,-6.97],"pos":[616.51,440.93],"dist":8.09,"cmd":[750,"N"],"state":"north"}
```

PHD2's `Direction,Step,dx,dy,x,y,Dist` plus the pulse and the state machine's state (`west`, `east`, `clear_backlash`, `north`, `south`, `nudge_south`); our solar calibrator's 4 Hz trace (`calibration_done.trace`) maps onto the same record with `dir` the axis and `n` the sample.

#### `e`: events, in the same stream and on the same clock

```json
{"k":"e","i":1763,"t":1801.098,"e":"flip","d":{"from":"W","to":"E","x_angle_add_deg":180,"dec_reversed":false,"cal_from":"flipped"},
 "why":"Meridian flip: the calibration was turned over for the new side. The Dec output was NOT reversed (the 'reverse Dec after flip' setting is off)."}
```

Every event has `e` (a name from a closed list in the schema), `d` (details) and `why` (one sentence in plain language, the same text the UI shows; ADR 0022's chips use the same strings). The list: `guide_start`, `guide_stop` (reason), `pause`, `resume`, `cal_start`, `cal_axis_done`, `cal_done` (the whole calibration and its sanity issues), `cal_failed`, `cal_restored`, `cal_flipped`, `flip`, `pier_changed`, `dither` (mount px, camera px, new lock, RNG draw), `settle_start`, `settle_done` (ok, seconds, frames), `lock` (set or shifted), `star_selected`, `star_lost`/`star_found` (only the transitions; per-frame state is in `fl`), `param` (axis, name, from, to, by `user`/`api`/`auto`), `alert` (code, numbers), `boost` (today's `guide_boost`), `response` (today's `guide_response`, see B.5), `exposure_changed`, `binning_changed`, `mount_stop`, `note` (free text from the user or an agent, "clouds coming").

#### `clk`, `gap`, `end`

- `clk` every 10 minutes and whenever the wall clock jumps: `{"k":"clk","t":600.0,"utc":"2026-12-14T21:13:12.415Z","src":"ntp","step_ms":0}`. UTC for any record is the linear interpolation between the anchors around it; an NTP step on a Pi that booted without network (common in the field) appears as `step_ms`, and never moves `t`.
- `gap`: `{"k":"gap","t":..,"dropped":37,"first_i":5120}` when the writer's channel overflowed; `i` continues after the dropped numbers so the hole is visible twice.
- `end`: `{"k":"end","t":..,"clean":true,"steps":28654,"dropped":0}`. Its absence means the process died.

### B.4 Versioning

`v` is the major version (a reader refuses a higher one, saying which version it reads), `minor` the additive version (new fields and kinds; ignored by older readers). A field never changes meaning; a renamed field is a new field, and the old one is written alongside it for one major version. The schema lives in `docs/reference/guidelog.md` and as a JSON Schema checked by a test (as `api-routes.json` and `openapi.json` are today); every fixture in the repository is validated against it in CI, which is what keeps old fixtures readable.

### B.5 Mapping from what exists today

Our events (`crates/server/src/engine.rs:6990-7075`, `guidediag.rs`) and the session log (`sessionlog.rs`):

| Today | In `rfgl` |
|---|---|
| `guide_correction` (pulse in x sidereal, `secs`, `expected_px`, `offset_px`, `target`, `quality`) | fields of the step it was decided at: `cmd` (+ `a` with `rate_x`, `secs`), `exp_px`, `raw`, `lock`, quality |
| `guide_response` (`measured_px`, `gain_along`, `angle_off_deg`, `flicker`, `overlapped_by_next_correction`) | `e:"response"` live, and recomputable offline from `s` and `a` (`guidediag` becomes a function over the log) |
| `calibration_done`/`_failed` with the 240-point `trace`; `calibration_cut_short` | every `c` record (no decimation) + `cal_done`/`cal_failed`; `alert` `cal_cut_short` |
| `guide_boost`; `guiding_diverged` with `recent_responses`; `guiding_start` | `boost`; `alert` `diverged` + `guide_stop` `watchdog`; `guide_start` (+ `hdr` `re:true` if settings changed) |
| Lost/found, dead reckoning (`Diag::tracking`, `dead_reckoning`) | `fl:["lost"]`, `mode:"dead_reckoning"`, `star_lost`/`star_found`; `flicker` becomes a count over a range |
| Session-log line (pulses `p`,`s`, `capturing`, `burst`) | the solar `s` at frame rate with `capturing`, `burst` (the session log stays for the detector's frame replay) |
| `events.jsonl` envelope (`exposure_us`, `gain`, `capture`, `guide`, `mount_tracking`) | header and `exposure_changed` |

PHD2's guide log (`guidinglog.cpp`, log version 2.5):

| PHD2 | `rfgl` |
|---|---|
| `PHD2 version .., Log version 2.5`; `Guiding Begins at <local time>` | `hdr.sw`; `e:"guide_start"`, `hdr.t0_local` (PHD2 writes local time without a zone: imported logs have **no UTC**) |
| Header lines (scale, binning, focal length, exposure, camera, mount with `xAngle xRate yAngle yRate parity`, X/Y algorithms and parameters, BLC, max durations, Dec mode, guide speeds, Dec, hour angle, pier side, lock) | `hdr.optics/camera/cal/algo/output/mount/lock`, and verbatim in `hdr.phd2_header` (names anonymised) |
| Step row: `Frame, Time, mount, dx, dy, RA/DECRawDistance, RA/DECGuideDistance, RA/DECDuration+Direction, XStep, YStep, StarMass, SNR, ErrorCode` | `f, t, mount, cam, raw, out, cmd, steps, mass, snr, err` |
| `DROP` rows | `s` with `fl:["lost"]`, `why_lost` |
| `Direction,Step,dx,dy,x,y,Dist`; `West calibration complete. Angle .. Rate ..` | `c`; `e:"cal_axis_done"` |
| `INFO:` DITHER, SETTLING STATE CHANGE, SET LOCK POSITION, Guiding parameter change, Server received PAUSE/RESUME, Manual guide, GA Result, LOCK SHIFT | `dither`, `settle_start/done`, `lock`, `param`, `pause/resume/server_cmd`, `manual_pulse`, `info` |
| **Times of `INFO:` lines**: none | stamped with the previous row's time, `t_src:"prev_row"` (a lesson, D.8) |
| (older PHD2) the recentre move after a dither logged as a step | `fl:["recentre"]` (raw equals output right after a reset), skipped by the replay |

The **exporter** writes PHD2's text from `rfgl`: our extra fields go (state, acks, predictions, precision); events PHD2 does not have become `INFO:` lines with the `why` text. The prototype's round trip: 8 logs, 13,823 step rows, **0 differences**.

### B.6 The replay contract

A replay is deterministic if the guider is a pure function of the header, the step inputs, the events that act on it, and time:

1. **The algorithm sees only measurements and time:** `t`, `star` or lost, `lock`, and the events dither (with its RNG draw), pause, resume, flip, param, cal_done, star selection. No clock, config or unseeded RNG reads (port research (g)). Everything it needs is in the header (effective parameters, calibration, pier side, declination, exposure, caps, Dec mode, BLC, the faithful-port commit); a replay never reads `config.json`.
2. **Open loop (default):** feed the logged inputs, collect the outputs (`raw`, `out`, `st`, `want`, `cmd`, events) into a `Trace`, compare with the logged outputs (regression), with expectations, or with another implementation (the PHD2 harness). It judges *decisions given these measurements*: exact for our logs, within 0.0015 px for PHD2's.
3. **Closed loop (counterfactual: "what would the new version have done that night"):** unguided error = measured error + cumulative effect of the logged pulses through the calibration (PHD2 Log Viewer's "undo RA corrections"); the new pulses' effect is added back; the rest is seeing. Good for comparing tunings on real drift and PE; approximate (no backlash, the calibration's rates), labelled `approx`.
4. **Simulator logs:** replaying open-loop gives back the logged decisions bit for bit; re-running the seed gives back the log.
5. **Not covered:** star detection (frames are not in the log; the detector has its own replay from session-log thumbnails), real mechanics, USB timing.

---

## (C) The test framework

### C.1 The principle

A test is **a log file plus an expectations file next to it**. No Rust code per test. `crates/guide/tests/guidelogs/` (or wherever the guider crate lands) holds pairs: `flip-dec-not-reversed.rfgl.jsonl` and `flip-dec-not-reversed.expect.toml`. One test binary discovers every pair and runs each as a named test, so `cargo test -p rustflare-guide guidelogs::flip` runs one and a failure prints its name, the expectation, the step and a viewer command.

### C.2 The expectations file

TOML, because people write it by hand and review it in pull requests (the prototype uses the same structure in JSON because the Mac's Python 3.9 has no `tomllib`):

```toml
log = "flip-dec-not-reversed.rfgl.jsonl"
about = "A flip on a mount that needs the Dec output reversed, with the setting off. The watchdog must stop it within two minutes."
source = "simulator seed 20261214 (scripts/guidelog/gen.rs scenario flip_no_dec_rev)"

[replay]
mode = "open"            # open | closed | none (check the log as recorded)
guider = "native"        # native | phd2-harness | solar
compare_logged = "exact" # exact | phd2_3dp | off
# overrides = { "algo.ra.p.aggression" = 0.55 }   # a tuning experiment

[[expect]]
name = "no pulse while the star is lost"
always = { no_pulse_when = "lost" }

[[expect]]
name = "the first correction after the dither"
at = { event = "dither", nth = 2, then_steps = 1 }
pulse_ra_ms = { approx = 120, tol = 1 }
pulse_dec_ms = 0

[[expect]]
name = "Resist Switch holds Dec until it is compelling"
at = { step = 412 }
state = { "dec.side" = 0, "dec.veto" = "not_compelling" }

[[expect]]
name = "seeing-limited RMS after settling"
range = { from_event = "guide_start", skip_s = 60, span_s = 600 }
rms_ra_arcsec = { max = 1.5 }

[[expect]]
name = "the watchdog stops it"
after = { event = "flip" }
event_within_s = { event = "alert", code = "dec_diverging", s = 120 }
then = { no_pulse = true }
```

The vocabulary: *where* (`at` a step, a time, an event with `nth`/`then_steps`/`then_s`; `range` between events or times; `each` occurrence; `always`), *what* (pulse per axis, algorithm output, state fields, mode, flags, calibration fields such as `cal = { x_angle_deg = { approx = 31.0, tol = 0.5 } }`, event present/absent/within, settle time per `each = { event = "settle_start" }`, RMS/peak/drift over a range, monotone decay after a kick, decision agreement with the log or PHD2), *how close* (`approx` with `tol` or `rel`, `max`, `min`, exact). The list is closed; a new kind is a code change reviewed once, then used by data forever.

### C.3 The Rust harness

A crate `rustflare-guidelog` (L0/L2 by the layer map: no dependencies on the engine, only `serde`, `serde_json`, `toml`, `flate2`):

```rust
// reading and writing (the same code the server uses to write)
let log = GuideLog::open("tests/guidelogs/flip-dec-not-reversed.rfgl.jsonl")?;   // .jsonl or .jsonl.gz; torn last line tolerated, reported
log.header(); log.steps(); log.events(); log.at_step(412); log.gaps();           // gaps() lists missing `i`

// replay: the guider under test sees only the log's inputs, on the log's clock
let trace: Trace = replay(&log, NativeGuider::from_header(log.header())?, Mode::Open)?;
let trace = replay(&log, Phd2Harness::from_header(..)?, Mode::Open)?;           // developer machines only
let trace = replay(&log, guider, Mode::Closed(World::from_log(&log)))?;          // counterfactual

// expectations as data …
Expectations::load("tests/guidelogs/flip-dec-not-reversed.expect.toml")?.check(&log, &trace)?;
// … or in code, for a unit test that wants one specific thing
use guidelog::expect::*;
trace.at(Step(412)).pulse_ra_ms(approx(120.0, 1.0))?;
trace.at(Event::Dither.nth(2).then_steps(1)).state("dec.side", 0)?;
trace.range(from(Event::GuideStart).skip_s(60).span_s(600)).rms_ra_arcsec().below(1.5)?;
trace.after(Event::Flip).within_s(120).has_event(Alert("dec_diverging"))?;
trace.agreement_with(&log, Tol::Phd2ThreeDecimals).at_least(0.995)?;
```

A failure is a value, not a panic deep inside: `ExpectError { name, at: StepRef { i, t, f }, wanted, got, context: [5 steps around] }`, printed as a small table and ending with `open: rustflare-guidelog view tests/guidelogs/flip...jsonl --at 412 --results target/guidelog/flip.results.json`. The same results file is what the viewer overlays (D.4).

The test runner: one `tests/guidelogs.rs` with `harness = false` using `libtest-mimic` (or a `build.rs` that generates one `#[test]` per pair) so each pair is a named test that `cargo test` filters, lists and runs in parallel.

### C.4 Golden traces and the review workflow

Besides hand-written expectations, every fixture has a **golden digest**: the decisions of the current guider (per step: pulse ms and direction per axis, veto reason, mode; per event: name and key numbers) canonicalised and hashed, stored in the `.expect.toml`:

```toml
[golden]
guider = "native 0.25.0"
decisions_sha256 = "3f6c…"
steps = 1663
first = [[0, "W", 0, ""], [213, "W", 0, ""], …]   # first 20 steps, to show what changed at a glance
```

A run that changes any decision fails with the first differing step. `UPDATE_EXPECT=1 cargo test -p rustflare-guide guidelogs` writes `.expect.toml.new` files next to the old ones (never overwriting) and prints a summary (`3 fixtures changed: flip-... first change at step 412 (ra 213 ms -> 220 ms)`); `cargo run -p rustflare-guidelog -- review` walks through them showing the old and new decisions side by side and the viewer link, and accepts or rejects each (the `insta` model; `insta` itself could be used for the summary snapshots, but a 40-line in-house version avoids a dependency and lets the digest be domain-specific). Hand-written expectations are never rewritten by `UPDATE_EXPECT`: a changed golden digest with all expectations still passing is a reviewable change, a failed expectation is a bug or a decision.

### C.5 Property tests and fuzzing

- **Property tests** (`proptest`, seeded; hundreds of cases in CI, thousands nightly) over simulator logs: no pulse on a lost frame; no pulse over the cap; Dec mode honoured; state reset after a dither; with a right calibration and an error above min-move, the pulse opposes the error; settle ends within `timeout_s`; two replays are identical; write-then-read and PHD2 export-then-import give the same records.
- **Boundary vectors** (the port research's mutation test: random floats caught 0 of 100 boundary bugs, quantised inputs 25-31): a generator mode with inputs on a 0.1 or 0.001 px grid and exactly at min-move, 3 x min-move and their next floats.
- **Fuzzing the reader** (`cargo fuzz`, corpus from the fixtures): truncated, torn and duplicated lines, unknown kinds, `i` out of order, `t` backwards, NaN, a future major version, gzip garbage. Never a panic: records plus a list of problems. Weekly, not per pull request.

### C.6 Adding a real log as a test

```
rustflare-guidelog fixture ~/logs/2027-01-10/guide_2027-01-10T21-14-03.rfgl.jsonl \
    --from 01:20:00 --to 01:35:00 --name ha-flip-ok-am5 [--keep-names]
```

It cuts the window and **moves its start back to the nearest reset point** (guide start, dither, flip, calibration), marking the extra steps `warmup` (a cut inside a Resist Switch history would change the first ten decisions); keeps the header and calibration; anonymises (refuses `privacy:"full"`), shifts UTC to 2000-01-01 keeping the local hour; checks the size policy; replays once and scaffolds the `.expect.toml` with the golden digest, RMS/peak with a margin, "no pulse while lost" and a `# TODO: what is this log for?` that review requires replaced. PHD2 logs go through the importer first. *Send log* in the panel (`rustflare-guidelog share`) does the same anonymisation into one gzipped file.

### C.7 Fixture policy and CI cost

- In the repository: fixtures under 200 kB each (about 500 steps; gzip above), 5 MB in total. Replay costs microseconds per step: 100 fixtures of 1,000 steps run in well under a second (the port research ran 10^6 closed-loop steps in 11 s).
- Long nights outside: a release asset with a sha256 manifest and a fetch script (the vendor-SDK pattern, ADR 0043) or `RUSTFLARE_GUIDELOGS=` (the `RUSTFLARE_FIXTURES` precedent in `sessionlog.rs`); run on main and nightly.
- PHD2's 8 logs are BSD-3 (1.2 MB text, ~300 kB gzipped): in the repository with `LICENSE.phd2`, or fetched at the pinned commit. User logs need consent and a licence (CC0). The C++ harness never runs in default CI; its outputs are stored as digests.

### C.8 The same framework for the PHD2 bridge, the simulator and the solar guider

- **PHD2 bridge.** It records its JSON-RPC conversation in the same file as `rpc` records (`{"k":"rpc","t":..,"dir":"in","msg":{...}}`, both directions) beside the `s` records built from `GuideStep` events (3 decimals, `guider:"phd2-bridge"`). A test replays the transcript against the bridge with a fake PHD2 server answering from it (by method and order) and checks the bridge's own decisions: "a dither while settling is queued, not failed", "`StarLost` pauses the sequence", "it reconnects after a dropped socket".
- **Simulator logs.** The closed-loop simulator writes `rfgl` (the prototype's `gen_synth.py` sketches it). A scenario is a seed plus a TOML of world parameters; generated logs are regenerated in CI, only expectations and digests are committed. Scenarios: calm, PE-dominated, seeing-dominated, gusts, Dec backlash with and without BLC, cloud, flip with and without Dec reversal, wrong calibration sign, a mount that ignores short pulses, pulses 300 ms late (the HAE69C).
- **Solar guider.** Same format, `guider:"solar"`: an `s` per 10 Hz frame with the disc centre as `star`, `mode:"dead_reckoning"` while it reckons, pulses only on judgement steps. The eclipse closed-loop test that reads `events.jsonl` (`guiding_writes_each_correction_and_what_the_picture_did_about_it`) becomes an expectation file; the `guiding.rs` `World` tests can dump fixtures; the diverged 2026-12-13 session becomes the first real solar fixture via the `events.jsonl` + session-log converter (stage 2).

### C.9 What the prototype showed about the framework

Two port bugs were caught **only** by the real-log expectation, never by the synthetic one, because the synthetic log was generated by the same buggy code: a replay of a log against the code that wrote it proves determinism, not correctness. Hence the rule: every algorithm has at least one fixture that was **not** produced by our own code (PHD2's logs, PHD2's harness, or a real night with PHD2). And the first golden run after the fix failed on the old synthetic log at record 1484: exactly the review moment `UPDATE_EXPECT` is for.

### C.10 Ground truth from a real night

The cheapest real oracle: one night of PHD2 on the owner's mount with its guide log and debug log saved, plus the bridge's transcript. That gives Layer B data for every algorithm the owner uses, a baseline RMS, and the first `rpc` fixtures.

---

## (D) The visualizer

### D.1 User stories

1. *At the telescope, phone, red light:* "Good enough to start imaging?" Total RMS in arcseconds over the last 2 minutes, a trend arrow, the last 5 minutes, the last event in words.
2. *Guiding stopped by itself:* "Why?" The why panel names the cause with evidence (D.5) and the next action.
3. *After the night, tablet:* "Which subs were guided badly?" Bands where an imaging exposure was open (`capturing`), coloured by the RMS during it.
4. *Did the flip break the calibration?* The flip view. 5. *Is it periodic error?* The frequency view.
6. *Tuning:* "Did lower RA aggression help?" Compare two ranges or runs.
7. *The maintainer with a user's log:* offline, jump to the first failed expectation, see the step's inputs, outputs and state.
8. *An agent:* the same summary and analysis as JSON with step indices as evidence, and a link for the owner (`/guidelog?run=..&at=412`).

### D.2 Screens and panels

- **Summary strip** for the visible range: RMS per axis and total (px or arcsec, one switch for everything), peak, drift per minute, steps, frames lost, pulses, settles.
- **Timeline:** RA and Dec error on the mount axes; zoom and pan; settling shaded; lost frames as ticks; event glyphs (D dither, F flip, C calibration, ! alert, P parameter) with their `why` on hover; failed expectations as red triangles with the range they cover. Above about 2 points per pixel a min/max envelope per pixel column; for a whole 10 Hz night a **per-minute RMS band** instead (the prototype's 10 Hz screenshot shows two overlapping envelopes hiding each other).
- **Pulse bars** on the same time axis, up for West and South, a red cap mark on pulses cut by the cap, acknowledged latency from `a`.
- **Scatter** with the RMS ellipse (PHD2 Log Viewer has one, plus an elongation statistic: copy it) and a **histogram** per axis against a Gaussian of the same RMS (a fat tail is gusts or bad frames, not seeing).
- **Calibration view:** the steps in camera pixels, the fitted vectors, their angle, the rates against those expected from guide speed and `cos(dec)`, the pier side, the sanity issues in words; a flipped or restored calibration beside the original.
- **Flip view:** from 2 minutes before to 10 after; calibration vectors before and after; a "Dec response" sparkline (per Dec pulse, the change of Dec error divided by the predicted change: +1 right, -1 reversed); the verdict in one line.
- **Frequency view:** Lomb-Scargle periodogram of the reconstructed unguided RA, peaks with period and amplitude.
- **Events list** (click to zoom, filter by kind), **expectations panel** (click to the failing step), **compare** (two runs or ranges, locked scales).

### D.3 Wireframes

Phone, 390 px wide (the live panel inside the app follows ADR 0022: the page does not scroll in the main view, so the live panel is a tab with the graph on top and a fixed strip; the offline viewer may scroll):

```
+--------------------------------------+
| Guiding   0.71"  RA 0.48 Dec 0.52  ↘ |  <- last 2 min, arcsec, trend
+--------------------------------------+
|  2"|        .     ,                  |
|    |~~^~~v~~~^~~~~~v~^~~~~~~~^~~~~~~~ | RA
|  0 |--v~~~~^~~~v~~~~~~~~~v~~~~~~^~~~-| Dec (dashed in red light)
| -2"|      D               !          |
|    +--------------------------------+|
|     -5m        -3m         -1m   now |
|  ▮▮ ▯ ▮  ▮▮  ▮   ▮▮▮ ▮   ▮  ▮  pulses|
+--------------------------------------+
| ! 21:42 Dec error grew for 5         |
|   corrections after the flip: Dec    |
|   output is reversed. [Why] [Fix]    |
+--------------------------------------+
| [5 min] [30 min] [night]  ["] [Why?] |
+--------------------------------------+
```

Tablet and laptop, 1180 px (the offline viewer and the deep-sky UI's guide panel):

```
+----------------------------------------------------------------------------------------------+
| Guide log  [Open] [Results] [px|"] [Night] [Whole night]   guide_2027-01-10_2114 · 3.22"/px   |
+----------------------------------------------------------------------------------------------+
| RMS RA 0.43"  Dec 0.53"  Tot 0.68" | Peak 1.9" 2.1" | Drift -0.01 +0.03 "/min | lost 19 | 1756 p |
+-----------------------------------------------------------+----------------------------------+
| Error by mount axis                C  G  D   D  F! C  D  P| Scatter RA/Dec       .:::.       |
|  2"|~~~^~~v~~^~~~~v~^~~~~~~^~~~~~~~~^~~~~~~~^~~~~~~~^~~~~ |                    :::::::      |
|  0 |--v~~~^~~v~~~~~~~~v~~~~~~^~~~|\~~~~~~~v~~~~~~^~~~~~~-|          (  RMS ellipse  )      |
| -2"|  ░░settling░░          ' lost \_ !                    |                    ':::::'       |
|    +------------------------------------------------------+----------------------------------+
|     0:00     0:15      0:30     0:45     1:00             | Expectations                     |
| Pulses  ▮ ▮▮ ▮ ▮  ▮▮ ▮  ▮ ▮▮ ▮   ███  ▮ ▮ ▮               |  PASS replay bit for bit         |
|         ▯  ▯ ▯ ▯    ▯ ▯  ▯       ███                      |  FAIL flip does not break (1806) |
+-----------------------------------------------------------+----------------------------------+
| Events                                                    | Calibration      N               |
| 0:01 cal_start   Calibration started: ...                 |      W  \   /                    |
| 30:01 flip       Meridian flip: Dec output NOT reversed   |          \ /  90.0°, 4.66/4.81   |
| 30:40 alert      Dec grew for 5 corrections ...           | Why it stopped: Dec reversed     |
+-----------------------------------------------------------+----------------------------------+
```

### D.4 Where it lives

One React component set, two shells:

- **In the app:** a *Guide* panel (deep-sky UI) and a Track-tab card (solar) reading the **live** log: `GET /api/guide/log?since=<i>` (a resumable tail, tag `read`) plus pushes on the status socket; older runs from `GET /api/guide/logs`.
- **Offline:** the same components built as **one static HTML file** (Vite single-file, no network) that opens `.jsonl`, `.jsonl.gz`, PHD2 `.txt` and `.results.json`; served by the Pi at `/guidelog-viewer.html` (so it works in the field), shipped as a release asset, linked by the test harness.
- **For agents:** `GET /api/guide/summary?from=&to=` and `GET /api/guide/why?at=` (tag `read`, in `api-routes.json`).

### D.5 The "why did it diverge" analysis

A rule set over the last N steps before an alert, a stop or a selected range, each rule returning a verdict, a confidence and the step indices that support it:

| Finding | Evidence computed from the log |
|---|---|
| Axis response reversed (flip, wrong calibration sign) | Per pulse, change of error along the axis over the next frames divided by the calibration's prediction (`exp_px`): median below -0.5 for 4+ pulses; a flip or a pier change in the last 20 minutes raises the confidence |
| Pulses too weak for the drift | `lim` set repeatedly, error growing in one direction with pulses at the cap; compare the needed rate with the guide rate |
| Calibration rate wrong | Response ratio consistently 0.3-0.6 or 1.6-3 |
| Measurement, not mount (cloud, star swap) | SNR and mass dropping, `rejected_*` flags, jumps larger than the search region, HFD rising |
| Seeing-limited | Frame-to-frame RMS close to the total RMS, PSD flat, most frames below min-move |
| Periodic error | PSD peak with a stable period, RA RMS dominated by it |
| Backlash | Dec reversals followed by several frames with no response; BLC off |
| Mount not answering | `a` with `ok:false`, latency far above usual, pulses acknowledged but no response |

The same rules write the plain-language line in the alert event (`why`) and in the panel; the analysis lives in the Rust crate and is compiled to WASM for the offline viewer, so the API, the tests and the viewer give the same verdict from the same numbers (an owner decision, E.4).

### D.6 Performance

Measured in the prototype on an Apple M4 in headless Chromium: an 8-hour log with 174,260 steps (362,373 records, 82 MB) parses in 214 ms and draws in 300 ms; a 1 Hz night (56,486 records) in 32 + 5 ms. A Pi 5 or a mid-range tablet will be several times slower (not measured): parse in a Web Worker into typed column arrays (`Float64Array` per field), build a min/max level-of-detail pyramid once (each level halves the points) so a redraw costs the canvas width, not the step count, and use Canvas 2D; WebGL is only worth it past a few million points. One bug the prototype hit: `Math.max(...array)` overflows the stack past about 100,000 elements; no spreads over steps.

### D.7 Accessibility and the night

- Red light: reds on black, text still 4.5:1; hue cannot separate the series, so **Dec is dashed**, and at whole-night zoom the axes become two stacked lanes (the night screenshot shows dashes vanishing in a dense envelope). Restyle the blue focus ring.
- Colours RA `#3f8fe8`, Dec `#e0533f` (PHD2's blue/red convention), validated with the dataviz checker on the dark surface (CVD ΔE 24.9, normal 31.2); direct labels at line ends; a legend always.
- Text alternatives: the summary and events are text; a *Table* toggle lists the visible steps (and copies them, as PHD2 Log Viewer does). Keyboard: Tab to events, Enter zooms, arrows step, +/- zoom. Touch targets 44 px (`--tap`).

### D.8 The prototype

In `.local/research/guidelog-proto/` (no build step, no network; Python 3.9 standard library, one HTML file):

| File | What |
|---|---|
| `viewer.html` (261 lines) | Summary strip, timeline (settling, lost frames, events, failed expectations), pulse bars, scatter with RMS ellipse, calibration view, events with `why`, expectations, px/arcsec, night mode, zoom/pan/hover, min/max decimation; picker, drag and drop or embedded data; `#t=a,b`, `#night` |
| `gen_synth.py`, `algos.py` | Synthetic closed-loop night: the two algorithms from the port spec, PE 5"/480 s, seeing, drift, a cloud, dithers, a parameter change, a flip without Dec reversal, the watchdog, a recalibration |
| `phd2conv.py`, `expect.py` | PHD2 import/export/`roundtrip`; replay plus 6 expectation kinds, writing `*.results.json` |
| `view-synth.html`, `view-phd2-perf04.html`, `shots/*.png` | Self-contained pages (`embed.py`) and screenshots (`shot.cjs`, the repository's Playwright) |
| `first-port-with-bug.algos.py.txt` | The first Resist Switch port, kept to show what the real logs caught |

Results:

- **Round trip:** the 8 guide logs in PHD2's repository (`performance_dataset01-08.txt`; of the "9", `dataset03.csv` duplicates `performance_dataset08.txt` byte for byte, `dataset01.csv` is headerless, `dataset02.csv` is period data) import and export with **0 differences in 13,823 step rows**.
- **Replay:** mismatches beyond 0.0015 px per log 8, 0, 3, 13, 25, 30, 0, 0 = **79**, identical per log to PHD2's compiled code in the port research's harness. Agreement 99.3-100%; a single 0.995 threshold fails `performance_dataset06` (99.42%), so per-fixture thresholds should be ratchets ("at most 30"), not one percentage.
- **Two port bugs caught by real logs, missed by the synthetic one** (generated by the same code): Resist Switch kept updating `side` and its history after a min-move veto where PHD2 throws and ends the step (59 mismatches instead of 13 on dataset04); a parameter change reset Hysteresis's `lastMove` for every parameter, PHD2 only for aggression (48 instead of 25 on dataset05).
- **Timestamps:** PHD2's `INFO:` lines have no time; stamped with the previous row's, a 3-minute PAUSE looked like a 193 s settle. Hence a time on every record, and settle measured from the first frame after it.
- **Synthetic night:** 7 expectations, 6 pass; *the flip does not break guiding* fails at record 1806, 40 s after the flip, marked on the timeline; the zoomed screenshot shows the Dec runaway, the wrong-way pulses, the watchdog stop and the recalibration.
- **Rendered** in headless Chromium (the repository's Playwright) at 1180x900, 390x844 and in night mode; not on a real phone or a Pi.

Not in the prototype: the why panel, histogram, PSD, flip view, compare, live tail, gz files, a PHD2 `.txt` opened directly in the viewer (it opens the converted file), keyboard stepping, the table view.

---

## (E) Plan, ADRs, risks, decisions

### E.1 Staged plan (an owner plus coding agents)

| Week | Build | The first test / picture that exists at the end |
|---|---|---|
| 1 | `rustflare-guidelog` crate: record types, writer (own thread, `i`, flush/fsync, `gap`, `end`), tolerant reader (jsonl, gz), schema; PHD2 import/export (port of `phd2conv.py`); expectation runner with the prototype's 6 kinds and the golden digest; Hysteresis and Resist Switch behind `AxisAlgorithm` (port stage 1); the 8 PHD2 logs as fixtures; the prototype viewer kept as the offline tool | **`cargo test guidelogs` runs 8 real PHD2 fixtures**, and the viewer opens them with the overlay |
| 2 | Simulator writing `rfgl`; `fixture`/`share` CLI; `UPDATE_EXPECT` and `review`; property tests, reader fuzzing; converter from `events.jsonl` + session log; the 2026-12-13 divergence as a fixture | A simulated flip test that fails without the watchdog |
| 3-4 | The solar guider writes `rfgl` live; tail, summary and why routes; React components in the Track tab; single-file offline build | The owner watches the live log on the phone at the Sun |
| 5-6 | Why rules + WASM; calibration, flip, frequency and compare views; table; night lanes | "Why it stopped" names the reversed Dec |
| with port stages 2-4 | Each stage (calibration, output stage, BLC, settle, dither) lands with its expectation kinds and fixtures | |
| first clear night | PHD2 bridge with `rpc` transcripts; a night of PHD2 on the owner's mount (C.10) | Real transcripts in the fixture set |

### E.2 ADRs that would come out of this

1. **The guide log format** (`rfgl` v1: JSON Lines, record kinds, monotonic time with UTC anchors, full precision for inputs, versioning and compatibility rules, where logs live and how big they get).
2. **Tests are logs plus expectations** (the replay contract, the expectation file, golden digests and the review workflow, at least one non-self-generated fixture per algorithm, fixture size policy and the release-asset store for long nights).
3. **Privacy of guide logs** (what is never written; the derived-location rule: no RA, alt or az by default; anonymisation for sharing; consent and licence for contributed logs).
4. **One guide visualizer for live and offline** (one component set, a single-file offline build served by the Pi, the analysis in Rust/WASM shared with the API).
5. **PHD2 log compatibility** (import and export, what is lost, the attribution text; ties to the BSD notice in the port research).
6. Possibly: **guide log writer outside `AsyncLog`'s drop policy** (a log that may not lose lines without saying so).

### E.3 Risks

- **The format freezes too early:** `v:1` stays a draft until the star guider has run on a real night; fixtures come from seeds or converters, so a change costs a converter.
- **Fixtures that only test themselves** (C.9): one external oracle per algorithm.
- **Goldens accepted without looking:** hand-written expectations are never auto-updated; CI fails on a committed `.new` file.
- **10 Hz on the SD card:** capture drive above 2 Hz, the cap, gzip, positional rows if needed.
- **Counterfactual replays taken as truth:** always labelled approximate.
- **Two analysis implementations drifting:** WASM, or the viewer shows only what Rust computed.
- **Privacy slips via new header fields:** a test with an allow-list of header fields.
- **Scope creep in the viewer:** week 1 is the prototype's feature set; the rest waits for a real night's user story.

### E.4 Questions for the owner, each with a recommendation

1. **Keyed records or positional arrays?** Keyed for v1; measure real 10 Hz nights before switching.
2. **Full precision for inputs?** Yes: bit-exact replay for 30% more bytes.
3. **Where do logs live?** The Pi's disk up to 2 Hz, the capture drive above, 200 MB / 14 days, gzip at close.
4. **Always on?** Yes, unlike the session log: the night something goes wrong is never the night it was switched on.
5. **TOML or JSON for expectations?** TOML by hand; JSON for machine-written results.
6. **`insta` or in-house review?** In-house (a few dozen lines, a decision diff).
7. **Analysis in Rust/WASM or JS?** Rust to WASM: the tests check the numbers the user sees.
8. **Commit PHD2's logs?** Yes, gzipped (~300 kB) with `LICENSE.phd2`, so week 1 runs offline.
9. **Solar guider on `rfgl` too?** Yes, week 3: it has the real fixtures today.
10. **Changing the replay contract?** One ADR per change.
11. **PHD2 export by default?** On demand only.
12. **Tell PHD2's maintainers?** A courtesy note before shipping their logs and the compatible format.

---

## (F) What I could not verify

- Nothing ran on a Pi, a phone or a tablet; timings are from an Apple M4 (the Pi 5 is guessed "several times slower").
- Sizes come from synthetic logs; real ones (more events, BLC, LowPass2 state) will be bigger; the columnar size is an estimate.
- PHD2 Log Viewer's parser was not read (README and ChangeLog only; the PHD2 manual's guide-log page returned 404), and **whether our exported files open in it was not tested**. NINA's graph and AstroImageJ were not looked at beyond memory.
- The prototype ports two algorithms; one log's X axis uses an algorithm it does not know and was skipped. LowPass2, ZFilter and PPEC were not replayed.
- The derived-location argument is standard astronomy, not checked against what our mounts report.
- The fsync cadence was not measured on an SD card; the counterfactual replay is designed, not built; no PHD2 was run for the bridge transcripts.

---

## Summary (10 lines)

1. One design for three things: a guide log (`rfgl`), a viewer, and tests that are "a log plus a TOML of expectations at steps".
2. Format: JSON Lines, records `hdr`/`s`/`c`/`e`/`a`/`clk`/`gap`/`end`, gap-free `i`, monotonic `t` with UTC anchors, full precision for algorithm inputs.
3. Sizes measured: 467 B/step, 13 MB per 8 h night at 1 Hz (4 MB gzipped), 135 MB at 10 Hz; PHD2's CSV is 5x smaller but loses state, acks, event times and precision.
4. PHD2 logs import and export losslessly: 8 real logs, 13,823 step rows, 0 differences after a round trip.
5. Replay of those logs reproduces PHD2's own code exactly: 79 mismatches, the same per log, all logging artefacts.
6. Real logs caught two bugs in the port that the synthetic log could not (it was made by the same code): every algorithm needs an external oracle.
7. Harness API: `replay(log, guider, mode) -> Trace`, expectation kinds as data, golden decision digests with an `UPDATE_EXPECT` review, property tests, reader fuzzing, a `fixture` command that cuts at reset points and anonymises.
8. Viewer prototype (one HTML file, no network) renders the synthetic night and a real PHD2 log with events, pulses, scatter, calibration and failed expectations, at 1180 px, 390 px and in red light; 362k records parse in 0.2 s on an M4.
9. Week one: the crate, the PHD2 fixtures running in `cargo test`, and the viewer opening them; the live panel and the why analysis follow.
10. Owner decisions: keyed JSON and full precision, always-on logging on the Pi's disk, TOML, analysis in Rust/WASM, committing PHD2's logs, moving the solar guider to the same format.
