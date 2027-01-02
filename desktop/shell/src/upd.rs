//! The shell as the update helper of Settings > Updates (ADR 0098, decision 11). The server writes `request.json` in `<state>/updates/desktop/`; this
//! reads it every two seconds, copies the settings, downloads and installs exactly the version asked for through the Tauri updater (its signature check
//! cannot be turned off), and writes `progress.json` for the page. The new version's shell then waits for its server to answer; when it does not within
//! 4 minutes the person is ASKED whether to go back (a person is at the computer, ADR 0098 decision 4). The decisions are in `skyctl_shell_logic::updates`.

use std::path::PathBuf;
use std::time::Duration;

use skyctl_shell_logic::updates::{self as u, Pending, Progress, Request, Resume};
use skyctl_shell_logic::{busy, Stop};
use tauri::{AppHandle, Url};
use tauri_plugin_dialog::MessageDialogKind;
use tauri_plugin_updater::UpdaterExt;

use crate::server::Server;
use crate::shlog;
use crate::{ask, info, shell};

/// The folder the server and this meet in.
fn dir(app: &AppHandle) -> PathBuf {
    u::dir(&shell(app).server.state)
}

/// Starts the watcher: says the shell can install (`shell.json`), finishes what an earlier run began, then answers requests.
pub fn start(app: &AppHandle) {
    let d = dir(app);
    let _ = std::fs::create_dir_all(&d);
    let version = shell(app).server.version.clone();
    let _ = std::fs::write(d.join("shell.json"), serde_json::json!({"v": 1, "updates": true, "version": version}).to_string());
    let app = app.clone();
    std::thread::spawn(move || {
        resume(&app, &version);
        loop {
            std::thread::sleep(Duration::from_secs(2));
            let d = dir(&app);
            let p = d.join("request.json");
            let Ok(md) = std::fs::symlink_metadata(&p) else { continue };
            if !md.is_file() {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap_or_default();
            let _ = std::fs::remove_file(&p);
            match u::parse_request(&text) {
                Ok(r) => run(&app, &r, None),
                Err(e) => shlog::log(&format!("an update request was refused: {e}")),
            }
        }
    });
}

/// What a start does with an install the last run began.
fn resume(app: &AppHandle, running: &str) {
    let d = dir(app);
    let pending = u::read_pending(&d);
    let Some(p) = pending.as_ref() else { return };
    let mut progress = Progress::new(&d, &p.request);
    match u::resume(pending.as_ref(), running) {
        Resume::Nothing => {}
        Resume::NotInstalled => {
            progress.end("failed", Some("install_failed"));
            u::clear_pending(&d);
        }
        Resume::WentBack => {
            progress.end("went_back", Some("no_answer"));
            u::clear_pending(&d);
        }
        Resume::Watch => {
            progress.phase("checking");
            // the server was started by this shell (open_in / ensure); wait for it to say it is the new version
            let want = p.request.version.clone();
            while u::now() < p.deadline {
                if Server::hello_version().as_deref() == Some(want.as_str()) {
                    progress.end("done", None);
                    u::clear_pending(&d);
                    return;
                }
                std::thread::sleep(Duration::from_secs(2));
            }
            let from = p.request.from.clone();
            let text = format!("SkyCtl {want} did not start within 4 minutes. Go back to {from}, with the settings you had then? Your recordings are not touched.");
            if ask(app, text, &format!("Go back to {from}"), "Stay") {
                // the same id: the page keeps showing this install, and the old version that starts next ends it as "went back"
                let r = Request { id: p.request.id.clone(), mode: "go_back".into(), from: want, version: from, restore: Some("copy".into()) };
                run(app, &r, Some(&p.request));
                // only reached when the installer did not run: this is still the new version
                progress.end("failed", Some("no_answer"));
                u::clear_pending(&d);
            } else {
                progress.end("failed", Some("no_answer"));
                u::clear_pending(&d);
            }
        }
    }
}

/// One install or going back. Ends the app (Windows) or restarts it (macOS) when the installer ran.
/// `ends`: the update that did not come up, when this is the way back from it.
fn run(app: &AppHandle, r: &Request, ends: Option<&Request>) {
    let s = shell(app);
    let d = dir(app);
    let mut progress = Progress::new(&d, r);
    let fail = |progress: &mut Progress, reason: &str, text: &str| {
        shlog::log(&format!("update {}: {text}", r.id));
        progress.note(text);
        progress.end("failed", Some(reason));
    };
    if u::pinned(&d) {
        return fail(&mut progress, "pinned", "this version is pinned");
    }
    let idle = || -> Result<(), String> {
        if !Server::answering() {
            return Ok(());
        }
        if s.server.our_pid().is_none() {
            return Err("the server was not started by this app".into());
        }
        busy(&s.server.status(), Stop::Update).map_or(Ok(()), |why| Err(why.to_string()))
    };
    if let Err(why) = idle() {
        return fail(&mut progress, "busy", &why);
    }
    progress.phase("settings");
    let copy = match u::copy_settings(&s.server.state, &d, &r.from, u::now()) {
        Ok(name) => Some(name),
        Err(e) => return fail(&mut progress, "copy_failed", &format!("the settings could not be copied: {e}")),
    };
    // going back with the copy from when that version was left (the copy just taken is of today's, for coming forward again)
    let restore = if r.mode == "go_back" && r.restore.as_deref() == Some("copy") { u::copy_of_before(&d, &r.version, copy.as_deref()) } else { None };
    if r.mode == "go_back" && r.restore.as_deref() == Some("copy") && restore.is_none() {
        return fail(&mut progress, "no_copy", "there is no settings copy of that version");
    }
    progress.phase("installing");
    let Ok(url) = Url::parse(&u::endpoint(&r.version, cfg!(target_os = "macos")).unwrap_or_default()) else { return fail(&mut progress, "unknown_version", "not a version") };
    let want = r.version.clone();
    let updater = match app.updater_builder().endpoints(vec![url]).map(|b| b.version_comparator(move |_current, remote| remote.version.to_string() == want)).and_then(|b| b.build()) {
        Ok(x) => x,
        Err(e) => return fail(&mut progress, "install_failed", &format!("the updater could not be set up: {e}")),
    };
    let update = match tauri::async_runtime::block_on(updater.check()) {
        Ok(Some(x)) => x,
        Ok(None) => return fail(&mut progress, "unknown_version", "that release offers no installer for this system"),
        Err(e) => return fail(&mut progress, if format!("{e}").to_lowercase().contains("network") || format!("{e}").to_lowercase().contains("connect") { "offline" } else { "download_failed" }, &format!("{e}")),
    };
    let bytes = match tauri::async_runtime::block_on(update.download(|_, _| {}, || {})) {
        Ok(b) => b,
        Err(e) => return fail(&mut progress, "download_failed", &format!("the download failed: {e}")),
    };
    let _turn = s.turn.lock().unwrap();
    // checked again: the download took a while
    if let Err(why) = idle() {
        return fail(&mut progress, "busy", &why);
    }
    if u::pinned(&d) {
        return fail(&mut progress, "pinned", "this version was pinned meanwhile");
    }
    if let Err(why) = s.server.stop() {
        return fail(&mut progress, "install_failed", &why);
    }
    if let Some(name) = &restore {
        progress.phase("restoring");
        if let Err(e) = u::restore_settings(&s.server.state, &d, name) {
            let _ = s.server.ensure();
            return fail(&mut progress, "restore_failed", &format!("the settings could not be put back: {e}"));
        }
    }
    let pending = match ends {
        Some(orig) => Pending { request: orig.clone(), deadline: u::now() + u::ANSWER_S + 120, copy: None, back: true },
        None => Pending { request: r.clone(), deadline: u::now() + u::ANSWER_S + 120, copy, back: false },
    };
    let _ = u::write_pending(&d, &pending);
    progress.phase("installing");
    // on Windows this starts the installer and ends the app; on macOS it replaces the app in place, which is then started again
    match update.install(bytes) {
        Ok(()) => {
            #[cfg(target_os = "macos")]
            app.restart();
        }
        Err(e) => {
            u::clear_pending(&d);
            fail(&mut progress, "install_failed", &format!("the update could not be installed: {e}"));
            info(app, MessageDialogKind::Error, format!("The update could not be installed: {e}"));
            let _ = s.server.ensure();
        }
    }
}
