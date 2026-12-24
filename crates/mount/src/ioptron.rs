//! iOptron mounts over the RS-232 command language 2014 version 3 (CEM70 series, CEM120, CEM40, GEM45, CEM26, GEM28, and the
//! HAE69 family that AsiAir drives as a CEM70). USB mounts show up as a serial port; the settings are 115200 8N1.
//!
//! Source: "iOptron Mount RS-232 Command Language, version 3.10" (2021-01-04), written from that document and tested against a mock port.
//! **Checked on a real HAE69C (model code 0066)** over a Prolific USB-serial adapter: slews, Send home, Search home, tracking on and off at
//! the sidereal, lunar and solar rates, `:GLS#`/`:GUT#` read-back and the site and time send. Not yet tried on a real mount: Go to, guide
//! pulses and a meridian pass (see docs/project/hardware-checklist.md). Replies take 300 to 600 ms.
//!
//! What the protocol looks like: ASCII, every command `:...#`; a set command answers a single `1` (or `0` when it refuses) with no
//! terminator; a get command answers its data and a closing `#`; `:MountInfo#` answers four digits; the motion commands `:m?#`, `:Z?nnnnn#`
//! and `:M?nnnnn#` have no answer.

use skyctl_core::{Axis, Error, LinkInfo, Mount, MountSiteTime, MountState, ParkState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
use std::io::{Read, Write};
use std::time::Duration;

/// Arc-seconds in 0.01 arc-second units: the protocol's coordinate unit (360 degrees = 129,600,000).
const CENTI_ARCSEC_PER_DEG: f64 = 360_000.0;
const FULL_CIRCLE: f64 = 129_600_000.0;
/// Unix time of J2000.0 (2000-01-01 12:00 UTC) in milliseconds: `:SUT` counts milliseconds since then.
const J2000_UNIX_MS: i64 = 946_728_000_000;
/// The longest a guide pulse is asked for; the engine re-issues, so this is only a safety bound (the protocol allows 99,999 ms).
const GUIDE_PULSE_MS: u32 = 2_500;
/// How long to wait for a reply. The HAE69C takes 300 ms or more to answer tracking and stop commands (`:ST1#`, `:qR#`), so 400 ms was too short.
const REPLY_TIMEOUT: Duration = Duration::from_millis(2_000);

#[derive(Debug, Clone, Copy)]
enum Reply {
    /// Motion commands: no answer.
    None,
    /// A set command: one character, `1` accepted.
    One,
    /// Read until `#` (not included).
    Hash,
    /// A fixed number of bytes (`:MountInfo#` answers four digits).
    Fixed(usize),
}

/// Moving rates for `:SRn#`, as multiples of sidereal.
const MOVE_RATES: [(u8, f64); 8] = [(1, 1.0), (2, 2.0), (3, 8.0), (4, 16.0), (5, 64.0), (6, 128.0), (7, 256.0), (8, 512.0)];

/// The rate number for a speed: the table above, or 9 ("maximum speed") for the model's top speed, which differs between models.
fn move_rate(speed: &SlewSpeed, max_mult: Option<f64>) -> Option<u8> {
    match speed {
        SlewSpeed::Max(_) => Some(9),
        SlewSpeed::Specific(s) => {
            let m = (s.0 / SIDEREAL_RATE.0).abs();
            if max_mult.is_some_and(|x| (m / x - 1.0).abs() <= 0.01) {
                return Some(9);
            }
            MOVE_RATES.iter().find(|(_, mult)| (m / mult - 1.0).abs() <= 0.01).map(|(n, _)| *n)
        }
    }
}

/// The maximum slewing speed of a model, in multiples of sidereal (from the protocol document's "additional information"); `None` when the
/// model code is not one the document lists, so the top speed is not offered rather than guessed.
fn max_speed(code: &str) -> Option<f64> {
    match code {
        "0070" | "0071" => Some(900.0),
        // the HAE69 family is not in the document either; its vendor figure is 4.5 degrees/s, about 1077 times sidereal
        "0066" => Some(1077.0),
        "0120" | "0121" | "0122" => Some(960.0),
        "0040" | "0041" | "0043" | "0044" => Some(1066.0),
        "0026" | "0027" | "0028" | "0029" => Some(1440.0),
        _ => None,
    }
}

fn model_name(code: &str) -> String {
    match code {
        "0026" => "CEM26", "0027" => "CEM26-EC", "0028" => "GEM28", "0029" => "GEM28-EC", "0040" => "CEM40", "0041" => "CEM40-EC", "0043" => "GEM45", "0044" => "GEM45-EC",
        // 0066 is not in the protocol document: a HAE69C answered it (seen on a real mount, 2026-11-27)
        "0066" => "HAE69C", "0070" => "CEM70", "0071" => "CEM70-EC", "0120" => "CEM120", "0121" => "CEM120-EC", "0122" => "CEM120-EC2",
        other => return format!("model {other}"),
    }
    .into()
}

/// A serial-like port. `discard_input` throws away bytes that arrived without being asked for: a mount that answers a command after we
/// gave up on it (the HAE69C answers `:ST1#` in about 300 ms or more) would otherwise have that late `1` read as the answer to the next command.
pub trait Port: Read + Write + Send {
    fn discard_input(&mut self) {}
}

impl Port for Box<dyn serialport::SerialPort> {
    fn discard_input(&mut self) {
        let _ = self.clear(serialport::ClearBuffer::Input);
    }
}

pub struct Ioptron<P: Port> {
    port: P,
    model: String,
    device: String,
    tracking: bool,
    /// Guiding rates last set (RA, Dec, in hundredths of sidereal), so they are only sent when they change.
    guide_rates: Option<(u8, u8)>,
    /// The model's top slewing speed (multiples of sidereal), when the model is one the protocol document lists.
    max_mult: Option<f64>,
}

impl Ioptron<Box<dyn serialport::SerialPort>> {
    pub fn open(device: &str) -> Result<Self> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let device = &*skyctl_core::serial::resolve(device);
        let port = skyctl_core::serial::open(serialport::new(device, 115_200)
            .data_bits(serialport::DataBits::Eight)
            .flow_control(serialport::FlowControl::None)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .timeout(REPLY_TIMEOUT))
            .map_err(|e| Error::Mount(format!("opening {device}: {e}")))?;
        Ioptron::new(port, device)
    }
}

/// Asks a serial port whether an iOptron mount is behind it (read-only: `:MountInfo#` at 115200 baud). Returns the model name.
pub fn probe(device: &str) -> Option<String> {
    let mut port = skyctl_core::serial::open_simple(device, 115_200, Duration::from_millis(400)).ok()?;
    let r = send(&mut port, ":MountInfo#", Reply::Fixed(4)).ok()?;
    let code = String::from_utf8_lossy(&r).to_string();
    (code.len() == 4 && code.bytes().all(|b| b.is_ascii_digit())).then(|| model_name(&code))
}

impl<P: Port> Ioptron<P> {
    /// Sends `:MountInfo#` first, as the protocol document says every program must, and fails if nothing answers (wrong port or baud rate).
    pub fn new(mut port: P, device: &str) -> Result<Self> {
        let info = send(&mut port, ":MountInfo#", Reply::Fixed(4)).map_err(|e| Error::Mount(format!("{e}: is this the iOptron mount's serial port (115200 baud)?")))?;
        let code = String::from_utf8_lossy(&info).to_string();
        if code.len() != 4 || !code.bytes().all(|b| b.is_ascii_digit()) {
            return Err(Error::Mount(format!("an iOptron mount answers :MountInfo# with four digits, this answered {code:?}")));
        }
        let mut m = Ioptron { port, model: model_name(&code), device: device.into(), tracking: false, guide_rates: None, max_mult: max_speed(&code) };
        // do not force a state: ask what the mount is doing now
        if let Ok(s) = m.state() {
            m.tracking = s.tracking.unwrap_or(false);
        }
        Ok(m)
    }

    fn set(&mut self, c: &str) -> Result<()> {
        send(&mut self.port, c, Reply::One).map(|_| ())
    }

    fn cmd(&mut self, c: &str) -> Result<()> {
        send(&mut self.port, c, Reply::None).map(|_| ())
    }

    /// The 22 digits of `:GLS#` after the sign: longitude, latitude + 90, gps, system status, tracking rate, move speed, time source, hemisphere.
    fn gls(&mut self) -> Result<Vec<u8>> {
        Ok(self.gls_raw()?.1)
    }

    /// The sign (of the longitude) and the 22 digits of `:GLS#`.
    fn gls_raw(&mut self) -> Result<(u8, Vec<u8>)> {
        let r = send(&mut self.port, ":GLS#", Reply::Hash)?;
        let digits: Vec<u8> = r.iter().skip(1).copied().collect();
        if r.len() != 23 || !digits.iter().all(u8::is_ascii_digit) || !matches!(r[0], b'+' | b'-') {
            return Err(Error::Mount(format!(":GLS# answered {:?}, expected a sign and 22 digits", String::from_utf8_lossy(&r))));
        }
        Ok((r[0], digits))
    }

    fn status_digit(&mut self) -> Result<u8> {
        Ok(self.gls()?[17] - b'0')
    }

    /// One timed guide pulse per axis, `ms` long (see `Mount::guide_for`); a zero speed ends a pulse on that axis.
    fn guide_ms(&mut self, a1: RadPerSec, a2: RadPerSec, ms: u32) -> Result<()> {
        self.guide_ms2(a1, a2, ms, ms)
    }

    /// As `guide_ms`, with a length for each axis.
    fn guide_ms2(&mut self, a1: RadPerSec, a2: RadPerSec, ms1: u32, ms2: u32) -> Result<()> {
        let moving = !(a1.is_zero() && a2.is_zero());
        if moving && !self.tracking {
            return Err(Error::Mount("cannot guide when tracking is disabled".into()));
        }
        if moving {
            let ra = ((a1.0.abs() / SIDEREAL_RATE.0).clamp(0.01, 0.90) * 100.0).round() as u8;
            let dec = ((a2.0.abs() / SIDEREAL_RATE.0).clamp(0.10, 0.99) * 100.0).round() as u8;
            let (ra, dec) = (if a1.is_zero() { self.guide_rates.map_or(50, |g| g.0) } else { ra }, if a2.is_zero() { self.guide_rates.map_or(50, |g| g.1) } else { dec });
            if self.guide_rates != Some((ra, dec)) {
                self.set(&format!(":RG{ra:02}{dec:02}#"))?;
                self.guide_rates = Some((ra, dec));
            }
        }
        for (v, plus, minus, ms) in [(a1.0, "ZS", "ZQ", ms1), (a2.0, "ZE", "ZC", ms2)] {
            if v > 0.0 {
                self.cmd(&format!(":{plus}{ms:05}#"))?;
            } else if v < 0.0 {
                self.cmd(&format!(":{minus}{ms:05}#"))?;
            } else {
                self.cmd(&format!(":{plus}00000#"))?;
                self.cmd(&format!(":{minus}00000#"))?;
            }
        }
        Ok(())
    }
}

impl<P: Port> Drop for Ioptron<P> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl<P: Port> Mount for Ioptron<P> {
    fn link(&self) -> Option<LinkInfo> {
        Some(LinkInfo { kind: "usb", up: true })
    }

    fn info(&self) -> String { format!("iOptron {} on {}", self.model, self.device) }

    fn slew_speeds(&self) -> Vec<f64> {
        MOVE_RATES.iter().map(|(_, m)| *m).chain(self.max_mult).collect()
    }

    /// `:MSH#`: "automatically search the mechanical zero position / home position by detecting homing sensors; the current zero position is
    /// overwritten if it succeeds" (CEM120, CEM70, GEM45 and CEM40 series only). Different from `:MH#`, which goes to the zero the mount has.
    /// Offered for every model but the CEM26 and GEM28 series, which the document does not list; a model the document does not know (the HAE69
    /// advertises a "built-in zero position search") is allowed, and the command is only ever sent when the user asks for it.
    fn can_search_home(&self) -> bool { self.max_mult != Some(1440.0) }

    fn search_home(&mut self) -> Result<()> {
        if !self.can_search_home() {
            return Err(Error::Unsupported("this iOptron model has no home sensors to search with (CEM120, CEM70, GEM45 and CEM40 series only)".into()));
        }
        self.set(":MSH#")?;
        self.tracking = false;
        Ok(())
    }

    /// System status (the 18th digit of `:GLS#`): 0 stopped away from zero, 1 tracking, 2 slewing, 3 guiding, 4 meridian flip,
    /// 5 tracking with periodic error correction, 6 parked, 7 stopped at zero (home).
    fn state(&mut self) -> Result<MountState> {
        let s = self.status_digit()?;
        self.tracking = matches!(s, 1 | 3 | 5);
        Ok(MountState {
            tracking: Some(self.tracking),
            slewing: Some(matches!(s, 2 | 4)),
            at_home: Some(s == 7),
            park: Some(if s == 6 { ParkState::Parked } else { ParkState::Unparked }),
            alt_az: None,
        })
    }

    /// `:GEP#`: sign, 8 digits of declination, 9 of right ascension (both in 0.01 arc-seconds), side of pier, pointing state.
    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        let r = send(&mut self.port, ":GEP#", Reply::Hash)?;
        Ok(parse_gep(&String::from_utf8_lossy(&r)))
    }

    /// `:GLS#` (longitude, latitude + 90) and `:GUT#` (offset, daylight flag, milliseconds since J2000.0). Read-only.
    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> {
        let (sign, digits) = self.gls_raw()?;
        let (longitude_east_deg, latitude_deg) = parse_gls_site(sign, &digits);
        let ut = send(&mut self.port, ":GUT#", Reply::Hash)?;
        let (utc_offset_minutes, unix_secs) = parse_gut(&String::from_utf8_lossy(&ut)).ok_or_else(|| Error::Mount(format!(":GUT# answered {:?}, expected sMMM, a digit and 13 digits", String::from_utf8_lossy(&ut))))?;
        Ok(Some(MountSiteTime { latitude_deg: Some(latitude_deg), longitude_east_deg: Some(longitude_east_deg), unix_secs: Some(unix_secs), utc_offset_minutes: Some(utc_offset_minutes) }))
    }

    fn can_set_site_time(&self) -> bool { true }

    /// `:SGsMMM#` time zone (minutes east of UTC), `:SDS0#` no daylight saving (the offset already includes it), `:SUT<ms since J2000>#`,
    /// `:SLOsTTTTTTTT#` longitude (east positive), `:SLAsTTTTTTTT#` latitude, `:SHE0/1#` hemisphere.
    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        self.set(&format!(":SG{}{:03}#", if st.utc_offset_minutes < 0 { '-' } else { '+' }, st.utc_offset_minutes.abs()))?;
        self.set(":SDS0#")?;
        let ms = st.unix_secs * 1000 - J2000_UNIX_MS;
        self.set(&format!(":SUT{ms:013}#"))?;
        self.set(&format!(":SLO{}#", signed8(st.longitude_east_deg)))?;
        self.set(&format!(":SLA{}#", signed8(st.latitude_deg)))?;
        self.set(if st.latitude_deg >= 0.0 { ":SHE1#" } else { ":SHE0#" })
    }

    /// `:SRA<9 digits>#`, `:Sd<sign 8 digits>#` (case matters in this protocol), then `:MS1#` (the normal position; `:MS2#`, counterweight up, if the first is out of reach).
    /// The mount tracks by itself when the slew ends.
    fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let ra = ((ra_hours.rem_euclid(24.0) / 24.0) * FULL_CIRCLE).round() as u64 % FULL_CIRCLE as u64;
        self.set(&format!(":SRA{ra:09}#"))?;
        self.set(&format!(":Sd{}#", signed8(dec_deg.clamp(-90.0, 90.0))))?;
        if send(&mut self.port, ":MS1#", Reply::One).is_err() {
            send(&mut self.port, ":MS2#", Reply::One).map_err(|_| Error::Mount("the mount refused the GoTo: the target is below its altitude limit or outside its mechanical limits".into()))?;
        }
        self.tracking = true;
        Ok(())
    }

    /// `:SRA<9 digits>#`, `:Sd<sign 8 digits>#`, then `:CM#` (calibrate mount: "the most recently defined right ascension and declination become the commanded
    /// right ascension and declination"). The document says it is ignored while slewing, assumes the mount is on the proper side of the pier for the object, and
    /// should not be used after the mount has tracked across the meridian: the engine checks those before it is called.
    fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let ra = ((ra_hours.rem_euclid(24.0) / 24.0) * FULL_CIRCLE).round() as u64 % FULL_CIRCLE as u64;
        self.set(&format!(":SRA{ra:09}#"))?;
        self.set(&format!(":Sd{}#", signed8(dec_deg.clamp(-90.0, 90.0))))?;
        self.set(":CM#")
    }

    fn can_sync(&self) -> bool { true }

    fn go_home(&mut self) -> Result<()> {
        self.set(":MH#")?;
        self.tracking = false;
        Ok(())
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        if let Err(e) = self.set(if enabled { ":ST1#" } else { ":ST0#" }) {
            return Err(match (&e, enabled) {
                (Error::Mount(m), true) if m.contains("got \"0\"") => Error::Mount(format!("the mount would not start tracking: {}", self.why_not_tracking().unwrap_or_else(|| "it gave no reason".into()))),
                _ => e,
            });
        }
        self.tracking = enabled;
        Ok(())
    }

    /// The 19th digit of `:GLS#` (the 22 digits after the sign, index 18): 0 sidereal, 1 lunar, 2 solar; 3 (King) and 4 (custom) are not ours.
    fn tracking_rate(&mut self) -> Result<Option<TrackingRate>> {
        Ok(match self.gls()?.get(18) {
            Some(b'0') => Some(TrackingRate::Sidereal),
            Some(b'1') => Some(TrackingRate::Lunar),
            Some(b'2') => Some(TrackingRate::Solar),
            _ => None,
        })
    }

    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()> {
        self.set(match rate {
            TrackingRate::Sidereal => ":RT0#",
            TrackingRate::Lunar => ":RT1#",
            TrackingRate::Solar => ":RT2#",
        })
    }

    /// Guiding by timed pulses: `:ZS`/`:ZQ` RA+/RA-, `:ZE`/`:ZC` Dec+/Dec-, each for up to 99,999 ms at the guiding rate (`:RGrrdd#`,
    /// RA 0.01 to 0.90, Dec 0.10 to 0.99 of sidereal). A pulse of 0 ms ends a pulse. Which way is which on the sky is learned by the calibration.
    fn guide(&mut self, a1: RadPerSec, a2: RadPerSec) -> Result<()> {
        self.guide_ms(a1, a2, GUIDE_PULSE_MS)
    }

    /// The pulse carries its real length: on the HAE69C a long pulse cut short by `:ZS00000#` moved the scene about 4 times too far
    /// (the mount did not stop when told), so the mount is asked for exactly as long as wanted and ends it itself.
    /// This is the same family of observations as the stops that need confirming (`stop`): a stop is not reliable while the mount
    /// moves. Pulses are NOT confirmed or retried by the stop watch: their end is the timed pulse itself, and a stop sent into a
    /// pulse would change the length the guider and the calibration counted on.
    fn guide_for(&mut self, a1: RadPerSec, a2: RadPerSec, duration: std::time::Duration) -> Result<()> {
        self.guide_ms(a1, a2, (duration.as_millis() as u32).clamp(10, 99_999))
    }

    /// The same timed pulse as `guide_for` (each axis its own length, `:ZS`/`:ZQ` and `:ZE`/`:ZC` with five digits). The mount takes up to 99,999 ms:
    /// longer is refused, never shortened; below 10 ms it is raised to 10 (the command's resolution on this mount is not measured). An axis with
    /// 0 ms gets the zero-length command as `guide_for` gives it (the existing behaviour, kept: it is what the HAE69C is known with).
    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()> {
        if axis1_ms.unsigned_abs() > 99_999 || axis2_ms.unsigned_abs() > 99_999 {
            return Err(Error::Mount("a guide pulse longer than 99,999 ms cannot be given to the iOptron in one command".into()));
        }
        let (a1, a2) = skyctl_core::pulse_speeds(axis1_ms, axis2_ms, rate);
        self.guide_ms2(a1, a2, axis1_ms.unsigned_abs().max(10), axis2_ms.unsigned_abs().max(10))
    }

    /// `:SRn#` picks the moving rate, `:mw#`/`:me#` move RA+/RA-, `:mn#`/`:ms#` Dec+/Dec- (north is positive, as on the other drivers and the pad's up arrow); `:qR#` and `:qD#` stop one axis.
    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        if speed.is_zero() {
            return self.set(if axis == Axis::Primary { ":qR#" } else { ":qD#" });
        }
        let n = move_rate(&speed, self.max_mult).ok_or_else(|| Error::Unsupported("slewing speed".into()))?;
        self.set(&format!(":SR{n}#"))?;
        self.cmd(match (axis, speed.positive()) {
            (Axis::Primary, true) => ":mw#",
            (Axis::Primary, false) => ":me#",
            (Axis::Secondary, true) => ":mn#",
            (Axis::Secondary, false) => ":ms#",
        })
    }

    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool {
        move_rate(&SlewSpeed::Specific(speed), self.max_mult).is_some()
    }

    /// `:Q#` stops every slew; tracking is not touched.
    ///
    /// OBSERVED on the HAE69C (Pi logs 2026-12-07, docs/reference/ioptron-hae69c-stop-behaviour.md): `:Q#` answers in about 65 ms,
    /// `:qR#`/`:qD#` in about 310 ms every time; and the mount does not always obey a stop sent while it moves (see `guide_for`). The owner
    /// reports slews that do not stop under ASIAIR. HYPOTHESIS, unproven: the firmware drops a command that arrives while it is busy
    /// with another. This function therefore cannot know that the stop took: the engine reads the slewing flag afterwards and calls
    /// `stop_again` (crates/server/src/stopwatch.rs). Do not make `stop` retry by itself: a blind resend is the thing that may be dropped.
    fn stop(&mut self) -> Result<()> {
        // all three are sent, whatever the first one answered: a firmware that is busy and drops `:Q#` must not keep `:qR#` and `:qD#` from
        // being tried, and the first error is the one returned
        let (q, r, d) = (self.set(":Q#"), self.set(":qR#"), self.set(":qD#"));
        q.and(r).and(d)
    }

    /// One more `:Q#` (reply returned for the event log), sent by the engine at least 700 ms after the last command, only inside the
    /// short window after a stop of ours and only while the mount still reports slewing. `:Q#` is enough: it stops both axes.
    fn stop_again(&mut self) -> Result<String> {
        let r = send(&mut self.port, ":Q#", Reply::One)?;
        Ok(String::from_utf8_lossy(&r).to_string())
    }

    fn query(&mut self, what: &str) -> Result<String> {
        // read-only getters only
        const ALLOWED: [&str; 12] = ["GLS", "GUT", "GEP", "GAC", "GTR", "GPC", "GSR", "GAL", "AG", "GMT", "FW1", "FW2"];
        if what == "MountInfo" {
            return Ok(String::from_utf8_lossy(&send(&mut self.port, ":MountInfo#", Reply::Fixed(4))?).to_string());
        }
        if !ALLOWED.contains(&what) {
            return Err(Error::Unsupported(format!("query {what}: allowed are MountInfo, {}", ALLOWED.join(", "))));
        }
        let r = if what.starts_with("FW") { send(&mut self.port, &format!(":{what}#"), Reply::Hash) } else { send(&mut self.port, &format!(":{what}#"), Reply::Hash) }?;
        Ok(String::from_utf8_lossy(&r).to_string())
    }

    fn why_not_tracking(&mut self) -> Option<String> {
        let s = self.status_digit().ok()?;
        let alt_limit = send(&mut self.port, ":GAL#", Reply::Hash).ok().map(|r| String::from_utf8_lossy(&r).to_string());
        Some(match s {
            1 | 3 | 5 => "it is tracking".into(),
            2 | 4 => "it is slewing or flipping".into(),
            6 => "it is parked (unpark it from its hand controller or its own app)".into(),
            7 => "it is stopped at its zero (home) position".into(),
            _ => format!("it is stopped; a mount stops tracking when it passes its altitude limit (now {}) or meridian limit", alt_limit.as_deref().unwrap_or("unknown")),
        })
    }
}

/// `s` and 8 digits in 0.01 arc-seconds: `+00000000` form.
fn signed8(deg: f64) -> String {
    let v = (deg.abs() * CENTI_ARCSEC_PER_DEG).round() as i64;
    format!("{}{v:08}", if deg < 0.0 { '-' } else { '+' })
}

/// Longitude (east positive) and latitude in degrees from the `:GLS#` digits: 8 digits of longitude (the reply's sign applies to it) and
/// 8 digits of latitude plus 90 degrees, both in 0.01 arc-seconds.
fn parse_gls_site(sign: u8, digits: &[u8]) -> (f64, f64) {
    let num = |r: std::ops::Range<usize>| std::str::from_utf8(&digits[r]).ok().and_then(|t| t.parse::<f64>().ok()).unwrap_or(0.0);
    let lon = num(0..8) / CENTI_ARCSEC_PER_DEG * if sign == b'-' { -1.0 } else { 1.0 };
    (lon, num(8..16) / CENTI_ARCSEC_PER_DEG - 90.0)
}

/// `:GUT#` reply without the `#`: sign and 3 digits of minutes from UTC (no daylight saving in it), a daylight-saving flag digit, and 13 digits
/// of milliseconds since J2000.0. Returns (offset minutes, Unix seconds).
fn parse_gut(reply: &str) -> Option<(i32, i64)> {
    let r = reply.trim();
    if r.len() != 18 || !r.is_char_boundary(5) {
        return None;
    }
    let sign = match r.as_bytes()[0] { b'-' => -1, b'+' => 1, _ => return None };
    let minutes: i32 = r.get(1..4)?.parse().ok()?;
    r.get(4..5)?.parse::<u8>().ok()?; // the daylight-saving flag: the mount's own setting, not needed to read the UTC time
    let ms: i64 = r.get(5..18)?.parse().ok()?;
    Some((sign * minutes, (ms + J2000_UNIX_MS).div_euclid(1000)))
}

/// `:GEP#` reply: sign, 8 digits declination, 9 digits right ascension, 2 digits (pier side, pointing state).
fn parse_gep(reply: &str) -> Option<(f64, f64)> {
    let r = reply.trim();
    if r.len() < 18 {
        return None;
    }
    let sign = match r.as_bytes()[0] { b'-' => -1.0, b'+' => 1.0, _ => return None };
    let dec: f64 = r.get(1..9)?.parse().ok()?;
    let ra: f64 = r.get(9..18)?.parse().ok()?;
    Some((ra / FULL_CIRCLE * 24.0, sign * dec / CENTI_ARCSEC_PER_DEG))
}

fn send<T: Port>(dev: &mut T, cmd: &str, reply: Reply) -> Result<Vec<u8>> {
    let started = std::time::Instant::now();
    let r = send_raw(dev, cmd, reply);
    match &r {
        Ok(b) => crate::trace::record(cmd, Ok(&String::from_utf8_lossy(b)), started),
        Err(e) => crate::trace::record(cmd, Err(&e.to_string()), started),
    }
    r
}

fn send_raw<T: Port>(dev: &mut T, cmd: &str, reply: Reply) -> Result<Vec<u8>> {
    dev.discard_input();
    dev.write_all(cmd.as_bytes()).map_err(|e| Error::Mount(format!("write {cmd}: {e}")))?;
    let want = match reply {
        Reply::None => return Ok(vec![]),
        Reply::One => Some(1),
        Reply::Fixed(n) => Some(n),
        Reply::Hash => None,
    };
    let mut buf = Vec::new();
    loop {
        let mut b = [0u8; 1];
        dev.read_exact(&mut b).map_err(|e| Error::Mount(format!("cmd {cmd}: no reply ({e})")))?;
        if matches!(reply, Reply::Hash) && b[0] == b'#' {
            break;
        }
        buf.push(b[0]);
        if buf.len() > 256 {
            return Err(Error::Mount("reply too long".into()));
        }
        if Some(buf.len()) == want {
            break;
        }
    }
    if matches!(reply, Reply::One) && buf != b"1" {
        return Err(Error::Mount(format!("cmd {cmd}: expected \"1\", got {:?}", String::from_utf8_lossy(&buf))));
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Mock { written: String, replies: VecDeque<u8>, stale: VecDeque<u8> }
    impl Port for Mock {
        fn discard_input(&mut self) { self.stale.clear(); }
    }
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.stale.pop_front().or_else(|| self.replies.pop_front()) {
                Some(b) => { buf[0] = b; Ok(1) }
                None => Err(std::io::ErrorKind::TimedOut.into()),
            }
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> { self.written.push_str(&String::from_utf8_lossy(b)); Ok(b.len()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    /// A `:GLS#` reply with the given system status digit.
    fn gls(status: u8) -> String {
        // longitude -96.5 deg, latitude 29.4 + 90, gps 2, status, rate 2 (solar), speed 6, time source 1, northern hemisphere
        format!("-34740000{:08}2{status}2611#", ((29.4 + 90.0) * 360_000.0) as u64)
    }

    fn mount(extra: &str) -> Ioptron<Mock> {
        Ioptron::new(Mock { stale: VecDeque::new(), written: String::new(), replies: format!("0070{}{extra}", gls(0)).bytes().collect() }, "mock").unwrap()
    }

    #[test]
    fn identifies_the_model_first_and_reads_the_state_without_changing_it() {
        let m = mount("");
        assert_eq!(m.info(), "iOptron CEM70 on mock");
        assert_eq!(m.port.written, ":MountInfo#:GLS#");
        assert!(!m.tracking);
    }

    #[test]
    fn a_port_that_does_not_answer_is_reported_with_the_likely_cause() {
        let e = Ioptron::new(Mock { stale: VecDeque::new(), written: String::new(), replies: VecDeque::new() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("115200"), "{e}");
        let e = Ioptron::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "AM5#".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("four digits"), "{e}");
    }

    #[test]
    fn state_follows_the_system_status_digit() {
        for (digit, tracking, slewing, home, park) in [(1, true, false, false, ParkState::Unparked), (2, false, true, false, ParkState::Unparked), (6, false, false, false, ParkState::Parked), (7, false, false, true, ParkState::Unparked), (3, true, false, false, ParkState::Unparked)] {
            let mut m = mount(&gls(digit));
            let s = m.state().unwrap();
            assert_eq!((s.tracking, s.slewing, s.at_home, s.park), (Some(tracking), Some(slewing), Some(home), Some(park)), "status {digit}");
        }
    }

    #[test]
    fn the_tracking_rate_is_the_nineteenth_digit_of_gls() {
        for (digit, want) in [('0', Some(TrackingRate::Sidereal)), ('1', Some(TrackingRate::Lunar)), ('2', Some(TrackingRate::Solar)), ('3', None)] {
            let mut r = gls(1).into_bytes();
            r[1 + 18] = digit as u8; // after the sign
            let mut m = mount(&String::from_utf8(r).unwrap());
            assert_eq!(m.tracking_rate().unwrap(), want, "digit {digit}");
        }
    }

    #[test]
    fn pointing_is_parsed_from_gep() {
        // dec +20 deg = 7,200,000; RA 6 h = 32,400,000 (a quarter of 129,600,000)
        let (ra, dec) = parse_gep("+07200000032400000" .to_string().as_str()).unwrap();
        assert!((ra - 6.0).abs() < 1e-9 && (dec - 20.0).abs() < 1e-9, "{ra} {dec}");
        let (_, dec) = parse_gep("-00360000000000000010").unwrap();
        assert!((dec + 1.0).abs() < 1e-9);
        assert!(parse_gep("x").is_none());
    }

    #[test]
    fn site_and_time_use_the_protocols_units() {
        let mut m = mount("111111");
        m.port.written.clear();
        // 2026-11-26 22:00:00 UTC, site 29.5 N 96 W, UTC-6
        m.set_site_time(&SiteTime { latitude_deg: 29.5, longitude_east_deg: -96.0, unix_secs: 1_795_816_800, utc_offset_minutes: -360 }).unwrap();
        let w = &m.port.written;
        assert!(w.contains(":SG-360#") && w.contains(":SDS0#") && w.contains(":SLO-34560000#") && w.contains(":SLA+10620000#") && w.contains(":SHE1#"), "{w}");
        let ms = 1_795_816_800i64 * 1000 - 946_728_000_000;
        assert!(w.contains(&format!(":SUT{ms:013}#")), "{w}");
    }

    #[test]
    fn site_and_time_are_read_without_writing_anything_but_the_two_getters() {
        // a synthetic :GLS# in the HAE69C's layout, then a :GUT# for UTC-6, no daylight saving,
        // 2026-11-26 22:00:00 UTC
        let ms = 1_795_816_800i64 * 1000 - 946_728_000_000;
        let mut m = mount(&format!("-3474000042984000070501#-3600{ms:013}#"));
        m.port.written.clear();
        let r = m.read_site_time().unwrap().expect("this driver reads");
        assert_eq!(m.port.written, ":GLS#:GUT#");
        assert!((r.longitude_east_deg.unwrap() + 96.5).abs() < 1e-3, "{r:?}");
        assert!((r.latitude_deg.unwrap() - 29.4).abs() < 1e-3, "{r:?}");
        assert_eq!((r.utc_offset_minutes, r.unix_secs), (Some(-360), Some(1_795_816_800)));
        // the mount's western longitude is negative, an eastern one positive
        assert!(parse_gls_site(b'+', b"3474000042984000070501").0 > 0.0);
    }

    #[test]
    fn the_real_hae69c_replies_decode_to_its_site_and_an_unset_clock() {
        // the :GUT# reply is a real HAE69C answer: the site digits here are a synthetic site (29.4 N, 96.5 W) in the real layout, the clock was never
        // set (2017-01-01 13:59:45 UTC), offset -360 minutes, daylight-saving flag 0
        let mut m = mount("-3474000042984000070501#-36000536551185000#");
        let r = m.read_site_time().unwrap().unwrap();
        assert!((r.latitude_deg.unwrap() - 29.4).abs() < 1e-3 && (r.longitude_east_deg.unwrap() + 96.5).abs() < 1e-3, "{r:?}");
        assert_eq!((r.utc_offset_minutes, r.unix_secs), (Some(-360), Some(1_483_279_185)));
    }

    #[test]
    fn a_garbled_site_or_time_reply_is_an_error_not_a_guess() {
        let mut m = mount("-3474000042984000070501#+0600#");
        assert!(m.read_site_time().is_err());
        assert_eq!(parse_gut("+0600123"), None);
        assert_eq!(parse_gut("x06001795816800000"), None);
        assert_eq!(parse_gut("+48010000000000000"), Some((480, 946_728_000)));
    }

    #[test]
    fn goto_sets_the_target_then_slews_and_falls_back_to_the_counterweight_up_position() {
        let mut m = mount("11");
        m.port.replies.extend(b"0");
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.goto_equatorial(12.0, -5.5).unwrap();
        assert_eq!(m.port.written, ":SRA064800000#:Sd-01980000#:MS1#:MS2#");
        assert!(m.tracking, "the mount tracks by itself after a slew");
        // refused both ways: says why
        let mut m = mount("1100");
        let e = m.goto_equatorial(1.0, 1.0).unwrap_err();
        assert!(e.to_string().contains("altitude limit"), "{e}");
    }

    #[test]
    fn sync_sets_the_target_and_calibrates_without_moving_anything() {
        let mut m = mount("111");
        m.port.written.clear();
        m.sync_equatorial(12.0, -5.5).unwrap();
        assert_eq!(m.port.written, ":SRA064800000#:Sd-01980000#:CM#");
        assert!(m.can_sync());
        // the mount says no: an error, not a silent success
        let mut m = mount("110");
        assert!(m.sync_equatorial(1.0, 1.0).is_err());
    }

    #[test]
    fn tracking_and_rates() {
        let mut m = mount("111");
        m.port.written.clear();
        m.set_tracking_rate(TrackingRate::Solar).unwrap();
        m.set_tracking(true).unwrap();
        m.set_tracking_rate(TrackingRate::Lunar).unwrap();
        assert_eq!(m.port.written, ":RT2#:ST1#:RT1#");
    }

    #[test]
    fn guide_sets_the_rate_once_and_sends_timed_pulses() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.guide(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(-0.5 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":RG5050#:ZS02500#:ZC02500#");
        m.port.written.clear();
        m.guide(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0)).unwrap();
        assert_eq!(m.port.written, ":ZS02500#:ZE00000#:ZC00000#", "the rate is not sent again, and the idle axis is told to stop");
        let mut m = mount("");
        assert!(m.guide(RadPerSec(SIDEREAL_RATE.0 * 0.5), RadPerSec(0.0)).unwrap_err().to_string().contains("tracking is disabled"));
    }

    #[test]
    fn pulse_guide_sends_each_axis_its_own_signed_length() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.pulse_guide(-640, 250, RadPerSec(0.2 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":RG2020#:ZQ00640#:ZE00250#");
        // longer than the command holds: refused, nothing sent; shorter than 10 ms: raised to 10
        m.port.written.clear();
        assert!(m.pulse_guide(100_000, 0, RadPerSec(0.2 * SIDEREAL_RATE.0)).is_err());
        assert_eq!(m.port.written, "");
        m.pulse_guide(3, 0, RadPerSec(0.2 * SIDEREAL_RATE.0)).unwrap();
        assert!(m.port.written.contains(":ZS00010#"), "{}", m.port.written);
        let mut m = mount("");
        assert!(m.pulse_guide(100, 0, RadPerSec(SIDEREAL_RATE.0 * 0.5)).is_err(), "not tracking");
    }

    #[test]
    fn guide_for_sends_the_pulse_with_its_real_length() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.guide_for(RadPerSec(0.2 * SIDEREAL_RATE.0), RadPerSec(0.0), std::time::Duration::from_millis(640)).unwrap();
        assert_eq!(m.port.written, ":RG2050#:ZS00640#:ZE00000#:ZC00000#");
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.guide_for(RadPerSec(0.0), RadPerSec(-0.4 * SIDEREAL_RATE.0), std::time::Duration::from_millis(3)).unwrap();
        assert!(m.port.written.contains(":ZC00010#"), "a pulse is at least 10 ms: {}", m.port.written);
    }

    /// `stop` sends the three stops once and cannot know they took; `stop_again` is a single `:Q#` and hands the reply back for the event log
    /// (the engine decides when, in stopwatch.rs). A mount that answers but stays slewing is simulated by the engine tests there.
    #[test]
    fn a_stop_is_three_commands_and_a_second_stop_is_one_q_with_its_reply() {
        let mut m = mount("111");
        m.port.written.clear();
        m.stop().unwrap();
        assert_eq!(m.port.written, ":Q#:qR#:qD#");
        m.port.written.clear();
        m.port.replies.extend(b"1");
        assert_eq!(m.stop_again().unwrap(), "1");
        assert_eq!(m.port.written, ":Q#");
        m.port.replies.clear();
        assert!(m.stop_again().is_err(), "a mount that does not answer is an error, not a confirmed stop");
    }

    /// A `:Q#` the firmware does not answer must not keep `:qR#` and `:qD#` from being sent (review of 2026-12-16, finding 2): all three go, the
    /// first error is returned.
    #[test]
    fn a_stop_whose_first_command_is_not_answered_still_sends_the_other_two() {
        let mut m = mount("");
        m.port.written.clear();
        m.port.replies.clear();
        assert!(m.stop().is_err(), "nothing answered");
        assert_eq!(m.port.written, ":Q#:qR#:qD#");
    }

    /// The slewing flag the engine confirms against: status 2 and 4 are slewing, tracking and guiding are not.
    #[test]
    fn the_slewing_flag_reads_back_a_mount_that_ignored_a_stop() {
        let mut m = mount("");
        m.port.replies.extend(gls(2).bytes());
        assert_eq!(m.state().unwrap().slewing, Some(true));
        m.port.replies.extend(gls(1).bytes());
        assert_eq!(m.state().unwrap().slewing, Some(false));
    }

    #[test]
    fn manual_slews_pick_a_rate_and_a_direction_and_stop_per_axis() {
        let mut m = mount("111");
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(64.0 * SIDEREAL_RATE.0))).unwrap();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(-8.0 * SIDEREAL_RATE.0))).unwrap();
        // a negative Dec speed is south
        assert_eq!(m.port.written, ":SR5#:mw#:SR3#:ms#");
        m.port.replies.extend(b"11");
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        m.slew(Axis::Secondary, SlewSpeed::zero()).unwrap();
        assert_eq!(m.port.written, ":qR#:qD#");
        assert!(m.slewing_speed_supported(RadPerSec(16.0 * SIDEREAL_RATE.0)));
        assert!(!m.slewing_speed_supported(RadPerSec(20.0 * SIDEREAL_RATE.0)));
        // the CEM70's own top speed is offered, and is the protocol's "maximum" rate
        assert_eq!(m.slew_speeds(), vec![1.0, 2.0, 8.0, 16.0, 64.0, 128.0, 256.0, 512.0, 900.0]);
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(900.0 * SIDEREAL_RATE.0))).unwrap();
        assert_eq!(m.port.written, ":SR9#:mw#");
    }

    #[test]
    fn search_home_is_not_go_home_and_only_for_models_with_sensors() {
        let mut m = mount("1");
        assert!(m.can_search_home()); // a CEM70
        m.port.written.clear();
        m.search_home().unwrap();
        assert_eq!(m.port.written, ":MSH#");
        m.port.replies.extend(b"1");
        m.port.written.clear();
        m.go_home().unwrap();
        assert_eq!(m.port.written, ":MH#");
        // a series with no home sensors in the document is refused; a model the document does not list (the HAE69) is allowed
        let mut c = Ioptron::new(Mock { stale: VecDeque::new(), written: String::new(), replies: format!("0026{}", gls(0)).bytes().collect() }, "mock").unwrap();
        assert!(!c.can_search_home());
        assert!(matches!(c.search_home(), Err(Error::Unsupported(_))));
        let c = Ioptron::new(Mock { stale: VecDeque::new(), written: String::new(), replies: format!("0099{}", gls(0)).bytes().collect() }, "mock").unwrap();
        assert!(c.can_search_home());
        assert_eq!(c.slew_speeds().last(), Some(&512.0), "no guessed top speed for an unknown model");
    }

    #[test]
    fn a_late_answer_does_not_corrupt_the_next_command() {
        // the mount answered :ST1# after we had given up on it: its '1' is waiting when the next command goes out
        let mut m = mount("");
        m.port.replies.clear();
        assert!(m.set_tracking(true).is_err(), "no answer in time is an error");
        m.port.stale.extend(b"1");
        m.port.replies.extend(gls(1).bytes());
        let s = m.state().unwrap();
        assert_eq!(s.tracking, Some(true), "the stray 1 was thrown away, the real reply was read");
    }

    #[test]
    fn only_listed_getters_can_be_queried() {
        let mut m = mount("");
        assert!(m.query("MS1").is_err());
        assert!(m.query(":Q").is_err());
    }
}
