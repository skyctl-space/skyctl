//! A hand run: "Start N frames" from the Record tab (`POST /api/capture/sequence`). It has no plan and no night runner, but its frames belong in
//! Image history (`GET /api/run/{id}/frames`, `imagehistory.rs`), which reads a run's journal. So the server gives the recording a run id: a small
//! journal of its own (one target `hand`, one `expose` node `hand`, the recording's folders as `step_folder` lines, the frames as `frame_accepted`
//! lines when the recording ends), watched from outside the engine. Nothing here sends a command to a device.
//!
//! The journal is never the box's ACTIVE run: a hand run is not resumed after a power cut (a recording is not a plan), it never replaces a run that
//! is active or waiting (none is started while one is), and it never clears another run's active mark. The frames it counted stay readable.

use crate::api::AppState;
use crate::runrec::RunLog;
use crate::runstore::{Loaded, RunStore};
use serde::Serialize;
use serde_json::{json, Map};
use std::time::{Duration, Instant};

/// How long the recording may take to show itself in the status before the hand run is given up (the command was accepted but nothing started).
const START_WAIT_S: u64 = 20;

/// `status.hand_run`: the last hand run (kept until the next one starts).
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct HandRun {
    pub run_id: String,
    /// `running`, then `done` (the recording ended; its frames are counted in the journal).
    pub state: &'static str,
    pub started_unix: f64,
    pub ended_unix: Option<f64>,
}

fn doc(frames: Option<u32>) -> crate::rundoc::Document {
    let mut f = Map::new();
    if let Some(n) = frames {
        f.insert("frames".into(), json!(n));
    }
    let expose = crate::rundoc::Node { id: "hand".into(), kind: "expose".into(), children: vec![], fields: f };
    let mut d = crate::rundoc::Document::new();
    d.targets = vec![crate::rundoc::Node { id: "hand".into(), kind: "target".into(), children: vec![expose], fields: Map::new() }];
    d
}

/// Called after the engine accepted a sequence of frames: watches the recording and journals it. Returns at once.
pub fn watch(st: &AppState, frames: Option<u32>, filter: Option<String>) {
    let st = st.clone();
    tokio::spawn(async move { run(st, frames, filter).await });
}

async fn run(st: AppState, frames: Option<u32>, filter: Option<String>) {
    let night = st.opts.night.clone();
    let Some(dirs) = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return };
    // the status keeps the LAST file of the recording before this one until this one writes its first: a folder named by that file is not ours
    let stale_last = st.engine.status_now().capture.last_file;
    // wait for the recording to show itself
    let t0 = Instant::now();
    while st.engine.status_now().capture.state == "idle" {
        if t0.elapsed() > Duration::from_secs(START_WAIT_S) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // never beside a run that is active or waiting, never while a plan or the night runner works
    let store = RunStore::in_state_dir(&dirs.state_dir);
    let busy = night.plan_status().is_some_and(|p| p.phase == "running")
        || night.exec.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|e| !matches!(e.state, "done" | "ended" | "stopped" | "failed"))
        || night.log.lock().unwrap_or_else(|e| e.into_inner()).is_some()
        || matches!(store.load_active(), Loaded::Run(_));
    if busy {
        return;
    }
    let boot = crate::runrec::boot_now().boot_id;
    let mut started = Map::new();
    started.insert("kind".into(), json!("hand_run"));
    let Ok(mut log) = RunLog::start(RunStore::in_state_dir(&dirs.state_dir), dirs.data_dir.clone(), &doc(frames), started, &boot) else { return };
    store.clear_active();
    let run_id = log.run_id.clone();
    let started_unix = crate::night::unix_now();
    *night.hand_run.lock().unwrap_or_else(|e| e.into_inner()) = Some(HandRun { run_id: run_id.clone(), state: "running", started_unix, ended_unix: None });
    log.node_started("hand", filter.as_deref());
    let mut seen = std::collections::BTreeSet::new();
    loop {
        let c = st.engine.status_now().capture;
        let last = c.last_file.clone().filter(|f| Some(f) != stale_last.as_ref());
        for f in [c.file.clone(), last].into_iter().flatten() {
            if let Some(folder) = crate::nightrun::frames_folder(&dirs.data_dir, &f) {
                if seen.insert(folder.clone()) {
                    log.step_folder("hand", &folder);
                }
            }
        }
        if c.state == "idle" {
            break;
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    // the recording is over, but its last frames may still be on their way to the drive: wait for the count the person asked for (or for the files
    // to stop growing), a few seconds at most
    let count = || seen.iter().map(|f| std::fs::read_dir(dirs.data_dir.join(f)).map_or(0, |d| d.flatten().filter(|e| e.file_name().to_string_lossy().to_ascii_lowercase().ends_with(".fits")).count())).sum::<usize>();
    let (t1, mut last, mut still) = (Instant::now(), count(), 0);
    while t1.elapsed() < Duration::from_secs(15) && frames.is_none_or(|n| (last as u32) < n) && still < 5 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let now = count();
        still = if now == last { still + 1 } else { 0 };
        last = now;
    }
    // the frames are on the drive, whole, before their lines
    log.set_guide_rms(crate::night::guide_rms_now(&st.engine.status_now()));
    log.node_ended("hand", filter.as_deref(), "done");
    *night.hand_run.lock().unwrap_or_else(|e| e.into_inner()) = Some(HandRun { run_id, state: "done", started_unix, ended_unix: Some(crate::night::unix_now()) });
}

#[cfg(test)]
mod tests {
    use crate::planrun::tests::{call, rig};
    use crate::runstore::{read_journal, RunStore};
    use axum::http::StatusCode;
    use serde_json::json;
    use std::time::{Duration, Instant};

    /// "Start N frames" gets a run id: `status.hand_run` carries it, its journal counts every frame of the recording as `frame_accepted` (what
    /// Image history reads), and it is never the box's active run.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_hand_run_of_frames_gets_a_run_id_and_its_frames_are_counted() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("handrun").await;
        let (s, v) = call(&r.app, "POST", "/api/capture/sequence", json!({ "frames": 3, "format": "fits" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        let hand = loop {
            let h = call(&r.app, "GET", "/api/status", json!({})).await.1["hand_run"].clone();
            if h["state"] == "done" {
                break h;
            }
            assert!(t0.elapsed().as_secs() < 90, "the hand run never ends: {h}");
            tokio::time::sleep(Duration::from_millis(200)).await;
        };
        let id = hand["run_id"].as_str().unwrap().to_string();
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        let j = read_journal(&store.journal_path(&id)).unwrap();
        let files: Vec<&str> = j.entries.iter().filter(|e| e.k == "frame_accepted").filter_map(|e| e.text("file")).collect();
        assert_eq!(files.len(), 3, "{files:?}");
        assert!(files.iter().all(|f| r.dir.join("data").join(f).is_file()), "{files:?}");
        assert!(!matches!(store.load_active(), crate::runstore::Loaded::Run(_)), "a hand run is never the active run");
    }

    /// A second hand run lists its own frames only: the status still names the last file of the first one when the second starts.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_second_hand_run_does_not_list_the_frames_of_the_first() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("handrun2").await;
        let mut ids = Vec::new();
        for frames in [3, 2] {
            let before = call(&r.app, "GET", "/api/status", json!({})).await.1["hand_run"]["run_id"].clone();
            let t0 = Instant::now();
            loop {
                let (s, v) = call(&r.app, "POST", "/api/capture/sequence", json!({ "frames": frames, "format": "fits" })).await;
                if s == StatusCode::OK { break; }
                assert!(t0.elapsed().as_secs() < 30, "the sequence is never accepted: {v}");
                tokio::time::sleep(Duration::from_millis(200)).await;
            }
            let hand = loop {
                let h = call(&r.app, "GET", "/api/status", json!({})).await.1["hand_run"].clone();
                if h["state"] == "done" && h["run_id"] != before { break h; }
                assert!(t0.elapsed().as_secs() < 90, "the hand run never ends: {h}");
                tokio::time::sleep(Duration::from_millis(200)).await;
            };
            ids.push(hand["run_id"].as_str().unwrap().to_string());
        }
        let store = RunStore::in_state_dir(&r.dir.join("state"));
        for (id, n) in ids.iter().zip([3usize, 2]) {
            let j = read_journal(&store.journal_path(id)).unwrap();
            let files = j.entries.iter().filter(|e| e.k == "frame_accepted").count();
            assert_eq!(files, n, "run {id}");
        }
    }
}
