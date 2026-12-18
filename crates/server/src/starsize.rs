//! The size of the stars in the picture on the screen, as a number to focus by: `GET /api/focus/star-size`.
//!
//! The measure is [`crate::starhfr`] (the median over the isolated, unclipped stars; hot pixels, saturated stars and blends are left out; a colour mosaic
//! is binned 2x2 first). It reads the engine's latest picture (a still's in Still mode, the live view's otherwise) through `Command::LastFrame` and
//! measures it here, on a blocking thread, so the engine's own thread (the guider, the tracker) is never held. It answers what it finds: with no stars
//! it says so and gives no number. It moves nothing and the profile does not matter to it (ADR 0021: the screen greys the readout where the picture
//! has no stars, the API refuses nothing).

use crate::api::{error_body, AppState};
use crate::engine::Command;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_core::{Frame, PixelFormat};

fn to_f32(f: &Frame) -> Vec<f32> {
    let n = f.width as usize * f.height as usize;
    match f.format {
        PixelFormat::Mono16 => (0..n).map(|i| u16::from_le_bytes([f.data[2 * i], f.data[2 * i + 1]]) as f32).collect(),
        PixelFormat::Mono8 => f.data[..n].iter().map(|&v| v as f32).collect(),
    }
}

/// What a picture says about its stars, as the route answers it. `scale` is the arcseconds per pixel of the picture as it is (None: not known).
pub fn measure(f: &Frame, scale: Option<f64>) -> Value {
    if f.data.len() < f.width as usize * f.height as usize * f.format.bytes_per_pixel() { return no_stars("starsize.no_stars", 0) }
    let (px, w, h) = (to_f32(f), f.width as usize, f.height as usize);
    let (px, w, h, k) = if f.bayer.is_some() { let (p, bw, bh) = crate::starhfr::bin2(&px, w, h); (p, bw, bh, 2.0) } else { (px, w, h, 1.0) };
    let (r, clipped) = crate::starhfr::survey(&px, w, h, None);
    match r {
        Some(r) => {
            let (hfr, fwhm) = (r.hfr_px * k, r.fwhm_px * k);
            let r2 = |v: f64| (v * 100.0).round() / 100.0;
            let mut v = json!({ "measured": true, "stars": r.stars, "clipped": r.clipped, "hfr_px": r2(hfr), "fwhm_px": r2(fwhm) });
            if let Some(s) = scale.filter(|s| *s > 0.0) { v["hfr_arcsec"] = json!(r2(hfr * s)); v["fwhm_arcsec"] = json!(r2(fwhm * s)); }
            v
        }
        // most of what was found is clipped: the number would be a lie, and the cure is a shorter exposure, not a longer one
        None if clipped >= 4 => no_stars("starsize.all_clipped", clipped),
        None => no_stars("starsize.no_stars", clipped),
    }
}

fn no_stars(key: &str, clipped: usize) -> Value {
    json!({ "measured": false, "stars": 0, "clipped": clipped, "reason": key.trim_start_matches("starsize."), "message": crate::msg::keyed(key, &[]), "message_key": key })
}

/// `GET /api/focus/star-size`: the half-flux radius and FWHM of the stars in the latest picture (median over the stars, with their count).
pub async fn get(State(st): State<AppState>) -> Response {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Err(e) = st.engine.call(Command::LastFrame(tx)).await { return (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response() }
    let Ok(frame) = rx.try_recv() else { return (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body("the picture was not handed over"))).into_response() };
    let scale = st.engine.status_now().optics.scale_arcsec_per_px;
    match tokio::task::spawn_blocking(move || { let seq = frame.seq; let mut v = measure(&frame, scale); v["picture_seq"] = json!(seq); v }).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(error_body(&e.to_string()))).into_response(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sim_frame(scene: f64, defocus_steps: u32) -> Frame {
        if scene == 4.0 { return skyctl_camera::simulator::star_field_frame(defocus_steps as f64 / 40.0) }
        use skyctl_camera::simulator::SimulatorDriver;
        use skyctl_core::{Camera, CameraDriver, sim::SimSky};
        let d = SimulatorDriver::new(SimSky::new());
        let mut cam = d.open("sim0").unwrap();
        cam.set_control("sim_scene", scene).unwrap();
        cam.set_control(skyctl_core::camera::CTRL_EXPOSURE_US, 1_000_000.0).unwrap();
        cam.capture(std::time::Duration::from_secs(5)).unwrap()
    }

    #[test]
    fn the_simulated_star_field_measures_its_known_size_and_a_defocused_one_larger() {
        // sigma 1.8 at focus: HFR 1.2533 * 1.8 = 2.26 px, FWHM 2.355 * 1.8 = 4.2 px
        let sharp = measure(&sim_frame(4.0, 0), Some(2.0));
        assert_eq!(sharp["measured"], true, "{sharp}");
        let (h, fw) = (sharp["hfr_px"].as_f64().unwrap(), sharp["fwhm_px"].as_f64().unwrap());
        // the faint stars read a little large (noise counted inside the measuring radius), so the bounds are wide: the minimum of the curve is what matters
        assert!(h > 2.0 && h < 3.2, "HFR {h}");
        assert!(fw > 3.3 && fw < 5.8, "FWHM {fw}");
        assert!(sharp["stars"].as_u64().unwrap() >= 30, "{sharp}");
        assert!((sharp["hfr_arcsec"].as_f64().unwrap() - 2.0 * h).abs() < 0.02);
        // 300 steps out: sigma = hypot(1.8, 0.45 * 7.5) = 3.82, HFR 4.79
        let soft = measure(&sim_frame(4.0, 300), None);
        let hs = soft["hfr_px"].as_f64().unwrap();
        // faint wide stars read a little large (noise inside the measuring radius), but the order and the rough size hold
        assert!(hs > 1.8 * h && hs < 9.0, "HFR {hs} against {h}");
        assert!(soft.get("hfr_arcsec").is_none());
    }

    #[test]
    fn a_picture_with_no_stars_says_so_and_gives_no_number() {
        for scene in [0.0, 1.0] {
            let v = measure(&sim_frame(scene, 0), None);
            assert_eq!(v["measured"], false, "scene {scene}: {v}");
            assert!(v.get("hfr_px").is_none() && v["message_key"].is_string(), "{v}");
        }
    }

    #[test]
    fn clipped_stars_are_counted_not_measured() {
        // a field whose stars are all flat-topped at full scale
        let mut f = sim_frame(4.0, 0);
        for i in 0..(f.width * f.height) as usize {
            let v = u16::from_le_bytes([f.data[2 * i], f.data[2 * i + 1]]);
            if v > 12_000 { f.data[2 * i..2 * i + 2].copy_from_slice(&65535u16.to_le_bytes()); }
        }
        let v = measure(&f, None);
        assert_eq!(v["measured"], false, "{v}");
        assert_eq!(v["reason"], "all_clipped", "{v}");
    }
}
