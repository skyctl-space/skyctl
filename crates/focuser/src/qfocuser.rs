//! The QHY Q-Focuser (Standard and High Precision) over its USB serial port: ADR 0055, stage B. **Never run on a real focuser.** Written from INDI's `indi_qhy_focuser`
//! (knowledge of the protocol only, as the research of 2026-12-14 read it; the code is ours). Mock-port tested.
//!
//! The protocol: JSON objects, one per request, `{"cmd_id":N, ...}`: 1 the version, 2 a relative move (`dir`, `step`), 3 abort, 4 temperatures, 5 the position, 6 an absolute
//! move (`tar`), 7 the direction (`rev`), 11 call the current position `init_val`, 13 speed, 16 hold current, 19 PDN mode. A reply is one JSON object, read up to its closing
//! `}`, with `idx` (the command it answers) and the values: `version` and `bv` (the firmware and the board), `pos`, and the temperatures `o_t` (outside), `c_t` (chip) and `c_r`.
//!
//! **Not confirmed (no one has run this):** the baud rate (9600 is INDI's serial default and is assumed), the USB ids (not known: any device of QHY's vendor id 1618 or with `qhy`
//! in its `/dev/serial/by-id` name is offered), the name of the position field (`pos`), the unit of the temperature (taken as thousandths of a degree when the number is above 150),
//! how far it can travel (1,000,000 steps is assumed), and that it has no way of saying it is moving (the driver says it moves until the position equals the target, or has not
//! changed for 2 s). It has no backlash or beep setting in this protocol. Overrides for the service's environment: `SKYCTL_QHY_FOCUSER_PORT` (ports, comma separated),
//! `SKYCTL_QHY_FOCUSER_USB_IDS` (`vendor:product` in hex, `*` for any product) and `SKYCTL_QHY_FOCUSER_BAUD`.
//!
//! Every read waits at most the port's timeout (ADR 0052).

use skyctl_core::serial::{parse_usb_ids, usb_serial_ports, Line};
use skyctl_core::{Error, Focuser, FocuserDriver, FocuserInfo, FocuserSettings, FocuserState, Result};
use serde_json::{json, Value};
use std::time::{Duration, Instant};

const DRIVER: &str = "qhy-focuser";
/// UNCONFIRMED: INDI's default serial speed. Override with `SKYCTL_QHY_FOCUSER_BAUD`.
const DEFAULT_BAUD: u32 = 9_600;
/// UNCONFIRMED: no one has seen the focuser's USB ids. A device of QHY's own vendor id is assumed to be one (any product); a port whose by-id name has `qhy` in it is offered
/// too. Add the real ones with `SKYCTL_QHY_FOCUSER_USB_IDS`.
const USB_IDS: [(u16, Option<u16>); 1] = [(0x1618, None)];
const NAME_NEEDLES: [&str; 1] = ["qhy"];
/// ASSUMED: the furthest position a command can name.
const HARDWARE_MAX: u32 = 1_000_000;
const REPLY_TIMEOUT: Duration = Duration::from_millis(1_500);
/// A move whose position has not changed for this long is taken as over.
const STALL: Duration = Duration::from_secs(2);
/// The longest reply read before giving up.
const MAX_REPLY: usize = 512;

pub struct QFocuser<L: Line> {
    port: L,
    version: String,
    /// The position it was sent to, while it is thought to be moving.
    target: Option<u32>,
    last_pos: Option<u32>,
    last_change: Instant,
    settings: FocuserSettings,
}

/// Sends `{"cmd_id":id,...}` and, with `reply`, reads the JSON object that answers it (up to its closing brace).
fn talk<L: Line>(port: &mut L, body: Value, reply: bool) -> Result<Value> {
    port.discard();
    port.set_timeout(REPLY_TIMEOUT);
    let text = body.to_string();
    port.write_all(text.as_bytes()).map_err(|e| Error::Focuser(format!("write {text}: {e}")))?;
    if !reply {
        return Ok(Value::Null);
    }
    let mut buf = Vec::new();
    let mut depth = 0i32;
    loop {
        let mut b = [0u8; 1];
        port.read_exact(&mut b).map_err(|e| Error::Focuser(format!("{text}: no answer ({e})")))?;
        match b[0] {
            b'{' => depth += 1,
            b'}' => depth -= 1,
            _ => {}
        }
        if depth > 0 || b[0] == b'}' {
            buf.push(b[0]);
        }
        if buf.len() > MAX_REPLY {
            return Err(Error::Focuser("answer too long".into()));
        }
        if depth <= 0 && !buf.is_empty() {
            break;
        }
    }
    serde_json::from_slice(&buf).map_err(|e| Error::Focuser(format!("{text}: the answer {:?} is not JSON ({e})", String::from_utf8_lossy(&buf))))
}

fn number(v: &Value, key: &str) -> Option<f64> {
    match v.get(key)? {
        Value::Number(n) => n.as_f64(),
        Value::String(s) => s.trim().parse().ok(),
        _ => None,
    }
}

/// A temperature the device gives: degrees, or thousandths of a degree (assumed when it is above 150).
fn degrees(raw: f64) -> Option<f64> {
    let t = if raw.abs() > 150.0 { raw / 1000.0 } else { raw };
    (-100.0..100.0).contains(&t).then_some(t)
}

impl<L: Line> QFocuser<L> {
    /// Asks for the version (`cmd_id` 1); a Q-Focuser answers with its `version`. Nothing moves.
    pub fn new(mut port: L, _path: &str) -> Result<Self> {
        let r = talk(&mut port, json!({ "cmd_id": 1 }), true).map_err(|e| Error::Focuser(format!("{e}: is this the Q-Focuser's serial port?")))?;
        let version = match r.get("version") {
            Some(Value::String(s)) => s.clone(),
            Some(v) => v.to_string(),
            None => return Err(Error::Focuser(format!("a Q-Focuser answers cmd_id 1 with its version, this answered {r}"))),
        };
        Ok(QFocuser {
            port,
            version,
            target: None,
            last_pos: None,
            last_change: Instant::now(),
            settings: FocuserSettings { max_step: HARDWARE_MAX, backlash: 0, reverse: false, beep: false },
        })
    }

    fn position(&mut self) -> Result<u32> {
        let r = talk(&mut self.port, json!({ "cmd_id": 5 }), true)?;
        number(&r, "pos").filter(|p| *p >= 0.0).map(|p| p as u32).ok_or_else(|| Error::Focuser(format!("cmd_id 5 answered {r}, expected a pos")))
    }
}

impl<L: Line> Focuser for QFocuser<L> {
    fn name(&self) -> String { "QHY Q-Focuser".into() }

    fn firmware(&self) -> Option<String> { Some(self.version.clone()) }

    fn hardware_max_step(&self) -> u32 { HARDWARE_MAX }

    /// The position (`cmd_id` 5) and the outside temperature (`cmd_id` 4, `o_t`). It moves until the position is the target, or has not changed for 2 s (the protocol has no
    /// moving flag).
    fn state(&mut self) -> Result<FocuserState> {
        let pos = self.position()?;
        if self.last_pos != Some(pos) {
            self.last_pos = Some(pos);
            self.last_change = Instant::now();
        }
        if let Some(t) = self.target {
            if pos == t || self.last_change.elapsed() >= STALL {
                self.target = None;
            }
        }
        let temperature_c = talk(&mut self.port, json!({ "cmd_id": 4 }), true).ok().and_then(|r| number(&r, "o_t")).and_then(degrees);
        Ok(FocuserState { position: pos, moving: self.target.is_some(), hand_control: false, temperature_c })
    }

    /// `cmd_id` 6 with `tar`: starts the move and returns at once.
    fn move_to(&mut self, step: u32) -> Result<()> {
        if step > self.settings.max_step.min(HARDWARE_MAX) {
            return Err(Error::Focuser(format!("{step} is beyond the focuser's maximum of {}", self.settings.max_step)));
        }
        talk(&mut self.port, json!({ "cmd_id": 6, "tar": step }), true)?;
        self.target = Some(step);
        self.last_change = Instant::now();
        Ok(())
    }

    /// `cmd_id` 3.
    fn halt(&mut self) -> Result<()> {
        talk(&mut self.port, json!({ "cmd_id": 3 }), true)?;
        self.target = None;
        Ok(())
    }

    fn settings(&mut self) -> Result<FocuserSettings> { Ok(self.settings) }

    /// The direction is `cmd_id` 7 (`rev`). The maximum is a limit the app keeps. The protocol has no backlash and no beep: a request for one is refused rather than ignored.
    fn set_settings(&mut self, s: &FocuserSettings) -> Result<()> {
        if s.max_step == 0 || s.max_step > HARDWARE_MAX {
            return Err(Error::Focuser(format!("the maximum must be between 1 and {HARDWARE_MAX}")));
        }
        if s.backlash != 0 {
            return Err(Error::Unsupported("a backlash setting on the Q-Focuser (its protocol has none)".into()));
        }
        if s.beep {
            return Err(Error::Unsupported("a beep on the Q-Focuser".into()));
        }
        if s.reverse != self.settings.reverse {
            talk(&mut self.port, json!({ "cmd_id": 7, "rev": u8::from(s.reverse) }), true)?;
        }
        self.settings = *s;
        Ok(())
    }

    /// `cmd_id` 11 with `init_val`: the position it is at now is called this.
    fn set_position(&mut self, position: u32) -> Result<()> {
        talk(&mut self.port, json!({ "cmd_id": 11, "init_val": position }), true)?;
        self.last_pos = Some(position);
        self.target = None;
        Ok(())
    }
}

/// The ports to offer: those named in `SKYCTL_QHY_FOCUSER_PORT`, and the serial ports that look like QHY's.
pub fn candidate_ports() -> Vec<(String, String)> {
    ports_from(
        std::env::var("SKYCTL_QHY_FOCUSER_PORT").ok().as_deref(),
        std::env::var("SKYCTL_QHY_FOCUSER_USB_IDS").ok().as_deref(),
        std::path::Path::new("/dev/serial/by-id"),
        std::path::Path::new("/sys/class/tty"),
    )
}

pub(crate) fn ports_from(explicit: Option<&str>, ids_env: Option<&str>, by_id: &std::path::Path, sys_tty: &std::path::Path) -> Vec<(String, String)> {
    let mut ids: Vec<(u16, Option<u16>)> = USB_IDS.to_vec();
    ids.extend(ids_env.map(parse_usb_ids).unwrap_or_default());
    let mut out: Vec<(String, String)> = explicit
        .unwrap_or("")
        .split(|c: char| c == ',' || c.is_whitespace())
        .filter(|p| !p.trim().is_empty())
        .map(|p| (p.trim().to_string(), p.trim().rsplit('/').next().unwrap_or(p).to_string()))
        .collect();
    for (path, label) in usb_serial_ports(by_id, sys_tty, &NAME_NEEDLES, &ids) {
        if !out.iter().any(|(p, _)| *p == path) {
            out.push((path, label));
        }
    }
    out
}

fn baud() -> u32 {
    std::env::var("SKYCTL_QHY_FOCUSER_BAUD").ok().and_then(|v| v.trim().parse().ok()).filter(|b| *b > 0).unwrap_or(DEFAULT_BAUD)
}

pub struct QFocuserDriver;

impl FocuserDriver for QFocuserDriver {
    fn name(&self) -> &'static str { DRIVER }

    /// Lists the serial ports that could be the focuser, without opening them: it is confirmed (`cmd_id` 1) when it is opened.
    fn enumerate(&self) -> Result<Vec<FocuserInfo>> {
        Ok(candidate_ports()
            .into_iter()
            .map(|(path, label)| FocuserInfo { driver: DRIVER.into(), id: path, name: format!("QHY Q-Focuser ({label})") })
            .collect())
    }

    fn open(&self, id: &str) -> Result<Box<dyn Focuser>> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let id = &*skyctl_core::serial::resolve(id);
        let port = skyctl_core::serial::open_simple(id, baud(), REPLY_TIMEOUT).map_err(|e| Error::Focuser(format!("opening {id}: {e}")))?;
        Ok(Box::new(QFocuser::new(port, id)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};

    /// A scripted device: each request written is answered by the next reply of `replies` (none for a request that has no reply left).
    struct Mock {
        written: Vec<String>,
        replies: VecDeque<String>,
        out: VecDeque<u8>,
    }
    impl Mock {
        fn new(replies: &[&str]) -> Mock {
            Mock { written: vec![], replies: replies.iter().map(|s| s.to_string()).collect(), out: VecDeque::new() }
        }
    }
    impl Line for Mock {
        fn discard(&mut self) { self.out.clear(); }
    }
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            match self.out.pop_front() {
                Some(b) => { buf[0] = b; Ok(1) }
                None => Err(std::io::ErrorKind::TimedOut.into()),
            }
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.written.push(String::from_utf8_lossy(b).to_string());
            if let Some(r) = self.replies.pop_front() {
                self.out.extend(r.bytes());
            }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    const VERSION: &str = r#"{"idx":1,"version":"20230626","bv":"2.0"}"#;

    fn focuser(extra: &[&str]) -> QFocuser<Mock> {
        let mut r = vec![VERSION];
        r.extend_from_slice(extra);
        QFocuser::new(Mock::new(&r), "mock").unwrap()
    }

    #[test]
    fn the_handshake_asks_the_version_and_moves_nothing() {
        let f = focuser(&[]);
        assert_eq!(f.port.written, [r#"{"cmd_id":1}"#]);
        assert_eq!((f.name().as_str(), f.firmware().as_deref(), f.hardware_max_step()), ("QHY Q-Focuser", Some("20230626"), 1_000_000));
    }

    #[test]
    fn a_port_that_is_not_the_focuser_says_so() {
        let e = QFocuser::new(Mock::new(&[]), "mock").err().expect("silent").to_string();
        assert!(e.contains("Q-Focuser's serial port"), "{e}");
        let e = QFocuser::new(Mock::new(&["{\"idx\":9}"]), "mock").err().expect("no version").to_string();
        assert!(e.contains("answers cmd_id 1 with its version"), "{e}");
        let e = QFocuser::new(Mock::new(&["OK#"]), "mock").err().expect("no json").to_string();
        assert!(e.contains("Q-Focuser's serial port"), "{e}");
    }

    #[test]
    fn the_state_is_the_position_the_temperature_and_whether_it_still_moves() {
        let mut f = focuser(&[r#"{"idx":6}"#, r#"{"idx":5,"pos":1000}"#, r#"{"idx":4,"o_t":12500,"c_t":30000,"c_r":12000}"#, r#"{"idx":5,"pos":2000}"#, r#"{"idx":4,"o_t":12.5}"#]);
        f.move_to(2000).unwrap();
        assert_eq!(f.port.written.last().unwrap(), r#"{"cmd_id":6,"tar":2000}"#);
        let s = f.state().unwrap();
        assert_eq!((s.position, s.moving, s.temperature_c), (1000, true, Some(12.5)), "thousandths of a degree are read as degrees");
        let s = f.state().unwrap();
        assert_eq!((s.position, s.moving, s.temperature_c), (2000, false, Some(12.5)), "arrived");
    }

    #[test]
    fn a_move_whose_position_stops_changing_is_over_and_a_halt_stops_it() {
        let mut f = focuser(&[r#"{"idx":6}"#, r#"{"idx":5,"pos":500}"#, r#"{"idx":4}"#]);
        f.move_to(5000).unwrap();
        // not at the target and not changed for longer than the stall time: taken as over
        f.last_change = Instant::now() - STALL - Duration::from_millis(1);
        f.last_pos = Some(500);
        let s = f.state().unwrap();
        assert_eq!((s.position, s.moving, s.temperature_c), (500, false, None));
        // a device that went quiet is an error with a deadline, not a hang
        focuser(&[]).move_to(5000).unwrap_err();
        let mut f = focuser(&[r#"{"idx":6}"#, r#"{"idx":3}"#]);
        f.move_to(5000).unwrap();
        f.halt().unwrap();
        assert_eq!(f.port.written.last().unwrap(), r#"{"cmd_id":3}"#);
    }

    #[test]
    fn the_limits_and_the_settings() {
        let mut f = focuser(&[r#"{"idx":7}"#, r#"{"idx":11}"#]);
        assert!(f.move_to(1_000_001).is_err(), "beyond what a command can name");
        let s = f.settings().unwrap();
        assert_eq!((s.max_step, s.reverse, s.backlash), (1_000_000, false, 0));
        // the direction is sent; the maximum is the app's limit
        f.set_settings(&FocuserSettings { max_step: 50_000, backlash: 0, reverse: true, beep: false }).unwrap();
        assert_eq!(f.port.written.last().unwrap(), r#"{"cmd_id":7,"rev":1}"#);
        assert_eq!(f.settings().unwrap().max_step, 50_000);
        assert!(f.move_to(60_000).is_err(), "beyond the limit that was set");
        // what the protocol cannot do is refused, not ignored
        assert!(matches!(f.set_settings(&FocuserSettings { max_step: 50_000, backlash: 40, reverse: true, beep: false }), Err(Error::Unsupported(_))));
        assert!(matches!(f.set_settings(&FocuserSettings { max_step: 50_000, backlash: 0, reverse: true, beep: true }), Err(Error::Unsupported(_))));
        assert!(f.set_settings(&FocuserSettings { max_step: 0, backlash: 0, reverse: true, beep: false }).is_err());
        f.set_position(12_345).unwrap();
        assert_eq!(f.port.written.last().unwrap(), r#"{"cmd_id":11,"init_val":12345}"#);
    }

    #[test]
    fn replies_are_read_up_to_their_closing_brace_whatever_is_around_them() {
        // noise before the object and a nested object
        let mut f = focuser(&[r#" ..{"idx":5,"pos":"77","extra":{"a":1}}"#, r#"{"idx":4,"o_t":-3.5}"#]);
        let s = f.state().unwrap();
        assert_eq!((s.position, s.temperature_c), (77, Some(-3.5)));
        assert_eq!((degrees(26_000.0), degrees(-5.5), degrees(900_000.0)), (Some(26.0), Some(-5.5), None));
    }

    #[test]
    fn the_ports_come_from_the_environment_the_ids_and_the_names() {
        let none = std::path::Path::new("/nonexistent");
        assert_eq!(ports_from(Some("/dev/ttyACM1"), None, none, none), vec![("/dev/ttyACM1".to_string(), "ttyACM1".to_string())]);
        assert!(ports_from(None, Some("1a86:7523"), none, none).is_empty());
        assert_eq!(USB_IDS, [(0x1618, None)]);
    }
}
