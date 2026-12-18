//! ZWO AM3/AM5 direct serial driver.
//!
//! Ported from Vidoxide's `mount/zwo.rs` (MIT, (c) 2024 Diego Dompe, based on
//! the ZWO serial protocol spec v1.8). Changes (ADR 0007):
//!   * guide rate is clamped to the mount's 0.1..=0.9 range instead of being
//!     pinned to 0.9 (`max` was used where `min`/`clamp` was intended);
//!     the rate is formatted with one decimal, as INDIGO does;
//!   * sky tracking rate can be selected (`:TQ#` sidereal, `:TS#` solar, `:TL#` lunar);
//!   * `stop()` no longer disables tracking (matches the `Mount` trait contract);
//!   * generic over the I/O object so the protocol is unit-testable.

use skyctl_core::{Axis, Error, LinkInfo, Mount, MountNote, MountSiteTime, MountState, NativePark, ParkState, RadPerSec, Result, SiteTime, SlewSpeed, TrackingRate, SIDEREAL_RATE};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

const END_CHAR: u8 = b'#';
/// The guide-active flag is read this long after a pulse's stop series, then (if still active) this long after it again, then once more
/// after the mount's own stop (docs/project/zwo-ble-protocol.md, "A guide move that does not end", 2026-12-15).
const PULSE_CHECK_1: Duration = Duration::from_millis(400);
const PULSE_CHECK_2: Duration = Duration::from_millis(1000);
const PULSE_CHECK_3: Duration = Duration::from_millis(1600);
/// A guide move is "ours" for this long after our last pulse command; after that a moving mount is somebody else's.
const OURS_WINDOW: Duration = Duration::from_secs(5);
/// A slew of ours (go home, Go to) is judged over only after the mount has said "not slewing" and this long has passed since it was sent; and
/// never later than `OWN_SLEW_LIMIT` (the pad's held move lasts until its stop).
const OWN_SLEW_GRACE: Duration = Duration::from_secs(5);
const OWN_SLEW_LIMIT: Duration = Duration::from_secs(300);
/// `mount_moving_not_ours` at most this often.
const NOT_OURS_EVERY: Duration = Duration::from_secs(60);

/// Whether a `:GU#` reply says "a guide move is active": the digits after `GM` are `0 1 0 <g> 0 0 2 1 1` and `<g>` was `1` for the 14 s of the
/// incident and `0` otherwise. Only `1` counts (other values at that place were seen while slewing: `040400880`).
fn guide_active_flag(flags: &[u8]) -> bool {
    let t = String::from_utf8_lossy(flags);
    t.find("GM").and_then(|i| t.as_bytes().get(i + 2 + 3)).is_some_and(|c| *c == b'1')
}

/// A pulse's stop series is being confirmed: 0 = waiting for the first read, 1 = the series was sent again, 2 = it was sent a second time.
struct PulseWatch { stage: u8, due: Instant, stop_at: Instant, started: Instant }

/// The longest timed guide pulse the mount is given in one command (its own cap, `GUIDE_PULSE_MS`); a longer `pulse_guide` goes in chunks.
const MAX_PULSE_CHUNK_MS: u32 = 3000;

/// A timed pulse of ours that is running (`Mount::pulse_guide`): when the chunk in the mount ends, and what is left to send per axis (signed ms).
struct TimedPulse { end: Instant, left: [i32; 2], started: Instant }

/// The setting of PR 22c: real-length guide pulses for the solar guider (`guide_for`). Off unless `SKYCTL_ZWO_REAL_LENGTH_PULSES` is `1`.
fn real_length_pulses_from_env() -> bool {
    std::env::var("SKYCTL_ZWO_REAL_LENGTH_PULSES").is_ok_and(|v| v.trim() == "1")
}

/// Guide pulse length requested from the mount; the engine re-issues commands, so this is a safety bound.
const GUIDE_PULSE_MS: &str = "3000";

#[derive(Debug, Clone)]
enum Reply {
    None,
    EndsWith(u8),
    /// The reply has `n` segments, each ended by the terminator: read until the n-th (`:GAST#` answers `date#pointing#flags#`).
    Segments(u8, usize),
    Exactly(&'static str),
    /// One character, or `e<code>#` (the park commands, protocol V2.1).
    Status,
}

struct SlewRate { id: char, mult: f64 }

/// Multiples of sidereal rate for `:R<id>#`.
const SLEW_RATES: [SlewRate; 10] = [
    SlewRate { id: '0', mult: 0.25 }, SlewRate { id: '1', mult: 0.5 }, SlewRate { id: '2', mult: 1.0 },
    SlewRate { id: '3', mult: 2.0 }, SlewRate { id: '4', mult: 4.0 }, SlewRate { id: '5', mult: 8.0 },
    SlewRate { id: '6', mult: 20.0 }, SlewRate { id: '7', mult: 60.0 }, SlewRate { id: '8', mult: 720.0 },
    SlewRate { id: '9', mult: 1440.0 },
];

fn choose_slew_rate(speed: &SlewSpeed) -> Option<&'static SlewRate> {
    match speed {
        SlewSpeed::Max(_) => SLEW_RATES.last(),
        SlewSpeed::Specific(s) => {
            let m = (s.0 / SIDEREAL_RATE.0).abs();
            SLEW_RATES.iter().find(|r| (m / r.mult - 1.0).abs() <= 0.01)
        }
    }
}

pub struct Zwo<P: Read + Write + Send> {
    port: P,
    model: String,
    device: String,
    tracking: bool,
    /// Transport kind (`usb`/`ble`) and, for links that can drop, a flag the transport clears when it is lost.
    link_kind: &'static str,
    link_alive: Option<Arc<AtomicBool>>,
    /// Set once `:GMGE#` was refused or unparsable: the place stays unknown and is not asked for again (one warning, no cost per read).
    place_unreadable: bool,
    /// The last `:GU#` reply, verbatim.
    last_flags: Option<String>,
    /// Our last moving guide command and our last stop series, and whether a pulse is open (started, not yet stopped).
    last_move_cmd: Option<Instant>,
    last_stop_cmd: Option<Instant>,
    pulse_open: bool,
    /// A timed pulse (`pulse_guide`) in the mount; its end and its next chunk are handled in `pulse_watch`.
    timed: Option<TimedPulse>,
    /// PR 22c (FIELD-DAY, only if spike P passes; R8 must hold): `guide_for` sends the pulse with its real length, so the mount ends it by itself.
    /// Default OFF for one release (`SKYCTL_ZWO_REAL_LENGTH_PULSES=1` switches it on); off, `guide_for` is `guide` as it always was.
    real_length_pulses: bool,
    watch: Option<PulseWatch>,
    stuck: u32,
    notes: Vec<MountNote>,
    /// Consecutive polls that saw the guide move active, and how many times the guard has already stopped it.
    active_polls: u32,
    runaway_tries: u32,
    last_not_ours: Option<Instant>,
    /// A slew of ours (go home, Go to, the pad's move): (started, ours until). While it lasts the mount's guide flag is not judged (issue #570).
    own_slew: Option<(Instant, Instant)>,
}

impl Zwo<Box<dyn serialport::SerialPort>> {
    pub fn open(device: &str) -> Result<Self> {
        let port = skyctl_core::serial::open(serialport::new(device, 9600)
            .data_bits(serialport::DataBits::Eight)
            .flow_control(serialport::FlowControl::None)
            .parity(serialport::Parity::None)
            .stop_bits(serialport::StopBits::One)
            .timeout(Duration::from_millis(50)))
            .map_err(|e| Error::Mount(format!("opening {device}: {e}")))?;
        Zwo::new(port, device)
    }
}

/// Asks a serial port whether a ZWO mount is behind it (read-only: `:GVP#` at 9600 baud). Returns the model.
pub fn probe(device: &str) -> Option<String> {
    let mut port = skyctl_core::serial::open_simple(device, 9600, Duration::from_millis(400)).ok()?;
    let r = send(&mut port, ":GVP#", Reply::EndsWith(END_CHAR)).ok()?;
    match String::from_utf8_lossy(&r).as_ref() {
        m @ ("AM3" | "AM5") => Some(m.to_string()),
        _ => None,
    }
}

impl<P: Read + Write + Send> Zwo<P> {
    pub fn new(port: P, device: &str) -> Result<Self> {
        Self::with_link(port, device, "usb", None)
    }

    pub fn with_link(mut port: P, device: &str, link_kind: &'static str, link_alive: Option<Arc<AtomicBool>>) -> Result<Self> {
        let model = match send(&mut port, ":GVP#", Reply::EndsWith(END_CHAR)) {
            Ok(b) => match String::from_utf8_lossy(&b).as_ref() {
                m @ ("AM3" | "AM5") => m.to_string(),
                other => format!("unknown ({other})"),
            },
            Err(_) => "unknown (no reply)".into(),
        };
        // Do NOT force a state: the mount may already be tracking (a service restart or update must not stop
        // it), or have been changed with its own buttons. Ask it. (The first version sent `:Td#` here.)
        let tracking = match send(&mut port, ":GU#", Reply::EndsWith(END_CHAR)) {
            Ok(flags) => !flags.contains(&b'n'),
            Err(_) => false,
        };
        Ok(Zwo { port, model, device: device.into(), tracking, link_kind, link_alive, place_unreadable: false, last_flags: None,
            last_move_cmd: None, last_stop_cmd: None, pulse_open: false, timed: None, real_length_pulses: real_length_pulses_from_env(), watch: None, stuck: 0, notes: Vec::new(), active_polls: 0, runaway_tries: 0, last_not_ours: None, own_slew: None })
    }

    fn cmd(&mut self, c: &str) -> Result<()> {
        send(&mut self.port, c, Reply::None).map(|_| ())
    }

    /// The four guide stops, all of them (a guide pulse of the mount is ended by its own axis stop).
    fn stop_series(&mut self) -> Result<()> {
        for c in [":Mge0000#", ":Mgw0000#", ":Mgn0000#", ":Mgs0000#"] { self.cmd(c)?; }
        Ok(())
    }

    /// Sends the next chunk of the timed pulse (at most `MAX_PULSE_CHUNK_MS` per axis) and sets when it runs out.
    fn send_timed_chunk(&mut self, now: Instant) -> Result<()> {
        let Some(t) = self.timed.as_mut() else { return Ok(()) };
        let mut sent = [0u32; 2];
        let mut cmds = Vec::new();
        for (i, (plus, minus)) in [('e', 'w'), ('n', 's')].into_iter().enumerate() {
            let v = t.left[i];
            if v == 0 { continue; }
            let chunk = v.unsigned_abs().min(MAX_PULSE_CHUNK_MS);
            sent[i] = chunk;
            t.left[i] = v.signum() * (v.unsigned_abs() - chunk) as i32;
            cmds.push(format!(":Mg{}{:04}#", if v > 0 { plus } else { minus }, chunk));
        }
        t.end = now + Duration::from_millis(sent[0].max(sent[1]) as u64);
        for c in cmds {
            if let Err(e) = self.cmd(&c) { self.timed = None; self.pulse_open = false; return Err(e); }
        }
        self.last_move_cmd = Some(Instant::now());
        Ok(())
    }

    /// Called every turn: a timed pulse whose chunk has run out gets its next chunk, or ends (the guide flag is then read as after a stop series).
    fn timed_pulse_step(&mut self, now: Instant) {
        let Some(t) = self.timed.as_ref() else { return };
        if now < t.end { return; }
        if t.left != [0, 0] {
            let _ = self.send_timed_chunk(now);
            return;
        }
        let started = t.started;
        self.timed = None;
        self.pulse_open = false;
        self.last_stop_cmd = Some(now);
        self.watch = Some(PulseWatch { stage: 0, due: now + PULSE_CHECK_1, stop_at: now, started });
    }

    fn begin_own_slew(&mut self, limit: Duration) {
        let now = Instant::now();
        self.own_slew = Some((now, now + limit));
    }

    fn guide_flag(&mut self) -> Result<bool> {
        let f = send(&mut self.port, ":GU#", Reply::EndsWith(END_CHAR))?;
        self.last_flags = Some(String::from_utf8_lossy(&f).trim_end_matches('#').to_string());
        Ok(guide_active_flag(&f))
    }

    /// A guide move seen on in two polls in a row with no pulse of ours open: if we pulsed in the last `OURS_WINDOW`, it is ours that did not
    /// end: stop it (the series, again on the next poll that still sees it, then only the event: `:Q#` is never sent, it may stop tracking and was never checked on an AM3). Otherwise (a hand controller, ASIAIR, PHD2) NOTHING is sent:
    /// only `mount_moving_not_ours`, at most once a minute (ADR 0030).
    fn runaway_guard(&mut self, active: bool, slewing: Option<bool>, now: Instant) {
        if !active {
            self.active_polls = 0;
            self.runaway_tries = 0;
            return;
        }
        // a slew of ours (go home, Go to, the pad) may raise the guide flag too: it is ours, not judged (issue #570). It ends when the mount
        // says it no longer slews (after a short grace) or at its time limit.
        if let Some((started, until)) = self.own_slew {
            if now < until && !(slewing == Some(false) && now.saturating_duration_since(started) >= OWN_SLEW_GRACE) {
                self.active_polls = 0;
                return;
            }
            self.own_slew = None;
        }
        self.active_polls += 1;
        if self.active_polls < 2 || self.pulse_open || self.watch.is_some() { return; }
        let last = self.last_move_cmd.into_iter().chain(self.last_stop_cmd).max();
        let ran_ms = last.map_or(0, |t| now.saturating_duration_since(t).as_millis() as u64);
        if last.is_some_and(|t| now.saturating_duration_since(t) <= OURS_WINDOW) {
            let by = match self.runaway_tries {
                0 => { let _ = self.stop_series(); Some("stop_series_again") }
                1 => { let _ = self.stop_series(); Some("stop_series_twice") }
                _ => None,
            };
            self.runaway_tries += 1;
            self.active_polls = 1; // the next poll that still sees it escalates
            self.stuck += 1;
            self.notes.push(MountNote { kind: "guide_pulse_stuck", ran_ms, ended_by: by });
        } else if self.last_not_ours.is_none_or(|t| now.saturating_duration_since(t) >= NOT_OURS_EVERY) {
            self.last_not_ours = Some(now);
            self.notes.push(MountNote { kind: "mount_moving_not_ours", ran_ms: 0, ended_by: None });
        }
    }
}

impl<P: Read + Write + Send> Drop for Zwo<P> {
    fn drop(&mut self) {
        let _ = self.stop();
    }
}

impl<P: Read + Write + Send> Mount for Zwo<P> {
    fn link(&self) -> Option<LinkInfo> {
        Some(LinkInfo { kind: self.link_kind, up: self.link_alive.as_ref().map_or(true, |a| a.load(Ordering::Relaxed)) })
    }

    /// The pulse-end confirmation (ADR 0030's rules: only a move of ours is stopped): the AM3 was seen to keep a guide move running for 14 s after
    /// the stop series was acknowledged. Read the mount's guide flag after the stop; if it is still on, send the series again, then once more
    /// (which does not change tracking), and say so. A clear flag at the first read ends the check: one read (about 75 ms over Bluetooth) per pulse.
    fn pulse_watch(&mut self, now: Instant) -> Vec<MountNote> {
        let mut out = std::mem::take(&mut self.notes);
        self.timed_pulse_step(now);
        let Some(w) = self.watch.as_ref() else { return out };
        if now < w.due { return out; }
        let (stage, stop_at, started) = (w.stage, w.stop_at, w.started);
        let ran_ms = now.saturating_duration_since(started).as_millis() as u64;
        match self.guide_flag() {
            Err(_) => self.watch = None, // cannot tell: nothing to confirm
            Ok(false) => {
                self.watch = None;
                if stage > 0 {
                    self.stuck += 1;
                    out.push(MountNote { kind: "guide_pulse_stuck", ran_ms, ended_by: Some(if stage == 1 { "stop_series_again" } else { "stop_series_twice" }) });
                }
            }
            Ok(true) => match stage {
                0 => {
                    let _ = self.stop_series();
                    self.watch = Some(PulseWatch { stage: 1, due: stop_at + PULSE_CHECK_2, stop_at, started });
                }
                1 => {
                    let _ = self.stop_series();
                    self.watch = Some(PulseWatch { stage: 2, due: stop_at + PULSE_CHECK_3, stop_at, started });
                }
                _ => {
                    self.watch = None;
                    self.stuck += 1;
                    out.push(MountNote { kind: "guide_pulse_stuck", ran_ms, ended_by: None });
                }
            },
        }
        out
    }

    fn pulses_stuck(&self) -> u32 { self.stuck }

    fn raw_flags(&self) -> Option<String> { self.last_flags.clone() }

    fn info(&self) -> String { format!("ZWO {} on {}", self.model, self.device) }

    fn slew_speeds(&self) -> Vec<f64> { SLEW_RATES.iter().map(|r| r.mult).collect() }

    /// `:GU#` flags: `n` = tracking OFF, `N` = not slewing, `H` = at home, `Z` = alt-az mode; `:Gps#` = park state
    /// (0 not parked, 1 parking, 2 parked, 3 park error: unknown to us, the engine sees a park that did not happen). A parked mount reports no `N`,
    /// which is not a slew.
    fn state(&mut self) -> Result<MountState> {
        let flags = send(&mut self.port, ":GU#", Reply::EndsWith(END_CHAR))?;
        let has = |c: u8| flags.contains(&c);
        let park = send(&mut self.port, ":Gps#", Reply::EndsWith(END_CHAR)).ok().and_then(|r| match r.first() {
            Some(b'0') => Some(ParkState::Unparked),
            Some(b'1') => Some(ParkState::Parking),
            Some(b'2') => Some(ParkState::Parked),
            _ => None,
        });
        let parked = park == Some(ParkState::Parked);
        let slewing = !has(b'N') && !parked;
        let at_home = has(b'H');
        self.tracking = !has(b'n');
        self.last_flags = Some(String::from_utf8_lossy(&flags).trim_end_matches('#').to_string());
        self.runaway_guard(guide_active_flag(&flags), Some(slewing), Instant::now());

        Ok(MountState { tracking: Some(self.tracking), slewing: Some(slewing), at_home: Some(at_home), park, alt_az: Some(has(b'Z')) })
    }

    /// Pointing from `:GAST#`, whose reply is `<date&time&offset>#<RA&Dec>#<flags>#` (read-only query).
    fn equatorial(&mut self) -> Result<Option<(f64, f64)>> {
        let r = send(&mut self.port, ":GAST#", Reply::Segments(END_CHAR, 3))?;
        Ok(parse_gast_pointing(&String::from_utf8_lossy(&r)))
    }

    /// The clock from `:GAST#` (`MM/DD/YY&HH:MM:SS&+06:00#...`: the mount's LOCAL date and time, and the offset with the opposite sign to the
    /// usual one) and the stored site from `:GMGE#` (`<lat>&<lon>#`, longitude west-positive; both read-only getters of the official app,
    /// `docs/project/zwo-ble-protocol.md`). The reply of `:GMGE#` was not yet confirmed on a real mount: if it is refused or cannot be
    /// parsed, one warning is logged, the place stays unknown and it is not asked for again; the clock read never fails because of it.
    fn read_site_time(&mut self) -> Result<Option<MountSiteTime>> {
        let r = send(&mut self.port, ":GAST#", Reply::Segments(END_CHAR, 3))?;
        let text = String::from_utf8_lossy(&r).to_string();
        let (unix_secs, utc_offset_minutes) = parse_gast_time(&text).ok_or_else(|| Error::Mount(format!(":GAST# answered {text:?}, expected date&time&offset first")))?;
        let mut place = (None, None);
        if !self.place_unreadable {
            let what = match send(&mut self.port, ":GMGE#", Reply::EndsWith(END_CHAR)) {
                Ok(b) => {
                    let t = String::from_utf8_lossy(&b).to_string();
                    match parse_gmge(&t) {
                        Some((la, lo)) => { place = (Some(la), Some(lo)); None }
                        None => Some(format!("answered {t:?}, which is not <lat>&<lon>")),
                    }
                }
                Err(e) => Some(format!("failed: {e}")),
            };
            if let Some(w) = what {
                self.place_unreadable = true;
                eprintln!("warning: ZWO :GMGE# (the mount's stored place) {w}; the mount's place is reported as unknown");
            }
        }
        Ok(Some(MountSiteTime { latitude_deg: place.0, longitude_east_deg: place.1, unix_secs: Some(unix_secs), utc_offset_minutes: Some(utc_offset_minutes) }))
    }

    fn can_set_site_time(&self) -> bool { true }

    /// `:SMGE<lat>&<lon>#` and `:SMTI<MM/DD/YY>&<hh:mm:ss>&<offset>#`, as the official app sends them. Longitude is
    /// west-positive; the UTC offset is sent with the opposite sign (a site at UTC-6 as `+06:00`).
    fn set_site_time(&mut self, st: &SiteTime) -> Result<()> {
        send(&mut self.port, &format!(":SMGE{}&{}#", fmt_dms(st.latitude_deg, 2), fmt_dms(-st.longitude_east_deg, 3)), Reply::Exactly("1"))?;
        let (y, mo, d, h, mi, s) = civil(st.unix_secs + st.utc_offset_minutes as i64 * 60);
        let off = -st.utc_offset_minutes;
        let time = format!("{mo:02}/{d:02}/{:02}&{h:02}:{mi:02}:{s:02}&{}{:02}:{:02}", y.rem_euclid(100), if off >= 0 { '+' } else { '-' }, off.abs() / 60, off.abs() % 60);
        send(&mut self.port, &format!(":SMTI{time}#"), Reply::Exactly("1")).map(|_| ())
    }

    /// LX200 GoTo as INDIGO does it: `:Sr<hh:mm:ss>#` -> `1`, `:Sd<sdd*mm:ss>#` -> `1`, `:MS#` -> `0` (slewing).
    fn goto_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let secs = (ra_hours.rem_euclid(24.0) * 3600.0).round() as u32 % 86400;
        send(&mut self.port, &format!(":Sr{:02}:{:02}:{:02}#", secs / 3600, secs % 3600 / 60, secs % 60), Reply::Exactly("1"))?;
        send(&mut self.port, &format!(":Sd{}#", fmt_dms(dec_deg, 2)), Reply::Exactly("1"))?;
        send(&mut self.port, ":MS#", Reply::Exactly("0")).map_err(|e| Error::Mount(format!("the mount refused the GoTo: {e}")))?;
        self.begin_own_slew(OWN_SLEW_LIMIT);
        self.tracking = false; // a GoTo ends with the mount stopped until tracking is switched on again
        Ok(())
    }

    /// ZWO mount serial protocol v2.1: `:Sr`, `:Sd` set the target, `:CM#` syncs the mount's pointing to it and answers `N/A#` (done) or `e<code>#`.
    /// The mount refuses a sync when it is moving (4), below the horizon (5) or the height limit (6), without time and place (7), after tracking past the
    /// meridian (8), or when the target and where it points are on different sides of the meridian (9).
    fn sync_equatorial(&mut self, ra_hours: f64, dec_deg: f64) -> Result<()> {
        let secs = (ra_hours.rem_euclid(24.0) * 3600.0).round() as u32 % 86400;
        send(&mut self.port, &format!(":Sr{:02}:{:02}:{:02}#", secs / 3600, secs % 3600 / 60, secs % 60), Reply::Exactly("1"))?;
        send(&mut self.port, &format!(":Sd{}#", fmt_dms(dec_deg, 2)), Reply::Exactly("1"))?;
        let r = send(&mut self.port, ":CM#", Reply::EndsWith(b'#'))?;
        let r = String::from_utf8_lossy(&r).to_string();
        match sync_error(&r) {
            None => Ok(()),
            Some(why) => Err(Error::Mount(format!("the mount refused the sync: {why}"))),
        }
    }

    fn can_sync(&self) -> bool { true }

    /// Measured on a real AM3 across a flip (2026-12-12 calibrations before and after it, 2026-12-13 pulses after another): the right ascension
    /// direction reverses in the picture and the declination direction does not. The AM5 shares the protocol and is assumed the same (not measured).
    fn dec_guide_follows_pier(&self) -> bool { true }

    /// The park commands of ZWO's Serial Communication Protocol V2.1 (`:hP#`, `:Sp01#`, `:Spu#`, `:Gps#`), used the way INDIGO's `mount_asi` driver
    /// uses them: the park starts from home. None of them has been run on a real mount by us (docs/project/hardware-checklist.md). An unknown model
    /// gets the box's park instead.
    fn native_park(&self) -> Option<NativePark> {
        matches!(self.model.as_str(), "AM3" | "AM5").then_some(NativePark { starts_from_home: true })
    }

    /// `:hP#` has no reply; `:Gps#` (read by `state`) tells what became of it.
    fn park(&mut self) -> Result<()> {
        self.cmd(":hP#")?;
        self.begin_own_slew(OWN_SLEW_LIMIT);
        self.tracking = false;
        Ok(())
    }

    fn unpark(&mut self) -> Result<()> {
        let r = send(&mut self.port, ":Spu#", Reply::Status)?;
        match r.as_slice() {
            b"1" => Ok(()),
            other => Err(Error::Mount(format!("the mount would not unpark: {}", park_refusal(other)))),
        }
    }

    /// `:Sp01#` stores the current position. 1 is success; 2 ("already set": the same position) is one too.
    fn set_park_position(&mut self) -> Result<()> {
        let r = send(&mut self.port, ":Sp01#", Reply::Status)?;
        match r.as_slice() {
            b"1" | b"2" => Ok(()),
            other => Err(Error::Mount(format!("the mount would not set the park position: {}", park_refusal(other)))),
        }
    }

    fn go_home(&mut self) -> Result<()> {
        self.cmd(":hC#")?;
        self.begin_own_slew(OWN_SLEW_LIMIT);
        self.tracking = false;
        Ok(())
    }

    fn set_tracking(&mut self, enabled: bool) -> Result<()> {
        if let Err(e) = send(&mut self.port, if enabled { ":Te#" } else { ":Td#" }, Reply::Exactly("1")) {
            // the mount answers 0 when it will not: say why instead of "expected 1, got 0"
            return Err(match (&e, enabled) {
                (Error::Mount(m), true) if m.contains("got \"0\"") => {
                    let why = self.why_not_tracking().unwrap_or_else(|| "it gave no reason".into());
                    Error::Mount(format!("the mount would not start tracking: {why}"))
                }
                (Error::Mount(m), false) if m.contains("got \"0\"") => Error::Mount("the mount would not stop tracking: it is slewing or going to its home position (press STOP first)".into()),
                _ => e,
            });
        }
        self.tracking = enabled;
        Ok(())
    }

    fn query(&mut self, what: &str) -> Result<String> {
        // read-only getters only (the protocol's `G` commands that take no argument)
        const ALLOWED: [&str; 15] = ["GAT", "GTa", "GT", "GU", "Gps", "GVP", "GV", "GLC", "GLH", "GLL", "GR", "GD", "GAST", "GMGE", "GMTI"];
        if !ALLOWED.contains(&what) {
            return Err(Error::Unsupported(format!("query {what}: allowed are {}", ALLOWED.join(", "))));
        }
        let cmd = format!(":{what}#");
        let reply = if what == "GAST" { send(&mut self.port, &cmd, Reply::Segments(b'#', 3)) } else { send(&mut self.port, &cmd, Reply::EndsWith(END_CHAR)) }?;
        Ok(String::from_utf8_lossy(&reply).to_string())
    }

    fn why_not_tracking(&mut self) -> Option<String> {
        let r = self.query("GAT").ok()?;
        Some(explain_tracking_status(&r))
    }

    fn set_tracking_rate(&mut self, rate: TrackingRate) -> Result<()> {
        self.cmd(match rate {
            TrackingRate::Sidereal => ":TQ#",
            TrackingRate::Solar => ":TS#",
            TrackingRate::Lunar => ":TL#",
        })
    }

    /// `:GT#` answers a digit: 0 sidereal, 1 lunar, 2 solar (read on a real AM3, 2026-11-26).
    fn tracking_rate(&mut self) -> Result<Option<TrackingRate>> {
        let r = send(&mut self.port, ":GT#", Reply::EndsWith(END_CHAR))?;
        Ok(match r.first() {
            Some(b'0') => Some(TrackingRate::Sidereal),
            Some(b'1') => Some(TrackingRate::Lunar),
            Some(b'2') => Some(TrackingRate::Solar),
            _ => None,
        })
    }

    /// Positive axis 1 is `:Mge#` (east) and positive axis 2 is `:Mgn#` (north) below.
    fn guide_sky_signs(&self) -> Option<(f64, f64)> { Some((1.0, 1.0)) }

    fn guide(&mut self, a1: RadPerSec, a2: RadPerSec) -> Result<()> {
        let moving = !(a1.is_zero() && a2.is_zero());
        if !moving { self.timed = None; } // a stop of ours ends a real-length pulse the guider asked for (22c); the series below closes it
        if moving && !self.tracking {
            return Err(Error::Mount("cannot guide when tracking is disabled".into()));
        }
        if a1.is_zero() {
            self.cmd(":Mge0000#")?;
            self.cmd(":Mgw0000#")?;
        }
        if a2.is_zero() {
            self.cmd(":Mgn0000#")?;
            self.cmd(":Mgs0000#")?;
        }
        if moving {
            // The mount has a single guide rate for both axes: use the larger request.
            let mult = (a1.0.abs().max(a2.0.abs()) / SIDEREAL_RATE.0).clamp(0.1, 0.9);
            self.cmd(&format!(":Rg{mult:.1}#"))?;
        }
        if moving {
            self.last_move_cmd = Some(Instant::now());
            self.pulse_open = true;
            self.watch = None; // a new pulse: the flag is expected to be on
        } else if self.pulse_open {
            // the stop series above ended a pulse of ours: read the mount's own guide flag shortly after (`pulse_watch`)
            let now = Instant::now();
            self.pulse_open = false;
            self.last_stop_cmd = Some(now);
            self.watch = Some(PulseWatch { stage: 0, due: now + PULSE_CHECK_1, stop_at: now, started: self.last_move_cmd.unwrap_or(now) });
        }
        if a1.0 > 0.0 { self.cmd(&format!(":Mge{GUIDE_PULSE_MS}#"))?; }
        else if a1.0 < 0.0 { self.cmd(&format!(":Mgw{GUIDE_PULSE_MS}#"))?; }
        if a2.0 > 0.0 { self.cmd(&format!(":Mgn{GUIDE_PULSE_MS}#"))?; }
        else if a2.0 < 0.0 { self.cmd(&format!(":Mgs{GUIDE_PULSE_MS}#"))?; }
        Ok(())
    }

    /// PR 22c, FIELD-DAY: only if spike P passes and R8 holds, and only with the setting on (default off, one release). The solar guider's pulse
    /// is then `:Mg<e|w|n|s><ms>#` with the real length (`pulse_guide`), so the mount ends it by itself even if the engine stalls before its stop
    /// (the stop `guide(0, 0)` that the guider sends afterwards is kept as the safety net). Off: exactly `guide`, as before.
    fn guide_for(&mut self, a1: RadPerSec, a2: RadPerSec, duration: Duration) -> Result<()> {
        if !self.real_length_pulses { return self.guide(a1, a2); }
        let ms = (duration.as_millis() as i32).clamp(1, 9999);
        let signed = |a: RadPerSec| if a.0 > 0.0 { ms } else if a.0 < 0.0 { -ms } else { 0 };
        let rate = RadPerSec(a1.0.abs().max(a2.0.abs()));
        self.pulse_guide(signed(a1), signed(a2), rate)
    }

    /// A guide pulse the MOUNT ends: `:Mg<e|w|n|s><ms>#` with the real length (the AM3's own cap is 3000 ms, so a longer one goes in chunks of at most
    /// 3000 ms, the next one sent from `pulse_watch` when the previous one has run out). No stop series is sent at the end: the mount ends
    /// the move, and what ZWO's firmware did in the 2026-12-15 incident is still watched: when a pulse (or its last chunk) has run out, `pulse_watch`
    /// reads the guide flag at +0.4 s and, if it is still on, sends the stop series again (the stuck-pulse window, kept as it is for `guide`).
    /// While a timed pulse runs `pulse_open` is set, so the runaway guard does not take it for a move that does not end. An axis with 0 ms is left
    /// alone (no stop is sent, so a pulse running there is not cut). The guide rate is `:Rg<x>#` as in `guide` (clamped to 0.1 to 0.9 sidereal),
    /// sent once before the first chunk. Length resolution below 100 ms and the real effect of `:Mge<short>#` on a real AM3 are NOT measured (spike P).
    fn pulse_guide(&mut self, axis1_ms: i32, axis2_ms: i32, rate: RadPerSec) -> Result<()> {
        if axis1_ms == 0 && axis2_ms == 0 { return Ok(()); }
        if !self.tracking {
            return Err(Error::Mount("cannot guide when tracking is disabled".into()));
        }
        let mult = (rate.0.abs() / SIDEREAL_RATE.0).clamp(0.1, 0.9);
        self.cmd(&format!(":Rg{mult:.1}#"))?;
        let now = Instant::now();
        self.watch = None; // a new pulse: the flag is expected to be on
        self.pulse_open = true;
        self.timed = Some(TimedPulse { end: now, left: [axis1_ms, axis2_ms], started: now });
        self.send_timed_chunk(now)
    }

    fn slew(&mut self, axis: Axis, speed: SlewSpeed) -> Result<()> {
        if speed.is_zero() {
            self.own_slew = None;
            return self.cmd(":Q#");
        }
        let rate = choose_slew_rate(&speed).ok_or_else(|| Error::Unsupported("slewing speed".into()))?;
        self.cmd(&format!(":R{}#", rate.id))?;
        let dir = match (axis, speed.positive()) {
            (Axis::Primary, true) => "e",
            (Axis::Primary, false) => "w",
            (Axis::Secondary, true) => "n",
            (Axis::Secondary, false) => "s",
        };
        self.begin_own_slew(Duration::from_secs(3700));
        self.cmd(&format!(":M{dir}#"))
    }

    fn slewing_speed_supported(&self, speed: RadPerSec) -> bool {
        choose_slew_rate(&SlewSpeed::Specific(speed)).is_some()
    }

    fn stop(&mut self) -> Result<()> {
        self.timed = None;
        self.cmd(":Q#")
    }
}

/// Why a park command was refused (the "Park error codes" of the protocol, or an `e<code>`).
fn park_refusal(reply: &[u8]) -> String {
    match reply {
        b"0" => "it answered no".into(),
        b"3" => "it holds as many park positions as it can".into(),
        b"4" => "it is not in equatorial mode".into(),
        b"5" => "it has not been homed since it was switched on (Send home once, then try again)".into(),
        b"8" => "invalid parameter".into(),
        b"9" => "it is moving".into(),
        other => format!("it answered {}", String::from_utf8_lossy(other).trim_end_matches('#')),
    }
}

/// The RA/Dec part of a `:GAST#` reply: `11/21/26&15:20:38&+06:00#01:47:36&+90*00:00#nNHGM040400880#`.
/// `:GAT#` answers `0` (tracking off, no fault), `1` (tracking) or `e<code>` (it stopped, or would not start, and why).
pub fn explain_tracking_status(reply: &str) -> String {
    let r = reply.trim().trim_end_matches('#');
    match r {
        "1" => "it is tracking".into(),
        "0" => "tracking is off and the mount reports no fault (it was switched off, or it is at its home position)".into(),
        "e3" => "it is going home, slewing or doing a Go to".into(),
        "e4" => "it is moving".into(),
        "e5" => "the target is below the horizon".into(),
        "e6" => "the target is below the mount's altitude limit".into(),
        "e7" => "the mount's time and place are not set: do a Go to (it sends them) or set the site".into(),
        "e8" => "the mount has passed its meridian limit while tracking: flip the mount (Aim > Meridian flip), or change the meridian setting in the mount's own app".into(),
        other => format!("the mount reported {other} (see the ZWO protocol's error codes)"),
    }
}

fn parse_gast_pointing(reply: &str) -> Option<(f64, f64)> {
    let part = reply.split('#').nth(1)?;
    let (ra, dec) = part.split_once('&')?;
    let mut r = ra.split(':').map(|v| v.trim().parse::<f64>());
    let ra_h = r.next()?.ok()? + r.next()?.ok()? / 60.0 + r.next()?.ok()? / 3600.0;
    let sign = if dec.trim_start().starts_with('-') { -1.0 } else { 1.0 };
    let d = dec.trim_start_matches(['+', '-']);
    let (deg, rest) = d.split_once('*')?;
    let (min, sec) = rest.split_once(':')?;
    Some((ra_h, sign * (deg.parse::<f64>().ok()? + min.parse::<f64>().ok()? / 60.0 + sec.parse::<f64>().ok()? / 3600.0)))
}

/// The date and time part of a `:GAST#` reply, `11/21/26&15:20:38&+06:00#...`, as (Unix seconds, local-minus-UTC minutes). The mount's
/// date and time are local time and its offset is sent with the opposite sign (`+06:00` is UTC-6), as `set_site_time` writes them.
fn parse_gast_time(reply: &str) -> Option<(i64, i32)> {
    let mut f = reply.split('#').next()?.split('&');
    let (date, time, off) = (f.next()?, f.next()?, f.next()?);
    let mut d = date.split('/').map(|v| v.trim().parse::<i64>());
    let (mo, day, yy) = (d.next()?.ok()?, d.next()?.ok()?, d.next()?.ok()?);
    let mut t = time.split(':').map(|v| v.trim().parse::<i64>());
    let (h, mi, sec) = (t.next()?.ok()?, t.next()?.ok()?, t.next()?.ok()?);
    let off = off.trim();
    let sign = match off.as_bytes().first()? { b'+' => 1, b'-' => -1, _ => return None };
    let (oh, om) = off[1..].split_once(':')?;
    let mount_off = sign * (oh.parse::<i32>().ok()? * 60 + om.parse::<i32>().ok()?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&day) || !(0..=23).contains(&h) || !(0..=59).contains(&mi) || !(0..=60).contains(&sec) {
        return None;
    }
    let local = days_from_civil(2000 + yy, mo as u32, day as u32) * 86400 + h * 3600 + mi * 60 + sec;
    let utc_offset_minutes = -mount_off;
    Some((local - utc_offset_minutes as i64 * 60, utc_offset_minutes))
}

/// The `:GMGE#` reply, `<lat>&<lon>#` (`+09*55:12&+084*08:58#`, longitude WEST-positive), as (latitude, longitude east) in degrees.
/// Tolerant: `*`, a degree sign, `:` or spaces between the parts, a sign or none, seconds or none, decimal degrees.
fn parse_gmge(reply: &str) -> Option<(f64, f64)> {
    let mut f = reply.split('#').next()?.split('&');
    let (lat, lon) = (parse_dms(f.next()?)?, parse_dms(f.next()?)?);
    if f.next().is_some() || lat.abs() > 90.0 || lon.abs() > 360.0 {
        return None;
    }
    let east = -lon;
    Some((lat, if east > 180.0 { east - 360.0 } else if east < -180.0 { east + 360.0 } else { east }))
}

/// `[+-]dd[*:°' ]mm[:' ]ss["]` with minutes and seconds optional, to degrees.
fn parse_dms(text: &str) -> Option<f64> {
    let t = text.trim();
    let (neg, rest) = match t.as_bytes().first()? { b'-' => (true, &t[1..]), b'+' => (false, &t[1..]), _ => (false, t) };
    let parts: Vec<f64> = rest.split(|c: char| matches!(c, '*' | ':' | '°' | '\'' | '"' | ' ' | 'd' | 'm' | 's')).filter(|p| !p.is_empty()).map(|p| p.parse::<f64>().ok()).collect::<Option<_>>()?;
    if parts.is_empty() || parts.len() > 3 || parts.iter().any(|p| !p.is_finite() || *p < 0.0) || parts.iter().skip(1).any(|p| *p >= 60.0) {
        return None;
    }
    let v = parts.iter().enumerate().map(|(i, p)| p / 60f64.powi(i as i32)).sum::<f64>();
    Some(if neg { -v } else { v })
}

/// Days since 1970-01-01 of a civil date (the inverse of `civil`).
fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// `±dd*mm:ss` (`deg_width` digits of degrees), rounded to the nearest arcsecond.
fn fmt_dms(deg: f64, deg_width: usize) -> String {
    let total = (deg.abs() * 3600.0).round() as u32;
    format!("{}{:0w$}*{:02}:{:02}", if deg < 0.0 { '-' } else { '+' }, total / 3600, total % 3600 / 60, total % 60, w = deg_width)
}

/// Civil date and time (UTC arithmetic) of a Unix timestamp: (year, month, day, hour, minute, second).
fn civil(secs: i64) -> (i64, u32, u32, u32, u32, u32) {
    let days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400) as u32;
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    (y, m, d, rem / 3600, rem % 3600 / 60, rem % 60)
}

/// What a `:CM#` reply says: `None` for `N/A#` (done), otherwise the reason from the protocol's error table (`e<code>#`).
fn sync_error(reply: &str) -> Option<String> {
    let r = reply.trim().trim_end_matches('#');
    if r == "N/A" { return None; }
    let code = r.strip_prefix('e').and_then(|c| c.parse::<u8>().ok());
    Some(match code {
        Some(1) => "a value was out of range".into(),
        Some(2) => "a value was badly formed".into(),
        Some(3) => "the mount is going to zero, slewing or doing a Go to".into(),
        Some(4) => "the mount is moving".into(),
        Some(5) => "the target is below the horizon".into(),
        Some(6) => "the target is below the height limit".into(),
        Some(7) => "the mount does not have the time and place yet".into(),
        Some(8) => "the mount has tracked past the meridian since it was positioned: do a Go to again".into(),
        Some(9) => "the target and where the mount points are on different sides of the meridian".into(),
        Some(10) => "the altitude of the alt-azimuth mount is reversed".into(),
        Some(11) => "syncing is not allowed inside the polar circle".into(),
        Some(c) => format!("error {c}"),
        None => format!("it answered {reply:?}"),
    })
}

fn send<T: Read + Write>(dev: &mut T, cmd: &str, reply: Reply) -> Result<Vec<u8>> {
    let started = std::time::Instant::now();
    let r = send_raw(dev, cmd, reply);
    match &r {
        Ok(b) => crate::trace::record(cmd, Ok(&String::from_utf8_lossy(b)), started),
        Err(e) => crate::trace::record(cmd, Err(&e.to_string()), started),
    }
    r
}

fn send_raw<T: Read + Write>(dev: &mut T, cmd: &str, reply: Reply) -> Result<Vec<u8>> {
    dev.write_all(cmd.as_bytes()).map_err(|e| Error::Mount(format!("write {cmd}: {e}")))?;
    let expected_len = match &reply {
        Reply::None => return Ok(vec![]),
        Reply::Exactly(s) => Some(s.len()),
        Reply::EndsWith(_) | Reply::Segments(..) | Reply::Status => None,
    };
    let mut buf = Vec::new();
    loop {
        let mut b = [0u8; 1];
        dev.read_exact(&mut b).map_err(|e| Error::Mount(format!("cmd {cmd}: no reply ({e})")))?;
        buf.push(b[0]);
        if buf.len() > 1024 {
            return Err(Error::Mount("reply too long".into()));
        }
        match &reply {
            Reply::EndsWith(c) if b[0] == *c => { buf.pop(); break; }
            Reply::Segments(c, n) if b[0] == *c && buf.iter().filter(|x| **x == *c).count() >= *n => break,
            Reply::Exactly(_) if Some(buf.len()) == expected_len => break,
            Reply::Status if buf[0] != b'e' || b[0] == b'#' => break,
            _ => {}
        }
    }
    if let Reply::Exactly(s) = reply {
        if buf != s.as_bytes() {
            return Err(Error::Mount(format!("cmd {cmd}: expected {s:?}, got {:?}", String::from_utf8_lossy(&buf))));
        }
    }
    Ok(buf)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::VecDeque;

    /// Records writes, replays canned reads.
    struct Mock { written: String, replies: VecDeque<u8> }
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

    /// Model reply and a "tracking off" `:GU#` reply (what the constructor reads), then `extra` replies.
    fn mount(extra: &str) -> Zwo<Mock> {
        Zwo::new(Mock { written: String::new(), replies: format!("AM5#n#{extra}").bytes().collect() }, "mock").unwrap()
    }

    #[test]
    fn pointing_is_read_from_the_whole_three_part_gast_reply() {
        // the mount answers :GAST# with three '#'-terminated parts; reading only the first one lost the pointing (found on the real mount)
        let reply = "11/22/26&11:42:07&+06:00#15:47:53&-19*58:26#nNHGM040400880#";
        let mut m = Zwo::new(Mock { written: String::new(), replies: format!("AM5#n#{reply}").bytes().collect() }, "mock").unwrap();
        let (ra, dec) = m.equatorial().unwrap().expect("pointing");
        assert!((ra - 15.7981).abs() < 0.001 && (dec + 19.974).abs() < 0.001, "{ra} {dec}");
        assert!(m.port.replies.is_empty(), "the whole reply must be consumed, or it corrupts the next answer");
    }

    #[test]
    fn detects_model_and_reads_the_tracking_state_without_changing_it() {
        let m = mount("");
        assert_eq!(m.info(), "ZWO AM5 on mock");
        // it asks the mount for its state; it never forces tracking off
        assert_eq!(m.port.written, ":GVP#:GU#");
        assert!(!m.tracking);
    }

    #[test]
    fn guide_rate_is_clamped_not_pinned() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.guide(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0)).unwrap();
        assert!(m.port.written.contains(":Rg0.5#"), "{}", m.port.written);
        assert!(m.port.written.contains(":Mge3000#"));
        assert!(m.port.written.contains(":Mgn0000#"));
        m.port.written.clear();
        m.guide(RadPerSec(5.0 * SIDEREAL_RATE.0), RadPerSec(0.0)).unwrap();
        assert!(m.port.written.contains(":Rg0.9#"));
    }

    #[test]
    fn a_timed_pulse_is_the_mounts_own_command_with_the_real_length_and_no_stop() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.pulse_guide(-640, 250, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":Rg0.5#:Mgw0640#:Mgn0250#", "rate once, each axis its length, no stop, nothing for an axis with 0 ms");
        m.port.written.clear();
        m.pulse_guide(0, 50, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":Rg0.5#:Mgn0050#");
        m.port.written.clear();
        m.pulse_guide(0, 0, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, "");
        let mut m = mount("");
        assert!(m.pulse_guide(100, 0, RadPerSec(0.5 * SIDEREAL_RATE.0)).is_err(), "not tracking");
        assert_eq!(m.port.written, ":GVP#:GU#");
    }

    #[test]
    fn a_timed_pulse_longer_than_3000_ms_goes_in_chunks_of_at_most_3000() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.port.written.clear();
        m.pulse_guide(7000, -1000, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
        assert_eq!(m.port.written, ":Rg0.5#:Mge3000#:Mgs1000#");
        // nothing more is sent before the chunk has run out
        m.port.written.clear();
        let t0 = Instant::now();
        m.pulse_watch(t0);
        assert_eq!(m.port.written, "");
        m.pulse_watch(t0 + Duration::from_millis(3100));
        assert_eq!(m.port.written, ":Mge3000#");
        m.port.written.clear();
        m.pulse_watch(t0 + Duration::from_millis(6200));
        assert_eq!(m.port.written, ":Mge1000#");
        assert!(m.timed.is_some());
        m.port.written.clear();
        // the last chunk has run out: no stop series is sent, the pulse is closed and its end is confirmed on the guide flag as before
        m.pulse_watch(t0 + Duration::from_millis(7400));
        assert_eq!(m.port.written, "");
        assert!(m.timed.is_none() && m.watch.is_some() && !m.pulse_open);
    }

    #[test]
    fn a_timed_pulse_that_the_mount_does_not_end_is_stopped_by_the_stuck_pulse_window() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.pulse_guide(100, 0, RadPerSec(0.5 * SIDEREAL_RATE.0)).unwrap();
        let t0 = Instant::now();
        m.pulse_watch(t0 + Duration::from_millis(200)); // ran out: the watch starts
        m.port.written.clear();
        m.port.replies.extend(b"NGM010100211#");
        m.pulse_watch(t0 + Duration::from_millis(700)); // flag still on
        assert_eq!(m.port.written, ":GU#:Mge0000#:Mgw0000#:Mgn0000#:Mgs0000#");
    }

    #[test]
    fn guide_for_is_the_open_ended_guide_unless_the_setting_is_on() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.real_length_pulses = false;
        m.port.written.clear();
        m.guide_for(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0), Duration::from_millis(150)).unwrap();
        assert!(m.port.written.contains(":Mge3000#") && !m.port.written.contains(":Mge0150#"), "{}", m.port.written);
    }

    #[test]
    fn guide_for_with_the_setting_on_sends_the_real_length_and_a_stop_ends_it() {
        let mut m = mount("1");
        m.set_tracking(true).unwrap();
        m.real_length_pulses = true;
        m.port.written.clear();
        m.guide_for(RadPerSec(-0.5 * SIDEREAL_RATE.0), RadPerSec(0.5 * SIDEREAL_RATE.0), Duration::from_millis(150)).unwrap();
        assert_eq!(m.port.written, ":Rg0.5#:Mgw0150#:Mgn0150#", "rate once, the real length per axis, no 3 s command");
        assert!(m.timed.is_some() && m.pulse_open);
        // the guider's own stop afterwards is the safety net: the four stops, and the timed pulse is closed
        m.port.written.clear();
        m.guide(RadPerSec(0.0), RadPerSec(0.0)).unwrap();
        assert!(m.port.written.contains(":Mge0000#") && m.port.written.contains(":Mgs0000#"));
        assert!(m.timed.is_none() && !m.pulse_open && m.watch.is_some());
        // a pulse longer than the mount's cap goes in chunks (pulse_guide), never one 3 s command ended by a later stop
        m.port.written.clear();
        m.guide_for(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0), Duration::from_millis(5000)).unwrap();
        assert_eq!(m.port.written, ":Rg0.5#:Mge3000#");
        // not tracking: refused as for guide
        let mut m = mount("");
        m.real_length_pulses = true;
        assert!(m.guide_for(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0), Duration::from_millis(100)).is_err());
    }

    #[test]
    fn guide_requires_tracking() {
        let mut m = mount("");
        assert!(m.guide(RadPerSec(0.5 * SIDEREAL_RATE.0), RadPerSec(0.0)).is_err());
    }

    #[test]
    fn solar_rate_and_slew() {
        let mut m = mount("");
        m.port.written.clear();
        m.set_tracking_rate(TrackingRate::Solar).unwrap();
        m.slew(Axis::Secondary, SlewSpeed::Specific(RadPerSec(-8.0 * SIDEREAL_RATE.0))).unwrap();
        assert_eq!(m.port.written, ":TS#:R5#:Ms#");
        assert!(!m.slewing_speed_supported(RadPerSec(3.0 * SIDEREAL_RATE.0)));
    }

    #[test]
    fn already_tracking_mount_is_left_tracking_on_connect() {
        // `:GU#` without the `n` flag = tracking ON (a service restart must not stop the mount)
        let m = Zwo::new(Mock { written: String::new(), replies: "AM5#N#".bytes().collect() }, "mock").unwrap();
        assert!(m.tracking);
        assert!(!m.port.written.contains(":Td#"));
    }

    #[test]
    fn state_reads_external_changes() {
        let mut m = mount("N#0#");
        let s = m.state().unwrap();
        assert_eq!((s.tracking, s.slewing, s.park), (Some(true), Some(false), Some(ParkState::Unparked)));
        // parked with the mount's own button: tracking off, no `N`, park state 2 — not "slewing"
        let mut m = mount("n#2#");
        let s = m.state().unwrap();
        assert_eq!((s.tracking, s.slewing, s.park), (Some(false), Some(false), Some(ParkState::Parked)));
        let mut m = mount("nZ#0#");
        assert_eq!(m.state().unwrap().alt_az, Some(true));
    }

    #[test]
    fn the_tracking_rate_is_read_back_from_gt() {
        for (reply, want) in [("0#", Some(TrackingRate::Sidereal)), ("1#", Some(TrackingRate::Lunar)), ("2#", Some(TrackingRate::Solar)), ("7#", None)] {
            let mut m = mount(reply);
            assert_eq!(m.tracking_rate().unwrap(), want, "{reply}");
            assert!(m.port.written.ends_with(":GT#"));
        }
    }

    #[test]
    fn go_home_sends_the_home_command() {
        let mut m = mount("");
        m.port.written.clear();
        m.go_home().unwrap();
        assert_eq!(m.port.written, ":hC#");
        assert!(!m.tracking);
    }

    #[test]
    fn site_and_time_use_the_official_app_format() {
        // site 40.5 N, 105.25 W; 2026-11-21 21:20:38 UTC, local time UTC-6 => 15:20:38 and offset sent as +06:00
        let mut m = mount("11");
        m.port.written.clear();
        let st = SiteTime { latitude_deg: 40.5, longitude_east_deg: -105.25, unix_secs: 1_795_296_038, utc_offset_minutes: -360 };
        m.set_site_time(&st).unwrap();
        assert_eq!(m.port.written, ":SMGE+40*30:00&+105*15:00#:SMTI11/21/26&15:20:38&+06:00#");
    }

    #[test]
    fn goto_sends_target_then_slew_and_clears_the_tracking_flag() {
        let mut m = mount("110");
        m.port.written.clear();
        m.goto_equatorial(15.7981, -19.974).unwrap();
        assert_eq!(m.port.written, ":Sr15:47:53#:Sd-19*58:26#:MS#");
        assert!(!m.tracking);
        // a refused slew (anything but 0) is an error
        let mut m = mount("11e4");
        assert!(m.goto_equatorial(1.0, 1.0).is_err());
    }

    #[test]
    fn sync_sets_the_target_then_cm_and_reads_the_error_code() {
        let mut m = mount("11N/A#");
        m.port.written.clear();
        m.sync_equatorial(15.7981, -19.974).unwrap();
        assert_eq!(m.port.written, ":Sr15:47:53#:Sd-19*58:26#:CM#");
        assert!(m.can_sync());
        let mut m = mount("11e8#");
        let e = m.sync_equatorial(1.0, 1.0).unwrap_err();
        assert!(e.to_string().contains("tracked past the meridian"), "{e}");
        let mut m = mount("11e9#");
        assert!(m.sync_equatorial(1.0, 1.0).unwrap_err().to_string().contains("different sides"));
        assert_eq!(sync_error("e99#").as_deref(), Some("error 99"));
        assert!(sync_error("N/A#").is_none());
    }

    #[test]
    fn civil_dates_are_right() {
        assert_eq!(civil(0), (1970, 1, 1, 0, 0, 0));
        assert_eq!(civil(1_795_296_038), (2026, 11, 21, 21, 20, 38));
        assert_eq!(fmt_dms(-0.5, 2), "-00*30:00");
    }

    #[test]
    fn a_refused_tracking_start_says_why() {
        assert!(explain_tracking_status("e8#").contains("meridian limit"));
        assert!(explain_tracking_status("e5").contains("horizon"));
        assert!(explain_tracking_status("0#").contains("no fault"));
        assert!(explain_tracking_status("e99#").contains("e99"));
        // end to end on a scripted port: :Te# answers 0, then :GAT# answers e8
        let mut m = mount("0e8#");
        let e = m.set_tracking(true).unwrap_err().to_string();
        assert!(e.contains("would not start tracking") && e.contains("meridian limit"), "{e}");
        assert!(m.port.written.ends_with(":Te#:GAT#"), "{}", m.port.written);
        // only getters can be asked for
        let mut m = mount("1#");
        assert!(m.query(":Te").is_err() && m.query("SLD").is_err());
        assert_eq!(m.query("GAT").unwrap(), "1");
        let mut m = mount("+09*55:12&+084*08:58#");
        assert_eq!(m.query("GMGE").unwrap(), "+09*55:12&+084*08:58");
        assert!(m.port.written.ends_with(":GMGE#"));
        // the firmware version (the protocol notes: `:GV#` answers `1.8.8#`)
        let mut m = mount("1.8.8#");
        assert_eq!(m.query("GV").unwrap(), "1.8.8");
        assert!(m.port.written.ends_with(":GV#"));
    }

    const GAST: &str = "11/22/26&11:42:07&+06:00#15:47:53&-19*58:26#nNHGM040400880#";

    fn near(a: Option<f64>, b: f64) { assert!((a.unwrap() - b).abs() < 1e-3, "{a:?} vs {b}"); }

    #[test]
    fn the_place_is_read_from_gmge_west_positive() {
        // Costa Rica: lat +9.92, lon east -84.15 is held as west +084*08:58 (84.1494 east -84.1494)
        let mut m = mount(&format!("{GAST}+09*55:12&+084*08:58#"));
        m.port.written.clear();
        let r = m.read_site_time().unwrap().unwrap();
        assert_eq!(m.port.written, ":GAST#:GMGE#");
        near(r.latitude_deg, 9.92);
        near(r.longitude_east_deg, -84.1494);
        assert!(m.port.replies.is_empty());
        // southern and eastern place: Sydney, -33.87 / +151.21 east is held as west -151*12:36
        let mut m = mount(&format!("{GAST}-33*52:12&-151*12:36#"));
        let r = m.read_site_time().unwrap().unwrap();
        near(r.latitude_deg, -33.87);
        near(r.longitude_east_deg, 151.21);
        // what set_site_time writes round-trips
        let (la, lo) = parse_gmge(&format!("{}&{}#", fmt_dms(9.92, 2), fmt_dms(84.15, 3))).unwrap();
        assert!((la - 9.92).abs() < 1e-3 && (lo + 84.15).abs() < 1e-3);
    }

    #[test]
    fn gmge_is_parsed_tolerantly() {
        for t in ["+09*55:12&+084*08:58#", "9°55'12\"&84°8'58\"#", "+09:55:12&+084:08:58", "09*55&084*08#", "9.92&84.15#"] {
            let (la, lo) = parse_gmge(t).unwrap_or_else(|| panic!("{t}"));
            assert!((la - 9.92).abs() < 0.02 && (lo + 84.15).abs() < 0.02, "{t}: {la} {lo}");
        }
        for t in ["", "#", "1#", "0#", "garbage&more#", "+99*00:00&+010*00:00#", "+10*00:00#", "+10*75:00&+010*00:00#", "+10&+10&+10#"] {
            assert_eq!(parse_gmge(t), None, "{t}");
        }
    }

    #[test]
    fn a_garbled_or_refused_gmge_leaves_the_place_unknown_and_is_not_asked_again() {
        for bad in ["garbage#", "0#", ""] {
            let mut m = mount(&format!("{GAST}{bad}"));
            let r = m.read_site_time().unwrap().expect("the clock is still read");
            assert_eq!((r.latitude_deg, r.longitude_east_deg), (None, None), "{bad:?}");
            assert!(r.unix_secs.is_some() && m.place_unreadable);
            m.port.written.clear();
            m.port.replies.extend(GAST.bytes());
            m.read_site_time().unwrap().unwrap();
            assert_eq!(m.port.written, ":GAST#", "{bad:?}: not asked again");
        }
    }

    #[test]
    fn the_clock_is_read_from_gast_as_local_time_with_the_opposite_offset_sign() {
        // the real reply of 2026-11-22 (mount at UTC-6): 11:42:07 local is 17:42:07 UTC
        let mut m = mount("11/22/26&11:42:07&+06:00#15:47:53&-19*58:26#nNHGM040400880#");
        m.port.written.clear();
        let r = m.read_site_time().unwrap().expect("reads the clock");
        assert_eq!(m.port.written, ":GAST#:GMGE#");
        assert_eq!((r.utc_offset_minutes, r.unix_secs), (Some(-360), Some(1_795_369_327)));
        // the mock has no answer to :GMGE#: the place stays unknown, the clock is still reported, and it is not asked again
        assert_eq!((r.latitude_deg, r.longitude_east_deg), (None, None));
        assert!(m.place_unreadable);
        assert!(m.port.replies.is_empty(), "the whole three-part reply must be consumed");
        // what set_site_time writes is read back as the same instant: 2026-11-21 21:20:38 UTC at UTC-6
        assert_eq!(parse_gast_time("11/21/26&15:20:38&+06:00#"), Some((1_795_296_038, -360)));
        // east of Greenwich the offset is written with a minus sign: UTC+5:30, 2027-01-01 02:00 local is 2026-12-31 20:30 UTC
        assert_eq!(parse_gast_time("01/01/27&02:00:00&-05:30#"), Some((1_798_749_000, 330)));
        assert_eq!(parse_gast_time("garbage"), None);
        assert_eq!(parse_gast_time("13/40/26&11:00:00&+06:00#"), None);
    }

    #[test]
    fn pointing_is_parsed_from_the_gast_reply() {
        let (ra, dec) = parse_gast_pointing("11/21/26&15:20:38&+06:00#01:47:36&+90*00:00#nNHGM040400880#").unwrap();
        assert!((ra - (1.0 + 47.0 / 60.0 + 36.0 / 3600.0)).abs() < 1e-9 && (dec - 90.0).abs() < 1e-9);
        let (_, d) = parse_gast_pointing("x#15:47:53&-19*58:26#n#").unwrap();
        assert!((d + (19.0 + 58.0 / 60.0 + 26.0 / 3600.0)).abs() < 1e-9);
        assert_eq!(parse_gast_pointing("garbage"), None);
    }

    // ---- the end of a guide pulse is confirmed (2026-12-15: a 0.4 s pulse ran 14 s; the stop series was acknowledged) ----

    const IDLE: &str = "NGM010000211#";
    const ACTIVE: &str = "NGM010100211#";
    const SERIES: &str = ":Mge0000#:Mgw0000#:Mgn0000#:Mgs0000#";

    /// A tracking mount (`:GU#` without `n`) whose next replies are `extra`.
    fn tracking_mount(extra: &str) -> Zwo<Mock> {
        Zwo::new(Mock { written: String::new(), replies: format!("AM3#N#{extra}").bytes().collect() }, "mock").unwrap()
    }

    /// One pulse, started and stopped (the engine's `guide` then `guide(0,0)`); returns a clock a little after the stop.
    fn one_pulse(m: &mut Zwo<Mock>) -> Instant {
        m.guide(RadPerSec(0.0), RadPerSec(-0.5 * SIDEREAL_RATE.0)).unwrap();
        m.guide(RadPerSec(0.0), RadPerSec(0.0)).unwrap();
        m.port.written.clear();
        Instant::now()
    }

    #[test]
    fn the_guide_flag_is_the_fourth_digit_after_gm() {
        assert!(guide_active_flag(b"NGM010100211"));
        assert!(!guide_active_flag(b"NGM010000211"));
        assert!(!guide_active_flag(b"nNHGM040400880")); // a 4 at that place (slewing) is not a guide move
        assert!(!guide_active_flag(b"garbage"));
    }

    #[test]
    fn a_pulse_that_ended_costs_one_read_and_nothing_else() {
        let mut m = tracking_mount(IDLE);
        let t = one_pulse(&mut m);
        assert!(m.pulse_watch(t + Duration::from_millis(500)).is_empty());
        assert_eq!(m.port.written, ":GU#", "one read, no stop sent again");
        assert!(m.pulse_watch(t + Duration::from_secs(5)).is_empty());
        assert_eq!(m.port.written, ":GU#", "nothing more is read once the flag was clear");
        assert_eq!(m.pulses_stuck(), 0);
    }

    #[test]
    fn a_pulse_still_active_gets_the_stop_series_again() {
        let mut m = tracking_mount(&format!("{ACTIVE}{IDLE}"));
        let t = one_pulse(&mut m);
        assert!(m.pulse_watch(t + Duration::from_millis(500)).is_empty());
        assert_eq!(m.port.written, format!(":GU#{SERIES}"));
        m.port.written.clear();
        let notes = m.pulse_watch(t + Duration::from_millis(1100));
        assert_eq!(m.port.written, ":GU#", "cleared: nothing more is sent");
        assert_eq!(notes.len(), 1);
        assert_eq!((notes[0].kind, notes[0].ended_by), ("guide_pulse_stuck", Some("stop_series_again")));
        assert_eq!(m.pulses_stuck(), 1);
    }

    #[test]
    fn a_pulse_that_only_the_second_resend_ends_and_one_nothing_ends() {
        let mut m = tracking_mount(&format!("{ACTIVE}{ACTIVE}{IDLE}"));
        let t = one_pulse(&mut m);
        m.pulse_watch(t + Duration::from_millis(500));
        m.pulse_watch(t + Duration::from_millis(1100));
        assert!(m.port.written.ends_with(&format!("{SERIES}:GU#{SERIES}")), "{}", m.port.written);
        let notes = m.pulse_watch(t + Duration::from_millis(1700));
        assert_eq!((notes[0].kind, notes[0].ended_by), ("guide_pulse_stuck", Some("stop_series_twice")));
        assert!(!m.port.written.contains(":Q#"));
        let mut m = tracking_mount(&format!("{ACTIVE}{ACTIVE}{ACTIVE}"));
        let t = one_pulse(&mut m);
        for ms in [500, 1100] { m.pulse_watch(t + Duration::from_millis(ms)); }
        let notes = m.pulse_watch(t + Duration::from_millis(1700));
        assert_eq!((notes[0].kind, notes[0].ended_by), ("guide_pulse_stuck", None), "given up after two resends, and said so");
        assert!(!m.port.written.contains(":Q#"), "`:Q#` is never sent");
        assert!(m.pulse_watch(t + Duration::from_secs(9)).is_empty(), "no loop");
    }

    #[test]
    fn a_guide_move_nobody_of_ours_started_is_only_reported() {
        let mut m = tracking_mount(&format!("{ACTIVE}0#{ACTIVE}0#{ACTIVE}0#{ACTIVE}0#"));
        m.port.written.clear();
        for _ in 0..4 { m.state().unwrap(); }
        assert!(!m.port.written.contains(":Mg") && !m.port.written.contains(":Q#"), "nothing is sent to a move that is not ours: {}", m.port.written);
        let notes = m.pulse_watch(Instant::now());
        assert_eq!(notes.len(), 1, "once a minute at most");
        assert_eq!(notes[0].kind, "mount_moving_not_ours");
        assert_eq!(m.pulses_stuck(), 0);
    }

    #[test]
    fn a_go_home_of_ours_is_not_a_move_that_is_not_ours() {
        // 2026-12-15: after the end-of-session home the guard raised `mount_moving_not_ours` (issue #570)
        let mut m = tracking_mount(&format!("{ACTIVE}0#{ACTIVE}0#{ACTIVE}0#"));
        m.go_home().unwrap();
        m.port.written.clear();
        for _ in 0..3 { m.state().unwrap(); }
        assert!(!m.port.written.contains(":Mg") && !m.port.written.contains(":Q#"), "{}", m.port.written);
        assert!(m.pulse_watch(Instant::now()).is_empty(), "a slew of ours is not reported");
        // once it is over (the grace has passed and the mount says it does not slew) a move nobody started is reported again
        m.own_slew = Some((Instant::now() - Duration::from_secs(10), Instant::now() + Duration::from_secs(100)));
        m.port.replies.extend(format!("{ACTIVE}0#{ACTIVE}0#").bytes());
        for _ in 0..2 { m.state().unwrap(); }
        let notes = m.pulse_watch(Instant::now());
        assert_eq!(notes.len(), 1);
        assert_eq!(notes[0].kind, "mount_moving_not_ours");
    }

    #[test]
    fn a_move_of_ours_seen_on_twice_after_its_stop_is_stopped_again() {
        let mut m = tracking_mount(&format!("{IDLE}{ACTIVE}0#{ACTIVE}0#{ACTIVE}0#{ACTIVE}0#"));
        let t = one_pulse(&mut m);
        assert!(m.pulse_watch(t + Duration::from_millis(500)).is_empty()); // the watch is done: the flag was clear then
        m.state().unwrap();
        assert!(!m.port.written.contains(":Mg"), "once is not enough");
        m.state().unwrap();
        assert!(m.port.written.contains(SERIES), "{}", m.port.written);
        m.port.written.clear();
        m.state().unwrap();
        assert!(m.port.written.contains(SERIES), "the next poll that still sees it sends the series again");
        m.port.written.clear();
        m.state().unwrap();
        assert!(!m.port.written.contains(":Mg"), "then only the event");
        assert!(!m.port.written.contains(":Q#"), "`:Q#` is never sent");
        let kinds: Vec<_> = m.pulse_watch(Instant::now()).iter().map(|n| (n.kind, n.ended_by)).collect();
        assert_eq!(kinds, vec![("guide_pulse_stuck", Some("stop_series_again")), ("guide_pulse_stuck", Some("stop_series_twice")), ("guide_pulse_stuck", None)]);
    }

    #[test]
    fn a_pulse_in_progress_is_never_cut_by_the_guard() {
        let mut m = tracking_mount(&format!("{ACTIVE}0#{ACTIVE}0#"));
        m.guide(RadPerSec(0.0), RadPerSec(-0.5 * SIDEREAL_RATE.0)).unwrap();
        m.port.written.clear();
        m.state().unwrap();
        m.state().unwrap();
        assert!(!m.port.written.contains(":Mg") && !m.port.written.contains(":Q#"), "{}", m.port.written);
        assert!(m.pulse_watch(Instant::now()).is_empty());
    }

    #[test]
    fn the_park_commands_are_the_protocol_v2_1_ones_and_their_replies_are_read() {
        let mut m = mount("");
        assert_eq!(m.native_park(), Some(NativePark { starts_from_home: true }));
        m.port.written.clear();
        m.park().unwrap();
        assert_eq!(m.port.written, ":hP#");
        for (reply, ok) in [("1", true), ("2", true), ("5", false), ("9", false), ("e3#", false)] {
            let mut m = mount(reply);
            m.port.written.clear();
            assert_eq!(m.set_park_position().is_ok(), ok, "{reply}");
            assert_eq!(m.port.written, ":Sp01#");
            assert!(m.port.replies.is_empty(), "the whole reply is read: {reply}");
        }
        for (reply, ok) in [("1", true), ("0", false)] {
            let mut m = mount(reply);
            m.port.written.clear();
            assert_eq!(m.unpark().is_ok(), ok, "{reply}");
            assert_eq!(m.port.written, ":Spu#");
        }
    }
}
