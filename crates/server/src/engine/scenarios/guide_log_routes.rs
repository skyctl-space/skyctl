//! `GET /api/guide/logs` and `GET /api/guide/log/analysis` through the real router, on a guide log written into the box's own log folder (the
//! slice 1 routes of the guide-log analysis). No golden files: each test asserts what it is about, and discards its folder.
use super::api_shapes::{app_for, send};
use super::harness::*;
use super::super::*;
use skyctl_tracking::guidelog::{FrameRecord, GuideLogWriter, GuidingStart, LogEvent, LogHeader};
use skyctl_tracking::starcal::GuideSource;

fn a_night() -> String {
    let mut w = GuideLogWriter::new(&LogHeader { app_version: "t".into(), enabled_at: "2027-01-01 20:00:00".into(), profile: "p".into(), camera: "c".into(), mount: "m".into(), source: GuideSource::GuideCamera });
    w.guiding_begins(&GuidingStart { begins_at: "2027-01-01 21:00:00".into(), exposure_ms: 1000.0, pixel_scale_arcsec: 2.0, binning: 1, focal_mm: 240.0, dec_deg: Some(20.0), pier: None, setup: None }, "m");
    for n in 1..=8u32 {
        w.frame(&FrameRecord { frame: n, time_s: n as f64, dx: Some(0.5), dy: Some(0.5), ra_raw: Some(0.5), dec_raw: Some(0.5), ra_guide: Some(0.0), dec_guide: Some(0.0), ra_ms: 0.0, dec_ms: 0.0, mass: 1000.0, snr: 20.0, error_code: 0 });
        if n == 4 { w.event(&LogEvent::Dither { dx: 1.0, dy: 1.0, lock_x: 1.0, lock_y: 1.0 }); }
    }
    w.guiding_ends("2027-01-01 21:00:09");
    w.take()
}

#[tokio::test]
async fn a_listed_guide_log_is_analysed_and_nothing_else_is_read() {
    let s = Scn::start("guide-log-routes").await;
    let logs = s.storage.internal_log_dir();
    std::fs::create_dir_all(logs.join("2027-01-01")).unwrap();
    std::fs::write(logs.join("2027-01-01").join("guide-21-00-00.log"), a_night()).unwrap();
    // something else in the log folder, and one level above it: never reachable by name
    std::fs::write(logs.join("2027-01-01").join("events.jsonl"), "{}").unwrap();
    let app = app_for(&s);

    let (code, _, v) = send(&app, "GET", "/api/guide/logs", None, false).await;
    assert_eq!(code, 200);
    let l = &v["logs"][0];
    assert_eq!(l["file"], "2027-01-01/guide-21-00-00.log");
    assert_eq!((l["stretches"][0]["id"].as_str(), l["stretches"][0]["frames"].as_u64(), l["stretches"][0]["rms_arcsec"].as_f64()), (Some("g1"), Some(8), Some(1.414)));

    let (code, _, a) = send(&app, "GET", "/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log", None, false).await;
    assert_eq!(code, 200, "{a}");
    assert_eq!((a["view"].as_str(), a["settling"].as_str(), a["summary"]["frames"].as_u64(), a["summary"]["dithers"].as_u64()), (Some("time"), Some("exclude"), Some(8), Some(1)));
    assert_eq!(a["series"]["decimation"]["decimated"], false);
    assert_eq!(a["events"][0]["kind"], "dither");
    assert_eq!(a["findings"], json!([]), "a short quiet log has nothing to say, and the answer still carries the list on every view");
    // the other two views: their own object, and no series
    let (code, _, sc) = send(&app, "GET", "/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&view=scatter&points=5", None, false).await;
    assert_eq!(code, 200, "{sc}");
    assert_eq!((sc["view"].as_str(), sc["series"].is_null(), sc["scatter"]["points"].as_array().map(|p| p.len()), sc["scatter"]["decimated"].as_bool()), (Some("scatter"), true, Some(6), Some(true)), "5 and the worst frame");
    assert_eq!(sc["scatter"]["ra"]["counts"].as_array().map(|c| c.len()), Some(31));
    assert!(sc["scatter"]["ellipse"]["major_px"].is_number() && sc["scatter"]["ellipse"]["elongation"].is_null(), "every frame of this night is the same point: no short axis");
    let (code, _, di) = send(&app, "GET", "/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&view=dithers", None, false).await;
    assert_eq!(code, 200, "{di}");
    assert_eq!((di["view"].as_str(), di["series"].is_null(), di["dithers"]["summary"]["count"].as_u64(), di["dithers"]["list"][0]["outcome"].as_str()), (Some("dithers"), true, Some(1), Some("unfinished")));
    // periodic error: this night has no calibration in its header, so the view says why and draws nothing (a rate is never guessed)
    let (code, _, pe) = send(&app, "GET", "/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&view=periodic", None, false).await;
    assert_eq!(code, 200, "{pe}");
    assert_eq!((pe["view"].as_str(), pe["series"].is_null(), pe["periodic"]["available"].as_bool(), pe["periodic"]["reason"].as_str()), (Some("periodic"), true, Some(false), Some("no_rate")));
    assert_eq!((pe["periodic"]["columns"].as_array().map(|c| c.len()), pe["periodic"]["peaks"].as_array().map(|c| c.len()), pe["periodic"]["rate_px_s"].is_null()), (Some(0), Some(0), true));
    let (_, _, narrow) = send(&app, "GET", "/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&stretch=g1&columns=3&settling=include", None, false).await;
    assert_eq!((narrow["series"]["decimation"]["decimated"].as_bool(), narrow["series"]["columns"].as_array().map(|c| c.len())), (Some(true), Some(3)));

    for (uri, want) in [
        ("/api/guide/log/analysis", 400),
        ("/api/guide/log/analysis?file=", 400),
        ("/api/guide/log/analysis?file=../events.jsonl", 404),
        ("/api/guide/log/analysis?file=2027-01-01/events.jsonl", 404),
        ("/api/guide/log/analysis?file=2027-01-01/../2027-01-01/guide-21-00-00.log", 404),
        ("/api/guide/log/analysis?file=/etc/passwd", 404),
        ("/api/guide/log/analysis?file=%2e%2e%2fevents.jsonl", 404),
        ("/api/guide/log/analysis?file=guide-21-00-00.log", 404),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&view=spectrum", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&points=0", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&settling=maybe", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&from=abc", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&from=5&to=1", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&stretch=../x", 400),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&stretch=g9", 404),
        ("/api/guide/log/analysis?file=2027-01-01/guide-21-00-00.log&columns=0", 400),
    ] {
        let (code, _, body) = send(&app, "GET", uri, None, false).await;
        assert_eq!(code, want, "{uri}: {body}");
        assert!(body["error"].is_string(), "{uri}");
    }
    s.discard();
}
