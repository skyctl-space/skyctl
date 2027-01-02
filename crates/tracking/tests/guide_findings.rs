//! The five rules of "What happened here" (`skyctl_tracking::guidefindings`): a synthetic fixture log per rule that must give its finding, a clean
//! log that gives none, and the near misses that must not give one. The logs are written by the app's own writer (`GuideLogWriter`) from a
//! fixed pseudo-random sequence: no real night, no site, nothing private. The thresholds are first guesses (see the module); these tests pin
//! what they mean, not that they are right for real logs.

use skyctl_core::Vec2;
use skyctl_tracking::guideanalysis::{analyse, closed_findings, parse_utc_ms, Query, View};
use skyctl_tracking::guidefindings::Finding;
use skyctl_tracking::guidelog::{CalOrigin, FrameRecord, GuideLogWriter, GuideSetup, GuidingStart, LogEvent, LogHeader};
use skyctl_tracking::starcal::{GuideSource, PierSide};
use skyctl_tracking::starguide::{DecMode, GuideParams, StarCalibration};

/// A tiny deterministic generator (uniform in -1..1); the tests never depend on a real random source.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        ((self.0 >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0
    }
    /// About normal with the given sigma (sum of four uniforms).
    fn gauss(&mut self, sigma: f64) -> f64 {
        (self.next() + self.next() + self.next() + self.next()) * sigma * 0.866
    }
}

const SCALE: f64 = 1.5;
/// The RMS of four uniforms in -1..1 times 0.866 is 1.0 times sigma (4/3 * 0.75 = 1).
struct Night {
    w: GuideLogWriter,
    rng: Rng,
    n: u32,
    step_s: f64,
}

struct Opts {
    dec_mode: DecMode,
    step_s: f64,
}

impl Night {
    fn new(o: &Opts) -> Night {
        let mut w = GuideLogWriter::new(&LogHeader { app_version: "t".into(), enabled_at: "2027-01-01 20:00:00".into(), profile: "p".into(), camera: "c".into(), mount: "m".into(), source: GuideSource::GuideCamera });
        let cal = StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: 1.0, dec_rate: 1.0, dec_deg: 20.0 };
        let params = GuideParams { dec_mode: o.dec_mode, ..GuideParams::default() };
        let setup = GuideSetup { calibration: Some((cal, CalOrigin::Made)), params, settle: Some((1.5, 10.0, 60.0)) };
        w.guiding_begins(
            &GuidingStart { begins_at: "2027-01-01 21:00:00".into(), exposure_ms: o.step_s * 1000.0, pixel_scale_arcsec: SCALE, binning: 1, focal_mm: 240.0, dec_deg: Some(20.0), pier: Some(PierSide::West), setup: Some(setup) },
            "m",
        );
        Night { w, rng: Rng(7), n: 0, step_s: o.step_s }
    }

    fn frame(&mut self, ra: f64, dec: f64, dec_ms: f64, snr: f64) {
        self.n += 1;
        let t = self.n as f64 * self.step_s;
        self.w.frame(&FrameRecord { frame: self.n, time_s: t, dx: Some(ra), dy: Some(dec), ra_raw: Some(ra), dec_raw: Some(dec), ra_guide: Some(0.0), dec_guide: Some(0.0), ra_ms: 0.0, dec_ms, mass: 1000.0, snr, error_code: 0 });
    }

    fn lost(&mut self) {
        self.n += 1;
        let t = self.n as f64 * self.step_s;
        self.w.frame(&FrameRecord { frame: self.n, time_s: t, dx: None, dy: None, ra_raw: None, dec_raw: None, ra_guide: None, dec_guide: None, ra_ms: 0.0, dec_ms: 0.0, mass: 0.0, snr: 0.0, error_code: 5 });
    }

    /// Quiet guiding: white noise of `sigma` pixels on both axes.
    fn quiet(&mut self, frames: u32, sigma: f64) {
        for _ in 0..frames {
            let (a, d) = (self.rng.gauss(sigma), self.rng.gauss(sigma));
            self.frame(a, d, 0.0, 20.0);
        }
    }

    fn finish(mut self) -> String {
        let end = format!("2027-01-01 {}", clock(21 * 3600 + (self.n as f64 * self.step_s) as u32 + 1));
        self.w.guiding_ends(&end);
        self.w.take()
    }
}

fn clock(secs: u32) -> String {
    format!("{:02}:{:02}:{:02}", secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

fn opts(_unused: u32) -> Opts {
    Opts { dec_mode: DecMode::Both, step_s: 2.0 }
}

fn found(text: &str) -> Vec<Finding> {
    // read well after the night, so that nothing is "still being written"
    let fs = closed_findings(text, parse_utc_ms("2027-01-02 12:00:00").unwrap());
    for f in &fs {
        assert!(f.is_well_formed(), "a message key or parameter is not in MESSAGE_KEYS: {f:?}");
    }
    fs
}

fn rules(fs: &[Finding]) -> Vec<&'static str> {
    fs.iter().map(|f| f.rule).collect()
}

/// 40 minutes of guiding whose Dec pulses go north nearly every frame.
fn polar(mode: DecMode, minutes: u32) -> String {
    let o = Opts { dec_mode: mode, ..opts(0) };
    let mut n = Night::new(&o);
    for i in 0..minutes * 30 {
        let (a, d) = (n.rng.gauss(0.15), n.rng.gauss(0.15));
        // 19 in 20 frames pulse north by 40 ms; 1 in 20 south
        let ms = if i % 20 == 19 { -40.0 } else { 40.0 };
        n.frame(a, d, ms, 20.0);
    }
    n.finish()
}

#[test]
fn polar_alignment_dec_kept_pulling_one_way() {
    let fs = found(&polar(DecMode::Both, 40));
    assert_eq!(rules(&fs), vec!["polar_alignment"], "{fs:?}");
    let f = &fs[0];
    assert_eq!((f.severity, f.view, f.key.as_str()), ("warn", "time", "finding.polar_alignment.north"));
    assert!(f.to_ms - f.from_ms >= 15 * 60 * 1000, "a sustained range: {f:?}");
    // 37 ms net per 2 s frame is 1.11 s a minute at 1 px/s and 1.5 arcsec/px: about 1.7 arcsec a minute
    let drift = f.evidence["drift_arcsec_min"];
    assert!((1.4..2.0).contains(&drift), "{drift}");
    assert!(f.evidence["one_way_share"] >= 0.9);
    // 3.82 x 1.7 / cos(20) is about 7 arcminutes
    let pole: f64 = f.params["pole"].parse().unwrap();
    assert!((5.0..9.0).contains(&pole), "{pole}");
    assert_eq!((f.params["dec"].as_str(), f.evidence_key.as_str()), ("20", "finding.polar_alignment.evidence"));
}

#[test]
fn a_dec_mode_that_pulses_one_way_by_design_and_a_short_run_are_not_polar_alignment() {
    assert!(found(&polar(DecMode::NorthOnly, 40)).is_empty(), "North only pulses north by design");
    assert!(found(&polar(DecMode::Both, 10)).is_empty(), "ten minutes is not sustained evidence");
}

#[test]
fn ra_oscillation_every_other_frame() {
    let mut n = Night::new(&opts(0));
    n.quiet(300, 0.15);
    // 8 minutes of RA swinging 0.7 px either side, frame after frame
    for i in 0..240 {
        let ra = if i % 2 == 0 { 0.7 } else { -0.7 } + n.rng.gauss(0.05);
        let d = n.rng.gauss(0.15);
        n.frame(ra, d, 0.0, 20.0);
    }
    n.quiet(300, 0.15);
    let fs = found(&n.finish());
    assert_eq!(rules(&fs), vec!["ra_oscillation"], "{fs:?}");
    let f = &fs[0];
    assert!(f.evidence["flip_share"] >= 0.9 && f.evidence["lag1_correlation"] <= -0.8, "{f:?}");
    assert!(f.to_ms - f.from_ms >= 120_000 && f.to_ms - f.from_ms <= 11 * 60_000, "about the 8 minutes: {f:?}");
    assert!(f.params["minutes"].parse::<u32>().unwrap() >= 6);
}

#[test]
fn white_noise_is_not_an_oscillation() {
    // a coin toss changes side half the time and is not anti-correlated: it is seeing (or nothing), never "RA corrects too hard"
    let mut n = Night::new(&opts(0));
    n.quiet(900, 0.6);
    let fs = found(&n.finish());
    assert!(!rules(&fs).contains(&"ra_oscillation"), "{fs:?}");
}

#[test]
fn the_star_faded_and_was_lost() {
    let mut n = Night::new(&Opts { step_s: 1.0, ..opts(0) });
    n.quiet(600, 0.15);
    for _ in 0..30 {
        let (a, d) = (n.rng.gauss(0.3), n.rng.gauss(0.3));
        n.frame(a, d, 0.0, 3.0);
    }
    for _ in 0..10 {
        n.lost();
    }
    n.quiet(600, 0.15);
    let fs = found(&n.finish());
    assert_eq!(rules(&fs), vec!["star_faded"], "{fs:?}");
    let f = &fs[0];
    assert_eq!(f.params["lost"], "10");
    assert_eq!(f.params["baseline"], "20");
    assert!((35..=45).contains(&f.params["seconds"].parse::<u32>().unwrap()), "{f:?}");
    assert_eq!(f.evidence["lowest_snr"], 3.0);
}

#[test]
fn one_lost_frame_or_two_is_not_a_finding() {
    let mut n = Night::new(&Opts { step_s: 1.0, ..opts(0) });
    n.quiet(300, 0.15);
    n.lost();
    n.lost();
    n.quiet(300, 0.15);
    n.frame(0.0, 0.0, 0.0, 2.0);
    n.quiet(300, 0.15);
    assert!(found(&n.finish()).is_empty());
}

fn with_dithers(outcomes: &[bool]) -> String {
    let mut n = Night::new(&opts(0));
    n.w.event(&LogEvent::SettleRule { tolerance_px: 1.5, settle_s: 10.0, timeout_s: 60.0 });
    n.quiet(60, 0.15);
    for settled in outcomes {
        n.w.event(&LogEvent::SettleStart);
        n.w.event(&LogEvent::Dither { dx: 2.0, dy: 1.0, lock_x: 10.0, lock_y: 10.0 });
        // 30 frames of 2 s: a big error that falls
        for k in 0..30 {
            let e = if *settled { 4.0 * (-(k as f64) / 4.0).exp() } else { 4.0 };
            n.frame(e, 0.0, 0.0, 20.0);
        }
        n.w.event(&LogEvent::SettleEnd { settled: *settled });
        n.quiet(120, 0.15);
    }
    n.finish()
}

#[test]
fn a_dither_did_not_settle() {
    let fs = found(&with_dithers(&[true, false, true]));
    assert_eq!(rules(&fs), vec!["dither_not_settled"], "{fs:?}");
    let f = &fs[0];
    assert_eq!((f.view, f.params["count"].as_str(), f.params["total"].as_str(), f.params["timeout"].as_str()), ("dithers", "1", "3", "60"));
    assert_eq!(f.from_ms, f.to_ms, "one dither: one moment");
}

#[test]
fn dithers_that_settled_give_nothing() {
    assert!(found(&with_dithers(&[true, true, true, true])).is_empty());
}

#[test]
fn seeing_limited_only_when_nothing_else_is_wrong() {
    let mut n = Night::new(&opts(0));
    n.quiet(900, 0.6);
    let fs = found(&n.finish());
    assert_eq!(rules(&fs), vec!["seeing_limited"], "{fs:?}");
    let f = &fs[0];
    assert_eq!(f.severity, "info");
    assert!(f.evidence["frame_to_frame_share"] >= 0.9, "{f:?}");
    // the same noise with a dither that failed: the warning is said, the Info line is not
    let mut n = Night::new(&opts(0));
    n.quiet(600, 0.6);
    n.w.event(&LogEvent::SettleStart);
    n.w.event(&LogEvent::Dither { dx: 2.0, dy: 1.0, lock_x: 10.0, lock_y: 10.0 });
    n.quiet(10, 0.6);
    n.w.event(&LogEvent::SettleEnd { settled: false });
    n.quiet(300, 0.6);
    assert_eq!(rules(&found(&n.finish())), vec!["dither_not_settled"]);
}

#[test]
fn a_clean_night_gives_no_finding_at_all() {
    // good guiding (0.2 px = 0.3 arcsec RMS), a settled dither, two lost frames: nothing to say
    let mut n = Night::new(&opts(0));
    n.w.event(&LogEvent::SettleRule { tolerance_px: 1.5, settle_s: 10.0, timeout_s: 60.0 });
    n.quiet(400, 0.15);
    n.w.event(&LogEvent::SettleStart);
    n.w.event(&LogEvent::Dither { dx: 2.0, dy: 1.0, lock_x: 10.0, lock_y: 10.0 });
    for k in 0..10 {
        n.frame(3.0 * (-(k as f64) / 2.0).exp(), 0.0, 0.0, 20.0);
    }
    n.w.event(&LogEvent::SettleEnd { settled: true });
    n.quiet(400, 0.15);
    n.lost();
    n.lost();
    n.quiet(400, 0.15);
    assert!(found(&n.finish()).is_empty());
}

#[test]
fn a_stretch_still_being_written_is_not_judged_for_the_story_but_is_for_the_screen() {
    let text = polar(DecMode::Both, 40).replace("Guiding Ends at", "Unfinished at");
    // the story's trigger (closed stretches only): the log was cut at 21:40 and is read at 21:40, so it is open
    assert!(closed_findings(&text, parse_utc_ms("2027-01-01 21:40:30").unwrap()).is_empty());
    // the screen's analysis judges it live
    let now = parse_utc_ms("2027-01-01 21:40:30").unwrap();
    let a = analyse(&text, &Query { now_ms: now, ..Query::default() }, View::Time);
    assert!(a.stretches.iter().any(|s| s.open));
    assert_eq!(a.findings.len(), 1);
}

#[test]
fn the_findings_of_an_answer_are_whole_stretches_whatever_the_range() {
    let text = polar(DecMode::Both, 40);
    let now = parse_utc_ms("2027-01-02 12:00:00").unwrap();
    let all = analyse(&text, &Query { now_ms: now, ..Query::default() }, View::Time);
    let zoomed = analyse(&text, &Query { now_ms: now, from_ms: Some(parse_utc_ms("2027-01-01 21:05:00").unwrap()), to_ms: Some(parse_utc_ms("2027-01-01 21:10:00").unwrap()), ..Query::default() }, View::Time);
    assert_eq!(all.findings, zoomed.findings);
    assert_eq!(all.findings.len(), 1);
}
