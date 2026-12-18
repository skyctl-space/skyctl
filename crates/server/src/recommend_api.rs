//! The routes of the recommended-settings helper for a planet (issue #680): `GET /api/helper/planet` (arithmetic from the status, no side effect) and
//! `POST /api/helper/planet/test` (a few test frames: it sets the exposure and the gain by turns, reads the disc, and puts both back).
//!
//! It sits in the HTTP layer and uses only what the engine already offers (`SetControl`, `DebugSnapshot`), because the engine is frozen for features
//! (ADR 0068): no engine file is touched. **It only proposes**: the page applies a proposal with the ordinary routes (`PUT /api/camera/roi`,
//! `PUT /api/camera/control`) when the person presses a button, and nothing here starts a recording.
//!
//! The test frames are the engine's debug snapshots (the raw frame as a PNG in the log folder), read back and deleted at once; the disc is found by
//! the planet locator (`skyctl_tracking::locate_planet`) in each of them, the level is read on it (`recommend::disc_level`).

use crate::api::{error_body, AppState};
use crate::engine::Command;
use crate::msg::{msg, Msg};
use crate::recommend::*;
use crate::status::Status;
use axum::extract::State;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde::Deserialize;
use serde_json::{json, Value};
use skyctl_core::camera::CTRL_EXPOSURE_US;
use skyctl_core::{Frame, PixelFormat, Roi};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static RUNNING: AtomicBool = AtomicBool::new(false);
/// The person pressed Stop: the measurement ends at its next check and puts the exposure and gain back.
static STOP: AtomicBool = AtomicBool::new(false);
/// Where a running measurement is, for the card: `(step, done, of)`.
static PROGRESS: std::sync::Mutex<Option<(&'static str, usize, usize)>> = std::sync::Mutex::new(None);

fn progress(step: &'static str, done: usize, of: usize) { *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = Some((step, done, of)); }

/// The longest a measurement takes to settle after a change (frames of the new setting must arrive).
const SETTLE_RATE: Duration = Duration::from_millis(3500);
const SETTLE_LEVEL: Duration = Duration::from_millis(1600);
const SETTLE_FRAMES: u64 = 4;
const POLL: Duration = Duration::from_millis(100);

fn s1(v: f64) -> String { let r = (v * 10.0).round() / 10.0; if r.fract() == 0.0 { format!("{}", r as i64) } else { format!("{r}") } }
fn s0(v: f64) -> String { format!("{}", v.round() as i64) }
fn ms(us: f64) -> String { s1(us / 1000.0) }

// ---- what the proposal is made from --------------------------------------------------------------------------------------------------------

struct Ctl { exposure_us: f64, gain: f64, lim: Limits }

fn controls(s: &Status) -> Option<Ctl> {
    let c = s.camera.as_ref()?;
    let e = c.controls.iter().find(|x| x.id == CTRL_EXPOSURE_US)?;
    let g = c.controls.iter().find(|x| x.id == "gain");
    Some(Ctl { exposure_us: e.value, gain: g.map_or(0.0, |g| g.value), lim: Limits { exposure_min_us: e.min, exposure_max_us: e.max, gain_min: g.map_or(0.0, |g| g.min), gain_max: g.map_or(0.0, |g| g.max) } })
}

fn disc_of(s: &Status) -> Option<(f64, f64, f64)> {
    s.sun.as_ref().filter(|d| d.radius > 1.0).map(|d| (d.pos.x, d.pos.y, d.radius))
}

/// What a test measured, for the proposal.
#[derive(Default)]
struct Tested {
    rate: Option<(Vec<(f64, f64)>, Knee)>,
    level: Option<LevelOutcome>,
    target: f64,
}

fn region_json(s: &Status) -> (Option<RegionOut>, Option<Msg>) {
    let (Some(roi), Some(cam)) = (s.roi.as_ref(), s.camera.as_ref()) else { return (None, Some(msg("helper.error.no_camera", &[]))) };
    let Some((x, y, r)) = disc_of(s) else { return (None, Some(msg("helper.error.no_disc", &[]))) };
    let out = region(&RegionIn { disc_x: x, disc_y: y, disc_radius_px: r, binning: cam.binning.max(1), roi: Roi { x: roi.x, y: roi.y, width: roi.width, height: roi.height }, sensor: (roi.sensor_width, roi.sensor_height), limits: roi.limits });
    match out { Ok(o) => (Some(o), None), Err(_) => (None, Some(msg("helper.error.no_disc", &[]))) }
}

fn roi_json(r: &Roi) -> Value { json!({ "x": r.x, "y": r.y, "width": r.width, "height": r.height }) }

/// The whole proposal as the page reads it.
fn proposal(s: &Status, aperture_mm: Option<f64>, disk_free: Option<(u64, u64)>, t: Option<&Tested>) -> Value {
    let applies = s.profile == "planet";
    let cam = s.camera.as_ref();
    let ctl = controls(s);
    let (reg, reg_blocked) = region_json(s);
    let disc = disc_of(s).map(|(x, y, r)| json!({ "x": x, "y": y, "radius_px": r, "diameter_px": 2.0 * r, "diameter_arcsec": s.optics.scale_arcsec_per_px.map(|sc| 2.0 * r * sc) }));
    let blocked: Option<Msg> = if cam.is_none() { Some(msg("helper.error.no_camera", &[])) } else { reg_blocked.clone() };

    let region_v = reg.as_ref().map(|r| {
        let mut reasons = vec![msg("helper.region.reason", &[("disc_px", s0(r.disc_px)), ("width", r.frame_w.to_string()), ("height", r.frame_h.to_string())])];
        if r.whole_sensor { reasons.push(msg("helper.region.whole_sensor", &[])); }
        if r.same_as_now { reasons.push(msg("helper.region.same", &[])); }
        json!({ "roi": roi_json(&r.roi), "frame_width": r.frame_w, "frame_height": r.frame_h, "disc_px": r.disc_px, "whole_sensor": r.whole_sensor, "same_as_now": r.same_as_now, "reasons": reasons })
    });

    let rate_v = t.and_then(|t| t.rate.as_ref()).map(|(samples, k)| {
        let reason = if k.fell { msg("helper.rate.reason", &[("max_fps", s0(k.max_fps)), ("fps_at_knee", s0(k.fps_at_knee)), ("exposure_ms", ms(k.exposure_us))]) }
            else { msg("helper.rate.no_fall", &[("exposure_ms", ms(k.exposure_us)), ("fps", s0(k.max_fps))]) };
        // the rate the exposure alone would allow is 1 / exposure: a camera that is far under it at the shortest exposure is limited by its link or its readout
        let (e0, f0) = samples.first().copied().unwrap_or((1.0, 0.0));
        let link_limited = f0 > 0.0 && f0 < 0.7 * 1e6 / e0;
        let mut reasons = vec![reason];
        let mut suggest = Value::Null;
        if link_limited {
            let (cw, ch) = cam.map_or((0.0, 0.0), |c| (c.width as f64, c.height as f64));
            let (nw, nh) = (320.0_f64, 240.0_f64);
            if cw * ch > nw * nh * 1.5 {
                let est = (k.max_fps * cw * ch / (nw * nh)).min(1e6 / e0);
                suggest = json!({ "width": 320, "height": 240, "est_fps": est.round() });
                reasons = vec![msg("helper.rate.link_limited", &[("max_fps", s0(k.max_fps)), ("exposure_ms", ms(e0)), ("width", "320".into()), ("height", "240".into()), ("est_fps", s0(est))])];
            } else {
                reasons = vec![msg("helper.rate.link_limited_small", &[("max_fps", s0(k.max_fps)), ("exposure_ms", ms(e0))])];
            }
        }
        json!({ "link_limited": link_limited, "suggest_region": suggest, "samples": samples.iter().map(|(e, f)| json!({ "exposure_us": e, "fps": f })).collect::<Vec<_>>(), "exposure_us": k.exposure_us, "max_fps": k.max_fps, "fps_at_knee": k.fps_at_knee, "fell": k.fell, "reasons": reasons })
    });

    // what the proposal sets
    let (mut p_exp, mut p_gain) = (None, None);
    let mut fps_est: Option<f64> = cam.map(|c| c.fps).filter(|f| *f > 1.0);
    let level_v = t.and_then(|t| t.level.as_ref().map(|o| (t, o))).map(|(t, o)| {
        p_exp = Some(o.exposure_us);
        p_gain = Some(o.gain);
        let m = o.measured;
        let mut reasons = vec![];
        if let Some(m) = m {
            reasons.push(msg("helper.level.reason", &[("exposure_ms", ms(o.exposure_us)), ("gain", s0(o.gain)), ("level", s0(m.level * 100.0)), ("target", s0(t.target * 100.0)), ("saturated", s1(m.saturated * 100.0))]));
        }
        let knee_fps = t.rate.as_ref().map(|(_, k)| k.max_fps);
        match o.end {
            LevelEnd::LongerExposure => reasons.push(msg("helper.level.longer", &[("fps", s0(knee_fps.unwrap_or(0.0).min(1e6 / o.exposure_us)))])),
            LevelEnd::ShorterExposure => reasons.push(msg("helper.level.shorter", &[])),
            LevelEnd::AtLimit => reasons.push(msg("helper.level.at_limit", &[])),
            LevelEnd::Closest => reasons.push(msg("helper.level.closest", &[("count", o.history.len().to_string())])),
            LevelEnd::OnTarget => {}
        }
        json!({ "exposure_us": o.exposure_us, "gain": o.gain, "level": m.map(|m| m.level), "saturated": m.map(|m| m.saturated), "target": t.target,
                "on_target": m.is_some_and(|m| (m.level - t.target).abs() <= LEVEL_TOLERANCE && m.saturated <= MAX_SATURATED), "end": format!("{:?}", o.end),
                "measures": o.history.iter().map(|h| json!({ "exposure_us": h.exposure_us, "gain": h.gain, "level": h.level, "saturated": h.saturated })).collect::<Vec<_>>(), "reasons": reasons })
    });
    // the frame rate the recording will have: the camera's own at the proposed exposure
    if let Some(t) = t {
        if let Some((_, k)) = &t.rate {
            let e = p_exp.unwrap_or(k.exposure_us);
            fps_est = Some(if e <= k.exposure_us * 1.001 { k.fps_at_knee } else { k.max_fps.min(1e6 / e) });
        }
    }

    // the recording
    let (fw, fh) = match (&reg, cam) { (Some(r), _) => (r.frame_w, r.frame_h), (None, Some(c)) => (c.width, c.height), _ => (0, 0) };
    let bytes_px: u64 = if cam.is_some_and(|c| c.bits > 8) { 2 } else { 1 };
    let frame_bytes = fw as u64 * fh as u64 * bytes_px;
    let mode = s.after_burst.mode.as_str();
    let stacks = mode != "video";
    let writes_video = mode != "stack_only";
    let scale = s.optics.scale_arcsec_per_px;
    let radius_arcsec = s.optics.target_radius_arcsec;
    let planet = s.target.as_ref().map(|x| x.id.to_string());
    let ram = s.memory.buffer_ceiling_mb;
    let disk_usable = disk_free.map(|(free, reserve)| free.saturating_sub(reserve));
    let length_v = match (fps_est, frame_bytes) {
        (Some(fps), fb) if fb > 0 => {
            let li = LengthIn { planet: planet.clone().filter(|_| applies || s.target.is_some()), radius_arcsec, detail_arcsec: detail_arcsec(aperture_mm, scale), fps, frame_bytes: fb, ram_bytes: ram.map(|m| m * 1024 * 1024), needs_two_bursts: stacks, disk_bytes: if writes_video { disk_usable } else { None } };
            let l = recording_length(&li);
            let mut reasons = vec![];
            match (&l.rotation_s, l.motion_arcsec_per_min, &s.target, li.detail_arcsec) {
                (Some((a, b)), Some(m), Some(tg), Some(d)) => reasons.push(msg("helper.length.rotation", &[("planet", tg.name.to_string()), ("motion", format!("{:.2}", m)), ("detail", format!("{d:.1}")), ("recommended", s0(*a)), ("longest", s0(*b))])),
                _ => reasons.push(msg("helper.length.no_rotation", &[("recommended", s0(l.recommended_s))])),
            }
            if aperture_mm.is_none() { reasons.push(msg("helper.length.no_aperture", &[])); }
            let rate_mb = fps * fb as f64 / 1e6;
            if let (Some(r), Some(mb)) = (l.ram_s, ram) {
                let frames = ((mb * 1024 * 1024) / fb.max(1)).to_string();
                if stacks && l.limit == "ram" { reasons.push(msg("helper.length.limit_ram_two", &[("buffer_mb", mb.to_string()), ("frames", frames), ("width", fw.to_string()), ("height", fh.to_string()), ("seconds", s0(r)), ("fps", s0(fps)), ("one_seconds", s0(r * 2.0))])); }
                else if l.limit == "ram" { reasons.push(msg("helper.length.limit_ram_one", &[("buffer_mb", mb.to_string()), ("frames", frames), ("width", fw.to_string()), ("height", fh.to_string()), ("seconds", s0(r)), ("fps", s0(fps))])); }
            }
            if l.limit == "disk" { reasons.push(msg("helper.length.limit_disk", &[("seconds", s0(l.disk_s.unwrap_or(0.0))), ("fps", s0(fps)), ("rate", s1(rate_mb))])); }
            if let Some(speed) = s.capture.drive_mb_s.filter(|v| *v > 0.0 && writes_video && rate_mb > 0.8 * *v) { reasons.push(msg("helper.length.drive_slow", &[("rate", s1(rate_mb)), ("speed", s0(speed))])); }
            Some(json!({ "recommended_s": l.recommended_s, "longest_s": l.longest_s, "limit": l.limit, "frames": l.frames, "bytes": l.bytes, "fps": fps, "frame_bytes": fb,
                         "motion_arcsec_per_min": l.motion_arcsec_per_min, "detail_arcsec": li.detail_arcsec, "ram_s": l.ram_s, "disk_s": l.disk_s, "stacks_from_memory": stacks,
                         "reasons": reasons, "measured_fps": t.is_some_and(|t| t.rate.is_some()) }))
        }
        _ => None,
    };
    let length_note = if length_v.is_none() && blocked.is_none() { Some(msg("helper.length.no_fps", &[])) } else { None };

    let apply = (reg.is_some() || p_exp.is_some()).then(|| json!({
        "region": reg.as_ref().filter(|r| !r.same_as_now).map(|r| roi_json(&r.roi)),
        "exposure_us": p_exp, "gain": p_gain }));
    json!({
        "applies": applies,
        "blocked": blocked,
        "recording": s.capture.state != "idle",
        "disc": disc,
        "planet": s.target.as_ref().map(|t| json!({ "id": t.id, "name": t.name, "radius_arcsec": radius_arcsec })),
        "now": ctl.as_ref().map(|c| json!({ "exposure_us": c.exposure_us, "gain": c.gain, "fps": cam.map(|c| c.fps), "width": cam.map(|c| c.width), "height": cam.map(|c| c.height) })),
        "region": region_v, "frame_rate": rate_v, "level": level_v, "length": length_v, "length_note": length_note, "apply": apply,
        "target_level": t.map_or(TARGET_LEVEL, |t| t.target),
    })
}

async fn aperture(st: &AppState) -> Option<f64> {
    let v = st.engine.call(Command::ListSetups).await.ok()?;
    let active = v["active"].as_str()?;
    v["setups"].as_array()?.iter().find(|s| s["name"].as_str() == Some(active))?["aperture_mm"].as_f64()
}

fn disk_space(st: &AppState) -> Option<(u64, u64)> {
    let i = st.storage.info();
    i.free.map(|f| (f, if i.internal { i.reserve_bytes } else { 0 }))
}

/// `GET /api/helper/planet`: the region and the recording length from what the status says now. No side effect.
pub async fn get_route(State(st): State<AppState>) -> Json<Value> {
    let s = st.engine.status_now();
    let ap = aperture(&st).await;
    let mut v = proposal(&s, ap, disk_space(&st), None);
    v["test"] = test_json();
    Json(v)
}

fn test_json() -> Value {
    let p = *PROGRESS.lock().unwrap_or_else(|e| e.into_inner());
    json!({ "running": RUNNING.load(Ordering::SeqCst), "step": p.map(|p| p.0), "done": p.map(|p| p.1), "of": p.map(|p| p.2) })
}

/// `POST /api/helper/planet/stop`: ends a running measurement at its next check; the exposure and gain are put back. Nothing when none runs.
pub async fn stop_route() -> Json<Value> {
    let running = RUNNING.load(Ordering::SeqCst);
    if running { STOP.store(true, Ordering::SeqCst); }
    Json(json!({ "stopping": running }))
}

// ---- the test ---------------------------------------------------------------------------------------------------------------------------

#[derive(Deserialize, Default)]
#[serde(default)]
pub struct TestBody {
    /// Which parts to run: `rate`, `level` (default both).
    steps: Option<Vec<String>>,
    /// The level the disc should have, percent of full scale (30 to 95, default 70).
    target_percent: Option<f64>,
}

fn refuse(code: StatusCode, m: Msg) -> Response {
    let mut b = error_body(&m.text);
    b["key"] = json!(m.key);
    b["params"] = Value::Object(m.params);
    (code, Json(b)).into_response()
}

fn busy_check(st: &AppState) -> Result<(), Msg> {
    let s = st.engine.status_now();
    if s.camera.is_none() { return Err(msg("helper.error.no_camera", &[])); }
    if s.camera.as_ref().is_some_and(|c| c.manual_exposure) { return Err(msg("helper.error.still", &[])); }
    if s.capture.state != "idle" || s.capture.calibration.is_some() { return Err(msg("helper.error.busy_recording", &[])); }
    Ok(())
}

fn frames_now(st: &AppState) -> u64 { st.engine.status.borrow().camera.as_ref().map_or(0, |c| c.frames) }

/// Waits until `min` has passed and `frames` new frames arrived since the call (but not for ever), and stops at once if a recording starts.
async fn settle(st: &AppState, min: Duration, frames: u64) -> Result<(), Msg> {
    let (t0, f0) = (Instant::now(), frames_now(st));
    loop {
        if STOP.load(Ordering::SeqCst) { return Err(msg("helper.error.stopped_by_you", &[])); }
        busy_check(st).map_err(|_| msg("helper.error.stopped", &[]))?;
        let el = t0.elapsed();
        if el >= min && frames_now(st) >= f0 + frames { return Ok(()); }
        if el > min + Duration::from_secs(8) { return Ok(()); }
        tokio::time::sleep(POLL).await;
    }
}

async fn set(st: &AppState, id: &str, v: f64) -> Result<(), Msg> {
    st.engine.call(Command::SetControl { id: id.into(), value: v }).await.map(|_| ()).map_err(|e| msg("helper.error.control", &[("why", e)]))
}

/// A raw frame from the camera: the engine's snapshot, read back and deleted.
async fn grab(st: &AppState) -> Result<Frame, Msg> {
    let r = st.engine.call(Command::DebugSnapshot).await.map_err(|e| msg("helper.error.snapshot", &[("why", e)]))?;
    let rel = r["png"].as_str().unwrap_or("").trim_start_matches("/files/").to_string();
    if rel.is_empty() { return Err(msg("helper.error.snapshot", &[("why", "no file".into())])); }
    let path = st.storage.dir().join(&rel);
    let p2 = path.clone();
    let out = tokio::task::spawn_blocking(move || decode_png(&p2)).await.map_err(|e| msg("helper.error.snapshot", &[("why", e.to_string())]))?;
    let _ = std::fs::remove_file(&path);
    let _ = std::fs::remove_file(path.with_extension("json"));
    out.map_err(|e| msg("helper.error.snapshot", &[("why", e)]))
}

fn decode_png(path: &std::path::Path) -> Result<Frame, String> {
    let f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let mut dec = png::Decoder::new(std::io::BufReader::new(f));
    dec.set_transformations(png::Transformations::IDENTITY);
    let mut rd = dec.read_info().map_err(|e| e.to_string())?;
    let mut buf = vec![0u8; rd.output_buffer_size()];
    let info = rd.next_frame(&mut buf).map_err(|e| e.to_string())?;
    buf.truncate(info.buffer_size());
    if info.color_type != png::ColorType::Grayscale { return Err("not a grey picture".into()); }
    match info.bit_depth {
        png::BitDepth::Eight => Ok(Frame::new(info.width, info.height, PixelFormat::Mono8, buf)),
        png::BitDepth::Sixteen => {
            let le: Vec<u8> = buf.chunks_exact(2).flat_map(|c| [c[1], c[0]]).collect();
            Ok(Frame::new(info.width, info.height, PixelFormat::Mono16, le))
        }
        _ => Err("unsupported depth".into()),
    }
}

async fn measure_disc(st: &AppState, exposure_us: f64, gain: f64) -> Result<Obs, Msg> {
    set(st, CTRL_EXPOSURE_US, exposure_us).await?;
    set(st, "gain", gain).await?;
    settle(st, SETTLE_LEVEL.max(Duration::from_secs_f64(exposure_us * 1e-6 * 6.0)), SETTLE_FRAMES).await?;
    // three tries: a frame in which the planet finder sees nothing (a cloud, the seeing) is not the end of the measurement
    for _ in 0..3 {
        let f = grab(st).await?;
        let found = skyctl_tracking::locate_planet(&f, None).and_then(|loc| disc_level(&f, loc.pos.x, loc.pos.y, loc.radius));
        if let Some(l) = found { return Ok(Obs { exposure_us, gain, level: l.level, saturated: l.saturated }); }
        tokio::time::sleep(Duration::from_millis(600)).await;
    }
    Err(msg("helper.error.no_disc", &[]))
}

async fn run_test(st: &AppState, steps: &[String], target: f64, ctl: &Ctl) -> Result<Tested, Msg> {
    let mut t = Tested { target, ..Default::default() };
    let mut knee_us = ctl.exposure_us;
    if steps.iter().any(|s| s == "rate") {
        let mut samples: Vec<(f64, f64)> = vec![];
        let rungs = ladder(ctl.lim.exposure_min_us, ctl.lim.exposure_max_us.min(50_000.0));
        for (i, e) in rungs.iter().copied().enumerate() {
            progress("rate", i, rungs.len());
            set(st, CTRL_EXPOSURE_US, e).await?;
            settle(st, SETTLE_RATE, SETTLE_FRAMES * 2).await?;
            let fps = st.engine.status_now().camera.map_or(0.0, |c| c.fps);
            samples.push((e, fps));
            // stop at the first clear fall: longer exposures cannot recover it
            let best = samples.iter().map(|x| x.1).fold(0.0, f64::max);
            if samples.len() >= 3 && fps < 0.9 * best { break; }
        }
        if let Some(k) = frame_rate_knee(&samples) { knee_us = k.exposure_us; t.rate = Some((samples, k)); }
    }
    if steps.iter().any(|s| s == "level") {
        let mut search = LevelSearch::new(knee_us, ctl.gain, ctl.lim, target);
        let mut step = search.next(None);
        let mut n = 0;
        loop {
            match step {
                Step::Measure { exposure_us, gain } => { progress("level", n, LevelSearch::MAX_MEASURES); n += 1; let o = measure_disc(st, exposure_us, gain).await?; step = search.next(Some(o)); }
                Step::Done(o) => { t.level = Some(o); break; }
            }
        }
    }
    Ok(t)
}

/// `POST /api/helper/planet/test`: the measurement. It sets the exposure and the gain by turns and puts both back, whatever happens.
pub async fn test_route(State(st): State<AppState>, body: Option<Json<TestBody>>) -> Response {
    let b = body.map(|j| j.0).unwrap_or_default();
    if let Err(m) = busy_check(&st) { return refuse(StatusCode::CONFLICT, m); }
    let status = st.engine.status_now();
    let Some(ctl) = controls(&status) else { return refuse(StatusCode::CONFLICT, msg("helper.error.no_camera", &[])) };
    let steps = b.steps.filter(|v| !v.is_empty()).unwrap_or_else(|| vec!["rate".into(), "level".into()]);
    if steps.iter().any(|s| s != "rate" && s != "level") { return refuse(StatusCode::BAD_REQUEST, msg("helper.error.steps", &[])); }
    let target = b.target_percent.map_or(TARGET_LEVEL, |p| (p / 100.0).clamp(0.3, 0.95));
    if RUNNING.swap(true, Ordering::SeqCst) { return refuse(StatusCode::CONFLICT, msg("helper.error.running", &[])); }
    STOP.store(false, Ordering::SeqCst);
    progress("rate", 0, 1);
    let out = run_test(&st, &steps, target, &ctl).await;
    // put both back, whatever happened (the person applies a proposal with a button)
    let (r1, r2) = (set(&st, CTRL_EXPOSURE_US, ctl.exposure_us).await, set(&st, "gain", ctl.gain).await);
    if r1.is_err() || r2.is_err() { log::warn!("planet helper: could not put the exposure and gain back"); }
    *PROGRESS.lock().unwrap_or_else(|e| e.into_inner()) = None;
    RUNNING.store(false, Ordering::SeqCst);
    match out {
        Ok(t) => {
            let s = st.engine.status_now();
            let ap = aperture(&st).await;
            let mut v = proposal(&s, ap, disk_space(&st), Some(&t));
            v["restored"] = json!(r1.is_ok() && r2.is_ok());
            Json(v).into_response()
        }
        Err(m) => refuse(if m.key == "helper.error.no_disc" { StatusCode::UNPROCESSABLE_ENTITY } else { StatusCode::CONFLICT }, m),
    }
}
