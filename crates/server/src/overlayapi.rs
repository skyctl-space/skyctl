//! SPIKE, not for users (design note `docs/project/live-overlay-design-2026-12-31.md`): `GET /api/overlay`, Jupiter's four moons placed on the live
//! picture. Off unless the server was started with `SKYCTL_DEV_OVERLAY=1`: then it answers `404` `error.overlay.off` and computes nothing.
//!
//! What it reads: the disc from the tracker's model (`status.sun`, the one model of where the disc is: never a second estimate), the frame's size,
//! and the picture's orientation from, in order, the query (`top_pa_deg`, `mirrored`: the simulators' "known orientation"), the rotator's sky angle,
//! the last plate solve, else north up (said so: `orientation.source` `assumed`). What it computes: the moons (`skyctl_sky::galilean`, Meeus 44), each
//! one's state and shadow, turned by Jupiter's pole angle and placed with `skyctl_sky::overlay`. Display only: nothing here moves anything or is
//! written into a recording.

use crate::api::{error_body, AppState};
use axum::extract::{Query, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::{json, Value};
use skyctl_sky::galilean::{pole_pa_deg, positions, seen, sky_offset, NAMES};
use skyctl_sky::overlay::{edge_arrow, place, Orientation};
use skyctl_sky::setup::AngleSource;
use std::collections::HashMap;
use std::time::Instant;

/// The switch: the environment, read once per request (a spike; a shipped overlay would be a display setting, not an environment name).
fn enabled() -> bool {
    std::env::var("SKYCTL_DEV_OVERLAY").map(|v| v == "1").unwrap_or(false)
}

fn r2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// `GET /api/overlay?t=&top_pa_deg=&mirrored=`
pub async fn overlay(State(st): State<AppState>, Query(q): Query<HashMap<String, String>>) -> Response {
    if !enabled() {
        return (StatusCode::NOT_FOUND, Json(error_body(&crate::msg::keyed("error.overlay.off", &[])))).into_response();
    }
    let now = crate::skyapi::now_unix();
    let t = q.get("t").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && (v - now).abs() < 3.2e9).unwrap_or(now);
    let asked_pa = q.get("top_pa_deg").and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite());
    let asked_mirror = q.get("mirrored").map(|v| v == "1" || v == "true");
    let (profile, disc, frame, angle) = {
        let s = st.engine.status.borrow();
        (s.profile, s.sun.map(|d| (d.pos.x, d.pos.y, d.radius)), s.camera.as_ref().map(|c| (c.width as f64, c.height as f64)), crate::skyapi::angle_of(&s))
    };
    let start = Instant::now();
    let (top_pa, source) = match (asked_pa, angle) {
        (Some(a), _) => (a, "query"),
        (None, AngleSource::Rotator(a)) => (a, "rotator"),
        (None, AngleSource::Solve(a)) => (a, "solve"),
        (None, AngleSource::None) => (0.0, "assumed"),
    };
    let o = Orientation { top_pa_deg: top_pa, mirrored: asked_mirror.unwrap_or(false) };
    let g = positions(t);
    let pole = pole_pa_deg(t);
    let moons: Vec<Value> = (0..4)
        .map(|i| {
            let m = g.earth[i];
            let (state, shadow) = seen(&g, i);
            let (e, n) = sky_offset(m.x, m.y, pole);
            let px = disc.map(|(x, y, r)| place(&o, (x, y), r, e, n));
            let sh = shadow.map(|(sx, sy)| sky_offset(sx, sy, pole));
            let arrow = match (px, disc, frame) {
                (Some(p), Some((x, y, _)), Some((w, h))) => edge_arrow((x, y), p, w, h, 24.0),
                _ => None,
            };
            json!({
                "name": NAMES[i], "state": state.word(),
                "east_radii": r2(e), "north_radii": r2(n), "toward_viewer": m.z > 0.0,
                "px": px.map(|(x, y)| [r2(x), r2(y)]),
                "shadow": sh.map(|(se, sn)| json!({ "east_radii": r2(se), "north_radii": r2(sn),
                    "px": disc.map(|(x, y, r)| { let p = place(&o, (x, y), r, se, sn); [r2(p.0), r2(p.1)] }) })),
                "arrow": arrow.map(|((ax, ay), dir)| json!({ "px": [r2(ax), r2(ay)], "dir_deg": r2(dir) })),
            })
        })
        .collect();
    let cost_us = start.elapsed().as_secs_f64() * 1e6;
    Json(json!({
        "t": t.floor() as i64,
        "body": "jupiter",
        "profile": profile,
        "disc": disc.map(|(x, y, r)| json!({ "x": r2(x), "y": r2(y), "r": r2(r), "source": "tracker" })),
        "frame": frame.map(|(w, h)| [w, h]),
        "orientation": { "top_pa_deg": r2(top_pa), "mirrored": o.mirrored, "north_deg": r2(o.north_deg()), "source": source },
        "pole_pa_deg": r2(pole),
        "phase_angle_deg": r2(g.psi_deg),
        "moons": moons,
        "theory": "Meeus, Astronomical Algorithms, chapter 44 (low accuracy): about 0.01 (Io) to 0.14 (Callisto) Jupiter radii",
        "cost_us": r2(cost_us),
    }))
    .into_response()
}
