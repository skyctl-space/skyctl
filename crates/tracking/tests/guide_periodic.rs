//! The periodic error view (`skyctl_tracking::guideperiodic`) through the log: a closed-loop night written by the app's own writer, read
//! back, its RA rebuilt. Synthetic mount (a worm-like sinusoid and a drift), a guider that answers every frame: the periods and amplitudes
//! of the mount must come back from the log, and a log without the calibration's rate must say why it cannot be drawn.

use skyctl_core::Vec2;
use skyctl_tracking::guideanalysis::{analyse, Query, View};
use skyctl_tracking::guidelog::{CalOrigin, FrameRecord, GuideLogWriter, GuideSetup, GuidingStart, LogEvent, LogHeader};
use skyctl_tracking::starcal::{GuideSource, PierSide};
use skyctl_tracking::starguide::{GuideParams, StarCalibration};

struct Rng(u64);
impl Rng {
    fn gauss(&mut self, sigma: f64) -> f64 {
        let mut s = 0.0;
        for _ in 0..4 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            s += ((self.0 >> 33) as f64 / (1u64 << 31) as f64) * 2.0 - 1.0;
        }
        s * sigma * 0.866
    }
}

const RATE: f64 = 2.0;
const SCALE: f64 = 1.5;

fn night(calibrated: bool, dither_at: Option<u32>) -> String {
    let mut w = GuideLogWriter::new(&LogHeader { app_version: "t".into(), enabled_at: "2027-01-01 20:00:00".into(), profile: "p".into(), camera: "c".into(), mount: "m".into(), source: GuideSource::GuideCamera });
    let cal = StarCalibration { ra_dir: Vec2::new(1.0, 0.0), dec_dir: Vec2::new(0.0, 1.0), ra_rate: RATE, dec_rate: RATE, dec_deg: 20.0 };
    let setup = GuideSetup { calibration: calibrated.then_some((cal, CalOrigin::Made)), params: GuideParams::default(), settle: Some((1.5, 10.0, 60.0)) };
    w.guiding_begins(&GuidingStart { begins_at: "2027-01-01 21:00:00".into(), exposure_ms: 2000.0, pixel_scale_arcsec: SCALE, binning: 1, focal_mm: 240.0, dec_deg: Some(20.0), pier: Some(PierSide::West), setup: Some(setup) }, "m");
    let mut rng = Rng(5);
    let mut c = 0.0; // the corrections so far, in pixels
    for n in 1..=1800u32 {
        let t = n as f64 * 2.0;
        let mount = 3.0 * (2.0 * std::f64::consts::PI * t / 432.0 + 0.3).sin() + 1.0 * (2.0 * std::f64::consts::PI * t / 144.0).sin() + 0.002 * t;
        if n % 100 > 90 && n % 100 < 95 {
            w.frame(&FrameRecord { frame: n, time_s: t, dx: None, dy: None, ra_raw: None, dec_raw: None, ra_guide: None, dec_guide: None, ra_ms: 0.0, dec_ms: 0.0, mass: 0.0, snr: 0.0, error_code: 5 });
            continue;
        }
        let e = mount + rng.gauss(0.3) - c;
        let ms = (0.7 * e / RATE * 1000.0).round();
        c += ms * RATE / 1000.0;
        w.frame(&FrameRecord { frame: n, time_s: t, dx: Some(e), dy: Some(0.0), ra_raw: Some(e), dec_raw: Some(0.0), ra_guide: Some(0.0), dec_guide: Some(0.0), ra_ms: ms, dec_ms: 0.0, mass: 1000.0, snr: 20.0, error_code: 0 });
        if Some(n) == dither_at {
            w.event(&LogEvent::SettleStart);
        }
        if dither_at.is_some_and(|d| n == d + 5) {
            w.event(&LogEvent::SettleEnd { settled: true });
        }
    }
    w.guiding_ends("2027-01-01 22:00:01");
    w.take()
}

fn query() -> Query {
    Query { now_ms: skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-02 12:00:00").unwrap(), ..Query::default() }
}

#[test]
fn the_periods_and_amplitudes_of_the_mount_come_back_from_the_log() {
    let a = analyse(&night(true, None), &query(), View::Periodic);
    let p = a.periodic.clone().expect("the periodic view");
    assert!(p.available, "{p:?}");
    assert_eq!((p.rate_px_s, p.mount.as_deref()), (Some(RATE), Some("m")));
    let near = |period: f64| p.peaks.iter().find(|k| (k.period_s - period).abs() / period < 0.05).unwrap_or_else(|| panic!("{period} s not found in {:?}", p.peaks));
    let (big, small) = (near(432.0), near(144.0));
    eprintln!("432 s -> {big:?}\n144 s -> {small:?}");
    assert!((big.period_s - 432.0).abs() / 432.0 < 0.02, "{big:?}");
    assert!((big.amp_px - 3.0).abs() / 3.0 < 0.10, "{big:?}");
    assert!((small.period_s - 144.0).abs() / 144.0 < 0.02, "{small:?}");
    assert!((small.amp_px - 1.0).abs() / 1.0 < 0.10, "{small:?}");
    assert!((big.amp_arcsec.unwrap() - big.amp_px * SCALE).abs() < 0.01);
    // the guided RA is small; the reconstruction is what the mount did
    let guided = a.summary.rms_px.unwrap().ra;
    assert!(p.rms_px.unwrap() > 2.0 * guided, "{:?} vs {guided}", p.rms_px);
    // the same numbers in the JSON the route sends
    let j = serde_json::to_value(&a).unwrap();
    assert_eq!(j["view"], "periodic");
    assert!(j["periodic"]["peaks"][0]["period_s"].is_number() && j["periodic"]["columns"][0]["start"] == true);
}

#[test]
fn without_the_calibrations_rate_the_view_says_why_and_draws_nothing() {
    let a = analyse(&night(false, None), &query(), View::Periodic);
    let p = a.periodic.expect("the periodic view");
    assert!(!p.available);
    assert_eq!((p.reason, p.rate_px_s, p.columns.len(), p.peaks.len()), (Some("no_rate"), None, 0, 0));
    assert!(analyse(&night(true, None), &query(), View::Time).periodic.is_none(), "only its own view carries it");
}

#[test]
fn the_range_and_the_settling_switch_narrow_it() {
    let text = night(true, Some(400));
    let whole = analyse(&text, &query(), View::Periodic).periodic.unwrap();
    let t0 = skyctl_tracking::guideanalysis::parse_utc_ms("2027-01-01 21:00:00").unwrap();
    let half = analyse(&text, &Query { from_ms: Some(t0), to_ms: Some(t0 + 1500_000), ..query() }, View::Periodic).periodic.unwrap();
    assert!(half.span_s < whole.span_s && half.available);
    let with = analyse(&text, &Query { exclude_settling: false, ..query() }, View::Periodic).periodic.unwrap();
    assert_eq!((whole.segments, with.segments), (2, 1), "leaving the settle out cuts the run in two");
    assert!(with.samples > whole.samples);
}
