//! A fake hand control with its own clock, written from the protocol description.

use super::*;
use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;

#[derive(Clone, Copy, PartialEq)]
enum Fault {
    None,
    Silent,
    GotoRunning,
}

struct Mount {
    now: u64,
    sent: Vec<Vec<u8>>,
    out: VecDeque<u8>,
    pos: [f64; 2],
    /// counts per second
    rate: [f64; 2],
    tracking: [f64; 2],
    pulse_until: [u64; 2],
    pulse_rate: [f64; 2],
    takes_pulses: bool,
    fault: Fault,
    /// set the abort flag when this many variable-rate starts have been seen
    interrupt_on_nudge: Option<&'static AtomicBool>,
    motor_version: [u8; 2],
}

impl Mount {
    fn new(takes_pulses: bool) -> Self {
        Mount {
            now: 0,
            sent: Vec::new(),
            out: VecDeque::new(),
            // bytes holding '#' (0x23) on purpose
            pos: [f64::from(0x23_23_23u32), 100.0],
            rate: [0.0; 2],
            tracking: [150.0, 40.0],
            pulse_until: [0; 2],
            pulse_rate: [0.0; 2],
            takes_pulses,
            fault: Fault::None,
            interrupt_on_nudge: None,
            motor_version: [0x23, 0x23],
        }
    }

    fn advance(&mut self, ms: u64) {
        for _ in 0..ms {
            self.now += 1;
            for i in 0..2 {
                let pulsing = self.now <= self.pulse_until[i];
                let v = self.tracking[i]
                    + self.rate[i]
                    + if pulsing { self.pulse_rate[i] } else { 0.0 };
                self.pos[i] += v / 1000.0;
            }
        }
    }

    fn receive(&mut self, b: &[u8]) {
        self.sent.push(b.to_vec());
        if self.fault == Fault::Silent {
            return;
        }
        let per_arcsec = 1.0 / ARCSEC_PER_COUNT;
        let reply: Vec<u8> = match b {
            [b'K', x] => vec![*x],
            [b'V'] => vec![4, 35],
            [b'm'] => vec![12],
            [b'J'] => vec![1],
            [b'L'] => vec![if self.fault == Fault::GotoRunning {
                b'1'
            } else {
                b'0'
            }],
            [b't'] => vec![1],
            [b'e'] | [b'z'] => b"12AB0500,40000500".to_vec(),
            [b'E'] | [b'Z'] => b"12AB,4000".to_vec(),
            [b'P', n, axis, msg, d1, d2, d3, len] => {
                let i = usize::from(*axis == ALT);
                assert_eq!(*d3, 0);
                match (*n, *msg) {
                    (1, 0xFE) => self.motor_version.to_vec(),
                    (1, 0x01) => {
                        let p = (self.pos[i] as i64).rem_euclid(1 << 24) as u32;
                        p.to_be_bytes()[1..].to_vec()
                    }
                    (1, 0x27) if self.takes_pulses => {
                        vec![u8::from(self.now < self.pulse_until[i])]
                    }
                    (1, 0x13) => vec![0xFF],
                    (1, 0x47) => vec![128],
                    (1, 0x40 | 0x41) => vec![0],
                    (3, 0x26) if self.takes_pulses => {
                        self.pulse_until[i] = self.now + u64::from(*d2) * 10;
                        self.pulse_rate[i] = f64::from(*d1 as i8) / 100.0 * 15.04 * per_arcsec;
                        vec![]
                    }
                    (3, 6 | 7) => {
                        let v = f64::from(u16::from_be_bytes([*d1, *d2])) / 4.0 * per_arcsec;
                        self.rate[i] = if *msg == 6 { v } else { -v };
                        if v > 0.0 {
                            if let Some(a) = self.interrupt_on_nudge {
                                a.store(true, Ordering::SeqCst);
                            }
                        }
                        vec![]
                    }
                    (2, 0x24) => {
                        self.rate[i] = 0.0;
                        vec![]
                    }
                    // the motor does not answer: one byte more than asked for
                    _ => {
                        let mut v = vec![0; usize::from(*len) + 1];
                        v[0] = b'#';
                        v
                    }
                }
            }
            other => panic!("the probe sent a command this mount should never get: {other:?}"),
        };
        self.out.extend(reply);
        self.out.push_back(b'#');
    }
}

#[derive(Clone)]
struct Fake(Rc<RefCell<Mount>>);

impl Link for Fake {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.0.borrow_mut().receive(bytes);
        Ok(())
    }
    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let mut m = self.0.borrow_mut();
        m.advance(20);
        // one byte at a time, as a slow line may
        match m.out.pop_front() {
            Some(b) => {
                buf[0] = b;
                Ok(1)
            }
            None => Ok(0),
        }
    }
    fn discard_input(&mut self) {
        self.0.borrow_mut().out.clear();
    }
    fn now_ms(&mut self) -> u64 {
        self.0.borrow().now
    }
    fn sleep_ms(&mut self, ms: u64) {
        self.0.borrow_mut().advance(ms);
    }
}

struct Typist(VecDeque<&'static str>);

impl Console for Typist {
    fn say(&mut self, _: &str) {}
    fn ask(&mut self) -> Option<String> {
        self.0.pop_front().map(|s| format!("{s}\r\n"))
    }
}

fn run(
    mount: Mount,
    typed: &[&'static str],
    abort: &AtomicBool,
) -> (Vec<Vec<u8>>, String, [f64; 2]) {
    let fake = Fake(Rc::new(RefCell::new(mount)));
    let mut con = Typist(typed.iter().copied().collect());
    let mut rep = Report::new(None);
    {
        let mut p = Probe::new(fake.clone(), &mut con, &mut rep, abort);
        if p.answers_echo() {
            p.run();
        }
    }
    let m = fake.0.borrow();
    (m.sent.clone(), rep.lines.join("\n"), m.rate)
}

fn is_move(c: &[u8]) -> bool {
    c.first() == Some(&b'P') && matches!(c[3], 6 | 7 | 0x24 | 0x25 | 0x26)
}

/// Only reads, and the three kinds of movement within their bounds.
fn assert_bounded(sent: &[Vec<u8>]) {
    for c in sent {
        match c[0] {
            b'K' | b'V' | b'm' | b'J' | b'L' | b't' | b'e' | b'E' | b'z' | b'Z' => {}
            b'P' => match c[3] {
                0xFE | 0x01 | 0x13 | 0x27 | 0x47 | 0x40 | 0x41 => assert_eq!(c[1], 1),
                0x26 => assert!(
                    c[5] <= SERIES_TICKS && (c[4] as i8).unsigned_abs() == 50,
                    "{c:?}"
                ),
                6 | 7 => assert!(
                    u16::from_be_bytes([c[4], c[5]]) <= NUDGE_ARCSEC_PER_S * 4,
                    "{c:?}"
                ),
                0x24 => assert_eq!(c[4], 0),
                _ => panic!("unexpected {c:?}"),
            },
            _ => panic!("unexpected {c:?}"),
        }
    }
}

#[test]
fn a_whole_run_on_a_mount_that_takes_pulses() {
    let abort = AtomicBool::new(false);
    let (sent, report, rate) = run(Mount::new(true), &["MOVE", "NUDGE"], &abort);
    assert_bounded(&sent);
    assert_eq!(rate, [0.0, 0.0]);
    let pulses = sent.iter().filter(|c| c[0] == b'P' && c[3] == 0x26).count();
    assert_eq!(pulses, 2 * (2 + 2 * SERIES_PULSES as usize));
    for want in [
        "Hand control version: 4.35",
        "Model: 6/8 SE (code 12)",
        "Motor firmware, azimuth/RA: 35.35",
        "Aligned: yes",
        "Tracking mode: alt-az",
        "Tiny pulse azimuth/RA +50%: ACCEPTED, reported running: yes, position moved +3.",
        "Nudge altitude/Dec -30\"/s: ACCEPTED, position moved -3",
        "Stop sent to both motors and acknowledged.",
        "=== SUMMARY ===",
    ] {
        assert!(report.contains(want), "missing {want:?} in\n{report}");
    }
}

#[test]
fn positions_are_not_recorded() {
    let abort = AtomicBool::new(false);
    let (_, report, _) = run(Mount::new(true), &["MOVE"], &abort);
    // the Az/Alt reply and the motor position bytes
    for line in report
        .lines()
        .filter(|l| l.contains("Az/Alt precise (z)  ") || l.contains("motor position  "))
    {
        assert!(line.contains("not recorded"), "{line}");
    }
    assert!(report.contains("RA/Dec precise (e)"));
}

#[test]
fn a_mount_that_refuses_pulses_gets_no_series() {
    let abort = AtomicBool::new(false);
    let (sent, report, _) = run(Mount::new(false), &["MOVE", ""], &abort);
    assert_bounded(&sent);
    assert_eq!(
        sent.iter().filter(|c| c[0] == b'P' && c[3] == 0x26).count(),
        4
    );
    assert!(
        report.contains("Tiny pulse azimuth/RA +50%: REFUSED"),
        "{report}"
    );
    assert!(report.contains("Longer series altitude/Dec: skipped"));
    assert!(report.contains("guide pulse active?: not supported"));
    assert!(report.contains("nudge: not run"));
    assert!(sent.iter().any(|c| c[..] == fixed_rate_stop(AZ)));
}

#[test]
fn nothing_moves_without_the_typed_word() {
    for typed in [&[""][..], &["move"], &["yes"], &[]] {
        let abort = AtomicBool::new(false);
        let (sent, report, _) = run(Mount::new(true), typed, &abort);
        assert!(!sent.iter().any(|c| is_move(c)), "{typed:?}");
        assert!(report.contains("not run (not confirmed)"));
    }
}

#[test]
fn ctrl_c_during_a_nudge_stops_both_motors() {
    static ABORT: AtomicBool = AtomicBool::new(false);
    let mut mount = Mount::new(true);
    mount.interrupt_on_nudge = Some(&ABORT);
    let (sent, report, rate) = run(mount, &["MOVE", "NUDGE"], &ABORT);
    assert_eq!(rate, [0.0, 0.0]);
    assert!(report.contains("interrupted by the person"));
    assert_eq!(sent.last().unwrap()[..], fixed_rate_stop(ALT));
    assert!(sent.iter().any(|c| c[..] == variable_rate(AZ, true, 0)));
    // nothing is started after the interrupt
    assert_eq!(
        sent.iter()
            .filter(|c| c[0] == b'P' && matches!(c[3], 6 | 7) && c[5] > 0)
            .count(),
        1
    );
}

#[test]
fn a_dropped_probe_stops_the_motors() {
    let abort = AtomicBool::new(false);
    let fake = Fake(Rc::new(RefCell::new(Mount::new(true))));
    let mut con = Typist(VecDeque::new());
    let mut rep = Report::new(None);
    let mut handle = fake.clone();
    let caught = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let mut p = Probe::new(handle.clone(), &mut con, &mut rep, &abort);
        p.send_move("start", &variable_rate(AZ, true, 30)).unwrap();
        panic!("something broke");
    }));
    assert!(caught.is_err());
    assert_eq!(handle.now_ms(), fake.0.borrow().now);
    assert_eq!(fake.0.borrow().rate, [0.0, 0.0]);
}

#[test]
fn a_goto_in_progress_blocks_the_moves() {
    let abort = AtomicBool::new(false);
    let mut mount = Mount::new(true);
    mount.fault = Fault::GotoRunning;
    let (sent, report, _) = run(mount, &["MOVE", "NUDGE"], &abort);
    assert!(!sent.iter().any(|c| is_move(c)));
    assert!(report.contains("doing a Go to"));
}

#[test]
fn a_silent_port_is_not_a_hand_control() {
    let abort = AtomicBool::new(false);
    let mut mount = Mount::new(true);
    mount.fault = Fault::Silent;
    let (sent, _, _) = run(mount, &["MOVE"], &abort);
    assert_eq!(sent, vec![b"KU".to_vec(), b"KU".to_vec()]);
}

#[test]
fn command_bytes_and_wraparound() {
    assert_eq!(
        guide_pulse(AZ, -50, 200),
        [b'P', 3, 16, 0x26, 206, 200, 0, 0]
    );
    assert_eq!(
        variable_rate(ALT, false, 30),
        [b'P', 3, 17, 7, 0, 120, 0, 0]
    );
    assert_eq!(counts_between(0xFF_FFF0, 0x10), 32);
    assert_eq!(counts_between(0x10, 0xFF_FFF0), -32);
}
