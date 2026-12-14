//! How good was the seeing during one burst? A small summary of the stacker's own per-frame ranking score and of how much the picture
//! wobbled between frames, so that bursts can be compared and the best ones chosen without opening the recording (ADR 0050).
//!
//! Nothing here measures a frame again. The stacker already reads every frame of a burst to rank it (`stack::stack_frames`); this module
//! only summarises what that pass found:
//!
//! - `detail`, per frame: the ranking score (the aligned frame's Laplacian projected on the burst's mean Laplacian, per unit of the frame's
//!   brightness) multiplied by one constant of the burst, the length of the mean's Laplacian over the number of valid pixels. The score
//!   alone is relative to the burst's own mean, which is not the same thing in two bursts; with the constant it is the frame's detail
//!   along the burst's common structure per unit of brightness, a dimensionless number that two bursts of the same target, camera, setup
//!   and exposure compare on. Noise is not in the common structure, so it cancels. Mono and colour alike: a colour recording is ranked on
//!   the 2 x 2 means of its mosaic, a luminance (ADR 0041).
//! - `jitter_px`, per burst: the frame-to-frame wobble of the picture, from the shifts the alignment found for every frame.

use serde::{Deserialize, Serialize};
use std::path::Path;

/// The method of the summary; a summary of another version is read as absent.
pub const SEEING_VERSION: u32 = 1;
/// The share of the frames, the sharpest ones, whose mean is the burst's score.
pub const TOP_PERCENT: usize = 25;
/// A frame is a good one when its detail is at least this share of the burst's own top mean.
pub const GOOD_SHARE: f64 = 0.8;

/// The seeing of one burst. Stored in the manifest entry of its stack, in the stack's header (`STKSEE*`) and, for a recording that was not
/// stacked, in `stacks/seeing.json`.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq)]
pub struct Seeing {
    pub version: u32,
    /// Frames of the burst.
    pub frames: usize,
    /// The share (percent) of the frames the top mean is taken over.
    pub top_percent: u32,
    /// The mean detail of the sharpest `top_percent` of the frames: the number bursts are ranked by (higher is better).
    pub top_mean: f64,
    /// The median detail of all the frames.
    pub median: f64,
    /// How many frames have at least `GOOD_SHARE` of `top_mean`: how steady the good seeing was.
    pub good_frames: usize,
    /// The wobble of the picture between frames, in full-resolution pixels (lower is calmer): the robust spread of the frame-to-frame
    /// change of the alignment shift on both axes together. A drift of the mount is not wobble and is left out. Absent when the
    /// frames were not aligned or there are fewer than 4.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jitter_px: Option<f64>,
    /// What the burst was taken with, so that bursts of one setting are compared with each other only (the exposure and the gain change the
    /// detail of a frame). Set when the summary is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exposure_us: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gain: Option<f64>,
}

impl Seeing {
    /// The same summary, with the settings of the recording it describes.
    pub fn with_settings(self, exposure_us: Option<f64>, gain: Option<f64>) -> Seeing { Seeing { exposure_us, gain, ..self } }
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    match v.len() {
        0 => 0.0,
        n if n % 2 == 1 => v[n / 2],
        n => (v[n / 2 - 1] + v[n / 2]) / 2.0,
    }
}

/// The robust standard deviation (1.4826 times the median absolute deviation) of the step from one value to the next, divided by the square
/// root of two (the step of independent values has twice their variance). A constant drift has a constant step and no deviation.
fn step_sigma(v: &[f64]) -> f64 {
    let mut d: Vec<f64> = v.windows(2).map(|w| w[1] - w[0]).filter(|x| x.is_finite()).collect();
    if d.len() < 3 {
        return 0.0;
    }
    let m = median(&mut d);
    let mut dev: Vec<f64> = d.iter().map(|x| (x - m).abs()).collect();
    1.4826 * median(&mut dev) / std::f64::consts::SQRT_2
}

/// Summarises a burst. `detail` is every frame's detail in file order; `shifts_px` is the alignment shift of every frame in file order in
/// full-resolution pixels, or `None` when the frames were not aligned. `None` when no frame has a usable score.
pub fn summarise(detail: &[f64], shifts_px: Option<&[(f64, f64)]>) -> Option<Seeing> {
    let mut d: Vec<f64> = detail.iter().copied().filter(|x| x.is_finite()).collect();
    if d.is_empty() {
        return None;
    }
    d.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal)); // best first
    let top_n = (d.len() * TOP_PERCENT).div_ceil(100).max(1);
    let top_mean = d[..top_n].iter().sum::<f64>() / top_n as f64;
    let good_frames = if top_mean > 0.0 { d.iter().filter(|&&x| x >= GOOD_SHARE * top_mean).count() } else { 0 };
    let median = median(&mut d.clone());
    let jitter_px = shifts_px.filter(|s| s.len() >= 4).map(|s| {
        let (xs, ys): (Vec<f64>, Vec<f64>) = s.iter().copied().unzip();
        step_sigma(&xs).hypot(step_sigma(&ys))
    });
    Some(Seeing { version: SEEING_VERSION, frames: detail.len(), top_percent: TOP_PERCENT as u32, top_mean, median, good_frames, jitter_px, exposure_us: None, gain: None })
}

/// The FITS cards of a summary: (key, value, comment).
pub fn cards(s: &Seeing) -> Vec<(String, String, String)> {
    let mut v = vec![
        ("STKSEEV".to_string(), s.version.to_string(), "seeing summary method".to_string()),
        ("STKSTOP".to_string(), format!("{:.6E}", s.top_mean), format!("mean detail of the best {} % of the frames", s.top_percent)),
        ("STKSMED".to_string(), format!("{:.6E}", s.median), "median detail of all the frames".to_string()),
        ("STKSGOOD".to_string(), s.good_frames.to_string(), "frames with 80 % of the top mean".to_string()),
    ];
    if let Some(j) = s.jitter_px {
        v.push(("STKSJIT".to_string(), format!("{j:.4}"), "frame-to-frame wobble, pixels".to_string()));
    }
    v
}

/// The fewest bursts of one exposure and gain that make a reference (the same as the grade of stacks, ADR 0036).
pub const MIN_REFERENCE: usize = 3;

/// One burst's top mean over the median top mean of the bursts of its folder taken with the same exposure and gain (1 = a typical burst of the
/// day, 1.3 = 30 % more detail in its best frames). `None` for a burst of a group of fewer than `MIN_REFERENCE`: it cannot be compared yet.
pub fn relative_to_folder(items: &[Seeing]) -> Vec<Option<f64>> {
    let key = |s: &Seeing| (s.exposure_us.map(|e| e.round() as i64), s.gain.map(|g| (g * 10.0).round() as i64));
    items
        .iter()
        .map(|s| {
            let mut group: Vec<f64> = items.iter().filter(|o| key(o) == key(s)).map(|o| o.top_mean).collect();
            if group.len() < MIN_REFERENCE {
                return None;
            }
            let m = median(&mut group);
            (m > 0.0).then(|| s.top_mean / m)
        })
        .collect()
}

/// What the seeing pass found for recordings that have no stack, by recording (path below the storage folder): `stacks/seeing.json`. The
/// stacker is its only writer; recordings that were stacked carry the summary in the manifest instead.
const STORE: &str = "seeing.json";

pub fn read_store(out: &Path) -> std::collections::BTreeMap<String, Seeing> {
    std::fs::read_to_string(out.join(STORE)).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Adds one recording's summary to the store (through a temporary file that is flushed before it replaces the old one).
pub fn record(out: &Path, source: &str, s: &Seeing) -> Result<(), String> {
    let mut all = read_store(out);
    all.insert(source.to_string(), *s);
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let path = out.join(STORE);
    let tmp = path.with_extension("tmp");
    let mut f = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
    std::io::Write::write_all(&mut f, &serde_json::to_vec_pretty(&all).unwrap_or_default()).map_err(|e| e.to_string())?;
    f.sync_all().map_err(|e| e.to_string())?;
    drop(f);
    std::fs::rename(&tmp, &path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_top_mean_is_the_mean_of_the_best_quarter() {
        let d: Vec<f64> = (1..=8).map(|i| i as f64).collect();
        let s = summarise(&d, None).unwrap();
        assert_eq!(s.top_mean, 7.5, "the best two of eight: 8 and 7");
        assert_eq!(s.median, 4.5);
        assert_eq!(s.good_frames, 3, "8, 7 and 6 are within 80 % of 7.5");
        assert_eq!(s.jitter_px, None);
        // a burst of one frame has a score
        assert_eq!(summarise(&[2.0], None).unwrap().top_mean, 2.0);
        assert!(summarise(&[], None).is_none());
    }

    #[test]
    fn a_steady_drift_is_not_wobble_but_a_random_jump_is() {
        let drift: Vec<(f64, f64)> = (0..40).map(|i| (i as f64 * 0.7, -(i as f64) * 0.3)).collect();
        assert!(summarise(&[1.0; 40], Some(&drift)).unwrap().jitter_px.unwrap() < 1e-9);
        // a pseudo-random series with a known spread
        let mut s = 12345u64;
        let mut next = || { s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); ((s >> 33) as f64 / (1u64 << 31) as f64 - 0.5) * 2.0 * 3.0_f64.sqrt() }; // uniform, sigma 1
        let wobble: Vec<(f64, f64)> = (0..400).map(|_| (next(), next())).collect();
        let j = summarise(&[1.0; 400], Some(&wobble)).unwrap().jitter_px.unwrap();
        assert!((j - 2.0_f64.sqrt()).abs() < 0.25, "sigma 1 on both axes is sqrt(2) px of wobble, measured {j}");
        // a single outlier (a failed alignment) does not move it
        let mut spiky = wobble.clone();
        spiky[100] = (80.0, -60.0);
        let j2 = summarise(&[1.0; 400], Some(&spiky)).unwrap().jitter_px.unwrap();
        assert!((j2 - j).abs() < 0.05, "{j} against {j2}");
        // too few frames to say
        assert_eq!(summarise(&[1.0; 3], Some(&wobble[..3])).unwrap().jitter_px, None);
    }

    #[test]
    fn bursts_are_compared_with_the_median_of_their_own_exposure_and_gain() {
        let s = |top: f64, exp: f64, gain: f64| summarise(&[top], None).unwrap().with_settings(Some(exp), Some(gain));
        let items = [s(1.0, 1000.0, 100.0), s(2.0, 1000.0, 100.0), s(3.0, 1000.0, 100.0), s(50.0, 5000.0, 100.0), s(60.0, 5000.0, 100.0)];
        let rel = relative_to_folder(&items);
        assert_eq!(rel[0], Some(0.5));
        assert_eq!(rel[1], Some(1.0));
        assert_eq!(rel[2], Some(1.5));
        assert_eq!((rel[3], rel[4]), (None, None), "two bursts of a setting are no reference");
    }

    #[test]
    fn the_store_keeps_what_was_recorded() {
        let d = std::env::temp_dir().join(format!("rf-seeing-store-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let s = summarise(&[1.0, 2.0, 3.0, 4.0], None).unwrap();
        record(&d, "2026-12-08/a.ser", &s).unwrap();
        record(&d, "2026-12-08/b.ser", &s).unwrap();
        let all = read_store(&d);
        assert_eq!(all.len(), 2);
        assert_eq!(all["2026-12-08/a.ser"], s);
        let _ = std::fs::remove_dir_all(&d);
    }
}
