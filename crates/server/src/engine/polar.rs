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
    /// The parameters of the message of a failure (its key is in `ending`).
    pub params: Vec<(&'static str, String)>,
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
    /// The run (PA-3): none while idle.
    pub(super) run: Option<Run>,
    /// The checks of a start were just made (`cmd_polar_start`): the machine's `Check` action takes them as done.
    checked: bool,
    /// The total error the last run ended with (the ring of the next one, and "previous" on the done screen).
    previous_total: Option<f64>,
}

/// A refusal: the key and its parameters.
struct Refused { key: &'static str, params: Vec<(&'static str, String)> }

fn refuse(key: &'static str) -> Refused { Refused { key, params: Vec::new() } }

struct Checked { plan: TurnPlan, ra: f64, dec: f64, limits: Option<crate::mountlimits::MountLimits>, site: (f64, f64) }

fn wrap_hours(d: f64) -> f64 { let h = d.rem_euclid(24.0); if h > 12.0 { h - 24.0 } else { h } }

impl Engine {
    /// The refusal list: everything that is judged BEFORE the mount is sent anything. The first thing that is wrong.
    fn check_polar_turn(&mut self, req: &TurnReq) -> Result<Checked, Refused> { self.check_polar_turn_ex(req, false) }

    /// `covered`: the turn is over ground the run has just been over (a way back): the side-of-the-meridian and the near-pole rules for new ground are skipped.
    fn check_polar_turn_ex(&mut self, req: &TurnReq, covered: bool) -> Result<Checked, Refused> {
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
        if let Err(r) = sp::check_turn_covered(&turn, &tl, Some(sun), req.margin_deg, covered) {
            return Err(Refused { key: r.key, params: vec![("at", r.at_deg.map(|a| format!("{a:.0}")).unwrap_or_default()), ("value", r.value.map(|v| format!("{v:.1}")).unwrap_or_default())] });
        }
        let last = self.polar.last_overshoot.filter(|(s, _)| *s == speed_x).map(|(_, o)| o);
        let Some(plan) = sp::plan_turn(speed_x, req.deg, last) else { return Err(refuse("polar.turn.bad_angle")) };
        Ok(Checked { plan, ra, dec, limits, site: (site.latitude, site.longitude) })
    }

    /// Starts a turn. The reply is the plan; a refusal sends the mount nothing and changes nothing.
    pub(super) fn cmd_polar_turn(&mut self, req: TurnReq) -> Reply { self.cmd_polar_turn_ex(req, false) }

    fn cmd_polar_turn_ex(&mut self, req: TurnReq, covered: bool) -> Reply {
        let c = match self.check_polar_turn_ex(&req, covered) {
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

    /// A polar alignment run or turn is active (the mount and the camera are its).
    pub(super) fn polar_active(&self) -> bool {
        self.polar.turn.is_some() || self.polar.run.as_ref().is_some_and(|r| r.phase.is_active())
    }

    /// While a turn runs, nothing else may take the mount: everything that moves it, points it, connects or disconnects it is refused with a reason, and so
    /// is the start of a recording. What stops things (Stop motion, the capture's stop, stopping the guider) and what only reads goes through.
    pub(super) fn polar_busy(&self, cmd: &Command) -> Option<String> {
        let turn = self.polar.turn.is_some();
        let run = self.polar.run.as_ref().is_some_and(|r| r.phase.is_active());
        if !turn && !run { return None; }
        use Command::*;
        let allowed = matches!(cmd, MountStop | CaptureStop | CloseCamera | StopGuiding | StopTracking | StarGuideStop | SetAutoFlip { .. }
            | PolarStart(_) | PolarContinue | PolarReturn { .. } | PolarMeasureAgain { .. } | PolarUpdates { .. } | PolarFinish | PolarStop);
        let capture_start = matches!(cmd, CaptureSingle { .. } | CaptureLanes { .. } | CaptureBursts { .. } | CaptureFlats { .. } | CaptureDarks { .. } | CaptureDarkSeries { .. } | CaptureFlatDarks { .. } | CaptureProminence { .. });
        // a run owns the camera's exposure and the solver as well: nothing else takes them while it goes
        let takes_picture = run && matches!(cmd, Expose | PlateSolve { .. } | SetManualExposure { .. } | OpenCamera { .. });
        if (Self::touches_mount(cmd) && !allowed) || capture_start || takes_picture {
            Some(if turn { crate::msg::keyed("polar.turn.busy", &[]) } else { crate::msg::keyed("polar.run.busy", &[]) })
        } else { None }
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
        // the run hears it too: a turn that is stopped, or a picture that is not taken, leaves it stopped (the caller sends the stop)
        self.polar_feed(Event::StopMotion, true);
    }

    /// One tick of the turn.
    pub(super) fn step_polar(&mut self) {
        self.step_polar_run();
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
        let outcome = TurnOutcome { ending: ending.clone(), turned_deg: turned, planned_deg: run.plan.planned_deg, overshoot_deg: overshoot, elapsed_s: elapsed, speed_x: run.plan.speed_x, params: if matches!(ending, Ending::Failed(_)) { params.clone() } else { Vec::new() } };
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

// ======================================================================================================================================================
// The run (PA-3): the state machine of `polarrun.rs` driven by the real pieces. The three pictures, the turns between them, the fit and the live loop on
// the box. Nothing here moves the mount except `cmd_polar_turn` (the turn above), and Stop motion, Continue, Return, Finish are the only ways out of a
// waiting state: a stopped or failed run never goes on by itself.
// ======================================================================================================================================================
use crate::polarrun::{self as pr, Action, Event, Mode, Phase};
use skyctl_sky::horizon::Site;

/// The turn between two pictures, degrees: what the run accepts (the design says 20 to 45; the lower bound is what three pictures need to turn about the
/// axis by `crate::polar::MIN_SPREAD_DEG`, the tests use it).
pub const MIN_STEP_DEG: f64 = 8.0;
pub const MAX_STEP_DEG: f64 = 60.0;
/// The mount must have stood still this long before the next picture's exposure starts.
const SETTLE: Duration = Duration::from_secs(2);
/// The live loop stops by itself after this long without a change of `CHANGE_ARCMIN`.
const IDLE_STOP: Duration = Duration::from_secs(15 * 60);
/// A live value this far from the last one waits for a second solve that agrees (within `AGREE_ARCMIN`) before it is shown.
const JUMP_ARCMIN: f64 = 30.0;
const AGREE_ARCMIN: f64 = 5.0;
const CHANGE_ARCMIN: f64 = 0.5;
/// More than this after the exposure should have ended and the picture is not there: the camera is gone.
const EXPOSE_SLACK_S: f64 = 30.0;
/// The turns smaller than this are not worth a command (a return from where the mount already is).
const MIN_RETURN_DEG: f64 = 0.3;

/// What is asked for. The route builds it from the person's settings.
#[derive(Clone, Debug)]
pub struct RunReq {
    pub mode: Mode,
    pub direction: Direction,
    pub step_deg: f64,
    pub tube_side: Option<Direction>,
    pub counterweight_down: bool,
    /// The person has been told the direction and the total turn and said yes (the box turns the mount).
    pub confirm: bool,
    pub margin_deg: f64,
    /// Tests only: the settle time, the idle stop and the cap of a turn, in seconds (`None`: the run's own).
    pub settle_s: Option<f64>,
    pub idle_stop_s: Option<f64>,
    pub turn_cap_s: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Updates { On, Paused, IdleStopped }
impl Updates { fn key(self) -> &'static str { match self { Updates::On => "on", Updates::Paused => "paused", Updates::IdleStopped => "idle_stopped" } } }

enum Sub {
    None,
    /// Waits until the mount has stood still long enough, then exposes.
    Settle(Instant),
    /// An exposure was asked for at `asked`; its picture is the first frame made after that.
    Expose { asked: Instant, deadline: Instant },
    /// The picture of this exposure is being solved.
    Solving { frame_at: std::time::SystemTime, start_unix: f64, exposure_s: f64, exposure_n: u64 },
    /// The live loop waits a moment before the next exposure.
    LiveWait(Instant),
}

struct PointRec { fix: crate::polar::Fix, stars: Option<u32>, solve_s: f64, exposure_s: f64, rotation_deg: Option<f64>, try_n: u8 }

struct Live {
    error: crate::polar::PolarError,
    bullseye: Value,
    at_unix: f64,
    frame_mid_unix: f64,
    turned_alt_arcmin: f64,
    turned_az_arcmin: f64,
    /// A value far from the last one that waits for a second solve to agree.
    pending_jump: Option<f64>,
    /// Solves that did not fit (a trailed picture, a wrong solve): skipped without an error.
    skipped: u32,
    /// The total at the last change of `CHANGE_ARCMIN` (what the idle stop counts from).
    changed_total: f64,
    last_logged: Option<(Instant, f64)>,
}

pub(super) struct Run {
    phase: Phase,
    mode: Mode,
    req: RunReq,
    /// The direction of the next turn between pictures: the person's, and the other way after a "Measure again" (back along the last arc).
    dir: Direction,
    points: Vec<PointRec>,
    sub: Sub,
    /// What the turns of this measurement have turned so far, degrees in `dir`.
    net_deg: f64,
    /// The next turns go over ground the run has been over (the way back along the last arc): the rules for new ground are not asked again.
    covered: bool,
    measurement: Option<crate::polar::Measurement>,
    live: Option<Live>,
    updates: Updates,
    last_change: Instant,
    reason: Option<(&'static str, Vec<(&'static str, String)>)>,
    pending_params: Vec<(&'static str, String)>,
    /// The exposure the camera had before a longer third try, to be put back.
    exposure_restore: Option<f64>,
    exposures: u64,
    /// The star the ring is drawn on, as a place on the sky (J2000 hours, degrees): the same star across updates.
    star_sky: Option<(f64, f64)>,
    overlay: Option<Value>,
    last_pub: Option<Instant>,
    started_unix: f64,
}

fn tag(p: &Phase) -> &'static str {
    match p {
        Phase::Idle => "idle", Phase::Checking => "checking", Phase::Solving { .. } => "solving", Phase::Turning { .. } => "turning",
        Phase::WaitingForHand { .. } => "waiting_for_hand", Phase::Measuring => "measuring", Phase::Adjusting => "adjusting", Phase::Returning => "returning",
        Phase::Done => "done", Phase::Stopped { .. } => "stopped", Phase::Failed { .. } => "failed",
    }
}

fn opposite(d: Direction) -> Direction { if d == Direction::West { Direction::East } else { Direction::West } }
fn dir_name(d: Direction) -> &'static str { if d == Direction::West { "west" } else { "east" } }

fn msg_json(key: &str, params: &[(&str, String)]) -> Value { serde_json::to_value(crate::msg::msg(key, params)).unwrap_or_default() }

impl Engine {
    /// During a run the simulated solve answers for the middle of the picture's exposure (the time the run gives the point), not for the moment the solve
    /// starts: a loaded machine solves seconds later and the simulated axis error would turn by 15 arcseconds a second.
    pub(super) fn polar_sim_picture_time(&self, frame_at: std::time::SystemTime) -> Option<f64> {
        self.polar.run.as_ref()?;
        Some(crate::polar::mid_exposure_unix(unix_of(frame_at), (self.exposure() / 1e6).max(0.001)))
    }
}

fn unix_of(t: std::time::SystemTime) -> f64 { t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

impl Run {
    fn new(req: RunReq, now: Instant) -> Run {
        Run {
            phase: Phase::Idle, mode: req.mode, dir: req.direction, req, points: Vec::new(), sub: Sub::None, net_deg: 0.0, covered: false, measurement: None, live: None, updates: Updates::On,
            last_change: now, reason: None, pending_params: Vec::new(), exposure_restore: None, exposures: 0, star_sky: None, overlay: None, last_pub: None,
            started_unix: skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0),
        }
    }
}

impl Engine {
    fn polar_site(&self) -> Option<Site> { self.site_time.site.map(|s| Site::new(s.latitude, s.longitude)) }

    /// The preconditions of a run: each a key with a reason, the first that fails. In `Box` mode the whole arc (twice the step) is judged too, and
    /// nothing is sent to the mount.
    fn check_run(&mut self, req: &RunReq, dir: Direction, covered: bool) -> Result<(), Refused> {
        if self.polar_site().is_none() { return Err(refuse("polar.error.no_site")); }
        if !self.cam.camera.is_open() { return Err(refuse("polar.check.no_camera")); }
        if !self.cam.manual_exposure { return Err(refuse("polar.check.not_still")); }
        if !self.simulated_camera() && !self.out.status.solver.ready { return Err(refuse("polar.check.no_solver")); }
        if self.solve.job.is_some() { return Err(refuse("polar.check.solving")); }
        if self.focus.state.is_some() { return Err(refuse("polar.check.focusing")); }
        if req.mode == Mode::Box {
            let t = TurnReq { direction: dir, deg: 2.0 * req.step_deg, tube_side: req.tube_side, counterweight_down: req.counterweight_down, margin_deg: req.margin_deg, time_cap_s: None };
            let c = self.check_polar_turn_ex(&t, covered)?;
            // the live loop needs the picture where the run ends to have a north-south component: on the vertical or the east-west line the two knobs cannot
            // be told apart (`adjust`): said now, not after three pictures. East is more right ascension.
            if let Some(site) = self.site_time.site {
                let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
                let end_ra = (c.ra + if dir == Direction::East { 1.0 } else { -1.0 } * t.deg / 15.0).rem_euclid(24.0);
                let (alt, az) = skyctl_tracking::solar::alt_az(end_ra, c.dec, now, site.latitude, site.longitude);
                if skyctl_sky::polar::screw_condition(crate::polar::vec_of(alt, az)) < skyctl_sky::polar::MIN_SCREW_CONDITION { return Err(refuse("polar.error.cannot_tell_the_knobs")); }
            }
        } else if self.require_idle().is_err() {
            return Err(refuse("polar.check.capturing"));
        }
        Ok(())
    }

    /// Starts a run. A refusal answers with its reason and changes nothing: no state, no exposure, nothing sent to the mount.
    pub(super) fn cmd_polar_start(&mut self, req: RunReq) -> Reply {
        if self.polar.run.as_ref().is_some_and(|r| r.phase.is_active()) || self.polar.turn.is_some() { return Err(crate::msg::keyed("polar.run.busy", &[])); }
        if !(MIN_STEP_DEG..=MAX_STEP_DEG).contains(&req.step_deg) {
            return Err(crate::msg::keyed("polar.check.bad_step", &[("min", format!("{MIN_STEP_DEG:.0}")), ("max", format!("{MAX_STEP_DEG:.0}"))]));
        }
        if req.mode == Mode::Box && !req.confirm {
            return Err(crate::msg::keyed("polar.run.confirm", &[("direction", dir_name(req.direction).to_string()), ("degrees", format!("{:.0}", 2.0 * req.step_deg))]));
        }
        if let Err(r) = self.check_run(&req, req.direction, false) {
            self.event("polar_run_refused", json!({ "key": r.key, "params": r.params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>() }));
            return Err(crate::msg::keyed(r.key, &r.params));
        }
        let now = self.now();
        let mut run = Run::new(req.clone(), now);
        run.phase = Phase::Idle;
        self.polar.run = Some(run);
        self.polar_remember_start(&req);
        self.polar.last = None;
        self.event("polar_run", json!({ "state": "started", "mode": req.mode, "direction": dir_name(req.direction), "step_deg": req.step_deg, "counterweight_down": req.counterweight_down }));
        // the checks above are the `Check` action: the machine takes them as done
        self.polar.checked = true;
        self.polar_feed(Event::Start(req.mode), false);
        Ok(self.polar_status().unwrap_or(json!({})))
    }

    /// Continue: after a Stop motion the next picture where the mount is; after a failure the picture again; by hand, "I turned it".
    pub(super) fn cmd_polar_continue(&mut self) -> Reply {
        if self.polar.turn.is_some() { return Err(crate::msg::keyed("polar.turn.busy", &[])); }
        let Some(run) = self.polar.run.as_ref() else { return Err(crate::msg::keyed("polar.run.none", &[])) };
        let ev = match run.phase { Phase::Stopped { .. } => Event::Continue, Phase::Failed { .. } => Event::Retry, Phase::WaitingForHand { .. } => Event::PersonTurned, _ => return Err(crate::msg::keyed("polar.run.not_now", &[])) };
        let before = run.phase;
        if matches!(ev, Event::Retry) && matches!(before, Phase::Failed { n: 0, .. }) { self.polar.checked = false; }
        self.polar_feed(ev, false);
        if self.polar.run.as_ref().is_some_and(|r| r.phase == before) { return Err(crate::msg::keyed("polar.run.not_now", &[])); }
        Ok(self.polar_status().unwrap_or(json!({})))
    }

    /// Return: the box turns the axis back to the first picture's place, the way it came.
    pub(super) fn cmd_polar_return(&mut self, confirm: bool) -> Reply {
        if self.polar.turn.is_some() { return Err(crate::msg::keyed("polar.turn.busy", &[])); }
        let Some(run) = self.polar.run.as_ref() else { return Err(crate::msg::keyed("polar.run.none", &[])) };
        if run.mode != Mode::Box || !matches!(run.phase, Phase::Done | Phase::Stopped { .. } | Phase::Adjusting) { return Err(crate::msg::keyed("polar.run.not_now", &[])); }
        if !confirm { return Err(crate::msg::keyed("polar.run.confirm", &[("direction", dir_name(opposite(run.dir)).to_string()), ("degrees", format!("{:.0}", run.net_deg))])); }
        self.polar_feed(Event::Return, false);
        Ok(self.polar_status().unwrap_or(json!({})))
    }

    /// Measure again: three new pictures, back along the arc, the arc judged again.
    pub(super) fn cmd_polar_measure_again(&mut self, confirm: bool) -> Reply {
        if self.polar.turn.is_some() { return Err(crate::msg::keyed("polar.turn.busy", &[])); }
        let Some(run) = self.polar.run.as_ref() else { return Err(crate::msg::keyed("polar.run.none", &[])) };
        if !matches!(run.phase, Phase::Done | Phase::Adjusting) { return Err(crate::msg::keyed("polar.run.not_now", &[])); }
        if run.mode == Mode::Box && !confirm { return Err(crate::msg::keyed("polar.run.confirm", &[("direction", dir_name(opposite(run.dir)).to_string()), ("degrees", format!("{:.0}", 2.0 * run.req.step_deg))])); }
        // the next three pictures go back along the arc the last three made: no new ground
        let run = self.polar.run.as_mut().expect("a run");
        // from the far end of the arc the way is back (ground just covered); from the first picture's place it is the same way again
        if run.net_deg >= MIN_RETURN_DEG { run.dir = opposite(run.dir); run.covered = true; } else { run.covered = false; }
        run.points.clear();
        run.net_deg = 0.0;
        run.reason = None;
        self.polar.checked = false;
        self.polar_feed(Event::MeasureAgain, false);
        Ok(self.polar_status().unwrap_or(json!({})))
    }

    /// Pause or resume the live updates.
    pub(super) fn cmd_polar_updates(&mut self, on: bool) -> Reply {
        let now = self.now();
        let Some(run) = self.polar.run.as_mut() else { return Err(crate::msg::keyed("polar.run.none", &[])) };
        if run.phase != Phase::Adjusting { return Err(crate::msg::keyed("polar.run.not_now", &[])); }
        if on {
            run.updates = Updates::On;
            run.last_change = now;
            if matches!(run.sub, Sub::None) { run.sub = Sub::LiveWait(now); }
        } else {
            run.updates = Updates::Paused;
            if matches!(run.sub, Sub::LiveWait(_)) { run.sub = Sub::None; }
            if let Some(o) = run.overlay.as_mut() { o["paused"] = msg_json("polar.overlay.paused", &[]); }
        }
        self.polar_publish(true);
        Ok(self.polar_status().unwrap_or(json!({})))
    }

    /// Finish: never refused. Ends a live loop (the value is kept), stops a turn, and leaves a finished run.
    pub(super) fn cmd_polar_finish(&mut self) -> Reply {
        if self.polar.run.is_none() { return Ok(json!({})); }
        self.polar_feed(Event::Finish, false);
        Ok(self.polar_status().unwrap_or(json!({ "state": "idle" })))
    }

    /// Stop motion for the run: the turn's own stop when the mount is connected, else only the run's.
    pub(super) fn cmd_polar_stop(&mut self) -> Reply {
        if self.mnt.mount.connected() { self.cmd_mount_stop() } else { self.polar_cancel(); Ok(json!({})) }
    }

    /// PA-5: the settings of this run are kept for the next start, and the last saved result is "previous" when this process has none (a restart).
    fn polar_remember_start(&mut self, req: &RunReq) {
        let file = self.storage.config_file().to_path_buf();
        let setup = self.cam.setups.active.clone();
        if self.polar.previous_total.is_none() { self.polar.previous_total = crate::polarsaved::load(&file, setup.as_deref()).results.first().map(|r| r.total_arcmin); }
        let s = crate::polarsaved::Settings { direction: dir_name(req.direction).to_string(), step_deg: req.step_deg };
        if let Err(e) = crate::polarsaved::save_settings(&file, setup.as_deref(), s) { self.event("polar_saved_failed", json!({ "error": e })); }
    }

    /// PA-5: a run that ends with a value keeps it (UTC time, the error in arcminutes, no place) in the active setup's list.
    fn polar_remember_end(&mut self, previous_total: Option<f64>) {
        let Some(run) = self.polar.run.as_ref() else { return };
        let Some(l) = run.live.as_ref() else { return };
        let measured = run.measurement.as_ref().map_or(false, |m| (m.error.total_arcmin - l.error.total_arcmin).abs() < 1e-6);
        let at = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
        let r = crate::polarsaved::result_at(at, l.error.move_alt_arcmin, l.error.move_az_arcmin, l.error.total_arcmin, previous_total, measured);
        let file = self.storage.config_file().to_path_buf();
        if let Err(e) = crate::polarsaved::add_result(&file, self.cam.setups.active.as_deref(), r) { self.event("polar_saved_failed", json!({ "error": e })); }
    }

    /// Feeds an event to the machine and does what it says, and what that leads to (a check passed, a fit made, a turn refused).
    fn polar_feed(&mut self, ev: Event, stop_by_caller: bool) {
        let mut queue = vec![ev];
        let mut guard = 0;
        while let Some(ev) = queue.pop() {
            guard += 1;
            if guard > 32 { break; }
            let Some(run) = self.polar.run.as_mut() else { return };
            let before = run.phase;
            let (phase, actions) = pr::next(run.phase, run.mode, ev);
            run.phase = phase;
            if phase != before {
                let reason = if let Phase::Failed { reason, .. } = phase { Some(reason) } else { None };
                self.event("polar_run", json!({ "state": tag(&phase), "from": tag(&before), "reason": reason }));
                self.polar_on_change(before, phase);
            }
            for a in actions {
                if let Some(e) = self.polar_act(a, stop_by_caller) { queue.push(e); }
            }
            if self.polar.run.is_none() { break; }
        }
        self.polar_publish(true);
    }

    /// What a new state means beyond the actions: the reason of a failure, the cleaning up of what a run leaves, the end of a run.
    fn polar_on_change(&mut self, _before: Phase, after: Phase) {
        let before_total = self.polar.previous_total;
        let mut remember = false;
        let Some(run) = self.polar.run.as_mut() else { return };
        match after {
            Phase::Failed { reason, .. } => { run.reason = Some((reason, std::mem::take(&mut run.pending_params))); }
            Phase::Stopped { .. } => { run.reason = None; }
            Phase::Checking | Phase::Solving { .. } | Phase::Measuring => { run.reason = None; }
            _ => {}
        }
        if matches!(after, Phase::Stopped { .. } | Phase::Failed { .. } | Phase::Done | Phase::Idle) {
            let was_solving = matches!(run.sub, Sub::Solving { .. });
            run.sub = Sub::None;
            if matches!(after, Phase::Done | Phase::Idle) {
                if let Some(l) = run.live.as_ref() { self.polar.previous_total = Some(l.error.total_arcmin); }
                remember = after == Phase::Done || _before != Phase::Done;
            }
            if was_solving && self.solve.job.is_some() { let _ = self.cmd_solve_cancel(); }
            self.polar_restore_exposure();
        }
        if remember { self.polar_remember_end(before_total); }
        if after == Phase::Idle { self.polar.run = None; }
    }

    fn polar_restore_exposure(&mut self) {
        if let Some(us) = self.polar.run.as_mut().and_then(|r| r.exposure_restore.take()) { self.set_exposure(us); }
    }

    /// Does one action of the machine; the event it leads to at once, if any.
    fn polar_act(&mut self, a: Action, stop_by_caller: bool) -> Option<Event> {
        let now = self.now();
        match a {
            Action::Check => {
                if std::mem::replace(&mut self.polar.checked, false) { return Some(Event::ChecksPassed); }
                let (req, dir, covered) = { let r = self.polar.run.as_ref()?; (r.req.clone(), r.dir, r.covered) };
                match self.check_run(&req, dir, covered) {
                    Ok(()) => Some(Event::ChecksPassed),
                    Err(r) => { if let Some(run) = self.polar.run.as_mut() { run.pending_params = r.params.clone(); } Some(Event::ChecksRefused(r.key)) }
                }
            }
            Action::ExposeAndSolve { n, try_n, longer } => {
                if longer {
                    let cur = self.exposure();
                    let max = self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == CTRL_EXPOSURE_US)).map(|c| c.max).unwrap_or(cur);
                    let run = self.polar.run.as_mut()?;
                    if run.exposure_restore.is_none() { run.exposure_restore = Some(cur); }
                    self.set_exposure((cur * 2.0).min(max));
                } else if try_n == 1 {
                    self.polar_restore_exposure();
                }
                let run = self.polar.run.as_mut()?;
                let wait = if try_n == 1 && n > 1 { run.req.settle_s.map(Duration::from_secs_f64).unwrap_or(SETTLE) } else { Duration::ZERO };
                run.sub = Sub::Settle(now + wait);
                None
            }
            Action::BeginTurn { back, .. } => self.polar_begin_turn(back),
            Action::StopTurn => {
                self.polar_cancel_turn();
                if !stop_by_caller { if let Err(e) = self.send_our_stop() { self.event("polar_turn_stop_error", json!({ "error": e })); } }
                None
            }
            Action::Fit => self.polar_fit(),
            Action::StartLive => {
                let site = self.polar_site()?;
                let prev = self.polar.previous_total;
                let run = self.polar.run.as_mut()?;
                let m = run.measurement.clone()?;
                run.updates = Updates::On;
                run.last_change = now;
                run.live = Some(Live { bullseye: crate::polar::bullseye(&m.error, site, prev), changed_total: m.error.total_arcmin, error: m.error, at_unix: m.reference.at_unix, frame_mid_unix: m.reference.at_unix,
                    turned_alt_arcmin: 0.0, turned_az_arcmin: 0.0, pending_jump: None, skipped: 0, last_logged: None });
                run.sub = Sub::LiveWait(now);
                None
            }
            Action::StopLive => { if let Some(r) = self.polar.run.as_mut() { r.sub = Sub::None; } None }
            Action::AskHand { n } => {
                let run = self.polar.run.as_mut()?;
                run.sub = Sub::None;
                let _ = n;
                None
            }
        }
    }

    /// The turn between pictures, or back along the arc (the way it came, by the angle the turns made, not by a fixed one).
    fn polar_begin_turn(&mut self, back: bool) -> Option<Event> {
        let run = self.polar.run.as_ref()?;
        let (dir, deg) = if back { (opposite(run.dir), run.net_deg) } else { (run.dir, run.req.step_deg) };
        let (tube_side, cw, margin, cap, covered) = (run.req.tube_side, run.req.counterweight_down, run.req.margin_deg, run.req.turn_cap_s, run.covered);
        if back && deg < MIN_RETURN_DEG { return Some(Event::TurnDone); }
        // a turn back is a turn the other way: the person's side of the tube is the other side too
        let tube_side = if back { tube_side.map(opposite) } else { tube_side };
        let req = TurnReq { direction: dir, deg, tube_side, counterweight_down: cw, margin_deg: margin, time_cap_s: cap };
        if let Err(r) = self.check_polar_turn_ex(&req, back || covered) {
            self.event("polar_turn_refused", json!({ "key": r.key, "params": r.params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>() }));
            if let Some(run) = self.polar.run.as_mut() { run.pending_params = r.params.clone(); }
            return Some(Event::TurnFailed(r.key));
        }
        match self.cmd_polar_turn_ex(req, back || covered) {
            Ok(_) => None,
            Err(e) => {
                // the mount refused the move: the error it gave, in the message of the key
                let why = crate::msg::lookup(&e).and_then(|(_, p)| p.get("error").and_then(|v| v.as_str().map(str::to_string))).unwrap_or(e);
                if let Some(run) = self.polar.run.as_mut() { run.pending_params = vec![("error", why)]; }
                Some(Event::TurnFailed("polar.turn.start_failed"))
            }
        }
    }

    /// Stop motion: the turn that is running ends as stopped once the caller's stop is confirmed (`polar_cancel` is called by `cmd_mount_stop` first).
    fn polar_cancel_turn(&mut self) {
        let now = self.now();
        if let Some(run) = self.polar.turn.as_mut() {
            if run.running() {
                run.progress_at_stop = run.progress();
                run.stage = Stage::Stopping { since: now, ending: Ending::Stopped, params: Vec::new() };
            }
        }
    }

    /// The fit of the three pictures against the true pole.
    fn polar_fit(&mut self) -> Option<Event> {
        let site = self.polar_site()?;
        let run = self.polar.run.as_mut()?;
        let fixes: Vec<_> = run.points.iter().map(|p| p.fix).collect();
        // the points carry the refraction (the camera looks along the apparent direction); the pole they are judged against is the true one (the owner's decision, Q7)
        match crate::polar::measure_aim(&fixes, site, true, false) {
            Ok(m) => {
                let detail = json!({ "alt_error_arcmin": m.error.move_alt_arcmin, "az_error_arcmin": m.error.move_az_arcmin, "total_arcmin": m.error.total_arcmin, "fit_rms_arcmin": m.fit_rms_arcmin,
                    "circle_radius_deg": m.circle_radius_deg, "turn_deg": m.spread_deg, "kind": "measured" });
                run.measurement = Some(m);
                self.event("polar_align", detail);
                Some(Event::Measured)
            }
            Err(r) => {
                run.pending_params = r.params.clone();
                self.event("polar_align_refused", json!({ "key": r.key, "params": r.params.iter().cloned().collect::<std::collections::BTreeMap<_, _>>() }));
                Some(Event::MeasureRefused(r.key))
            }
        }
    }

    /// Called at the end of every plate solve (`step_solve`): the run takes the answer when the picture is the one it asked about.
    pub(super) fn polar_on_solved(&mut self, frame_at: std::time::SystemTime) {
        let now = self.now();
        let Some(run) = self.polar.run.as_mut() else { return };
        let Sub::Solving { frame_at: f, start_unix, exposure_s, exposure_n } = run.sub else { return };
        if f != frame_at { return; }
        run.sub = Sub::None;
        let st = self.out.status.solve.clone();
        let fix = st.as_ref().filter(|s| s.phase == "solved").and_then(|s| Some((s.ra_j2000_hours?, s.dec_j2000_deg?, s)));
        let phase = self.polar.run.as_ref().map(|r| r.phase);
        match (phase, fix) {
            (Some(Phase::Solving { n, try_n }), Some((ra, dec, s))) => {
                // the point is timed at the MIDDLE of its exposure (D4): with the mount tracking, a second is 15 arcseconds of sky
                let at = crate::polar::mid_exposure_unix(start_unix, exposure_s);
                let rec = PointRec { fix: crate::polar::Fix { ra_j2000_hours: ra, dec_j2000_deg: dec, at_unix: at }, stars: s.stars, solve_s: s.seconds.unwrap_or(0.0), exposure_s, rotation_deg: s.rotation_deg, try_n };
                self.event("polar_point", json!({ "n": n, "try": try_n, "solved": true, "stars": rec.stars, "solve_s": rec.solve_s, "exposure_s": exposure_s, "mid_unix": at, "ra_j2000_hours": ra, "dec_j2000_deg": dec, "rotation_deg": rec.rotation_deg }));
                if let Some(run) = self.polar.run.as_mut() {
                    run.points.truncate(n as usize - 1);
                    run.points.push(rec);
                }
                self.polar_feed(Event::Solved, false);
            }
            (Some(Phase::Solving { n, try_n }), None) => {
                self.event("polar_point", json!({ "n": n, "try": try_n, "solved": false, "exposure_s": exposure_s }));
                self.polar_feed(Event::SolveFailed, false);
            }
            (Some(Phase::Adjusting), fix) => self.polar_live_update(fix.map(|(ra, dec, s)| (ra, dec, s.stars)), start_unix, exposure_s, exposure_n, now),
            _ => {}
        }
    }

    /// One live solve: the new axis from the picture, the jump rule, the overlay.
    fn polar_live_update(&mut self, fix: Option<(f64, f64, Option<u32>)>, start_unix: f64, exposure_s: f64, exposure_n: u64, now: Instant) {
        let Some(site) = self.polar_site() else { return };
        let Some(run) = self.polar.run.as_mut() else { return };
        run.sub = Sub::LiveWait(now + Duration::from_millis(200));
        // a picture that was on its way when the person pressed Pause does not move the number they paused to read
        if run.updates == Updates::Paused { return }
        let (Some(m), Some(live)) = (run.measurement.as_ref(), run.live.as_mut()) else { return };
        let Some((ra, dec, _)) = fix else { live.skipped += 1; return };
        let at = crate::polar::mid_exposure_unix(start_unix, exposure_s);
        let now_fix = crate::polar::Fix { ra_j2000_hours: ra, dec_j2000_deg: dec, at_unix: at };
        // the mount tracks: the picture moves by the sidereal turn about the axis, and the two knobs are what is left
        let adj = match crate::polar::adjust_aim(m.error.axis_alt_deg, m.error.axis_az_deg, &m.reference, &now_fix, true, site, true, false) {
            Ok(a) => a,
            Err(_) => { live.skipped += 1; return }
        };
        let new_total = adj.error.total_arcmin;
        let last = live.error.total_arcmin;
        let accept = match live.pending_jump {
            Some(p) if (new_total - p).abs() <= AGREE_ARCMIN || (new_total - last).abs() <= JUMP_ARCMIN => { live.pending_jump = None; true }
            Some(_) => { live.pending_jump = Some(new_total); false }
            None if (new_total - last).abs() > JUMP_ARCMIN => { live.pending_jump = Some(new_total); false }
            None => true,
        };
        if !accept { return; }
        let prev_ring = live.bullseye.get("ring_arcmin").and_then(|v| v.as_f64());
        live.bullseye = crate::polar::bullseye(&adj.error, site, prev_ring);
        live.turned_alt_arcmin = adj.turned_alt_arcmin;
        live.turned_az_arcmin = adj.turned_az_arcmin;
        live.at_unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        live.frame_mid_unix = at;
        if (new_total - live.changed_total).abs() >= CHANGE_ARCMIN { live.changed_total = new_total; run.last_change = now; }
        let log = live.last_logged.map_or(true, |(t, v)| now.duration_since(t) >= Duration::from_secs(60) || (new_total - v).abs() >= CHANGE_ARCMIN);
        if log { live.last_logged = Some((now, new_total)); }
        let error = adj.error;
        live.error = error;
        if log {
            self.event("polar_align", json!({ "alt_error_arcmin": error.move_alt_arcmin, "az_error_arcmin": error.move_az_arcmin, "total_arcmin": error.total_arcmin, "kind": "live" }));
        }
        let overlay = self.polar_overlay(&error, at, site, exposure_n);
        if let Some(run) = self.polar.run.as_mut() { run.overlay = Some(overlay); }
    }

    /// The cross-hair for the picture the last solve used: the star, where it will be once the screws have made the correction, and how far that is.
    fn polar_overlay(&mut self, error: &crate::polar::PolarError, at: f64, site: Site, exposure_n: u64) -> Value {
        let paused = |k: &str| json!({ "frame_seq": 0, "exposure_n": exposure_n, "star_px": null, "target_px": null, "inside": false, "distance_arcmin": null, "angle_deg": null, "width": 0, "height": 0, "paused": msg_json(k, &[]) });
        let Some(frame) = self.cam.last_frame.clone() else { return paused("polar.overlay.no_solve") };
        let Some(w) = self.astrometry_wcs(&frame) else { return paused("polar.overlay.no_solve") };
        let tan = crate::polar::Tan { crval_ra_deg: w.crval.0, crval_dec_deg: w.crval.1, crpix: w.crpix, cd: w.cd };
        let size = (frame.width as f64, frame.height as f64);
        let margin = 0.05 * size.0;
        let inside = |p: (f64, f64)| p.0 >= margin && p.0 <= size.0 - margin && p.1 >= margin && p.1 <= size.1 - margin;
        // the same star as before when it is still in the picture; else the brightest one that is not at the edge (a place on the sky, so it needs no tracking in the picture)
        let kept = self.polar.run.as_ref().and_then(|r| r.star_sky).and_then(|(ra, dec)| tan.sky_to_pixel(ra, dec)).filter(|p| inside(*p));
        let star_px = match kept {
            Some(p) => Some(p),
            None => crate::starfind::find_stars(&frame, 1).into_iter().flatten().chain(crate::starfind::bright_spots(&frame)).find(|s| inside((s.x, s.y))).map(|s| (s.x, s.y)),
        };
        let Some(star_px) = star_px else { return paused("polar.overlay.no_star") };
        if kept.is_none() {
            let sky = tan.pixel_to_sky(star_px.0, star_px.1);
            if let Some(run) = self.polar.run.as_mut() { run.star_sky = Some(sky); }
        }
        let correction = crate::polar::correction_for_aim(error.axis_alt_deg, error.axis_az_deg, site, false);
        match crate::polar::overlay(&tan, size, star_px, correction, at, site, true) {
            Some(o) => json!({ "frame_seq": frame.seq, "exposure_n": exposure_n, "width": frame.width, "height": frame.height, "star_px": [o.star_px.0, o.star_px.1], "target_px": [o.target_px.0, o.target_px.1],
                "inside": o.inside, "distance_arcmin": o.distance_arcmin, "angle_deg": o.angle_deg, "paused": null }),
            None => paused("polar.overlay.no_solve"),
        }
    }

    /// The run's own ticks: a turn that ended, the settle, the exposure, the live loop's pace and its idle stop.
    pub(super) fn step_polar_run(&mut self) {
        if self.polar.run.is_none() { return; }
        let now = self.now();
        // a turn that ended: its outcome counts into the angle turned, and says what the machine hears
        if self.polar.turn.is_none() {
            if let Some(o) = self.polar.last.take() {
                if let Some(run) = self.polar.run.as_mut() {
                    // the angle is in the direction of the turn; a turn back counts the other way
                    let back = run.phase == Phase::Returning;
                    run.net_deg = if back { (run.net_deg - o.turned_deg).max(0.0) } else { run.net_deg + o.turned_deg };
                }
                let phase = self.polar.run.as_ref().map(|r| r.phase);
                match (phase, o.ending) {
                    (Some(Phase::Turning { .. }) | Some(Phase::Returning), Ending::Done) => self.polar_feed(Event::TurnDone, false),
                    (Some(Phase::Turning { .. }) | Some(Phase::Returning), Ending::Failed(k)) => {
                        if let Some(run) = self.polar.run.as_mut() { run.pending_params = o.params.clone(); }
                        self.polar_feed(Event::TurnFailed(k), false)
                    }
                    _ => {}
                }
            }
        }
        let Some(run) = self.polar.run.as_mut() else { return };
        // the live loop stops by itself when nothing changes
        if run.phase == Phase::Adjusting && run.updates == Updates::On && now.duration_since(run.last_change) >= run.req.idle_stop_s.map(Duration::from_secs_f64).unwrap_or(IDLE_STOP) && !matches!(run.sub, Sub::Solving { .. }) {
            run.updates = Updates::IdleStopped;
            run.sub = Sub::None;
            self.event("polar_run", json!({ "state": "adjusting", "updates": "idle_stopped" }));
        }
        enum Do { Nothing, Expose(bool), Solve, Fail }
        let todo = {
            let Some(run) = self.polar.run.as_mut() else { return };
            match &run.sub {
                Sub::Settle(t) if now >= *t => Do::Expose(false),
                Sub::LiveWait(t) if now >= *t => if run.updates == Updates::On { Do::Expose(true) } else { run.sub = Sub::None; Do::Nothing },
                Sub::Expose { asked, deadline } => {
                    let fresh = self.cam.last_frame.as_ref().is_some_and(|f| f.t_mono >= *asked);
                    if !self.cam.camera.is_open() || now >= *deadline { Do::Fail } else if fresh { Do::Solve } else { Do::Nothing }
                }
                _ => Do::Nothing,
            }
        };
        match todo {
            Do::Expose(live) => self.polar_expose(live),
            Do::Solve => self.polar_solve_picture(),
            Do::Fail => { self.event("polar_point", json!({ "solved": false, "error": "no picture" })); self.polar_picture_failed() }
            Do::Nothing => {}
        }
        self.polar_publish(false);
    }

    /// Asks the camera for the next exposure (the picture of the point, or of a live update).
    fn polar_expose(&mut self, live: bool) {
        let now = self.now();
        let exposure_s = (self.exposure() / 1e6).max(0.001);
        match self.cmd_expose() {
            Ok(_) => {
                if let Some(run) = self.polar.run.as_mut() {
                    run.exposures += 1;
                    run.sub = Sub::Expose { asked: now, deadline: now + Duration::from_secs_f64(exposure_s + EXPOSE_SLACK_S) };
                }
            }
            Err(e) => {
                let _ = live;
                self.event("polar_point", json!({ "solved": false, "error": e }));
                self.polar_picture_failed();
            }
        }
    }

    /// The exposure is in: solve it.
    fn polar_solve_picture(&mut self) {
        let Some(frame) = self.cam.last_frame.clone() else { return self.polar_picture_failed() };
        let exposure_s = (self.exposure() / 1e6).max(0.001);
        let frame_at = frame.captured_at;
        match self.cmd_plate_solve(false) {
            Ok(_) => {
                if let Some(run) = self.polar.run.as_mut() { run.sub = Sub::Solving { frame_at, start_unix: unix_of(frame_at), exposure_s, exposure_n: run.exposures }; }
            }
            Err(e) => { self.event("polar_point", json!({ "solved": false, "error": e })); self.polar_picture_failed() }
        }
    }

    /// No picture, or a picture that could not be sent to the solver: in a point, a failed try; in the live loop, a skipped update.
    fn polar_picture_failed(&mut self) {
        let now = self.now();
        let Some(run) = self.polar.run.as_mut() else { return };
        run.sub = Sub::None;
        match run.phase {
            Phase::Solving { .. } => self.polar_feed(Event::SolveFailed, false),
            Phase::Adjusting => {
                if let Some(l) = run.live.as_mut() { l.skipped += 1; }
                run.sub = Sub::LiveWait(now + Duration::from_secs(1));
            }
            _ => {}
        }
    }

    /// `status.polar`: what the page needs, in keys and numbers (no raw text but the English text next to each key).
    pub(super) fn polar_status(&self) -> Option<Value> {
        let run = self.polar.run.as_ref()?;
        let (n, try_n) = match run.phase { Phase::Solving { n, try_n } => (Some(n), Some(try_n)), Phase::Turning { n } | Phase::WaitingForHand { n } | Phase::Stopped { n } | Phase::Failed { n, .. } => (Some(n), None), _ => (None, None) };
        let points: Vec<Value> = run.points.iter().enumerate().map(|(i, p)| json!({ "n": i + 1, "solved": true, "stars": p.stars, "solve_s": p.solve_s, "exposure_s": p.exposure_s, "mid_unix": p.fix.at_unix, "try": p.try_n, "rotation_deg": p.rotation_deg })).collect();
        let turn = self.polar.turn.as_ref().map(|t| json!({ "direction": dir_name(t.direction), "planned_deg": t.plan.planned_deg, "turned_deg": (t.progress() * 100.0).round() / 100.0, "speed_x": t.plan.speed_x, "limit_s": t.cap_s, "stopping": !t.running() }));
        let reason = match (&run.reason, run.phase) {
            (Some((k, p)), _) => Some(msg_json(k, &p.iter().map(|(a, b)| (*a, b.clone())).collect::<Vec<_>>())),
            (None, Phase::Stopped { n }) => Some(msg_json("polar.run.stopped", &[("n", n.to_string())])),
            (None, Phase::WaitingForHand { .. }) => Some(msg_json("polar.run.turn_by_hand", &[("direction", dir_name(run.dir).to_string()), ("degrees", format!("{:.0}", run.req.step_deg))])),
            _ => None,
        };
        let measurement = run.measurement.as_ref().map(|m| json!({ "error": m.error, "fit_rms_arcmin": m.fit_rms_arcmin, "circle_radius_deg": m.circle_radius_deg, "turn_deg": m.spread_deg, "points": m.points }));
        let live = run.live.as_ref().map(|l| {
            let e = &l.error;
            json!({ "error": e, "bullseye": l.bullseye, "words": { "alt": if e.move_alt_arcmin >= 0.0 { "raise" } else { "lower" }, "az": if e.move_az_arcmin >= 0.0 { "east" } else { "west" } },
                "at_unix": l.at_unix, "frame_mid_unix": l.frame_mid_unix, "turned_alt_arcmin": l.turned_alt_arcmin, "turned_az_arcmin": l.turned_az_arcmin,
                "pending_jump": l.pending_jump.is_some(), "skipped": l.skipped, "updates": run.updates.key() })
        });
        Some(json!({
            "state": tag(&run.phase), "mode": run.mode, "n": n, "point": n, "try": try_n, "points_total": pr::POINTS,
            "settings": { "direction": dir_name(run.dir), "step_deg": run.req.step_deg, "counterweight_down": run.req.counterweight_down },
            "points": points, "turn": turn, "turned_deg": (run.net_deg * 100.0).round() / 100.0, "measurement": measurement, "live": live, "overlay": run.overlay,
            "previous_total_arcmin": self.polar.previous_total, "started_unix": run.started_unix, "reason": reason,
        }))
    }

    /// Puts the run's state in the status and publishes it when it changed (at most ten times a second unless `now`).
    fn polar_publish(&mut self, now_: bool) {
        let t = self.now();
        if !now_ && self.polar.run.as_ref().and_then(|r| r.last_pub).is_some_and(|l| t.duration_since(l) < Duration::from_millis(100)) { return; }
        let v = self.polar_status();
        if let Some(r) = self.polar.run.as_mut() { r.last_pub = Some(t); }
        if v != self.out.status.polar {
            self.out.status.polar = v;
            self.publish();
        }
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
