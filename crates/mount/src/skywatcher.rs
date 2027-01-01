//! Sky-Watcher mounts through their motor controller protocol (the one EQMOD and INDI's EQMod speak): the Wave 100i and 150i, the EQ6-R, HEQ5, AZ-EQ6 and
//! relatives, over a USB serial port. The driver was written from Sky-Watcher's *Motor Controller Command Set*, tested against a mock port, and
//! tried on one real mount, an unloaded Wave 150i on the advanced set (2026-12-09 and 10: pad, tracking, a Go to, home; see
//! `docs/project/2026-12-10-skywatcher-wave-150i-trial.md`). The classic set has not met a real board. Equatorial (German equatorial) use only.
//!
//! The motor boards only count steps, so this driver does what a master has to: it turns counts to angles with the counts per revolution, angles to
//! sky positions with a **simple pointing model** (the mount's start position is its home: counterweight down, the telescope at the pole; the model
//! is two offsets, which the app's *Sync* corrects), and speeds to timer presets. It needs the site and the time (the app sends them before a Go to).
//!
//! Things to check first on a real mount (each is one constant or one line here, and `docs/project/hardware-checklist.md` says how):
//! the baud rate (115200 then 9600), which way the RA counts run while the mount tracks (`RA_SIGN`, `TRACK_DIR`), the Dec direction (`DEC_SIGN`), the
//! brake point of a Go to, and the home position's hour angle (`HOME_HA_HOURS`).
//!
//! The protocol: `:` + command letter + channel (`1` RA/azimuth, `2` Dec/altitude) + hexadecimal data, ended by a carriage return; the answer is `=` + data
//! or `!` + an error code, ended by a carriage return. Numbers are little-endian by byte (0x123456 is sent `563412`); positions are offset by 0x800000.
//!
//! **Two command sets, chosen as Green Swamp Server (GSS) chooses them.** A board whose `:e1` answer, read as a 24-bit number, is above 0x032200 (and
//! is not a Star Adventurer 0x038207 or an AZ-GTi before 3.40) takes the *advanced* set, `:X`, and is moved with it: velocity (`:Xn02`, steps per
//! 1024 s, signed, no high speed mode), stop (`:Xn0504`), Go to an absolute position (`:Xn04`), position (`:Xn0003`), status (`:Xn0001`). Its counts are
//! scaled down by GSS's resolution factor (`:Xn0002` over `:an`) and shifted to match `:jn` at connection, so the pointing model counts the same
//! units from the same home on either set. Older boards use the classic set (`:G :I :J :K :H :M`, high speed mode above 128x with the `:g` ratio,
//! as INDI's EQMod and GSS's classic path do). The Wave 150i tried on 2026-12-09 answers `034245`: firmware 3.66, advanced.
//!
//! **Directions**, as the ZWO driver and the pad: the primary axis positive is **east** (against the tracking), the secondary positive is **north**
//! (towards the pole). The board turns motors, not sky directions, so north is worked out from the side of the pier: towards Dec count 0 (home, the pole).
//! A press is given its direction when it starts: one that starts at the pole goes through it, as a hand controller's would.
//!
//! **On the Wave 150i, 800x runs 2.24 times too fast** on either command set (the value sent is twice the 400x one, which is right; GSS sends the
//! same), and the board then takes about 1.3 s to stop. The cause is in the board, above a rate between 400x and 800x that has not been measured.
//! So the pad stops at 400x on that board (mount type 0x45, [`top_speed`]); other boards keep 800x.

use crate::ioptron::Port;
use skyctl_core::{Axis, Error, GotoPreview, GotoSpeed, LinkInfo, Mount, MountState, ParkState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const BAUDS: [u32; 2] = [115_200, 9_600];
const REPLY_TIMEOUT: Duration = Duration::from_millis(1_500);
/// The hour angle the mount's home position stands for (counterweight down, telescope at the pole: the RA axis is a quarter turn from the meridian).
const HOME_HA_HOURS: f64 = -6.0;
/// +1 when the RA counts grow as the mount tracks (the hour angle grows), -1 when they fall. Checked on a Wave 150i (northern site, 2026-12-09):
/// the counts grow while it tracks, and growing counts swing the counterweight east, the telescope west.
const RA_SIGN: f64 = 1.0;
/// +1 when the Dec counts grow as the telescope, from home, moves away from the pole on the east side of the pier (the side `HOME_HA_HOURS`
/// stands for), -1 when they grow on the west side. Checked on a Wave 150i (northern site, 2026-12-10): from home, the saddle tips east as the
/// Dec counts fall, west as they rise.
const DEC_SIGN: f64 = -1.0;
/// The direction character of the motion mode that tracks (`0` forward, counts growing). Checked on a Wave 150i, as `RA_SIGN`.
const TRACK_DIR: char = '0';
/// GSS: boards that answer `:e1` above this take the advanced command set.
const ADVANCED_FROM: u32 = 0x03_2200;
/// How far past level the counterweight shaft may end after a Go to (issue #677): the RA axis angle from home is at most 90 degrees plus this.
/// Beyond it the other pose is taken (the mount flips); a few degrees keep a target near the meridian from flipping, as tracking runs on past it.
const COUNTERWEIGHT_MARGIN_DEG: f64 = 5.0;
/// A Dec axis this near count 0 has the telescope at the pole, on neither side of the pier.
const POLE_DEG: f64 = 0.5;
/// Targets lower than this above the horizon are refused (the driver does not point a mount at the ground).
const MIN_ALTITUDE_DEG: f64 = 5.0;
const SIDEREAL_DAY_S: f64 = 86_164.090_65;
/// Manual slew speeds offered, as multiples of sidereal. The mount's top speed is not assumed.
const SPEEDS: [f64; 8] = [1.0, 2.0, 8.0, 16.0, 64.0, 128.0, 400.0, 800.0];

/// The debug speed test's limits (issue #367): whole multiples of sidereal between the pad's 400x and the 800x that runs too fast on a Wave, for
/// half a second to three seconds.
pub const SPEED_TEST_MIN: u32 = 400;
pub const SPEED_TEST_MAX: u32 = 800;
pub const SPEED_TEST_MIN_S: f64 = 0.5;
pub const SPEED_TEST_MAX_S: f64 = 3.0;

/// What a speed test measured, from the readings (`samples[0]` is the start: 0 s and the counts before; the last is the one before the stop).
/// Rates are sizes (no sign); `after` is the reading once the axis was at rest.
pub fn speed_test_reading(axis: Axis, multiple: u32, requested_s: f64, measured_s: f64, deg_per_count: f64, samples: &[(f64, i64)], after: Option<i64>) -> skyctl_core::SpeedTestReading {
    let sidereal_deg_s = 360.0 / SIDEREAL_DAY_S;
    let (t_first, c_first) = samples.first().copied().unwrap_or((0.0, 0));
    let (t_last, c_last) = samples.last().copied().unwrap_or((0.0, 0));
    let rate = |c_a: i64, t_a: f64, c_b: i64, t_b: f64| -> Option<f64> {
        if t_b - t_a < 1e-6 { None } else { Some((c_b - c_a).abs() as f64 * deg_per_count / (t_b - t_a)) }
    };
    let average = rate(c_first, t_first, c_last, t_last).unwrap_or(0.0);
    // the second half of the move leaves the start-up out
    let steady = samples.iter().copied().find(|(t, _)| *t >= requested_s / 2.0).and_then(|(t_a, c_a)| if t_last - t_a >= 0.2 { rate(c_a, t_a, c_last, t_last) } else { None });
    skyctl_core::SpeedTestReading {
        axis,
        requested_multiple: multiple,
        requested_s,
        measured_s,
        deg_per_count,
        counts_before: c_first,
        counts_at_stop: c_last,
        counts_after: after,
        steady_deg_per_s: steady,
        steady_multiple: steady.map(|d| d / sidereal_deg_s),
        average_deg_per_s: average,
        average_multiple: average / sidereal_deg_s,
        stop_overrun_deg: after.map(|a| (a - c_last).abs() as f64 * deg_per_count),
        samples: samples.to_vec(),
    }
}

/// The mount type code (the last byte of the `:e1` answer) of the Wave 150i tried on 2026-12-09 and 10.
const WAVE_150I_TYPE: u8 = 0x45;

/// The fastest pad speed offered for a board, from its `:e1` answer: 400x on the Wave 150i, whose board runs 800x 2.24 times too fast and takes
/// about 1.3 s to stop (the trial report); 800x elsewhere. Measured with the debug speed test on 2026-12-27 (issue #367, refs #678; one unit, unloaded, short moves): RA is exact up to 700x (400.1, 450.0, 499.8, 600.2, 700.0 for 400 to 700x; fails at 750x), Dec is exact up to 600x (599.8; fails at 700x); above that the board ramps at about 1580x/s to its own fast rate of about 1795x (7.5 degrees per second). Stop overrun 0.22 degrees at 400x, 0.49 at 600x, 4.3 degrees from 7.5 degrees per second.
fn top_speed(version: &str) -> f64 {
    let code = version.get(4..6).and_then(|c| u8::from_str_radix(c, 16).ok());
    if code == Some(WAVE_150I_TYPE) { 400.0 } else { 800.0 }
}
/// The speed argument of the advanced set's Go to (`:Xn04`) is ALWAYS 0, the board's own, exactly as 0.27.0 sent it. 0.28 added a setting that
/// sent a speed there (0.29.0: 400x on a Wave 150i) and Home ran away on a real Wave 150i (issue #678, 2026-12-18): the board did not read the
/// last field as a speed in the unit assumed. Nothing may send another value until the format is confirmed on a real board.
const ADV_GOTO_SPEED_FIELD: i64 = 0;
/// Go to moves shorter than this many counts run in the low speed Go to mode (INDI's EQMod `lowspeedmargin`).
const LOW_SPEED_MARGIN: u64 = 20_000;
/// The timer presets of a Go to: the fastest the boards take in high speed mode (INDI's `minperiods`, 6 for the Sky-Watcher boards) and INDI's
/// low speed one (`lowperiod`, 18).
const GOTO_PRESET_HIGH: u32 = 6;
const GOTO_PRESET_LOW: u32 = 18;
/// The 24-bit position counter holds half a turn either side of home only when an axis has at most this many counts per revolution.
const MAX_CPR: f64 = 16_777_216.0;
/// Above this multiple of sidereal an axis runs in the controller's high speed mode (several steps per timer tick).
const HIGH_SPEED_FROM: f64 = 128.0;

#[derive(Debug, Clone, Copy, Default)]
#[allow(dead_code)] // `ccw` and `blocked` are decoded for the tests and for reading a status by hand
struct AxisStatus {
    /// Speed (tracking) mode, not Go to.
    speed_mode: bool,
    ccw: bool,
    fast: bool,
    running: bool,
    blocked: bool,
    initialised: bool,
}

pub struct SkyWatcher<P: Port> {
    port: P,
    device: String,
    /// "Sky-Watcher EQ6" style: the model from the board's version answer.
    model: String,
    /// The fastest pad speed offered for this board ([`top_speed`]).
    top: f64,
    /// Counts per revolution of each axis.
    cpr: [f64; 2],
    /// The timer's input clock (counts per second).
    timer_hz: f64,
    /// Steps per timer tick in high speed mode, for each axis.
    ratio: [f64; 2],
    /// The pointing model: the hour angle (hours) and the declination (degrees) at zero counts, corrected by Sync.
    ha0_hours: f64,
    dec0_deg: f64,
    site: Option<(f64, f64)>,
    clock: Option<(f64, Instant)>,
    tracking: bool,
    rate: TrackingRate,
    /// The RA speed asked of the guider, as a multiple of sidereal (0 when none): added to the tracking rate.
    guide_ra: f64,
    /// The Dec axis runs for the guider (not a slew).
    guide_dec: bool,
    /// A pad move runs on each axis.
    pad: [bool; 2],
    /// The advanced command set, when the board takes it.
    adv: Option<Advanced>,
    /// Each axis' counts as last read, for `goto_preview`, which sends nothing.
    seen: [Option<i64>; 2],
}

/// What the advanced command set needs: the resolution factor of each axis (`:Xn0002` / `:an`, at least 1, as GSS) and the shift that makes
/// `:Xn0003` / factor read the same counts as `:jn` - 0x800000.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Advanced {
    factor: [i64; 2],
    shift: [i64; 2],
}

impl SkyWatcher<Box<dyn serialport::SerialPort>> {
    pub fn open(device: &str) -> Result<Self> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let device = &*skyctl_core::serial::resolve(device);
        let mut last = String::new();
        for baud in BAUDS {
            let port = skyctl_core::serial::open(serialport::new(device, baud)
                .data_bits(serialport::DataBits::Eight)
                .flow_control(serialport::FlowControl::None)
                .parity(serialport::Parity::None)
                .stop_bits(serialport::StopBits::One)
                .timeout(REPLY_TIMEOUT))
                .map_err(|e| Error::Mount(format!("opening {device}: {e}")))?;
            match SkyWatcher::new(port, device) {
                Ok(m) => return Ok(m),
                Err(e) => last = e.to_string(),
            }
        }
        Err(Error::Mount(format!("{last} (tried {} baud)", BAUDS.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" and "))))
    }
}

/// Asks a serial port whether a Sky-Watcher motor controller is behind it (read-only: `:e1`, at 115200 and then 9600 baud). Returns the model.
pub fn probe(device: &str) -> Option<String> {
    for baud in BAUDS {
        let mut port = skyctl_core::serial::open_simple(device, baud, Duration::from_millis(500)).ok()?;
        if let Ok(v) = talk(&mut port, 'e', 1, "") {
            if let Some(m) = model_from_version(&v) { return Some(m); }
        }
    }
    None
}

// ----------------------------------------------------------------------------------------------------------------------- the wire

/// One command and its answer. The error answer (`!`) becomes an error with the controller's reason.
fn talk<T: Port>(dev: &mut T, cmd: char, channel: u8, data: &str) -> Result<String> {
    let text = format!(":{cmd}{channel}{data}");
    let started = Instant::now();
    let r = talk_raw(dev, &text);
    match &r {
        Ok(b) => crate::trace::record(&text, Ok(b), started),
        Err(e) => crate::trace::record(&text, Err(&e.to_string()), started),
    }
    r
}

fn talk_raw<T: Port>(dev: &mut T, text: &str) -> Result<String> {
    dev.discard_input();
    dev.write_all(format!("{text}\r").as_bytes()).map_err(|e| Error::Mount(format!("write {text}: {e}")))?;
    let mut buf = Vec::new();
    loop {
        let mut b = [0u8; 1];
        dev.read_exact(&mut b).map_err(|e| Error::Mount(format!("{text}: no reply ({e})")))?;
        match b[0] {
            b'\r' => break,
            b'\n' if buf.is_empty() => {}
            c => buf.push(c),
        }
        if buf.len() > 64 { return Err(Error::Mount("reply too long".into())); }
    }
    let s = String::from_utf8_lossy(&buf).to_string();
    match s.chars().next() {
        Some('=') => Ok(s[1..].to_string()),
        Some('!') => Err(Error::Mount(format!("the motor controller refused {text}: {}", error_reason(&s[1..])))),
        _ => Err(Error::Mount(format!("{text} was answered {s:?}: is this a Sky-Watcher motor controller?"))),
    }
}

fn error_reason(code: &str) -> &'static str {
    match code.trim() {
        "0" | "00" => "unknown command",
        "1" | "01" => "command length error",
        "2" | "02" => "the motor is not stopped",
        "3" | "03" => "invalid character",
        "4" | "04" => "the motor board is not initialised",
        "5" | "05" => "the driver is asleep",
        "7" | "07" => "PEC training is running",
        "8" | "08" => "no valid PEC data",
        _ => "an error it does not explain",
    }
}

/// A 24-bit number as the protocol writes it: low byte first, two hex characters each.
fn enc24(v: u32) -> String { format!("{:02X}{:02X}{:02X}", v & 0xFF, (v >> 8) & 0xFF, (v >> 16) & 0xFF) }

fn dec24(s: &str) -> Option<u32> {
    if s.len() != 6 || !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let b = |i: usize| u32::from_str_radix(&s[i..i + 2], 16).ok();
    Some(b(0)? | b(2)? << 8 | b(4)? << 16)
}

/// A position: counts from the home, offset by 0x800000 on the wire.
fn enc_pos(counts: i64) -> String { enc24(((counts + 0x80_0000) & 0xFF_FFFF) as u32) }
fn dec_pos(s: &str) -> Option<i64> { dec24(s).map(|v| v as i64 - 0x80_0000) }

/// The advanced set writes numbers big-endian: a position as 8 hex digits (32-bit two's complement), a velocity as 16 (padded with F when negative,
/// as GSS writes it).
fn hex32(v: i64) -> String { format!("{:08X}", v as i32 as u32) }
fn hex64(v: i64) -> String { format!("{:016X}", v as u64) }
fn dec32(s: &str) -> Option<i64> {
    if s.len() != 8 || !s.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    u32::from_str_radix(s, 16).ok().map(|v| v as i32 as i64)
}

/// GSS's choice of command set from the `:e1` answer: above 0x032200, except the Star Adventurer firmware 0x038207 and an AZ-GTi (mount code 0xA5)
/// before 3.40 (GSS compares the minor byte read as a number with 40).
fn takes_advanced(v: &str) -> bool {
    let Ok(n) = u32::from_str_radix(v, 16) else { return false };
    if v.len() != 6 { return false; }
    let (major, minor, code) = (n >> 16, (n >> 8) & 0xFF, n & 0xFF);
    if code == 0xA5 && (major, minor) < (3, 40) { return false; }
    n != 0x03_8207 && n > ADVANCED_FROM
}

/// The advanced status word (`:Xn0001`, 8 hex digits): bit 0 running, bit 6 initialised. It says nothing of the mode or the direction.
fn parse_status_adv(s: &str) -> Option<AxisStatus> {
    let v = dec32(s.trim())?;
    Some(AxisStatus { running: v & 1 != 0, initialised: v & 0x40 != 0, ..Default::default() })
}

fn parse_status(s: &str) -> Option<AxisStatus> {
    let n: Vec<u32> = s.trim().chars().map(|c| c.to_digit(16)).collect::<Option<_>>()?;
    if n.len() != 3 { return None; }
    Some(AxisStatus { speed_mode: n[0] & 1 != 0, ccw: n[0] & 2 != 0, fast: n[0] & 4 != 0, running: n[1] & 1 != 0, blocked: n[1] & 2 != 0, initialised: n[2] & 1 != 0 })
}

/// The board version answer, `AABBCC` read as bytes: firmware AA.BB (BB read as a number, as GSS shows it: `0342` is 3.66) and the mount type CC
/// (the codes INDI knows).
fn model_from_version(v: &str) -> Option<String> {
    if v.len() != 6 || !v.bytes().all(|b| b.is_ascii_hexdigit()) { return None; }
    let byte = |i: usize| u8::from_str_radix(&v[i..i + 2], 16).ok();
    let (major, minor, code) = (byte(0)?, byte(2)?, byte(4)?);
    let fw = format!("firmware {major}.{minor:02}");
    let name = match code {
        0x00 => "EQ6", 0x01 => "HEQ5", 0x02 => "EQ5", 0x03 => "EQ3", 0x04 => "EQ8", 0x05 => "AZ-EQ6", 0x06 => "AZ-EQ5",
        0x80 => "GT", 0x81 => "MF", 0x82 => "114GT", 0x90 => "Dobsonian", 0xA5 => "AZ-GTi",
        _ => return Some(format!("Sky-Watcher (mount type {code:02X}, {fw})")),
    };
    Some(format!("Sky-Watcher {name} ({fw})"))
}

// ----------------------------------------------------------------------------------------------------------------------- sky arithmetic

/// Greenwich mean sidereal time, hours, at a Unix time.
fn gmst_hours(unix: f64) -> f64 {
    let d = unix / 86_400.0 + 2_440_587.5 - 2_451_545.0;
    ((280.460_618_37 + 360.985_647_366_29 * d).rem_euclid(360.0)) / 15.0
}

fn wrap_deg(a: f64) -> f64 {
    let x = a.rem_euclid(360.0);
    if x > 180.0 { x - 360.0 } else { x }
}

/// The multiple of sidereal rate for a tracking rate.
fn rate_multiple(r: TrackingRate) -> f64 {
    match r {
        TrackingRate::Sidereal => 1.0,
        TrackingRate::Solar => SIDEREAL_DAY_S / 86_400.0,
        TrackingRate::Lunar => 0.9634,
    }
}

/// Altitude in degrees of a hour angle and declination at a latitude.
fn altitude_deg(lat: f64, ha_hours: f64, dec: f64) -> f64 {
    let (l, d, h) = (lat.to_radians(), dec.to_radians(), (ha_hours * 15.0).to_radians());
    (l.sin() * d.sin() + l.cos() * d.cos() * h.cos()).clamp(-1.0, 1.0).asin().to_degrees()
}

impl<P: Port> SkyWatcher<P> {
    /// Asks the board its version first and fails when nothing answers like a Sky-Watcher motor controller; then the counts per revolution, the timer
    /// clock and the high speed ratio; on a board that takes the advanced set, its resolution and both position readings (to line them up); finishes
    /// the board's initialisation if it says it is not done. Moves nothing.
    pub fn new(mut port: P, device: &str) -> Result<Self> {
        let v = talk(&mut port, 'e', 1, "").map_err(|e| Error::Mount(format!("{e}: is this a Sky-Watcher mount's serial port?")))?;
        let model = model_from_version(&v).ok_or_else(|| Error::Mount(format!("a Sky-Watcher board answers :e1 with six hex digits, this answered {v:?}")))?;
        let num = |p: &mut P, c: char, ch: u8| -> Result<f64> {
            let r = talk(p, c, ch, "")?;
            dec24(&r).map(|v| v as f64).ok_or_else(|| Error::Mount(format!(":{c}{ch} answered {r:?}, expected six hex digits")))
        };
        let cpr = [num(&mut port, 'a', 1)?, num(&mut port, 'a', 2)?];
        let timer_hz = num(&mut port, 'b', 1)?;
        let g = |p: &mut P, ch: u8| -> Result<f64> {
            let r = talk(p, 'g', ch, "")?;
            u32::from_str_radix(r.trim(), 16).map(|v| v as f64).map_err(|_| Error::Mount(format!(":g{ch} answered {r:?}")))
        };
        let ratio = [g(&mut port, 1)?.max(1.0), g(&mut port, 2)?.max(1.0)];
        if cpr.iter().any(|c| *c < 1000.0) || timer_hz < 1000.0 {
            return Err(Error::Mount(format!("the board gave counts per revolution {cpr:?} and a timer clock of {timer_hz}: not plausible")));
        }
        // INDI's EQMod moves its Dec reference for axes of more than about 11 million counts per turn, which overflow its own layout; this driver
        // counts from home (+-half a turn), so it works up to 2^24 counts per turn. Beyond that the counter cannot say where the axis is.
        if cpr.iter().any(|c| *c > MAX_CPR) {
            return Err(Error::Mount(format!("the board gave {cpr:?} counts per revolution: more than the 24-bit position counter can hold for half a turn either side of home; this driver cannot point such a mount yet (please report it)")));
        }
        let adv = if takes_advanced(&v) { Some(Self::line_up(&mut port, cpr)?) } else { None };
        let top = top_speed(&v);
        let mut m = SkyWatcher { port, device: device.into(), model, top, cpr, timer_hz, ratio, ha0_hours: HOME_HA_HOURS, dec0_deg: 90.0, site: None, clock: None, tracking: false, rate: TrackingRate::Sidereal, guide_ra: 0.0, guide_dec: false, pad: [false; 2], adv, seen: [None; 2] };
        for ch in [1u8, 2] {
            let s = m.status(ch)?;
            if !s.initialised {
                if m.adv.is_some() { talk(&mut m.port, 'X', ch, "0505")?; } else { talk(&mut m.port, 'F', ch, "")?; }
            }
            // a mount found running its RA axis (in speed mode, slowly, on the classic set) was left tracking by whatever drove it before
            if ch == 1 { m.tracking = s.running && (m.adv.is_some() || (s.speed_mode && !s.fast)); }
        }
        Ok(m)
    }

    /// The advanced set's resolution factor of each axis (GSS: `:Xn0002` / `:an`, integer, at least 1) and the shift between its position reading,
    /// divided by that factor, and the classic one (`:jn` - 0x800000), read once here so both count from the same home.
    fn line_up(port: &mut P, cpr: [f64; 2]) -> Result<Advanced> {
        let mut a = Advanced { factor: [1; 2], shift: [0; 2] };
        for ch in [1u8, 2] {
            let i = ch as usize - 1;
            let r = talk(port, 'X', ch, "0002")?;
            let res = dec32(&r).ok_or_else(|| Error::Mount(format!(":X{ch}0002 answered {r:?}, expected eight hex digits")))?;
            a.factor[i] = (res / cpr[i] as i64).max(1);
            let r = talk(port, 'j', ch, "")?;
            let classic = dec_pos(&r).ok_or_else(|| Error::Mount(format!(":j{ch} answered {r:?}, expected six hex digits")))?;
            let r = talk(port, 'X', ch, "0003")?;
            let raw = dec32(&r).ok_or_else(|| Error::Mount(format!(":X{ch}0003 answered {r:?}, expected eight hex digits")))?;
            a.shift[i] = raw.div_euclid(a.factor[i]) - classic;
        }
        Ok(a)
    }

    fn status(&mut self, ch: u8) -> Result<AxisStatus> {
        if self.adv.is_some() {
            let r = talk(&mut self.port, 'X', ch, "0001")?;
            return parse_status_adv(&r).ok_or_else(|| Error::Mount(format!(":X{ch}0001 answered {r:?}, expected eight hex digits")));
        }
        let r = talk(&mut self.port, 'f', ch, "")?;
        parse_status(&r).ok_or_else(|| Error::Mount(format!(":f{ch} answered {r:?}, expected three hex digits")))
    }

    /// Counts from home, in the classic units (`:an` per revolution) on either command set.
    fn counts(&mut self, ch: u8) -> Result<i64> {
        let c = self.ask_counts(ch)?;
        self.seen[ch as usize - 1] = Some(c);
        Ok(c)
    }

    fn ask_counts(&mut self, ch: u8) -> Result<i64> {
        if let Some(a) = self.adv {
            let i = ch as usize - 1;
            let r = talk(&mut self.port, 'X', ch, "0003")?;
            let raw = dec32(&r).ok_or_else(|| Error::Mount(format!(":X{ch}0003 answered {r:?}, expected eight hex digits")))?;
            return Ok(raw.div_euclid(a.factor[i]) - a.shift[i]);
        }
        let r = talk(&mut self.port, 'j', ch, "")?;
        dec_pos(&r).ok_or_else(|| Error::Mount(format!(":j{ch} answered {r:?}, expected six hex digits")))
    }

    fn deg_per_count(&self, ch: u8) -> f64 { 360.0 / self.cpr[ch as usize - 1] }

    /// The unix time now, from the clock the app sent (and the time since).
    fn now_unix(&self) -> Option<f64> { self.clock.map(|(u, at)| u + at.elapsed().as_secs_f64()) }

    fn lst_hours(&self) -> Option<f64> {
        let (_, lon) = self.site?;
        Some((gmst_hours(self.now_unix()?) + lon / 15.0).rem_euclid(24.0))
    }

    /// Stops an axis and waits (up to two seconds) for it to be at rest: the controller wants a full stop before the mode is changed.
    /// The sign of the counts for a pad move: primary positive is east (against the tracking direction of the counts); secondary positive is north,
    /// which is away from the pole's side of the pier (the Dec counts grow by `DEC_SIGN` on the positive side and the other way on the other).
    fn pad_counts_sign(&mut self, ch: u8, positive: bool) -> Result<f64> {
        Ok(if ch == 1 {
            let track = if TRACK_DIR == '0' { 1.0 } else { -1.0 };
            if positive { -track } else { track }
        } else {
            let side = if DEC_SIGN * self.counts(2)? as f64 >= 0.0 { 1.0 } else { -1.0 };
            let away = DEC_SIGN * side;
            if positive { -away } else { away }
        })
    }

    /// DEBUG ONLY (issue #367): one axis at `multiple` times sidereal, east (RA) or north (Dec) as the pad's press, for `duration`; reads the counts
    /// every `poll`; ALWAYS ends with the board's stop and the driver's normal stop, whatever failed (a stop that could not be sent is said in the
    /// error). The rate goes through `run_speed` as a pad press would (the advanced set: `:Xn02` with the velocity in steps per 1024 s; the classic
    /// set: the timer preset, high speed mode above 128x), and never through the speed field of `:Xn04`, which stays 0.
    fn speed_test_run(&mut self, axis: Axis, multiple: u32, duration: Duration, poll: Duration) -> Result<skyctl_core::SpeedTestReading> {
        if !(SPEED_TEST_MIN..=SPEED_TEST_MAX).contains(&multiple) {
            return Err(Error::Invalid(format!("the speed must be a whole number from {SPEED_TEST_MIN} to {SPEED_TEST_MAX} times sidereal")));
        }
        let ch = if axis == Axis::Primary { 1u8 } else { 2 };
        // nothing moves until both reads worked
        let sign = self.pad_counts_sign(ch, true)?;
        let c0 = self.counts(ch)?;
        let deg_s = multiple as f64 * 360.0 / SIDEREAL_DAY_S;
        self.pad[ch as usize - 1] = true;
        let t0 = Instant::now();
        let mut samples = vec![(0.0, c0)];
        let mut failure = self.run_speed(ch, deg_s * sign).err();
        while failure.is_none() {
            let left = duration.saturating_sub(t0.elapsed());
            if left.is_zero() { break; }
            std::thread::sleep(left.min(poll));
            match self.counts(ch) {
                Ok(c) => samples.push((t0.elapsed().as_secs_f64(), c)),
                Err(e) => failure = Some(e),
            }
        }
        let measured_s = t0.elapsed().as_secs_f64();
        // the stop is sent unconditionally first (the normal stop only sends one to an axis it reads as running, which a dead link cannot say)
        let first = self.send_stop(ch);
        self.pad[ch as usize - 1] = false;
        let second = self.stop();
        let after = if first.is_ok() { let _ = self.wait_at_rest(ch); self.counts(ch).ok() } else { None };
        // `stop` above swallows an axis it cannot read, so only the board's own stop says whether a stop was answered
        let stops = match &first {
            Ok(()) => "the stop was sent".to_string(),
            Err(a) => format!("the stop was NOT answered ({a}): switch the mount off if it keeps moving"),
        };
        if let Some(e) = failure {
            return Err(Error::Mount(format!("the speed test ended early: {e}; {stops}")));
        }
        if first.is_err() {
            return Err(Error::Mount(format!("the speed test ran but {stops}")));
        }
        if let Err(e) = &second {
            return Err(Error::Mount(format!("the speed test ran and the stop was sent, but the driver's stop failed: {e}")));
        }
        Ok(speed_test_reading(axis, multiple, duration.as_secs_f64(), measured_s, self.deg_per_count(ch), &samples, after))
    }

    fn stop_axis(&mut self, ch: u8) -> Result<()> {
        if !self.status(ch)?.running { return Ok(()); }
        self.send_stop(ch)?;
        for _ in 0..20 {
            if !self.status(ch)?.running { return Ok(()); }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(Error::Mount(format!("axis {ch} did not stop within two seconds")))
    }

    /// Ends everything that moves, tracking included (what `stop` and a dropped driver start from).
    fn stop_motion(&mut self) {
        for ch in [1u8, 2] {
            if self.status(ch).map(|s| s.running).unwrap_or(false) { let _ = self.send_stop(ch); }
        }
        self.tracking = false;
        self.pad = [false; 2];
        self.guide_dec = false;
    }

    /// Waits (up to two seconds) for an axis to be at rest.
    fn wait_at_rest(&mut self, ch: u8) -> Result<()> {
        for _ in 0..20 {
            if !self.status(ch)?.running { return Ok(()); }
            std::thread::sleep(Duration::from_millis(100));
        }
        Err(Error::Mount(format!("axis {ch} did not stop within two seconds")))
    }

    fn send_stop(&mut self, ch: u8) -> Result<()> {
        if self.adv.is_some() { talk(&mut self.port, 'X', ch, "0504").map(|_| ()) } else { talk(&mut self.port, 'K', ch, "").map(|_| ()) }
    }

    /// The T1 preset and whether the axis must run in high speed mode, for a speed in degrees per second (classic set).
    fn preset(&self, ch: u8, deg_per_s: f64) -> Result<(u32, bool)> {
        let cps = deg_per_s.abs() * self.cpr[ch as usize - 1] / 360.0;
        if cps < 1e-6 { return Err(Error::Mount("a speed of zero has no timer preset".into())); }
        let fast = deg_per_s.abs() > HIGH_SPEED_FROM * 360.0 / SIDEREAL_DAY_S;
        let raw = self.timer_hz / cps * if fast { self.ratio[ch as usize - 1] } else { 1.0 };
        Ok((raw.round().clamp(2.0, 16_777_215.0) as u32, fast))
    }

    /// The advanced velocity of an axis (GSS `AxisSlew_Advanced`): steps per 1024 seconds in classic units, rounded, times the resolution factor.
    fn adv_velocity(&self, ch: u8, deg_per_s: f64) -> i64 {
        let i = ch as usize - 1;
        let f = self.adv.map(|a| a.factor[i]).unwrap_or(1);
        (deg_per_s * 1024.0 * self.cpr[i] / 360.0).round() as i64 * f
    }

    /// Runs an axis at a speed: `deg_per_s` is signed, positive where the counts grow (the board's forward). The advanced set changes the speed on
    /// the fly (`:Xn02`); the classic set stops the axis first, then sets the mode (high speed above 128x), the preset, and starts it.
    fn run_speed(&mut self, ch: u8, deg_per_s: f64) -> Result<()> {
        if self.adv.is_some() {
            let v = self.adv_velocity(ch, deg_per_s);
            if v == 0 { return self.stop_axis(ch); }
            talk(&mut self.port, 'X', ch, &format!("02{}", hex64(v)))?;
            return Ok(());
        }
        self.stop_axis(ch)?;
        let (preset, fast) = self.preset(ch, deg_per_s)?;
        let dir = if deg_per_s >= 0.0 { '0' } else { '1' };
        talk(&mut self.port, 'G', ch, &format!("{}{dir}", if fast { '3' } else { '1' }))?;
        talk(&mut self.port, 'I', ch, &enc24(preset))?;
        talk(&mut self.port, 'J', ch, "")?;
        Ok(())
    }

    /// The RA axis at its tracking speed, in the tracking direction.
    fn run_tracking(&mut self) -> Result<()> {
        let v = self.ra_track_deg_s() * if TRACK_DIR == '0' { 1.0 } else { -1.0 };
        self.run_speed(1, v)
    }

    /// Takes a new tracking (or guiding) speed while the RA axis tracks: on the fly on the advanced set; on the classic set a new preset, unless the
    /// speed needs another mode.
    fn retime_tracking(&mut self) -> Result<()> {
        if self.adv.is_some() { return self.run_tracking(); }
        let (preset, fast) = self.preset(1, self.ra_track_deg_s())?;
        if !fast { talk(&mut self.port, 'I', 1, &enc24(preset))?; }
        Ok(())
    }

    /// Moves an axis from `from` to `to` counts in Go to mode. Advanced set: an absolute target (`:Xn04`, GSS `AxisSlewTo_Advanced`, speed 0: the
    /// board's own Go to speed, then at rest, never anything else: see [`ADV_GOTO_SPEED_FIELD`]). Classic set, the way INDI's EQMod does it (`Skywatcher::SlewTo`): a move of more than
    /// `LOW_SPEED_MARGIN` counts runs in high speed Go to (`:G0`) at the fastest timer preset, a shorter one in low speed Go to (`:G2`) at a slow
    /// preset; the speed preset is always sent (`:I`), as the board otherwise keeps the last one, which after tracking is the sidereal rate; the
    /// brake point is a tenth of the move, at most 3200 counts at high speed and 200 at low speed.
    fn goto_axis(&mut self, ch: u8, from: i64, to: i64) -> Result<()> {
        if let Some(a) = self.adv {
            let i = ch as usize - 1;
            if to == from { return Ok(()); }
            let target = (to + a.shift[i]) * a.factor[i];
            talk(&mut self.port, 'X', ch, &format!("04{}{}", hex32(target), hex64(ADV_GOTO_SPEED_FIELD)))?;
            return Ok(());
        }
        self.stop_axis(ch)?;
        let steps = to - from;
        if steps == 0 { return Ok(()); }
        let n = steps.unsigned_abs().min(0xFF_FFFF);
        let high = n > LOW_SPEED_MARGIN;
        let dir = if steps > 0 { '0' } else { '1' };
        let (mode, preset, brake) = if high { ('0', GOTO_PRESET_HIGH, (n / 10).min(3_200)) } else { ('2', GOTO_PRESET_LOW, (n / 10).min(200)) };
        talk(&mut self.port, 'G', ch, &format!("{mode}{dir}"))?;
        talk(&mut self.port, 'I', ch, &enc24(preset))?;
        talk(&mut self.port, 'H', ch, &enc24(n as u32))?;
        talk(&mut self.port, 'M', ch, &enc24(brake as u32))?;
        talk(&mut self.port, 'J', ch, "")?;
        Ok(())
    }

    /// The tracking speed of the RA axis, in degrees per second (the sky rate plus the guide rate).
    fn ra_track_deg_s(&self) -> f64 { (rate_multiple(self.rate) + self.guide_ra) * 360.0 / SIDEREAL_DAY_S }

    /// The sky position the two axes' counts stand for.
    fn sky_position(&self, c1: i64, c2: i64) -> Option<(f64, f64)> {
        let lst = self.lst_hours()?;
        let a1 = RA_SIGN * c1 as f64 * self.deg_per_count(1);
        let a2 = DEC_SIGN * c2 as f64 * self.deg_per_count(2);
        let (mut ha, dec) = (self.ha0_hours + a1 / 15.0, self.dec0_deg - a2.abs());
        // past the pole (the Dec axis turned the other way) the telescope is on the other side of the pier: a half turn of hour angle
        if a2 < 0.0 { ha += 12.0; }
        Some(((lst - ha).rem_euclid(24.0), dec))
    }

    /// The counts that point at a place in the sky. There are two ways to reach it (the telescope on the east side of the pier, or turned over the
    /// pole on the other side, half a turn of the RA axis apart). The counterweight decides, not the length of the turn (issue #677): the RA axis
    /// angle from home (count 0, the counterweight shaft pointing down) must stay within a quarter turn plus `COUNTERWEIGHT_MARGIN_DEG`, where the
    /// shaft is level or a few degrees past it. Of the poses that qualify, the one that turns the RA axis less is taken (a turn between two such
    /// angles never goes through the counterweight-up half). A Go to that no pose can satisfy is refused and nothing moves.
    fn counts_for(&self, ra_hours: f64, dec_deg: f64, now: (i64, i64)) -> Result<(i64, i64)> {
        let lst = self.lst_hours().ok_or_else(|| Error::Mount("no site or time to point from".into()))?;
        let ha = (lst - ra_hours).rem_euclid(24.0);
        let theta2 = (self.dec0_deg - dec_deg).clamp(0.0, 180.0);
        let cands = [(ha, theta2), (ha + 12.0, -theta2)];
        let mut best: Option<(f64, i64, i64)> = None;
        for (h, t2) in cands {
            let a1 = wrap_deg((h - self.ha0_hours) * 15.0) * RA_SIGN;
            if a1.abs() > 90.0 + COUNTERWEIGHT_MARGIN_DEG { continue; }
            let c1 = (a1 / self.deg_per_count(1)).round() as i64;
            let c2 = (t2 * DEC_SIGN / self.deg_per_count(2)).round() as i64;
            let turn = (c1 - now.0).abs() as f64 * self.deg_per_count(1);
            if best.map_or(true, |b| turn < b.0) { best = Some((turn, c1, c2)); }
        }
        best.map(|(_, a, b)| (a, b)).ok_or_else(|| Error::Mount("no pose of the mount keeps the counterweight down for this target: refused, nothing moved".into()))
    }
}

impl<P: Port> Drop for SkyWatcher<P> {
    fn drop(&mut self) {
        // leaves the motors as they are for tracking, but ends anything else: a Go to is cancelled, a pad move stops
        self.stop_motion();
    }
}

impl<P: Port> SkyWatcher<P> {
    /// The pad speeds this board is offered: [`SPEEDS`] up to its [`top_speed`].
    fn speeds(&self) -> Vec<f64> { SPEEDS.iter().copied().filter(|s| *s <= self.top).collect() }
}

impl<P: Port> Mount for SkyWatcher<P> {
    fn link(&self) -> Option<LinkInfo> { Some(LinkInfo { kind: "usb", up: true }) }

    fn info(&self) -> String { format!("{} on {} ({} command set)", self.model, self.device, if self.adv.is_some() { "advanced" } else { "classic" }) }

    fn slew_speeds(&self) -> Vec<f64> { self.speeds() }

    /// The Go to top speed setting is switched off (issue #678): a Go to always runs at the board's own speed (`:Xn04` with speed 0 on the advanced
    /// set, the fixed timer preset on the classic one), whatever was saved. Reported as not applying, so the page greys it with its reason.
    fn goto_speed(&self) -> Option<GotoSpeed> {
        Some(GotoSpeed { x: 0.0, default: 0.0, max: 0.0, applies: false })
    }

    /// Refused for any value: nothing is sent to a board from this setting until the format of the speed field is confirmed on a real one.
    fn set_goto_speed(&mut self, x: f64) -> Result<()> {
        Err(Error::Invalid(format!("a Go to speed of {x}x is not available: the Go to runs at the board's own speed (issue #678)")))
    }

    /// No absolute encoders: the position the board was switched on at is count 0, which `go_home` goes to (issue #600).
    fn position_starts_at_power_on(&self) -> bool { true }

    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool {
        let m = (speed.0 / SIDEREAL_RATE.0).abs();
        self.speeds().iter().any(|s| (m / s - 1.0).abs() <= 0.01)
    }

    /// Both axes' status and counts. Whether the mount tracks is what this driver last asked (the board's status cannot tell a slow pad move from
    /// tracking, nor, on the advanced set, any mode at all), shown only while the RA axis runs; slewing is an axis running for something else than
    /// tracking or guiding (a Go to, a pad move, or a move that did not stop); at home when both are at their starting counts.
    fn state(&mut self) -> Result<MountState> {
        let (s1, s2) = (self.status(1)?, self.status(2)?);
        let (c1, c2) = (self.counts(1)?, self.counts(2)?);
        let slewing = self.pad.iter().any(|p| *p) || (s1.running && !self.tracking) || (s2.running && !self.guide_dec);
        let at_home = c1.abs() as f64 * self.deg_per_count(1) < 0.1 && c2.abs() as f64 * self.deg_per_count(2) < 0.1;
        Ok(MountState { tracking: Some(self.tracking && s1.running), slewing: Some(slewing), at_home: Some(at_home), park: Some(ParkState::Unparked), alt_az: Some(false) })
    }

    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        let (c1, c2) = (self.counts(1)?, self.counts(2)?);
        Ok(self.sky_position(c1, c2))
    }

    /// Takes the site and time (kept here); cannot report them, as `read_site_time` stays at the trait's `None`.
    fn can_set_site_time(&self) -> bool { true }

    /// The motor controller has no clock or site: the app's are kept here, and the pointing is worked out from them.
    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        self.site = Some((st.latitude_deg, st.longitude_east_deg));
        self.clock = Some((st.unix_secs as f64, Instant::now()));
        Ok(())
    }

    /// A Go to: both axes, in the mode and direction the distance asks for, to counts worked out from the site and the time. Refused below the horizon.
    fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let (lat, _) = self.site.ok_or_else(|| Error::Mount("this mount has no clock or site of its own: send the site and time first (Aim tab)".into()))?;
        let lst = self.lst_hours().ok_or_else(|| Error::Mount("no time yet: send the site and time first".into()))?;
        let alt = altitude_deg(lat, (lst - ra_hours).rem_euclid(24.0), dec_deg);
        if alt < MIN_ALTITUDE_DEG {
            return Err(Error::Mount(format!("the target is at {alt:.0} degrees altitude: this driver refuses to point below {MIN_ALTITUDE_DEG:.0}")));
        }
        let now = (self.counts(1)?, self.counts(2)?);
        let (t1, t2) = self.counts_for(ra_hours, dec_deg, now)?;
        self.tracking = false;
        for (ch, from, to) in [(1u8, now.0, t1), (2u8, now.1, t2)] {
            self.goto_axis(ch, from, to)?;
        }
        Ok(())
    }

    /// From the same choice of pose as the Go to (`counts_for`) and the counts last read. The Go to reads them afresh, so a target right at the
    /// counterweight margin may still go the other way a moment later.
    fn goto_preview(&self, ra_hours: f64, dec_deg: f64) -> Option<GotoPreview> {
        let now = (self.seen[0]?, self.seen[1]?);
        let (t1, t2) = self.counts_for(ra_hours, dec_deg, now).ok()?;
        let (d1, d2) = (self.deg_per_count(1), self.deg_per_count(2));
        // at the pole (Dec axis at zero, as at home) the telescope is on neither side, so leaving or reaching it is no flip
        let side = |c: i64| if (c as f64 * d2).abs() < POLE_DEG { 0 } else { c.signum() };
        Some(GotoPreview { ra_axis_deg: (t1 - now.0).abs() as f64 * d1, dec_axis_deg: (t2 - now.1).abs() as f64 * d2, flip: side(now.1) * side(t2) < 0 })
    }

    /// Makes where the mount points now the given place, by moving the model's two offsets: nothing moves.
    fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let lst = self.lst_hours().ok_or_else(|| Error::Mount("no site or time yet: send them first".into()))?;
        let (c1, c2) = (self.counts(1)?, self.counts(2)?);
        let a1 = RA_SIGN * c1 as f64 * self.deg_per_count(1);
        let a2 = DEC_SIGN * c2 as f64 * self.deg_per_count(2);
        let ha = (lst - ra_hours).rem_euclid(24.0);
        // the hour angle the RA axis stands for, undoing the half turn of a telescope that is past the pole
        self.ha0_hours = ha - a1 / 15.0 - if a2 < 0.0 { 12.0 } else { 0.0 };
        self.dec0_deg = dec_deg + a2.abs();
        Ok(())
    }

    fn can_sync(&self) -> bool { true }

    /// The sign of the declination axis' counts as last read: the telescope on one side of the pier or the other (`counts_for` keeps the counterweight down).
    /// None at the pole, as `goto_preview` treats it, or before the counts were read.
    fn pier_pose(&self) -> Option<i8> {
        let c = self.seen[1]?;
        ((c as f64 * self.deg_per_count(2)).abs() >= POLE_DEG).then(|| c.signum() as i8)
    }

    /// Home is the counts the mount started from: a Go to zero on both axes.
    fn go_home(&mut self) -> Result<()> {
        let now = (self.counts(1)?, self.counts(2)?);
        self.tracking = false;
        for (ch, from) in [(1u8, now.0), (2u8, now.1)] {
            self.goto_axis(ch, from, 0)?;
        }
        Ok(())
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        if enabled {
            self.run_tracking()?;
        } else {
            self.stop_axis(1)?;
        }
        self.tracking = enabled;
        Ok(())
    }

    /// The rate on record for a board found tracking: remembered, nothing sent (the running speed is not touched until the owner or the guider changes it).
    fn adopt_tracking_rate(&mut self, rate: TrackingRate) { self.rate = rate; }

    /// Takes effect at once when the mount is tracking (a new timer preset), otherwise at the next start.
    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()> {
        self.rate = rate;
        if self.tracking { self.retime_tracking()?; }
        Ok(())
    }

    /// A guide speed on RA is added to the tracking speed (a new preset while it runs); on Dec the axis runs slowly in the direction asked.
    fn guide(&mut self, a1: RadPerSec, a2: RadPerSec) -> Result<()> {
        if !(a1.is_zero() && a2.is_zero()) && !self.tracking { return Err(Error::Mount("cannot guide when tracking is disabled".into())); }
        self.guide_ra = a1.0 / SIDEREAL_RATE.0;
        if self.tracking { self.retime_tracking()?; }
        if a2.is_zero() {
            if self.status(2)?.running { self.send_stop(2)?; }
            self.guide_dec = false;
        } else {
            let v = a2.0 / SIDEREAL_RATE.0 * 360.0 / SIDEREAL_DAY_S;
            self.guide_dec = true;
            self.run_speed(2, v)?;
        }
        Ok(())
    }

    /// Not supported: this board's pulse length has not been measured, and the only way to move for a while here is a speed that something
    /// else must end, which is exactly what a timed pulse must never be. Nothing falls back to `guide`.
    fn pulse_guide(&mut self, _axis1_ms: i32, _axis2_ms: i32, _rate: RadPerSec) -> Result<()> {
        Err(Error::Unsupported("timed guide pulse on the Sky-Watcher driver (its board has not been measured)".into()))
    }

    /// A pad move. Primary positive is east (against the tracking, as the ZWO driver and the pad's E), secondary positive is north. North is towards
    /// the pole, which on this mount is towards Dec count 0 (home): the Dec counts fall towards the pole on the side of the pier where they are
    /// positive and grow on the other, so the motor direction follows the side the telescope is on (from the pole itself, north is taken as the
    /// positive-count side's, and the telescope crosses the pole). On release an RA move goes back to the tracking the mount had, and to nothing else.
    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        let ch = if axis == Axis::Primary { 1u8 } else { 2 };
        if speed.is_zero() {
            self.pad[ch as usize - 1] = false;
            if ch == 1 && self.tracking {
                if self.adv.is_none() { self.stop_axis(1)?; }
                return self.run_tracking();
            }
            return self.stop_axis(ch);
        }
        let mult = match speed { SlewSpeed::Max(_) => self.top, SlewSpeed::Specific(s) => (s.0 / SIDEREAL_RATE.0).abs() };
        if !self.speeds().iter().any(|s| (mult / s - 1.0).abs() <= 0.01) { return Err(Error::Unsupported("slewing speed".into())); }
        let deg_s = mult * 360.0 / SIDEREAL_DAY_S;
        let counts_sign = self.pad_counts_sign(ch, speed.positive())?;
        self.pad[ch as usize - 1] = true;
        self.run_speed(ch, deg_s * counts_sign)
    }

    fn can_speed_test(&self) -> bool { true }
    fn speed_test(&mut self, axis: Axis, multiple: u32, duration: Duration) -> Result<skyctl_core::SpeedTestReading> {
        if !(SPEED_TEST_MIN_S..=SPEED_TEST_MAX_S).contains(&duration.as_secs_f64()) {
            return Err(Error::Invalid(format!("the duration must be from {SPEED_TEST_MIN_S} to {SPEED_TEST_MAX_S} seconds")));
        }
        self.speed_test_run(axis, multiple, duration, Duration::from_millis(100))
    }

    /// Stops all motion and keeps the tracking the mount had (the trait's rule, issue #432): the board's stop ends the RA axis too, and its tracking is
    /// only that axis running at the sidereal rate, so a tracking mount has the rate put back once both axes are at rest. A mount that was not
    /// tracking (or was in a Go to, which the driver counts as not tracking) stays stopped.
    fn stop(&mut self) -> Result<()> {
        let was_tracking = self.tracking;
        self.stop_motion();
        if was_tracking {
            self.wait_at_rest(1)?;
            self.run_tracking()?;
            self.tracking = true;
        }
        Ok(())
    }

    /// A read-only question by name: `e1` (board version), `a1`, `a2`, `b1`, `g1`, `g2`, `f1`, `f2`, `j1`, `j2`, `D1`, and on any board the advanced
    /// set's inquiries `X1` or `X2` followed by `00` and a two-digit code (`X10001` status, `X10002` resolution, `X10003` position, `X10005` version,
    /// `X10007` speed: GSS's rule for an inquiry is data starting `00`): for finding out on a real mount.
    fn query(&mut self, what: &str) -> Result<String> {
        let b = what.as_bytes();
        if b.len() == 6 && b[0] == b'X' && matches!(b[1], b'1' | b'2') && &what[2..4] == "00" && b[4..].iter().all(|c| c.is_ascii_hexdigit()) {
            return talk(&mut self.port, 'X', b[1] - b'0', &what[2..]);
        }
        let ok = b.len() == 2 && matches!(b[0], b'e' | b'a' | b'b' | b'g' | b'f' | b'j' | b'D' | b'h' | b'i' | b'k') && matches!(b[1], b'1' | b'2') && !(b[0] == b'k');
        if !ok { return Err(Error::Invalid(format!("{what} is not one of the questions allowed: e a b g f j D h i, then 1 or 2; or X1/X2 then 00 and two hex digits"))); }
        talk(&mut self.port, b[0] as char, b[1] - b'0', "")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    #[test]
    fn a_timed_pulse_is_unsupported_and_sends_nothing() {
        let mut m = mount("");
        let before = m.port.written.clone();
        let e = m.pulse_guide(100, 0, RadPerSec(SIDEREAL_RATE.0 * 0.5)).unwrap_err();
        assert!(matches!(e, Error::Unsupported(_)), "{e}");
        assert_eq!(m.port.written, before, "no fall back to an open-ended move");
    }

    struct Mock { written: String, replies: VecDeque<u8> }
    impl Port for Mock {}
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.replies.pop_front() {
                Some(b) => { buf[0] = b; Ok(1) }
                None => Err(std::io::ErrorKind::TimedOut.into()),
            }
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.written.push_str(&String::from_utf8_lossy(b)); Ok(b.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// 9024000 counts per revolution (an EQ6-R class figure), a 64 MHz... timer of 1,500,000 counts per second, 32 steps per tick, both axes initialised.
    fn connect_replies() -> String {
        // :e1 :a1 :a2 :b1 :g1 :g2, then :f1 :f2 (initialised, stopped)
        let cpr = enc24(9_024_000);
        let tmr = enc24(1_500_000);
        format!("=000700\r={cpr}\r={cpr}\r={tmr}\r=20\r=20\r=101\r=101\r")
    }

    fn mount(extra: &str) -> SkyWatcher<Mock> {
        SkyWatcher::new(Mock { written: String::new(), replies: format!("{}{extra}", connect_replies()).bytes().collect() }, "mock").unwrap()
    }

    fn site(m: &mut SkyWatcher<Mock>) {
        // latitude 30 north, longitude 0, a time at which the local sidereal time is known: 2026-11-30 00:00:00 UTC
        m.set_site_time(&SiteTime { latitude_deg: 30.0, longitude_east_deg: 0.0, unix_secs: 1_795_996_800, utc_offset_minutes: 0 }).unwrap();
    }

    #[test]
    fn the_numbers_are_little_endian_and_positions_are_offset() {
        assert_eq!(enc24(0x123456), "563412");
        assert_eq!(dec24("563412"), Some(0x123456));
        assert_eq!(enc_pos(0), "000080");
        assert_eq!(enc_pos(0x12), "120080");
        assert_eq!(dec_pos("341280"), Some(0x1234));
        assert_eq!(dec_pos(&enc_pos(-5000)), Some(-5000));
        assert_eq!(dec24("12"), None);
    }

    #[test]
    fn connecting_asks_the_board_and_changes_nothing() {
        let m = mount("");
        assert!(m.info().starts_with("Sky-Watcher EQ6"), "{}", m.info());
        assert_eq!(m.cpr, [9_024_000.0; 2]);
        assert_eq!(m.ratio, [32.0; 2]);
        assert!(m.port.written.starts_with(":e1\r:a1\r:a2\r:b1\r:g1\r:g2\r:f1\r:f2\r"), "{:?}", m.port.written);
        assert!(!m.port.written.contains(":J") && !m.port.written.contains(":G") && !m.port.written.contains(":K"));
        assert!(!m.tracking);
        assert!(m.position_starts_at_power_on(), "no absolute encoders: the zero is where it was switched on (issue #600)");
    }

    #[test]
    fn a_port_that_does_not_answer_or_answers_as_something_else_says_so() {
        let e = SkyWatcher::new(Mock { written: String::new(), replies: VecDeque::new() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("Sky-Watcher"), "{e}");
        let e = SkyWatcher::new(Mock { written: String::new(), replies: "=ZZ\r".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("six hex digits"), "{e}");
        let e = SkyWatcher::new(Mock { written: String::new(), replies: "On-Step#".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("Sky-Watcher"), "{e}");
    }

    #[test]
    fn an_error_answer_gives_the_controllers_reason() {
        let mut m = mount("!2\r");
        let e = talk(&mut m.port, 'G', 1, "10").unwrap_err();
        assert!(e.to_string().contains("not stopped"), "{e}");
    }

    #[test]
    fn the_status_digits_are_read_per_axis() {
        let s = parse_status("101").unwrap();
        assert!(s.speed_mode && !s.ccw && !s.fast && !s.running && s.initialised);
        let s = parse_status("771").unwrap();
        assert!(s.speed_mode && s.ccw && s.fast && s.running && s.blocked);
        assert!(parse_status("10").is_none() && parse_status("1x1").is_none());
    }

    #[test]
    fn the_timer_preset_follows_the_documents_formula_and_uses_high_speed_above_128x() {
        let m = mount("");
        // sidereal: counts per second = 9,024,000 / 86164.09 = 104.73; preset = 1,500,000 / 104.73
        let (p, fast) = m.preset(1, 360.0 / SIDEREAL_DAY_S).unwrap();
        assert!(!fast && (p as f64 - 1_500_000.0 / (9_024_000.0 / SIDEREAL_DAY_S)).abs() < 1.0, "{p}");
        // 400x sidereal: faster than the limit, so the preset is multiplied by the high speed ratio
        let (p2, fast2) = m.preset(1, 400.0 * 360.0 / SIDEREAL_DAY_S).unwrap();
        assert!(fast2 && (p2 as f64 - 32.0 * 1_500_000.0 / (400.0 * 9_024_000.0 / SIDEREAL_DAY_S)).abs() < 1.0, "{p2}");
        assert!(m.preset(1, 0.0).is_err());
    }

    #[test]
    fn tracking_stops_the_axis_sets_the_mode_the_preset_and_starts_it() {
        // :f1 (stopped) in stop_axis, then G, I, J
        let mut m = mount("=101\r=\r=\r=\r");
        m.port.written.clear();
        m.set_tracking(true).unwrap();
        let w = m.port.written.clone();
        assert!(w.starts_with(":f1\r:G110\r:I1"), "{w}");
        assert!(w.ends_with(":J1\r"), "{w}");
        assert!(m.tracking);
    }

    #[test]
    fn a_running_axis_is_stopped_and_waited_for_before_the_mode_changes() {
        // running, then (after :K1) stopped
        let mut m = mount("=111\r=\r=101\r=\r=\r=\r");
        m.port.written.clear();
        m.set_tracking(true).unwrap();
        assert!(m.port.written.starts_with(":f1\r:K1\r:f1\r:G110\r"), "{}", m.port.written);
    }

    #[test]
    fn home_is_the_pole_and_the_position_is_worked_out_from_the_site_and_the_time() {
        let mut m = mount(&format!("={}\r={}\r", enc_pos(0), enc_pos(0)));
        site(&mut m);
        let (ra, dec) = m.equatorial().unwrap().unwrap();
        assert!((dec - 90.0).abs() < 1e-9, "{dec}");
        let lst = m.lst_hours().unwrap();
        // home stands for the hour angle -6h: right ascension is the sidereal time plus six hours
        assert!((ra - (lst + 6.0).rem_euclid(24.0)).abs() < 1e-3, "{ra} {lst}");
        // falling Dec counts tip the telescope east of the pole (a Wave 150i): the same hour angle, a lower declination
        let mut m = mount(&format!("={}\r={}\r", enc_pos(0), enc_pos(-50_000)));
        site(&mut m);
        let (ra, dec) = m.equatorial().unwrap().unwrap();
        let lst = m.lst_hours().unwrap();
        assert!(dec < 90.0 && (ra - (lst + 6.0).rem_euclid(24.0)).abs() < 1e-3, "{ra} {dec} {lst}");
        // without a site there is no pointing to give
        let mut m = mount(&format!("={}\r={}\r", enc_pos(0), enc_pos(0)));
        assert_eq!(m.equatorial().unwrap(), None);
        // the board takes the site and time (the app offers to send them) but cannot report them, and keeping them writes nothing to it
        assert!(m.can_set_site_time());
        assert_eq!(m.read_site_time().unwrap(), None);
        m.port.written.clear();
        site(&mut m);
        assert_eq!(m.port.written, "");
    }

    #[test]
    fn a_goto_refuses_without_a_site_and_below_the_horizon_and_moves_nothing() {
        let mut m = mount("");
        m.port.written.clear();
        assert!(m.goto_equatorial(1.0, 1.0).unwrap_err().to_string().contains("site and time"));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        // the opposite side of the sky from the zenith at latitude 30: hour angle 12h, declination -80
        let e = m.goto_equatorial((lst + 12.0).rem_euclid(24.0), -80.0).unwrap_err();
        assert!(e.to_string().contains("below"), "{e}");
        assert_eq!(m.port.written, "");
    }

    #[test]
    fn a_goto_sets_mode_distance_and_brake_on_each_axis_and_starts_them() {
        // positions 0,0 (read), then each axis: status (stopped), and a bare = for each of the five commands
        let mut m = mount(&format!("={}\r={}\r=101\r=\r=\r=\r=\r=\r=101\r=\r=\r=\r=\r=\r", enc_pos(0), enc_pos(0)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        // on the meridian at declination 60: the hour angle is 0, so 6 hours from home
        m.port.written.clear();
        m.goto_equatorial(lst, 60.0).unwrap();
        let w = m.port.written.clone();
        // long moves: high speed Go to, forward, at the fastest preset (6), the brake a tenth of the move capped at 3200 (as INDI's EQMod)
        assert!(w.contains(":G100\r:I1060000\r:H1") && w.contains(&format!(":M1{}\r:J1\r", enc24(3_200))), "{w}");
        // the telescope stays on the east side of the pier, where the Dec counts fall (DEC_SIGN): backward
        assert!(w.contains(":G201\r:I2060000\r:H2") && w.contains(":J2\r"), "{w}");
        // the RA axis turns 90 degrees (a quarter of the counts per revolution), the Dec axis 30 degrees
        assert!(w.contains(&format!(":H1{}\r", enc24(2_256_000))), "{w}");
        assert!(w.contains(&format!(":H2{}\r", enc24(752_000))), "{w}");
        assert!(!m.tracking);
    }

    #[test]
    fn a_goto_keeps_the_counterweight_down_at_every_hour_angle_from_either_side() {
        // issue #677: from the west (counterweight east) a target in the east at an hour angle of -3h took the 69 degree turn through the pole and
        // ended counterweight-up. Home is count 0 with the shaft down: the RA axis angle a1 from home is the shaft's angle, level at +-90 degrees.
        let deg: f64 = 360.0 / 9_024_000.0;
        for start_deg in [-120.0f64, -60.0, 0.0, 60.0, 120.0] {
            for h in -12..12 {
                for ha in [h as f64, h as f64 + 0.5] {
                    let c0 = (start_deg / deg).round() as i64;
                    let mut m = mount(&format!("={}\r={}\r", enc_pos(c0), enc_pos(0)));
                    site(&mut m);
                    let lst = m.lst_hours().unwrap();
                    let ra = (lst - ha).rem_euclid(24.0);
                    // declination 20 at latitude 30 keeps the whole day above the 5 degree limit only part of the time: skip the ones the driver refuses
                    if altitude_deg(30.0, ha.rem_euclid(24.0), 20.0) < MIN_ALTITUDE_DEG { continue; }
                    let (c1, c2) = m.counts_for(ra, 20.0, (c0, 0)).unwrap();
                    let a1 = c1 as f64 * deg;
                    assert!(a1.abs() <= 90.0 + COUNTERWEIGHT_MARGIN_DEG + 0.01, "HA {ha} from {start_deg}: the shaft ends at {a1} degrees from down");
                    // the far side of the pole carries the telescope's other side: the Dec count is on the side the pose says
                    let flipped = ((c2 as f64 * DEC_SIGN) < 0.0) as u8;
                    let (hh, _) = if flipped == 1 { (ha + 12.0, 0.0) } else { (ha, 0.0) };
                    assert!((wrap_deg((hh - m.ha0_hours) * 15.0) - a1).abs() < 0.01, "HA {ha}: the Dec side and the RA angle disagree");
                    // and the sky position of those counts is the target
                    let (rr, dd) = m.sky_position(c1, c2).unwrap();
                    assert!((dd - 20.0).abs() < 0.01 && (wrap_deg((rr - ra) * 15.0)).abs() < 0.01, "HA {ha}: {rr} {dd}");
                }
            }
        }
    }

    #[test]
    fn the_reported_west_start_and_an_east_target_ends_on_the_normal_side_not_through_the_pole() {
        // phil's case, in the model's units: RA axis -55 degrees from home (the telescope west of the pier is the flipped pose), a target at -3.3h
        let deg: f64 = 360.0 / 9_024_000.0;
        let c0 = (-55.2 / deg).round() as i64;
        let mut m = mount(&format!("={}\r={}\r", enc_pos(c0), enc_pos(0)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        let (c1, c2) = m.counts_for((lst + 3.3).rem_euclid(24.0), 40.0, (c0, 0)).unwrap();
        assert!(c2 <= 0, "the telescope is on the east side of the pier (Dec counts fall)");
        assert!((c1 as f64 * deg - 40.5).abs() < 0.1, "{}", c1 as f64 * deg);
    }

    #[test]
    fn a_goto_that_is_nearer_through_the_counterweight_up_half_still_goes_the_safe_way() {
        // from a1 = +100 (shaft just past level) to a target whose safe pose is at a1 = -80: the turn is 180, the unsafe pose at +100 is a turn of 0
        let deg: f64 = 360.0 / 9_024_000.0;
        let c0 = (100.0 / deg).round() as i64;
        let mut m = mount(&format!("={}\r={}\r", enc_pos(c0), enc_pos(0)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        // the normal pose at a1 = +100 is HA = -6 + 100/15 h; the target's HA is that one, so the flipped pose is a1 = -80
        let ha = -6.0 + 100.0 / 15.0;
        let (c1, _) = m.counts_for((lst - ha).rem_euclid(24.0), 40.0, (c0, 0)).unwrap();
        assert!((c1 as f64 * deg + 80.0).abs() < 0.1, "{}", c1 as f64 * deg);
    }

    /// Issue #677, as seen on a real Wave 150i: 3 degrees past the meridian the Go to stays, 6 degrees past it flips, and the sky distance (2.6 degrees
    /// between the two) says nothing about the half turn of the RA axis. The preview sends nothing.
    #[test]
    fn the_preview_tells_a_flip_and_the_axis_turn_and_sends_nothing() {
        let deg: f64 = 360.0 / 9_024_000.0;
        let (c1, c2) = ((92.7 / deg).round() as i64, (-60.0 / deg).round() as i64);
        let mut m = mount(&format!("={}\r={}\r", enc_pos(c1), enc_pos(c2)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        assert_eq!(m.goto_preview((lst - 0.4).rem_euclid(24.0), 30.0), None, "nothing was read yet");
        m.counts(1).unwrap();
        m.counts(2).unwrap();
        m.port.written.clear();
        let past = m.goto_preview((lst - 0.4).rem_euclid(24.0), 30.0).unwrap();
        assert!(past.flip && (past.ra_axis_deg - 177.0).abs() < 0.5 && (past.dec_axis_deg - 120.0).abs() < 0.5, "{past:?}");
        let near = m.goto_preview((lst - 0.2).rem_euclid(24.0), 30.0).unwrap();
        assert!(!near.flip && near.ra_axis_deg < 1.0, "{near:?}");
        assert_eq!(m.port.written, "");
    }

    /// The pose the night flip compares before and after a Go to: the side of the declination counts, none at the pole and none before the counts are read.
    #[test]
    fn the_pose_is_the_side_of_the_declination_counts_and_none_at_the_pole_or_unread() {
        let deg: f64 = 360.0 / 9_024_000.0;
        let mut m = mount(&format!("={}\r={}\r", enc_pos(0), enc_pos(0)));
        site(&mut m);
        assert_eq!(m.pier_pose(), None, "nothing was read yet");
        m.counts(1).unwrap();
        m.counts(2).unwrap();
        assert_eq!(m.pier_pose(), None, "at the pole (home) the telescope is on neither side");
        let mut m = mount(&format!("={}\r={}\r", enc_pos((92.7 / deg).round() as i64), enc_pos((-60.0 / deg).round() as i64)));
        site(&mut m);
        m.counts(1).unwrap();
        m.counts(2).unwrap();
        let before = m.pier_pose();
        let mut n = mount(&format!("={}\r={}\r", enc_pos((-87.3 / deg).round() as i64), enc_pos((60.0 / deg).round() as i64)));
        site(&mut n);
        n.counts(1).unwrap();
        n.counts(2).unwrap();
        assert!(before.is_some() && n.pier_pose().is_some() && before != n.pier_pose(), "{before:?} against {:?}", n.pier_pose());
    }

    #[test]
    fn leaving_home_is_not_a_flip() {
        let mut m = mount(&format!("={}\r={}\r", enc_pos(0), enc_pos(0)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        m.counts(1).unwrap();
        m.counts(2).unwrap();
        for ha in [-3.0, 3.0] {
            assert!(!m.goto_preview((lst - ha).rem_euclid(24.0), 30.0).unwrap().flip);
        }
    }

    #[test]
    fn a_short_move_runs_in_low_speed_goto_with_a_small_brake() {
        let mut m = mount("=101\r=\r=\r=\r=\r=\r");
        m.port.written.clear();
        m.goto_axis(2, 0, -5_000).unwrap();
        assert_eq!(m.port.written, format!(":f2\r:G221\r:I2120000\r:H2{}\r:M2{}\r:J2\r", enc24(5_000), enc24(200)));
    }

    #[test]
    fn sync_moves_the_models_offsets_and_nothing_else() {
        let mut m = mount(&format!("={}\r={}\r={}\r={}\r", enc_pos(0), enc_pos(0), enc_pos(0), enc_pos(0)));
        site(&mut m);
        let lst = m.lst_hours().unwrap();
        m.port.written.clear();
        // the telescope at home is told it points at the meridian, declination 40
        m.sync_equatorial(lst, 40.0).unwrap();
        assert_eq!(m.port.written, ":j1\r:j2\r");
        let (ra, dec) = m.equatorial().unwrap().unwrap();
        assert!((ra - lst).abs() < 1e-3 && (dec - 40.0).abs() < 1e-6, "{ra} {dec}");
        assert!(m.can_sync());
    }

    #[test]
    fn the_pad_speed_and_direction_and_stop() {
        let mut m = mount("=101\r=\r=\r=\r=111\r=\r=101\r");
        m.port.written.clear();
        // east (primary positive, as the ZWO driver and the pad's E) runs against the tracking: backward
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(8.0 * SIDEREAL_RATE.0))).unwrap();
        assert!(m.port.written.starts_with(":f1\r:G111\r:I1") && m.port.written.ends_with(":J1\r"), "{}", m.port.written);
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        assert!(m.port.written.starts_with(":f1\r:K1\r"), "{}", m.port.written);
        assert!(m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(3.0 * SIDEREAL_RATE.0))).is_err());
        assert_eq!(m.slew_speeds().len(), 8);
        assert!(m.slewing_speed_supported(RadPerSec(16.0 * SIDEREAL_RATE.0)) && !m.slewing_speed_supported(RadPerSec(3.0 * SIDEREAL_RATE.0)));
    }

    #[test]
    fn west_runs_with_the_tracking_and_north_follows_the_side_of_the_pier() {
        // west: forward, as the tracking
        let mut m = mount("=101\r=\r=\r=\r");
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(-8.0 * SIDEREAL_RATE.0))).unwrap();
        assert!(m.port.written.starts_with(":f1\r:G110\r"), "{}", m.port.written);
        // north with the Dec counts positive (the home side): towards count 0, backward
        let mut m = mount(&format!("={}\r=101\r=\r=\r=\r", enc_pos(50_000)));
        m.port.written.clear();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(8.0 * SIDEREAL_RATE.0))).unwrap();
        assert!(m.port.written.starts_with(":j2\r:f2\r:G211\r"), "{}", m.port.written);
        // north past the pole (Dec counts negative, the other side of the pier): towards count 0 is forward
        let mut m = mount(&format!("={}\r=101\r=\r=\r=\r", enc_pos(-50_000)));
        m.port.written.clear();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(8.0 * SIDEREAL_RATE.0))).unwrap();
        assert!(m.port.written.starts_with(":j2\r:f2\r:G210\r"), "{}", m.port.written);
        // and south there is backward
        let mut m = mount(&format!("={}\r=101\r=\r=\r=\r", enc_pos(-50_000)));
        m.port.written.clear();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(-8.0 * SIDEREAL_RATE.0))).unwrap();
        assert!(m.port.written.starts_with(":j2\r:f2\r:G211\r"), "{}", m.port.written);
    }

    #[test]
    fn a_stop_ends_the_motion_and_keeps_the_tracking_the_mount_had() {
        // classic set, tracking on, the RA axis running: stop = :f1 :K1 :f2, then the rest is waited for (:f1) and the rate is put back (:f1 :G :I :J)
        let mut m = mount("=101\r=\r=\r=\r");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.port.replies = "=111\r=\r=101\r=101\r=101\r=\r=\r=\r".bytes().collect();
        m.stop().unwrap();
        let track = format!(":G110\r:I1{}\r:J1\r", enc24(m.preset(1, m.ra_track_deg_s()).unwrap().0));
        assert_eq!(m.port.written, format!(":f1\r:K1\r:f2\r:f1\r:f1\r{track}"));
        assert!(m.tracking);
        // tracking off, a pad move running: the stop is only the stop, nothing is started
        let mut m = mount("");
        m.port.replies = "=111\r=\r=101\r".bytes().collect();
        m.stop().unwrap();
        assert_eq!(m.port.written.split(":e1").last().unwrap().split(":f2\r").last().unwrap(), "");
        assert!(!m.tracking);
    }

    #[test]
    fn a_wave_stop_keeps_the_tracking_on_the_advanced_set() {
        let mut m = wave("");
        m.port.replies = "=\r=\r=\r".bytes().collect();
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        // both axes asked (the RA one runs), the advanced stop, the rest waited for, then the sidereal velocity again on the fly
        m.port.replies = "=00000041\r=\r=00000040\r=00000040\r=\r".bytes().collect();
        m.stop().unwrap();
        let t = (360.0 / SIDEREAL_DAY_S * 1024.0 * 3_878_400.0 / 360.0_f64).round() as i64 * 4;
        assert_eq!(m.port.written, format!(":X10001\r:X10504\r:X20001\r:X10001\r:X102{}\r", hex64(t)));
        assert!(m.tracking);
    }

    #[test]
    fn a_pad_move_ends_in_the_tracking_the_mount_had_and_in_no_other() {
        // tracking on; a fast pad move (the board reports high speed mode); release: tracking again
        let mut m = mount("=101\r=\r=\r=\r");
        m.set_tracking(true).unwrap();
        // the move: :f1 running (tracking), :K1, :f1 stopped, then :G :I :J; a poll: :f1 (high speed), :f2, :j1, :j2; the release: :f1 running,
        // :K1, :f1 stopped, then tracking again: :f1 stopped, :G :I :J
        m.port.replies = format!("=111\r=\r=101\r=\r=\r=\r=511\r=101\r={}\r={}\r=511\r=\r=101\r=101\r=\r=\r=\r", enc_pos(0), enc_pos(0)).bytes().collect();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(800.0 * SIDEREAL_RATE.0))).unwrap();
        // a poll during the move must not lose the tracking
        let s = m.state().unwrap();
        assert_eq!(s.slewing, Some(true));
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        let track = format!(":G110\r:I1{}\r:J1\r", enc24(m.preset(1, m.ra_track_deg_s()).unwrap().0));
        assert!(m.port.written.ends_with(&track), "{}", m.port.written);
        assert!(m.tracking);
        // tracking off; a slow pad move (the board reports slow speed mode, which looks like tracking); release: nothing more than the stop
        let mut m = mount("");
        m.port.replies = format!("=101\r=\r=\r=\r=111\r=101\r={}\r={}\r=111\r=\r=101\r", enc_pos(0), enc_pos(0)).bytes().collect();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(64.0 * SIDEREAL_RATE.0))).unwrap();
        let s = m.state().unwrap();
        assert_eq!((s.tracking, s.slewing), (Some(false), Some(true)));
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        assert_eq!(m.port.written, ":f1\r:K1\r:f1\r");
        assert!(!m.tracking);
    }

    /// A Wave 150i as found on 2026-12-09: firmware 3.66 (`034245`), 3,878,400 and 3,525,120 counts per revolution, 14 MHz, `:g` 1; the advanced
    /// resolution taken as four times the classic one (256 against 64 microsteps, GSS's note), positions read 1000 and -2000 classic counts.
    fn wave_replies() -> String {
        let (a1, a2) = (3_878_400i64, 3_525_120i64);
        let raw1 = (1_000 + 123_456) * 4; // the advanced reading has its own zero: the shift is found at connection
        let raw2 = (-2_000 - 77) * 4;
        format!("=034245\r={}\r={}\r={}\r=01\r=01\r={}\r={}\r={}\r={}\r={}\r={}\r=00000040\r=00000040\r",
            enc24(a1 as u32), enc24(a2 as u32), enc24(14_000_000), hex32(a1 * 4), enc_pos(1_000), hex32(raw1), hex32(a2 * 4), enc_pos(-2_000), hex32(raw2))
    }

    fn wave(extra: &str) -> SkyWatcher<Mock> {
        SkyWatcher::new(Mock { written: String::new(), replies: format!("{}{extra}", wave_replies()).bytes().collect() }, "mock").unwrap()
    }

    #[test]
    fn a_wave_takes_the_advanced_set_lines_up_its_counts_and_moves_with_it() {
        let mut m = wave("");
        assert!(m.info().contains("firmware 3.66") && m.info().contains("advanced"), "{}", m.info());
        assert!(m.port.written.starts_with(":e1\r:a1\r:a2\r:b1\r:g1\r:g2\r:X10002\r:j1\r:X10003\r:X20002\r:j2\r:X20003\r:X10001\r:X20001\r"), "{}", m.port.written);
        assert_eq!(m.adv, Some(Advanced { factor: [4, 4], shift: [123_456, -77] }));
        // the advanced position reading, scaled and shifted, gives the classic counts
        m.port.replies = format!("={}\r", hex32((5_000 + 123_456) * 4)).bytes().collect();
        assert_eq!(m.counts(1).unwrap(), 5_000);
        // the pad stops at 400x on this board (800x runs 2.24 times too fast on it): 800x is neither offered nor taken, and nothing is sent
        assert_eq!(m.slew_speeds().last(), Some(&400.0));
        assert!(!m.slewing_speed_supported(RadPerSec(800.0 * SIDEREAL_RATE.0)));
        m.port.written.clear();
        assert!(m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(800.0 * SIDEREAL_RATE.0))).is_err());
        assert_eq!(m.port.written, "");
        // 400x east: one velocity command, against the tracking, no high speed mode and no :g
        m.port.replies = "=\r".bytes().collect();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(400.0 * SIDEREAL_RATE.0))).unwrap();
        let v = (400.0 * 360.0 / SIDEREAL_DAY_S * 1024.0 * 3_878_400.0 / 360.0_f64).round() as i64 * 4;
        assert_eq!(m.port.written, format!(":X102{}\r", hex64(-v)));
        assert!(hex64(-v).starts_with("FFFFFFFF"), "{}", hex64(-v));
        // release with tracking off: the advanced stop, waited for
        m.port.written.clear();
        m.port.replies = "=00000041\r=\r=00000040\r".bytes().collect();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        assert_eq!(m.port.written, ":X10001\r:X10504\r:X10001\r");
        // tracking: the sidereal velocity, forward; a pad release goes back to it on the fly
        m.port.written.clear();
        m.port.replies = "=\r=\r=\r".bytes().collect();
        m.set_tracking(true).unwrap();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(-400.0 * SIDEREAL_RATE.0))).unwrap();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        let t = (360.0 / SIDEREAL_DAY_S * 1024.0 * 3_878_400.0 / 360.0_f64).round() as i64 * 4;
        assert_eq!(m.port.written, format!(":X102{}\r:X102{}\r:X102{}\r", hex64(t), hex64((400.0 * 360.0 / SIDEREAL_DAY_S * 1024.0 * 3_878_400.0 / 360.0_f64).round() as i64 * 4), hex64(t)));
        assert!(m.tracking);
    }

    #[test]
    fn a_wave_goes_to_an_absolute_target_in_its_own_units() {
        let mut m = wave("");
        m.port.written.clear();
        m.port.replies = "=\r".bytes().collect();
        m.goto_axis(1, 5_000, 20_000).unwrap();
        // the speed field is 0, the board's own, exactly what 0.27.0 sent (issue #678): never a speed
        assert_eq!(m.port.written, format!(":X104{}0000000000000000\r", hex32((20_000 + 123_456) * 4)));
        // no move, nothing sent
        m.port.written.clear();
        m.goto_axis(2, 7, 7).unwrap();
        assert_eq!(m.port.written, "");
    }

    /// The board of the 2026-12-18 report (a Wave 150i, firmware 3.66, advanced set) with the shift 0 its advanced counts had.
    fn wave_no_shift() -> SkyWatcher<Mock> {
        let (a1, a2) = (3_878_400i64, 3_525_120i64);
        let r = format!("=034245\r={}\r={}\r={}\r=01\r=01\r={}\r={}\r={}\r={}\r={}\r={}\r=00000040\r=00000040\r",
            enc24(a1 as u32), enc24(a2 as u32), enc24(14_000_000), hex32(a1 * 4), enc_pos(1_000), hex32(1_000 * 4), hex32(a2 * 4), enc_pos(-2_000), hex32(-2_000 * 4));
        SkyWatcher::new(Mock { written: String::new(), replies: r.bytes().collect() }, "mock").unwrap()
    }

    /// Issue #678, 2026-12-18: 0.29.0 sent `:X104000000000000000004654B74` for Home on a Wave 150i, which ran away (+199 degrees). Home and a Go to
    /// send EXACTLY what 0.27.0 sent, whatever was saved or set: these strings must never change until a real board has confirmed a speed format.
    #[test]
    fn home_and_go_to_on_a_wave_send_exactly_what_0_27_0_sent_and_never_a_speed() {
        let mut m = wave_no_shift();
        assert_eq!(m.adv, Some(Advanced { factor: [4, 4], shift: [0, 0] }));
        // Home from 0.35 degrees away in RA (counts -15016), Dec at 0: only RA moves
        m.port.written.clear();
        m.port.replies = format!("={}\r={}\r=\r", hex32(-15_016 * 4), hex32(0)).bytes().collect();
        m.go_home().unwrap();
        assert_eq!(m.port.written, ":X10003\r:X20003\r:X104000000000000000000000000\r");
        // a Go to, both axes: the target and then sixteen zeros, in both
        m.port.written.clear();
        m.port.replies = "=\r=\r".bytes().collect();
        m.goto_axis(1, 0, 20_000).unwrap();
        m.goto_axis(2, 0, -5_000).unwrap();
        assert_eq!(m.port.written, format!(":X104{}0000000000000000\r:X204{}0000000000000000\r", hex32(20_000 * 4), hex32(-5_000 * 4)));
        // no speed field of any other value, whatever the setting is asked to be
        for x in [16.0, 64.0, 400.0, 800.0, 1800.0, 0.0] {
            assert!(m.set_goto_speed(x).is_err(), "{x} was accepted");
        }
        m.port.written.clear();
        m.port.replies = "=\r".bytes().collect();
        m.goto_axis(1, 0, 123_456).unwrap();
        let line = m.port.written.trim_end().to_string();
        assert!(line.starts_with(":X104") && line.len() == 5 + 8 + 16 && line.ends_with("0000000000000000"), "{line}");
        // the setting is reported as not applying (the page greys it with its reason)
        let g = m.goto_speed().unwrap();
        assert_eq!((g.x, g.applies), (0.0, false));
    }

    #[test]
    fn another_advanced_board_sends_the_same_zero_speed_field() {
        let r = wave_replies().replacen("=034245", "=034246", 1);
        let mut m = SkyWatcher::new(Mock { written: String::new(), replies: r.bytes().collect() }, "mock").unwrap();
        m.port.written.clear();
        m.port.replies = "=\r".bytes().collect();
        m.goto_axis(1, 0, 10_000).unwrap();
        assert_eq!(m.port.written, format!(":X104{}0000000000000000\r", hex32((10_000 + 123_456) * 4)));
        assert!(m.set_goto_speed(800.0).is_err());
        assert!(!m.goto_speed().unwrap().applies);
    }

    #[test]
    fn the_command_set_is_chosen_as_gss_chooses_it() {
        assert!(takes_advanced("034245"));
        assert!(!takes_advanced("032200") && takes_advanced("032201"));
        assert!(!takes_advanced("038207"), "Star Adventurer");
        assert!(!takes_advanced("0327A5") && takes_advanced("0328A5"), "AZ-GTi before 3.40");
        assert!(!takes_advanced("000700") && !takes_advanced("ZZ") && !takes_advanced("0342"));
        assert_eq!(dec32("FFFFFFFF"), Some(-1));
        assert_eq!(hex32(-1), "FFFFFFFF");
        assert_eq!(hex64(-2), "FFFFFFFFFFFFFFFE");
        assert_eq!(parse_status_adv("00000041").map(|s| (s.running, s.initialised)), Some((true, true)));
    }

    // ---- the debug speed test (issue #367) ----

    fn raw(c: i64) -> String { format!("={}\r", hex32((c + 123_456) * 4)) }

    #[test]
    fn the_measured_rate_is_the_counts_over_the_time_in_degrees_and_in_sidereal_multiples() {
        let dpc = 360.0 / 3_878_400.0;
        let sid = 360.0 / SIDEREAL_DAY_S;
        // a board that runs 2.24 times too fast at a rate of 600x: 1344x of sidereal, after a start-up that covers less
        let per_s = 600.0 * 2.24 * sid / dpc;
        let at = |t: f64| -> (f64, i64) { (t, (per_s * (t - 0.2).max(0.0)).round() as i64) };
        let samples = vec![at(0.0), at(0.5), at(1.0), at(1.5), at(2.0)];
        let r = speed_test_reading(Axis::Primary, 600, 2.0, 2.02, dpc, &samples, Some(samples[4].1 + 1000));
        assert_eq!((r.counts_before, r.counts_at_stop), (0, samples[4].1));
        assert!((r.steady_multiple.unwrap() - 1344.0).abs() < 0.5, "{:?}", r.steady_multiple);
        assert!((r.steady_deg_per_s.unwrap() - 1344.0 * sid).abs() < 0.01);
        // the average has the start-up in it, so it is lower
        assert!(r.average_multiple < 1344.0 && r.average_multiple > 1200.0, "{}", r.average_multiple);
        assert!((r.stop_overrun_deg.unwrap() - 1000.0 * dpc).abs() < 1e-9);
        assert_eq!((r.requested_multiple, r.requested_s, r.measured_s), (600, 2.0, 2.02));
        // one reading only: no steady rate, the average is what there is; no time, no rate
        let one = speed_test_reading(Axis::Secondary, 500, 1.0, 1.0, dpc, &[(0.0, 5), (0.9, 5 + 3000)], None);
        assert!(one.steady_deg_per_s.is_none() && (one.average_deg_per_s - 3000.0 * dpc / 0.9).abs() < 1e-9 && one.stop_overrun_deg.is_none());
        let none = speed_test_reading(Axis::Primary, 500, 1.0, 0.0, dpc, &[(0.0, 5)], None);
        assert_eq!(none.average_deg_per_s, 0.0);
        // a negative run (counts falling) reads as the same size
        let down = speed_test_reading(Axis::Primary, 500, 1.0, 1.0, dpc, &[(0.0, 0), (1.0, -3000)], None);
        assert!((down.average_deg_per_s - 3000.0 * dpc).abs() < 1e-9);
    }

    #[test]
    fn a_speed_test_outside_its_limits_is_refused_and_sends_nothing() {
        let mut m = wave("");
        m.port.written.clear();
        for bad in [0u32, 399, 801, 1000] {
            assert!(matches!(m.speed_test(Axis::Primary, bad, Duration::from_secs(1)), Err(Error::Invalid(_))), "{bad}");
        }
        for bad in [0.0, 0.4, 3.1, 60.0] {
            assert!(matches!(m.speed_test(Axis::Primary, 500, Duration::from_secs_f64(bad)), Err(Error::Invalid(_))), "{bad}");
        }
        assert_eq!(m.port.written, "", "nothing was sent");
        assert!(m.can_speed_test());
    }

    #[test]
    fn a_speed_test_sets_the_rate_as_a_pad_press_does_never_the_goto_speed_field_and_always_stops() {
        let mut m = wave("");
        // c0, the velocity, one reading, then the stops: the board stop, the driver's stop (RA reads as running, so it is sent again, then Dec), the wait, the last reading
        m.port.replies = format!("{}=\r{}=\r=00000041\r=\r=00000040\r=00000040\r{}", raw(1_000), raw(1_000 - 4_000), raw(1_000 - 4_050)).bytes().collect();
        m.port.written.clear();
        let r = m.speed_test_run(Axis::Primary, 450, Duration::from_millis(40), Duration::from_millis(100)).unwrap();
        // 450x east: against the tracking, the velocity of the pad's rate, in steps per 1024 s times the resolution factor
        let v = (450.0 * 360.0 / SIDEREAL_DAY_S * 1024.0 * 3_878_400.0 / 360.0_f64).round() as i64 * 4;
        assert_eq!(m.port.written, format!(":X10003\r:X102{}\r:X10003\r:X10504\r:X10001\r:X10504\r:X20001\r:X10001\r:X10003\r", hex64(-v)));
        assert!(!m.port.written.contains(":X104"), "the Go to speed field is never involved");
        assert_eq!((r.counts_before, r.counts_at_stop, r.counts_after), (1_000, -3_000, Some(-3_050)));
        assert!(r.measured_s >= 0.04 && r.samples.len() == 2);
        assert!(!m.pad[0], "the pad flag is cleared");
    }

    #[test]
    fn the_stop_is_sent_when_the_link_drops_in_the_middle_of_the_move() {
        let mut m = wave("");
        // the first reading and the velocity worked; the next reading gets no answer, and neither does anything after it
        m.port.replies = format!("{}=\r", raw(1_000)).bytes().collect();
        m.port.written.clear();
        let e = m.speed_test_run(Axis::Primary, 500, Duration::from_millis(40), Duration::from_millis(100)).unwrap_err().to_string();
        assert!(e.contains("ended early") && e.contains("NOT answered"), "{e}");
        let moved = m.port.written.find(":X102").expect("the move started");
        let stop = m.port.written.rfind(":X10504").expect("a stop was sent");
        assert!(stop > moved, "{}", m.port.written);
        assert!(!m.pad[0]);
    }

    #[test]
    fn the_stop_is_sent_when_the_speed_command_itself_is_refused_and_when_only_the_last_reading_fails() {
        // the board refuses the velocity: nothing ran, the stop is still sent and the error says what happened
        let mut m = wave("");
        m.port.replies = format!("{}!3\r=\r=00000040\r=00000040\r{}", raw(1_000), raw(1_000)).bytes().collect();
        m.port.written.clear();
        let e = m.speed_test_run(Axis::Primary, 500, Duration::from_millis(40), Duration::from_millis(100)).unwrap_err().to_string();
        assert!(e.contains("ended early") && e.contains("the stop was sent"), "{e}");
        assert!(m.port.written.contains(":X10504\r"), "{}", m.port.written);
        // everything worked but the reading after the stop: the reading is still given, without the stop's overrun
        let mut m = wave("");
        m.port.replies = format!("{}=\r{}=\r=00000040\r=00000040\r=00000040\r", raw(0), raw(2_000)).bytes().collect();
        let r = m.speed_test_run(Axis::Primary, 500, Duration::from_millis(40), Duration::from_millis(100)).unwrap();
        assert_eq!((r.counts_after, r.stop_overrun_deg), (None, None));
    }

    #[test]
    fn a_dec_speed_test_picks_its_direction_from_the_side_of_the_pier_like_the_pad() {
        let mut m = wave("");
        // Dec at +500 counts: the sign is the one the pad's north press takes there (`slew` uses the same helper)
        let expect = -(DEC_SIGN * if DEC_SIGN * 500.0 >= 0.0 { 1.0 } else { -1.0 });
        m.port.replies = raw(500).bytes().collect();
        assert_eq!(m.pad_counts_sign(2, true).unwrap(), expect);
    }

    #[test]
    fn only_a_short_list_of_questions_is_allowed() {
        let mut m = mount("=000700\r");
        assert_eq!(m.query("e1").unwrap(), "000700");
        assert!(m.query("J1").is_err());
        assert!(m.query("e3").is_err());
        let mut m = mount("=00000040\r");
        assert_eq!(m.query("X10003").unwrap(), "00000040");
        assert!(m.query("X10504").is_err() && m.query("X30003").is_err());
    }

    #[test]
    fn the_sidereal_time_is_right() {
        // 2000-01-01 12:00 UTC: GMST is 18.697374558 hours
        assert!((gmst_hours(946_728_000.0) - 18.697_374_558).abs() < 1e-4);
        assert!(model_from_version("000700").unwrap().contains("EQ6"));
        assert!(model_from_version("0007FE").unwrap().contains("mount type FE"));
        assert!(model_from_version("034245").unwrap().contains("mount type 45, firmware 3.66"));
        assert!(model_from_version("00").is_none());
    }
}
