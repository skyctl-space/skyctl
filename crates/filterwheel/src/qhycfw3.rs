//! The QHY CFW3 filter wheel in its USB mode (the wheel has a switch between its serial/4-pin mode, where the camera drives it, and a USB mode, where it is a serial port
//! of its own): ADR 0055, stage B. **Never run on a real wheel.** Written from INDI's `qhycfw3` behaviour (knowledge of the protocol only; the code is ours).
//!
//! The protocol, as known: the wheel sends a greeting byte when the port opens; `VRS` answers 8 characters of firmware version (INDI wants more than 201409);
//! `MXP` answers one character, the number of slots (`F` meaning 16); `NOW` answers the slot it is at, one character counted from 0; writing one character, the slot, turns
//! the wheel, and it writes one character when it arrives (INDI waits up to 30 s for it).
//!
//! **Not confirmed (no one has run this):** the baud rate (9600 is INDI's serial default and is assumed), the USB ids of the wheel (not known: any device of QHY's vendor
//! id 1618 or with `qhy` in its `/dev/serial/by-id` name is offered), the position characters (hex digits of the slot are assumed, as on the camera port), and the greeting
//! byte. All three can be set by the service's environment: `SKYCTL_QHY_CFW3_PORT` (one or more ports, e.g. `/dev/ttyACM0`, comma separated: listed whatever their ids),
//! `SKYCTL_QHY_CFW3_USB_IDS` (`vendor:product` in hex, comma separated, `*` for any product) and `SKYCTL_QHY_CFW3_BAUD`.
//!
//! Every read waits at most the port's timeout (ADR 0052), and a turn is polled with a read of a few milliseconds, so the engine never waits for the 30 s.

use skyctl_core::serial::{parse_usb_ids, usb_serial_ports, Line};
use skyctl_core::{Error, FilterWheel, FilterWheelDriver, FilterWheelInfo, Result};
use std::time::Duration;

const DRIVER: &str = "qhycfw3";
/// UNCONFIRMED: INDI's default serial speed. Override with `SKYCTL_QHY_CFW3_BAUD`.
const DEFAULT_BAUD: u32 = 9_600;
/// UNCONFIRMED: no one has seen this wheel's USB ids. A device of QHY's own vendor id is assumed to be one (any product); a port whose by-id name has `qhy` in it is
/// offered too. Add the real ones with `SKYCTL_QHY_CFW3_USB_IDS`.
const USB_IDS: [(u16, Option<u16>); 1] = [(0x1618, None)];
const NAME_NEEDLES: [&str; 1] = ["qhy"];
/// The firmware INDI asks for: a year and month (YYYYMM) newer than 2014-09.
const MIN_FIRMWARE: u32 = 201_409;
/// How long a question may wait for its answer.
const REPLY_TIMEOUT: Duration = Duration::from_millis(1_500);
/// The wait of one poll for the arrival character while the wheel turns.
const POLL_TIMEOUT: Duration = Duration::from_millis(15);
/// A turn is reported stuck by the engine after this (INDI waits 30 s for the arrival character).
const MOVE_LIMIT: Duration = Duration::from_secs(35);

/// The character for a slot (from 0): its hex digit.
fn slot_char(slot: u32) -> u8 {
    char::from_digit(slot.min(15), 16).map(|c| c.to_ascii_uppercase() as u8).unwrap_or(b'0')
}

fn char_slot(c: u8) -> Option<u32> {
    (c as char).to_digit(16)
}

/// The slot count `MXP` answers: a digit, `A` to `E` for 10 to 14, and `F` for 16 (as the research of INDI's driver says; an assumption for 15).
fn slots_of(c: u8) -> Option<u32> {
    match c.to_ascii_uppercase() {
        b'F' => Some(16),
        d => char_slot(d).filter(|n| *n >= 1),
    }
}

pub struct QhyCfw3<L: Line> {
    port: L,
    path: String,
    firmware: String,
    slots: u32,
    /// Where it is, as far as it said.
    at: Option<u32>,
    /// The slot it was told to go to, until the arrival character comes.
    target: Option<u32>,
}

/// Writes `cmd`, reads `n` characters.
fn ask<L: Line>(port: &mut L, cmd: &str, n: usize) -> Result<Vec<u8>> {
    port.discard();
    port.set_timeout(REPLY_TIMEOUT);
    port.write_all(cmd.as_bytes()).map_err(|e| Error::Camera(format!("QHY CFW3: write {cmd}: {e}")))?;
    let mut buf = vec![0u8; n];
    port.read_exact(&mut buf).map_err(|e| Error::Camera(format!("QHY CFW3: no answer to {cmd} ({e})")))?;
    Ok(buf)
}

impl<L: Line> QhyCfw3<L> {
    /// Waits for the greeting byte (its absence is not an error), then asks the version, the number of slots and where it is. Nothing turns.
    pub fn new(mut port: L, path: &str) -> Result<Self> {
        port.set_timeout(REPLY_TIMEOUT);
        let mut greeting = [0u8; 1];
        let _ = std::io::Read::read(&mut port, &mut greeting);
        let v = ask(&mut port, "VRS", 8).map_err(|e| Error::Camera(format!("{e}: is this the QHY CFW3's serial port, with the wheel in USB mode?")))?;
        let firmware = String::from_utf8_lossy(&v).trim().to_string();
        // the version starts with its year and month (YYYYMM, then the day or a build number): INDI wants it newer than 201409
        let number: u32 = firmware.chars().take_while(|c| c.is_ascii_digit()).take(6).collect::<String>().parse().map_err(|_| {
            Error::Camera(format!("a QHY CFW3 answers VRS with its firmware version (digits), this answered {firmware:?}"))
        })?;
        if number <= MIN_FIRMWARE {
            return Err(Error::Camera(format!("the QHY CFW3's firmware {firmware} is too old (it must be newer than {MIN_FIRMWARE}); update it with QHY's tool")));
        }
        let m = ask(&mut port, "MXP", 1)?;
        let slots = slots_of(m[0]).ok_or_else(|| Error::Camera(format!("the QHY CFW3 answered MXP with {:?}, which is no slot count", m[0] as char)))?;
        let n = ask(&mut port, "NOW", 1)?;
        let at = char_slot(n[0]).filter(|s| *s < slots);
        Ok(QhyCfw3 { port, path: path.into(), firmware, slots, at, target: None })
    }

    pub fn firmware(&self) -> &str { &self.firmware }
}

impl<L: Line> FilterWheel for QhyCfw3<L> {
    fn name(&self) -> String { format!("QHY CFW3 ({} slots)", self.slots) }

    /// The wheel has no serial number that is known to be readable: the filter names are kept under the model (`driver/name`).
    fn identity(&self) -> Option<String> { None }

    fn slots(&self) -> u32 { self.slots }

    fn move_limit(&self) -> Duration { MOVE_LIMIT }

    /// While a turn is under way the wheel writes one character when it arrives: a short read looks for it, and `None` is "still turning".
    fn position(&mut self) -> Result<Option<u32>> {
        if self.target.is_none() {
            return Ok(self.at);
        }
        self.port.set_timeout(POLL_TIMEOUT);
        let mut b = [0u8; 1];
        match self.port.read(&mut b) {
            Ok(1) => {
                // the arrival character is where it is; a character that is no slot is taken as the slot it was sent to
                let at = char_slot(b[0]).filter(|s| *s < self.slots).or(self.target);
                self.at = at;
                self.target = None;
                Ok(at)
            }
            Ok(_) => Ok(None),
            Err(e) if matches!(e.kind(), std::io::ErrorKind::TimedOut | std::io::ErrorKind::WouldBlock) => Ok(None),
            Err(e) => Err(Error::Camera(format!("QHY CFW3 ({}): {e}", self.path))),
        }
    }

    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("this wheel has {} slots (0 to {}), not a slot {slot}", self.slots, self.slots - 1)));
        }
        self.port.discard();
        self.port.set_timeout(REPLY_TIMEOUT);
        self.port.write_all(&[slot_char(slot)]).map_err(|e| Error::Camera(format!("QHY CFW3: write the slot: {e}")))?;
        self.target = Some(slot);
        Ok(())
    }
}

/// The ports to offer: those named in `SKYCTL_QHY_CFW3_PORT`, and the serial ports that look like QHY's (by name, by the vendor id, by the configured ids).
pub fn candidate_ports() -> Vec<(String, String)> {
    ports_from(
        std::env::var("SKYCTL_QHY_CFW3_PORT").ok().as_deref(),
        std::env::var("SKYCTL_QHY_CFW3_USB_IDS").ok().as_deref(),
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
    std::env::var("SKYCTL_QHY_CFW3_BAUD").ok().and_then(|v| v.trim().parse().ok()).filter(|b| *b > 0).unwrap_or(DEFAULT_BAUD)
}

pub struct QhyCfw3Driver;

impl FilterWheelDriver for QhyCfw3Driver {
    fn name(&self) -> &'static str { DRIVER }

    /// Lists the serial ports that could be the wheel, without opening them: the wheel is confirmed (`VRS`) when it is opened.
    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>> {
        Ok(candidate_ports()
            .into_iter()
            .map(|(path, label)| FilterWheelInfo { driver: DRIVER.into(), id: path, name: format!("QHY CFW3 in USB mode ({label})") })
            .collect())
    }

    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let id = &*skyctl_core::serial::resolve(id);
        let port = skyctl_core::serial::open_simple(id, baud(), REPLY_TIMEOUT).map_err(|e| Error::Camera(format!("opening {id}: {e}")))?;
        let w = QhyCfw3::new(port, id)?;
        Ok(Box::new(w))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;
    use std::io::{Read, Write};

    /// A scripted wheel: every command written is answered from `replies` in order (a reply is the bytes written back at once); `late` bytes arrive only after
    /// `after` reads, which is how a turn looks to `position`.
    struct Mock {
        written: Vec<u8>,
        greeting: Option<u8>,
        replies: VecDeque<Vec<u8>>,
        out: VecDeque<u8>,
        late: Option<(u8, u32)>,
        reads: u32,
        timeout: Duration,
    }
    impl Mock {
        fn new(greeting: bool, replies: &[&str]) -> Mock {
            Mock { written: vec![], greeting: greeting.then_some(0x55), replies: replies.iter().map(|r| r.as_bytes().to_vec()).collect(), out: VecDeque::new(), late: None, reads: 0, timeout: Duration::ZERO }
        }
    }
    impl Line for Mock {
        fn discard(&mut self) { self.out.clear(); }
        fn set_timeout(&mut self, t: Duration) { self.timeout = t; }
    }
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if let Some(g) = self.greeting.take() {
                buf[0] = g;
                return Ok(1);
            }
            if let Some(b) = self.out.pop_front() {
                buf[0] = b;
                return Ok(1);
            }
            if let Some((b, after)) = self.late {
                self.reads += 1;
                if self.reads > after {
                    self.late = None;
                    buf[0] = b;
                    return Ok(1);
                }
            }
            Err(std::io::ErrorKind::TimedOut.into())
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.written.extend_from_slice(b);
            // a command (three letters) is answered; a single slot character is not (the arrival comes later, `late`)
            if b.len() > 1 {
                if let Some(r) = self.replies.pop_front() {
                    self.out.extend(r);
                }
            }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    fn wheel() -> QhyCfw3<Mock> {
        QhyCfw3::new(Mock::new(true, &["20230614", "7", "2"]), "mock").unwrap()
    }

    #[test]
    fn the_handshake_reads_the_version_the_slots_and_the_position_and_turns_nothing() {
        let w = wheel();
        assert_eq!(w.port.written, b"VRSMXPNOW");
        assert_eq!((w.name().as_str(), w.slots(), w.firmware()), ("QHY CFW3 (7 slots)", 7, "20230614"));
        let mut w = w;
        assert_eq!(w.position().unwrap(), Some(2), "at rest it says where it is, with no I/O");
        assert_eq!(w.port.written, b"VRSMXPNOW");
        assert_eq!((w.identity(), w.move_limit()), (None, Duration::from_secs(35)));
        // a wheel that sends no greeting is no failure
        assert!(QhyCfw3::new(Mock::new(false, &["20230614", "5", "0"]), "mock").is_ok());
    }

    #[test]
    fn a_port_that_is_not_the_wheel_or_has_old_firmware_says_so() {
        let e = QhyCfw3::new(Mock::new(false, &[]), "mock").err().expect("silent port").to_string();
        assert!(e.contains("QHY CFW3's serial port") && e.contains("USB mode"), "{e}");
        let e = QhyCfw3::new(Mock::new(false, &["hello???"]), "mock").err().expect("not a version").to_string();
        assert!(e.contains("firmware version"), "{e}");
        let e = QhyCfw3::new(Mock::new(false, &["20140801", "7", "0"]), "mock").err().expect("old").to_string();
        assert!(e.contains("too old"), "{e}");
        let e = QhyCfw3::new(Mock::new(false, &["20230614", "x", "0"]), "mock").err().expect("no count").to_string();
        assert!(e.contains("no slot count"), "{e}");
    }

    #[test]
    fn the_slot_count_character() {
        assert_eq!((slots_of(b'7'), slots_of(b'9'), slots_of(b'A'), slots_of(b'F'), slots_of(b'0'), slots_of(b'x')), (Some(7), Some(9), Some(10), Some(16), None, None));
    }

    #[test]
    fn a_turn_sends_the_slot_and_is_none_until_the_arrival_character() {
        let mut w = wheel();
        w.port.written.clear();
        w.port.late = Some((b'5', 3));
        w.move_to(5).unwrap();
        assert_eq!(w.port.written, b"5");
        for _ in 0..3 {
            assert_eq!(w.position().unwrap(), None, "still turning: a short read, no long wait");
            assert!(w.port.timeout <= Duration::from_millis(20), "a poll never waits long");
        }
        assert_eq!(w.position().unwrap(), Some(5));
        assert_eq!(w.position().unwrap(), Some(5), "then it is at rest there, with no I/O");
        assert!(matches!(w.move_to(7), Err(Error::Invalid(_))), "a wheel of 7 slots has slots 0 to 6");
        // slot 10 and up are hex characters
        let mut big = QhyCfw3::new(Mock::new(false, &["20230614", "C", "0"]), "mock").unwrap();
        big.port.written.clear();
        big.move_to(10).unwrap();
        assert_eq!(big.port.written, b"A");
    }

    #[test]
    fn a_write_that_fails_is_an_error_not_a_hang() {
        struct Dead;
        impl Line for Dead {}
        impl Read for Dead { fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> { Err(std::io::ErrorKind::TimedOut.into()) } }
        impl Write for Dead {
            fn write(&mut self, _: &[u8]) -> std::io::Result<usize> { Err(std::io::ErrorKind::BrokenPipe.into()) }
            fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
        }
        let e = QhyCfw3::new(Dead, "mock").err().unwrap().to_string();
        assert!(e.contains("write VRS"), "{e}");
    }

    #[test]
    fn the_ports_come_from_the_environment_the_ids_and_the_names() {
        let none = std::path::Path::new("/nonexistent");
        // the configured ports are listed whatever their names; nothing else on a machine with no matching port
        let p = ports_from(Some("/dev/ttyACM3, /dev/ttyUSB7"), None, none, none);
        assert_eq!(p, vec![("/dev/ttyACM3".to_string(), "ttyACM3".to_string()), ("/dev/ttyUSB7".to_string(), "ttyUSB7".to_string())]);
        assert!(ports_from(None, None, none, none).is_empty());
        assert!(ports_from(Some(""), Some("1a86:7523"), none, none).is_empty());
        // the assumed ids are QHY's vendor id (any product) and a `qhy` in the name
        assert_eq!(USB_IDS, [(0x1618, None)]);
    }
}
