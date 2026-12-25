//! A hand control of our own, written from the protocol description, behind the port the driver talks to.
use super::*;
use std::collections::VecDeque;

#[derive(Default)]
struct Hand {
    version: (u8, u8),
    model: u8,
    aligned: bool,
    /// The raw tracking mode byte.
    mode: u8,
    goto_polls: u8,
    ra_dec: (String, String),
    location: [u8; 8],
    time: [u8; 8],
    /// The motors know the guide pulse (0x26) and its question (0x27).
    takes_pulses: bool,
    silent: bool,
    /// Bytes that arrived without being asked for.
    stale: VecDeque<u8>,
    out: VecDeque<u8>,
    /// Every command received.
    got: Vec<Vec<u8>>,
}

impl Hand {
    /// As the first real mount answered (hand control 5.36, model code 11 on a 6SE).
    fn new() -> Hand {
        Hand { version: (5, 36), model: 11, aligned: true, mode: 1, takes_pulses: true, ra_dec: ("40000000".into(), "F0000000".into()), location: [40, 30, 0, 0, 84, 5, 0, 1], time: [13, 30, 0, 12, 24, 26, 256u16.wrapping_sub(6) as u8, 0], ..Default::default() }
    }

    fn answer(&mut self, c: &[u8]) -> Option<Vec<u8>> {
        Some(match c {
            [b'K', x] => vec![*x],
            [b'm'] => vec![self.model],
            [b'V'] => vec![self.version.0, self.version.1],
            [b'J'] => vec![u8::from(self.aligned)],
            [b'L'] => { let going = self.goto_polls > 0; self.goto_polls = self.goto_polls.saturating_sub(1); vec![if going { b'1' } else { b'0' }] }
            [b't'] => vec![self.mode],
            [b'T', m] => { self.mode = *m; vec![] }
            [b'M'] => { self.goto_polls = 0; vec![] }
            [b'e'] => format!("{},{}", self.ra_dec.0, self.ra_dec.1).into_bytes(),
            [c @ (b'r' | b's'), rest @ ..] => {
                let (a, b) = std::str::from_utf8(rest).unwrap().split_once(',').unwrap();
                self.ra_dec = (a.into(), b.into());
                if *c == b'r' { self.goto_polls = 2; }
                vec![]
            }
            [b'w'] => self.location.to_vec(),
            [b'h'] => self.time.to_vec(),
            [b'W', rest @ ..] => { self.location = rest.try_into().unwrap(); vec![] }
            [b'H', rest @ ..] => { self.time = rest.try_into().unwrap(); vec![] }
            [b'P', n, _axis, msg, _, _, _, len] => match (*n, *msg) {
                // "active" while idle, as the real motors answered: the driver must never ask
                (1, 0x27) => vec![1],
                (3, 0x26) if self.takes_pulses => vec![],
                (3, 6 | 7) => vec![],
                // not taken: one byte more than asked for
                _ => vec![0; usize::from(*len) + 1],
            },
            other => panic!("a command this hand control should never get: {other:?}"),
        })
    }
}

impl Port for Hand {
    fn discard_input(&mut self) { self.stale.clear(); self.out.clear(); }
}
impl Read for Hand {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        match self.stale.pop_front().or_else(|| self.out.pop_front()) {
            Some(b) => { buf[0] = b; Ok(1) }
            None => Err(std::io::ErrorKind::TimedOut.into()),
        }
    }
}
impl Write for Hand {
    fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
        self.got.push(b.to_vec());
        if !self.silent {
            if let Some(mut r) = self.answer(b) { r.push(b'#'); self.out.extend(r); }
        }
        Ok(b.len())
    }
    fn flush(&mut self) -> std::io::Result<()> { Ok(()) }
}

/// A mount with the guide pulses turned on, as for the test on a real one.
fn mount(hand: Hand) -> Celestron<Hand> {
    let mut m = Celestron::new(hand, "mock").unwrap().with_guide_pulses(true);
    m.port.got.clear();
    m
}

fn sent(m: &mut Celestron<Hand>) -> Vec<Vec<u8>> { std::mem::take(&mut m.port.got) }

const SID: f64 = SIDEREAL_RATE.0;

#[test]
fn connecting_identifies_and_reads_and_changes_nothing() {
    let m = Celestron::new(Hand::new(), "COM3").unwrap();
    assert_eq!(m.info(), "Celestron NexStar SE (hand control 5.36) on COM3");
    assert_eq!(m.port.got, vec![b"KU".to_vec(), b"m".to_vec(), b"V".to_vec(), b"t".to_vec(), b"J".to_vec()]);
    assert!(m.guide_refused(), "tracking only until a real mount has moved on a pulse");
    let mut old = Hand::new();
    old.version = (2, 2);
    assert!(Celestron::new(old, "mock").err().unwrap().to_string().contains("older than 2.03"));
    let mut silent = Hand::new();
    silent.silent = true;
    assert!(Celestron::new(silent, "mock").err().unwrap().to_string().contains("did not answer"));
}

#[test]
fn the_state_says_alt_az_from_the_tracking_mode_and_slewing_from_the_go_to() {
    let mut m = mount(Hand::new());
    let s = m.state().unwrap();
    assert_eq!((s.tracking, s.slewing, s.alt_az, s.park), (Some(true), Some(false), Some(true), None));
    m.port.mode = 2;
    assert_eq!(m.state().unwrap().alt_az, Some(false));
    // switched off: the last mode seen still says which mount this is
    m.port.mode = 0;
    let s = m.state().unwrap();
    assert_eq!((s.tracking, s.alt_az), (Some(false), Some(false)));
    // never seen: the model says
    let mut h = Hand::new();
    h.mode = 0;
    assert_eq!(mount(h).state().unwrap().alt_az, Some(true));
    let mut h = Hand::new();
    (h.mode, h.model) = (0, 20);
    assert_eq!(mount(h).state().unwrap().alt_az, Some(false));
}

#[test]
fn old_cge_and_advanced_gt_hand_controls_number_the_equatorial_modes_one_and_two() {
    for (model, version, raw, alt_az) in [(5, (3, 1), 1, false), (6, (3, 4), 2, false), (5, (4, 0), 1, true), (11, (3, 2), 1, true)] {
        let mut h = Hand::new();
        (h.model, h.version, h.mode) = (model, version, raw);
        let mut m = mount(h);
        assert_eq!(m.state().unwrap().alt_az, Some(alt_az), "model {model} {version:?}");
        m.set_tracking(false).unwrap();
        m.set_tracking(true).unwrap();
        assert_eq!(m.port.mode, raw, "the same byte goes back");
    }
}

#[test]
fn tracking_is_switched_on_with_the_mode_that_was_seen_and_never_an_invented_one() {
    let mut m = mount(Hand::new());
    m.set_tracking(false).unwrap();
    m.set_tracking(true).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'T', 0], vec![b'T', 1]]);
    let mut h = Hand::new();
    h.mode = 0;
    let mut m = mount(h);
    assert!(m.set_tracking(true).unwrap_err().to_string().contains("on the hand control"));
    assert!(sent(&mut m).is_empty());
}

#[test]
fn an_alt_az_rate_is_the_hand_controls_and_an_equatorial_one_goes_to_the_motor() {
    let mut m = mount(Hand::new());
    assert!(m.tracking_rate_on_hand_control());
    m.set_tracking_rate(TrackingRate::Solar).unwrap();
    assert!(sent(&mut m).is_empty(), "nothing is sent on alt-az");
    for (mode, msg) in [(2, 6), (3, 7)] {
        let mut h = Hand::new();
        (h.model, h.mode) = (20, mode);
        let mut m = mount(h);
        assert!(!m.tracking_rate_on_hand_control());
        m.set_tracking_rate(TrackingRate::Lunar).unwrap();
        assert_eq!(sent(&mut m), vec![vec![b'P', 3, 16, msg, 0xFF, 0xFD, 0, 0]]);
        m.set_tracking(true).unwrap();
        assert_eq!(sent(&mut m), vec![vec![b'T', mode], vec![b'P', 3, 16, msg, 0xFF, 0xFD, 0, 0]]);
    }
}

#[test]
fn positions_and_go_to_use_the_precise_form_and_need_the_alignment() {
    let mut m = mount(Hand::new());
    let (ra, dec) = m.equatorial().unwrap().unwrap();
    assert!((ra - 6.0).abs() < 1e-6 && (dec + 22.5).abs() < 1e-6, "{ra} {dec}");
    m.goto_equatorial(12.0, -30.0).unwrap();
    assert_eq!(sent(&mut m).last().unwrap(), b"r80000000,EAAAAB00");
    assert_eq!(m.state().unwrap().slewing, Some(true));
    let (ra, dec) = m.equatorial().unwrap().unwrap();
    assert!((ra - 12.0).abs() < 1e-5 && (dec + 30.0).abs() < 1e-4, "{ra} {dec}");
    m.sync_equatorial(1.0, 45.0).unwrap();
    assert_eq!(sent(&mut m).last().unwrap()[0], b's');

    m.port.aligned = false;
    m.state().unwrap();
    sent(&mut m);
    for e in [m.goto_equatorial(12.0, 0.0), m.sync_equatorial(12.0, 0.0)] {
        assert!(e.unwrap_err().to_string().contains("align the mount"));
    }
    assert_eq!(m.equatorial().unwrap(), None);
    assert!(sent(&mut m).iter().all(|c| c == b"J"), "only the question is asked");

    let mut h = Hand::new();
    h.version = (4, 9);
    let mut m = mount(h);
    assert!(!m.can_sync());
    assert!(m.sync_equatorial(1.0, 1.0).is_err() && sent(&mut m).is_empty());
}

#[test]
fn site_and_time_are_binary_and_are_not_written_to_an_aligned_mount() {
    let mut m = mount(Hand::new());
    let st = m.read_site_time().unwrap().unwrap();
    assert!((st.latitude_deg.unwrap() - 40.5).abs() < 1e-9);
    assert!((st.longitude_east_deg.unwrap() + (84.0 + 5.0 / 60.0)).abs() < 1e-9, "west is negative");
    assert_eq!(st.utc_offset_minutes, Some(-360));
    // 2026-12-24 13:30:00 at UTC-6
    assert_eq!(st.unix_secs, Some(1_798_140_600));
    // daylight saving: an hour more ahead of UTC
    m.port.time[7] = 1;
    assert_eq!(m.read_site_time().unwrap().unwrap().unix_secs, Some(1_798_137_000));

    let want = SiteTime { latitude_deg: -33.5, longitude_east_deg: 151.25, unix_secs: 1_798_140_600, utc_offset_minutes: 660 };
    sent(&mut m);
    m.set_site_time(&want).unwrap();
    assert!(m.site_time_locked());
    assert_eq!(sent(&mut m), vec![b"J".to_vec()], "an aligned mount keeps what it was aligned with");
    m.port.aligned = false;
    m.set_site_time(&want).unwrap();
    let got = sent(&mut m);
    assert_eq!(got[1], [b"W".as_slice(), &[33, 30, 0, 1, 151, 15, 0, 0]].concat());
    assert_eq!(got[2], [b"H".as_slice(), &[6, 30, 0, 12, 25, 26, 11, 0]].concat());
    // half an hour zones: the instant stays right
    assert_eq!(time_bytes(1_798_140_600, 330).unwrap()[..2], [1, 30]);
    assert_eq!(time_bytes(1_798_140_600, -360).unwrap()[6], 250);
}

#[test]
fn the_pad_switches_tracking_off_and_puts_it_back_when_the_last_axis_stops() {
    let mut m = mount(Hand::new());
    let speed = |x: f64| SlewSpeed::Specific(RadPerSec(x * SID));
    m.slew(Axis::Primary, speed(64.0)).unwrap();
    // 64 x 15.041 arcsec/s x 4 = 3851
    assert_eq!(sent(&mut m), vec![b"t".to_vec(), vec![b'T', 0], vec![b'P', 3, 16, 6, 0x0F, 0x0B, 0, 0]]);
    m.slew(Axis::Secondary, speed(-2.0)).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 17, 7, 0, 120, 0, 0]]);
    let s = m.state().unwrap();
    assert_eq!((s.tracking, s.slewing), (Some(true), Some(true)), "still the tracking mount it was");
    sent(&mut m);
    m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 16, 6, 0, 0, 0, 0]]);
    m.slew(Axis::Secondary, SlewSpeed::zero()).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 17, 6, 0, 0, 0, 0], vec![b'T', 1]]);
    assert_eq!(m.port.mode, 1);
    // with tracking off, the pad leaves it off
    m.set_tracking(false).unwrap();
    m.slew(Axis::Primary, speed(2.0)).unwrap();
    m.slew(Axis::Primary, SlewSpeed::zero()).unwrap();
    assert_eq!(m.port.mode, 0);
    assert!(!m.slewing_speed_supported(RadPerSec(800.0 * SID)));
}

#[test]
fn a_stop_cancels_the_go_to_stops_both_motors_and_leaves_tracking_as_it_was() {
    let mut m = mount(Hand::new());
    m.goto_equatorial(3.0, 3.0).unwrap();
    sent(&mut m);
    m.stop().unwrap();
    assert_eq!(sent(&mut m), vec![b"t".to_vec(), b"M".to_vec(), vec![b'P', 3, 16, 6, 0, 0, 0, 0], vec![b'P', 3, 17, 6, 0, 0, 0, 0], vec![b'T', 1]]);
    m.set_tracking(false).unwrap();
    sent(&mut m);
    m.stop().unwrap();
    assert!(!sent(&mut m).iter().any(|c| c[0] == b'T'), "tracking stays off");
}

#[test]
fn a_guide_pulse_is_timed_by_the_motor() {
    let mut m = mount(Hand::new());
    m.pulse_guide(400, -1_000, RadPerSec(0.5 * SID)).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 16, 0x26, 50, 40, 0, 0], vec![b'P', 3, 17, 0x26, 206, 100, 0, 0]]);
    assert!(m.pulse_guide(2_600, 0, RadPerSec(SID)).is_err());
    assert!(sent(&mut m).is_empty());
    // the guider's own form: the longest pulse; an axis given no speed has its running pulse ended
    m.guide(RadPerSec(0.2 * SID), RadPerSec(0.0)).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 16, 0x26, 20, 255, 0, 0], vec![b'P', 3, 17, 0x26, 0, 1, 0, 0]]);
    m.guide(RadPerSec(0.0), RadPerSec(0.0)).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 16, 0x26, 0, 1, 0, 0]], "only the axis with a pulse of ours");
    m.guide_for(RadPerSec(0.0), RadPerSec(-0.9 * SID), Duration::from_millis(305)).unwrap();
    assert_eq!(sent(&mut m), vec![vec![b'P', 3, 17, 0x26, 166, 31, 0, 0]]);
    m.set_tracking(false).unwrap();
    assert!(m.guide(RadPerSec(SID), RadPerSec(0.0)).unwrap_err().to_string().contains("tracking"));
}

#[test]
fn without_being_asked_for_no_guide_pulse_is_ever_sent() {
    let mut m = Celestron::new(Hand::new(), "mock").unwrap();
    m.port.got.clear();
    let e = m.pulse_guide(100, 100, RadPerSec(SID)).unwrap_err();
    assert!(matches!(e, Error::Unsupported(_)) && e.to_string().contains("guide pulses"), "{e}");
    assert!(m.guide(RadPerSec(0.5 * SID), RadPerSec(0.0)).is_err());
    m.stop().unwrap();
    assert!(sent(&mut m).iter().all(|c| c[0] != b'P' || (c[3] != 0x26 && c[3] != 0x27)));
    assert!(m.pulse_watch(Instant::now() + Duration::from_secs(5)).is_empty() && sent(&mut m).is_empty());
}

#[test]
fn a_motor_that_refuses_the_pulse_is_said_and_never_moved_another_way() {
    let mut h = Hand::new();
    h.takes_pulses = false;
    let mut m = mount(h);
    assert!(!m.guide_refused());
    assert!(matches!(m.guide(RadPerSec(0.5 * SID), RadPerSec(0.0)), Err(Error::Unsupported(_))));
    assert!(m.guide_refused());
    assert!(sent(&mut m).iter().all(|c| c[3] == 0x26), "no slew instead");
    assert!(m.pulse_guide(100, 0, RadPerSec(SID)).is_err() && sent(&mut m).is_empty());
}

#[test]
fn a_late_reply_is_dropped_and_a_missing_one_is_an_error() {
    let mut m = mount(Hand::new());
    m.port.stale.extend(b"1#".iter());
    assert_eq!(m.state().unwrap().slewing, Some(false));
    m.port.silent = true;
    let started = Instant::now();
    assert!(m.state().unwrap_err().to_string().contains("did not answer"));
    assert!(started.elapsed() < Duration::from_secs(6));
}

#[test]
fn a_reply_that_holds_a_hash_is_read_by_its_length() {
    let mut h = Hand::new();
    h.version = (5, 35); // 35 is '#'
    let m = mount(h);
    assert_eq!(m.version, (5, 35));
}
