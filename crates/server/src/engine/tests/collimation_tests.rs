//! The collimation aid on the simulator: scene 5 is a defocused star with the secondary's shadow in it, and a made-up telescope whose three screws
//! move the shadow by hidden vectors (`SimSky::set_collim`). Everything waits for conditions, never for times.

use super::super::*;
use crate::collim_status::CollimationStatus;

async fn until(h: &Handle, secs: f64, what: &str, f: impl Fn(&Status) -> bool) {
    let t0 = Instant::now();
    while t0.elapsed().as_secs_f64() < secs * test_slack() {
        if f(&h.status.borrow()) { return; }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let s = h.status.borrow();
    panic!("{what}: not within {secs} s (collimation {:?})", s.collimation.as_ref().map(|c| (c.flow, c.phase, c.warn, c.offset.as_ref().map(|o| o.pct), c.teach.as_ref().map(|t| (t.step, t.kind, t.watching, t.small)), c.next.clone())));
}

fn col(h: &Handle) -> Option<CollimationStatus> { h.status.borrow().collimation.clone() }

async fn rig(tag: &str) -> (Handle, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!("skyctl-collim-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Arc::new(Storage::load(dir.join("cfg.json"), dir.join("data")));
    let (h, _jh) = spawn(storage, Arc::new(std::sync::atomic::AtomicBool::new(false)), Arc::new(preview::Demand::default()));
    h.call(Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
    h.call(Command::SetControl { id: "sim_scene".into(), value: 5.0 }).await.unwrap();
    h.call(sim(CollimCmd::SimTurn { screw: None, quarters: 0.0, star_px: None, side: None, reset: true })).await.unwrap();
    until(&h, 15.0, "a first picture", |s| s.camera.as_ref().is_some_and(|c| c.picture_ready)).await;
    (h, dir)
}

fn sim(c: CollimCmd) -> Command { Command::Collimation(c) }

async fn turn(h: &Handle, screw: &str, quarters: f64) {
    let i = ["A", "B", "C"].iter().position(|l| *l == screw).unwrap();
    h.call(sim(CollimCmd::SimTurn { screw: Some(i), quarters, star_px: None, side: None, reset: false })).await.unwrap();
}

#[tokio::test]
async fn it_measures_the_offset_of_the_simulated_star_and_refuses_what_it_should() {
    let _turn = real_time_turn().await;
    let (h, dir) = rig("measure").await;
    assert!(h.call(sim(CollimCmd::Start { telescope: "binoculars".into() })).await.unwrap_err().contains("unknown type of telescope"));
    assert!(h.call(sim(CollimCmd::Live)).await.unwrap_err().contains("not running"));
    h.call(sim(CollimCmd::Start { telescope: "newtonian".into() })).await.unwrap();
    assert!(h.call(sim(CollimCmd::Start { telescope: "newtonian".into() })).await.unwrap_err().contains("running"));
    // no recording starts while it runs
    assert!(h.call(Command::CaptureSingle { name: None, format: None }).await.is_err());
    until(&h, 30.0, "a first measured ring", |s| s.collimation.as_ref().is_some_and(|c| c.offset.is_some() && c.phase == "measuring")).await;
    let c = col(&h).unwrap();
    // the hidden telescope starts 7 and -4 per cent off (8.06): the measure finds it within a point or so
    let o = c.offset.unwrap();
    assert!((o.dx_pct - 10.0).abs() < 1.5 && (o.dy_pct + 4.0).abs() < 1.5, "{o:?}");
    let r = c.ring.unwrap();
    assert!((r.disc_px - 128.0).abs() < 6.0, "{}", r.disc_px);
    assert!(c.star.unwrap().on_axis);
    // the averaged ring is a picture
    let png = h.call(sim(CollimCmd::Ring)).await.unwrap();
    assert!(png["png"].as_str().unwrap().len() > 500);
    // an SCT's screws are taught, a refractor's are not
    h.call(sim(CollimCmd::Stop)).await.unwrap();
    assert!(h.status.borrow().collimation.is_none() || { until(&h, 5.0, "the status follows", |s| s.collimation.is_none()).await; true });
    h.call(sim(CollimCmd::Start { telescope: "refractor".into() })).await.unwrap();
    assert!(h.call(sim(CollimCmd::Teach { step: "begin".into() })).await.unwrap_err().contains("no screws"));
    h.call(sim(CollimCmd::Stop)).await.unwrap();
    // too small a ring: defocus more (the simulated disc is half the size)
    h.call(Command::SetControl { id: "sim_zoom".into(), value: 0.5 }).await.unwrap();
    h.call(sim(CollimCmd::Start { telescope: "newtonian".into() })).await.unwrap();
    until(&h, 30.0, "defocus more", |s| s.collimation.as_ref().is_some_and(|c| c.warn == Some("defocus_more") && c.phase == "defocus")).await;
    h.call(sim(CollimCmd::Stop)).await.unwrap();
    let _ = dir;
}

#[tokio::test]
async fn it_teaches_two_screws_then_collimates_in_a_few_turns_and_keeps_the_rings() {
    let _turn = real_time_turn().await;
    let (h, dir) = rig("loop").await;
    h.call(sim(CollimCmd::Start { telescope: "newtonian".into() })).await.unwrap();
    until(&h, 30.0, "a first measured ring", |s| s.collimation.as_ref().is_some_and(|c| c.offset.is_some() && c.phase == "measuring")).await;
    h.call(sim(CollimCmd::Teach { step: "begin".into() })).await.unwrap();
    h.call(sim(CollimCmd::Teach { step: "marked".into() })).await.unwrap();
    for (screw, step) in [("A", 2), ("B", 3)] {
        until(&h, 20.0, "the turn is asked for", |s| s.collimation.as_ref().and_then(|c| c.teach.as_ref()).is_some_and(|t| t.kind == "turn" && t.step == step)).await;
        turn(&h, screw, 1.0).await;
    }
    until(&h, 30.0, "the screws are learned", |s| s.collimation.as_ref().is_some_and(|c| c.teach.as_ref().is_some_and(|t| t.kind == "learned"))).await;
    let c = col(&h).unwrap();
    assert!(c.learning.letters[0].learned && c.learning.letters[1].learned && c.learning.letters[2].predicted, "{:?}", c.learning.letters);
    // the hidden vectors are (2.8, 0.9) and (-2.6, 1.5): what was learned is near them
    let a = c.learning.letters[0].vector.unwrap();
    assert!((a[0] - 2.8).abs() < 1.0 && (a[1] - 0.9).abs() < 1.0, "{a:?}");
    h.call(sim(CollimCmd::Live)).await.unwrap();
    // follow the instructions as a person would: turn what it says, by what it says, and wait for the next. A Newtonian is corrected on ONE side of focus; then
    // the other side is measured and the average of the two decides (its secondary is offset on purpose, so one side never reads zero)
    let mut rounds = 0;
    loop {
        for _ in 0..14 {
            until(&h, 60.0, "an instruction or a settled side", |s| s.collimation.as_ref().is_some_and(|c| c.flow == "done" || c.next.is_some() || (c.turns > 0 && c.offset.as_ref().is_some_and(|o| o.pct < 1.6)) )).await;
            let c = col(&h).unwrap();
            if c.flow == "done" || c.next.is_none() { break }
            let n = c.next.unwrap();
            assert!(n.quarters.abs() <= 1.0 && [1.0, 0.5, 0.25].iter().any(|s| (s - n.quarters.abs()).abs() < 1e-9), "{n:?}");
            let seen = c.turns;
            turn(&h, &n.screw, n.quarters).await;
            until(&h, 40.0, "the turn is checked", |s| s.collimation.as_ref().is_some_and(|c| c.turns > seen)).await;
        }
        // the other side of focus, at the same ring size
        h.call(sim(CollimCmd::Side { step: "begin".into() })).await.unwrap();
        h.call(sim(CollimCmd::SimTurn { screw: None, quarters: 0.0, star_px: None, side: Some(-1.0), reset: false })).await.unwrap();
        let t0 = Instant::now();
        loop {
            match h.call(sim(CollimCmd::Side { step: "take".into() })).await {
                Ok(_) => break,
                Err(e) => { assert!(e.contains("moving") || e.contains("size") || e.contains("measure"), "{e}"); assert!(t0.elapsed().as_secs_f64() < 40.0 * test_slack(), "never steady: {e}"); tokio::time::sleep(Duration::from_millis(300)).await; }
            }
        }
        let c = col(&h).unwrap();
        if c.flow == "done" { break }
        rounds += 1;
        assert!(rounds <= 3, "{:?}", c.side_check);
        assert_eq!(c.side_check.as_ref().unwrap().stage, "back");
        // back to the first side
        h.call(sim(CollimCmd::SimTurn { screw: None, quarters: 0.0, star_px: None, side: Some(1.0), reset: false })).await.unwrap();
        h.call(sim(CollimCmd::Side { step: "back".into() })).await.unwrap();
    }
    let c = col(&h).unwrap();
    assert!(c.collimated && c.flow == "done" && c.offset.as_ref().unwrap().pct < 1.6, "{:?}", c.offset);
    assert!(c.side_check.as_ref().unwrap().avg_pct.unwrap() < 1.6);
    // the first and the last rings were kept, as FITS and PNG, under a local date
    until(&h, 10.0, "the last ring is kept", |s| s.collimation.as_ref().is_some_and(|c| c.after.is_some())).await;
    let c = col(&h).unwrap();
    for r in [c.before.as_ref().unwrap(), c.after.as_ref().unwrap()] {
        assert!(r.name.starts_with("collimation/") && r.name.ends_with(".fits"));
        assert!(dir.join("data").join(&r.name).exists(), "{}", r.name);
        assert!(dir.join("data").join(r.name.replace(".fits", ".png")).exists());
    }
    // what was learned is kept for the optical setup: a new session starts from it
    h.call(sim(CollimCmd::Stop)).await.unwrap();
    until(&h, 5.0, "the saved learning", |s| s.collimation.is_none() && s.collimation_saved.is_some()).await;
    h.call(sim(CollimCmd::Start { telescope: "newtonian".into() })).await.unwrap();
    until(&h, 5.0, "a kept learning", |s| s.collimation.as_ref().is_some_and(|c| c.learning.reused)).await;
    let _ = dir;
}
