//! The sampling report of an optical setup (issue #182): is the camera and telescope combination under-sampled, about right or over-sampled for what is
//! imaged and the seeing there is, with suggestions that would change that. **Generous and honest, never strict**: the "about right" band is wide (1.6 to 5
//! pixels across the smallest detail the telescope and the air allow), over-sampling is described as a cost (a dimmer, smaller, noisier picture) and not a
//! fault, and nothing here blocks any control.
//!
//! The arithmetic. The smallest detail is the larger of what the telescope's own diffraction allows (a Gaussian of full width 1.03 lambda / D at 550 nm,
//! 0.117 arcsec for a metre of aperture) and what the air allows (the seeing's full width at half maximum: 1.0 arcsec on a good night, 2.0 average, 3.5 poor),
//! combined in quadrature. Short exposures and stacking (lucky imaging: every profile but `other`) beat the long-exposure seeing figure, so the seeing is
//! counted at 0.6 of it. The number that matters is `p`: how many pixels fit across that detail, `limit / scale`. Two are needed (Nyquist); the verdict:
//! under 1.6 *under-sampled*, 1.6 to 5 *about right*, 5 to 8 *a little over-sampled*, above 8 *well over-sampled*.
//!
//! Suggestions come only when they change the verdict (or let a target fit the frame): a Barlow or reducer in front of the camera (common factors), the
//! camera's binning, and, from the catalogue, cameras with another pixel size. A target that does not fit is said plainly (the Sun at the focal length of a
//! Schmidt-Cassegrain) with what would make it fit.

use serde_json::{json, Value};

/// What the report is made from.
pub struct Input {
    pub focal_mm: Option<f64>,
    pub pixel_um: Option<f64>,
    pub binning: u32,
    pub aperture_mm: Option<f64>,
    pub profile: String,
    /// The frame as set now, in pixels.
    pub frame: Option<(u32, u32)>,
    /// What the profile images: its name and its angular diameter in arcseconds.
    pub target: Option<(String, f64)>,
    /// "good", "average" or "poor".
    pub seeing: String,
    /// Cameras of the catalogue: name, pixel size in micrometres, sensor size in pixels when known.
    pub cameras: Vec<(String, f64, Option<(u32, u32)>)>,
    /// The name of the camera in use, so it is not suggested to itself.
    pub camera_name: Option<String>,
}

pub fn seeing_fwhm(choice: &str) -> Option<f64> {
    match choice {
        "good" => Some(1.0),
        "average" => Some(2.0),
        "poor" => Some(3.5),
        _ => None,
    }
}

/// Seeing is counted at this fraction of the long-exposure figure when the pictures are short exposures that are stacked.
const LUCKY: f64 = 0.6;
/// Pixels across the smallest detail: the edges of the bands.
const UNDER: f64 = 1.6;
const OVER: f64 = 5.0;
const WELL_OVER: f64 = 8.0;
/// The middle of the good band, which a suggestion aims at.
const AIM: f64 = 3.0;
/// The common Barlow and reducer factors (a factor below 1 reduces).
const FACTORS: [f64; 10] = [0.5, 0.63, 0.7, 0.8, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0];

fn scale_arcsec(pixel_um: f64, binning: u32, focal_mm: f64) -> f64 {
    206.264_8 * pixel_um * binning as f64 / focal_mm
}

fn band(p: f64) -> &'static str {
    if p < UNDER { "under" } else if p <= OVER { "good" } else if p <= WELL_OVER { "over" } else { "well_over" }
}

fn r1(v: f64) -> f64 { (v * 10.0).round() / 10.0 }
fn r2(v: f64) -> f64 { (v * 100.0).round() / 100.0 }

/// The diffraction width of the telescope in arcseconds.
fn diffraction(aperture_mm: f64) -> f64 { 0.116_85 / (aperture_mm / 1000.0) }

pub fn report(i: &Input) -> Value {
    let Some(fwhm) = seeing_fwhm(&i.seeing) else {
        return json!({ "ready": false, "message": "the seeing is good, average or poor" });
    };
    let (Some(focal), Some(pixel)) = (i.focal_mm, i.pixel_um) else {
        let mut missing = vec![];
        if i.focal_mm.is_none() { missing.push("the focal length (More, Optics)"); }
        if i.pixel_um.is_none() { missing.push("the pixel size (connect a camera, or enter it in More, Optics)"); }
        return json!({ "ready": false, "message": format!("The report needs {}.", missing.join(" and ")) });
    };
    let scale = scale_arcsec(pixel, i.binning, focal);
    let lucky = if matches!(i.profile.as_str(), "other" | "deep_sky") { 1.0 } else { LUCKY };
    let seeing_eff = fwhm * lucky;
    let diff = i.aperture_mm.map(diffraction);
    let limit = diff.map_or(seeing_eff, |d| (d * d + seeing_eff * seeing_eff).sqrt());
    let p = limit / scale;
    let verdict = band(p);
    let f_ratio = i.aperture_mm.map(|a| focal / a);

    // the frame and the target
    let fov = i.frame.map(|(w, h)| (scale * w as f64 / 60.0, scale * h as f64 / 60.0));
    let target = i.target.as_ref().map(|(name, size)| {
        let px = size / scale;
        let fits = i.frame.map(|(w, h)| px <= 0.92 * w.min(h) as f64);
        json!({ "name": name, "size_arcsec": r1(*size), "size_px": px.round(), "fits": fits })
    });
    let fits_now = target.as_ref().and_then(|t| t["fits"].as_bool());

    // what each verdict says, in words that do not scold
    let mut details: Vec<String> = vec![];
    let air = format!("On a night of {} seeing (about {} arcsec, {:.1} for short exposures that are stacked)", i.seeing, fwhm, seeing_eff);
    match diff {
        Some(d) => details.push(format!("{air}, and with the telescope's own limit of {d:.2} arcsec, the smallest detail you can hope for is about {limit:.2} arcsec. At {scale:.2} arcsec per pixel that is {p:.1} pixels across it; 2 to 3 is what the detail needs.")),
        None => details.push(format!("{air}, the smallest detail you can hope for is about {limit:.2} arcsec. At {scale:.2} arcsec per pixel that is {p:.1} pixels across it; 2 to 3 is what the detail needs. (Add the telescope's aperture to its optical setup to include the telescope's own limit.)")),
    }
    let headline = match verdict {
        "under" => "Under-sampled: the pixels are a little too big for the detail, so some of it is lost.",
        "good" => "About right: the pixels match the detail. Nothing to change.",
        "over" => "A little over-sampled: more pixels than the detail needs. Nothing is lost; each pixel gets less light, and the field is smaller.",
        _ => "Well over-sampled: the picture is far larger than its detail. Nothing is lost, but it is dim and noisy per pixel, the frames are bigger and the field is small.",
    };
    if verdict == "over" || verdict == "well_over" {
        details.push("That is fine for stacking, which brings the noise down. Binning, a reducer or a larger-pixel camera would give faster frames and a wider field with the same detail.".into());
    }
    if verdict == "under" {
        details.push("A Barlow, or a camera with smaller pixels, would show more of what the telescope and the air allow.".into());
    }
    if let (Some(a), "planet") = (i.aperture_mm, i.profile.as_str()) {
        let eff = pixel * i.binning as f64;
        let _ = a;
        details.push(format!("The rule of thumb for planets is a focal ratio of about f/{:.0} to f/{:.0} for pixels of {:.2} micrometres; you are at f/{:.1}. It is a guide: the air usually decides.", 3.0 * eff, 5.0 * eff, eff, f_ratio.unwrap_or(0.0)));
    }
    if let Some(t) = &target {
        let (name, px) = (t["name"].as_str().unwrap_or(""), t["size_px"].as_f64().unwrap_or(0.0));
        match t["fits"].as_bool() {
            Some(false) => {
                let (w, h) = i.frame.unwrap_or((0, 0));
                details.push(format!("The {name} is {px:.0} pixels across at this scale and the frame is {w} by {h}: it does not fit (the field is {:.1} by {:.1} arcminutes). A reducer, a shorter focal length or a mosaic would capture all of it.", fov.map_or(0.0, |f| f.0), fov.map_or(0.0, |f| f.1)));
            }
            Some(true) => details.push(format!("The {name} is {px:.0} pixels across and fits the frame.")),
            None => {}
        }
    }

    // suggestions: only those that change something
    let mut suggestions: Vec<Value> = vec![];
    let target_size = i.target.as_ref().map(|t| t.1);
    let wants_fit = fits_now == Some(false);
    let after = |new_scale: f64| -> (f64, &'static str, Option<bool>) {
        let np = limit / new_scale;
        let fit = target_size.zip(i.frame).map(|(s, (w, h))| s / new_scale <= 0.92 * w.min(h) as f64);
        (np, band(np), fit)
    };
    let make = |kind: &str, label: String, new_scale: f64, new_fratio: Option<f64>, note: &str| -> Value {
        let (np, nb, fit) = after(new_scale);
        json!({
            "kind": kind, "label": label, "new_scale_arcsec": r2(new_scale), "new_f_ratio": new_fratio.map(r1), "pixels_across_detail": r1(np), "verdict": nb,
            "fits": fit, "note": note,
        })
    };
    match verdict {
        "under" => {
            // the smallest Barlow that gets into the good band, and the next one up
            let mut found = 0;
            for f in FACTORS.iter().filter(|f| **f > 1.0) {
                let (np, nb, _) = after(scale / f);
                if nb == "good" && np >= 2.0 {
                    suggestions.push(make("barlow", format!("A {f}x Barlow"), scale / f, f_ratio.map(|r| r * f), "More detail on the same camera; the field gets smaller and the picture dimmer."));
                    found += 1;
                    if found == 2 { break; }
                }
            }
            for (name, px, size) in cameras_for(i, focal, limit, 2.0, OVER, 2) {
                suggestions.push(make("camera", format!("A camera with smaller pixels, like the {name} ({px:.2} micrometres)"), scale_arcsec(px, 1, focal), f_ratio, "The same telescope; check that the sensor still frames your target."));
                let _ = size;
            }
        }
        "over" | "well_over" => {
            for b in [2u32, 3, 4] {
                if b <= i.binning.max(1) { continue; }
                let ns = scale * b as f64 / i.binning.max(1) as f64;
                let (_, nb, _) = after(ns);
                if nb == "good" {
                    suggestions.push(make("binning", format!("Bin {b}x{b} in the camera"), ns, f_ratio, "No equipment to buy: the same field, faster frames, less noise per pixel, smaller files."));
                    break;
                }
            }
            let mut found = 0;
            for f in FACTORS.iter().filter(|f| **f < 1.0).rev() {
                let (np, nb, fit) = after(scale / f);
                if nb == "good" && np >= 2.0 && (!wants_fit || fit == Some(true) || *f <= 0.7) {
                    suggestions.push(make("reducer", format!("A {f}x reducer"), scale / f, f_ratio.map(|r| r * f), "A wider field and brighter pixels with the same detail."));
                    found += 1;
                    if found == 2 { break; }
                }
            }
            for (name, px, _) in cameras_for(i, focal, limit, 2.0, OVER, 2) {
                suggestions.push(make("camera", format!("A camera with larger pixels, like the {name} ({px:.2} micrometres)"), scale_arcsec(px, 1, focal), f_ratio, "The same telescope and detail, with a bigger pixel that collects more light."));
            }
        }
        _ => {
            if wants_fit {
                // the detail is right but the target does not fit: reducers that make it fit while the detail stays reasonable
                for f in FACTORS.iter().filter(|f| **f < 1.0).rev() {
                    let (np, _, fit) = after(scale / f);
                    if fit == Some(true) && np >= UNDER {
                        suggestions.push(make("reducer", format!("A {f}x reducer"), scale / f, f_ratio.map(|r| r * f), "The whole disc in the frame, with the detail still about right."));
                        break;
                    }
                }
                if suggestions.is_empty() {
                    if let Some(f) = FACTORS.iter().filter(|f| **f < 1.0).fold(None::<f64>, |m, f| Some(m.map_or(*f, |x: f64| x.min(*f)))) {
                        suggestions.push(make("reducer", format!("The strongest common reducer, {f}x"), scale / f, f_ratio.map(|r| r * f), "It still will not hold the whole disc at this focal length: capture it in pieces (a mosaic) or use a shorter telescope."));
                    }
                }
            }
        }
    }
    if suggestions.is_empty() && verdict == "good" && fits_now != Some(false) {
        details.push("Nothing to change.".into());
    }

    json!({
        "ready": true,
        "scale_arcsec_per_px": r2(scale),
        "focal_mm": r1(focal),
        "f_ratio": f_ratio.map(r1),
        "aperture_mm": i.aperture_mm,
        "pixel_um": r2(pixel * i.binning as f64),
        "seeing": { "choice": i.seeing, "fwhm_arcsec": fwhm, "counted_arcsec": r2(seeing_eff), "stacked_short_exposures": lucky < 1.0 },
        "telescope_limit_arcsec": diff.map(r2),
        "detail_arcsec": r2(limit),
        "pixels_across_detail": r1(p),
        "verdict": verdict,
        "headline": headline,
        "details": details,
        "field_of_view_arcmin": fov.map(|f| [r1(f.0), r1(f.1)]),
        "target": target,
        "suggestions": suggestions,
        "needs_aperture": i.aperture_mm.is_none(),
    })
}

/// The cameras of the vendor catalogue with their pixel size and sensor size, for the suggestions.
pub fn catalogue_cameras() -> Vec<(String, f64, Option<(u32, u32)>)> {
    let c: Value = serde_json::from_str(include_str!("../data/catalog.json")).unwrap_or(Value::Null);
    c["cameras"].as_array().map(|a| a.iter().filter_map(|m| {
        let name = m["model"].as_str().or_else(|| m["match"].as_str())?.to_string();
        let px = m["pixel_um"].as_f64()?;
        let size = m["resolution"].as_str().and_then(|r| {
            let (w, h) = r.split_once('x')?;
            Some((w.trim().parse().ok()?, h.trim().split_whitespace().next()?.parse().ok()?))
        });
        Some((name, px, size))
    }).collect()).unwrap_or_default()
}

/// Up to `n` catalogue cameras (other than the one in use) whose pixel size would put the telescope's detail between `lo` and `hi` pixels, nearest the aim first.
fn cameras_for(i: &Input, focal: f64, limit: f64, lo: f64, hi: f64, n: usize) -> Vec<(String, f64, Option<(u32, u32)>)> {
    let mut c: Vec<(f64, (String, f64, Option<(u32, u32)>))> = i.cameras.iter()
        .filter(|(name, px, _)| Some(name) != i.camera_name.as_ref() && (*px * 100.0).round() != (i.pixel_um.unwrap_or(0.0) * 100.0).round())
        .filter_map(|(name, px, sz)| {
            let np = limit / scale_arcsec(*px, 1, focal);
            (np >= lo && np <= hi).then(|| ((np - AIM).abs(), (name.clone(), *px, *sz)))
        })
        .collect();
    c.sort_by(|a, b| a.0.total_cmp(&b.0));
    c.into_iter().take(n).map(|(_, x)| x).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(focal: f64, pixel: f64, aperture: Option<f64>, profile: &str, seeing: &str) -> Input {
        Input { focal_mm: Some(focal), pixel_um: Some(pixel), binning: 1, aperture_mm: aperture, profile: profile.into(), frame: Some((3008, 3008)), target: None, seeing: seeing.into(), cameras: vec![], camera_name: None }
    }

    #[test]
    fn a_c11_at_its_native_focal_length_with_an_asi533_is_about_right_on_an_average_night() {
        let r = report(&input(2800.0, 3.76, Some(280.0), "planet", "average"));
        assert_eq!(r["ready"], true);
        assert!((r["scale_arcsec_per_px"].as_f64().unwrap() - 0.28).abs() < 0.01, "{r}");
        assert_eq!(r["f_ratio"], 10.0);
        // diffraction 0.417 and 2.0 x 0.6 = 1.2 in quadrature: 1.27 arcsec, 4.6 pixels across it
        assert!((r["detail_arcsec"].as_f64().unwrap() - 1.27).abs() < 0.02, "{r}");
        assert_eq!(r["verdict"], "good", "{r}");
        assert!(r["suggestions"].as_array().unwrap().is_empty(), "nothing to change when it is about right: {r}");
        assert!(r["details"].to_string().contains("Nothing to change"));
        // the planets' rule of thumb is a second opinion, said as a range
        assert!(r["details"].to_string().contains("f/11 to f/19"), "{}", r["details"]);
    }

    #[test]
    fn poor_seeing_makes_the_same_setup_over_sampled_and_binning_is_the_cheap_fix() {
        let r = report(&input(2800.0, 3.76, Some(280.0), "planet", "poor"));
        assert_eq!(r["verdict"], "over", "{r}");
        let s = r["suggestions"].as_array().unwrap();
        assert!(s.iter().any(|x| x["kind"] == "binning" && x["verdict"] == "good"), "{r}");
        assert!(r["headline"].as_str().unwrap().contains("Nothing is lost"), "over-sampling is a cost, not a fault");
        // good seeing the other way: 0.6 arcsec counted, 0.73 with the telescope, 2.6 pixels: still fine
        assert_eq!(report(&input(2800.0, 3.76, Some(280.0), "planet", "good"))["verdict"], "good");
    }

    #[test]
    fn a_short_focal_length_is_under_sampled_and_a_barlow_that_gets_into_the_band_is_suggested() {
        let r = report(&input(400.0, 3.76, Some(150.0), "planet", "average"));
        assert_eq!(r["verdict"], "under", "{r}");
        let s = r["suggestions"].as_array().unwrap();
        let barlows: Vec<f64> = s.iter().filter(|x| x["kind"] == "barlow").map(|x| x["label"].as_str().unwrap().trim_start_matches("A ").split('x').next().unwrap().parse().unwrap()).collect();
        assert!(!barlows.is_empty() && barlows.iter().all(|f| *f >= 2.5), "{barlows:?} {r}");
        assert!(s.iter().all(|x| x["verdict"] == "good"), "every suggestion lands in the good band: {r}");
    }

    #[test]
    fn a_sun_that_does_not_fit_is_said_plainly_with_what_would_help() {
        let mut i = input(2800.0, 3.76, Some(280.0), "sun_white", "average");
        i.target = Some(("Sun".into(), 1920.0));
        let r = report(&i);
        assert_eq!(r["target"]["fits"], false, "{r}");
        assert!(r["details"].to_string().contains("does not fit"), "{}", r["details"]);
        let s = r["suggestions"].as_array().unwrap();
        assert!(s.iter().any(|x| x["kind"] == "reducer"), "a reducer is the suggestion: {r}");
        // at 700 mm (a small refractor) the Sun fits
        let mut j = input(700.0, 3.76, Some(100.0), "sun_ha", "average");
        j.target = Some(("Sun".into(), 1920.0));
        assert_eq!(report(&j)["target"]["fits"], true);
    }

    #[test]
    fn without_an_aperture_the_report_still_runs_on_the_seeing_and_says_what_to_add() {
        let r = report(&input(2800.0, 3.76, None, "moon", "average"));
        assert_eq!(r["ready"], true);
        assert!(r["telescope_limit_arcsec"].is_null() && r["needs_aperture"] == true);
        assert!(r["details"].to_string().contains("aperture"));
        assert!((r["detail_arcsec"].as_f64().unwrap() - 1.2).abs() < 0.01);
    }

    #[test]
    fn missing_inputs_are_named_and_a_bad_seeing_choice_is_refused() {
        let mut i = input(2800.0, 3.76, None, "sun_ha", "average");
        i.focal_mm = None; i.pixel_um = None;
        let r = report(&i);
        assert_eq!(r["ready"], false);
        assert!(r["message"].as_str().unwrap().contains("focal length") && r["message"].as_str().unwrap().contains("pixel size"));
        assert_eq!(report(&input(2800.0, 3.76, None, "sun_ha", "terrible"))["ready"], false);
    }

    #[test]
    fn the_catalogue_gives_cameras_with_pixel_and_sensor_sizes() {
        let c = catalogue_cameras();
        assert!(c.len() > 10, "{}", c.len());
        let a = c.iter().find(|x| x.0.contains("Apollo-M MINI")).expect("the Apollo-M MINI is in the catalogue");
        assert_eq!((a.1, a.2), (4.5, Some((1944, 1472))));
    }

    #[test]
    fn binning_counts_in_the_scale_and_the_catalogue_offers_other_cameras() {
        let mut i = input(2800.0, 3.76, Some(280.0), "planet", "good");
        i.binning = 2;
        // 0.55 arcsec per pixel against 0.73 arcsec of detail: 1.3 pixels, under-sampled by binning
        let r = report(&i);
        assert_eq!(r["verdict"], "under", "{r}");
        i.binning = 1;
        i.seeing = "poor".into();
        i.cameras = vec![("Big pixels".into(), 9.0, Some((1280, 960))), ("Same".into(), 3.76, None), ("Tiny".into(), 2.0, None)];
        i.camera_name = Some("In use".into());
        let r = report(&i);
        let cams: Vec<&str> = r["suggestions"].as_array().unwrap().iter().filter(|x| x["kind"] == "camera").map(|x| x["label"].as_str().unwrap()).collect();
        assert_eq!(cams.len(), 1, "only a camera that puts the detail in the good band, and not the same pixel size: {cams:?}");
        assert!(cams[0].contains("Big pixels"), "{cams:?}");
    }
}
