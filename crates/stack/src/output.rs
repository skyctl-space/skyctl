//! Writing a stacked still: FITS with the headers a stacker or viewer wants.

use crate::calib::Settings;
use crate::fits::{self, Extra};
use crate::stack::{Options, Stacked};
use std::path::Path;

/// "2026-11-22T17:48:55" for seconds since the Unix epoch (UTC).
pub fn iso_utc(t: f64) -> String {
    let secs = t as i64;
    let (days, rem) = (secs.div_euclid(86400), secs.rem_euclid(86400));
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let (d, m) = (doy - (153 * mp + 2) / 5 + 1, if mp < 10 { mp + 3 } else { mp - 9 });
    let y = yoe + era * 400 + if m <= 2 { 1 } else { 0 };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}", rem / 3600, rem % 3600 / 60, rem % 60)
}

/// The `DATE-OBS` and `DATE-END` values (seconds since the epoch) and their comments, from the first and last frame's stamps.
pub(crate) fn time_cards(first: Option<f64>, last: Option<f64>, start_stamps: bool, exposure_s: Option<f64>) -> (Option<(f64, &'static str)>, Option<(f64, &'static str)>) {
    let e = exposure_s.unwrap_or(0.0);
    let obs = first.map(|t| match (start_stamps, exposure_s) {
        (true, _) => (t, "UTC, start of the first frame's exposure"),
        (false, Some(_)) => (t - e, "UTC, estimated start of the first frame (older recording: stamp minus exposure)"),
        (false, None) => (t, "UTC, first frame's stamp (older recording: its END, exposure unknown)"),
    });
    // DATE-END: the end of the last exposure: a start stamp plus the exposure, an older end stamp as it is
    let end = last.map(|t| match (start_stamps, exposure_s) {
        (true, Some(_)) => (t + e, "UTC, end of the last frame's exposure"),
        (true, None) => (t, "UTC, start of the last frame (exposure unknown)"),
        (false, _) => (t, "UTC, last frame's stamp (older recording: the end of its exposure)"),
    });
    (obs, end)
}

pub fn write_fits(target: &Path, s: &Stacked, source: &Path, opts: &Options, float: bool, settings: Settings) -> std::io::Result<()> {
    let r = &s.report;
    let flag = |b: bool| if b { "T" } else { "F" }.to_string();
    let mut extra: Vec<Extra> = vec![
        ("STACKED".into(), r.kept.to_string(), "frames averaged".into()),
        ("NFRAMES".into(), r.frames.to_string(), "frames in the recording".into()),
        ("KEEPFRAC".into(), format!("{:.3}", opts.keep), "fraction kept, best first".into()),
        ("ALIGNED".into(), flag(opts.align), "phase-correlation alignment".into()),
        ("MULTIPT".into(), flag(r.aps > 0), "multi-point alignment used".into()),
        ("ALIGNPTS".into(), r.aps.to_string(), "alignment points (0 = global alignment)".into()),
        ("SIGCLIP".into(), format!("{:.1}", opts.clip), "sigma clip (0 = off)".into()),
        ("FLATCORR".into(), flag(r.flat_applied), "master flat applied".into()),
        ("DARKCORR".into(), flag(r.dark_applied), "master dark applied".into()),
        ("FLATDARK".into(), flag(r.flat_dark_applied), "flat was dark-corrected (dark at the flat's exposure)".into()),
        ("ORIGFILE".into(), fits::quoted(&source.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default()), "source recording".into()),
    ];
    if let Some(c) = &s.colour {
        extra.push(("BAYERPAT".into(), fits::quoted(c.bayer.name()), "colour filter pattern of the source recording".into()));
        extra.push(("COLORTYP".into(), fits::quoted("RGB"), "three planes: red, green, blue".into()));
        extra.push(("CTYPE3".into(), fits::quoted("RGB"), "planes are R, G, B".into()));
        extra.push(("DEMOSAIC".into(), fits::quoted(crate::colour::DEMOSAIC), "each stacked frame is debayered after dark and flat".into()));
        extra.push(("WBALANCE".into(), "F".into(), "not white balanced: the sensor's own colours".into()));
        extra.push(("LUMINANC".into(), fits::quoted("(R+2G+B)/4"), "what STKLEVEL and the other STK cards measure".into()));
    }
    if let Some(d) = &s.disc {
        extra.push(("DISCX".into(), format!("{:.2}", d.x), "Sun disc centre x in this stack, pixels from 0".into()));
        extra.push(("DISCY".into(), format!("{:.2}", d.y), "Sun disc centre y in this stack, pixels from 0".into()));
        extra.push(("DISCR".into(), format!("{:.2}", d.r), "Sun disc radius, pixels".into()));
        extra.push(("DISCHOW".into(), fits::quoted(&d.how), "fitted to the edge, or recorded position".into()));
        extra.push(("DISCMASK".into(), flag(d.masked), "black disc drawn over the Sun".into()));
        if d.masked {
            extra.push(("DISCSCAL".into(), format!("{:.3}", d.scale), "black disc radius / Sun radius".into()));
        }
    }
    if let Some(m) = &s.measure {
        extra.extend(crate::measure::cards(m));
    }
    if let Some(sg) = &r.seeing {
        extra.extend(crate::seeing::cards(sg));
    }
    // DATE-OBS is the START of the first frame's exposure and DATE-END the end of the last one, both UTC. A recording from before the stamps were
    // fixed carries the moment each frame arrived, one exposure (and a readout) later: with the exposure known it is moved back, without it the
    // stamp stays as it is and the comment says so.
    let exposure_s = settings.exposure_us.filter(|e| *e > 0.0).map(|e| e / 1e6);
    let (obs, end) = time_cards(r.first_timestamp, r.last_timestamp, r.stamps_are_exposure_start, exposure_s);
    if let Some((t, how)) = obs {
        extra.push(("DATE-OBS".into(), fits::quoted(&iso_utc(t)), how.into()));
    }
    if let Some((t, how)) = end {
        extra.push(("DATE-END".into(), fits::quoted(&iso_utc(t)), how.into()));
    }
    if let Some(e) = settings.exposure_us {
        extra.push(("EXPTIME".into(), format!("{:.6}", e / 1e6), "seconds per frame".into()));
    }
    if let Some(g) = settings.gain {
        extra.push(("GAIN".into(), format!("{g}"), "camera gain".into()));
    }
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    match &s.colour {
        Some(c) => fits::write_planes(target, s.width, s.height, &[&c.planes[0], &c.planes[1], &c.planes[2]], float, &extra),
        None => fits::write(target, s.width, s.height, &s.data, float, &extra),
    }
}

#[cfg(test)]
mod time_tests {
    use super::time_cards;

    #[test]
    fn new_recordings_carry_exposure_starts_and_the_end_adds_the_exposure() {
        let (o, e) = time_cards(Some(1000.0), Some(1010.0), true, Some(0.5));
        assert_eq!((o.unwrap().0, e.unwrap().0), (1000.0, 1010.5));
        let (o, e) = time_cards(Some(1000.0), Some(1010.0), true, None);
        assert_eq!((o.unwrap().0, e.unwrap().0), (1000.0, 1010.0));
    }

    #[test]
    fn an_older_recording_is_moved_back_by_the_exposure_when_known_and_left_alone_otherwise() {
        let (o, e) = time_cards(Some(1000.5), Some(1010.5), false, Some(0.5));
        assert_eq!((o.unwrap().0, e.unwrap().0), (1000.0, 1010.5));
        let (o, _) = time_cards(Some(1000.5), Some(1010.5), false, None);
        let (t, how) = o.unwrap();
        assert_eq!(t, 1000.5);
        assert!(how.contains("exposure unknown"));
    }
}
