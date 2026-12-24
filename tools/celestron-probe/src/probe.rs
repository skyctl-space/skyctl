//! What the probe asks a Celestron hand control, and the small movement tests.
//!
//! Written from Celestron's NexStar Communication Protocol and the NexStar AUX command set (protocol descriptions; no code taken from any driver).
//! The commands that can move the mount are all built in [`guide_pulse`], [`variable_rate`] and [`fixed_rate_stop`], and nowhere else.
//! There is no Go to, sync, tracking, site or time command in this program.

use std::io::{self, Write};
use std::sync::atomic::{AtomicBool, Ordering};

/// The serial line and the clock, so that the tests can play both.
pub trait Link {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()>;
    /// Returns what has arrived, waiting a short while at most (some tens of milliseconds); 0 when nothing did.
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize>;
    fn discard_input(&mut self);
    fn now_ms(&mut self) -> u64;
    fn sleep_ms(&mut self, ms: u64);
}

/// The screen and keyboard.
pub trait Console {
    fn say(&mut self, text: &str);
    /// One typed line; `None` when the input is closed.
    fn ask(&mut self) -> Option<String>;
}

/// The report file, written line by line so that a killed run still leaves what it learned.
pub struct Report {
    pub lines: Vec<String>,
    file: Option<std::fs::File>,
}

impl Report {
    pub fn new(file: Option<std::fs::File>) -> Self {
        Report {
            lines: Vec::new(),
            file,
        }
    }

    pub fn line(&mut self, s: impl Into<String>) {
        let s = s.into();
        if let Some(f) = &mut self.file {
            // CRLF so that Notepad shows it as written
            let _ = write!(f, "{s}\r\n");
            let _ = f.flush();
        }
        self.lines.push(s);
    }
}

pub const AZ: u8 = 16;
pub const ALT: u8 = 17;
const AXES: [(u8, &str); 2] = [(AZ, "azimuth/RA"), (ALT, "altitude/Dec")];

const REPLY_TIMEOUT_MS: u64 = 3500;
/// Motor positions are 24 bits for one turn.
const ARCSEC_PER_COUNT: f64 = 1_296_000.0 / 16_777_216.0;

/// Guide pulse rate, percent of sidereal.
pub const PULSE_PERCENT: i8 = 50;
/// Tiny pulse, in 10 ms ticks (0.5 s).
pub const TINY_TICKS: u8 = 50;
/// Pulse of the longer series (2 s).
pub const SERIES_TICKS: u8 = 200;
/// Pulses in one direction of the series.
pub const SERIES_PULSES: u32 = 5;
/// The variable-rate nudge, arcseconds per second (twice sidereal).
pub const NUDGE_ARCSEC_PER_S: u16 = 30;
/// The variable-rate nudge lasts this long.
pub const NUDGE_MS: u64 = 1000;
/// Movement tests give up if an axis is found this far from where it started (1 degree).
const RUNAWAY_COUNTS: i32 = 16_777_216 / 360;

/// MC_AUX_GUIDE: `percent` of sidereal for `ticks` x 10 ms. The motor controller ends it by itself.
pub fn guide_pulse(axis: u8, percent: i8, ticks: u8) -> [u8; 8] {
    [b'P', 3, axis, 0x26, percent as u8, ticks, 0, 0]
}

/// Variable-rate motion; the value on the wire is 4 x arcsec/s. Rate 0 stops.
pub fn variable_rate(axis: u8, positive: bool, arcsec_per_s: u16) -> [u8; 8] {
    let v = arcsec_per_s * 4;
    [
        b'P',
        3,
        axis,
        if positive { 6 } else { 7 },
        (v >> 8) as u8,
        v as u8,
        0,
        0,
    ]
}

/// Fixed rate 0 (stop).
pub fn fixed_rate_stop(axis: u8) -> [u8; 8] {
    [b'P', 2, axis, 0x24, 0, 0, 0, 0]
}

fn query(axis: u8, msg: u8, reply_len: u8) -> [u8; 8] {
    [b'P', 1, axis, msg, 0, 0, 0, reply_len]
}

#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    Ok(Vec<u8>),
    /// The hand control's way of saying the motor did not answer: one byte more than asked for.
    Refused,
    Silent,
}

impl Reply {
    fn ok(&self) -> Option<&[u8]> {
        match self {
            Reply::Ok(v) => Some(v),
            _ => None,
        }
    }
}

/// Why the movement tests ended early.
#[derive(Debug, PartialEq)]
pub enum Halt {
    Interrupted,
    Unsafe(String),
}

pub struct Probe<'a, L: Link, C: Console> {
    pub link: L,
    pub con: &'a mut C,
    pub rep: &'a mut Report,
    abort: &'a AtomicBool,
    start_ms: u64,
    summary: Vec<String>,
    /// A movement command has been sent and the closing stop has not yet.
    moved: bool,
    start_pos: Option<[u32; 2]>,
}

fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "(nothing)".into();
    }
    b.iter()
        .map(|x| format!("{x:02X}"))
        .collect::<Vec<_>>()
        .join(" ")
}

/// Signed difference of two 24-bit motor positions, in counts.
pub fn counts_between(from: u32, to: u32) -> i32 {
    (((to.wrapping_sub(from)) << 8) as i32) >> 8
}

/// "XXXXXXXX,XXXXXXXX" or "XXXX,XXXX" as fractions of a turn.
fn parse_pair(b: &[u8]) -> Option<[f64; 2]> {
    let s = std::str::from_utf8(b).ok()?;
    let (a, c) = s.split_once(',')?;
    let f = |h: &str| {
        u64::from_str_radix(h, 16)
            .ok()
            .map(|v| v as f64 / (1u64 << (4 * h.len().min(8))) as f64)
    };
    Some([f(a)?, f(c)?])
}

fn turn_diff_arcsec(from: f64, to: f64) -> f64 {
    let mut d = to - from;
    d -= d.round();
    d * 1_296_000.0
}

pub fn model_name(code: u8) -> &'static str {
    match code {
        1 => "GPS Series",
        3 => "i-Series",
        4 => "i-Series SE",
        5 => "CGE",
        6 => "Advanced GT",
        7 => "SLT",
        9 => "CPC",
        10 => "GT",
        11 => "4/5 SE",
        12 => "6/8 SE",
        14 => "CGEM",
        16 => "SkyProdigy",
        17 => "CPC Deluxe",
        20 => "AVX",
        22 => "Evolution",
        23 => "CGX",
        24 => "CGX-L",
        25 => "AstroFi",
        _ => "not in this tool's list",
    }
}

impl<'a, L: Link, C: Console> Probe<'a, L, C> {
    pub fn new(mut link: L, con: &'a mut C, rep: &'a mut Report, abort: &'a AtomicBool) -> Self {
        let start_ms = link.now_ms();
        Probe {
            link,
            con,
            rep,
            abort,
            start_ms,
            summary: Vec::new(),
            moved: false,
            start_pos: None,
        }
    }

    fn say(&mut self, s: &str) {
        self.con.say(s);
    }

    /// Screen and report.
    fn note(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.con.say(&s);
        self.rep.line(s);
    }

    fn finding(&mut self, s: impl Into<String>) {
        let s = s.into();
        self.summary.push(s.clone());
        self.note(s);
    }

    /// Sends one command and reads `len` bytes and the closing '#'. A position reply is not written to the file (`secret`):
    /// an aligned mount's altitude together with the time would give away where on Earth the telescope is.
    fn command(&mut self, label: &str, bytes: &[u8], len: usize, secret: bool) -> (Reply, u64) {
        self.link.discard_input();
        let t0 = self.link.now_ms();
        let mut got: Vec<u8> = Vec::new();
        let mut reply = Reply::Silent;
        if let Err(e) = self.link.send(bytes) {
            self.rep
                .line(format!("  {label}: could not send: {:?}", e.kind()));
        } else {
            let passthrough = bytes.first() == Some(&b'P');
            let mut deadline = t0 + REPLY_TIMEOUT_MS;
            let mut buf = [0u8; 64];
            let mut lingering = false;
            loop {
                match self.link.recv(&mut buf) {
                    Ok(n) => got.extend_from_slice(&buf[..n]),
                    Err(e) => {
                        self.rep
                            .line(format!("  {label}: could not read: {:?}", e.kind()));
                        break;
                    }
                }
                let now = self.link.now_ms();
                // positions are binary and may hold '#', so the length decides, not the first '#'
                if got.len() > len + 1 && passthrough {
                    reply = Reply::Refused;
                    break;
                }
                if got.len() > len && got[len] == b'#' {
                    if !passthrough {
                        reply = Reply::Ok(got[..len].to_vec());
                        break;
                    }
                    // a refusal can look like success if its extra byte is '#': give a second '#' time to arrive
                    if !lingering {
                        lingering = true;
                        deadline = now + 200;
                    }
                }
                if now >= deadline {
                    if lingering {
                        reply = Reply::Ok(got[..len].to_vec());
                    } else if passthrough && got.len() == len + 1 {
                        reply = Reply::Refused;
                    }
                    break;
                }
            }
        }
        let ms = self.link.now_ms().saturating_sub(t0);
        let at = t0.saturating_sub(self.start_ms);
        let shown = if secret && !got.is_empty() {
            format!("({} bytes, position, not recorded)", got.len())
        } else {
            hex(&got)
        };
        let verdict = match &reply {
            Reply::Ok(_) => "ok",
            Reply::Refused => "REFUSED (the motor did not answer)",
            Reply::Silent => "NO ANSWER",
        };
        self.rep.line(format!(
            "  [{at:>7} ms] {label:<28} sent {:<24} got {shown}  {verdict}, {ms} ms",
            hex(bytes)
        ));
        (reply, ms)
    }

    /// The harmless echo that tells a Celestron hand control from anything else on a serial port.
    pub fn answers_echo(&mut self) -> bool {
        for _ in 0..2 {
            if self
                .command("echo (is this a hand control?)", b"KU", 1, false)
                .0
                == Reply::Ok(vec![b'U'])
            {
                return true;
            }
        }
        false
    }

    fn motor_position(&mut self, axis: u8) -> Option<u32> {
        let (r, _) = self.command("motor position", &query(axis, 0x01, 3), 3, true);
        r.ok().map(|b| u32::from_be_bytes([0, b[0], b[1], b[2]]))
    }

    fn positions(&mut self) -> Option<[u32; 2]> {
        Some([self.motor_position(AZ)?, self.motor_position(ALT)?])
    }

    fn pair(&mut self, label: &str, cmd: u8, len: usize, secret: bool) -> (Option<[f64; 2]>, u64) {
        let (r, ms) = self.command(label, &[cmd], len, secret);
        (r.ok().and_then(parse_pair), ms)
    }

    pub fn identify(&mut self) {
        self.note("");
        self.note("--- What is connected ---");
        match self.command("hand control version", b"V", 2, false).0.ok() {
            Some(v) => self.finding(format!("Hand control version: {}.{:02}", v[0], v[1])),
            None => self.finding("Hand control version: no answer"),
        }
        match self.command("model", b"m", 1, false).0.ok() {
            Some(v) => self.finding(format!("Model: {} (code {})", model_name(v[0]), v[0])),
            None => self.finding("Model: no answer"),
        }
        for (axis, name) in AXES {
            match self
                .command("motor firmware version", &query(axis, 0xFE, 2), 2, false)
                .0
                .ok()
            {
                Some(v) => self.finding(format!("Motor firmware, {name}: {}.{:02}", v[0], v[1])),
                None => self.finding(format!("Motor firmware, {name}: no answer")),
            }
        }
        match self.command("alignment complete?", b"J", 1, false).0.ok() {
            Some(v) => self.finding(format!(
                "Aligned: {}",
                if v[0] == 0 || v[0] == b'0' {
                    "no"
                } else {
                    "yes"
                }
            )),
            None => self.finding("Aligned: no answer"),
        }
        match self.command("Go to in progress?", b"L", 1, false).0.ok() {
            Some(v) => self.finding(format!(
                "Go to in progress: {}",
                if v[0] == b'0' { "no" } else { "yes" }
            )),
            None => self.finding("Go to in progress: no answer"),
        }
        match self.command("tracking mode", b"t", 1, false).0.ok() {
            Some(v) => {
                let n = match v[0] {
                    0 => "off",
                    1 => "alt-az",
                    2 => "EQ north",
                    3 => "EQ south",
                    _ => "unknown",
                };
                self.finding(format!("Tracking mode: {n} (value {})", v[0]))
            }
            None => self.finding("Tracking mode: no answer"),
        }
    }

    pub fn read_positions(&mut self) {
        self.note("");
        self.note("--- Reading the position (10 times each, a few seconds) ---");
        // (name, command, reply length, not recorded)
        let kinds: [(&str, u8, usize, bool); 4] = [
            ("RA/Dec precise (e)", b'e', 17, false),
            ("RA/Dec short (E)", b'E', 9, false),
            ("Az/Alt precise (z)", b'z', 17, true),
            ("Az/Alt short (Z)", b'Z', 9, true),
        ];
        for (name, cmd, len, secret) in kinds {
            let mut times = Vec::new();
            let mut first = None;
            let mut last = None;
            for _ in 0..10 {
                if self.abort.load(Ordering::SeqCst) {
                    return;
                }
                let (p, ms) = self.pair(name, cmd, len, secret);
                if p.is_none() {
                    break;
                }
                first = first.or(p);
                last = p;
                times.push(ms);
            }
            self.timing(
                name,
                times,
                first
                    .zip(last)
                    .map(|(a, b)| [turn_diff_arcsec(a[0], b[0]), turn_diff_arcsec(a[1], b[1])]),
            );
        }
        let mut times = Vec::new();
        let mut first = None;
        let mut last = None;
        for _ in 0..10 {
            let t0 = self.link.now_ms();
            let Some(p) = self.positions() else { break };
            times.push((self.link.now_ms() - t0) / 2);
            first = first.or(Some(p));
            last = Some(p);
        }
        let drift = first.zip(last).map(|(a, b): ([u32; 2], [u32; 2])| {
            [
                counts_between(a[0], b[0]) as f64 * ARCSEC_PER_COUNT,
                counts_between(a[1], b[1]) as f64 * ARCSEC_PER_COUNT,
            ]
        });
        self.timing("motor positions", times, drift);
    }

    fn timing(&mut self, name: &str, mut times: Vec<u64>, change: Option<[f64; 2]>) {
        if times.is_empty() {
            self.finding(format!("{name}: no usable answer"));
            return;
        }
        times.sort_unstable();
        let c = change
            .map(|c| format!(", change over the reads {:+.1}\" / {:+.1}\"", c[0], c[1]))
            .unwrap_or_default();
        self.finding(format!(
            "{name}: {} reads, {} / {} / {} ms (fastest / middle / slowest){c}",
            times.len(),
            times[0],
            times[times.len() / 2],
            times[times.len() - 1]
        ));
    }

    /// Questions to the motor controllers that move nothing.
    pub fn read_motor_extras(&mut self) {
        self.note("");
        self.note("--- Asking the motors about guiding and backlash (nothing moves) ---");
        let asks = [
            (0x13, "slew finished?"),
            (0x27, "guide pulse active?"),
            (0x47, "autoguide rate"),
            (0x40, "backlash positive"),
            (0x41, "backlash negative"),
        ];
        for (axis, name) in AXES {
            for (msg, what) in asks {
                match self.command(what, &query(axis, msg, 1), 1, false).0 {
                    Reply::Ok(v) => {
                        self.finding(format!("{name}, {what}: answers, value {}", v[0]))
                    }
                    Reply::Refused => {
                        self.finding(format!("{name}, {what}: not supported (refused)"))
                    }
                    Reply::Silent => self.finding(format!("{name}, {what}: no answer")),
                }
            }
        }
    }

    // ---- movement ----

    fn check_abort(&self) -> Result<(), Halt> {
        if self.abort.load(Ordering::SeqCst) {
            Err(Halt::Interrupted)
        } else {
            Ok(())
        }
    }

    fn wait(&mut self, ms: u64) -> Result<(), Halt> {
        let end = self.link.now_ms() + ms;
        loop {
            self.check_abort()?;
            let now = self.link.now_ms();
            if now >= end {
                return Ok(());
            }
            self.link.sleep_ms((end - now).min(50));
        }
    }

    /// Before every movement command: not interrupted, and nobody else is running a Go to.
    fn may_move(&mut self) -> Result<(), Halt> {
        self.check_abort()?;
        match self.command("Go to in progress?", b"L", 1, false).0.ok() {
            Some([b'0']) => Ok(()),
            Some(_) => Err(Halt::Unsafe("the mount is doing a Go to".into())),
            None => Err(Halt::Unsafe("the hand control stopped answering".into())),
        }
    }

    fn send_move(&mut self, label: &str, bytes: &[u8]) -> Result<Reply, Halt> {
        self.may_move()?;
        // set before sending: a command that was sent but not answered may still have moved the mount
        self.moved = true;
        Ok(self.command(label, bytes, 0, false).0)
    }

    /// The runaway check counts from the next reading: tracking over a whole run would add up to more than the limit.
    fn new_reference(&mut self) {
        self.start_pos = None;
    }

    /// The motor positions, checked against how far the tests may have taken them.
    fn measure(&mut self) -> Result<[u32; 2], Halt> {
        let p = self
            .positions()
            .ok_or_else(|| Halt::Unsafe("the motor position can no longer be read".into()))?;
        let s = *self.start_pos.get_or_insert(p);
        for i in 0..2 {
            if counts_between(s[i], p[i]).abs() > RUNAWAY_COUNTS {
                return Err(Halt::Unsafe("an axis moved more than 1 degree".into()));
            }
        }
        Ok(p)
    }

    /// How fast the two axes move by themselves (tracking), counts per second.
    fn drift(&mut self, ms: u64) -> Result<[f64; 2], Halt> {
        self.new_reference();
        let t0 = self.link.now_ms();
        let a = self.measure()?;
        self.wait(ms)?;
        let t1 = self.link.now_ms();
        let b = self.measure()?;
        let s = (t1 - t0).max(1) as f64 / 1000.0;
        Ok([
            counts_between(a[0], b[0]) as f64 / s,
            counts_between(a[1], b[1]) as f64 / s,
        ])
    }

    /// Movement of one axis between two readings with the tracking drift taken out, arcseconds.
    fn net(from: u32, to: u32, drift: f64, ms: u64) -> f64 {
        (counts_between(from, to) as f64 - drift * ms as f64 / 1000.0) * ARCSEC_PER_COUNT
    }

    /// One guide pulse. Returns what the motor answered and whether it ever reported the pulse as running.
    fn pulse(&mut self, axis: u8, percent: i8, ticks: u8) -> Result<(Reply, bool), Halt> {
        let r = self.send_move("guide pulse", &guide_pulse(axis, percent, ticks))?;
        if !matches!(r, Reply::Ok(_)) {
            return Ok((r, false));
        }
        let length = u64::from(ticks) * 10;
        let end = self.link.now_ms() + length + 500;
        let mut active = false;
        while self.link.now_ms() < end {
            self.check_abort()?;
            let q = self
                .command("guide pulse active?", &query(axis, 0x27, 1), 1, false)
                .0;
            match q.ok() {
                Some(v) if v[0] != 0 => active = true,
                Some(_) if active => break,
                _ => {}
            }
            self.wait(100)?;
        }
        // whatever it reported, let the whole pulse pass
        let rest = end.saturating_sub(self.link.now_ms());
        self.wait(rest)?;
        Ok((r, active))
    }

    fn guide_tests(&mut self) -> Result<(), Halt> {
        self.note("");
        self.note("--- Tiny guide pulses (0.5 s at half sidereal speed: far too small to see) ---");
        let drift = self.drift(3000)?;
        self.finding(format!(
            "Movement while doing nothing (tracking): {:+.1}\"/s azimuth, {:+.1}\"/s altitude",
            drift[0] * ARCSEC_PER_COUNT,
            drift[1] * ARCSEC_PER_COUNT
        ));
        let mut accepted = [false; 2];
        for (i, (axis, name)) in AXES.into_iter().enumerate() {
            for percent in [PULSE_PERCENT, -PULSE_PERCENT] {
                self.new_reference();
                let t0 = self.link.now_ms();
                let a = self.measure()?;
                let (r, active) = self.pulse(axis, percent, TINY_TICKS)?;
                let t1 = self.link.now_ms();
                let b = self.measure()?;
                let moved = Self::net(a[i], b[i], drift[i], t1 - t0);
                let answer = match r {
                    Reply::Ok(_) => "ACCEPTED",
                    Reply::Refused => "REFUSED",
                    Reply::Silent => "NO ANSWER",
                };
                accepted[i] |= matches!(r, Reply::Ok(_));
                self.finding(format!(
                    "Tiny pulse {name} {percent:+}%: {answer}, reported running: {}, position moved {moved:+.1}\" (expected about {:+.1}\")",
                    if active { "yes" } else { "no" },
                    f64::from(percent) / 100.0 * 15.04 * f64::from(TINY_TICKS) / 100.0
                ));
            }
        }

        for (i, (axis, name)) in AXES.into_iter().enumerate() {
            if !accepted[i] {
                self.finding(format!(
                    "Longer series {name}: skipped, the tiny pulse was not accepted"
                ));
                continue;
            }
            self.note("");
            self.note(format!(
                "--- {SERIES_PULSES} pulses of 2 s one way, then {SERIES_PULSES} back: {name} ---"
            ));
            for percent in [PULSE_PERCENT, -PULSE_PERCENT] {
                let t0 = self.link.now_ms();
                let a = self.measure()?;
                self.new_reference();
                self.measure()?;
                let za = self.pair("Az/Alt precise (z)", b'z', 17, true).0;
                let mut all_ok = true;
                let mut ever_active = false;
                for _ in 0..SERIES_PULSES {
                    let (r, active) = self.pulse(axis, percent, SERIES_TICKS)?;
                    ever_active |= active;
                    self.measure()?;
                    if !matches!(r, Reply::Ok(_)) {
                        all_ok = false;
                        break;
                    }
                }
                let t1 = self.link.now_ms();
                let b = self.measure()?;
                let zb = self.pair("Az/Alt precise (z)", b'z', 17, true).0;
                let moved = Self::net(a[i], b[i], drift[i], t1 - t0);
                let shown = za
                    .zip(zb)
                    .map(|(x, y)| format!("{:+.1}\"", turn_diff_arcsec(x[i], y[i])))
                    .unwrap_or_else(|| "not read".into());
                let expected = f64::from(percent) / 100.0 * 15.04 * f64::from(SERIES_TICKS) / 100.0
                    * f64::from(SERIES_PULSES);
                self.finding(format!(
                    "Series {name} {percent:+}%: {}, reported running: {}, motor moved {moved:+.1}\" (expected about {expected:+.0}\"), hand control's Az/Alt changed {shown} (includes tracking)",
                    if all_ok { "all accepted" } else { "one was refused" },
                    if ever_active { "yes" } else { "no" },
                ));
            }
        }
        Ok(())
    }

    fn nudge_tests(&mut self) -> Result<(), Halt> {
        self.note("");
        self.note("--- Short variable-speed nudge (1 s, then stop) ---");
        let drift = self.drift(3000)?;
        for (i, (axis, name)) in AXES.into_iter().enumerate() {
            for positive in [true, false] {
                self.new_reference();
                let t0 = self.link.now_ms();
                let a = self.measure()?;
                let r = self.send_move(
                    "variable rate start",
                    &variable_rate(axis, positive, NUDGE_ARCSEC_PER_S),
                )?;
                self.wait(NUDGE_MS)?;
                // the stop goes out whatever the start answered
                let stop = self
                    .command(
                        "variable rate STOP",
                        &variable_rate(axis, positive, 0),
                        0,
                        false,
                    )
                    .0;
                if !matches!(stop, Reply::Ok(_)) {
                    return Err(Halt::Unsafe("a stop was not acknowledged".into()));
                }
                self.wait(1500)?;
                let b = self.measure()?;
                let t1 = self.link.now_ms();
                let sign = if positive { '+' } else { '-' };
                let answer = match r {
                    Reply::Ok(_) => "ACCEPTED",
                    Reply::Refused => "REFUSED",
                    Reply::Silent => "NO ANSWER",
                };
                self.finding(format!(
                    "Nudge {name} {sign}{NUDGE_ARCSEC_PER_S}\"/s: {answer}, position moved {:+.1}\" (about {sign}{NUDGE_ARCSEC_PER_S}\" expected; tracking may distort this)",
                    Self::net(a[i], b[i], drift[i], t1 - t0)
                ));
            }
        }
        self.note("Checking whether tracking carries on by itself after the stop (40 seconds)...");
        let soon = self.drift(5000)?;
        self.wait(30_000)?;
        let later = self.drift(5000)?;
        for (label, d) in [
            ("before the nudge", drift),
            ("just after", soon),
            ("half a minute later", later),
        ] {
            self.finding(format!(
                "Tracking motion {label}: {:+.1}\"/s azimuth, {:+.1}\"/s altitude",
                d[0] * ARCSEC_PER_COUNT,
                d[1] * ARCSEC_PER_COUNT
            ));
        }
        Ok(())
    }

    /// Stops both motors, if anything was asked to move. Safe to call again.
    pub fn stop_all(&mut self) {
        if !self.moved {
            return;
        }
        // both variable-rate stops first, and nothing printed before them: a paused window must not delay a stop
        let stops = [
            variable_rate(AZ, true, 0),
            variable_rate(ALT, true, 0),
            fixed_rate_stop(AZ),
            fixed_rate_stop(ALT),
        ];
        let mut ok = true;
        for stop in stops {
            ok &= (0..3).any(|_| matches!(self.command("STOP", &stop, 0, false).0, Reply::Ok(_)));
        }
        self.moved = false;
        if ok {
            self.finding("Stop sent to both motors and acknowledged.");
        } else {
            self.finding("WARNING: a stop was NOT acknowledged. If the telescope is moving, SWITCH THE MOUNT OFF.");
        }
    }

    fn confirmed(&mut self, word: &str) -> bool {
        self.say(&format!(
            "Type {word} (capital letters) and press Enter to go on, or just press Enter to skip:"
        ));
        let yes = self.con.ask().is_some_and(|a| a.trim() == word);
        self.rep.line(format!(
            "The person {} {word}.",
            if yes { "typed" } else { "did not type" }
        ));
        yes && !self.abort.load(Ordering::SeqCst)
    }

    pub fn movement(&mut self) {
        self.note("");
        self.note("=== MOVEMENT TESTS: THE TELESCOPE WILL MOVE A LITTLE ===");
        for line in [
            "  * SUN: if the telescope could point anywhere near the Sun, it must have a proper full-aperture solar filter",
            "    on the front, and the finder covered. Safest: do this indoors or at night.",
            "  * Keep a hand on the mount's power switch. If it keeps moving, or moves in a way you did not expect, SWITCH IT OFF.",
            "  * Do not touch the hand control or unplug the cable while it runs. Ctrl+C stops the test.",
            "  * Afterwards the mount may no longer be tracking. Switch it off and on (or align again) before real use.",
        ] {
            self.note(line);
        }
        if self.positions().is_none() {
            self.finding("Movement tests: skipped, the motor position cannot be read, so a move could not be checked");
            return;
        }
        if !self.confirmed("MOVE") {
            self.finding("Movement tests: not run (not confirmed)");
            return;
        }
        let mut r = self.guide_tests();
        if r.is_ok() {
            self.note("");
            self.note("Last test: one second of movement at a slow speed on each axis. You may hear the motors.");
            if self.confirmed("NUDGE") {
                r = self.nudge_tests();
            } else {
                self.finding("Variable-speed nudge: not run (not confirmed)");
            }
        }
        match r {
            Ok(()) => {}
            Err(Halt::Interrupted) => self.finding("Movement tests: interrupted by the person"),
            Err(Halt::Unsafe(why)) => self.finding(format!("Movement tests: stopped early, {why}")),
        }
        self.stop_all();
    }

    pub fn summary(&mut self) {
        self.rep.line("");
        self.rep.line("=== SUMMARY ===");
        for s in std::mem::take(&mut self.summary) {
            self.rep.line(format!("* {s}"));
        }
    }

    /// Everything, for a hand control that already answered the echo.
    pub fn run(&mut self) {
        self.identify();
        self.read_positions();
        self.read_motor_extras();
        if !self.abort.load(Ordering::SeqCst) {
            self.movement();
        }
        self.summary();
    }
}

impl<L: Link, C: Console> Drop for Probe<'_, L, C> {
    /// The last line of defence: a panic or an early return still stops the motors.
    fn drop(&mut self) {
        self.stop_all();
    }
}

#[cfg(test)]
mod tests;
