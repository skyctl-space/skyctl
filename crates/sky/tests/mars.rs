//! Mars (`mars.rs`) against JPL Horizons (`fixtures/mars-horizons.json`, built by `tools/gen_mars_fixture.py`, 60 instants 2024 to 2035, geocentric; check
//! values only, never shipped). `cargo test -p skyctl-sky --test mars -- --nocapture` prints the errors.

use serde_json::Value;
use skyctl_sky::mars::now;

const FIXTURE: &str = include_str!("fixtures/mars-horizons.json");

fn wrap180(d: f64) -> f64 {
    (d + 180.0).rem_euclid(360.0) - 180.0
}

#[test]
fn mars_agrees_with_jpl_horizons() {
    let v: Value = serde_json::from_str(FIXTURE).unwrap();
    let (mut cm, mut lat, mut pa, mut ill, mut ph): (f64, f64, f64, f64, f64) = (0.0, 0.0, 0.0, 0.0, 0.0);
    for c in v["cases"].as_array().unwrap() {
        let m = now(c["unix"].as_f64().unwrap());
        cm = cm.max(wrap180(m.cm_west_deg - c["sub_lon_west_deg"].as_f64().unwrap()).abs());
        // Horizons' latitude is planetographic: the oblate globe's normal (Mars: 3396.19 over 3376.20 km)
        let graphic = (m.tilt_deg.to_radians().tan() * (3396.19f64 / 3376.20).powi(2)).atan().to_degrees();
        lat = lat.max((graphic - c["sub_lat_deg"].as_f64().unwrap()).abs());
        pa = pa.max(wrap180(m.pole_pa_deg - c["np_ang_deg"].as_f64().unwrap()).abs());
        ill = ill.max((m.illuminated * 100.0 - c["illum_pct"].as_f64().unwrap()).abs());
        ph = ph.max((m.phase_deg - c["phase_deg"].as_f64().unwrap().abs()).abs());
    }
    eprintln!("worst: central meridian {cm:.3} deg, tilt {lat:.3} deg, pole angle {pa:.3} deg, lit {ill:.3} %, phase {ph:.3} deg");
    assert!(cm < 0.5 && lat < 0.3 && pa < 0.3 && ill < 0.5 && ph < 1.0);
}
