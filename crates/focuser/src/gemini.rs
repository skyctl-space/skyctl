//! The Gemini Astro focuser (geminiastro.cc, "Automatic Astro Focuser Pro", sold as the Gemini EAF) over its USB serial port (a CH340/CH341).
//!
//! **Never tried on a real focuser.** Written from the MyFocuserPro2 protocol, which INDI's `indi_myfocuserpro2_focus` driver (indilib/indi,
//! `drivers/focuser/myfocuserpro2.cpp`) speaks and whose driver list names the Gemini EAF as a MyFocuserPro2 device; the vendor's firmware (read as
//! data, not run) builds its answers with the same `letter, number, #` patterns. The Gemini firmware may differ from the stock one: the probe
//! (`scripts/probe-gemini-eaf.py`) and the first connection tell. Mock-port tested.
//!
//! The protocol: every command is `:NN#` or `:NN<number>#`, an answer is a letter and a number and `#`. No answer is given to a move (`:05<position>#`), a halt
//! (`:27#`) or a setting. `:00#` position (`P<n>#`), `:01#` moving (`I0#` or `I1#`), `:03#` firmware (`F<n>#`), `:06#` temperature (`Z<degrees>#`), `:08#` the
//! maximum position (`M<n>#`), `:13#` reversed (`R0#` or `R1#`), `:78#` backlash in steps (`6<n>#`), `:83#` a temperature probe is fitted (`c1#`).

use skyctl_core::{Error, Focuser, FocuserDriver, FocuserInfo, FocuserSettings, FocuserState, Result};
use std::io::{Read, Write};
use std::time::Duration;

/// 9600 first: a real Gemini focuser (firmware 338, 2026-12-10) answers at 9600 and not at 115200, and every opening of the port restarts it.
const BAUDS: [u32; 2] = [9_600, 115_200];
const TIMEOUT: Duration = Duration::from_millis(1_500);
/// How many times `:03#` is asked before giving up on a baud rate. The CH340 restarts the board when the port opens, and a real Gemini focuser took
/// more than the 1.5 s waited after opening before it listened (it answered after 4 s): each try waits up to `TIMEOUT`, so about 7.5 s in all.
const READY_TRIES: u32 = 5;
/// The longest position the `:07<position>#` command can set (six digits).
const HARDWARE_MAX: u32 = 999_999;

/// A serial line. `discard` throws away what arrived without being asked for (a late answer must not be read as the answer to the next question).
pub trait Line: Read + Write + Send {
    fn discard(&mut self) {}
}

impl Line for Box<dyn serialport::SerialPort> {
    fn discard(&mut self) {
        let _ = self.clear(serialport::ClearBuffer::Input);
    }
}

/// Sends a command; with `reply` reads up to the closing `#` and returns the text before it.
fn talk<L: Line>(port: &mut L, cmd: &str, reply: bool) -> Result<String> {
    port.discard();
    port.write_all(cmd.as_bytes()).map_err(|e| Error::Focuser(format!("write {cmd}: {e}")))?;
    if !reply {
        return Ok(String::new());
    }
    let mut buf = Vec::new();
    loop {
        let mut b = [0u8; 1];
        port.read_exact(&mut b).map_err(|e| Error::Focuser(format!("{cmd}: no answer ({e})")))?;
        if b[0] == b'#' {
            break;
        }
        buf.push(b[0]);
        if buf.len() > 64 {
            return Err(Error::Focuser("answer too long".into()));
        }
    }
    Ok(String::from_utf8_lossy(&buf).trim().to_string())
}

/// The number after the letter an answer starts with (`P1234` with `P` gives 1234).
fn after(answer: &str, letter: char) -> Option<f64> {
    answer.strip_prefix(letter)?.trim().parse::<f64>().ok()
}

pub struct Gemini<L: Line> {
    port: L,
    firmware: u32,
    probe: bool,
    path: String,
}

impl<L: Line> Gemini<L> {
    /// Asks `:03#` first, again until it is answered (the board may still be starting): a focuser answers `F<firmware>#`. Nothing moves.
    pub fn new(mut port: L, path: &str) -> Result<Self> {
        let mut first = talk(&mut port, ":03#", true);
        for _ in 1..READY_TRIES {
            if first.is_ok() { break; }
            first = talk(&mut port, ":03#", true);
        }
        let a = first.map_err(|e| Error::Focuser(format!("{e}: is this the Gemini focuser's serial port?")))?;
        let firmware = after(&a, 'F').ok_or_else(|| Error::Focuser(format!("a MyFocuserPro2 style focuser answers :03# with F and its firmware, this answered {a:?}")))? as u32;
        let probe = talk(&mut port, ":83#", true).ok().and_then(|a| after(&a, 'c')).is_some_and(|v| v >= 1.0);
        Ok(Gemini { port, firmware, probe, path: path.into() })
    }

    fn number(&mut self, cmd: &str, letter: char) -> Result<f64> {
        let a = talk(&mut self.port, cmd, true)?;
        after(&a, letter).ok_or_else(|| Error::Focuser(format!("{cmd} answered {a:?}, expected {letter} and a number")))
    }
}

impl<L: Line> Focuser for Gemini<L> {
    fn name(&self) -> String { "Gemini EAF".into() }

    fn firmware(&self) -> Option<String> { Some(self.firmware.to_string()) }

    fn hardware_max_step(&self) -> u32 { HARDWARE_MAX }

    fn state(&mut self) -> Result<FocuserState> {
        let position = self.number(":00#", 'P')?.max(0.0) as u32;
        let moving = self.number(":01#", 'I')? >= 1.0;
        let temperature_c = if self.probe { self.number(":06#", 'Z').ok().filter(|t| *t > -100.0 && *t < 100.0) } else { None };
        Ok(FocuserState { position, moving, hand_control: false, temperature_c })
    }

    /// `:05<position>#` sets the target and starts the move; it has no answer.
    fn move_to(&mut self, step: u32) -> Result<()> {
        let max = self.number(":08#", 'M')? as u32;
        if step > max.min(HARDWARE_MAX) {
            return Err(Error::Focuser(format!("{step} is beyond the focuser's maximum of {max}")));
        }
        talk(&mut self.port, &format!(":05{step}#"), false).map(|_| ())
    }

    /// `:27#` halts the motor.
    fn halt(&mut self) -> Result<()> {
        talk(&mut self.port, ":27#", false).map(|_| ())
    }

    fn settings(&mut self) -> Result<FocuserSettings> {
        let max_step = self.number(":08#", 'M')? as u32;
        let reverse = self.number(":13#", 'R')? >= 1.0;
        let backlash = self.number(":78#", '6').unwrap_or(0.0).max(0.0) as u32;
        Ok(FocuserSettings { max_step, backlash, reverse, beep: false })
    }

    /// The maximum (`:07<six digits>#`), the backlash in steps for both directions with its switches (`:77`, `:79`, `:73`, `:75`) and the direction (`:14<0|1>#`).
    fn set_settings(&mut self, s: &FocuserSettings) -> Result<()> {
        if s.max_step == 0 || s.max_step > HARDWARE_MAX {
            return Err(Error::Focuser(format!("the maximum must be between 1 and {HARDWARE_MAX}")));
        }
        talk(&mut self.port, &format!(":07{:06}#", s.max_step), false)?;
        let on = if s.backlash > 0 { '1' } else { '0' };
        talk(&mut self.port, &format!(":77{}#", s.backlash), false)?;
        talk(&mut self.port, &format!(":79{}#", s.backlash), false)?;
        talk(&mut self.port, &format!(":73{on}#"), false)?;
        talk(&mut self.port, &format!(":75{on}#"), false)?;
        talk(&mut self.port, &format!(":14{}#", u8::from(s.reverse)), false).map(|_| ())
    }

    /// `:31<position>#`: the position the focuser is at now is called this (nothing moves).
    fn set_position(&mut self, position: u32) -> Result<()> {
        talk(&mut self.port, &format!(":31{position}#"), false).map(|_| ())
    }
}

pub struct GeminiDriver;

/// The serial ports that could be this focuser: a CH340/CH341 adapter (USB id 1a86). Which of them is a focuser only the handshake in `open` says.
///
/// A CH340 has no serial number, so two of them (a focuser and a flip-flat, say) claim the same `/dev/serial/by-id` name and udev gives it to only one
/// (seen 2026-12-10). When there are more CH340 ports than such names, each port is offered by its place on the bus (`/dev/serial/by-path`) instead.
pub fn ch340_ports() -> Vec<(String, String)> {
    #[cfg(any(windows, target_os = "macos"))]
    return skyctl_core::serial::usb_serial_ports(std::path::Path::new("/dev/serial/by-id"), std::path::Path::new("/sys/class/tty"), &[], &[(0x1a86, None)]);
    #[cfg(not(any(windows, target_os = "macos")))]
    ch340_ports_sysfs()
}

#[cfg(not(any(windows, target_os = "macos")))]
fn ch340_ports_sysfs() -> Vec<(String, String)> {
    let links = |dir: &str| -> Vec<(String, String)> {
        let Ok(d) = std::fs::read_dir(dir) else { return vec![] };
        d.flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().to_string();
                let tty = std::fs::canonicalize(e.path()).ok()?.file_name()?.to_string_lossy().to_string();
                Some((name, tty))
            })
            .collect()
    };
    let ch340 = |tty: &str| {
        // /sys/class/tty/ttyUSB0/device is .../1-4.1/1-4.1:1.0/ttyUSB0: the USB device, with its vendor id, is two levels up
        std::fs::canonicalize(format!("/sys/class/tty/{tty}/device"))
            .ok()
            .and_then(|d| std::fs::read_to_string(d.parent()?.parent()?.join("idVendor")).ok())
            .is_some_and(|v| v.trim() == "1a86")
    };
    let by_path = links("/dev/serial/by-path").into_iter().filter(|(_, tty)| ch340(tty)).collect();
    choose_ports(links("/dev/serial/by-id"), by_path)
}

/// Do two or more CH340/CH341 adapters share one `/dev/serial/by-id` name (they have no serial number, so udev gives the name to only one of them)?
/// Then each is offered by its place on the bus, and a device is told from the other by what it answers, not by the port (issue #1300).
pub fn adapters_share_a_name() -> bool {
    #[cfg(any(windows, target_os = "macos"))]
    return false;
    #[cfg(not(any(windows, target_os = "macos")))]
    share_a_name(&ch340_ports())
}

/// More than one port, and every one offered by its place on the bus (the by-id names were not enough to tell them apart).
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn share_a_name(ports: &[(String, String)]) -> bool {
    ports.len() > 1 && ports.iter().all(|(p, _)| p.contains("/by-path/"))
}

/// From the `(name, tty)` links of `/dev/serial/by-id` and the CH340 ones of `/dev/serial/by-path`, the `(path, label)` of each CH340 port once.
#[cfg_attr(any(windows, target_os = "macos"), allow(dead_code))]
fn choose_ports(by_id: Vec<(String, String)>, by_path: Vec<(String, String)>) -> Vec<(String, String)> {
    let ids: Vec<(String, String)> = by_id.into_iter().filter(|(n, _)| { let l = n.to_lowercase(); l.contains("1a86") || l.contains("ch34") }).collect();
    // `usbv2-` duplicates the `usb-` links on newer udev: one link a port
    let mut paths: Vec<(String, String)> = by_path.into_iter().filter(|(n, _)| !n.contains("-usbv2-")).collect();
    paths.sort();
    paths.dedup_by(|a, b| a.1 == b.1);
    let mut v: Vec<(String, String)> = if paths.len() > ids.len() {
        paths.into_iter().map(|(n, _)| {
            // pci-0000:00:15.0-usb-0:4.1:1.0-port0 -> USB port 4.1
            let place = n.split("-usb-").nth(1).and_then(|r| r.split(':').nth(1)).unwrap_or(&n).to_string();
            (format!("/dev/serial/by-path/{n}"), format!("USB port {place}"))
        }).collect()
    } else {
        ids.into_iter().map(|(n, _)| (format!("/dev/serial/by-id/{n}"), n)).collect()
    };
    v.sort();
    v
}

impl FocuserDriver for GeminiDriver {
    fn name(&self) -> &'static str { "gemini" }

    /// Lists the CH340/CH341 serial ports without opening them: the focuser is confirmed when it is opened.
    fn enumerate(&self) -> Result<Vec<FocuserInfo>> {
        Ok(ch340_ports()
            .into_iter()
            .map(|(path, label)| {
                let name = if path.contains("/by-path/") || cfg!(any(windows, target_os = "macos")) { format!("Gemini EAF ({label})") } else { "Gemini EAF (serial port)".into() };
                FocuserInfo { driver: "gemini".into(), id: path, name }
            })
            .collect())
    }

    fn open(&self, id: &str) -> Result<Box<dyn Focuser>> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let id = &*skyctl_core::serial::resolve(id);
        let mut last = String::new();
        for baud in BAUDS {
            let port = skyctl_core::serial::open_simple(id, baud, TIMEOUT).map_err(|e| Error::Focuser(format!("opening {id}: {e}")))?;
            // a CH340 board that resets when the port opens (an Arduino) needs a moment before it listens
            std::thread::sleep(Duration::from_millis(1500));
            match Gemini::new(port, id) {
                Ok(f) => return Ok(Box::new(f)),
                Err(e) => last = e.to_string(),
            }
        }
        Err(Error::Focuser(format!("{last} (tried {} baud)", BAUDS.iter().map(|b| b.to_string()).collect::<Vec<_>>().join(" and "))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    struct Mock { written: String, replies: VecDeque<u8> }
    impl Line for Mock {}
    impl<T: Line> Line for &mut T {}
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

    /// The handshake (`:03#` then `:83#`, a probe fitted), then `extra`.
    fn focuser(extra: &str) -> Gemini<Mock> {
        Gemini::new(Mock { written: String::new(), replies: format!("F291#c1#{extra}").bytes().collect() }, "mock").unwrap()
    }

    #[test]
    fn the_handshake_asks_for_the_firmware_and_the_probe_and_moves_nothing() {
        let f = focuser("");
        assert_eq!(f.port.written, ":03#:83#");
        assert_eq!(f.firmware(), Some("291".into()));
        assert_eq!(f.name(), "Gemini EAF");
        assert!(f.probe);
    }

    #[test]
    fn a_port_that_does_not_answer_or_answers_otherwise_says_so() {
        let e = Gemini::new(Mock { written: String::new(), replies: VecDeque::new() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("Gemini focuser's serial port"), "{e}");
        let e = Gemini::new(Mock { written: String::new(), replies: "OK#".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("answers :03#"), "{e}");
    }

    #[test]
    fn two_ch340_ports_sharing_one_by_id_name_are_offered_by_their_place() {
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        // one adapter: its by-id name
        let one = choose_ports(vec![s("usb-1a86_USB_Serial-if00-port0", "ttyUSB0")], vec![s("pci-0000:00:15.0-usb-0:4.1:1.0-port0", "ttyUSB0")]);
        assert_eq!(one, vec![s("/dev/serial/by-id/usb-1a86_USB_Serial-if00-port0", "usb-1a86_USB_Serial-if00-port0")]);
        // two adapters, one by-id name left (udev gave it to the last one): each by its place, the usbv2 duplicates dropped
        let two = choose_ports(
            vec![s("usb-1a86_USB_Serial-if00-port0", "ttyUSB1"), s("usb-STMicroelectronics_STM32-if00", "ttyACM0")],
            vec![
                s("pci-0000:00:15.0-usb-0:4.1:1.0-port0", "ttyUSB0"),
                s("pci-0000:00:15.0-usbv2-0:4.1:1.0-port0", "ttyUSB0"),
                s("pci-0000:00:15.0-usb-0:4.3.2:1.0-port0", "ttyUSB1"),
                s("pci-0000:00:15.0-usbv2-0:4.3.2:1.0-port0", "ttyUSB1"),
            ],
        );
        assert_eq!(two, vec![
            s("/dev/serial/by-path/pci-0000:00:15.0-usb-0:4.1:1.0-port0", "USB port 4.1"),
            s("/dev/serial/by-path/pci-0000:00:15.0-usb-0:4.3.2:1.0-port0", "USB port 4.3.2"),
        ]);
    }

    #[test]
    fn the_flip_flats_answers_are_not_a_focuser_and_nothing_is_sent_but_the_read_only_handshake() {
        // a port that holds the flip-flat (it answers `*H...#`): the focuser handshake refuses it, and only `:03#` was ever sent
        let mut m = Mock { written: String::new(), replies: "*HGeminiFlatPanelPro#".bytes().collect() };
        let e = Gemini::new(&mut m, "mock").err().expect("a flip-flat is not a focuser");
        assert!(e.to_string().contains("answers :03#"), "{e}");
        assert!(m.written.chars().all(|c| c != '5'), "no move command (:05) was sent: {}", m.written);
        assert!(m.written.starts_with(":03#") && !m.written.contains(":05") && !m.written.contains(":31"), "{}", m.written);
    }

    #[test]
    fn two_adapters_that_are_offered_by_their_place_share_a_name_and_one_or_by_id_ones_do_not() {
        let p = |a: &str| (a.to_string(), "x".to_string());
        assert!(share_a_name(&[p("/dev/serial/by-path/a-usb-0:3.1:1.0-port0"), p("/dev/serial/by-path/b-usb-0:3.2:1.0-port0")]));
        assert!(!share_a_name(&[p("/dev/serial/by-path/a-usb-0:3.1:1.0-port0")]), "one adapter has a name of its own");
        assert!(!share_a_name(&[p("/dev/serial/by-id/usb-1a86_A"), p("/dev/serial/by-id/usb-1a86_B")]), "two with their own names are told apart already");
        assert!(!share_a_name(&[]));
    }

    /// A board still starting after the port opened: it hears nothing for the first `deaf` questions, then answers like `Mock`.
    struct Late { deaf: u32, written: String, replies: VecDeque<u8> }
    impl Line for Late {}
    impl Read for Late {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.deaf > 0 { return Err(std::io::ErrorKind::TimedOut.into()); }
            match self.replies.pop_front() {
                Some(b) => { buf[0] = b; Ok(1) }
                None => Err(std::io::ErrorKind::TimedOut.into()),
            }
        }
    }
    impl Write for Late {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.deaf = self.deaf.saturating_sub(1);
            if self.deaf == 0 { self.written.push_str(&String::from_utf8_lossy(b)); }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    #[test]
    fn a_focuser_that_starts_late_is_asked_again_until_it_answers() {
        // as the real one (firmware 338): silent for a while after the port opens, then it answers :03#
        let f = Gemini::new(Late { deaf: 3, written: String::new(), replies: "F338#c0#".bytes().collect() }, "mock").unwrap();
        assert_eq!(f.firmware, 338);
        assert_eq!(f.port.written, ":03#:83#");
        // one that never answers is given up after READY_TRIES questions
        let e = Gemini::new(Late { deaf: READY_TRIES + 1, written: String::new(), replies: "F338#".bytes().collect() }, "mock").err().expect("must fail");
        assert!(e.to_string().contains("Gemini focuser's serial port"), "{e}");
    }

    #[test]
    fn the_state_is_the_position_whether_it_moves_and_the_probe_temperature() {
        let mut f = focuser("P4300#I1#Z12.50#");
        let s = f.state().unwrap();
        assert_eq!((s.position, s.moving, s.temperature_c), (4300, true, Some(12.5)));
        // no probe fitted: no temperature is asked
        let mut f = Gemini::new(Mock { written: String::new(), replies: "F291#c0#P100#I0#".bytes().collect() }, "mock").unwrap();
        let s = f.state().unwrap();
        assert_eq!((s.position, s.moving, s.temperature_c), (100, false, None));
        assert!(!f.port.written.contains(":06#"));
    }

    #[test]
    fn a_move_checks_the_maximum_then_sets_the_target_and_a_halt_stops() {
        let mut f = focuser("M8000#M8000#");
        f.port.written.clear();
        f.move_to(4300).unwrap();
        assert_eq!(f.port.written, ":08#:054300#");
        f.port.written.clear();
        f.halt().unwrap();
        assert_eq!(f.port.written, ":27#");
        let e = f.move_to(9000).unwrap_err();
        assert!(e.to_string().contains("beyond"), "{e}");
    }

    #[test]
    fn the_settings_are_read_and_written() {
        let mut f = focuser("M8000#R1#640#");
        let s = f.settings().unwrap();
        assert_eq!((s.max_step, s.reverse), (8000, true));
        // the backlash answer is a 6 and a number: "640" is 6 and 40
        assert_eq!(s.backlash, 40);
        f.port.written.clear();
        f.set_settings(&FocuserSettings { max_step: 7000, backlash: 40, reverse: false, beep: false }).unwrap();
        assert_eq!(f.port.written, ":07007000#:7740#:7940#:731#:751#:140#");
        assert!(f.set_settings(&FocuserSettings { max_step: 0, backlash: 0, reverse: false, beep: false }).is_err());
        f.port.written.clear();
        f.set_position(5000).unwrap();
        assert_eq!(f.port.written, ":315000#");
    }
}
