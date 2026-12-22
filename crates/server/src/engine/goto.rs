use super::*;

pub(super) struct GotoState {
    pub(super) started: Instant,
    /// The mount has been seen slewing.
    pub(super) moved: bool,
    pub(super) last_check: Instant,
    /// What it is going to, and the tracking rate to start on arrival (solar, lunar or sidereal).
    pub(super) target: &'static str,
    pub(super) rate: TrackingRate,
    /// The Moon or planet it goes to (None for the Sun, which does not move enough to matter), and how many times it has been sent again.
    pub(super) body: Option<skyctl_tracking::bodies::Body>,
    pub(super) attempt: u8,
    /// Where the mount pointed when it was sent, and where it was sent (the target's place then): for the card on the picture.
    pub(super) from: Option<(f64, f64)>,
    pub(super) to: (f64, f64),
    /// A Go to a coordinate: its cleaned name, for `status.goto.name`.
    pub(super) name: Option<String>,
}

/// After a Go to to the Moon or a planet: how far (arcseconds) the mount's own reading may be from where the target is now before it is sent again,
/// the most it is sent again, and the largest difference that is believed (more means the reading is not comparable, and nothing is sent).
pub(super) const GOTO_RESIDUAL_ARCSEC: f64 = 15.0;

pub(super) const GOTO_MAX_RESENDS: u8 = 2;

pub(super) const GOTO_RESIDUAL_LIMIT_ARCSEC: f64 = 7200.0;

impl Engine {
    /// A Go to to something that is not the body the tracker follows ends that tracking (and guiding) now, with a notice: the picture will not
    /// hold it, and a tracker left "lost" kept the Still button away. `body`: the id of a Sun, Moon or planet target; `None`: a point, with its name.
    /// The mount's own tracking is not touched. Going to the same body keeps the tracker. A meridian flip does not come through here.
    pub(super) fn stop_tracker_for_goto(&mut self, body: Option<&str>, point_name: Option<&str>) {
        if self.sun.tracker.is_none() { return; }
        let followed: Option<String> = match self.profile {
            Profile::SunWhite | Profile::SunHa => Some("sun".into()),
            Profile::Moon => Some("moon".into()),
            Profile::Planet => self.goto.planet_target.map(|b| b.id().to_string()),
            Profile::DeepSky | Profile::Other => None,
        };
        if body.is_some() && body == followed.as_deref() { return; }
        self.cmd_stop_tracking().ok();
        let tracked = crate::msg::term_word(followed.as_deref().unwrap_or("target"));
        let target = body.map(crate::msg::term_word).unwrap_or_else(|| point_name.unwrap_or("the target").to_string());
        self.notice_key("info", "notice.tracking_stopped_for_goto", &[("name", tracked), ("target", target)]);
    }

    /// Follows a GoTo: once the mount has slewed and stopped, switch solar tracking on (the point of "Go to Sun").
    pub(super) fn step_goto(&mut self) {
        let (started, moved, rate, target) = match self.goto.state.as_mut() {
            Some(g) if g.last_check.elapsed() >= Duration::from_secs(1) => {
                g.last_check = Instant::now();
                (g.started, g.moved, g.rate, g.target)
            }
            _ => return,
        };
        let Some(mut m) = self.mnt.mount.port() else {
            self.goto.state = None;
            return;
        };
        let Ok(st) = m.state() else { return };
        let moved = moved || st.slewing == Some(true);
        if let Some(g) = self.goto.state.as_mut() {
            g.moved = moved;
        }
        if started.elapsed() > Duration::from_secs(300) {
            let _ = self.send_our_stop(); // a mount that still slews is ours: stop it, and confirm the stop, before the Go to is forgotten
            self.goto.state = None;
            self.out.status.error = Some(crate::msg::keyed("error.the_goto_did_not_finish_within", &[]));
            return;
        }
        if st.slewing == Some(false) && (moved || started.elapsed() > Duration::from_secs(8)) {
            if self.goto_second_look() {
                self.publish(); // the card on the picture shows the second step
                return;
            }
            let Some(mut m) = self.mnt.mount.port() else { self.goto.state = None; return };
            self.goto.state = None;
            let r = m.set_tracking_rate(rate).and_then(|_| m.set_tracking(true));
            match r {
                Ok(()) => {
                    self.mnt.last_pointing_read = None; // where it arrived, at once: a picture taken now is named by it
                    self.mnt.tracking = true;
                    self.mnt.rate = rate;
                    self.mnt.rate_source = RateSource::Set;
                    self.mnt.rate_persisted = None; // the record gets the time of now, the same rate or not (#437)
                    log::info!("GoTo {target} finished; tracking is on");
                    self.arm_pointing_prompt();
                }
                Err(e) => self.out.status.error = Some(crate::msg::keyed("error.the_mount_arrived_but_tracking_could", &[("e", e.to_string())])),
            }
            self.publish();
        }
    }

    /// The mount has stopped after a Go to the Moon or a planet: read where it says it points, work out where the target is *now* (the Moon has moved
    /// on during the slew) and, if the two differ by more than `GOTO_RESIDUAL_ARCSEC`, send the Go to again (at most `GOTO_MAX_RESENDS` times).
    /// Every look is written to the event log, so the mount's own landing error can be read afterwards. Returns true if it was sent again.
    /// It corrects the target's motion and a mount that stopped short; it cannot correct the mount's pointing model, since the same coordinates
    /// give the same landing.
    pub(super) fn goto_second_look(&mut self) -> bool {
        let Some((body, attempt, target)) = self.goto.state.as_ref().and_then(|g| g.body.map(|b| (b, g.attempt, g.target))) else { return false };
        let Some(site) = self.site_time.site else { return false };
        let now = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let (ra, dec) = skyctl_tracking::bodies::equatorial(body, now, site.latitude, site.longitude);
        let Some(mut m) = self.mnt.mount.port() else { return false };
        let Some((mra, mdec)) = m.equatorial().ok().flatten() else { return false };
        let residual = skyctl_tracking::solar::angular_separation_deg(mra, mdec, ra, dec) * 3600.0;
        let resend = residual > GOTO_RESIDUAL_ARCSEC && residual < GOTO_RESIDUAL_LIMIT_ARCSEC && attempt < GOTO_MAX_RESENDS;
        if resend { self.mnt.intent.begin("goto_second_look", true); }
        let sent = resend && m.goto_equatorial(ra, dec).is_ok();
        if resend && !sent { self.mnt.intent.end(); }
        if sent {
            self.mnt.tracking = false;
            if let Some(g) = self.goto.state.as_mut() {
                g.attempt += 1;
                g.to = (ra, dec);
                g.moved = false;
                g.started = Instant::now();
                g.last_check = Instant::now();
            }
        }
        self.event("goto_residual", json!({ "target": target, "attempt": attempt, "residual_arcsec": (residual * 10.0).round() / 10.0, "sent_again": sent, "limit_arcsec": GOTO_RESIDUAL_ARCSEC }));
        sent
    }
}
