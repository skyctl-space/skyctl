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
    /// What the file begins with (its header), and what has been written since the current stretch of guiding began: the text the findings of the
    /// stretch are made from when it closes. The stretch's copy is capped at `LOG_CAP` like the file.
    head: String,
    stretch: String,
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
            let mut writer = GuideLogWriter::new(&header);
            let head = writer.take();
            self.star_log = Some(StarLog { writer, path, day, in_guiding: false, head: head.clone(), stretch: String::new() });
            // the header goes to the file at once, as its own first write (one trailing newline less: the thread adds one)
            self.hk.alog.append(self.star_log.as_ref().expect("just made").path.clone(), head.trim_end_matches('\n').to_string(), Some(LOG_CAP));
        }
        self.star_log.as_mut().expect("just made")
    }

    /// Hands what the writer holds to the log writer thread (one trailing newline less: the thread adds one).
    fn star_log_flush(&mut self) {
        let Some(l) = self.star_log.as_mut() else { return };
        let mut text = l.writer.take();
        if text.ends_with('\n') { text.pop(); }
        if l.in_guiding && l.stretch.len() < LOG_CAP as usize { l.stretch.push_str(&text); l.stretch.push('\n'); }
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
        l.stretch.clear();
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
        self.star_log_flush();
        // the stretch has closed: what it found is told once (a stretch still being written is never told, so it cannot repeat itself)
        let Some(l) = self.star_log.as_mut() else { return };
        l.in_guiding = false;
        let text = format!("{}{}", l.head, std::mem::take(&mut l.stretch));
        self.tell_findings(text);
    }

    /// One line of the night's story for each Warn finding of the stretch that just closed (an Info finding is told nowhere but on its screen).
    /// The engine thread does O(1) here (it hands the text and a copy of what an event line needs to a short-lived thread): a night's log can be several
    /// megabytes and a stretch closes at a flip, when guiding restarts at once. The line is stamped with the time the analysis finishes (a moment after the
    /// stretch closes), and its detail says when the finding happened.
    fn tell_findings(&mut self, text: String) {
        spawn_findings(self.event_writer(), text, chrono::Utc::now().timestamp_millis(), finding_events);
    }
}

/// Analyses `text` on a thread of its own and writes what it finds through `writer`. `analyse` is the analysis (a parameter so a test can hold it).
pub(super) fn spawn_findings(writer: super::events::EventWriter, text: String, now_ms: i64, analyse: impl FnOnce(&str, i64) -> Vec<serde_json::Value> + Send + 'static) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new().name("guide-findings".into()).spawn(move || {
        for detail in analyse(&text, now_ms) {
            writer.write("guide_finding", detail);
        }
    }).expect("a thread for the guide log's findings")
}

/// The details of the `guide_finding` events of a log: one for each Warn finding of a stretch that has closed. The rule, the stretch, the moment
/// (UTC) and the sentence's parameters as strings (`story/table.rs` words them).
pub(super) fn finding_events(text: &str, now_ms: i64) -> Vec<serde_json::Value> {
    use skyctl_tracking::guideanalysis::{closed_findings, iso_utc};
    closed_findings(text, now_ms)
        .into_iter()
        .filter(|f| f.severity == "warn")
        .map(|f| {
            let mut detail = serde_json::json!({ "rule": f.rule, "stretch": f.stretch, "from_utc": iso_utc(f.from_ms), "to_utc": iso_utc(f.to_ms) });
            for (k, v) in &f.params {
                detail[k] = serde_json::json!(v);
            }
            detail
        })
        .collect()
}

#[cfg(test)]
mod finding_tests {
    use super::*;
    use skyctl_core::Vec2;
    use skyctl_tracking::starguide::{GuideParams, StarCalibration};

    /// A stretch whose Dec pulses go north nearly every frame for `minutes`, closed or cut off.
    fn one_way(minutes: u32, closed: bool) -> String {
        let header = LogHeader { app_version: "t".into(), enabled_at: "2027-01-01 20:00:00".into(), profile: "p".into(), camera: "c".into(), mount: "m".into(), source: GuideSource::GuideCamera };
        let mut w = GuideLogWriter::new(&header);
        let cal = StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 1.0, dec_rate: 1.0, dec_deg: 20.0 };
        let setup = GuideSetup { calibration: Some((cal, CalOrigin::Made)), params: GuideParams::default(), settle: Some((1.5, 10.0, 60.0)) };
        w.guiding_begins(&GuidingStart { begins_at: "2027-01-01 21:00:00".into(), exposure_ms: 2000.0, pixel_scale_arcsec: 1.5, binning: 1, focal_mm: 240.0, dec_deg: Some(20.0), pier: Some(PierSide::West), setup: Some(setup) }, "m");
        for n in 1..=minutes * 30 {
            let ms = if n % 20 == 0 { -40.0 } else { 40.0 };
            w.frame(&FrameRecord { frame: n, time_s: n as f64 * 2.0, dx: Some(0.0), dy: Some(0.0), ra_raw: Some(0.0), dec_raw: Some(0.0), ra_guide: Some(0.0), dec_guide: Some(0.0), ra_ms: 0.0, dec_ms: ms, mass: 1000.0, snr: 20.0, error_code: 0 });
        }
        if closed { w.guiding_ends("2027-01-01 21:41:00"); }
        w.take()
    }

    #[test]
    fn a_closed_stretch_with_a_warn_finding_is_told_once_and_an_open_one_is_not() {
        let now = skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-01 21:41:10").unwrap();
        let told = finding_events(&one_way(40, true), now);
        assert_eq!(told.len(), 1, "{told:?}");
        assert_eq!((told[0]["rule"].as_str(), told[0]["stretch"].as_str()), (Some("polar_alignment"), Some("g1")));
        // the sentence the story tells from it
        let s = crate::story::sentence("guide_finding", &told[0]).expect("a told event kind");
        assert_eq!((s["lane"].as_str(), s["needs_you"].as_bool()), (Some("guiding"), Some(true)));
        assert!(s["text"].as_str().unwrap().starts_with("Dec kept pulling one way for "), "{s}");
        // the same log, cut off 30 seconds ago: still being written, so nothing is told (it would repeat at every frame)
        let open = skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-01 21:40:30").unwrap();
        assert!(finding_events(&one_way(40, false), open).is_empty());
        // a clean or short stretch says nothing
        assert!(finding_events(&one_way(5, true), now).is_empty());
    }

    /// A sync wait for a condition: the deadline only ends a hung test and is scaled by `test_slack()`.
    fn until(what: &str, mut ok: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + std::time::Duration::from_secs_f64(10.0 * crate::engine::test_slack());
        while !ok() {
            assert!(std::time::Instant::now() < end, "gave up waiting for {what}");
            std::thread::yield_now();
        }
    }

    #[test]
    fn the_engines_close_path_does_not_wait_for_the_analysis_and_the_finding_still_reaches_the_story() {
        let dir = std::env::temp_dir().join(format!("skyctl-findings-{}", std::process::id()));
        let journal = std::sync::Arc::new(crate::journal::Journal::default());
        let writer = super::super::events::EventWriter::for_test(&dir, journal.clone());
        // an analysis that is held until the test lets it go
        let (release, held) = std::sync::mpsc::channel::<()>();
        let (started_tx, started) = std::sync::mpsc::channel::<()>();
        let text = one_way(40, true);
        let handle = spawn_findings(writer, text, skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-01 21:41:10").unwrap(), move |t, now| {
            started_tx.send(()).unwrap();
            held.recv().unwrap();
            finding_events(t, now)
        });
        // spawning returned while the analysis has not finished (and nothing is in the journal yet): the caller does not wait for it
        until("the analysis to start", || started.try_recv().is_ok());
        assert!(!handle.is_finished());
        assert_eq!(journal.head(), 0);
        release.send(()).unwrap();
        until("the finding in the journal", || journal.head() == 1);
        let page = journal.since(0, 10);
        assert_eq!(page.events[0]["event"], "guide_finding");
        let told = crate::story::sentence("guide_finding", &page.events[0]["detail"]).expect("the story tells it");
        assert!(told["text"].as_str().unwrap().starts_with("Dec kept pulling one way for "));
        handle.join().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The cost of the analysis on a night: 8 hours at 2 s frames (14 400 frames), a few dithers. Ignored by default (a measurement, not a check):
    /// `cargo test --release -p skyctl-server --bin skyctl-server -- --ignored --nocapture eight_hour_log`.
    #[test]
    #[ignore]
    fn an_eight_hour_log_is_analysed_in_a_time_we_can_state() {
        let text = one_way(8 * 60, true);
        let now = skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-02 12:00:00").unwrap();
        let t = std::time::Instant::now();
        let n = finding_events(&text, now).len();
        eprintln!("eight_hour_log: {} frames, {} KiB, {} finding(s), {:?}", 8 * 60 * 30, text.len() / 1024, n, t.elapsed());
    }
}
