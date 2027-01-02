//! The search for a target by hand at a long focal length (issue #1333, `handsearch.rs` for the maths): the person presses Search when the target is not
//! in the picture; the mount takes small steps in a square spiral around where it points, a frame at each place, and it stops at the first frame with
//! a target in it.
//!
//! It moves the mount, so it is a Go to like any other: every step goes through `goto_point` (ADR 0070: the Sun guard covers it, the horizon, the limits
//! of the optical setup, the clock, the mount's state; a recording refuses it), with no learned pointing offset added (the steps are relative to where
//! the mount says it is, in its own coordinates). A step the rules refuse is skipped; four in a row end the search. STOP ends it (`cmd_mount_stop`), so
//! does anything that starts a recording, a closed camera or ten minutes. While it runs nothing else may move the mount, take a picture or solve
//! (`hand_search_busy`). It never starts by itself and never runs during a recording.

use super::*;
use super::goto_point::{GotoReq, GotoWhat};
use crate::handsearch;
use crate::status::HandSearchStatus;

/// The whole search takes no longer than this.
const TOTAL_LIMIT: Duration = Duration::from_secs(600);
/// After a step arrives, the mount and the picture settle this long before the frame that counts.
const SETTLE: Duration = Duration::from_secs(2);
/// A picture that has not come this long after it was asked for (plus the exposure) ends the search.
const PICTURE_SLACK: Duration = Duration::from_secs(20);
/// This many steps in a row refused by the Go to rules end the search.
const REFUSED_IN_A_ROW: u32 = 4;

enum Sub {
    /// The mount is on its way to the look.
    Moving,
    /// It has arrived; the picture that counts is taken at `until`.
    Settle { until: Instant },
    /// The picture of the look is asked for at `asked` (a frame made after it is the one).
    Picture { asked: Instant, deadline: Instant },
}

pub(super) struct HandSearch {
    started: Instant,
    steps: Vec<(f64, f64)>,
    /// The look being made (an index of `steps`).
    i: usize,
    /// Where the mount pointed when it started, J2000 (RA hours, Dec degrees).
    centre: (f64, f64),
    sub: Sub,
    refused: u32,
    looks_done: u32,
    radius_deg: f64,
    /// The person said the computer's clock may be unsynchronised (as for any Go to).
    allow_unsynced_clock: bool,
}

impl Engine {
    /// While a search runs, nothing else may take the mount: everything that moves it, points it, connects or disconnects it is refused with a reason, and
    /// so is the start of a recording, a picture or a solve. What stops things goes through.
    pub(super) fn hand_search_busy(&self, cmd: &Command) -> Option<String> {
        self.hand_search.as_ref()?;
        use Command::*;
        let allowed = matches!(cmd, MountStop | CaptureStop | CloseCamera | StopGuiding | StopTracking | StarGuideStop | SetAutoFlip { .. } | HandSearchStop | HandSearchStart { .. });
        let capture_start = matches!(cmd, CaptureSingle { .. } | CaptureLanes { .. } | CaptureBursts { .. } | CaptureFlats { .. } | CaptureDarks { .. } | CaptureDarkSeries { .. } | CaptureFlatDarks { .. } | CaptureProminence { .. });
        let takes_picture = matches!(cmd, Expose | PlateSolve { .. } | SetManualExposure { .. } | OpenCamera { .. });
        if (Self::touches_mount(cmd) && !allowed) || capture_start || takes_picture { Some(crate::msg::keyed("handsearch.busy", &[])) } else { None }
    }

    pub(super) fn cmd_hand_search_start(&mut self, max_looks: Option<usize>, radius_deg: Option<f64>, allow_unsynced_clock: bool) -> Reply {
        if self.hand_search.is_some() { return Err(crate::msg::keyed("handsearch.already", &[])); }
        if !self.cam.camera.is_open() { return Err(crate::msg::keyed("error.no_camera_open", &[])); }
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        // the Go to rules judge each step; these are the states in which a search cannot even begin
        self.require_idle()?;
        self.require_not_parked()?;
        if self.goto.state.is_some() || self.flip.state.is_some() || self.mnt.state.slewing == Some(true) || self.now() < self.pad.manual_slew_until || self.solve.job.is_some() || self.polar_active() {
            return Err(crate::msg::keyed("handsearch.mount_busy", &[]));
        }
        let scale = self.out.status.optics.scale_arcsec_per_px.filter(|s| *s > 0.0).ok_or_else(|| crate::msg::keyed("handsearch.no_scale", &[]))?;
        let (w, h) = match self.cam.last_frame.as_ref() {
            Some(f) => (f.width as f64, f.height as f64),
            None => self.out.status.camera.as_ref().map(|c| (c.width as f64, c.height as f64)).ok_or_else(|| crate::msg::keyed("error.no_camera_open", &[]))?,
        };
        let field = (scale * w / 3600.0, scale * h / 3600.0);
        let max_looks = max_looks.unwrap_or(handsearch::DEFAULT_LOOKS);
        if !(1..=handsearch::MAX_LOOKS).contains(&max_looks) { return Err(crate::msg::keyed("handsearch.bad_looks", &[("max", handsearch::MAX_LOOKS.to_string())])); }
        let radius = radius_deg.unwrap_or(handsearch::MAX_RADIUS_DEG);
        if !radius.is_finite() || radius <= 0.0 || radius > handsearch::MAX_RADIUS_DEG { return Err(crate::msg::keyed("handsearch.bad_radius", &[("max", format!("{}", handsearch::MAX_RADIUS_DEG))])); }
        let steps = handsearch::plan(field, max_looks, radius);
        if steps.len() < 2 { return Err(crate::msg::keyed("handsearch.bad_radius", &[("max", format!("{}", handsearch::MAX_RADIUS_DEG))])); }
        let here = self.mnt.mount.equatorial_ok().ok_or_else(|| crate::msg::keyed("handsearch.no_position", &[]))?;
        let centre = crate::platesolve::date_to_j2000(here.0, here.1, unix_now() as f64);
        self.event("hand_search", json!({ "started": true, "looks": steps.len(), "radius_deg": radius, "field_deg": [field.0, field.1] }));
        self.hand_search = Some(HandSearch { started: self.now(), steps, i: 0, centre, sub: Sub::Settle { until: self.now() + SETTLE }, refused: 0, looks_done: 0, radius_deg: radius, allow_unsynced_clock });
        // the first look is where the mount is: nothing moves until that picture shows nothing
        self.hand_status("searching", 1, None);
        self.publish();
        Ok(json!({ "looks": self.hand_search.as_ref().map_or(0, |s| s.steps.len()), "field_deg": [field.0, field.1] }))
    }

    /// Ends the search: the mount stops where it is (and stays tracking). Not an error when none runs.
    pub(super) fn cmd_hand_search_stop(&mut self) -> Reply {
        let was = self.hand_search.is_some();
        self.cancel_hand_search("stopped");
        if was { let _ = self.cmd_mount_stop(); }
        Ok(json!({ "stopped": was }))
    }

    pub(super) fn cancel_hand_search(&mut self, why: &str) {
        let Some(hs) = self.hand_search.take() else { return };
        self.event("hand_search", json!({ "ended": why, "looks_done": hs.looks_done }));
        self.hand_status(if why == "stopped" { "stopped" } else { "failed" }, hs.i as u32 + 1, Some((hs.steps.len() as u32, (0.0, 0.0))));
        if why != "stopped" { self.notice_key("warning", "handsearch.failed", &[("why", why.to_string())]); }
        self.publish();
    }

    fn hand_status(&mut self, state: &'static str, look: u32, extra: Option<(u32, (f64, f64))>) {
        let looks = extra.map(|e| e.0).or_else(|| self.hand_search.as_ref().map(|h| h.steps.len() as u32)).unwrap_or(0);
        let (e, n) = extra.map(|e| e.1).unwrap_or_else(|| self.hand_search.as_ref().map(|h| h.steps.get(h.i).copied().unwrap_or((0.0, 0.0))).map(|p| (p.0 * 60.0, p.1 * 60.0)).unwrap_or((0.0, 0.0)));
        self.out.status.hand_search = Some(HandSearchStatus { state, look, looks, east_arcmin: (e * 10.0).round() / 10.0, north_arcmin: (n * 10.0).round() / 10.0 });
    }

    /// Sends the mount to look number `i`, skipping the looks the Go to rules refuse. Returns whether it was sent (false: the search ended here).
    fn hand_search_move(&mut self) -> bool {
        loop {
            let Some(hs) = self.hand_search.as_ref() else { return false };
            if hs.i >= hs.steps.len() {
                self.hand_search_finish(false);
                return false;
            }
            let (e, n, idx) = (hs.steps[hs.i].0, hs.steps[hs.i].1, hs.i);
            let (centre, allow_clock) = (hs.centre, hs.allow_unsynced_clock);
            let dec = (centre.1 + n).clamp(-89.5, 89.5);
            let ra = (centre.0 + e / dec.to_radians().cos().max(0.05) / 15.0).rem_euclid(24.0);
            let req = GotoReq { what: GotoWhat::Point { ra_hours: ra, dec_deg: dec, name: Some("Search".into()), user: false }, check_only: false, allow_unsynced_clock: allow_clock, allow_below_horizon: false, allow_near_sun: false, ticket: None, cards: vec![] };
            match self.goto_point_with(&req, Some("Search".into()), false, false) {
                Ok(_) => {
                    let look = idx as u32 + 1;
                    if let Some(hs) = self.hand_search.as_mut() { hs.refused = 0; hs.sub = Sub::Moving; }
                    self.hand_status("searching", look, None);
                    self.publish();
                    return true;
                }
                Err(why) => {
                    let Some(hs) = self.hand_search.as_mut() else { return false };
                    hs.refused += 1;
                    let refused = hs.refused;
                    self.event("hand_search", json!({ "look_refused": idx + 1, "why": why }));
                    if refused >= REFUSED_IN_A_ROW {
                        self.cancel_hand_search(&why);
                        return false;
                    }
                    if let Some(hs) = self.hand_search.as_mut() { hs.i += 1; }
                }
            }
        }
    }

    fn hand_search_finish(&mut self, found: bool) {
        let Some(hs) = self.hand_search.take() else { return };
        let (e, n) = hs.steps.get(hs.i).copied().unwrap_or((0.0, 0.0));
        let (e, n) = (((e * 600.0).round() / 10.0), ((n * 600.0).round() / 10.0));
        let looks = hs.looks_done;
        self.event("hand_search", json!({ "found": found, "looks_done": looks, "east_arcmin": e, "north_arcmin": n, "seconds": hs.started.elapsed().as_secs() }));
        if found {
            self.hand_status_final("found", hs.i as u32 + 1, hs.steps.len() as u32, (e, n));
            self.notice_key("info", "handsearch.found", &[("looks", looks.to_string()), ("east", format!("{e:.1}")), ("north", format!("{n:.1}"))]);
        } else {
            self.hand_status_final("not_found", looks, hs.steps.len() as u32, (0.0, 0.0));
            self.notice_key("warning", "handsearch.not_found", &[("looks", looks.to_string()), ("radius", format!("{:.1}", hs.radius_deg))]);
        }
        self.publish();
    }

    fn hand_status_final(&mut self, state: &'static str, look: u32, looks: u32, off: (f64, f64)) { self.hand_status(state, look, Some((looks, off))); }

    /// One turn of the search: the mount arrived, settled, a picture, the next look.
    pub(super) fn step_hand_search(&mut self) {
        let Some(hs) = self.hand_search.as_ref() else { return };
        let now = self.now();
        if !matches!(self.capture.job, Job::Idle) { return self.cancel_hand_search("a recording started"); }
        if !self.cam.camera.is_open() { return self.cancel_hand_search("the camera closed"); }
        if !self.mnt.mount.connected() { return self.cancel_hand_search("the mount is not connected"); }
        if hs.started.elapsed() >= TOTAL_LIMIT { return self.cancel_hand_search("it took too long"); }
        enum Do { Nothing, Expose, Detect, Next, Fail }
        let todo = match &hs.sub {
            Sub::Moving => if self.goto.state.is_none() && self.mnt.state.slewing != Some(true) { Do::Next } else { Do::Nothing },
            Sub::Settle { until } if now >= *until => Do::Expose,
            Sub::Settle { .. } => Do::Nothing,
            Sub::Picture { asked, deadline } => {
                let fresh = self.cam.last_frame.as_ref().is_some_and(|f| f.t_mono >= *asked);
                if now >= *deadline { Do::Fail } else if fresh { Do::Detect } else { Do::Nothing }
            }
        };
        match todo {
            Do::Nothing => {}
            // arrived: settle, then the picture
            Do::Next => if let Some(hs) = self.hand_search.as_mut() { hs.sub = Sub::Settle { until: now + SETTLE }; },
            Do::Expose => {
                let exposure_s = (self.exposure() / 1e6).max(0.001);
                if self.cam.manual_exposure {
                    if let Err(e) = self.cmd_expose() { return self.cancel_hand_search(&e); }
                }
                if let Some(hs) = self.hand_search.as_mut() { hs.sub = Sub::Picture { asked: now, deadline: now + Duration::from_secs_f64(exposure_s) + PICTURE_SLACK }; }
            }
            Do::Fail => self.cancel_hand_search("no picture came"),
            Do::Detect => {
                let Some(frame) = self.cam.last_frame.clone() else { return };
                // the full-resolution frame, on this thread: a few tens of milliseconds for a big sensor
                let found = handsearch::detect(&frame);
                if let Some(hs) = self.hand_search.as_mut() { hs.looks_done += 1; }
                if let Some(d) = found {
                    self.event("hand_search", json!({ "sighted": { "x": d.x.round(), "y": d.y.round(), "area": d.area, "peak_sigma": (d.peak_sigma * 10.0).round() / 10.0 } }));
                    self.hand_search_finish(true);
                } else {
                    if let Some(hs) = self.hand_search.as_mut() { hs.i += 1; }
                    self.hand_search_move();
                }
            }
        }
    }
}
