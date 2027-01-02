//! The guide camera reads a box around the star (stage 7 of the PHD2 parity plan, `skyctl_tracking::phd2::subframe`).
//!
//! The rule and the decision are pure and live in the tracking crate; this file applies them. With *Use subframes* on (`Settings::subframes`), the
//! guide camera reports a region of interest and the star guider is guiding, `guide_subframe_update` (once per guide frame, before the next
//! exposure is started, so no capture is in flight) asks the planner for the next frame and sets the camera's region through the camera port when it
//! differs from the one set. Everything else reads the whole frame: the selection of stars, the calibration, the guiding assistant, a star that was
//! not found, a lock that left the box, and one frame a minute for the guide picture. The region is put back as it was when guiding stops.
//!
//! The tracker stays in whole-frame coordinates. A frame of the box's size is measured with `StarTracker::measure_box` at its origin; a box frame
//! never reaches the guide picture, the selection, the calibration or the assistant.

use super::star_guide::StarPhase;
use super::*;
use skyctl_core::Roi;
use skyctl_tracking::phd2::subframe::{Decision, FullReason, Inputs, Planner};

/// The search region the box is sized for: the tracker's (PHD2's `m_searchRegion`).
fn search_region() -> i32 { skyctl_tracking::starguide::TrackParams::default().search_radius.ceil() as i32 }

#[derive(Default)]
pub(super) struct SubframeUnit {
    pub(super) planner: Planner,
    /// The box the camera is set to, in FRAME pixels (binned): x, y, width, height. `None`: the camera reads what it read before.
    pub(super) box_px: Option<(usize, usize, usize, usize)>,
    /// What the camera read before the first box, put back when the boxes end.
    original: Option<Roi>,
    /// The size of a whole frame, as the last one measured.
    pub(super) full_px: Option<(usize, usize)>,
    /// Where the star was in the last measured frame (frame pixels), `None` when it was not found.
    pub(super) star: Option<Vec2>,
    /// The camera refused a region: no more are tried until guiding starts again.
    failed: bool,
    /// Why the whole frame is read now (for the status and the events).
    pub(super) reason: Option<FullReason>,
}

/// What a frame that just arrived is, in the whole frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Geometry {
    Whole,
    /// A box whose top left pixel is here.
    Box(usize, usize),
}

impl Engine {
    /// Can the open guide camera read a region? (It reports one, and its sensor size.)
    pub(super) fn guide_camera_reads_regions(&self) -> bool {
        self.guide_cam.open.is_some() && self.guide_cam.port.roi().is_some() && self.guide_cam.port.sensor_size().is_some()
    }

    /// What the frame that came is: the box that was asked for, or a whole frame.
    pub(super) fn guide_frame_geometry(&mut self, f: &Frame) -> Geometry {
        let s = &mut self.guide_cam.sub;
        if let Some((x, y, w, h)) = s.box_px {
            if (f.width as usize, f.height as usize) == (w, h) && s.full_px != Some((w, h)) { return Geometry::Box(x, y); }
        }
        s.full_px = Some((f.width as usize, f.height as usize));
        let now = self.guide_cam.started.elapsed().as_secs_f64();
        self.guide_cam.sub.planner.note_full_frame(now);
        Geometry::Whole
    }

    /// After a frame, before the next exposure: the region for the next one. Any failure leaves whole frames.
    pub(super) fn guide_subframe_update(&mut self) {
        let wanted = self.guide_subframe_wanted();
        let want = if wanted { self.guide_subframe_decide() } else { Decision::Full(FullReason::Off) };
        self.guide_cam.sub.reason = match want { Decision::Full(r) if wanted && r != FullReason::Off => Some(r), _ => None };
        match want {
            Decision::Box(roi) => self.guide_subframe_set(roi),
            Decision::Full(_) => self.guide_subframe_release(),
        }
    }

    fn guide_subframe_wanted(&mut self) -> bool {
        if self.guide_cam.sub.failed || !self.guide_camera_reads_regions() { return false; }
        self.star.phase == StarPhase::Guiding && self.assist.run.is_none() && self.star_settings().subframes
    }

    fn guide_subframe_decide(&mut self) -> Decision {
        let (Some(sensor), Some(tr), Some(o)) = (self.guide_cam.port.sensor_size(), self.star.tracker.as_ref(), self.guide_cam.open.as_ref()) else { return Decision::Full(FullReason::Off) };
        let lim = self.guide_cam.port.roi_limits();
        let i = Inputs {
            wanted: true, guiding: true, star: self.guide_cam.sub.star, lock: tr.lock(), search: search_region(), bin: o.binning.max(1), sensor,
            now_s: self.guide_cam.started.elapsed().as_secs_f64(),
        };
        self.guide_cam.sub.planner.decide(&i, &lim)
    }

    fn guide_subframe_set(&mut self, roi: Roi) {
        let b = self.guide_cam.open.as_ref().map_or(1, |o| o.binning.max(1));
        let cur = self.guide_cam.sub.box_px;
        let want_px = ((roi.x / b) as usize, (roi.y / b) as usize, (roi.width / b) as usize, (roi.height / b) as usize);
        if cur == Some(want_px) { return; }
        if self.guide_cam.sub.original.is_none() { self.guide_cam.sub.original = self.guide_cam.port.roi(); }
        match self.guide_cam.port.set_roi(roi) {
            Ok(()) => {
                // what the driver took (it may have moved the corner to its steps)
                let took = self.guide_cam.port.roi().unwrap_or(roi);
                self.guide_cam.sub.box_px = Some(((took.x / b) as usize, (took.y / b) as usize, (took.width / b) as usize, (took.height / b) as usize));
                if cur.is_none() { self.event("guide_subframe_on", json!({ "width": took.width / b, "height": took.height / b })); }
            }
            Err(e) => {
                log::warn!("the guide camera refused a region of interest: {e}");
                self.event("guide_subframe_refused", json!({ "why": e.to_string() }));
                self.guide_cam.sub.failed = true;
                self.guide_subframe_release();
            }
        }
    }

    /// The whole frame again (the region the camera had before the first box).
    pub(super) fn guide_subframe_release(&mut self) {
        if self.guide_cam.sub.box_px.is_none() { return; }
        let full = self.guide_cam.sub.original.or_else(|| self.guide_cam.port.sensor_size().map(|(w, h)| Roi { x: 0, y: 0, width: w, height: h }));
        if let Some(r) = full { if let Err(e) = self.guide_cam.port.set_roi(r) { log::warn!("the guide camera would not read the whole frame again: {e}"); } }
        self.guide_cam.sub.box_px = None;
    }

    /// Guiding ended (or the camera closed): the camera reads what it read before, and nothing is remembered of this run.
    pub(super) fn guide_subframe_clear(&mut self) {
        let was = self.guide_cam.sub.box_px.is_some();
        if self.guide_cam.open.is_some() { self.guide_subframe_release(); }
        self.guide_cam.sub = SubframeUnit::default();
        if was { self.event("guide_subframe_off", json!({})); }
        if self.guide_cam.open.is_some() { self.refresh_guide_status(); }
    }

    /// For the status: the box and the age of the last whole frame, while boxes are read.
    /// While boxes are wanted and the whole frame is read: why (`start`, `lost`, `picture`, `lock_moved`).
    pub(super) fn guide_subframe_whole_because(&self) -> Option<&'static str> {
        Some(match self.guide_cam.sub.reason? { FullReason::Start => "start", FullReason::Lost => "lost", FullReason::Picture => "picture", FullReason::LockMoved => "lock_moved", FullReason::Off => return None })
    }

    pub(super) fn guide_subframe_status(&self) -> Option<crate::status::SubframeStatus> {
        let s = &self.guide_cam.sub;
        let (x, y, width, height) = s.box_px?;
        let (full_width, full_height) = s.full_px.unwrap_or((0, 0));
        Some(crate::status::SubframeStatus { x: x as u32, y: y as u32, width: width as u32, height: height as u32, full_width: full_width as u32, full_height: full_height as u32, full_age_s: s.planner.full_age_s(self.guide_cam.started.elapsed().as_secs_f64()).map(|a| (a * 10.0).round() / 10.0) })
    }
}
