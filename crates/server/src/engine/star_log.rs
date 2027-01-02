//! The star guider's guide log (ADR 0083, slice G8; docs/project/deep-sky/guiding-sources.md section 5.4): PHD2's text format, written by
//! `skyctl_tracking::guidelog::GuideLogWriter`, to `logs/<local day>/guide-<local time>.log` beside the events (the Pi's own disk, read over HTTP at
//! `/api/debug/internal/<day>/<file>`, listed by `GET /api/debug/logs`). The NAME is local time (ADR 0031), every time INSIDE is UTC.
//!
//! One file for a day's guiding in this process (a restart or a new day starts another); each calibration is a `Calibration Begins` section and each
//! stretch of guiding a `Guiding Begins` section. The text goes through the background log writer (`hk.alog`), so the engine thread never waits on the
//! disk. What it carries: the equipment's display names, the optics, the declination and the side of the pier; no site, no serial number, no address.

use super::star_guide::*;
use super::*;
use skyctl_tracking::guidelog::{CalOrigin, FrameRecord, GuideLogWriter, GuideSetup, GuidingStart, LogEvent, LogHeader};
use skyctl_tracking::starcal::{CalStepRecord, GuideSource, PierSide, StarCalResult};
use skyctl_tracking::starguide::{GuideStep, Measurement};

/// The most one guide log may grow to (bytes): past it nothing more is written (a night of 1 s frames is a few megabytes).
const LOG_CAP: u64 = 20 * 1024 * 1024;

pub(super) struct StarLog {
    writer: GuideLogWriter,
    path: std::path::PathBuf,
    day: String,
    in_guiding: bool,
}

fn utc_stamp() -> String { chrono::Utc::now().format("%Y-%m-%d %H:%M:%S").to_string() }

impl Engine {
    /// The log, started when it is first needed (a new one on a new day, when no stretch of guiding is open).
    fn star_log(&mut self) -> &mut StarLog {
        let (day, time) = crate::layout::local_stamp_now();
        if self.star_log.as_ref().is_none_or(|l| l.day != day && !l.in_guiding) {
            let camera = self.out.status.guide_camera.as_ref().map(|g| g.name.clone()).unwrap_or_default();
            let mount = self.mnt.mount.info().map(|i| crate::calstore::mount_model(&i)).unwrap_or_default();
            let header = LogHeader { app_version: env!("CARGO_PKG_VERSION").to_string(), enabled_at: utc_stamp(), profile: "SkyCtl".into(), camera, mount, source: GuideSource::GuideCamera };
            let path = self.storage.internal_log_dir().join(&day).join(format!("guide-{time}.log"));
            self.star_log = Some(StarLog { writer: GuideLogWriter::new(&header), path, day, in_guiding: false });
        }
        self.star_log.as_mut().expect("just made")
    }

    /// Hands what the writer holds to the log writer thread (one trailing newline less: the thread adds one).
    fn star_log_flush(&mut self) {
        let Some(l) = self.star_log.as_mut() else { return };
        let mut text = l.writer.take();
        if text.ends_with('\n') { text.pop(); }
        if !text.is_empty() { self.hk.alog.append(l.path.clone(), text, Some(LOG_CAP)); }
    }

    fn star_mount_name(&self) -> String { self.mnt.mount.info().map(|i| crate::calstore::mount_model(&i)).unwrap_or_default() }

    pub(super) fn star_log_calibration(&mut self, begins_at: &str, result: &StarCalResult, issue: Option<&str>) {
        let mount = self.star_mount_name();
        self.star_log().writer.calibration(begins_at, &mount, result, issue);
        self.star_log_flush();
    }

    pub(super) fn star_log_calibration_failed(&mut self, begins_at: &str, steps: &[CalStepRecord], reason: &str) {
        self.star_log().writer.calibration_failed(begins_at, steps, reason);
        self.star_log_flush();
    }

    pub(super) fn star_log_guiding_begins(&mut self) {
        let g = self.out.status.guide_camera.clone();
        let side = self.mount_meridian().map(|v| if v.0 > 0.0 { PierSide::West } else { PierSide::East });
        let dec = self.mnt.pointing.map(|((_, d), _)| d);
        let mount = self.star_mount_name();
        // the calibration in force, the algorithms and the limits: as the guider was built (`star_params` is what `new_star_guide` got)
        let origin = match self.star.cal_info {
            Some(i) if i.turned_over => CalOrigin::TurnedOver,
            Some(i) if i.restored => CalOrigin::Restored,
            _ => CalOrigin::Made,
        };
        let setup = GuideSetup { calibration: self.star.cal.map(|c| (c, origin)), params: self.star_params(), settle: Some((1.5, 10.0, 60.0)) };
        let start = GuidingStart {
            begins_at: utc_stamp(), exposure_ms: g.as_ref().map_or(0.0, |g| g.exposure_s * 1000.0), pixel_scale_arcsec: g.as_ref().and_then(|g| g.scale_arcsec_px).unwrap_or(0.0),
            binning: g.as_ref().map_or(1, |g| g.binning), focal_mm: g.as_ref().and_then(|g| g.focal_mm).unwrap_or(0.0), dec_deg: dec, pier: side, setup: Some(setup),
        };
        let l = self.star_log();
        l.writer.guiding_begins(&start, &mount);
        l.in_guiding = true;
        self.star_log_flush();
    }

    /// The frame just measured (and the correction made for it), then the events it raised.
    pub(super) fn star_log_frame(&mut self, frame: u32, t: f64, m: &Measurement, step: Option<&GuideStep>, events: Vec<LogEvent>) {
        if !self.star_log.as_ref().is_some_and(|l| l.in_guiding) { return; }
        let l = self.star_log();
        l.writer.frame(&FrameRecord::from_measurement(frame, t, m, step));
        for e in &events { l.writer.event(e); }
        self.star_log_flush();
    }

    /// The frame just measured, kept in memory for the guiding graph (`guidesamples.rs`): the error on the guider's axes in arcseconds.
    pub(super) fn star_sample(&mut self, m: &Measurement) {
        let scale = self.out.status.guide_camera.as_ref().and_then(|g| g.scale_arcsec_px);
        let err = self.star.guide.as_ref().zip(m.offset).map(|(g, off)| g.cal.to_axes(off)).zip(scale).map(|((ra, dec), s)| (ra * s, dec * s));
        let dither = self.star.dither.as_ref().is_some_and(|(p, _, _)| p.settling());
        let snr = Some(m.snr).filter(|_| m.offset.is_some());
        self.hk.guide_samples.push(chrono::Utc::now().timestamp_millis(), err.map(|e| e.0), err.map(|e| e.1), snr, dither);
    }

    pub(super) fn star_log_event(&mut self, e: LogEvent) {
        if !self.star_log.as_ref().is_some_and(|l| l.in_guiding) { return; }
        self.star_log().writer.event(&e);
        self.star_log_flush();
    }

    /// A flip turned the calibration over: one line in the day's log when there is one (no log is started for it).
    pub(super) fn star_log_flip(&mut self, pier: Option<&'static str>) {
        if self.star_log.is_none() { return; }
        self.star_log().writer.event(&LogEvent::Flip { pier });
        self.star_log_flush();
    }

    pub(super) fn star_log_guiding_ends(&mut self) {
        if !self.star_log.as_ref().is_some_and(|l| l.in_guiding) { return; }
        let l = self.star_log();
        l.writer.guiding_ends(&utc_stamp());
        l.in_guiding = false;
        self.star_log_flush();
    }
}
