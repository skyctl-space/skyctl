//! Mounts that run OnStep (or OnStepX), the open-source telescope controller: for example the ML Astro SAL. A serial port (USB) and an LX200-style
//! command set.
//!
//! Source: the OnStepX command reference (`docs/COMMAND_REFERENCE.md` in the hjd1964/OnStepX repository, generated from the firmware's command handlers),
//! written from that document and tested against a mock port. **Tried on one real mount for connecting, moving and Go to only** (docs/reference/hardware.md; see docs/project/hardware-checklist.md): 9600 baud
//! worked on it (115200 is tried second); the guide rate is the thing to check next. Read in the OnStepX source on 2026-11-30 (not run): the longitude is
//! west positive (`LAST = gast - longitude` in `Site.cpp`), `:SG` takes the hours to add to local time to get UT (`sHH:MM`, MM 00, 30 or 45), `:Mgd<ms>#`
//! takes the time as a 16-bit number of milliseconds, and `:CM#` answers `N/A#` or `En#` (the Go to refusal codes) where `:CS#` answers nothing.
//!
//! What the protocol looks like: ASCII, every command `:CC...#`. A get command answers its data and a closing `#`; most set commands answer one
//! character, `1` accepted or `0` refused, with no terminator; `:MS#` answers one digit (`0` accepted, 1 to 9 the reason it was not); the motion and
//! rate commands (`:Q#`, `:TQ#`, `:Mgd..#`, `:hC#`) have no answer. `:GVP#` answers `On-Step#`, which is how the controller is recognised.

use crate::ioptron::Port;
use skyctl_core::{Axis, Error, LinkInfo, Mount, MountSiteTime, MountState, ParkState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
use std::io::{Read, Write};
use std::time::Duration;

/// OnStep's serial default is 9600 baud; some builds (and a USB serial that ignores the rate) use 115200. The first that answers `:GVP#` is used.
const BAUDS: [u32; 2] = [9_600, 115_200];
const REPLY_TIMEOUT: Duration = Duration::from_millis(1_500);
/// Many OnStep boards (a Mega, a Teensy, an ESP32 behind a USB-serial chip) reset when the port is opened and need a moment to boot before
/// they answer; the first command is sent after this.
const BOOT_WAIT: Duration = Duration::from_millis(1_500);
/// After a lone `#`: time for the controller to throw away a half-received command, and for its answer to a garbled one to arrive before we drain.
const RESYNC_WAIT: Duration = Duration::from_millis(60);
/// The longest a guide pulse is asked for; the engine re-issues, so this is only a safety bound.
const GUIDE_PULSE_MS: u32 = 2_500;

#[derive(Debug, Clone, Copy)]
enum Reply {
    /// Motion and rate commands: no answer.
    None,
    /// A set command: `1` accepted, `0` refused, one character.
    Bool,
    /// `:MS#`: one digit.
    Digit,
    /// Read until `#` (not included).
    Hash,
}

/// The manual slew speeds, as multiples of sidereal, with the rate command that selects them (`:RG#` guide 1x, `:RC#` centring 8x, `:RM#` find 20x,
/// `:RF#` fast 48x). `:RS#` is "half the current goto rate", the top speed, whatever multiple that is on this build.
const MOVE_RATES: [(&str, f64); 4] = [(":RG#", 1.0), (":RC#", 8.0), (":RM#", 20.0), (":RF#", 48.0)];

fn move_rate(speed: &SlewSpeed) -> Option<&'static str> {
    match speed {
        SlewSpeed::Max(_) => Some(":RS#"),
        SlewSpeed::Specific(s) => {
            let m = (s.0 / SIDEREAL_RATE.0).abs();
            MOVE_RATES.iter().find(|(_, mult)| (m / mult - 1.0).abs() <= 0.01).map(|(c, _)| *c)
        }
    }
}

/// Why `:MS#` said no, from the reference's table of return codes.
fn goto_refusal(code: u8) -> &'static str {
    match code {
        1 => "the target is below the horizon limit",
        2 => "the target is above the overhead limit",
        3 => "the controller is in standby",
        4 => "the mount is parked or parking",
        5 => "a Go to is already in progress",
        6 => "the target is outside the mount's limits",
        7 => "the mount reports a hardware fault",
        8 => "the mount is already moving (homing, or a manual move)",
        _ => "the mount refused it without saying why",
    }
}

pub struct OnStep<P: Port> {
    port: P,
    /// "OnStep 4.24o" style: the product and the firmware version.
    name: String,
    device: String,
    tracking: bool,
}

impl OnStep<Box<dyn serialport::SerialPort>> {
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
            std::thread::sleep(BOOT_WAIT);
            match OnStep::new(port, device) {
                Ok(m) => return Ok(m),
                Err(e) => last = e.to_string(),
            }
        }
        Err(Error::Mount(format!("{last} (tried {} baud)", BAUDS.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" and "))))
    }
}

/// Asks a serial port whether an OnStep controller is behind it (read-only: `:GVP#`, at 9600 and then 115200 baud). Returns "OnStep" and its version.
pub fn probe(device: &str) -> Option<String> {
    for baud in BAUDS {
        let mut port = skyctl_core::serial::open_simple(device, baud, REPLY_TIMEOUT).ok()?;
        std::thread::sleep(BOOT_WAIT);
        if let Ok(r) = identify(&mut port) {
            if is_onstep(&r) {
                let v = send(&mut port, ":GVN#", Reply::Hash).ok().map(|v| String::from_utf8_lossy(&v).trim().to_string()).unwrap_or_default();
                let hw = read_hardware(&mut port);
                let base = if v.is_empty() { "OnStep".to_string() } else { format!("OnStep {v}") };
                return Some(if hw.is_empty() { base } else { format!("{base} {hw}") });
            }
        }
    }
    None
}

/// Which hardware an OnStep controller is, from what it says about itself: `:GVH#` is the pinmap (the board design: `SAL-XB1` is the ML Astro SAL's) and
/// `:GVC#` the product description the maker set in the firmware's configuration. Mounts that run the same firmware are told apart by these two strings,
/// and both go into the mount's name so the catalogue can match on either. `None` for a board that is not in the table: it is then shown by its strings.
fn known_hardware(pinmap: &str, description: &str) -> Option<&'static str> {
    let text = format!("{pinmap} {description}").to_ascii_lowercase();
    // (a token of the pinmap or the description, the mount's name)
    const KNOWN: [(&str, &str); 3] = [("sal-xb1", "ML Astro SAL"), ("ml astro", "ML Astro SAL"), ("juwei", "Juwei")];
    KNOWN.iter().find(|(token, _)| text.contains(token)).map(|(_, name)| *name)
}

/// The name shown for a controller: the hardware when it is known, else what it says, with the pinmap in brackets: `ML Astro SAL (SAL-XB1)`.
fn hardware_label(pinmap: &str, description: &str) -> String {
    let (pinmap, description) = (pinmap.trim(), description.trim());
    let main = known_hardware(pinmap, description).map(String::from).or_else(|| (!description.is_empty()).then(|| description.to_string()));
    match (main, pinmap.is_empty()) {
        (Some(m), false) if !m.eq_ignore_ascii_case(pinmap) => format!("{m} ({pinmap})"),
        (Some(m), _) => m,
        (None, false) => pinmap.to_string(),
        (None, true) => String::new(),
    }
}

/// Asks `:GVC#` and `:GVH#` (OnStepX; an older OnStep may not answer, which is not an error) and gives the hardware label.
fn read_hardware<T: Port>(port: &mut T) -> String {
    let ask = |port: &mut T, c: &str| send(port, c, Reply::Hash).ok().map(|v| String::from_utf8_lossy(&v).trim().to_string()).unwrap_or_default();
    let description = ask(port, ":GVC#");
    let pinmap = ask(port, ":GVH#");
    hardware_label(&pinmap, &description)
}

/// Asks `:GVP#` the way that survives what an earlier baud rate left in the controller's input: first a lone `#` (OnStep ignores it, and it ends any
/// half-received command, so the next one starts clean), a short wait, then everything that arrived is thrown away (`send_raw` does that before it
/// writes). If the answer is not OnStep's (a stray `0`, noise, a timeout) it is asked once more the same way before the caller moves on. Issue #1227:
/// a SAL-33 answered the first `:GVP#` at 9600 with `0`, then `On-Step#` for the next.
fn identify<T: Port>(port: &mut T) -> Result<String> {
    let mut last = Err(Error::Mount("no answer".into()));
    for _ in 0..2 {
        let _ = port.write_all(b"#");
        let _ = port.flush();
        std::thread::sleep(RESYNC_WAIT);
        port.discard_input();
        match send(port, ":GVP#", Reply::Hash) {
            Ok(r) => {
                let text = String::from_utf8_lossy(&r).to_string();
                if is_onstep(&text) {
                    return Ok(text);
                }
                last = Ok(text);
            }
            // a timeout on the second try must not hide what the first one said (it names the wrong port better than "no reply")
            Err(e) => if last.is_err() { last = Err(e) },
        }
    }
    last
}

fn is_onstep(product: &str) -> bool {
    product.trim().to_ascii_lowercase().starts_with("on-step") || product.trim().to_ascii_lowercase().starts_with("onstep")
}

impl<P: Port> OnStep<P> {
    /// Asks `:GVP#` first and fails if nothing answers or something else does (wrong port, wrong baud rate, another kind of mount).
    pub fn new(mut port: P, device: &str) -> Result<Self> {
        let product = identify(&mut port).map_err(|e| Error::Mount(format!("{e}: is this an OnStep controller's serial port?")))?;
        if !is_onstep(&product) {
            return Err(Error::Mount(format!("an OnStep controller answers :GVP# with its product name (On-Step), this answered {product:?}")));
        }
        let version = send(&mut port, ":GVN#", Reply::Hash).ok().map(|v| String::from_utf8_lossy(&v).trim().to_string()).unwrap_or_default();
        let hw = read_hardware(&mut port);
        let base = if version.is_empty() { "OnStep".to_string() } else { format!("OnStep {version}") };
        let mut m = OnStep { port, name: if hw.is_empty() { base } else { format!("{base} {hw}") }, device: device.into(), tracking: false };
        // do not force a state: ask what the mount is doing now
        if let Ok(s) = m.state() {
            m.tracking = s.tracking.unwrap_or(false);
        }
        Ok(m)
    }

    fn set(&mut self, c: &str) -> Result<()> {
        let r = send(&mut self.port, c, Reply::Bool)?;
        if r == b"1" { Ok(()) } else { Err(Error::Mount(format!("the mount refused {c}"))) }
    }

    fn cmd(&mut self, c: &str) -> Result<()> {
        send(&mut self.port, c, Reply::None).map(|_| ())
    }

    fn get(&mut self, c: &str) -> Result<String> {
        Ok(String::from_utf8_lossy(&send(&mut self.port, c, Reply::Hash)?).trim().to_string())
    }

    /// The last command error, `:GE#`: `None` for no error.
    fn last_error(&mut self) -> Result<Option<u8>> {
        let e = self.get(":GE#")?;
        Ok(e.trim().parse::<u8>().ok().filter(|c| *c != 0 && *c != 25))
    }

    /// One timed guide pulse per axis, `ms` long: `:Mg<direction><ms>#`, which has no answer. The pulse runs at the controller's own pulse-guide rate
    /// (the speed asked for only gives the direction); the guiding calibration measures what the mount really does.
    fn guide_ms(&mut self, a1: RadPerSec, a2: RadPerSec, ms: u32) -> Result<()> {
        self.guide_ms2(a1, a2, ms, ms)
    }

    /// As `guide_ms`, with a length for each axis.
    fn guide_ms2(&mut self, a1: RadPerSec, a2: RadPerSec, ms1: u32, ms2: u32) -> Result<()> {
        let moving = !(a1.is_zero() && a2.is_zero());
        if moving && !self.tracking {
            return Err(Error::Mount("cannot guide when tracking is disabled".into()));
        }
        for (v, plus, minus, stop, ms) in [(a1.0, 'w', 'e', [":Qw#", ":Qe#"], ms1), (a2.0, 's', 'n', [":Qs#", ":Qn#"], ms2)] {
            if v > 0.0 {
                self.cmd(&format!(":Mg{plus}{ms}#"))?;
            } else if v < 0.0 {
                self.cmd(&format!(":Mg{minus}{ms}#"))?;
            } else {
                for s in stop { self.cmd(s)?; }
            }
        }
        Ok(())
    }
}

impl<P: Port> Drop for OnStep<P> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl<P: Port> Mount for OnStep<P> {
    fn link(&self) -> Option<LinkInfo> {
        Some(LinkInfo { kind: "usb", up: true })
    }

    fn info(&self) -> String { format!("{} on {}", self.name, self.device) }

    fn slew_speeds(&self) -> Vec<f64> {
        MOVE_RATES.iter().map(|(_, m)| *m).collect()
    }

    /// `:GU#`, the status characters: `n` not tracking, `N` no goto active, `P` parked, `I` parking, `H` at home, `A` altazimuth (`E` GEM, `K` fork).
    fn state(&mut self) -> Result<MountState> {
        let s = self.get(":GU#")?;
        let st = parse_status(&s);
        self.tracking = st.tracking.unwrap_or(false);
        Ok(st)
    }

    /// `:GR#` and `:GD#`: where the mount says it points now, in hours and degrees.
    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        let ra = self.get(":GR#")?;
        let dec = self.get(":GD#")?;
        match (parse_ra(&ra), parse_dec(&dec)) {
            (Some(r), Some(d)) => Ok(Some((r, d))),
            _ => Err(Error::Mount(format!(":GR# and :GD# answered {ra:?} and {dec:?}, expected HH:MM:SS and sDD*MM:SS"))),
        }
    }

    /// `:Gt#` latitude, `:Gg#` longitude (west positive, the LX200 convention), `:GL#` local time, `:GC#` date and `:GG#` the offset to add to local time to
    /// get UT. Read-only.
    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> {
        let lat = parse_dms(&self.get(":Gt#")?);
        let lon_west = parse_dms(&self.get(":Gg#")?);
        let time = self.get(":GL#")?;
        let date = self.get(":GC#")?;
        let off = parse_offset_minutes(&self.get(":GG#")?);
        let unix = match (parse_hms(&time), parse_date(&date), off) {
            (Some(t), Some((y, mo, d)), Some(o)) => Some(unix_from_civil(y, mo, d) + t as i64 + o as i64 * 60),
            _ => None,
        };
        Ok(Some(MountSiteTime { latitude_deg: lat, longitude_east_deg: lon_west.map(|w| -w), unix_secs: unix, utc_offset_minutes: off.map(|o| -o) }))
    }

    fn can_set_site_time(&self) -> bool { true }

    /// `:SG` the offset to add to local time to get UT, `:SC` the local date, `:SL` the local time, `:St` latitude and `:Sg` longitude (west positive).
    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        let off = -st.utc_offset_minutes;
        self.set(&format!(":SG{}{:02}:{:02}#", if off < 0 { '-' } else { '+' }, off.abs() / 60, off.abs() % 60))?;
        let local = st.unix_secs + st.utc_offset_minutes as i64 * 60;
        let (y, mo, d, h, mi, s) = civil_from_unix(local);
        self.set(&format!(":SC{mo:02}/{d:02}/{:02}#", y % 100))?;
        self.set(&format!(":SL{h:02}:{mi:02}:{s:02}#"))?;
        self.set(&format!(":St{}#", fmt_dms(st.latitude_deg, 2)))?;
        self.set(&format!(":Sg{}#", fmt_dms(-st.longitude_east_deg, 3)))
    }

    /// `:Sr` and `:Sd` set the target, `:MS#` slews to it (`0` accepted). The mount tracks by itself when the slew ends.
    fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        self.set(&format!(":Sr{}#", fmt_hms(ra_hours)))?;
        self.set(&format!(":Sd{}#", fmt_dms(dec_deg.clamp(-90.0, 90.0), 2)))?;
        let r = send(&mut self.port, ":MS#", Reply::Digit)?;
        match r.first() {
            Some(b'0') => {
                self.tracking = true;
                Ok(())
            }
            Some(c) if c.is_ascii_digit() => Err(Error::Mount(format!("the mount refused the GoTo: {}", goto_refusal(c - b'0')))),
            _ => Err(Error::Mount(format!(":MS# answered {:?}", String::from_utf8_lossy(&r)))),
        }
    }

    /// `:Sr` and `:Sd` set the target, `:CM#` syncs the mount to it and answers `N/A#` (done) or `En#` where n is the reason a Go to would be refused
    /// (OnStepX `Goto.command.cpp`: below the horizon limit, in standby, parked, already moving, ...; 9 when it gives no reason). The mount may
    /// change pier side to take the sync (the controller beeps when it does).
    fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        self.set(&format!(":Sr{}#", fmt_hms(ra_hours)))?;
        self.set(&format!(":Sd{}#", fmt_dms(dec_deg.clamp(-90.0, 90.0), 2)))?;
        let r = self.get(":CM#")?;
        match r.as_str() {
            "N/A" => Ok(()),
            e if e.len() == 2 && e.starts_with('E') && e.as_bytes()[1].is_ascii_digit() => Err(Error::Mount(format!("the mount refused the sync: {}", goto_refusal(e.as_bytes()[1] - b'0')))),
            other => Err(Error::Mount(format!("the mount answered the sync with {other:?}"))),
        }
    }

    fn can_sync(&self) -> bool { true }

    /// `:hC#`: move to the home position (no answer; the mount reports `H` in `:GU#` when it is there).
    fn go_home(&mut self) -> Result<()> {
        self.cmd(":hC#")?;
        self.tracking = false;
        Ok(())
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        self.set(if enabled { ":Te#" } else { ":Td#" })?;
        self.tracking = enabled;
        Ok(())
    }

    /// The rate from `:GU#` (OnStepX `Status.command.cpp`, confirmed on a real SAL-33, 10.27j): `(` lunar, `O` solar, neither sidereal. The firmware
    /// writes the flag only when it is not correcting refraction itself (`r` or `t` present) and has `k` for the King rate: then the rate is not known.
    fn tracking_rate(&mut self) -> Result<Option<TrackingRate>> {
        Ok(rate_from_status(&self.get(":GU#")?))
    }

    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()> {
        self.cmd(match rate {
            TrackingRate::Sidereal => ":TQ#",
            TrackingRate::Lunar => ":TL#",
            TrackingRate::Solar => ":TS#",
        })
    }

    fn guide(&mut self, a1: RadPerSec, a2: RadPerSec) -> Result<()> {
        self.guide_ms(a1, a2, GUIDE_PULSE_MS)
    }

    /// The same timed pulse as `guide_for` (`:Mg<direction><ms>#`, each axis its own length). The controller's pulse-guide command is bounded
    /// (`GUIDE_PULSE_MS`, 2,500 ms, as today): a longer pulse is refused, never shortened; below 10 ms it is raised to 10. The speed `rate` only
    /// gives the direction here (the controller runs the pulse at its own rate). An axis with 0 ms gets its stop commands, as in `guide_for`.
    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()> {
        if axis1_ms.unsigned_abs() > GUIDE_PULSE_MS || axis2_ms.unsigned_abs() > GUIDE_PULSE_MS {
            return Err(Error::Mount(format!("a guide pulse longer than {GUIDE_PULSE_MS} ms is not sent to an OnStep controller in one command")));
        }
        let (a1, a2) = skyctl_core::pulse_speeds(axis1_ms, axis2_ms, rate);
        self.guide_ms2(a1, a2, axis1_ms.unsigned_abs().max(10), axis2_ms.unsigned_abs().max(10))
    }

    fn guide_for(&mut self, a1: RadPerSec, a2: RadPerSec, duration: Duration) -> Result<()> {
        self.guide_ms(a1, a2, (duration.as_millis() as u32).clamp(10, GUIDE_PULSE_MS))
    }

    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        if speed.is_zero() {
            return match axis {
                Axis::Primary => { self.cmd(":Qe#")?; self.cmd(":Qw#") }
                Axis::Secondary => { self.cmd(":Qn#")?; self.cmd(":Qs#") }
            };
        }
        let rate = move_rate(&speed).ok_or_else(|| Error::Unsupported("slewing speed".into()))?;
        self.cmd(rate)?;
        self.cmd(match (axis, speed.positive()) {
            (Axis::Primary, true) => ":Mw#",
            (Axis::Primary, false) => ":Me#",
            (Axis::Secondary, true) => ":Mn#",
            (Axis::Secondary, false) => ":Ms#",
        })
    }

    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool {
        move_rate(&SlewSpeed::Specific(speed)).is_some()
    }

    /// `:Q#` stops every slew; tracking is not touched.
    fn stop(&mut self) -> Result<()> {
        self.cmd(":Q#")
    }

    /// A read-only question by name, for diagnosing: `GU` (status), `GE` (the last command error), `GVN` (firmware version), `GVC` (the product
    /// description), `GVH` (the pinmap: which board), `GVD` and `GVT` (build date and time), `Gm` (the pier side).
    fn query(&mut self, what: &str) -> Result<String> {
        match what {
            "GU" | "GE" | "GVN" | "GVP" | "GVM" | "GVC" | "GVH" | "GVD" | "GVT" | "Gm" | "GW" => self.get(&format!(":{what}#")),
            other => Err(Error::Invalid(format!("{other} is not one of the questions allowed: GU, GE, GVN, GVP, GVM, GVC, GVH, GVD, GVT, Gm, GW"))),
        }
    }
}

// ----------------------------------------------------------------------------------------------------------------------- the wire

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
        Reply::Bool | Reply::Digit => Some(1),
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
    Ok(buf)
}

// ----------------------------------------------------------------------------------------------------------------------- numbers and text

/// The tracking rate in the `:GU#` characters; `None` when the firmware does not say (refraction or OnTrack on, or the King rate).
fn rate_from_status(s: &str) -> Option<TrackingRate> {
    if s.contains(['r', 't', 'k']) {
        None
    } else if s.contains('(') {
        Some(TrackingRate::Lunar)
    } else if s.contains('O') {
        Some(TrackingRate::Solar)
    } else {
        Some(TrackingRate::Sidereal)
    }
}

/// The `:GU#` status characters as a mount state.
fn parse_status(s: &str) -> MountState {
    MountState {
        tracking: Some(!s.contains('n')),
        slewing: Some(!s.contains('N')),
        at_home: Some(s.contains('H')),
        park: Some(if s.contains('P') { ParkState::Parked } else if s.contains('I') { ParkState::Parking } else { ParkState::Unparked }),
        alt_az: if s.contains('A') { Some(true) } else if s.contains('E') || s.contains('K') { Some(false) } else { None },
    }
}

/// Splits `HH:MM:SS`, `HH:MM.T`, `sDD*MM:SS`, `sDD*MM` or `sDD*MM'SS` into numbers; the separators `:`, `*` and `'` all count.
fn fields(s: &str) -> Option<(f64, Vec<f64>)> {
    let t = s.trim();
    let (sign, rest) = match t.strip_prefix('-') { Some(r) => (-1.0, r), None => (1.0, t.strip_prefix('+').unwrap_or(t)) };
    let parts: Vec<f64> = rest.replace(['*', '\''], ":").split(':').map(|p| p.trim().parse::<f64>()).collect::<std::result::Result<_, _>>().ok()?;
    if parts.is_empty() || parts.len() > 3 { None } else { Some((sign, parts)) }
}

/// `HH:MM:SS` or `HH:MM.T` as hours.
fn parse_ra(s: &str) -> Option<f64> {
    parse_hms(s).map(|secs| secs / 3600.0)
}

/// Seconds of a `HH:MM:SS` or `HH:MM.T` time.
fn parse_hms(s: &str) -> Option<f64> {
    let (sign, p) = fields(s)?;
    Some(sign * (p.first()? * 3600.0 + p.get(1).unwrap_or(&0.0) * 60.0 + p.get(2).unwrap_or(&0.0)))
}

/// `sDD*MM:SS`, `sDD*MM` or `sDDD*MM` as degrees.
fn parse_dms(s: &str) -> Option<f64> {
    let (sign, p) = fields(s)?;
    Some(sign * (p.first()? + p.get(1).unwrap_or(&0.0) / 60.0 + p.get(2).unwrap_or(&0.0) / 3600.0))
}

fn parse_dec(s: &str) -> Option<f64> {
    parse_dms(s).filter(|d| d.abs() <= 90.0)
}

/// `sHH:MM` (the offset to add to local time to get UT) as minutes.
fn parse_offset_minutes(s: &str) -> Option<i32> {
    parse_hms(&format!("{s}:00").replace("::", ":")).map(|secs| (secs / 60.0).round() as i32).filter(|m| m.abs() <= 14 * 60)
}

/// `MM/DD/YY` as (year, month, day); the century is 2000.
fn parse_date(s: &str) -> Option<(i64, u32, u32)> {
    let p: Vec<&str> = s.trim().split('/').collect();
    if p.len() != 3 { return None; }
    let (m, d, y) = (p[0].parse::<u32>().ok()?, p[1].parse::<u32>().ok()?, p[2].parse::<i64>().ok()?);
    Some((if y < 100 { 2000 + y } else { y }, m, d))
}

/// `HH:MM:SS` for hours (rounded to the second).
fn fmt_hms(hours: f64) -> String {
    let secs = ((hours.rem_euclid(24.0) * 3600.0).round() as u64) % 86_400;
    format!("{:02}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
}

/// `sDD*MM:SS` for degrees, the degrees padded to `width` digits.
fn fmt_dms(deg: f64, width: usize) -> String {
    let total = (deg.abs() * 3600.0).round() as u64;
    format!("{}{:0w$}*{:02}:{:02}", if deg < 0.0 { '-' } else { '+' }, total / 3600, total / 60 % 60, total % 60, w = width)
}

/// Days since 1970-01-01 of a civil date (Howard Hinnant's algorithm), as seconds at midnight.
fn unix_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y.rem_euclid(400);
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) as i64 + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    (era * 146_097 + doe - 719_468) * 86_400
}

/// (year, month, day, hour, minute, second) of seconds since 1970-01-01 00:00:00 (no time zone).
fn civil_from_unix(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86_400);
    let rem = secs.rem_euclid(86_400) as u32;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, rem / 60 % 60, rem % 60)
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

    /// A mount that answered `:GVP#`, `:GVN#` and `:GU#` with `status`, then the replies in `extra`.
    fn mount_with(status: &str, extra: &str) -> OnStep<Mock> {
        OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: format!("On-Step#4.24o###{status}#{extra}").bytes().collect() }, "mock").unwrap()
    }

    fn mount(extra: &str) -> OnStep<Mock> { mount_with("nNpAH", extra) }

    #[test]
    fn identifies_the_controller_first_and_reads_the_state_without_changing_it() {
        let m = mount("");
        assert_eq!(m.info(), "OnStep 4.24o on mock");
        assert_eq!(m.port.written, "#:GVP#:GVN#:GVC#:GVH#:GU#");
        assert!(!m.tracking);
    }

    #[test]
    fn mounts_that_run_the_same_firmware_are_told_apart_by_their_pinmap_and_description() {
        // the ML Astro SAL's board design is the pinmap SAL-XB1 (OnStepX Models.h)
        let m = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "On-Step#10.24c#SAL-33#SAL-XB1#nNpAH#".bytes().collect() }, "mock").unwrap();
        assert_eq!(m.info(), "OnStep 10.24c ML Astro SAL (SAL-XB1) on mock");
        // a board that is not in the table is shown by what it says, and both strings are in the name for the catalogue to match on
        let m = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "On-Step#10.24c#Acme EQ-9#MaxESP3#nNpAH#".bytes().collect() }, "mock").unwrap();
        assert_eq!(m.info(), "OnStep 10.24c Acme EQ-9 (MaxESP3) on mock");
        // a description that names the mount is enough
        assert_eq!(hardware_label("MaxESP4", "JUWEI-17"), "Juwei (MaxESP4)");
        assert_eq!(hardware_label("", "Juwei 17"), "Juwei");
        // the pinmap alone, and nothing at all (an older OnStep does not answer)
        assert_eq!(hardware_label("MaxPCB3", ""), "MaxPCB3");
        assert_eq!(hardware_label("", ""), "");
        assert_eq!(known_hardware("JTW MANTICORE v1.0", ""), None);
    }

    #[test]
    fn a_port_that_does_not_answer_or_answers_as_something_else_says_so() {
        let e = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: VecDeque::new() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("OnStep controller"), "{e}");
        let e = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "ZWO AM5#".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("On-Step"), "{e}");
    }

    #[test]
    fn the_status_characters_become_a_state() {
        // not tracking, no goto, not parked, at home, altazimuth
        let s = parse_status("nNpHA");
        assert_eq!((s.tracking, s.slewing, s.at_home, s.park, s.alt_az), (Some(false), Some(false), Some(true), Some(ParkState::Unparked), Some(true)));
        // tracking, slewing (no N), parked, a GEM
        let s = parse_status("pP E");
        assert_eq!((s.tracking, s.slewing, s.park, s.alt_az), (Some(true), Some(true), Some(ParkState::Parked), Some(false)));
        assert_eq!(parse_status("nNI").park, Some(ParkState::Parking));
        let mut m = mount_with("NpE", "");
        assert!(m.tracking, "a status without n is tracking");
        assert_eq!(m.state().unwrap_err().to_string().contains("no reply"), true, "the mock has no more replies");
    }

    #[test]
    fn the_position_is_read_in_either_precision() {
        let mut m = mount("12:30:15#-05*30:30#");
        let (ra, dec) = m.equatorial().unwrap().unwrap();
        assert!((ra - (12.0 + 30.0 / 60.0 + 15.0 / 3600.0)).abs() < 1e-9 && (dec + 5.508333).abs() < 1e-5, "{ra} {dec}");
        // the low precision forms: tenths of a minute, and degrees and minutes
        let mut m = mount("06:15.5#+89*59#");
        let (ra, dec) = m.equatorial().unwrap().unwrap();
        assert!((ra - (6.0 + 15.5 / 60.0)).abs() < 1e-9 && (dec - 89.98333).abs() < 1e-4, "{ra} {dec}");
        assert_eq!(m.port.written, "#:GVP#:GVN#:GVC#:GVH#:GU#:GR#:GD#");
    }

    #[test]
    fn goto_sets_the_target_then_slews_and_says_why_it_is_refused() {
        let mut m = mount("110");
        m.port.written.clear();
        m.goto_equatorial(12.0, -5.5).unwrap();
        assert_eq!(m.port.written, ":Sr12:00:00#:Sd-05*30:00#:MS#");
        assert!(m.tracking, "the mount tracks by itself after a slew");
        let mut m = mount("111");
        let e = m.goto_equatorial(1.0, 1.0).unwrap_err();
        assert!(e.to_string().contains("below the horizon limit"), "{e}");
        let mut m = mount("114");
        assert!(m.goto_equatorial(1.0, 1.0).unwrap_err().to_string().contains("parked"));
        // the target itself refused
        let mut m = mount("0");
        assert!(m.goto_equatorial(1.0, 1.0).is_err());
    }

    #[test]
    fn sync_sets_the_target_syncs_to_it_and_reads_the_answer() {
        let mut m = mount("11N/A#");
        m.port.written.clear();
        m.sync_equatorial(12.0, -5.5).unwrap();
        assert_eq!(m.port.written, ":Sr12:00:00#:Sd-05*30:00#:CM#");
        assert!(m.can_sync());
        // refused: E4 is the same reason as a Go to's 4 (parked)
        let mut m = mount("11E4#");
        let e = m.sync_equatorial(1.0, 1.0).unwrap_err();
        assert!(e.to_string().contains("refused the sync") && e.to_string().contains("parked"), "{e}");
        let mut m = mount("11E9#");
        assert!(m.sync_equatorial(1.0, 1.0).unwrap_err().to_string().contains("without saying why"));
        let mut m = mount("11what#");
        assert!(m.sync_equatorial(1.0, 1.0).unwrap_err().to_string().contains("answered the sync"));
    }

    /// The replies of a real ML Astro SAL-33 (OnStepX 10.27j) to `:GU#` with each rate selected (issue #368).
    #[test]
    fn the_tracking_rate_is_read_from_the_status_flags() {
        for (gu, rate, tracking) in [
            ("NpaEW290", TrackingRate::Sidereal, true),
            ("Np(aEW290", TrackingRate::Lunar, true),
            ("NpOaEW290", TrackingRate::Solar, true),
            ("nNpOaEW290", TrackingRate::Solar, false),
        ] {
            let mut m = mount_with("nNpAH", &format!("{gu}#{gu}#"));
            assert_eq!(m.tracking_rate().unwrap(), Some(rate), "{gu}");
            assert_eq!(m.state().unwrap().tracking, Some(tracking), "{gu}");
        }
        // refraction on (`r`) or the King rate (`k`): the firmware leaves the rate out, so it is not guessed
        assert_eq!(rate_from_status("NpraEW290"), None);
        assert_eq!(rate_from_status("Npk"), None);
    }

    #[test]
    fn a_stray_zero_before_the_answer_does_not_fail_the_connection() {
        // the first :GVP# is answered with a lone `0#` (what is left of an earlier baud rate), the second properly
        let m = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "0#On-Step#10.27j#MLAStro_SAL-33#SAL-XB1#nNpAH#".bytes().collect() }, "mock").unwrap();
        assert_eq!(m.info(), "OnStep 10.27j ML Astro SAL (SAL-XB1) on mock");
        // each attempt starts with a lone `#`
        assert!(m.port.written.starts_with("#:GVP##:GVP#:GVN#"), "{}", m.port.written);
    }

    #[test]
    fn garbage_left_in_the_input_is_thrown_away_and_a_silent_first_try_is_asked_again() {
        // bytes that were already waiting (the 115200 attempt's leftovers) are drained, not read as the answer
        let m = OnStep::new(Mock { stale: "\0\u{1}0".bytes().collect(), written: String::new(), replies: "On-Step#10.27j###nNpAH#".bytes().collect() }, "mock").unwrap();
        assert!(m.info().starts_with("OnStep 10.27j"));
        // nothing answers the first time (timeout), the second time it does
        let mut port = Mock { stale: VecDeque::new(), written: String::new(), replies: VecDeque::new() };
        assert!(identify(&mut port).is_err());
        assert_eq!(port.written, "#:GVP##:GVP#");
        // something else answers both times: refused, with what it said
        let e = OnStep::new(Mock { stale: VecDeque::new(), written: String::new(), replies: "0#0#".bytes().collect() }, "mock").err().unwrap().to_string();
        assert!(e.contains("this answered"), "{e}");
    }

    #[test]
    fn tracking_and_rates() {
        let mut m = mount("11");
        m.port.written.clear();
        m.set_tracking_rate(TrackingRate::Solar).unwrap();
        m.set_tracking(true).unwrap();
        m.set_tracking_rate(TrackingRate::Lunar).unwrap();
        m.set_tracking_rate(TrackingRate::Sidereal).unwrap();
        m.set_tracking(false).unwrap();
        assert_eq!(m.port.written, ":TS#:Te#:TL#:TQ#:Td#");
    }

    #[test]
    fn pulse_guide_sends_each_axis_its_own_signed_length_and_refuses_a_longer_one() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.pulse_guide(1500, -400, RadPerSec(0.2 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":Mgw1500#:Mgn400#");
        m.port.written.clear();
        assert!(m.pulse_guide(2501, 0, RadPerSec(0.2 * SIDEREAL_RATE.0)).is_err());
        assert_eq!(m.port.written, "", "refused, nothing sent, never shortened");
        let mut m = mount("");
        m.port.written.clear();
        assert!(m.pulse_guide(100, 0, RadPerSec(SIDEREAL_RATE.0)).is_err());
        assert_eq!(m.port.written, "");
    }

    #[test]
    fn guide_pulses_have_their_length_in_the_command_and_need_tracking() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.guide_for(RadPerSec(0.2 * SIDEREAL_RATE.0), RadPerSec(-0.2 * SIDEREAL_RATE.0), Duration::from_millis(1500)).unwrap();
        assert_eq!(m.port.written, ":Mgw1500#:Mgn1500#");
        m.port.written.clear();
        m.guide(RadPerSec(0.0), RadPerSec(0.0)).unwrap();
        assert_eq!(m.port.written, ":Qw#:Qe#:Qs#:Qn#");
        // not tracking: refused, nothing sent
        let mut m = mount("");
        m.port.written.clear();
        assert!(m.guide_for(RadPerSec(SIDEREAL_RATE.0), RadPerSec(0.0), Duration::from_secs(1)).is_err());
        assert_eq!(m.port.written, "");
    }

    #[test]
    fn manual_slews_pick_a_rate_preset_and_a_direction_and_zero_stops() {
        let mut m = mount("");
        m.port.written.clear();
        m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(8.0 * SIDEREAL_RATE.0))).unwrap();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(-20.0 * SIDEREAL_RATE.0))).unwrap();
        m.slew(Axis::Primary, SlewSpeed::Max(false)).unwrap();
        m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
        assert_eq!(m.port.written, ":RC#:Mw#:RM#:Ms#:RS#:Me#:Qe#:Qw#");
        assert!(m.slewing_speed_supported(RadPerSec(48.0 * SIDEREAL_RATE.0)));
        assert!(!m.slewing_speed_supported(RadPerSec(3.0 * SIDEREAL_RATE.0)));
        assert_eq!(m.slew_speeds(), vec![1.0, 8.0, 20.0, 48.0]);
        assert!(m.slew(Axis::Primary, SlewSpeed::Specific(RadPerSec(3.0 * SIDEREAL_RATE.0))).is_err());
    }

    #[test]
    fn home_and_stop_have_no_answer_to_wait_for() {
        let mut m = mount("");
        m.port.written.clear();
        m.go_home().unwrap();
        m.stop().unwrap();
        assert_eq!(m.port.written, ":hC#:Q#");
    }

    #[test]
    fn the_site_and_the_time_are_sent_west_positive_and_the_offset_is_the_one_to_add_to_local_time() {
        let mut m = mount("11111");
        m.port.written.clear();
        // 2026-11-30 03:00:00 UTC at UTC-6 is 2026-11-29 21:00:00 local
        m.set_site_time(&SiteTime { latitude_deg: 10.5, longitude_east_deg: -84.25, unix_secs: unix_from_civil(2026, 11, 30) + 3 * 3600, utc_offset_minutes: -360 }).unwrap();
        assert_eq!(m.port.written, ":SG+06:00#:SC11/29/26#:SL21:00:00#:St+10*30:00#:Sg+084*15:00#");
    }

    #[test]
    fn the_site_and_the_clock_are_read_back_into_east_positive_and_unix_seconds() {
        let mut m = mount("+10*30#+084*15#21:00:00#11/29/26#+06:00#");
        let s = m.read_site_time().unwrap().unwrap();
        assert_eq!(s.latitude_deg, Some(10.5));
        assert_eq!(s.longitude_east_deg, Some(-84.25));
        assert_eq!(s.utc_offset_minutes, Some(-360));
        assert_eq!(s.unix_secs, Some(unix_from_civil(2026, 11, 30) + 3 * 3600));
    }

    #[test]
    fn dates_round_trip_and_the_text_forms_parse() {
        for (y, m, d) in [(1970, 1, 1), (2000, 2, 29), (2026, 11, 30), (2027, 8, 2), (2099, 12, 31)] {
            let t = unix_from_civil(y, m, d) + 12 * 3600 + 34 * 60 + 56;
            assert_eq!(civil_from_unix(t), (y, m, d, 12, 34, 56));
        }
        assert_eq!(fmt_hms(23.999999), "00:00:00");
        assert_eq!(fmt_dms(-0.5, 2), "-00*30:00");
        assert_eq!(fmt_dms(84.25, 3), "+084*15:00");
        assert_eq!(parse_offset_minutes("+06:00"), Some(360));
        assert_eq!(parse_offset_minutes("-05:30"), Some(-330));
        assert!(is_onstep("On-Step") && is_onstep("OnStep") && !is_onstep("ZWO AM5"));
    }

    #[test]
    fn only_a_short_list_of_questions_is_allowed() {
        let mut m = mount("00#");
        assert_eq!(m.query("GE").unwrap(), "00");
        assert!(m.query("SC").is_err());
    }
}
