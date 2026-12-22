//! The turn of a polar alignment (PA-2, [the plan](../../../../docs/project/deep-sky/polar-alignment-engine-plan.md)): the box turns the mount about its
//! right-ascension axis by a planned angle, at a slow speed, by an AXIS MOVE (`slew(Primary)`), never by guide pulses and never by a bounded Go to.
//!
//! One turn is `begin` (the refusal list, then the move), `step_polar` on every tick (the angle is read from the mount, the stop is sent when the turn is
//! done, too long, wrong or unsafe) and an end that says what happened. The stop is always `send_our_stop` (ADR 0030: confirmed, resent, never trusted),
//! the move is written in the motion-intent record before it is sent (`polar_turn`, a continuous kind: a process that dies during it has the stop sent at
//! the next start), and while it runs nothing else may take the mount (`MotionOwner::PolarTurn`, `polar_busy`).
//!
//! Nothing is reachable from the outside yet: the run that uses it (PA-3) sends `Command::PolarTurn` and reads `PolarUnit::last` and the events. Tested on
//! the simulators only; a slow RA turn on a real mount is NOT verified (`docs/project/hardware-checklist.md`, section 17).
use super::*;
use skyctl_sky::polar::{self as sp, TurnPlan};
pub use skyctl_sky::polar::Direction;

/// How often the angle is read while a turn runs (every tick of the engine is at least this far apart or it waits).
const POLL: Duration = Duration::from_millis(250);
/// A turn that has moved less than a quarter of what its speed gives in this many seconds did not move.
const NO_MOTION_AFTER_S: f64 = 5.0;
/// A turn that went the other way by a quarter of what its speed gives, after this many seconds, is stopped.
const WRONG_WAY_AFTER_S: f64 = 2.0;
const MOVED_FRACTION: f64 = 0.25;
/// The declination may change by this much during a turn about the right-ascension axis (the mount's own reading, a polar error moves it a little).
const DEC_TOLERANCE_DEG: f64 = 0.5;
/// This many readings in a row without an answer: the link is lost.
const READ_FAILURES: u32 = 4;
/// The most the engine waits for a stop to be confirmed before it says it was not.
const STOP_WAIT: Duration = Duration::from_secs(12);

/// What is asked for. Internal: the run (PA-3) builds it from the person's settings.
#[derive(Clone, Debug)]
pub struct TurnReq {
    pub direction: Direction,
    pub deg: f64,
    /// Within 5 degrees of the meridian: the side the tube is on, by the person's word.
    pub tube_side: Option<Direction>,
    pub counterweight_down: bool,
    /// Added to every limit (the error of the mount's own reading); 5 degrees until an axis has been measured.
    pub margin_deg: f64,
    /// Tests shorten the time cap; `None`: the plan's (twice the expected time plus 10 seconds).
    pub time_cap_s: Option<f64>,
}

/// How a turn ended.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Ending {
    /// It reached the planned angle (less the stop-short) and the stop was confirmed.
    Done,
    /// The person pressed Stop motion.
    Stopped,
    /// A message key of the `polar.turn` family, and what to say in it.
    Failed(&'static str),
}

/// What the last turn did: for the run that asked for it.
#[derive(Clone, Debug)]
pub(super) struct TurnOutcome {
    pub ending: Ending,
    pub turned_deg: f64,
    pub planned_deg: f64,
    /// How far the mount went on after our stop was sent (a turn that ended in `Done` or `Stopped`).
    pub overshoot_deg: Option<f64>,
    pub elapsed_s: f64,
    pub speed_x: f64,
}

enum Stage {
    Running,
    /// Our stop was sent (or is being sent by the caller); the turn ends when it is confirmed.
    Stopping { since: Instant, ending: Ending, params: Vec<(&'static str, String)> },
}

pub(super) struct TurnRun {
    started: Instant,
    plan: TurnPlan,
    direction: Direction,
    start_dec: f64,
    last_ra: f64,
    /// The turn so far, degrees of right ascension, east positive (the reading's changes, wrapped).
    east_deg: f64,
    progress_at_stop: f64,
    was_tracking: bool,
    last_poll: Instant,
    read_failures: u32,
    cap_s: f64,
    limits: Option<crate::mountlimits::MountLimits>,
    site: (f64, f64),
    stage: Stage,
}

impl TurnRun {
    pub(super) fn running(&self) -> bool { matches!(self.stage, Stage::Running) }
    fn progress(&self) -> f64 { if self.direction == Direction::West { -self.east_deg } else { self.east_deg } }
    fn rate_deg_s(&self) -> f64 { self.plan.speed_x * sp::SIDEREAL_DEG_PER_S }
}

#[derive(Default)]
pub(super) struct PolarUnit {
    pub(super) turn: Option<TurnRun>,
    /// The overshoot the last finished turn measured, with the speed it was measured at (it is not used at another speed).
    last_overshoot: Option<(f64, f64)>,
    pub(super) last: Option<TurnOutcome>,
}

/// A refusal: the key and its parameters.
struct Refused { key: &'static str, params: Vec<(&'static str, String)> }

fn refuse(key: &'static str) -> Refused { Refused { key, params: Vec::new() } }

struct Checked { plan: TurnPlan, ra: f64, dec: f64, limits: Option<crate::mountlimits::MountLimits>, site: (f64, f64) }

fn wrap_hours(d: f64) -> f64 { let h = d.rem_euclid(24.0); if h > 12.0 { h - 24.0 } else { h } }

impl Engine {
    /// The refusal list: everything that is judged BEFORE the mount is sent anything. The first thing that is wrong.
    fn check_polar_turn(&mut self, req: &TurnReq) -> Result<Checked, Refused> {
        if !self.mnt.mount.connected() { return Err(refuse("polar.check.no_mount")); }
        if self.polar.turn.is_some() { return Err(refuse("polar.turn.busy")); }
        // a recording, a sequence or a calibration: the turn would move the target out of the picture
        if self.require_idle().is_err() { return Err(refuse("polar.check.capturing")); }
        let Some(site) = self.site_time.site else { return Err(refuse("polar.error.no_site")) };
        if self.mnt.state.alt_az == Some(true) { return Err(refuse("polar.check.alt_az")); }
        if self.require_not_parked().is_err() { return Err(refuse("polar.check.parked")); }
        if self.require_position_trusted().is_err() { return Err(refuse("polar.check.no_position")); }
        // the solar guider, the picture tracker or the star guider would move the mount by themselves, or react to the turn
        if !matches!(self.guide.state, GuideState::Off) || self.sun.tracker.is_some() || self.star.active() { return Err(refuse("polar.check.guiding")); }
        // another owner of the mount: a pad move, a Go to, a flip, a calibration, a pulse, a stop still being confirmed, a mount that says it slews
        let owners = self.motion_owners(self.now());
        use motion::MotionOwner as O;
        if [O::Pad, O::PadHeld, O::Goto, O::Flip, O::Calibration, O::GuidePulse, O::Settling, O::StopConfirming, O::ReportsSlewing, O::PadLease, O::PolarTurn].iter().any(|o| owners.has(*o)) {
            return Err(refuse("polar.check.moving"));
        }
        // the box puts tracking back after the turn: a mount that does not say whether it tracks is not turned by the box
        if self.mnt.state.tracking.is_none() { return Err(refuse("polar.check.no_tracking")); }
        let (ra, dec) = match self.mnt.mount.equatorial() {
            Some(Ok(Some(p))) => p,
            _ => return Err(refuse("polar.check.no_position")),
        };
        // the speed: the fastest the mount offers that is at most 256x and that it supports; none: the person turns the axis by hand
        let speed_x = {
            let speeds = self.mnt.mount.reader().map(|m| m.slew_speeds()).unwrap_or_default();
            let Some(m) = self.mnt.mount.port() else { return Err(refuse("polar.check.no_mount")) };
            sp::choose_turn_speed(&speeds, |x| m.slewing_speed_supported(RadPerSec(x * SIDEREAL_RATE.0)))
        };
        let Some(speed_x) = speed_x else { return Err(Refused { key: "polar.turn.no_speed", params: vec![("max", format!("{}", sp::MAX_TURN_SPEED_X)) ] }) };
        // the arc: the meridian side, the limits, the horizon, the Sun while it is up (the existing guard of the Go to's distance)
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (sun_ra, sun_dec) = skyctl_tracking::solar::sun_equatorial(now);
        let sun = sp::SunNow { ra_hours: sun_ra, dec_deg: sun_dec, altitude_deg: skyctl_tracking::solar::alt_az(sun_ra, sun_dec, now, site.latitude, site.longitude).0 };
        let limits = self.cam.setups.active_setup().and_then(|s| s.limits);
        let turn = sp::Turn { site: skyctl_sky::horizon::Site::new(site.latitude, site.longitude), ra_hours: ra, dec_deg: dec, at_unix: now, direction: req.direction, total_deg: req.deg, tube_side: req.tube_side, counterweight_down: req.counterweight_down };
        let tl = limits.map(|l| sp::TurnLimits { min_altitude_deg: l.min_altitude_deg, ha_min_hours: l.ha_min_hours, ha_max_hours: l.ha_max_hours }).unwrap_or_default();
        if let Err(r) = sp::check_turn(&turn, &tl, Some(sun), req.margin_deg) {
            return Err(Refused { key: r.key, params: vec![("at", r.at_deg.map(|a| format!("{a:.0}")).unwrap_or_default()), ("value", r.value.map(|v| format!("{v:.1}")).unwrap_or_default())] });
        }
        let last = self.polar.last_overshoot.filter(|(s, _)| *s == speed_x).map(|(_, o)| o);
        let Some(plan) = sp::plan_turn(speed_x, req.deg, last) else { return Err(refuse("polar.turn.bad_angle")) };
        Ok(Checked { plan, ra, dec, limits, site: (site.latitude, site.longitude) })
    }

    /// Starts a turn. The reply is the plan; a refusal sends the mount nothing and changes nothing.
    pub(super) fn cmd_polar_turn(&mut self, req: TurnReq) -> Reply {
        let c = match self.check_polar_turn(&req) {
            Ok(c) => c,
            Err(r) => {
                self.event("polar_turn_refused", json!({ "key": r.key, "params": r.params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>() }));
                return Err(crate::msg::keyed(r.key, &r.params));
            }
        };
        let rate = RadPerSec(if req.direction == Direction::West { -1.0 } else { 1.0 } * c.plan.speed_x * SIDEREAL_RATE.0);
        self.pad.stop_watch.disarm();
        self.mnt.intent.begin("polar_turn", false); // written down (off-thread) before the move starts
        let sent = self.mnt.mount.port().ok_or("no mount connected")?.slew(Axis::Primary, SlewSpeed::Specific(rate));
        if let Err(e) = sent {
            // the command may have been half sent: a stop, confirmed, is the one safe answer (it also ends the record)
            let stop = self.send_our_stop();
            self.event("polar_turn_start_failed", json!({ "error": e.to_string(), "stop_error": stop.err() }));
            return Err(crate::msg::keyed("polar.turn.start_failed", &[("error", e.to_string())]));
        }
        let now = self.now();
        self.mnt.last_pointing_read = None;
        self.polar.last = None;
        self.polar.turn = Some(TurnRun {
            started: now, plan: c.plan, direction: req.direction, start_dec: c.dec, last_ra: c.ra, east_deg: 0.0, progress_at_stop: 0.0, was_tracking: self.mnt.tracking,
            last_poll: now, read_failures: 0, cap_s: req.time_cap_s.unwrap_or(c.plan.time_cap_s), limits: c.limits, site: c.site, stage: Stage::Running,
        });
        self.event("polar_turn_started", json!({
            "direction": if req.direction == Direction::West { "west" } else { "east" }, "planned_deg": c.plan.planned_deg, "speed_x": c.plan.speed_x,
            "expected_s": c.plan.expected_s, "time_cap_s": c.plan.time_cap_s, "stop_short_deg": c.plan.stop_short_deg, "ra_hours": c.ra, "dec_deg": c.dec, "was_tracking": self.mnt.tracking,
        }));
        self.publish();
        Ok(json!({ "speed_x": c.plan.speed_x, "planned_deg": c.plan.planned_deg, "expected_s": c.plan.expected_s, "time_cap_s": c.plan.time_cap_s, "stop_short_deg": c.plan.stop_short_deg }))
    }

    /// While a turn runs, nothing else may take the mount: everything that moves it, points it, connects or disconnects it is refused with a reason, and so
    /// is the start of a recording. What stops things (Stop motion, the capture's stop, stopping the guider) and what only reads goes through.
    pub(super) fn polar_busy(&self, cmd: &Command) -> Option<String> {
        self.polar.turn.as_ref()?;
        use Command::*;
        let allowed = matches!(cmd, MountStop | CaptureStop | CloseCamera | StopGuiding | StopTracking | StarGuideStop | SetAutoFlip { .. });
        let capture_start = matches!(cmd, CaptureSingle { .. } | CaptureLanes { .. } | CaptureBursts { .. } | CaptureFlats { .. } | CaptureDarks { .. } | CaptureFlatDarks { .. } | CaptureProminence { .. });
        if (Self::touches_mount(cmd) && !allowed) || capture_start { Some(crate::msg::keyed("polar.turn.busy", &[])) } else { None }
    }

    /// Stop motion (`cmd_mount_stop`): the stop is sent by the caller right after; the turn then ends as `Stopped` once it is confirmed. A turn that is
    /// already ending for another reason keeps that reason.
    pub(super) fn polar_cancel(&mut self) {
        let now = self.now();
        if let Some(run) = self.polar.turn.as_mut() {
            if run.running() {
                run.progress_at_stop = run.progress();
                run.stage = Stage::Stopping { since: now, ending: Ending::Stopped, params: Vec::new() };
            }
        }
    }

    /// One tick of the turn.
    pub(super) fn step_polar(&mut self) {
        let now = self.now();
        let Some(run) = self.polar.turn.as_mut() else { return };
        if now.duration_since(run.last_poll) < POLL { return; }
        run.last_poll = now;
        if run.running() { self.polar_step_running(now) } else { self.polar_step_stopping(now) }
    }

    /// Sends our stop (the one stop path, ADR 0030) and waits for it to be confirmed.
    fn polar_begin_stop(&mut self, now: Instant, ending: Ending, params: Vec<(&'static str, String)>) {
        let r = self.send_our_stop();
        if let Some(run) = self.polar.turn.as_mut() {
            run.progress_at_stop = run.progress();
            run.stage = Stage::Stopping { since: now, ending, params };
        }
        if let Err(e) = r { self.event("polar_turn_stop_error", json!({ "error": e })); }
    }

    fn polar_step_running(&mut self, now: Instant) {
        if !self.mnt.mount.connected() {
            // the driver was dropped (a link that was lost): it stops the mount on its way out; there is nothing left to send
            return self.polar_finish(Ending::Failed("polar.turn.link_lost"), Vec::new(), None);
        }
        let Some((ra, dec)) = (match self.mnt.mount.equatorial() { Some(Ok(Some(p))) => Some(p), _ => None }) else {
            let run = self.polar.turn.as_mut().expect("a turn runs");
            run.read_failures += 1;
            if run.read_failures >= READ_FAILURES {
                self.polar_begin_stop(now, Ending::Failed("polar.turn.link_lost"), Vec::new());
            }
            return;
        };
        let run = self.polar.turn.as_mut().expect("a turn runs");
        run.read_failures = 0;
        run.east_deg += wrap_hours(ra - run.last_ra) * 15.0;
        run.last_ra = ra;
        let (progress, elapsed, rate) = (run.progress(), now.duration_since(run.started).as_secs_f64(), run.rate_deg_s());
        let (start_dec, stop_at, cap, limits, (lat, lon)) = (run.start_dec, run.plan.stop_at_deg(), run.cap_s, run.limits, run.site);
        let fmt = |v: f64| format!("{v:.1}");
        if (dec - start_dec).abs() > DEC_TOLERANCE_DEG {
            return self.polar_begin_stop(now, Ending::Failed("polar.turn.dec_moved"), vec![("degrees", fmt((dec - start_dec).abs()))]);
        }
        if elapsed >= WRONG_WAY_AFTER_S && progress < -MOVED_FRACTION * rate * elapsed {
            return self.polar_begin_stop(now, Ending::Failed("polar.turn.wrong_way"), Vec::new());
        }
        if progress >= stop_at {
            return self.polar_begin_stop(now, Ending::Done, Vec::new());
        }
        if let Some(l) = limits {
            let now_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
            let ha = hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now_unix, lon), ra);
            if let Err(v) = crate::mountlimits::check_slew(&l, None, (ha, dec), lat) {
                return self.polar_begin_stop(now, Ending::Failed("polar.turn.limit"), vec![("value", fmt(v.value))]);
            }
        }
        if elapsed >= NO_MOTION_AFTER_S && progress < MOVED_FRACTION * rate * elapsed {
            return self.polar_begin_stop(now, Ending::Failed("polar.turn.no_motion"), vec![("seconds", fmt(elapsed)), ("degrees", fmt(progress.abs()))]);
        }
        if elapsed >= cap {
            return self.polar_begin_stop(now, Ending::Failed("polar.turn.time_cap"), vec![("seconds", format!("{elapsed:.0}")), ("degrees", fmt(progress)), ("planned", fmt(self.polar.turn.as_ref().map_or(0.0, |r| r.plan.planned_deg)))]);
        }
    }

    fn polar_step_stopping(&mut self, now: Instant) {
        let Some(run) = self.polar.turn.as_ref() else { return };
        let Stage::Stopping { since, ending, params } = &run.stage else { return };
        let waited = now.duration_since(*since);
        if self.pad.stop_watch.is_armed() && waited < STOP_WAIT { return; }
        let (ending, params) = (ending.clone(), params.clone());
        // the stop was confirmed or given up: a mount that still says it slews did not stop (the notice of `verify_our_stop` has said so)
        let still_moving = self.mnt.mount.connected() && (self.mnt.state.slewing == Some(true) || waited >= STOP_WAIT);
        if still_moving { return self.polar_finish(Ending::Failed("polar.turn.stop_unconfirmed"), Vec::new(), None); }
        let final_reading = match self.mnt.mount.equatorial() { Some(Ok(Some(p))) => Some(p), _ => None };
        self.polar_finish(ending, params, final_reading);
    }

    /// The end: the last reading counts the overshoot, tracking is put back, the outcome is kept and said. `reading`: where the mount is now, when it is known.
    fn polar_finish(&mut self, ending: Ending, params: Vec<(&'static str, String)>, reading: Option<(f64, f64)>) {
        let Some(mut run) = self.polar.turn.take() else { return };
        let mut ending = ending;
        let mut params = params;
        if let Some((ra, dec)) = reading {
            run.east_deg += wrap_hours(ra - run.last_ra) * 15.0;
            run.last_ra = ra;
            if ending == Ending::Done && (dec - run.start_dec).abs() > DEC_TOLERANCE_DEG {
                ending = Ending::Failed("polar.turn.dec_moved");
                params = vec![("degrees", format!("{:.1}", (dec - run.start_dec).abs()))];
            }
        }
        let turned = run.progress();
        let measured = reading.is_some() && matches!(ending, Ending::Done | Ending::Stopped);
        let overshoot = measured.then(|| (turned - run.progress_at_stop).max(0.0));
        if let (Some(o), Ending::Done) = (overshoot, &ending) { self.polar.last_overshoot = Some((run.plan.speed_x, o)); }
        // the stop of an AM3 may have ended its tracking (H4): the box puts it back whatever the mount says, when it was on
        if run.was_tracking && self.mnt.mount.connected() {
            let r = self.mnt.mount.port().ok_or("no mount connected").map_err(|e| e.to_string()).and_then(|mut m| m.set_tracking(true).map_err(|e| e.to_string()));
            match r {
                Ok(()) => self.mnt.tracking = true,
                Err(e) => { self.event("polar_turn_tracking_not_restored", json!({ "error": e })); self.notice_key("warning", "polar.turn.tracking_not_restored", &[("error", e)]); }
            }
        }
        let elapsed = self.now().duration_since(run.started).as_secs_f64();
        let outcome = TurnOutcome { ending: ending.clone(), turned_deg: turned, planned_deg: run.plan.planned_deg, overshoot_deg: overshoot, elapsed_s: elapsed, speed_x: run.plan.speed_x };
        let detail = json!({ "turned_deg": turned, "planned_deg": run.plan.planned_deg, "overshoot_deg": overshoot, "elapsed_s": (elapsed * 10.0).round() / 10.0, "speed_x": run.plan.speed_x });
        match &ending {
            Ending::Done => self.event("polar_turn_done", detail),
            Ending::Stopped => self.event("polar_turn_stopped", detail),
            Ending::Failed(key) => {
                let mut d = detail;
                d["key"] = json!(key);
                d["params"] = json!(params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>());
                self.event("polar_turn_failed", d);
                self.notice_key("warning", key, &params);
            }
        }
        self.polar.last = Some(outcome);
        self.publish();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hours_wrap_to_the_short_way_round() {
        assert!((wrap_hours(23.9 - 0.1) + 0.2).abs() < 1e-9);
        assert!((wrap_hours(0.1 - 23.9) - 0.2).abs() < 1e-9);
        assert!((wrap_hours(1.0 - 0.5) - 0.5).abs() < 1e-9);
    }
}
