//! Gemini Astro flat panels with a motorised cap (the "flip-flat"), over their USB serial port (a CH340, 9600 baud).
//!
//! The commands come from INDI's `gemini_flatpanel` driver (indilib/indi, `drivers/auxiliary/gemini_flatpanel_adapters.cpp`, read as
//! documentation): every command is `>` + a letter (+ a number) + `#`, every answer `*` + the same letter + data + `#`. `>H#` names the device
//! (`*HGeminiFlatPanelPro#`, `*HGeminiFlatPanel#` for the revision 2, `*HGeminiFlatPanelLite#` for the one without a cap), `>V#` gives the firmware,
//! `>S#` the state, `>O#` and `>C#` open and close the cap, `>L#` and `>D#` switch the light on and off, `>B<n>#` sets its brightness (0 to 255) and
//! `>J#` reads it. The cap's state is 0 moving, 1 closed, 2 open, 3 timed out. A Pro answers `>S#` with `*S<motor>M<light>L<cap>C...` (firmware 107,
//! 2026-12-10: `*S0M0L1C0D59C809O#`, the rest not decoded); a revision 2 with `*S<id><motor><light><cap>`. The first revision (`>P000#`, Alnitak style)
//! is not supported.
//!
//! Identified on a real Pro (firmware 107) with `>H#`, `>V#` and `>S#` only: opening, closing and the light are not yet tried.

use skyctl_core::{CapState, Error, FlatCover, FlatCoverDriver, FlatCoverInfo, FlatCoverState, Result};
use std::io::{Read, Write};
use std::time::Duration;

const BAUD: u32 = 9_600;
const TIMEOUT: Duration = Duration::from_millis(1_500);
/// How many times `>H#` is asked: the CH340 restarts the board when the port opens (the Pro was silent for the first seconds).
const READY_TRIES: u32 = 5;

/// A serial line. `discard` throws away what arrived without being asked for (a late `*OOpened#` must not be read as the answer to `>S#`).
pub trait Line: Read + Write + Send {
    fn discard(&mut self) {}
}

impl Line for Box<dyn serialport::SerialPort> {
    fn discard(&mut self) { let _ = self.clear(serialport::ClearBuffer::Input); }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Model {
    Pro,
    Rev2,
}

pub struct GeminiCover<L: Line> {
    port: L,
    model: Model,
    firmware: Option<u32>,
    brightness: Option<u32>,
}

/// Sends a command and, when `reply` is set, reads one answer up to its `#`.
fn talk<L: Line>(port: &mut L, cmd: &str, reply: bool) -> Result<String> {
    port.discard();
    port.write_all(cmd.as_bytes()).map_err(|e| Error::Cover(format!("write {cmd}: {e}")))?;
    if !reply {
        return Ok(String::new());
    }
    read_answer(port, cmd)
}

fn read_answer<L: Line>(port: &mut L, cmd: &str) -> Result<String> {
    let mut buf = Vec::new();
    loop {
        let mut b = [0u8; 1];
        port.read_exact(&mut b).map_err(|e| Error::Cover(format!("{cmd}: no answer ({e})")))?;
        if b[0] == b'#' {
            break;
        }
        if b[0] == b'\r' || b[0] == b'\n' || (buf.is_empty() && b[0] != b'*') {
            continue; // line ends, and anything before the answer's star
        }
        buf.push(b[0]);
        if buf.len() > 64 {
            return Err(Error::Cover(format!("{cmd}: answer too long")));
        }
    }
    Ok(String::from_utf8_lossy(&buf).to_string())
}

/// The number that follows a letter (`*V107` after `V` gives 107).
fn number_after(answer: &str, letter: char) -> Option<u32> {
    let rest = &answer[answer.find(letter)? + 1..];
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

fn cap_state(code: u32) -> CapState {
    match code {
        0 => CapState::Moving,
        1 => CapState::Closed,
        2 => CapState::Open,
        3 => CapState::Stuck,
        _ => CapState::Unknown,
    }
}

/// `>S#` answered: (light on, cap) for the model.
fn parse_state(model: Model, a: &str) -> Option<(bool, CapState)> {
    let b = a.as_bytes();
    if !a.starts_with("*S") {
        return None;
    }
    let digit = |i: usize| b.get(i).filter(|c| c.is_ascii_digit()).map(|c| (c - b'0') as u32);
    match model {
        // *S<motor>M<light>L<cap>C...
        Model::Pro => Some((digit(4)? == 1, cap_state(digit(6)?))),
        // *S<id, two digits><motor><light><cap>
        Model::Rev2 => Some((digit(5)? == 1, cap_state(digit(6)?))),
    }
}

impl<L: Line> GeminiCover<L> {
    /// Asks `>H#` until it is answered (the board may still be starting), then the firmware and the brightness. Nothing moves.
    pub fn new(mut port: L) -> Result<Self> {
        let mut first = talk(&mut port, ">H#", true);
        for _ in 1..READY_TRIES {
            if first.is_ok() { break; }
            first = talk(&mut port, ">H#", true);
        }
        let h = first.map_err(|e| Error::Cover(format!("{e}: is this a Gemini flat panel's serial port?")))?;
        let model = match h.as_str() {
            "*HGeminiFlatPanelPro" => Model::Pro,
            "*HGeminiFlatPanel" => Model::Rev2,
            "*HGeminiFlatPanelLite" => return Err(Error::Unsupported("a Gemini flat panel Lite has no cap to open or close".into())),
            o => return Err(Error::Cover(format!("a Gemini flat panel answers >H# with *HGeminiFlatPanel..., this answered {o:?}"))),
        };
        let firmware = talk(&mut port, ">V#", true).ok().and_then(|a| number_after(&a, 'V'));
        let brightness = talk(&mut port, ">J#", true).ok().and_then(|a| number_after(&a, 'J'));
        Ok(GeminiCover { port, model, firmware, brightness })
    }

    /// Sends `>O#` or `>C#` and the like; the answer may come at once or only when the cap is there (the next command drops it), so its
    /// absence is not an error, an answer for another command is.
    fn act(&mut self, cmd: &str) -> Result<()> {
        let letter = cmd.chars().nth(1).unwrap_or('?');
        match talk(&mut self.port, cmd, true) {
            Ok(a) if a.starts_with(&format!("*{letter}")) => Ok(()),
            Ok(a) => Err(Error::Cover(format!("{cmd} answered {a:?}"))),
            Err(_) => Ok(()),
        }
    }
}

impl<L: Line> FlatCover for GeminiCover<L> {
    fn name(&self) -> String {
        let m = if self.model == Model::Pro { "Gemini flat panel Pro" } else { "Gemini flat panel" };
        match self.firmware { Some(f) => format!("{m} (firmware {f})"), None => m.into() }
    }
    fn has_light(&self) -> bool { true }
    fn brightness_max(&self) -> u32 { 255 }

    fn state(&mut self) -> Result<FlatCoverState> {
        let mut a = talk(&mut self.port, ">S#", true)?;
        // a late answer to >O# or >C# can still come first: read on to the state
        for _ in 0..2 {
            if a.starts_with("*S") { break; }
            a = read_answer(&mut self.port, ">S#")?;
        }
        let (light_on, cap) = parse_state(self.model, &a).ok_or_else(|| Error::Cover(format!(">S# answered {a:?}")))?;
        Ok(FlatCoverState { cap, light_on, brightness: self.brightness })
    }

    fn set_cap(&mut self, open: bool) -> Result<()> { self.act(if open { ">O#" } else { ">C#" }) }

    fn set_light(&mut self, on: bool) -> Result<()> { self.act(if on { ">L#" } else { ">D#" }) }

    fn set_brightness(&mut self, value: u32) -> Result<()> {
        if value > 255 {
            return Err(Error::Invalid(format!("brightness 0 to 255, not {value}")));
        }
        self.act(&format!(">B{value}#"))?;
        self.brightness = Some(value);
        Ok(())
    }
}

pub struct GeminiCoverDriver;

impl FlatCoverDriver for GeminiCoverDriver {
    fn name(&self) -> &'static str { "gemini" }

    /// Lists the CH340 serial ports without opening them (opening restarts the board): which one is a flat panel only the handshake says.
    fn enumerate(&self) -> Result<Vec<FlatCoverInfo>> {
        Ok(skyctl_focuser::gemini::ch340_ports()
            .into_iter()
            .map(|(path, label)| {
                let name = if path.contains("/by-path/") || cfg!(windows) { format!("Gemini flip-flat ({label})") } else { "Gemini flip-flat (serial port)".into() };
                FlatCoverInfo { driver: "gemini".into(), id: path, name }
            })
            .collect())
    }

    fn open(&self, id: &str) -> Result<Box<dyn FlatCover>> {
        // Windows: a replugged USB adapter may have another COM number (no change elsewhere)
        let id = &*skyctl_core::serial::resolve(id);
        let port = skyctl_core::serial::open_simple(id, BAUD, TIMEOUT).map_err(|e| Error::Cover(format!("opening {id}: {e}")))?;
        // a CH340 board restarts when the port opens: give it a moment before the first question
        std::thread::sleep(Duration::from_millis(1500));
        Ok(Box::new(GeminiCover::new(port)?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Answers in order; silent for the first `deaf` commands (a board still starting).
    struct Mock { deaf: u32, written: String, replies: VecDeque<u8> }
    impl Line for Mock {}
    impl Read for Mock {
        fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
            if self.deaf > 0 { return Err(std::io::ErrorKind::TimedOut.into()); }
            match self.replies.pop_front() {
                Some(b) => { buf[0] = b; Ok(1) }
                None => Err(std::io::ErrorKind::TimedOut.into()),
            }
        }
    }
    impl Write for Mock {
        fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
            self.deaf = self.deaf.saturating_sub(1);
            if self.deaf == 0 { self.written.push_str(&String::from_utf8_lossy(b)); }
            Ok(b.len())
        }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }
    fn mock(deaf: u32, replies: &str) -> Mock { Mock { deaf, written: String::new(), replies: replies.bytes().collect() } }

    #[test]
    fn a_pro_is_recognised_after_it_starts_and_reads_closed_with_the_light_off() {
        // the answers a real Pro (firmware 107) gave on 2026-12-10, after a silent start
        let mut c = GeminiCover::new(mock(2, "*HGeminiFlatPanelPro#*V107#*J59#*S0M0L1C0D59C809O#")).unwrap();
        assert_eq!(c.name(), "Gemini flat panel Pro (firmware 107)");
        let s = c.state().unwrap();
        assert_eq!((s.cap, s.light_on, s.brightness), (CapState::Closed, false, Some(59)));
        assert_eq!(c.port.written, ">H#>V#>J#>S#");
    }

    #[test]
    fn open_close_and_light_send_their_letters_and_a_late_answer_is_skipped() {
        let mut c = GeminiCover::new(mock(0, "*HGeminiFlatPanelPro#*V107#*J59#")).unwrap();
        c.port.written.clear();
        // no answer at once to >O#: the cap moves, the next state comes after the late *OOpened#
        c.set_cap(true).unwrap();
        c.port.replies = "*OOpened#*S0M0L2C#".bytes().collect();
        assert_eq!(c.state().unwrap().cap, CapState::Open);
        c.port.replies = "*S1M0L0C#".bytes().collect();
        assert_eq!(c.state().unwrap().cap, CapState::Moving);
        c.port.replies = "*CClosed#*L#*D#*B120#".bytes().collect();
        c.set_cap(false).unwrap();
        c.set_light(true).unwrap();
        c.set_light(false).unwrap();
        c.set_brightness(120).unwrap();
        assert_eq!(c.port.written, ">O#>S#>S#>C#>L#>D#>B120#");
        assert!(c.set_brightness(300).is_err());
        // an answer for another command is an error
        c.port.replies = "*Q#".bytes().collect();
        assert!(c.set_cap(true).is_err());
    }

    /// A port whose adapter vanished: every write is refused at its deadline (what a non-blocking port gives, ADR 0052).
    struct Vanished;
    impl Line for Vanished {}
    impl Read for Vanished {
        fn read(&mut self, _: &mut [u8]) -> std::io::Result<usize> { Err(std::io::ErrorKind::TimedOut.into()) }
    }
    impl Write for Vanished {
        fn write(&mut self, _: &[u8]) -> std::io::Result<usize> { Err(std::io::ErrorKind::WouldBlock.into()) }
        fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
    }

    #[test]
    fn a_write_that_times_out_is_a_cover_error_the_engine_reports_as_a_device_that_stopped_answering() {
        let e = talk(&mut Vanished, ">S#", true).unwrap_err();
        assert!(matches!(e, Error::Cover(_)), "{e:?}");
        assert!(e.to_string().contains("write >S#"), "{e}");
        let e = talk(&mut Vanished, ">O#", false).unwrap_err();
        assert!(matches!(e, Error::Cover(_)), "{e:?}");
    }

    #[test]
    fn other_devices_and_the_lite_are_refused() {
        assert!(GeminiCover::new(mock(0, "")).err().unwrap().to_string().contains("Gemini flat panel's serial port"));
        assert!(GeminiCover::new(mock(0, "*HGeminiFlatPanelLite#")).err().unwrap().to_string().contains("no cap"));
        assert!(GeminiCover::new(mock(0, "*P99OOO#")).is_err());
        // a port that holds the focuser (it answers `F<firmware>#` and `c1#`): the flip-flat handshake refuses it
        assert!(GeminiCover::new(mock(0, "F291#c1#F291#c1#")).is_err());
        // a revision 2 reads its own state layout
        let mut c = GeminiCover::new(mock(0, "*HGeminiFlatPanel#*V402#*J10#*S99012#")).unwrap();
        let s = c.state().unwrap();
        assert_eq!((s.cap, s.light_on), (CapState::Open, true));
    }
}
