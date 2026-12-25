//! Celestron mounts through their hand control (NexStar, NexStar+, StarSense): the NexStar 4/5/6/8 SE, SLT, CPC, Evolution (alt-az) and, with the
//! same commands, the equatorial ones (AVX, CGEM, CGX, CGE, Advanced GT). 9600 bit/s, 8N1, through the hand control's USB socket or its
//! RS-232 cable. **Never moved a real Celestron mount** (see docs/project/hardware-checklist.md). What one NexStar SE answered to questions
//! (2026-12-24, nothing moved): hand control 5.36, model code 11 although it is a 6SE, motor firmware 5.20, replies in 4 to 75 ms and about
//! 285 ms through the pass-through; while idle the motors answered "guide pulse active" (0x27) with 1 on both axes and an autoguide rate of 1.
//!
//! **Tracking only unless asked otherwise.** That answer to 0x27 means a motor that answers is not thereby one that takes guide pulses, so no
//! guide pulse is sent and guiding is refused. `SKYCTL_CELESTRON_GUIDE=1` turns the pulses on, to find out on a real mount. 0x27 is never read.
//!
//! Written from Celestron's NexStar Communication Protocol and Paquette's NexStar AUX Command Set (protocol descriptions; no code taken from
//! any driver). Every reply ends with `#`; replies are read by their length, since the binary ones may hold a `#` themselves. A command for a
//! motor goes through the hand control's pass-through (`P`), which answers one byte more than asked for when the motor did not take it.
//!
//! What this driver does not do: talk to the motors' bus directly (AUX port, WiFi), align (the person aligns on the hand control; until then
//! Go to and sync are refused), or choose the rate of an alt-az mount (the hand control computes both axes from the rate in its own menu).

use crate::ioptron::Port;
use skyctl_core::{Axis, Error, LinkInfo, Mount, MountSiteTime, MountState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
use std::io::{Read, Write};
use std::time::{Duration, Instant};

const BAUD: u32 = 9_600;
/// The protocol allows the hand control up to 3.5 s for a reply (it asks a motor on its bus first).
const REPLY_TIMEOUT: Duration = Duration::from_millis(3_500);
/// How long one read of the port waits; the reply as a whole has `REPLY_TIMEOUT`.
const READ_SLICE: Duration = Duration::from_millis(100);
/// A probe of an unknown port does not wait as long.
const PROBE_TIMEOUT: Duration = Duration::from_millis(800);
/// The hand control's version this driver needs: below it there is no way to read the tracking mode, so alt-az and equatorial cannot be told apart.
const MIN_VERSION: (u8, u8) = (2, 3);
/// Sync needs this one.
const SYNC_VERSION: (u8, u8) = (4, 10);

const AZ: u8 = 16; // azimuth, or right ascension
const ALT: u8 = 17; // altitude, or declination
const GUIDE_PULSE: u8 = 0x26;
/// The longest a motor times a guide pulse: 255 ticks of 10 ms.
const MAX_PULSE_MS: u32 = 2_550;
/// The pad's top speed: 3 degrees a second, in arcseconds a second.
const MAX_SLEW_ARCSEC_S: f64 = 3.0 * 3600.0;
const ARCSEC_PER_RAD: f64 = 206_264.806_247;

/// The pad's speeds, as multiples of sidereal (the variable rate takes any; these are the ones offered).
const SLEW_SPEEDS: [f64; 8] = [2.0, 4.0, 8.0, 16.0, 64.0, 128.0, 360.0, 720.0];

/// The special values of the motor's rate command on an equatorial mount (AUX command set): sidereal, solar, lunar.
fn guide_rate_value(rate: TrackingRate) -> u16 {
    match rate { TrackingRate::Sidereal => 0xFFFF, TrackingRate::Solar => 0xFFFE, TrackingRate::Lunar => 0xFFFD }
}

pub fn model_name(code: u8) -> String {
    let n = match code {
        1 => "GPS",
        3 => "i-Series",
        4 => "i-Series SE",
        5 => "CGE",
        6 => "Advanced GT",
        7 => "SLT",
        9 => "CPC",
        10 => "GT",
        // a 6SE has answered 11 (the "4/5 SE" of the protocol's table): the code does not say the size
        11 | 12 => "NexStar SE",
        14 => "CGEM",
        16 => "SkyProdigy",
        17 => "CPC Deluxe",
        20 => "AVX",
        22 => "Evolution",
        23 => "CGX",
        24 => "CGX-L",
        25 => "AstroFi",
        other => return format!("model {other}"),
    };
    n.into()
}

/// Models that are equatorial mounts (what is assumed while the tracking is off and no mode was ever seen).
fn equatorial_model(code: u8) -> bool { matches!(code, 5 | 6 | 14 | 20 | 23 | 24) }

/// What the tracking mode byte means, as one of 0 off, 1 alt-az, 2 equatorial north, 3 equatorial south. The CGE and Advanced GT hand controls
/// 3.01 to 3.04 number the equatorial ones 1 and 2.
fn mode_of(raw: u8, model: u8, version: (u8, u8)) -> u8 {
    if matches!(model, 5 | 6) && version.0 == 3 && (1..=4).contains(&version.1) && (1..=2).contains(&raw) { raw + 1 } else { raw }
}

fn raw_of_mode(mode: u8, model: u8, version: (u8, u8)) -> u8 {
    if matches!(model, 5 | 6) && version.0 == 3 && (1..=4).contains(&version.1) && (2..=3).contains(&mode) { mode - 1 } else { mode }
}

/// One command and its reply of `len` bytes before the closing `#`. `passthrough`: a `P` command, whose failed form is one byte longer.
fn transact<T: Port + ?Sized>(port: &mut T, cmd: &[u8], len: usize, timeout: Duration) -> Result<Vec<u8>> {
    port.discard_input(); // a late reply must never be read as this one's
    port.write_all(cmd)?;
    port.flush()?;
    let passthrough = cmd.first() == Some(&b'P');
    let started = Instant::now();
    let mut got: Vec<u8> = Vec::with_capacity(len + 2);
    let mut byte = [0u8; 1];
    // a refusal whose extra byte is itself '#' looks like success: a second '#' is given this long to arrive
    let mut ok_since: Option<Instant> = None;
    loop {
        match port.read(&mut byte) {
            Ok(0) => {}
            Ok(_) => got.push(byte[0]),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock | std::io::ErrorKind::Interrupted) => {
                if ok_since.is_some() { got.truncate(len); return Ok(got); }
            }
            Err(e) => return Err(e.into()),
        }
        if passthrough && got.len() >= len + 2 {
            return Err(Error::Unsupported("the motor did not take the command".into()));
        }
        if got.len() == len + 1 {
            if got[len] == b'#' {
                if !passthrough { got.truncate(len); return Ok(got); }
                ok_since.get_or_insert_with(Instant::now);
            } else if !passthrough {
                return Err(Error::Mount(format!("the hand control's reply did not end where expected: {got:?}")));
            } // else: the extra byte of a refusal, whose '#' is still to come
        }
        if ok_since.is_some_and(|t| t.elapsed() >= READ_SLICE) { got.truncate(len); return Ok(got); }
        if started.elapsed() >= timeout {
            return Err(Error::Mount(format!("the hand control did not answer within {:.1} s", timeout.as_secs_f64())));
        }
    }
}

/// A pass-through command to motor `axis`: `data` (the message and its bytes, at most 4) and how many reply bytes are wanted.
fn pass(axis: u8, data: &[u8], reply_len: u8) -> [u8; 8] {
    let mut c = [b'P', data.len() as u8, axis, 0, 0, 0, 0, reply_len];
    c[3..3 + data.len()].copy_from_slice(data);
    c
}

/// Two 32-bit fractions of a turn, `XXXXXXXX,XXXXXXXX`, as degrees.
fn parse_pair(b: &[u8]) -> Option<(f64, f64)> {
    let s = std::str::from_utf8(b).ok()?;
    let (a, c) = s.split_once(',')?;
    let deg = |h: &str| (h.len() == 8).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(|v| v as f64 / 4_294_967_296.0 * 360.0);
    Some((deg(a)?, deg(c)?))
}

/// Degrees as the protocol's precise fraction of a turn: the upper 24 bits are used.
fn turn_hex(deg: f64) -> String {
    let v = ((deg.rem_euclid(360.0) / 360.0 * 16_777_216.0).round() as u32 & 0x00FF_FFFF) << 8;
    format!("{v:08X}")
}

fn radec_command(c: char, ra_hours: f64, dec_deg: f64) -> String {
    format!("{c}{},{}", turn_hex(ra_hours * 15.0), turn_hex(dec_deg.clamp(-90.0, 90.0)))
}

/// Degrees, minutes, seconds of the size of `deg`.
fn dms(deg: f64) -> [u8; 3] {
    let s = (deg.abs() * 3600.0).round() as u32;
    [(s / 3600) as u8, (s / 60 % 60) as u8, (s % 60) as u8]
}

fn from_dms(b: &[u8], negative: bool) -> f64 {
    let v = b[0] as f64 + b[1] as f64 / 60.0 + b[2] as f64 / 3600.0;
    if negative { -v } else { v }
}

/// The 8 bytes of `W`: latitude, north (0) or south (1), longitude, east (0) or west (1).
fn location_bytes(lat: f64, lon_east: f64) -> [u8; 8] {
    let (a, o) = (dms(lat), dms(lon_east));
    [a[0], a[1], a[2], u8::from(lat < 0.0), o[0], o[1], o[2], u8::from(lon_east < 0.0)]
}

/// The 8 bytes of `H`: hour, minute, second, month, day, year from 2000, the zone as whole hours from UTC (256 - n for a negative one) and the
/// daylight saving flag. The offset the app has already holds any daylight saving, so it is sent with the flag off; an offset that is not whole
/// hours is rounded and the local time goes with the rounded one, so the instant is the same.
fn time_bytes(unix: i64, utc_offset_minutes: i32) -> Option<[u8; 8]> {
    use chrono::{Datelike, Timelike};
    let hours = (utc_offset_minutes as f64 / 60.0).round() as i32;
    let t = chrono::DateTime::from_timestamp(unix + hours as i64 * 3600, 0)?;
    let year = u8::try_from(t.year() - 2000).ok()?;
    Some([t.hour() as u8, t.minute() as u8, t.second() as u8, t.month() as u8, t.day() as u8, year, hours as i8 as u8, 0])
}

/// `h` answered: (UTC seconds, the zone's minutes without daylight saving).
fn parse_time(b: &[u8]) -> Option<(i64, i32)> {
    let [h, m, s, month, day, year, zone, dst] = <[u8; 8]>::try_from(b).ok()?;
    let hours = zone as i8 as i64;
    let local = chrono::NaiveDate::from_ymd_opt(2000 + year as i32, month as u32, day as u32)?.and_hms_opt(h as u32, m as u32, s as u32)?;
    let unix = local.and_utc().timestamp() - (hours + i64::from(dst != 0)) * 3600;
    Some((unix, (hours * 60) as i32))
}

struct Pulse { axis: u8, end: Instant }

pub struct Celestron<P: Port> {
    port: P,
    device: String,
    model: u8,
    version: (u8, u8),
    /// The last tracking mode that was not off (1, 2 or 3): what tracking is switched back on with. None until one was seen.
    mode: Option<u8>,
    tracking: bool,
    /// The rate asked for, sent to the right ascension motor of an equatorial mount.
    rate: Option<TrackingRate>,
    /// The pad holds these axes, with the tracking switched off meanwhile.
    pad: [bool; 2],
    suspended: bool,
    pulses: Vec<Pulse>,
    /// Guide pulses are sent only when asked for (`SKYCTL_CELESTRON_GUIDE=1`): no movement has yet shown that a motor runs them.
    pulses_allowed: bool,
    /// A motor refused the guide pulse command: this mount takes none.
    refuses_pulses: bool,
    aligned: bool,
}

impl Celestron<Box<dyn serialport::SerialPort>> {
    pub fn open(device: &str) -> Result<Self> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let device = &*skyctl_core::serial::resolve(device);
        let port = skyctl_core::serial::open(serialport::new(device, BAUD)
            .data_bits(serialport::DataBits::Eight)
            .flow_control(serialport::FlowControl::None)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .timeout(READ_SLICE))
            .map_err(|e| Error::Mount(format!("opening {device}: {e}")))?;
        let pulses = std::env::var("SKYCTL_CELESTRON_GUIDE").is_ok_and(|v| v == "1");
        Ok(Celestron::new(port, device)?.with_guide_pulses(pulses))
    }
}

/// The hand control's echo (`K` and a byte), which nothing else on a serial port answers this way; then its model. Moves and changes nothing.
fn identify<T: Port + ?Sized>(port: &mut T, timeout: Duration) -> Result<u8> {
    let echo = transact(port, b"KU", 1, timeout).map_err(|e| Error::Mount(format!("{e}: is this a Celestron hand control's port?")))?;
    if echo != b"U" { return Err(Error::Mount("this is not a Celestron hand control".into())); }
    Ok(transact(port, b"m", 1, timeout)?[0])
}

/// Asks a serial port whether a Celestron hand control is behind it. Returns the model. The other drivers' boards ignore bytes that do not start
/// with `:`, so this question goes first; theirs would be commands to a hand control.
pub fn probe(device: &str) -> Option<String> {
    let mut port = skyctl_core::serial::open_simple(device, BAUD, READ_SLICE).ok()?;
    identify(&mut port, PROBE_TIMEOUT).ok().map(model_name)
}

impl<P: Port> Celestron<P> {
    pub fn new(mut port: P, device: &str) -> Result<Self> {
        let model = identify(&mut port, REPLY_TIMEOUT)?;
        let v = transact(&mut port, b"V", 2, REPLY_TIMEOUT)?;
        let version = (v[0], v[1]);
        if version < MIN_VERSION {
            return Err(Error::Mount(format!("the hand control's version {}.{:02} is older than {}.{:02}, which this driver needs", version.0, version.1, MIN_VERSION.0, MIN_VERSION.1)));
        }
        let mut m = Celestron { port, device: device.into(), model, version, mode: None, tracking: false, rate: None, pad: [false; 2], suspended: false, pulses: vec![], pulses_allowed: false, refuses_pulses: false, aligned: false };
        m.read_mode()?;
        m.read_aligned()?;
        Ok(m)
    }

    /// Lets the driver send guide pulses (off by default, see the top of this file).
    pub fn with_guide_pulses(mut self, allowed: bool) -> Self {
        self.pulses_allowed = allowed;
        self
    }

    fn ask(&mut self, cmd: &[u8], len: usize) -> Result<Vec<u8>> {
        transact(&mut self.port, cmd, len, REPLY_TIMEOUT)
    }

    fn send(&mut self, cmd: &[u8]) -> Result<()> {
        self.ask(cmd, 0).map(|_| ())
    }

    /// Reads the tracking mode; a mode seen is kept for switching tracking back on. While the pad holds the tracking off, what is kept is what was.
    fn read_mode(&mut self) -> Result<u8> {
        let raw = self.ask(b"t", 1)?[0];
        let mode = mode_of(raw, self.model, self.version);
        if (1..=3).contains(&mode) { self.mode = Some(mode); }
        if !self.suspended { self.tracking = mode != 0; }
        Ok(mode)
    }

    fn read_aligned(&mut self) -> Result<bool> {
        let b = self.ask(b"J", 1)?[0];
        self.aligned = b != 0 && b != b'0';
        Ok(self.aligned)
    }

    fn alt_az(&self) -> bool {
        match self.mode { Some(m) => m == 1, None => !equatorial_model(self.model) }
    }

    fn require_aligned(&mut self) -> Result<()> {
        if !self.read_aligned()? { return Err(Error::Mount("align the mount on its hand control first".into())); }
        Ok(())
    }

    fn write_mode(&mut self, mode: u8) -> Result<()> {
        let raw = raw_of_mode(mode, self.model, self.version);
        self.send(&[b'T', raw])
    }

    /// On an equatorial mount, puts the rate asked for on the right ascension motor (the hand control's mode leaves its own menu's rate there).
    fn apply_rate(&mut self) -> Result<()> {
        let (Some(rate), Some(mode @ (2 | 3))) = (self.rate, self.mode) else { return Ok(()) };
        let [hi, lo] = guide_rate_value(rate).to_be_bytes();
        self.send(&pass(AZ, &[if mode == 2 { 6 } else { 7 }, hi, lo], 0))
    }

    /// Variable-rate motion of one motor: `arcsec_s` signed, 0 stops it.
    fn move_axis(&mut self, axis: u8, arcsec_s: f64) -> Result<()> {
        let v = (arcsec_s.abs().min(MAX_SLEW_ARCSEC_S) * 4.0).round() as u16; // the motor takes quarter arcseconds a second
        let [hi, lo] = v.to_be_bytes();
        self.send(&pass(axis, &[if arcsec_s < 0.0 { 7 } else { 6 }, hi, lo], 0))
    }

    /// The pad has let go of everything: tracking goes back on as it was.
    fn resume_tracking(&mut self) -> Result<()> {
        if !self.suspended { return Ok(()); }
        let Some(mode) = self.mode else { self.suspended = false; return Ok(()) };
        self.write_mode(mode)?;
        self.suspended = false;
        self.apply_rate()
    }

    /// One timed pulse of the motor: `percent` of sidereal, signed, for `ms` (0 and 0 ends the one running).
    fn motor_pulse(&mut self, axis: u8, percent: i8, ms: u32) -> Result<()> {
        if self.guide_refused() { return Err(no_pulses()); }
        let ticks = (ms.div_ceil(10)).min(255) as u8;
        match self.send(&pass(axis, &[GUIDE_PULSE, percent as u8, ticks], 0)) {
            Ok(()) => {
                self.pulses.retain(|p| p.axis != axis);
                if percent != 0 { self.pulses.push(Pulse { axis, end: Instant::now() + Duration::from_millis(u64::from(ticks) * 10) }); }
                Ok(())
            }
            Err(Error::Unsupported(_)) => {
                self.refuses_pulses = true;
                Err(no_pulses())
            }
            Err(e) => Err(e),
        }
    }

    /// Both axes for `ms` each: a length of 0, or a zero speed, leaves an axis with no pulse of ours alone and ends ours.
    fn guide_axes(&mut self, speeds: [f64; 2], ms: [u32; 2], stop_zero: bool) -> Result<()> {
        let moving = speeds.iter().zip(ms).any(|(v, t)| *v != 0.0 && t > 0);
        if moving && !self.tracking { return Err(Error::Mount("cannot guide when tracking is disabled".into())); }
        for (i, axis) in [AZ, ALT].into_iter().enumerate() {
            if speeds[i] != 0.0 && ms[i] > 0 {
                let percent = (speeds[i] / SIDEREAL_RATE.0 * 100.0).round().clamp(-99.0, 99.0) as i8;
                let percent = if percent == 0 { speeds[i].signum() as i8 } else { percent };
                self.motor_pulse(axis, percent, ms[i])?;
            } else if stop_zero && self.pulses.iter().any(|p| p.axis == axis && p.end > Instant::now()) {
                self.motor_pulse(axis, 0, 10)?;
            }
        }
        Ok(())
    }

    fn stop_axes(&mut self) -> Result<()> {
        let r = self.move_axis(AZ, 0.0);
        let s = self.move_axis(ALT, 0.0);
        self.pad = [false; 2];
        r.and(s)
    }
}

fn no_pulses() -> Error { Error::Unsupported("this mount's motors have not been shown to take guide pulses".into()) }

impl<P: Port> Drop for Celestron<P> {
    fn drop(&mut self) {
        // only a move of ours that is still running is ended
        if self.pad != [false; 2] || self.suspended {
            let _ = self.stop_axes();
            let _ = self.resume_tracking();
        }
    }
}

impl<P: Port> Mount for Celestron<P> {
    fn link(&self) -> Option<LinkInfo> { Some(LinkInfo { kind: "usb", up: true }) }

    fn info(&self) -> String { format!("Celestron {} (hand control {}.{:02}) on {}", model_name(self.model), self.version.0, self.version.1, self.device) }

    /// The tracking mode (`t`), a Go to in progress (`L`) and the alignment (`J`). Reads only.
    fn state(&mut self) -> Result<MountState> {
        self.read_mode()?;
        let goto = self.ask(b"L", 1)?[0] == b'1';
        self.read_aligned()?;
        Ok(MountState { tracking: Some(self.tracking), slewing: Some(goto || self.pad != [false; 2]), at_home: None, park: None, alt_az: Some(self.alt_az()) })
    }

    /// `e`: RA and Dec, only once aligned (before that they mean nothing).
    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        if !self.aligned { return Ok(None); }
        let r = self.ask(b"e", 17)?;
        let (ra, dec) = parse_pair(&r).ok_or_else(|| Error::Mount(format!("e answered {:?}", String::from_utf8_lossy(&r))))?;
        Ok(Some((ra / 15.0, if dec > 180.0 { dec - 360.0 } else { dec })))
    }

    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> {
        let w = self.ask(b"w", 8)?;
        let h = self.ask(b"h", 8)?;
        let time = parse_time(&h);
        Ok(Some(MountSiteTime {
            latitude_deg: Some(from_dms(&w[0..3], w[3] != 0)),
            longitude_east_deg: Some(from_dms(&w[4..7], w[7] != 0)),
            unix_secs: time.map(|t| t.0),
            utc_offset_minutes: time.map(|t| t.1),
        }))
    }

    fn can_set_site_time(&self) -> bool { true }

    fn site_time_locked(&self) -> bool { self.aligned }

    /// `W` and `H`. Not written to an aligned mount: its alignment was made with the time and place it holds, and changing them moves every
    /// position it reports. Then this does nothing (`site_time_locked` says so to whoever asked for it by hand).
    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        if self.read_aligned()? { return Ok(()); }
        let time = time_bytes(st.unix_secs, st.utc_offset_minutes).ok_or_else(|| Error::Invalid("the date cannot be given to the hand control".into()))?;
        let mut w = vec![b'W'];
        w.extend(location_bytes(st.latitude_deg, st.longitude_east_deg));
        self.send(&w)?;
        let mut h = vec![b'H'];
        h.extend(time);
        self.send(&h)
    }

    /// `r`: the hand control turns RA/Dec into its own axes, which needs an alignment.
    fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        self.require_aligned()?;
        self.resume_tracking()?;
        self.send(radec_command('r', ra_hours, dec_deg).as_bytes())
    }

    fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        if !self.can_sync() {
            return Err(Error::Unsupported(format!("sync needs hand control version {}.{:02} or newer", SYNC_VERSION.0, SYNC_VERSION.1)));
        }
        self.require_aligned()?;
        self.send(radec_command('s', ra_hours, dec_deg).as_bytes())
    }

    fn can_sync(&self) -> bool { self.version >= SYNC_VERSION }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        if !enabled {
            self.write_mode(0)?;
            self.suspended = false;
            self.tracking = false;
            return Ok(());
        }
        let Some(mode) = self.mode else {
            return Err(Error::Mount("the hand control has not said which tracking mode it uses: switch tracking on once on the hand control".into()));
        };
        self.write_mode(mode)?;
        self.suspended = false;
        self.tracking = true;
        self.apply_rate()
    }

    /// An equatorial mount: the right ascension motor's own rate. Alt-az: the hand control computes both motors from the rate in its menu, and
    /// there is no command for it, so nothing is sent (`tracking_rate_on_hand_control`).
    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()> {
        if self.alt_az() { return Ok(()); }
        self.rate = Some(rate);
        if self.tracking && !self.suspended { self.apply_rate()?; }
        Ok(())
    }

    fn tracking_rate_on_hand_control(&self) -> bool { self.alt_az() }

    fn guide(&mut self, axis1: RadPerSec, axis2: RadPerSec) -> Result<()> {
        // bounded by the motor itself: a pulse of the longest length, sent again by whoever wants to go on
        self.guide_axes([axis1.0, axis2.0], [MAX_PULSE_MS; 2], true)
    }

    fn guide_for(&mut self, axis1: RadPerSec, axis2: RadPerSec, duration: Duration) -> Result<()> {
        let ms = duration.as_millis().min(u128::from(MAX_PULSE_MS)) as u32;
        self.guide_axes([axis1.0, axis2.0], [ms.max(10); 2], true)
    }

    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()> {
        let (a, b) = (axis1_ms.unsigned_abs(), axis2_ms.unsigned_abs());
        if a > MAX_PULSE_MS || b > MAX_PULSE_MS { return Err(Error::Invalid(format!("a guide pulse lasts {MAX_PULSE_MS} ms at most on a Celestron motor"))); }
        let (s1, s2) = skyctl_core::pulse_speeds(axis1_ms, axis2_ms, rate);
        self.guide_axes([s1.0, s2.0], [a, b], false)
    }

    /// Tracking only unless the pulses were turned on, and then until a motor refuses one.
    fn guide_refused(&self) -> bool { !self.pulses_allowed || self.refuses_pulses }

    // `pulse_watch` stays the default: the motor times the pulse itself, and its "guide pulse active" answered 1 with nothing pulsing.

    /// The pad. The hand control's tracking fights a slew, so it is switched off for the move and put back when the last axis stops.
    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        let i = match axis { Axis::Primary => 0, Axis::Secondary => 1 };
        let arcsec = match speed {
            SlewSpeed::Max(positive) => if positive { MAX_SLEW_ARCSEC_S } else { -MAX_SLEW_ARCSEC_S },
            SlewSpeed::Specific(s) => s.0 * ARCSEC_PER_RAD,
        };
        if arcsec != 0.0 {
            if !self.suspended {
                let mode = self.read_mode()?;
                if mode != 0 {
                    self.write_mode(0)?;
                    self.suspended = true;
                }
            }
            self.pad[i] = true; // before the send: a command that was not answered may still have moved the mount
            return self.move_axis([AZ, ALT][i], arcsec);
        }
        self.move_axis([AZ, ALT][i], 0.0)?;
        self.pad[i] = false;
        if self.pad == [false; 2] { self.resume_tracking()?; }
        Ok(())
    }

    fn slew_speeds(&self) -> Vec<f64> { SLEW_SPEEDS.to_vec() }

    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool { speed.0.abs() * ARCSEC_PER_RAD <= MAX_SLEW_ARCSEC_S }

    /// Cancels a Go to (`M`) and stops both motors, then puts tracking back as it was: a stop does not change tracking.
    fn stop(&mut self) -> Result<()> {
        if !self.suspended {
            let mode = self.read_mode()?;
            // the zero rate below also stops the motor that was tracking
            self.suspended = mode != 0;
        }
        let cancel = self.send(b"M");
        let motors = self.stop_axes();
        let pulses: Vec<u8> = self.pulses.iter().map(|p| p.axis).collect();
        for axis in pulses { let _ = self.motor_pulse(axis, 0, 10); }
        let resumed = self.resume_tracking();
        cancel.and(motors).and(resumed)
    }
}

#[cfg(test)]
#[path = "celestron_tests.rs"]
mod tests;
