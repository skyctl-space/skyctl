use super::*;

/// A search round the point a flip sent the mount to: a look at each offset of `steps` in turn, nearest first, for the tracker to find the target.
/// What `pointing_ready` found: the object is on the optical axis (well enough), or off it and the offset has to be corrected for where it is.
pub(super) enum Readiness {
    Centred,
    OffCentre { d_frame: Vec2, off_px: f64 },
}

/// What `learn_pointing` did: the offset now in use for the side, and (an object off the axis) how far off in pixels and the correction (east, north) in degrees.
pub(super) struct Learned {
    pub(super) used: crate::pointing::Used,
    pub(super) off_centre: Option<(f64, (f64, f64))>,
}

/// After a Go to (or a flip that did not centre the object) the screen asks the owner to centre it this long after the mount stops, if nothing was
/// learned by itself in the meantime. The question then stays until it is answered (a tap, or an offset learned by itself): it does not time out (#1277).
pub(super) const POINTING_PROMPT_AFTER_S: u64 = 15;

/// After a Go to the offset is learned by itself once the object has been in view, tracked by the model and not moving for this long (a single
/// measurement never counts, AGENTS.md). Longer than the 5 s of the centred path because this one also takes an object framed off the middle.
pub(super) const GOTO_LEARN_STEADY_S: u64 = 10;

impl Engine {
    pub(super) fn load_pointing(&mut self) {
        let key = self.mount_rate_key();
        self.pointing.store = key
            .and_then(|k| crate::config::read(self.storage.config_file()).get("pointing_offsets")?.get(&k).cloned())
            .and_then(|v| serde_json::from_value(v).ok())
            .unwrap_or_default();
        self.pointing.centred_since = None;
        self.pointing.used = None;
        self.pointing.prompt_after = None;
    }

    /// Forgets every learned pointing offset (east, west and the jump between them) because the mount's own model changed under them
    /// (a sync, a plate-solve sync, a reconnection after the link was lost). Says so in the journal when there was something to forget.
    pub(super) fn forget_pointing_offsets(&mut self, why: &str) {
        self.pointing.prompt_after = None;
        if !self.pointing.store.is_empty() {
            self.pointing.store.clear();
            self.save_pointing();
            self.event("pointing_offset_cleared", json!({ "why": why }));
        }
        self.pointing.used = None;
    }

    pub(super) fn save_pointing(&self) {
        let Some(key) = self.mount_rate_key() else { return };
        let mut all = crate::config::read(self.storage.config_file()).get("pointing_offsets").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if self.pointing.store.is_empty() {
            all.remove(&key);
        } else {
            all.insert(key, serde_json::to_value(self.pointing.store).unwrap_or_default());
        }
        let _ = crate::config::set(self.storage.config_file(), "pointing_offsets", Value::Object(all));
    }

    /// The pier side the mount is on for an offset: the side it took when it was last sent somewhere (the hour angle's sign then), or, when that
    /// is not known (after a restart), the sign of its hour angle now, away from the meridian. A mount left unflipped past the meridian is still on
    /// its first side, which is why the current hour angle is not used first.
    pub(super) fn pointing_side(&self) -> Option<crate::calstore::Side> {
        use crate::calstore::Side;
        if self.alt_az() { return None; }
        crate::calstore::pointing_side_of(self.mnt.sync_ha_ref, self.mount_meridian().map(|v| v.0))
    }

    /// Adds the learned offset for the side the mount takes for a target at `pos` (RA hours, Dec degrees).
    pub(super) fn with_pointing_offset(&mut self, pos: (f64, f64), now_unix: f64) -> ((f64, f64), Option<crate::pointing::Used>) {
        use crate::calstore::Side;
        let Some(site) = self.site_time.site else { return (pos, None) };
        if self.alt_az() { self.pointing.used = None; return (pos, None); } // the learned offsets are kept per side of the pier
        let ha = hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(now_unix, site.longitude), pos.0);
        let Some(side) = Side::from_hour_angle_checked(ha) else { return (pos, None) };
        match self.pointing.store.offset_for(side, chrono::Utc::now().timestamp()) { // the age of what was learned is the real clock's
            Some(u) => {
                self.pointing.used = Some(u);
                (crate::pointing::apply(pos, u.dra_deg, u.ddec_deg), Some(u))
            }
            None => {
                self.pointing.used = None;
                (pos, None)
            }
        }
    }

    /// After a Go to or a flip: in a few seconds, if the object has not been learned from yet, the screen asks the owner to centre it and say so.
    pub(super) fn arm_pointing_prompt(&mut self) {
        if self.target_body().is_some() && !self.alt_az() {
            self.pointing.prompt_after = Some(self.now() + Duration::from_secs(POINTING_PROMPT_AFTER_S));
        }
    }

    pub(super) fn pointing_prompt(&self) -> Option<String> {
        let t = self.pointing.prompt_after?;
        let now = self.now();
        if now < t || self.goto.state.is_some() || self.flip.state.is_some() {
            return None;
        }
        Some(match self.target_body()? { None => "sun".to_string(), Some(b) => b.id().to_string() })
    }

    pub(super) fn pointing_status(&self) -> Option<crate::status::PointingOffsetStatus> {
        let side = self.pointing_side()?;
        let now = chrono::Utc::now().timestamp();
        let u = self.pointing.store.offset_for(side, now)?;
        let at = match side { crate::calstore::Side::East => self.pointing.store.east, crate::calstore::Side::West => self.pointing.store.west }.map_or(now, |o| o.at);
        Some(crate::status::PointingOffsetStatus { side: side.word().to_string(), dra_deg: u.dra_deg, ddec_deg: u.ddec_deg, age_s: (now - at).max(0), derived: u.derived, old: u.old })
    }

    /// Whether the offset can be learned from the object now, and why not when it cannot. `force`: the owner pressed the button. `Centred`: the
    /// object is on the optical axis well enough (5 percent of the sensor's short side by itself, 8 percent for the button). `OffCentre` (the button only):
    /// it is further out and `learn_pointing` has to correct for where it is; `d_frame` is its position minus the optical axis in picture pixels.
    pub(super) fn pointing_ready(&self, force: bool, now: Instant) -> Result<Readiness, String> {
        if self.site_time.site.is_none() { return Err(crate::msg::keyed("error.set_your_site_first_more_site", &[])); }
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        if self.alt_az() { return Err(crate::msg::keyed("error.pointing.alt_az", &[])); }
        self.require_position_trusted()?; // an offset learned from a model that is wrong would be kept (issue #600)
        let moving = self.mnt.state.slewing == Some(true) || self.goto.state.is_some() || self.flip.state.is_some() || self.guide.pulse.running()
            || self.guide.pulse.settling(now) || now < self.pad.manual_slew_until || matches!(self.guide.state, GuideState::Calibrating(_));
        if moving { return Err(crate::msg::keyed("error.the_mount_is_moving_learn_it", &[])); }
        if self.out.status.mount.as_ref().is_some_and(|ms| ms.at_home == Some(true) || matches!(ms.park, Some(ParkState::Parked) | Some(ParkState::Parking))) {
            return Err(crate::msg::keyed("error.the_mount_is_at_home_or", &[]));
        }
        if !force && !self.mnt.tracking { return Err(crate::msg::keyed("error.the_mount_is_not_tracking", &[])); }
        if self.target_body().is_none() { return Err(crate::msg::keyed("error.choose_the_sun_moon_or_planet", &[])); }
        let loc = self.out.status.sun.as_ref().filter(|_| !self.sun.held).ok_or("the object is not found in the picture")?;
        if !force && self.out.status.tracking.as_ref().map_or(true, |t| t.lost) { return Err(crate::msg::keyed("error.the_target_is_lost", &[])); }
        let g = self.region_geometry().ok_or("no camera open")?;
        let (sw, sh) = (g.sensor_w, g.sensor_h);
        let p = g.to_sensor(loc.pos);
        let off_px = ((p.x - sw / 2.0).powi(2) + (p.y - sh / 2.0).powi(2)).sqrt();
        let limit = if force { 0.08 } else { 0.05 };
        let off_centre = off_px > limit * sw.min(sh);
        if off_centre && !force {
            return Err(crate::msg::keyed("error.the_object_is_px_from_the", &[("off_px", format!("{:.0}", off_px))]));
        }
        // a mount that is read every 5 s (a Sky-Watcher) or every 10 s at rest (an iOptron) has a position as old as that: the limit follows the
        // interval the engine reads at (twice it, never under 3 s), and the reading must not be one taken while the mount still moved
        match self.mnt.pointing {
            Some((_, at)) if at.elapsed() <= pointing_max_age(self.pointing_every_ms()) => {}
            _ => return Err(crate::msg::keyed("error.the_mount_s_position_has_not", &[])),
        }
        if self.mnt.pointing_read_moving { return Err(crate::msg::keyed("error.the_mount_s_position_was_read", &[])); }
        // the picture's pixels (the sensor's, divided by the region's scale), not the sensor's: that is what the calibration and the scale are in
        let d_frame = Vec2::new((p.x - sw / 2.0) / g.scale, (p.y - sh / 2.0) / g.scale);
        Ok(if off_centre { Readiness::OffCentre { d_frame, off_px } } else { Readiness::Centred })
    }

    /// Takes the object: `mount position - the object's true position`, for the side the mount is on. An object off the optical axis (the button only)
    /// is corrected for where it is in the picture.
    pub(super) fn learn_pointing(&mut self, force: bool, now: Instant) -> Result<Learned, String> {
        let ready = self.pointing_ready(force, now)?;
        let target = self.target_body().ok_or("no target")?;
        let unix = skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        // what is stored is stamped with the real clock (its age is judged with it); only the sky is computed at the sky's clock
        let stamp = chrono::Utc::now().timestamp();
        let truth = self.target_equatorial(Some(target), unix).ok_or("the target's position is not known")?;
        let ((ra, dec), _) = self.mnt.pointing.ok_or("the mount's position is not known")?;
        let side = self.pointing_side().ok_or("which side of the pier the mount is on is not known yet (not within 3 minutes of the meridian, and send it somewhere first)")?;
        let (mut dra, mut ddec) = crate::pointing::measure((ra, dec), truth);
        let mut off_centre = None;
        if let Readiness::OffCentre { d_frame, off_px } = ready {
            let (e, n) = self.off_centre_correction(d_frame, off_px, side, "centre the object (within 8 percent of the sensor from its middle) and press it again")?;
            let (cra, cdec) = crate::pointing::corrected_offset((dra, ddec), (e, n));
            // the safety net against a wrong sign: a value learned with the object centred, on this side, in the last 12 hours must agree
            if let Some(r) = self.pointing.store.centred_reference(side, stamp) {
                if !crate::pointing::agree((cra, cdec), r, crate::pointing::REFERENCE_AGREE_DEG) {
                    return Err(format!("the object is {off_px:.0} px from the middle of the sensor; corrected for that the offset is {cra:+.2} and {cdec:+.2} degrees, but with the object centred it was {:+.2} and {:+.2} (more than {} degrees apart): not saved, the picture's orientation may not be what the guiding calibration says; centre the object and press it again", r.0, r.1, crate::pointing::REFERENCE_AGREE_DEG));
                }
            }
            off_centre = Some((off_px, (e, n)));
            dra = cra;
            ddec = cdec;
        }
        // a planet's centroid is rougher than the Sun's or the Moon's limb
        let weight = match target { Some(b) if b != skyctl_tracking::bodies::Body::Moon => 0.4, _ => 1.0 };
        if !self.pointing.store.learn_as(side, dra, ddec, weight, stamp, off_centre.is_none()) {
            return Err(format!("an offset of {dra:+.2} and {ddec:+.2} degrees is too large to be the mount's: the wrong thing is centred"));
        }
        self.save_pointing();
        self.pointing.last_learn = Some(now);
        self.pointing.prompt_after = None;
        self.pointing.settled = None;
        let used = self.pointing.store.offset_for(side, stamp).ok_or("not stored")?;
        let (off_px, corrected) = off_centre.map(|(p, (e, n))| (Some(p), Some((e * e + n * n).sqrt()))).unwrap_or((None, None));
        self.event("pointing_offset_learned", json!({ "side": side.word(), "mount_minus_truth_dra_deg": dra, "mount_minus_truth_ddec_deg": ddec, "weight": weight, "smoothed": used, "n": match side { crate::calstore::Side::East => self.pointing.store.east, crate::calstore::Side::West => self.pointing.store.west }.map(|o| o.n),
            "off_centre_px": off_px, "corrected_deg": corrected, "correction_east_north_deg": off_centre.map(|(_, (e, n))| [e, n]) }));
        Ok(Learned { used, off_centre })
    }

    /// The offset of the side a flip turned the mount to, learned in the 10 minutes after it (`flip_learn`): by the ordinary path when the object was
    /// centred, or here when it is in view, steady for 5 s and framed off the middle (a Sun larger than the frame is framed on its limb, so it never counts
    /// as centred) and the owner or the search brought it there. The guards of `learn_pointing` stay, and so do these: the model must hold it (not lost, not
    /// held, not dark) and the mount must be tracking, so a cloud or a partial the model rejects teaches nothing.
    pub(super) fn maybe_learn_after_flip(&mut self) {
        let Some((until, side, since_unix)) = self.flip.learn else { return };
        let now = self.now();
        if now > until { self.flip.learn = None; return; }
        if self.flip.state.is_some() { return; }
        let stored = match side { crate::calstore::Side::East => self.pointing.store.east, crate::calstore::Side::West => self.pointing.store.west };
        let mut learned = stored.is_some_and(|o| o.at >= since_unix);
        if !learned {
            let steady = self.target_in_view() && self.mnt.tracking && self.pointing_side() == Some(side) && self.pointing_ready(true, now).is_ok();
            if !steady { self.flip.learn_since = None; return; }
            let t = *self.flip.learn_since.get_or_insert(now);
            if now.saturating_duration_since(t) < Duration::from_secs(5) { return; }
            learned = self.learn_pointing(true, now).is_ok();
            self.flip.learn_since = None;
        }
        if learned {
            self.flip.learn = None;
            let sentence = crate::msg::render("flip.learned_offset", &[]);
            if let Some(sm) = self.flip.summary.as_mut() { sm.push_str("; "); sm.push_str(&sentence); }
            if let Some(l) = self.flip.last_flip.as_mut() { l["learned_offset"] = json!(true); }
            self.notice_key("info", "notice.flip_offset_learned", &[]);
        }
    }

    /// Learns by itself when the object has been centred for a while (the owner centred it, or the Go to did); quiet when it is not.
    pub(super) fn maybe_learn_pointing(&mut self) {
        let now = self.now();
        if !matches!(self.pointing_ready(false, now), Ok(Readiness::Centred)) {
            self.pointing.centred_since = None;
            return;
        }
        let since = *self.pointing.centred_since.get_or_insert(now);
        if now.saturating_duration_since(since) >= Duration::from_secs(5) && self.pointing.last_learn.map_or(true, |t| now.saturating_duration_since(t) >= Duration::from_secs(30)) {
            let asked = self.pointing.prompt_after.is_some(); // answering the open question is said; the quiet re-learning of the day is not
            if self.learn_pointing(false, now).is_ok() && asked { self.notice_key("ok", "notice.pointing_offset_learned", &[]); }
            self.pointing.last_learn = Some(now);
        }
    }
}

impl Engine {
    /// The offset learned by itself after a Go to (or a flip that did not centre the object): the owner no longer has to notice the prompt (#1277).
    /// Once the question is open (`prompt_after`), the object must be in view and held by the model (not lost, not held, not dark), the mount tracking and
    /// still, and the object still (within 3 percent of the sensor's short side of where it was) for `GOTO_LEARN_STEADY_S`. It then takes the way of the
    /// button (`learn_pointing(true)`: an object up to 8 percent off the middle counts as centred, one further out is corrected for where it is, which needs
    /// the guiding calibration; the reference net of a value learned centred applies), so a Sun centred by the pad only to within 8 percent (the centred path wants 5, which a hand on the pad rarely gives), or left a little off, still
    /// teaches the mount. An object further out, or a missing calibration, leaves the question open. A mount at home or parked closes it.
    pub(super) fn maybe_learn_after_goto(&mut self) {
        if self.pointing.prompt_after.is_none() { self.pointing.settled = None; return; }
        if self.out.status.mount.as_ref().is_some_and(|ms| ms.at_home == Some(true) || matches!(ms.park, Some(ParkState::Parked) | Some(ParkState::Parking))) {
            self.pointing.prompt_after = None;
            self.pointing.settled = None;
            return;
        }
        let now = self.now();
        let Some(armed) = self.pointing.prompt_after else { return };
        if now < armed || self.goto.state.is_some() || self.flip.state.is_some() { self.pointing.settled = None; return; }
        let pos = self.out.status.sun.map(|p| p.pos);
        let Some(g) = self.region_geometry() else { self.pointing.settled = None; return };
        let still_px = 0.03 * g.sensor_w.min(g.sensor_h) / g.scale;
        let steady = self.target_in_view() && self.mnt.tracking && self.pointing_ready(true, now).is_ok();
        let (true, Some(pos)) = (steady, pos) else { self.pointing.settled = None; return };
        let (since, anchor) = *self.pointing.settled.get_or_insert((now, pos));
        if (pos.x - anchor.x).hypot(pos.y - anchor.y) > still_px { self.pointing.settled = Some((now, pos)); return; }
        if now.saturating_duration_since(since) < Duration::from_secs(GOTO_LEARN_STEADY_S) { return; }
        self.pointing.settled = None;
        if self.learn_pointing(true, now).is_ok() { self.notice_key("ok", "notice.pointing_offset_learned", &[]); }
    }
}
