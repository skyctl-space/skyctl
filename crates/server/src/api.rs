//! HTTP/WebSocket API. Handlers are thin: they translate JSON to [`Command`]s.

use crate::engine::{Command, CollimCmd, Handle};
use axum::body::Body;
use axum::extract::ws::{Message, WebSocket, WebSocketUpgrade};
use axum::extract::State;
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use axum::{Json, Router};
use skyctl_core::Axis;
use serde::Deserialize;
use serde_json::{json, Value};
use std::path::PathBuf;
use tower::ServiceExt;
use std::time::Duration;
use tower_http::services::{ServeDir, ServeFile};


#[derive(Clone)]
pub struct AppState {
    pub engine: Handle,
    pub storage: std::sync::Arc<crate::storage::Storage>,
    /// Preview auto-stretch (applies to everyone watching).
    pub stretch: std::sync::Arc<std::sync::atomic::AtomicBool>,
    /// Counts live viewers so the preview is only produced while someone watches.
    pub demand: std::sync::Arc<crate::preview::Demand>,
    /// Settings of the server itself (keep-alive, test routes). `Options::default()` is what production runs with.
    pub opts: Options,
    /// Who may call what: the password, sessions, tokens, pairing and the audit log (`access_http.rs`, ADRs 0064 to 0067).
    pub access: std::sync::Arc<crate::access_http::Access>,
}

/// How often the status socket carries a protocol-level ping (ADR 0057). A tunnel (Cloudflare) cuts a connection that is quiet for 100 s;
/// the status is resent once a second while it is quiet already, and this ping is the second, independent lock that does not depend on
/// the page (a browser answers a ping by itself, the page never sees it).
pub const WS_PING_INTERVAL: Duration = Duration::from_secs(15);
/// A client that has sent nothing at all (no pong, no text) for this many ping intervals is dropped. Three intervals: 45 s.
pub const WS_MISSED_PINGS: u32 = 3;

/// What the server is started with that tests (and the e2e server) change. `Default` is production: no environment is read.
#[derive(Clone)]
pub struct Options {
    pub ws_ping_interval: Duration,
    pub ws_missed_pings: u32,
    /// Serve the simulator-only routes ([`TEST_ROUTES`]); off in production, on with `SKYCTL_TEST_ROUTES=1`.
    pub test_routes: bool,
    /// The sky's pool, pack and cache (`/api/sky/*`, `skyapi.rs`). The default has no folder to read a pack from: the sky answers "no sky data yet".
    pub sky: std::sync::Arc<crate::skyapi::Sky>,
    /// Where the skyview component's version folders are (`/sky/skyview/<version>/<file>`, `skyview.rs`). The default has none: every such path is a 404.
    pub skyview_dirs: Vec<PathBuf>,
    /// Where the DSS2 colour tiles' version folders are looked for (`/sky/colour/<version>/...`), see `skyview::colour_dirs`.
    pub colour_dirs: Vec<PathBuf>,
    /// The download of the colour sky picture (`skycolour.rs`, Windows only). The default has no folder: it offers nothing.
    pub colour: std::sync::Arc<crate::skycolour::SkyColour>,
    /// Where the deep star pack's version folders are looked for (`/sky/deep/<version>/...`), see `skyview::deep_dirs`.
    pub deep_dirs: Vec<PathBuf>,
    /// The runners of the deep-sky night that sit beside the engine (`night.rs`): the filter plan.
    pub night: std::sync::Arc<crate::night::Night>,
    /// Downloads give way to the capture (`downloads.rs`): how many at once and how fast while a capture runs.
    pub downloads: std::sync::Arc<crate::downloads::DownloadGovernor>,
    /// The box's Wi-Fi, through the root helper (`wifi/`, ADR 0081). The default has no helper: every Wi-Fi route answers "not available here".
    pub wifi: std::sync::Arc<crate::wifi::Wifi>,
    /// The box's 12 V outputs (`powerout/`, ADR 0095). The default has none: nothing is shown and every change answers 404.
    pub power: crate::powerout::Power,
    /// Settings > Computer: the box's facts, the antenna, restart and shut down (`computer.rs`).
    pub computer: std::sync::Arc<crate::computer::Computer>,
    /// The person's plans (`planstore.rs`, `/api/plans`). The default is in memory only.
    pub plans: std::sync::Arc<crate::planstore::PlanStore>,
    /// The Secure address (`securename/`, ADR 0085). The default has no folder: it is off and does nothing, ever.
    pub secure: crate::securename::SecureName,
    /// Alerts to the owner's phone when a run needs them (`notify.rs`). The default is in memory and off.
    pub notify: std::sync::Arc<crate::notify::Notify>,
    /// The versions this box ran, with notes and Marked good, and the release notes (`updates/`, ADR 0098). The default is in memory and knows no notes.
    pub updates: std::sync::Arc<crate::updates::Updates>,
    /// The open status sockets (`rig.rs`, `status.access.watching`).
    pub screens: std::sync::Arc<crate::rig::Screens>,
    /// The cooler's history, filled from the status by a task (`coolerhistory.rs`). The default is empty.
    pub cooler_history: std::sync::Arc<crate::coolerhistory::CoolerHistory>,
    /// The Windows app (ADR 0094): what it does not have is refused at the door (`unsupported.rs`), and its addresses are the network's numbers.
    /// On by itself on Windows and nowhere else.
    pub windows: bool,
    /// The same on a Mac. On by itself on macOS (not in the tests, which drive a Linux box with fakes on any computer).
    pub macos: bool,
    /// Whether a phone can get in (`wifi/winnet.rs`): filled by a task on Windows, empty everywhere else.
    pub reach: std::sync::Arc<crate::wifi::winnet::Reach>,
}

impl std::fmt::Debug for Options {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Options").field("ws_ping_interval", &self.ws_ping_interval).field("ws_missed_pings", &self.ws_missed_pings).field("test_routes", &self.test_routes).finish()
    }
}

impl Default for Options {
    fn default() -> Self {
        Options { ws_ping_interval: WS_PING_INTERVAL, ws_missed_pings: WS_MISSED_PINGS, test_routes: false, sky: Default::default(), skyview_dirs: Vec::new(), colour_dirs: Vec::new(), colour: Default::default(), deep_dirs: Vec::new(), night: Default::default(), downloads: Default::default(), wifi: Default::default(), power: Default::default(), computer: Default::default(), plans: Default::default(), secure: Default::default(), notify: Default::default(), updates: Default::default(), screens: Default::default(), cooler_history: Default::default(), windows: cfg!(windows), macos: cfg!(all(target_os = "macos", not(test))), reach: Default::default() }
    }
}

impl Options {
    /// The desktop system whose computer somebody sits at (`"windows"`, `"macos"`), `None` for a Linux box.
    pub fn desktop(&self) -> Option<&'static str> { if self.windows { Some("windows") } else if self.macos { Some("macos") } else { None } }


    /// `SKYCTL_WS_PING_MS` (the ping interval, for tests), `SKYCTL_TEST_ROUTES=1` (the simulator-only routes).
    pub fn from_env() -> Self {
        let mut o = Options::default();
        if let Some(ms) = std::env::var("SKYCTL_WS_PING_MS").ok().and_then(|v| v.parse::<u64>().ok()).filter(|ms| *ms > 0) {
            o.ws_ping_interval = Duration::from_millis(ms);
        }
        o.downloads = std::sync::Arc::new(crate::downloads::DownloadGovernor::from_env());
        o.wifi = std::sync::Arc::new(crate::wifi::Wifi::from_env());
        o.computer = std::sync::Arc::new(crate::computer::Computer::from_env());
        o.test_routes = std::env::var("SKYCTL_TEST_ROUTES").is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"));
        o
    }
}

/// The routes that exist only for the simulators and the browser tests (ADR 0057). Served only with `SKYCTL_TEST_ROUTES=1`; without it each
/// answers 404, as if it were not there. The package, the service unit and a normal run never set it.
pub const TEST_ROUTES: &[&str] = &[
    "/api/debug/sim-mount-clock",
    "/api/debug/sim-camera-drop",
    "/api/debug/sim-guide-camera-drop",
    "/api/debug/sim-solve-scale",
    "/api/debug/sim-solve-delay",
    "/api/debug/sim-reset",
    "/api/debug/sim-power",
    "/api/debug/sim-computer",
    "/api/debug/sim-updates",
    "/api/debug/sim-box-setup",
    "/api/debug/sim-collimation",
];

fn test_routes() -> Router<AppState> {
    Router::new()
        .route("/api/debug/sim-mount-clock", post(sim_mount_clock))
        .route("/api/debug/sim-camera-drop", post(sim_camera_drop))
        .route("/api/debug/sim-guide-camera-drop", post(|s| run(s, Command::SimGuideCameraDrop)))
        .route("/api/debug/sim-solve-scale", put(sim_solve_scale))
        .route("/api/debug/sim-solve-delay", put(sim_solve_delay))
        .route("/api/debug/sim-reset", post(sim_reset))
        .route("/api/debug/sim-polar", put(sim_polar))
        .route("/api/debug/sim-power", post(sim_power))
        .route("/api/debug/sim-computer", post(crate::computer::sim_hook))
        .route("/api/debug/sim-updates", post(crate::updates::routes::sim))
        .route("/api/debug/sim-box-setup", post(crate::boxinfo::sim_box_setup))
        .route("/api/debug/sim-collimation", post(sim_collimation))
}

async fn test_route_off() -> Res {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "not found" }))).into_response()
}

/// The routes of the fleet (ADR 0093).

fn fleet_routes(engine: &Handle) -> Router<AppState> {
    Router::new()
        .route("/api/fleet/peers", get(crate::fleet::peers_get).post(crate::fleet::peers_post).delete(crate::fleet::peers_delete))
        .route("/api/fleet/key", axum::routing::delete(crate::fleet::key_delete))
        .route("/api/fleet/proof", get(crate::fleet::proof_get))
        .route("/api/glance", get(crate::fleet::glance_get).layer(axum::Extension(crate::fleet::LastFrame::follow(engine))))
        .route("/api/boxes/nearby", get(crate::fleet::nearby_get))
}

pub fn router(state: AppState, web_dir: PathBuf) -> Router {
    // the transfer hub (copy and move between drives) reads the journal of an unfinished job now, so that a restart shows it as interrupted
    crate::transferapi::attach(&state);
    let index = web_dir.join("index.html");
    // the package carries `.br` and `.gz` beside the page's files (web/scripts/precompress.mjs, run by build-deb.sh): a browser that takes them is sent
    // them, with the same type and the same headers; nothing is compressed on the box
    let spa = ServeDir::new(&web_dir).precompressed_br().precompressed_gzip().not_found_service(ServeFile::new(index).precompressed_br().precompressed_gzip());
    let app = Router::new()
        .route("/api/status", get(status))
        .route("/api/hello", get(crate::boxinfo::hello))
        .route("/api/box", get(crate::boxinfo::get_box).put(crate::boxinfo::put_box))
        .route("/api/openapi.json", get(openapi_json))
        .route("/api/docs", get(openapi_docs))
        .route("/api/ws", get(ws))
        .route("/api/cameras", get(|s: State<AppState>| run(s, Command::ListCameras)))
        .route("/api/camera/open", post(camera_open))
        .route("/api/guide-camera/list", get(|s: State<AppState>| run(s, Command::GuideCameraList)))
        .route("/api/guide-camera/connect", post(guide_camera_connect))
        .route("/api/guide-camera/disconnect", post(|s| run(s, Command::GuideCameraDisconnect)))
        .route("/api/guide-camera/settings", put(guide_camera_settings))
        .route("/api/guide/start", post(star_guide_start))
        .route("/api/guide/stop", post(|s| run(s, Command::StarGuideStop)))
        .route("/api/guide/calibrate", post(|s| run(s, Command::StarGuideCalibrate)))
        .route("/api/guide/assistant", get(|s| run(s, Command::GuideAssistant)).post(guide_assistant_start))
        .route("/api/guide/assistant/stop", post(|s| run(s, Command::GuideAssistantStop)))
        .route("/api/guide/settings", get(star_guide_settings_get).put(star_guide_settings_put))
        .route("/api/guide/dither", post(star_guide_dither))
        .route("/api/guide/samples", get(crate::guidesamples::get))
        .route("/api/guide/logs", get(crate::guideloganalysis::logs))
        .route("/api/guide/log/analysis", get(crate::guideloganalysis::analysis))
        .route("/guide.jpg", get(guide_jpg))
        .route("/api/filter-wheels", get(|s: State<AppState>| run(s, Command::ListFilterWheels)))
        .route("/api/filter-wheel/open", post(filter_wheel_open))
        .route("/api/filter-wheel/close", post(|s| run(s, Command::CloseFilterWheel)))
        .route("/api/filter-wheel/select", post(filter_wheel_select))
        .route("/api/filter-wheel/settings", put(filter_wheel_settings))
        .route("/api/rotators", get(|s: State<AppState>| run(s, Command::ListRotators)))
        .route("/api/rotator/open", post(rotator_open))
        .route("/api/rotator/close", post(|s| run(s, Command::CloseRotator)))
        .route("/api/rotator/move", post(rotator_move))
        .route("/api/rotator/halt", post(|s| run(s, Command::RotatorHalt)))
        .route("/api/rotator/settings", put(rotator_settings))
        .route("/api/rotator/sync", post(rotator_sync))
        .route("/api/flat-covers", get(|s: State<AppState>| run(s, Command::ListFlatCovers)))
        .route("/api/flat-cover/connect", post(flat_cover_connect))
        .route("/api/flat-cover/disconnect", post(|s| run(s, Command::CloseFlatCover)))
        .route("/api/flat-cover/cap", post(flat_cover_cap))
        .route("/api/flat-cover/light", post(flat_cover_light))
        .route("/api/focusers", get(|s: State<AppState>| run(s, Command::ListFocusers)))
        .route("/api/focuser/open", post(focuser_open))
        .route("/api/focuser/close", post(|s| run(s, Command::CloseFocuser)))
        .route("/api/focuser/move", post(focuser_move))
        .route("/api/focuser/halt", post(|s| run(s, Command::FocuserHalt)))
        .route("/api/focuser/save-position", post(|s| run(s, Command::FocuserSavePosition)))
        .route("/api/power-off-when-done", put(power_off_put))
        .route("/api/cooler-off-when-done", put(cooler_off_put))
        .route("/api/eclipse", put(eclipse_put))
        .route("/api/eclipse/next", get(eclipse_next))
        .route("/api/eclipse/rehearsal", post(eclipse_rehearsal))
        .route("/api/focuser/autofocus", post(autofocus_start))
        .route("/api/collimation", get(collim_get))
        .route("/api/collimation/start", post(collim_start))
        .route("/api/collimation/stop", post(|s| run(s, Command::Collimation(CollimCmd::Stop))))
        .route("/api/collimation/teach", post(collim_teach))
        .route("/api/collimation/side", post(collim_side))
        .route("/api/collimation/live", post(|s| run(s, Command::Collimation(CollimCmd::Live))))
        .route("/api/collimation/measure-only", post(|s| run(s, Command::Collimation(CollimCmd::MeasureOnly))))
        .route("/api/collimation/again", post(|s| run(s, Command::Collimation(CollimCmd::Again))))
        .route("/api/collimation/save-ring", post(|s| run(s, Command::Collimation(CollimCmd::SaveRing))))
        .route("/api/collimation/ring.png", get(collim_ring))
        .route("/api/focuser/autofocus/stop", post(|s| run(s, Command::AutofocusStop)))
        .route("/api/focuser/autofocus/undo", post(|s| run(s, Command::AutofocusUndo)))
        .route("/api/focuser/autofocus/ranges", put(focus_ranges))
        .route("/api/focuser/autofocus/during-recording", put(refocus_recording))
        .route("/api/focuser/settings", put(focuser_settings))
        .route("/api/camera/close", post(|s| run(s, Command::CloseCamera)))
        .route("/api/camera/control", put(camera_control))
        .route("/api/camera/cooler", put(camera_cooler))
        .route("/api/camera/cooler/history", get(crate::coolerhistory::get))
        .route("/api/camera/cooler/warmup", post(camera_warmup).delete(camera_warmup_cancel))
        .route("/api/mount/ports", get(mount_ports))
        .route("/api/mount/detect", get(mount_detect))
        .route("/api/mount/scan", get(mount_scan))
        .route("/api/mount/drivers", get(|| async { Json(json!(skyctl_mount::DRIVERS)) }))
        .route("/api/mount/connect", post(mount_connect))
        .route("/api/mount/disconnect", post(|s| run(s, Command::DisconnectMount)))
        .route("/api/mount/tracking", post(mount_tracking))
        .route("/api/mount/sync", post(mount_sync))
        .route("/api/mount/pointing-offset", post(pointing_offset))
        .route("/api/camera/binning", put(camera_binning))
        .route("/api/camera/read-mode", put(camera_read_mode))
        .route("/api/night/plan", post(crate::night::start).get(crate::night::get))
        .route("/api/night/plan/stop", post(crate::night::stop))
        .route("/api/night/recentre", post(crate::recentre::start).get(crate::recentre::get))
        .route("/api/night/recentre/stop", post(crate::recentre::stop))
        .route("/api/night/autofocus", post(crate::starfocus::start).get(crate::starfocus::get))
        .route("/api/night/autofocus/stop", post(crate::starfocus::stop))
        .route("/api/focus-offsets", get(crate::runtriggers::offsets_get).put(crate::runtriggers::offsets_put))
        .route("/api/focus-offsets/forget", post(crate::runtriggers::offsets_forget))
        .route("/api/focus/star-size", get(crate::starsize::get))
        .route("/api/solve", post(plate_solve))
        .route("/api/solve/cancel", post(solve_cancel))
        .route("/api/solve/sync", post(solve_sync))
        .route("/api/solver/settings", put(solver_settings))
        .route("/api/solver/download", post(solver_download))
        .route("/api/mount/slew", post(mount_slew))
        .route("/api/debug/mount/speed-test", post(mount_speed_test))
        .route("/api/mount/stop", post(|s| run(s, Command::MountStop)))
        .route("/api/mount/home", post(mount_home))
        .route("/api/mount/search-home", post(|s, b| mount_motion(s, b, Command::MountSearchHome)))
        .route("/api/mount/park", post(|s, b| mount_motion(s, b, Command::MountPark)))
        .route("/api/mount/unpark", post(|s, b| mount_motion(s, b, Command::MountUnpark)))
        .route("/api/mount/park-position", put(|s, b| mount_motion(s, b, Command::MountSetParkPosition)))
        .route("/api/mount/goto-sun", post(goto_sun))
        .route("/api/debug/mount-query", get(mount_query))
        .route("/api/mount/goto", post(crate::gotoapi::goto))
        .route("/api/mount/flip", post(mount_flip))
        .route("/api/site", put(site_put))
        .route("/api/horizon", get(crate::limits::get).put(crate::limits::put))
        .route("/api/box/time", get(crate::boxtime::get_time))
        .route("/api/box/timezone", put(crate::boxtime::put_timezone))
        .route("/api/box/clock", put(crate::boxtime::put_clock))
        .route("/api/site/handshake", post(crate::sitehandshake::handshake))
        .route("/api/site/handshake/check", post(crate::sitehandshake::check))
        .route("/api/mount/auto-site-time", put(|s, Json(b): Json<AutoSiteBody>| async move { run(s, Command::SetAutoSiteSync { enabled: b.enabled }).await }))
        .route("/api/mount/goto-speed", put(goto_speed_put))
        .route("/api/mount/sync-site-time", post(|s| run(s, Command::SyncSiteTime)))
        .route("/api/tracking/start", post(tracking_start))
        .route("/api/tracking/stop", post(|s| run(s, Command::StopTracking)))
        .route("/api/guiding/calibrate", post(|s| run(s, Command::Calibrate)))
        .route("/api/guiding/start", post(guiding_start))
        .route("/api/guiding/stop", post(|s| run(s, Command::StopGuiding)))
        .route("/api/capture/single", post(capture_single))
        .route("/api/capture/sequence", post(capture_sequence))
        .route("/api/capture/bursts", post(capture_bursts))
        .route("/api/capture/lanes", post(capture_lanes))
        .route("/api/capture/buffer", put(capture_buffer))
        .route("/api/capture/after-burst", put(capture_after_burst))
        .route("/api/capture/direct-io", put(capture_direct_io))
        .route("/api/notices/ack", post(notices_ack))
        .route("/api/capture/flats", post(capture_flats))
        .route("/api/capture/prominence", post(capture_prominence))
        .route("/api/capture/stop", post(|s| run(s, Command::CaptureStop)))
        .route("/api/capture/auto-resume", put(capture_auto_resume))
        .route("/api/capture/resume-pending/cancel", post(|s| run(s, Command::CancelSequenceResume)))
        .route("/api/capture/pause", post(capture_pause))
        .route("/api/capture/resume", post(|s| run(s, Command::CaptureResume)))
        .route("/api/files", get(files))
        .route("/api/live-stack", get(crate::livestack_api::get_status))
        .route("/api/live-stack/picture", get(crate::livestack_api::picture))
        .route("/api/live-stack/start", post(crate::livestack_api::start))
        .route("/api/live-stack/stop", post(crate::livestack_api::stop))
        .route("/api/live-stack/display", put(crate::livestack_api::display))
        .route("/api/live-stack/reset", post(crate::livestack_api::reset))
        .route("/api/live-stack/undo", post(crate::livestack_api::undo))
        .route("/api/live-stack/snapshot", post(crate::livestack_api::snapshot))
        .route("/api/stack", get(crate::stack_api::stack_get))
        .route("/api/stack/config", put(crate::stack_api::stack_config_put))
        .route("/api/stack/restack", post(crate::stack_api::stack_restack))
        .route("/api/stack/measure", get(crate::stack_api::stack_measure_get).post(crate::stack_api::stack_measure))
        .route("/api/stack/seeing", get(crate::stack_best::stack_seeing_get).post(crate::stack_best::stack_seeing))
        .route("/api/stack/best", post(crate::stack_best::stack_best))
        .route("/api/stack/thumb/*path", get(crate::stack_api::stack_thumb))
        .route("/stream.mjpg", get(mjpeg))
        .route("/api/preview/rate", get(preview_rate))
        .route("/snapshot.jpg", get(snapshot))
        .route("/files/*path", get(download))
        .route("/api/camera/manual-exposure", put(camera_manual_exposure))
        .route("/api/camera/expose", post(camera_expose))
        .route("/api/capture/last-exposure", post(capture_last_exposure))
        .route("/api/storage", get(storage_get).put(storage_put))
        .route("/api/storage/reserve", put(storage_reserve))
        .route("/api/storage/eject", post(storage_eject))
        .route("/api/storage/devices", get(crate::transferapi::devices_get))
        .route("/api/transfer", get(crate::transferapi::get))
        .route("/api/transfer/plan", post(crate::transferapi::plan))
        .route("/api/transfer/copy", post(crate::transferapi::copy))
        .route("/api/transfer/move", post(crate::transferapi::move_))
        .route("/api/transfer/cancel", post(crate::transferapi::cancel))
        .route("/api/transfer/resume", post(crate::transferapi::resume))
        .route("/api/flats/applied", put(flats_applied))
        .route("/api/calibration", get(|s| run(s, Command::CalibrationLibrary)))
        .route("/api/calibration/check", post(calibration_check))
        .route("/api/calibration/keep-frames", put(calibration_keep_frames))
        .route("/api/calibration/plan", put(calibration_plan))
        .route("/api/calibration/masters", post(calibration_masters))
        .route("/api/guiding/params", put(guide_params))
        .route("/api/guiding/aggressiveness", put(guide_aggressiveness))
        .route("/api/guiding/real-pulses", put(guide_real_pulses))
        .route("/api/coronagraph", put(coronagraph))
        .route("/api/mount/autoflip", put(mount_autoflip))
        .route("/api/mount/flip/answer", put(mount_flip_answer))
        .route("/api/mount/flip-jump", axum::routing::delete(mount_flip_jump_clear))
        .route("/api/mount/flip-rotation", put(mount_flip_rotation))
        .route("/api/mount/flip-autofocus", put(mount_flip_autofocus))
        .route("/api/colour", put(colour))
        .route("/api/profile", put(profile))
        .route("/api/focus", put(focus))
        .route("/api/catalog/refresh", post(catalog_refresh))
        .route("/api/catalog/export", post(catalog_export))
        .route("/api/tags", get(tags_get).put(tags_put))
        .route("/api/camera/roi", put(camera_roi))
        .route("/api/session-log", put(session_log))
        .route("/api/debug/lost-frames", put(lost_frames))
        .route("/api/debug/state", get(|s| run(s, Command::DebugState)))
        .route("/api/debug/snapshot", post(|s| run(s, Command::DebugSnapshot)))
        .route("/api/debug/logs", get(debug_logs))
        .route("/api/diag", get(crate::diag_api::get))
        .route("/api/diag/collect", post(crate::diag_api::collect))
        .route("/api/diag/download", get(crate::diag_api::download))
        .route("/api/debug/internal/*path", get(debug_internal))
        .route("/api/debug/events", get(debug_events))
        .route("/api/events", get(journal_events))
        .route("/api/debug/mount", get(debug_mount))
        .route("/api/capture/darks", post(capture_darks))
        .route("/api/capture/flat-darks", post(capture_flat_darks))
        .route("/api/darks/applied", put(darks_applied))
        .route("/api/datasheet/:kind", get(datasheet))
        .route("/api/files/stats", get(file_stats))
        .route("/api/files/list", get(crate::browse::files_list))
        .route("/api/files/search", get(crate::browse::files_search))
        .route("/api/files/archive", get(crate::browse::files_archive).post(crate::browse::files_archive_prepare))
        .route("/api/files/delete", post(file_delete))
        .route("/api/files/day-summary", get(crate::dayfolders::day_summary))
        .route("/api/files/delete-day", post(crate::dayfolders::delete_day_route))
        .route("/api/files/remove-empty", post(crate::dayfolders::remove_empty))
        .route("/api/optics", put(optics_put))
        .route("/api/optics/setups", get(setups_list))
        .route("/api/optics/sampling", get(optics_sampling))
        .route("/sky/*rest", get(crate::skyview::serve))
        .route("/api/sky/objects", get(crate::skyapi::objects))
        .route("/api/sky/objects/:id", get(crate::skyapi::object))
        .route("/api/sky/visibility", get(crate::skyapi::visibility))
        .route("/api/sky/setup", get(crate::skyapi::setup))
        .route("/api/sky/colour", get(crate::skycolour::get).delete(crate::skycolour::remove))
        .route("/api/sky/colour/download", post(crate::skycolour::download_start))
        .route("/api/sky/colour/cancel", post(crate::skycolour::download_cancel))
        .route("/api/helper/planet", get(crate::recommend_api::get_route))
        .route("/api/helper/planet/test", post(crate::recommend_api::test_route))
        .route("/api/helper/planet/stop", post(|| crate::recommend_api::stop_route()))
        .route("/api/polar/plan", get(crate::polar::plan_route))
        .route("/api/polar/measure", post(crate::polar::measure_route))
        .route("/api/polar/adjust", post(crate::polar::adjust_route))
        .route("/api/polar/check", post(crate::polar::check_route))
        .route("/api/mount/hand-search/start", post(hand_search_start))
        .route("/api/mount/hand-search/stop", post(hand_search_stop))
        .route("/api/polar/start", post(polar_start))
        .route("/api/polar/continue", post(polar_continue))
        .route("/api/polar/return", post(polar_return))
        .route("/api/polar/measure-again", post(polar_measure_again))
        .route("/api/polar/updates", post(polar_updates))
        .route("/api/polar/finish", post(polar_finish))
        .route("/api/polar/stop", post(polar_stop))
        .route("/api/polar/saved", get(polar_saved))
        .route("/api/sky/framing", get(crate::skyapi::framing))
        .route("/api/sky/tonight", get(crate::skytonight::tonight))
        .route("/api/sky/night", get(crate::skynights::night))
        .route("/api/sky/month", get(crate::skynights::month))
        .route("/api/sky/events", get(crate::skycoming::events))
        .route("/api/sky/moon", get(crate::skycoming::moon))
        .route("/api/overlay", get(crate::overlayapi::overlay))
        .route("/api/sky/darkness", get(crate::skycoming::darkness_get).put(crate::skycoming::darkness_put))
        .route("/api/plans", get(crate::planapi::plans_get).post(crate::planapi::plan_post).layer(axum::extract::DefaultBodyLimit::max(crate::plandoc::MAX_FILE_BYTES)))
        .route("/api/run", post(crate::planrun::start))
        .route("/api/run/:id/resume", post(crate::runresume::route))
        .route("/api/run/:id/wait", post(crate::runresume::wait_route))
        .route("/api/run/:id/pause", post(crate::runcontrol::pause))
        .route("/api/run/:id/skip", post(crate::runcontrol::skip))
        .route("/api/run/:id/autofocus", post(crate::runcontrol::autofocus))
        .route("/api/run/:id/end", post(crate::runcontrol::end))
        .route("/api/run/:id/edit", post(crate::runedit::edit))
        .route("/api/run/:id/undo", post(crate::runedit::undo))
        .route("/api/run/:id/frames", get(crate::imagehistory::get))
        .route("/api/run/:id/frames/keep", post(crate::imagehistory::keep))
        .route("/api/run/:id/frames/:n/thumb.jpg", get(crate::imagehistory::thumb))
        .route("/api/plans/active", put(crate::planapi::active_put).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/plans/import", post(crate::planapi::plan_import).layer(axum::extract::DefaultBodyLimit::max(crate::plandoc::MAX_FILE_BYTES)))
        .route("/api/plans/:id/targets", post(crate::planapi::targets_post).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/plans/:id/check", get(crate::planapi::plan_check))
        .route("/api/plans/:id/progress", get(crate::progress::get))
        .route("/api/plans/:id/export", get(crate::planapi::plan_export))
        .route("/api/plans/:id", get(crate::planapi::plan_get).put(crate::planapi::plan_put).delete(crate::planapi::plan_delete).layer(axum::extract::DefaultBodyLimit::max(crate::plandoc::MAX_FILE_BYTES)))
        .route("/api/sky/user-objects", get(crate::skystoreapi::objects_get).post(crate::skystoreapi::object_post).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/sky/user-objects/copy", post(crate::skystoreapi::object_copy).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/sky/user-objects/:uuid", put(crate::skystoreapi::object_put).delete(crate::skystoreapi::object_delete).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/sky/lists", get(crate::skystoreapi::lists_get).post(crate::skystoreapi::list_post).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/sky/lists/import", post(crate::skyimport::import).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/sky/lists/:uuid/export", get(crate::skyimport::export))
        .route("/api/sky/lists/:uuid", get(crate::skystoreapi::list_get).put(crate::skystoreapi::list_put).delete(crate::skystoreapi::list_delete).layer(axum::extract::DefaultBodyLimit::max(crate::skystore::MAX_BODY_BYTES)))
        .route("/api/power", put(power_put))
        .route("/api/optics/drawing/check", post(drawing_check))
        .route("/api/optics/setups/:name", put(setup_put).delete(setup_delete))
        .route("/api/optics/setups/:name/apply", post(setup_apply))
        .route("/api/optics/setups/:name/guide-offset", put(guide_offset_put).delete(guide_offset_delete))
        .route("/api/optics/setups/:name/guide-offset/correct", post(guide_offset_correct))
        .route("/api/optics/setups/:name/drawing", put(drawing_put).delete(drawing_delete))
        .route("/api/startup", put(startup_put))
        .route("/api/ui", get(ui_get).put(ui_put))
        .route("/api/preview", get(preview_get).put(preview_put))
        .route("/api/auth/login", post(crate::access_http::login))
        .route("/api/auth/logout", post(crate::access_http::logout))
        .route("/api/auth/me", get(crate::access_http::me))
        .route("/api/auth/password", put(crate::access_http::put_password).delete(crate::access_http::delete_password))
        .route("/api/auth/ws-ticket", post(crate::access_http::ws_ticket))
        .route("/api/auth/pairing", post(crate::access_http::pairing_create))
        .route("/api/auth/pairing/:id", get(crate::access_http::pairing_get).delete(crate::access_http::pairing_delete))
        .route("/api/auth/pair", post(crate::access_http::pair))
        .route("/api/auth/sessions", get(crate::access_http::sessions_list))
        .route("/api/auth/sessions/:id", axum::routing::delete(crate::access_http::session_delete))
        .route("/api/auth/tokens", get(crate::access_http::tokens_list).post(crate::access_http::token_create))
        .route("/api/auth/tokens/:id", axum::routing::delete(crate::access_http::token_delete))
        .route("/api/security", get(crate::access_http::security_get).put(crate::access_http::security_put))
        .route("/api/audit", get(crate::access_http::audit_get))
        .route("/api/updates", get(crate::updates::routes::get))
        .route("/api/updates/check", post(crate::updates::routes::check))
        .route("/api/updates/install", post(crate::updates::routes::install).delete(crate::updates::routes::dismiss))
        .route("/api/updates/go-back", post(crate::updates::routes::go_back))
        .route("/api/updates/pin", put(crate::updates::routes::put_pin).delete(crate::updates::routes::delete_pin))
        .route("/api/updates/settings", put(crate::updates::routes::put_settings))
        .route("/api/updates/versions/:version", put(crate::updates::routes::put_version))
        .route("/api/notify", get(crate::notify::get).put(crate::notify::put))
        .route("/api/notify/test", post(crate::notify::test))
        .route("/api/notify/read", post(crate::notify::read))
        .route("/api/computer", get(crate::computer::get))
        .route("/api/computer/antenna", put(crate::computer::antenna))
        .route("/api/computer/restart", post(crate::computer::restart))
        .route("/api/computer/shutdown", post(crate::computer::shutdown))
        .route("/api/power/outputs", get(crate::powerout::routes::get))
        .route("/api/power/outputs/:id", put(crate::powerout::routes::switch))
        .route("/api/power/outputs/:id/config", put(crate::powerout::routes::configure))
        .route("/api/wifi", get(crate::wifi::routes::get))
        .route("/api/network", get(crate::wifi::routes::network))
        .route("/api/wifi/scan", post(crate::wifi::routes::scan))
        .route("/api/wifi/plan", post(crate::wifi::routes::plan))
        .route("/api/wifi/apply", post(crate::wifi::routes::apply))
        .route("/api/wifi/confirm", post(crate::wifi::routes::confirm))
        .route("/api/wifi/revert", post(crate::wifi::routes::revert))
        .route("/api/wifi/hotspot/on", post(crate::wifi::routes::hotspot_on))
        .route("/api/wifi/hotspot/off", post(crate::wifi::routes::hotspot_off))
        .route("/api/wifi/hotspot/extend", post(crate::wifi::routes::hotspot_extend))
        .route("/api/wifi/password", post(crate::wifi::routes::password))
        .route("/api/wifi/reveal", post(crate::wifi::routes::reveal))
        .route("/api/wifi/country", post(crate::wifi::routes::country))
        .route("/api/wifi/unblock", post(crate::wifi::routes::unblock))
        .route("/api/wifi/adopt", post(crate::wifi::routes::adopt))
        .route("/api/secure-address", get(crate::securename::routes::get).put(crate::securename::routes::put))
        .route("/api/secure-address/issue", post(crate::securename::routes::issue))
        .route("/api/secure-address/forget", post(crate::securename::routes::forget))
        .route("/api/remote", get(crate::remote::get))
        .route("/api/remote/identities", put(crate::remote::put_identities))
        .route("/api/box/hostname", put(crate::hostname::put))
        .route("/api/remote/tailscale/:action", post(crate::remote::helper::tailscale_action));
    let app = if state.opts.test_routes {
        app.merge(test_routes())
    } else {
        TEST_ROUTES.iter().fold(app, |a, p| a.route(p, axum::routing::any(test_route_off)))
    };
    // every box is the master of a scope of its own (ADR 0093): its id is made at the first start, so that nothing is moved under it later
    crate::boxinfo::scope_id(state.storage.config_file());
    // the fleet (ADR 0093, addendum of 2026-12-31): always there, no flag
    let app = app.merge(fleet_routes(&state.engine));
    app.fallback_service(spa)
        // innermost: what Windows does not have (ADR 0094), after the caller has been let in
        .layer(axum::middleware::from_fn_with_state(state.opts.desktop(), crate::unsupported::layer))
        .layer(axum::middleware::from_fn(no_stale_pages))
        .layer(axum::middleware::from_fn_with_state(state.opts.updates.clone(), crate::updates::lock_layer))
        .layer(axum::middleware::from_fn_with_state(crate::idempotency::Store::default(), crate::idempotency::layer))
        // outside the idempotency layer: who is calling is decided before any stored answer can be replayed (ADR 0064, decision 8)
        .layer(axum::middleware::from_fn_with_state(state.access.clone(), crate::access_http::layer))
        // outermost: every answer, a refusal and a file download included, carries the page's policy (ADR 0070)
        .layer(axum::middleware::from_fn_with_state(state.opts.secure.clone(), crate::webheaders::layer))
        .with_state(state)
}

/// The page itself (index.html and anything that is not a hashed file under /assets/, an API route or a file download) is never served from
/// a browser's cache or answered 304: every file of a package carries the same fixed date, so a browser that kept yesterday's index.html
/// (Brave did, 2026-12-10) got 304 for today's, found its script gone (404) and showed a black page until a hard reload. The conditional
/// request headers are dropped and no validator is sent, so the page is always read again; hashed files keep their normal caching.
async fn no_stale_pages(mut req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    let path = req.uri().path();
    let page = !(path.starts_with("/api/") || path.starts_with("/files/") || path.starts_with("/assets/") || path.starts_with("/sky/"));
    if page {
        req.headers_mut().remove(header::IF_MODIFIED_SINCE);
        req.headers_mut().remove(header::IF_NONE_MATCH);
    }
    let mut res = next.run(req).await;
    if page {
        res.headers_mut().remove(header::LAST_MODIFIED);
        res.headers_mut().remove(header::ETAG);
        res.headers_mut().insert(header::CACHE_CONTROL, header::HeaderValue::from_static("no-cache, no-store, must-revalidate"));
    }
    res
}

type Res = Response;

/// `POST /api/capture/pause`. During a plan run the engine's pause would drop the filter plan's step: the run has its own pause.
async fn capture_pause(State(st): State<AppState>) -> Res {
    if st.opts.night.hold.load(std::sync::atomic::Ordering::Relaxed) {
        return (StatusCode::CONFLICT, Json(error_body(&crate::msg::keyed("error.run.use_run_pause", &[])))).into_response();
    }
    // Pause finishes the frame (owner, 2026-12-17): with a long exposure running the pause is made when that frame has landed
    let status = st.engine.status_now();
    let exposure_s = status.camera.as_ref().and_then(|c| c.controls.iter().find(|x| x.id == skyctl_core::camera::CTRL_EXPOSURE_US)).map_or(0.0, |x| x.value / 1e6);
    if status.capture.state == "sequence" && !status.capture.paused && exposure_s >= 1.0 {
        if st.opts.night.pause_after_frame.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Json(json!({ "pausing": true })).into_response();
        }
        let (engine, night, done) = (st.engine.clone(), st.opts.night.clone(), status.capture.done);
        tokio::spawn(async move {
            let t0 = std::time::Instant::now();
            let limit = crate::runcontrol::frame_wait(Some(exposure_s));
            loop {
                let s = engine.status_now();
                // the recording ended or was stopped: there is nothing to pause
                if s.capture.state != "sequence" || !night.pause_after_frame.load(std::sync::atomic::Ordering::SeqCst) {
                    break;
                }
                if s.capture.done > done || t0.elapsed() > limit {
                    let _ = engine.call(Command::CapturePause).await;
                    break;
                }
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
            night.pause_after_frame.store(false, std::sync::atomic::Ordering::SeqCst);
        });
        return Json(json!({ "pausing": true })).into_response();
    }
    run(State(st), Command::CapturePause).await
}

async fn run(State(st): State<AppState>, cmd: Command) -> Res {
    match st.engine.call(cmd).await {
        Ok(v) => Json(v).into_response(),
        // a refusal because a dark or flat run holds the camera's settings is a conflict with the state of the box, not a bad request
        Err(e) if crate::msg::lookup(&e).is_some_and(|(k, _)| matches!(k.as_str(), "error.not_while_a_dark_or_flat_is_being_taken" | "error.cooler_warming_up" | "error.warmup_running" | "error.warmup_not_while_recording" | "error.warmup_cooler_is_off")) => (StatusCode::CONFLICT, Json(error_body(&e))).into_response(),
        // a camera stuck for a moment inside its driver is not a bad request: the same one is accepted a few seconds later (issue #1300)
        Err(e) if crate::engine::is_camera_busy(&e) => engine_busy(&e),
        Err(e) => (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response(),
    }
}

/// 503 with `Retry-After`: the camera is busy in its driver; try the same request again in a few seconds.
fn engine_busy(e: &str) -> Response {
    // the text is the keyed message without the "camera: " prefix the error type adds, so the page can translate it
    let text = crate::msg::keyed(if e.contains("did not answer in time") { "error.camera_busy_timeout" } else { "error.camera_busy" }, &[]);
    let mut r = (StatusCode::SERVICE_UNAVAILABLE, Json(error_body(&text))).into_response();
    r.headers_mut().insert(header::RETRY_AFTER, axum::http::HeaderValue::from_static("3"));
    r
}

/// `{"error": "<English>"}`, and `key` and `params` next to it when the error has a key (ADR 0053): the page translates by key.
pub fn error_body(e: &str) -> Value {
    let mut b = json!({ "error": e });
    if let Some((k, p)) = crate::msg::lookup(e) {
        b["key"] = json!(k);
        b["params"] = Value::Object(p);
    }
    b
}

async fn status(State(st): State<AppState>) -> Json<Value> {
    let mut s = st.engine.status_now();
    crate::boxinfo::stamp(&mut s, st.storage.config_file(), st.engine.journal.box_id());
    stamp_access(&mut s, &st.access);
    crate::night::stamp(&mut s, &st.opts.night);
    st.access.stamp_remote_run(&mut s);
    crate::downloads::stamp(&mut s, &st.opts.downloads);
    crate::transfer::stamp(&mut s, st.storage.config_file());
    crate::wifi::stamp(&mut s, &st.opts.wifi);
    crate::powerout::stamp(&mut s, &st.opts.power);
    crate::securename::stamp(&mut s, &st.opts.secure);
    s.phone_blocked = st.opts.reach.get();
    crate::rig::stamp(&mut s, st.storage.config_file());
    Json(serde_json::to_value(s).unwrap_or_default())
}

/// `access` and `pairing` on a status: filled on the HTTP side, the same for every caller (the page learns its own role from `GET /api/auth/me`).
fn stamp_access(s: &mut crate::status::Status, access: &crate::access_http::Access) {
    s.fleet = Some(true);
    s.access = Some(access.status());
    s.pairing = access.pairing_status();
}

async fn ws(State(st): State<AppState>, axum::Extension(who): axum::Extension<crate::access_http::Principal>, up: WebSocketUpgrade) -> Res {
    let (every, missed) = (st.opts.ws_ping_interval, st.opts.ws_missed_pings);
    let access = st.access.clone();
    let night = st.opts.night.clone();
    let downloads = st.opts.downloads.clone();
    let wifi = st.opts.wifi.clone();
    let power = st.opts.power.clone();
    let secure = st.opts.secure.clone();
    let screens = st.opts.screens.clone();
    up.on_upgrade(move |sock| ws_loop(sock, st.engine.clone(), st.storage.config_file().to_path_buf(), access, night, downloads, wifi, power, secure, st.opts.reach.clone(), screens, who, every, missed))
}

/// `GET /api/events?since=<seq>&limit=<n>&epoch=<id>`: the journal (ADR 0054). Events after `since`, oldest first; `gap` when the ring no
/// longer holds the first one wanted, or (`epoch_changed`) when `epoch` is given and is not this run of the server (the seqs started again).
/// An event worth telling also carries `story` (`story.rs`).
async fn journal_events(State(st): State<AppState>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let j = &st.engine.journal;
    let since: u64 = q.get("since").and_then(|v| v.parse().ok()).unwrap_or(0);
    let limit: usize = q.get("limit").and_then(|v| v.parse().ok()).unwrap_or(crate::journal::DEFAULT_LIMIT);
    // a wrong or old epoch is a normal answer (200) with a gap and the events from the start of the ring, never an error
    let changed = q.get("epoch").is_some_and(|e| e != j.epoch());
    let page = j.since(if changed { 0 } else { since }, limit);
    let gap = if changed { Some(crate::journal::gap_json(j.epoch(), 1, page.head, "epoch_changed")) } else { page.gap.map(|(a, b)| crate::journal::gap_json(j.epoch(), a, b, "aged_out")) };
    let site = st.engine.status.borrow().site.as_ref().filter(|s| s.latitude.is_finite() && s.longitude.is_finite()).map(|s| (s.latitude, s.longitude));
    let mut events = page.events;
    events.iter_mut().for_each(|e| crate::story::tell(e, site));
    Json(json!({ "box_id": j.box_id(), "epoch": j.epoch(), "head": page.head, "more": page.more, "events": events, "gap": gap }))
}

async fn ws_loop(mut sock: WebSocket, engine: crate::engine::Handle, config_file: PathBuf, access: std::sync::Arc<crate::access_http::Access>, night: std::sync::Arc<crate::night::Night>, downloads: std::sync::Arc<crate::downloads::DownloadGovernor>, wifi: std::sync::Arc<crate::wifi::Wifi>, power: crate::powerout::Power, secure: crate::securename::SecureName, reach: std::sync::Arc<crate::wifi::winnet::Reach>, screens: std::sync::Arc<crate::rig::Screens>, who: crate::access_http::Principal, ping_every: Duration, missed_pings: u32) {
    // keep-alive: a ping every `ping_every`; a client that has said nothing for `missed_pings` intervals is gone (a dead link that never closed)
    let mut ping = tokio::time::interval_at(tokio::time::Instant::now() + ping_every, ping_every);
    ping.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    let mut last_heard = std::time::Instant::now();
    let mut rx = engine.status.clone();
    let mut jrx = engine.journal.subscribe();
    let mut was_stalled: bool;
    let mut feed = JournalFeed::default();
    let mut skip_status = false;
    let screen = screens.connect();
    // a key of another box's page gets the status it may see and no events (their details name addresses and files), whatever it asks for
    let remote = access.is_bound(&who);
    loop {
        // signed out, token revoked, password changed: what the credential opened is closed with it (it wakes at least once a second)
        if !access.principal_alive(&who) {
            let _ = sock.send(Message::Close(None)).await;
            return;
        }
        if !skip_status {
            let mut now = rx.borrow_and_update().clone();
            engine.mark_stall(&mut now);
            crate::boxinfo::stamp(&mut now, &config_file, engine.journal.box_id());
            stamp_access(&mut now, &access);
            crate::night::stamp(&mut now, &night);
            access.stamp_remote_run(&mut now);
            crate::downloads::stamp(&mut now, &downloads);
            crate::transfer::stamp(&mut now, &config_file);
            crate::wifi::stamp(&mut now, &wifi);
            crate::powerout::stamp(&mut now, &power);
            crate::securename::stamp(&mut now, &secure);
            now.phone_blocked = reach.get();
            crate::rig::stamp(&mut now, &config_file);
            if let Some(a) = now.access.as_mut() { a.watching = Some(screen.others()); }
            was_stalled = now.engine_stalled_s.is_some();
            let txt = if remote { serde_json::to_value(&now).map(|v| crate::remoteview::status_view(&v).to_string()).unwrap_or_default() } else { serde_json::to_string(&now).unwrap_or_default() };
            if sock.send(Message::Text(txt)).await.is_err() {
                return;
            }
        } else {
            was_stalled = engine.heartbeat.stalled_s(crate::heartbeat::STALL_AFTER).is_some();
        }
        skip_status = false;
        tokio::select! {
            r = rx.changed() => { if r.is_err() { return; } }
            // a frozen engine publishes nothing: look once a second, and say so (the page counts the seconds) only while it is stalled
            _ = tokio::time::sleep(Duration::from_secs(1)) => { if engine.heartbeat.age() <= crate::heartbeat::STALL_AFTER && !was_stalled { continue; } }
            // events are not throttled like the status (a flood is capped per second, with a gap marker)
            _ = jrx.changed(), if feed.cursor.is_some() => {
                if feed.pump(&mut sock, &engine.journal).await.is_err() { return; }
                skip_status = true;
                continue;
            }
            _ = ping.tick() => {
                if last_heard.elapsed() > ping_every * missed_pings { log::info!("status socket dropped: nothing heard for {} pings", missed_pings); return; }
                if sock.send(Message::Ping(Vec::new())).await.is_err() { return; }
                skip_status = true;
                continue;
            }
            m = sock.recv() => match m {
                None | Some(Err(_)) | Some(Ok(Message::Close(_))) => return,
                Some(Ok(Message::Text(t))) => {
                    last_heard = std::time::Instant::now();
                    if !remote && feed.hello(&t, &mut sock, &engine.journal).await.is_err() { return; }
                    skip_status = true;
                    continue;
                }
                // a pong (the answer to our ping) or anything else a client sends: it is alive
                _ => { last_heard = std::time::Instant::now(); skip_status = true; continue; }
            },
        }
        // at most ~7 updates/s per client
        tokio::time::sleep(Duration::from_millis(140)).await;
    }
}

/// What one WebSocket client has been sent of the journal (ADR 0054). Nothing but the bare status is sent until the client says
/// `{"type":"hello","resume":{"epoch":"...","since":N}}` (the `resume` is optional: without it the client gets live events only); a client that
/// never says hello (every page loaded before the journal existed) gets exactly the stream it always got. After a hello every journal message
/// has a top-level `type`: `welcome`, `event`, `gap`. The status stays bare. A hello carries no secret (authentication is at the upgrade).
#[derive(Default)]
struct JournalFeed {
    /// The seq of the last event sent (or skipped with a gap marker); None until the client said hello.
    cursor: Option<u64>,
    window_start: Option<std::time::Instant>,
    sent_in_window: usize,
}

impl JournalFeed {
    async fn hello(&mut self, text: &str, sock: &mut WebSocket, j: &crate::journal::Journal) -> Result<(), axum::Error> {
        let Ok(v) = serde_json::from_str::<Value>(text) else { return Ok(()) };
        if v.get("type").and_then(Value::as_str) != Some("hello") { return Ok(()) }
        let welcome = json!({ "type": "welcome", "proto": 1, "box_id": j.box_id(), "epoch": j.epoch(), "head": j.head(),
            "server_time_unix_ms": chrono::Utc::now().timestamp_millis(), "role": "admin" });
        sock.send(Message::Text(welcome.to_string())).await?;
        match v.get("resume") {
            None => self.cursor = Some(j.head()),
            Some(r) => {
                let since = r.get("since").and_then(Value::as_u64).unwrap_or(0);
                if r.get("epoch").and_then(Value::as_str).is_none_or(|e| e == j.epoch()) {
                    self.cursor = Some(since.min(j.head()));
                } else {
                    // the server restarted (or the client's epoch is made up): its seqs mean nothing now. Say so, then send what this run has journalled.
                    self.cursor = Some(0);
                    sock.send(Message::Text(crate::journal::gap_json(j.epoch(), 1, j.head(), "epoch_changed").to_string())).await?;
                }
            }
        }
        self.pump(sock, j).await
    }

    async fn pump(&mut self, sock: &mut WebSocket, j: &crate::journal::Journal) -> Result<(), axum::Error> {
        loop {
            let Some(cur) = self.cursor else { return Ok(()) };
            let page = j.since(cur, crate::journal::DEFAULT_LIMIT);
            if let Some((a, b)) = page.gap {
                sock.send(Message::Text(crate::journal::gap_json(j.epoch(), a, b, "aged_out").to_string())).await?;
            }
            let mut dropped: Option<(u64, u64)> = None;
            let mut last = cur;
            for e in page.events {
                let seq = e["seq"].as_u64().unwrap_or(last);
                if self.window_start.is_none_or(|t| t.elapsed() >= Duration::from_secs(1)) {
                    self.window_start = Some(std::time::Instant::now());
                    self.sent_in_window = 0;
                }
                if self.sent_in_window >= crate::journal::WS_EVENTS_PER_SECOND {
                    dropped = Some(dropped.map_or((seq, seq), |(a, _)| (a, seq)));
                } else {
                    if let Some((a, b)) = dropped.take() {
                        sock.send(Message::Text(crate::journal::gap_json(j.epoch(), a, b, "dropped").to_string())).await?;
                    }
                    self.sent_in_window += 1;
                    let mut e = e;
                    if let Some(o) = e.as_object_mut() { o.insert("type".into(), json!("event")); }
                    sock.send(Message::Text(e.to_string())).await?;
                }
                last = seq;
            }
            if let Some((a, b)) = dropped {
                sock.send(Message::Text(crate::journal::gap_json(j.epoch(), a, b, "dropped").to_string())).await?;
            }
            self.cursor = Some(last);
            if !page.more { return Ok(()); }
        }
    }
}

#[derive(Deserialize)]
struct OpenCamera { driver: String, id: String }
async fn camera_open(s: State<AppState>, Json(b): Json<OpenCamera>) -> Res {
    run(s, Command::OpenCamera { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize, Default)]
struct StarGuideStartBody { source: Option<String> }
/// Starts the star guider on the guide camera (ADR 0083). `status.guide` has its state.
async fn star_guide_start(s: State<AppState>, body: Option<Json<StarGuideStartBody>>) -> Res {
    run(s, Command::StarGuideStart { source: body.and_then(|b| b.0.source) }).await
}

/// The star guider's corrections for the guide camera and mount in use (ADR 0083).
async fn star_guide_settings_get(s: State<AppState>) -> Res {
    run(s, Command::StarGuideSettings(Default::default())).await
}
async fn star_guide_settings_put(s: State<AppState>, Json(b): Json<crate::starsettings::Patch>) -> Res {
    run(s, Command::StarGuideSettings(b)).await
}

#[derive(Deserialize)]
struct GuideAssistantBody { seconds: Option<f64>, #[serde(default)] backlash: bool }

async fn guide_assistant_start(State(st): State<AppState>, body: Option<Json<GuideAssistantBody>>) -> Res {
    let b = body.map(|b| b.0).unwrap_or(GuideAssistantBody { seconds: None, backlash: false });
    // a plan run that is going is paused first (the page does that): its frames would be taken unguided, and the mount would move under them
    let status = st.engine.status_now();
    let going = status.plan_run.as_ref().is_some_and(|r| !matches!(r.state, "paused" | "done" | "ended" | "stopped" | "failed"));
    // a filter plan is between frames too: only the pause of its plan run holds it
    let filters = status.plan_run.as_ref().is_none_or(|r| r.state != "paused") && status.filter_plan.as_ref().is_some_and(|p| p.phase == "running");
    if going || filters {
        return (StatusCode::CONFLICT, Json(error_body(&crate::msg::keyed("error.guide.assistant_run", &[])))).into_response();
    }
    run(State(st), Command::GuideAssistantStart { seconds: b.seconds.unwrap_or(180.0), backlash: b.backlash }).await
}

#[derive(Deserialize)]
struct StarGuideDitherBody { arcsec: Option<f64>, seed: Option<u64>, tolerance_px: Option<f64>, settle_s: Option<f64>, timeout_s: Option<f64>, #[serde(default)] restart_walk: bool, mode: Option<String>, #[serde(default)] ra_only: bool }
/// One dither through the star guider (ADR 0083, G7).
async fn star_guide_dither(s: State<AppState>, body: Option<Json<StarGuideDitherBody>>) -> Res {
    let b = body.map(|b| b.0).unwrap_or(StarGuideDitherBody { arcsec: None, seed: None, tolerance_px: None, settle_s: None, timeout_s: None, restart_walk: false, mode: None, ra_only: false });
    let pattern = match b.mode.as_deref() { None => None, Some(w) => match skyctl_tracking::stardither::DitherPattern::from_word(w) { Some(p) => Some(p), None => return (StatusCode::BAD_REQUEST, Json(error_body(&crate::msg::keyed("error.guide.dither_mode", &[])))).into_response() } };
    run(s, Command::StarGuideDither { arcsec: b.arcsec.unwrap_or(10.0), seed: b.seed.unwrap_or(1), tolerance_px: b.tolerance_px, settle_s: b.settle_s, timeout_s: b.timeout_s, restart_walk: b.restart_walk, pattern, ra_only: b.ra_only }).await
}

#[derive(Deserialize)]
struct GuideCameraConnectBody { driver: String, id: String }
async fn guide_camera_connect(s: State<AppState>, Json(b): Json<GuideCameraConnectBody>) -> Res {
    run(s, Command::GuideCameraConnect { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize)]
struct GuideCameraSettingsBody { exposure_s: Option<f64>, gain: Option<f64>, binning: Option<u32>, focal_mm: Option<f64>, pixel_um: Option<f64> }
async fn guide_camera_settings(s: State<AppState>, Json(b): Json<GuideCameraSettingsBody>) -> Res {
    run(s, Command::GuideCameraSettings { exposure_s: b.exposure_s, gain: b.gain, binning: b.binning, focal_mm: b.focal_mm, pixel_um: b.pixel_um }).await
}

/// The last guide camera picture (ADR 0083): read only, stretched for the screen; 204 while there is none.
async fn guide_jpg(State(st): State<AppState>) -> Res {
    match st.engine.guide_preview.borrow().clone() {
        Some(j) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], j.to_vec()).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

#[derive(Deserialize)]
struct OpenWheelBody { driver: String, id: String }
async fn filter_wheel_open(s: State<AppState>, Json(b): Json<OpenWheelBody>) -> Res {
    run(s, Command::OpenFilterWheel { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize)]
struct WheelSelectBody { slot: Option<u32>, name: Option<String> }
/// Turns the filter wheel to a slot (from 0) or to a filter by name; it returns at once and the status follows the turn.
async fn filter_wheel_select(s: State<AppState>, Json(b): Json<WheelSelectBody>) -> Res {
    run(s, Command::FilterWheelSelect { slot: b.slot, name: b.name }).await
}

#[derive(Deserialize)]
struct OpenRotatorBody { driver: String, id: String }
async fn rotator_open(s: State<AppState>, Json(b): Json<OpenRotatorBody>) -> Res {
    run(s, Command::OpenRotator { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize)]
struct RotatorMoveBody { to: Option<f64>, by: Option<f64>, sky: Option<f64> }
/// Turns the rotator to an angle (`to`), a sky angle (`sky`) or by an amount (`by`); it returns at once and the status follows the move.
async fn rotator_move(s: State<AppState>, Json(b): Json<RotatorMoveBody>) -> Res {
    run(s, Command::RotatorMove { to: b.to, by: b.by, sky: b.sky }).await
}

#[derive(Deserialize)]
struct RotatorSettingsBody { reverse: Option<bool>, label: Option<String> }
async fn rotator_settings(s: State<AppState>, Json(b): Json<RotatorSettingsBody>) -> Res {
    run(s, Command::RotatorSettings { reverse: b.reverse, label: b.label }).await
}

#[derive(Deserialize)]
struct RotatorSyncBody { sky: f64 }
async fn rotator_sync(s: State<AppState>, Json(b): Json<RotatorSyncBody>) -> Res {
    run(s, Command::RotatorSync { sky_deg: b.sky }).await
}

#[derive(Deserialize)]
struct OpenCoverBody { driver: String, id: String }
async fn flat_cover_connect(s: State<AppState>, Json(b): Json<OpenCoverBody>) -> Res {
    run(s, Command::OpenFlatCover { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize)]
struct CoverCapBody { open: bool }
/// Opens or closes the flat cover's cap; it returns at once and the status follows the move.
async fn flat_cover_cap(s: State<AppState>, Json(b): Json<CoverCapBody>) -> Res {
    run(s, Command::FlatCoverCap { open: b.open }).await
}

#[derive(Deserialize)]
struct CoverLightBody { on: Option<bool>, brightness: Option<u32> }
async fn flat_cover_light(s: State<AppState>, Json(b): Json<CoverLightBody>) -> Res {
    run(s, Command::FlatCoverLight { on: b.on, brightness: b.brightness }).await
}

#[derive(Deserialize)]
struct WheelSettingsBody { names: Option<Vec<String>>, slots: Option<u32> }
async fn filter_wheel_settings(s: State<AppState>, Json(b): Json<WheelSettingsBody>) -> Res {
    run(s, Command::FilterWheelSettings { names: b.names, slots: b.slots }).await
}

#[derive(Deserialize)]
struct OpenFocuserBody { driver: String, id: String }
async fn focuser_open(s: State<AppState>, Json(b): Json<OpenFocuserBody>) -> Res {
    run(s, Command::OpenFocuser { driver: b.driver, id: b.id }).await
}

#[derive(Deserialize)]
struct FocuserMoveBody { to: Option<u32>, by: Option<i32> }
/// Moves the focuser to a position (`to`) or by some steps (`by`, negative is inward); it returns at once and the status follows the move.
async fn focuser_move(s: State<AppState>, Json(b): Json<FocuserMoveBody>) -> Res {
    run(s, Command::FocuserMove { to: b.to, by: b.by }).await
}

#[derive(Deserialize)]
struct PowerOffBody { enabled: bool }
/// Arms or disarms switching the camera's cooler off when a recording finishes by itself.
async fn cooler_off_put(s: State<AppState>, Json(b): Json<PowerOffBody>) -> Res {
    run(s, Command::SetCoolerOffWhenDone { enabled: b.enabled }).await
}
/// Arms or disarms powering the Pi off when a recording finishes by itself.
async fn power_off_put(s: State<AppState>, Json(b): Json<PowerOffBody>) -> Res {
    run(s, Command::SetPowerOff { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct EclipseBody { mode: Option<String>, trace: Option<bool> }
/// Eclipse mode (`auto`, `off`, `force`) and whether a debug trace is collected by itself when an eclipse is possible.
async fn eclipse_put(s: State<AppState>, Json(b): Json<EclipseBody>) -> Res {
    run(s, Command::SetEclipse { mode: b.mode, trace: b.trace }).await
}

#[derive(Deserialize)]
struct RehearsalBody { action: String, mode: Option<String>, totality_s: Option<f64>, depth_pct: Option<f64>, speed: Option<f64> }
/// Rehearses an eclipse on the simulated camera (`{"action":"start","mode":"total","totality_s":240,"speed":10}`, or `{"action":"stop"}`).
async fn eclipse_rehearsal(s: State<AppState>, Json(b): Json<RehearsalBody>) -> Res {
    run(s, Command::EclipseRehearsal { action: b.action, mode: b.mode, totality_s: b.totality_s, depth_pct: b.depth_pct, speed: b.speed }).await
}

#[derive(Deserialize)]
struct PointingBody { #[serde(default)] learn: bool, #[serde(default)] clear: bool }
/// The mount's pointing offset (ADR 0047): `{"learn":true}` takes the centred object now, `{"clear":true}` forgets what was learned. Moves nothing.
async fn pointing_offset(s: State<AppState>, Json(b): Json<PointingBody>) -> Res {
    run(s, Command::PointingOffset { learn: b.learn, clear: b.clear }).await
}

#[derive(Deserialize)]
struct SyncBody { target: String, #[serde(default)] allow_unsynced_clock: bool, #[serde(default)] centred: bool }
/// Tells the mount that where it points now is where `target` is (the Sun, the Moon or a planet): the object must be centred in the picture. A sync
/// moves nothing; later Go to's land closer. Refused while the mount moves, after it tracked across the meridian, or with the object off the axis.
/// With `"centred": true` (the Moon only) the middle of the picture is taken as the Moon's centre, for a Moon larger than the field where there is no limb to find.
async fn mount_sync(s: State<AppState>, Json(b): Json<SyncBody>) -> Res {
    run(s, Command::MountSync { target: b.target, allow_unsynced_clock: b.allow_unsynced_clock, centred: b.centred }).await
}

#[derive(Deserialize)]
struct BinningBody { bin: u32 }
/// The camera's hardware binning (`{"bin": 2}`): reads out the whole sensor at that binning. Refused while recording, or when the camera does not take it.
async fn camera_binning(s: State<AppState>, Json(b): Json<BinningBody>) -> Res {
    run(s, Command::SetBinning { bin: b.bin }).await
}

#[derive(Deserialize)]
struct ReadModeBody { index: usize }
/// The camera's read mode (`{"index": 2}`, an index of `status.camera.choices[0].options`): the camera starts again. Refused while recording, and by a camera with fewer than two.
async fn camera_read_mode(s: State<AppState>, Json(b): Json<ReadModeBody>) -> Res {
    run(s, Command::SetReadMode { index: b.index }).await
}

#[derive(Deserialize)]
struct SolveSyncBody { goto: Option<String>, #[serde(default)] confirm: bool, #[serde(default)] allow_unsynced_clock: bool }
/// After a plate solve: tells the mount where the picture points. With `goto` it then slews to that target, which moves the mount: `confirm` is then required.
async fn solve_sync(s: State<AppState>, body: Option<Json<SolveSyncBody>>) -> Res {
    let b = body.map(|b| b.0).unwrap_or(SolveSyncBody { goto: None, confirm: false, allow_unsynced_clock: false });
    if b.goto.is_some() && !b.confirm {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "the Go to moves the mount: send {\"confirm\": true}" }))).into_response();
    }
    run(s, Command::SolveSync { goto: b.goto, allow_unsynced_clock: b.allow_unsynced_clock }).await
}

/// The longest focal length and the storage limit for plate solving's index files; the answer has the bands that come to.
async fn solver_settings(s: State<AppState>, Json(b): Json<crate::solverdata::SolverSettings>) -> Res {
    run(s, Command::SolverSettings { settings: b }).await
}

#[derive(Deserialize)]
struct SolverDownloadBody { action: String }
/// Starts or stops the background download of the index files (`{"action":"start"|"stop"}`).
async fn solver_download(s: State<AppState>, Json(b): Json<SolverDownloadBody>) -> Res {
    run(s, Command::SolverDownload { action: b.action }).await
}

#[derive(Deserialize)]
struct EclipseNextQuery { days: Option<f64> }
/// The next eclipse of the Sun at the site (`?days=` to look ahead, default 800): kind, contact times (UTC Unix seconds), depth and the Sun's height.
async fn eclipse_next(s: State<AppState>, axum::extract::Query(q): axum::extract::Query<EclipseNextQuery>) -> Res {
    run(s, Command::EclipseNext { days: q.days.unwrap_or(800.0) }).await
}

#[derive(Deserialize)]
struct AutofocusBody { span: Option<u32>, points: Option<u32>, bursts: Option<u32>, mode: Option<String> }
/// `mode` `find` (the default for `{}`): a wide pass, then a fine one round its result, then a check against where it started; `refocus`: a narrow
/// careful run round here that keeps a new place only when it is no worse; `sweep` (the default when `span`, `points` or `bursts` is given and `mode` is
/// not): one plain sweep across `span` steps either side of where the focuser is (default 400) in `points` positions (default 9), `bursts` scores
/// averaged at each (default 2, up to 12), then to the peak. `span`, `points` and `bursts` override a mode's own. The status (`focuser.autofocus`) follows it.
async fn autofocus_start(s: State<AppState>, Json(b): Json<AutofocusBody>) -> Res {
    run(s, Command::AutofocusStart { span: b.span, points: b.points, bursts: b.bursts, mode: b.mode }).await
}

#[derive(Deserialize)]
struct FocusRangesBody { find: Option<u32>, refocus: Option<u32> }
/// The ranges of Find focus and Refocus (steps either side); 0 clears one.
async fn focus_ranges(s: State<AppState>, Json(b): Json<FocusRangesBody>) -> Res {
    run(s, Command::SetFocusRanges { find: b.find, refocus: b.refocus }).await
}

#[derive(Deserialize)]
struct RefocusRecordingBody { enabled: Option<bool>, trigger: Option<String>, interval_min: Option<u32>, softer_pct: Option<u32>, try_now: Option<bool> }
/// Refocus during a recording: on or off, the trigger, the interval, the threshold.
async fn refocus_recording(s: State<AppState>, Json(b): Json<RefocusRecordingBody>) -> Res {
    run(s, Command::SetRefocusRecording { enabled: b.enabled, trigger: b.trigger, interval_min: b.interval_min, softer_pct: b.softer_pct, try_now: b.try_now }).await
}

#[derive(Deserialize)]
struct FocuserSettingsBody { max_step: Option<u32>, backlash: Option<u32>, reverse: Option<bool>, beep: Option<bool>, position: Option<u32> }
async fn focuser_settings(s: State<AppState>, Json(b): Json<FocuserSettingsBody>) -> Res {
    run(s, Command::FocuserSettings { max_step: b.max_step, backlash: b.backlash, reverse: b.reverse, beep: b.beep, position: b.position }).await
}

#[derive(Deserialize)]
struct Control { id: String, value: f64 }
async fn camera_control(s: State<AppState>, Json(b): Json<Control>) -> Res {
    run(s, Command::SetControl { id: b.id, value: b.value }).await
}

#[derive(Deserialize)]
struct CoolerBody {
    on: Option<bool>,
    target_c: Option<f64>,
    fan: Option<bool>,
    heater: Option<bool>,
}
async fn camera_cooler(s: State<AppState>, Json(b): Json<CoolerBody>) -> Res {
    if b.on.is_none() && b.target_c.is_none() && b.fan.is_none() && b.heater.is_none() {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "nothing to change: give on, target_c, fan or heater" }))).into_response();
    }
    if b.target_c.is_some_and(|t| !t.is_finite() || !(-100.0..=60.0).contains(&t)) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "target_c must be a temperature in degrees Celsius" }))).into_response();
    }
    let req = skyctl_core::CoolerRequest { on: b.on, target_c: b.target_c, fan: b.fan, heater: b.heater };
    run(s, Command::SetCooler { req }).await
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct WarmupBody {
    minutes: Option<u32>,
    then: Option<String>,
}
/// Warm the camera up (ADR 0099): `{minutes?: 5..30, then?: "stay" | "disconnect"}`. A refusal because of a recording or a warm-up already running is a 409.
async fn camera_warmup(s: State<AppState>, body: Option<Json<WarmupBody>>) -> Res {
    let b = body.map(|j| j.0).unwrap_or_default();
    let then = match b.then.as_deref() {
        None => crate::engine::WarmThen::Stay,
        Some(t) => match crate::engine::WarmThen::parse(t).filter(|t| *t != crate::engine::WarmThen::Shutdown) {
            Some(t) => t,
            None => return (StatusCode::BAD_REQUEST, Json(json!({ "error": "then must be \"stay\" or \"disconnect\"" }))).into_response(),
        },
    };
    run(s, Command::WarmUp { minutes: b.minutes, then, by: "person" }).await
}
/// Cancels a warm-up: the cooler holds the target it reached.
async fn camera_warmup_cancel(s: State<AppState>) -> Res { run(s, Command::CancelWarmUp).await }

#[derive(Deserialize)]
struct MountConnect { driver: String, device: Option<String>, transport: Option<String> }

/// Maps the request to the device string the engine stores: a serial path as is (USB, the old form), or
/// `ble:<address>` for Bluetooth.
fn connect_device(transport: Option<&str>, device: Option<String>) -> Result<Option<String>, String> {
    let device = device.filter(|d| !d.is_empty());
    match transport.unwrap_or("usb") {
        "usb" | "serial" => Ok(device),
        "ble" => {
            let a = device.ok_or("Bluetooth needs the mount's address (scan first)")?;
            let a = a.strip_prefix(skyctl_mount::BLE_PREFIX).unwrap_or(&a).to_uppercase();
            if !skyctl_mount::ble::is_address(&a) {
                return Err(format!("not a Bluetooth address: {a:?}"));
            }
            Ok(Some(format!("{}{a}", skyctl_mount::BLE_PREFIX)))
        }
        other => Err(format!("unknown transport {other:?} (usb or ble)")),
    }
}

async fn mount_connect(s: State<AppState>, Json(b): Json<MountConnect>) -> Res {
    match connect_device(b.transport.as_deref(), b.device) {
        Ok(device) => run(s, Command::ConnectMount { driver: b.driver, device }).await,
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

/// Nearby Bluetooth mounts (takes about 6 seconds). Does not go through the engine thread.
async fn mount_scan() -> Res {
    static SCANNING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if SCANNING.swap(true, std::sync::atomic::Ordering::SeqCst) {
        return (StatusCode::CONFLICT, Json(json!({ "error": "a scan is already running" }))).into_response();
    }
    let r = tokio::task::spawn_blocking(|| skyctl_mount::ble::scan(Duration::from_secs(6))).await;
    SCANNING.store(false, std::sync::atomic::Ordering::SeqCst);
    match r {
        Ok(Ok(devs)) => Json(json!(devs)).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e.to_string() }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct TrackBody { enabled: Option<bool>, rate: Option<skyctl_core::TrackingRate> }
async fn mount_tracking(s: State<AppState>, Json(b): Json<TrackBody>) -> Res {
    run(s, Command::MountTracking { enabled: b.enabled, rate: b.rate }).await
}

/// DEBUG ONLY (issue #367): the body is checked here for its shape and by the engine for its limits; every field is required.
#[derive(Deserialize)]
struct SpeedTestBody { /** `ra` or `dec` (`primary`, `secondary`) */ axis: String, /** whole number, 400 to 800 times sidereal */ multiple: i64, /** 0.5 to 3 */ duration_s: f64, /** must be `true` */ #[serde(default)] unloaded: bool }
/// Runs one axis of a Sky-Watcher at a multiple of sidereal for a short time and answers what it counted. Not in the app. Refusals because of what the
/// box is doing answer 409; a body outside the limits answers 400.
async fn mount_speed_test(State(st): State<AppState>, Json(b): Json<SpeedTestBody>) -> Res {
    let axis = match b.axis.as_str() {
        "ra" | "primary" => Axis::Primary,
        "dec" | "secondary" => Axis::Secondary,
        _ => return (StatusCode::BAD_REQUEST, Json(json!({ "error": "axis must be \"ra\" or \"dec\"" }))).into_response(),
    };
    match st.engine.call(Command::MountSpeedTest { axis, multiple: b.multiple, duration_s: b.duration_s, unloaded: b.unloaded }).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => {
            let refused = crate::msg::lookup(&e).is_some_and(|(k, _)| matches!(k.as_str(), "error.speed_test.recording" | "error.speed_test.run" | "error.speed_test.guiding" | "error.speed_test.slewing"
                | "error.speed_test.tracking_target" | "error.speed_test.parked" | "error.speed_test.doubt" | "error.speed_test.not_skywatcher" | "error.no_mount_connected"));
            (if refused { StatusCode::CONFLICT } else { StatusCode::BAD_REQUEST }, Json(error_body(&e))).into_response()
        }
    }
}

#[derive(Deserialize)]
struct Slew { axis: Axis, /** signed multiples of sidereal; 0 stops */ speed: f64, /** dead-man lease in ms (200 to 5000): the same request again renews it; without one the move runs until stopped */ lease_ms: Option<u64>, /** with `lease_ms`: only extend a running lease at this speed, never start a move (answers `{"renewed":false}` otherwise) */ #[serde(default)] renew: bool }
async fn mount_slew(s: State<AppState>, Json(b): Json<Slew>) -> Res {
    run(s, Command::MountSlew { axis: b.axis, speed: b.speed, lease_ms: b.lease_ms, renew: b.renew }).await
}

#[derive(Deserialize)]
struct TrackStart { mode: String, x: Option<f64>, y: Option<f64>, radius: Option<f64> }
async fn tracking_start(s: State<AppState>, Json(b): Json<TrackStart>) -> Res {
    run(s, Command::StartTracking { mode: b.mode, x: b.x, y: b.y, radius: b.radius }).await
}

#[derive(Deserialize, Default)]
struct GuideStart { #[serde(default)] center: bool }
async fn guiding_start(s: State<AppState>, body: Option<Json<GuideStart>>) -> Res {
    run(s, Command::StartGuiding { center: body.map(|b| b.0.center).unwrap_or(false) }).await
}

#[derive(Deserialize)]
struct Single { name: Option<String>, format: Option<String> }
async fn capture_single(s: State<AppState>, Json(b): Json<Single>) -> Res {
    run(s, Command::CaptureSingle { name: b.name, format: b.format }).await
}

#[derive(Deserialize)]
struct Sequence { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, format: Option<String>, on_full: Option<String>, #[serde(default)] home_when_done: bool, filter: Option<String>, #[serde(default)] until_stopped: bool }
async fn capture_sequence(s: State<AppState>, Json(b): Json<Sequence>) -> Res {
    let (st, frames, filter) = (s.0.clone(), b.frames, b.filter.clone());
    let r = run(s, Command::CaptureBursts { name: b.name, frames: b.frames, seconds: b.seconds, interval_s: None, bursts: None, format: b.format, on_full: b.on_full, home_when_done: b.home_when_done, until_stopped: b.until_stopped, filter: b.filter }).await;
    // the recording gets a run id, so that its frames are in Image history (`handrun.rs`)
    if r.status().is_success() {
        crate::handrun::watch(&st, frames, filter);
    }
    r
}

#[derive(Deserialize)]
struct LanesBody { name: Option<String>, kind: Option<String>, cycle_interval_s: Option<f64>, lanes: Vec<crate::engine::LaneSpec>, cycles: Option<u32>, format: Option<String>, on_full: Option<String>, #[serde(default)] home_when_done: bool }
/// HDR bracketing lanes: each lane has its own exposure and output directory.
async fn capture_lanes(s: State<AppState>, Json(b): Json<LanesBody>) -> Res {
    run(s, Command::CaptureLanes { name: b.name, kind: b.kind, cycle_interval_s: b.cycle_interval_s, lanes: b.lanes, cycles: b.cycles, format: b.format, on_full: b.on_full, home_when_done: b.home_when_done }).await
}

#[derive(Deserialize)]
struct Bursts { name: Option<String>, frames: Option<u32>, seconds: Option<f64>, interval_s: f64, bursts: Option<u32>, format: Option<String>, on_full: Option<String>, #[serde(default)] home_when_done: bool, filter: Option<String> }
async fn capture_bursts(s: State<AppState>, Json(b): Json<Bursts>) -> Res {
    run(s, Command::CaptureBursts { name: b.name, frames: b.frames, seconds: b.seconds, interval_s: Some(b.interval_s), bursts: b.bursts, format: b.format, on_full: b.on_full, home_when_done: b.home_when_done, until_stopped: false, filter: b.filter }).await
}

async fn capture_after_burst(s: State<AppState>, Json(b): Json<serde_json::Value>) -> Res {
    run(s, Command::SetAfterBurst { patch: b }).await
}

#[derive(Deserialize)]
struct DirectIoBody { enabled: bool }
/// Write recordings with O_DIRECT instead of through the page cache (refused if the drive does not allow it).
async fn capture_direct_io(s: State<AppState>, Json(b): Json<DirectIoBody>) -> Res {
    run(s, Command::SetDirectIo { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct AutoResumeBody { enabled: Option<bool>, window_min: Option<u32> }
/// Resume an interrupted sequence by itself: the switch and how old a plan may be (minutes).
async fn capture_auto_resume(s: State<AppState>, Json(b): Json<AutoResumeBody>) -> Res {
    run(s, Command::SetSequenceResume { enabled: b.enabled, window_min: b.window_min }).await
}

#[derive(Deserialize)]
struct AckBody { id: Option<u64> }
async fn notices_ack(s: State<AppState>, Json(b): Json<AckBody>) -> Res {
    run(s, Command::AckNotices { id: b.id }).await
}

#[derive(Deserialize)]
struct Buffer { mb: u64 }
async fn capture_buffer(s: State<AppState>, Json(b): Json<Buffer>) -> Res {
    run(s, Command::SetBuffer { mb: b.mb }).await
}

#[derive(Deserialize)]
struct Prominence { name: Option<String>, factor: Option<f64> }
async fn capture_prominence(s: State<AppState>, Json(b): Json<Prominence>) -> Res {
    run(s, Command::CaptureProminence { name: b.name, factor: b.factor.unwrap_or(8.0) }).await
}

#[derive(Deserialize)]
struct Flats { name: Option<String>, frames: u32, level: Option<f64> }
async fn capture_flats(s: State<AppState>, Json(b): Json<Flats>) -> Res {
    run(s, Command::CaptureFlats { name: b.name, frames: b.frames, level: b.level }).await
}

/// Lists capture files (two levels deep: date folder / file).
async fn files(State(st): State<AppState>) -> Json<Value> {
    let mut out = vec![];
    if let Ok(days) = std::fs::read_dir(st.storage.dir()) {
        for day in days.flatten().filter(|d| d.path().is_dir()) {
            let dname = day.file_name().to_string_lossy().to_string();
            if let Ok(fs) = std::fs::read_dir(day.path()) {
                for f in fs.flatten() {
                    if let Ok(md) = f.metadata() {
                        // a PNG burst is a folder of frames: report its frame count and total size
                        let fname = f.file_name().to_string_lossy().to_string();
                        let session_kind = ["hdr", "prominence"].into_iter().find(|k| fname.starts_with(&format!("{k}_")));
                        let (mut size, mut folder_files, mut lanes) = (md.len(), None, vec![]);
                        if md.is_dir() {
                            let items: Vec<_> = std::fs::read_dir(f.path()).map(|d| d.flatten().collect()).unwrap_or_default();
                            size = items.iter().filter_map(|i| i.metadata().ok()).filter(|m| m.is_file()).map(|m| m.len()).sum();
                            folder_files = Some(items.len());
                            if session_kind.is_some() {
                                // an HDR / prominence session: one sub-folder per lane, each with one recording per cycle
                                for l in items.iter().filter(|i| i.path().is_dir()) {
                                    let lname = l.file_name().to_string_lossy().trim_start_matches("lane-").to_string();
                                    let mut files = vec![];
                                    for r in std::fs::read_dir(l.path()).into_iter().flatten().flatten() {
                                        if let Ok(m) = r.metadata() {
                                            if m.is_file() && r.path().extension().is_some_and(|e| e != "json") {
                                                files.push(json!({ "path": format!("{dname}/{fname}/{}/{}", l.file_name().to_string_lossy(), r.file_name().to_string_lossy()), "size": m.len() }));
                                            }
                                        }
                                    }
                                    files.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
                                    let lsize: u64 = files.iter().filter_map(|x| x["size"].as_u64()).sum();
                                    size += lsize;
                                    lanes.push(json!({ "name": lname, "size": lsize, "files": files }));
                                }
                                lanes.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
                                folder_files = Some(lanes.iter().map(|l| l["files"].as_array().map_or(0, |f| f.len())).sum());
                            }
                        }
                        out.push(json!({
                            "path": format!("{dname}/{}", f.file_name().to_string_lossy()),
                            "size": size,
                            "folder_files": folder_files,
                            "kind": session_kind,
                            "lanes": lanes,
                            "modified": md.modified().ok().and_then(|m| m.duration_since(std::time::UNIX_EPOCH).ok()).map(|d| d.as_secs()),
                        }));
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| b["path"].as_str().cmp(&a["path"].as_str()));
    Json(json!(out))
}

async fn snapshot(State(st): State<AppState>) -> Res {
    if !st.demand.wanted() {
        st.demand.want_snapshot();
        tokio::time::sleep(Duration::from_millis(250)).await; // let a fresh frame come through
    } else {
        st.demand.want_snapshot();
    }
    match st.engine.preview.borrow().clone() {
        Some(j) => ([(header::CONTENT_TYPE, "image/jpeg"), (header::CACHE_CONTROL, "no-store")], j.to_vec()).into_response(),
        None => StatusCode::NO_CONTENT.into_response(),
    }
}

/// multipart/x-mixed-replace stream; works in a plain <img> tag.
async fn mjpeg(State(st): State<AppState>, axum::Extension(who): axum::Extension<crate::access_http::Principal>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Res {
    const B: &str = "skyctlframe";
    // ?fps=N caps this viewer's frame rate (saves Wi-Fi bandwidth)
    let min_gap = q.get("fps").and_then(|v| v.parse::<f64>().ok()).filter(|f| *f >= 0.5).map(|f| Duration::from_secs_f64(1.0 / f.min(30.0)));
    let rx = st.engine.preview.clone();
    let guard = (st.demand.viewer(), crate::viewrate::Counted::open(q.get("view").map(String::as_str)));
    let access = st.access.clone();
    let stream = futures_util::stream::unfold((rx, std::time::Instant::now() - Duration::from_secs(10), guard), move |(mut rx, mut last, guard)| {
        let (access, who) = (access.clone(), who.clone());
        async move {
        loop {
            // the view ends with the session that opened it (looked at least once a second, also when the camera sends nothing)
            if !access.principal_alive(&who) {
                return None;
            }
            match tokio::time::timeout(Duration::from_secs(1), rx.changed()).await {
                Err(_) => continue,
                Ok(Err(_)) => return None,
                Ok(Ok(())) => {}
            }
            if min_gap.is_some_and(|g| last.elapsed() < g) {
                continue;
            }
            let jpg = rx.borrow_and_update().clone();
            if let Some(j) = jpg {
                last = std::time::Instant::now();
                let mut chunk = format!("--{B}\r\nContent-Type: image/jpeg\r\nContent-Length: {}\r\n\r\n", j.len()).into_bytes();
                chunk.extend_from_slice(&j);
                chunk.extend_from_slice(b"\r\n");
                guard.1.frame();
                return Some((Ok::<_, std::convert::Infallible>(chunk), (rx, last, guard)));
            }
        }
        }
    });
    Response::builder()
        .header(header::CONTENT_TYPE, format!("multipart/x-mixed-replace; boundary={B}"))
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from_stream(stream))
        .unwrap()
}

/// The frame rate one open live view is getting (`?view=`, the name it gave the stream): the stats on the picture show it.
async fn preview_rate(axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Res {
    Json(json!({ "fps": q.get("view").and_then(|v| crate::viewrate::rate(v)) })).into_response()
}

/// Serves a capture file from the *current* storage directory (it can change at run time).
async fn download(State(st): State<AppState>, axum::extract::Path(path): axum::extract::Path<String>, req: axum::extract::Request) -> Res {
    if path.split('/').any(|c| c == ".." || c.is_empty() || c.starts_with('.')) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    // `?device=<id>`: a file of another drive's folder (the file manager's Places)
    let device_id = axum::extract::Query::<std::collections::HashMap<String, String>>::try_from_uri(req.uri()).ok().and_then(|q| q.0.get("device").cloned());
    let device = match crate::transferapi::root_for(&st, device_id.as_deref()).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    // never the box's own files, whatever the capture folder is or links to
    let allowed = match &device {
        None => st.storage.capture_path(&path).is_ok(),
        Some(root) => crate::devices::path_under(root, &path).is_ok_and(|p| !st.storage.is_protected(&p)),
    };
    if !allowed {
        return StatusCode::NOT_FOUND.into_response();
    }
    let (mut parts, body) = req.into_parts();
    parts.uri = match format!("/{path}").parse() {
        Ok(u) => u,
        Err(_) => return StatusCode::BAD_REQUEST.into_response(),
    };
    // a download waits for its turn and gives way to a capture (downloads.rs)
    let ticket = st.opts.downloads.admit().await;
    let serve_root = device.unwrap_or_else(|| st.storage.dir());
    match ServeDir::new(serve_root).oneshot(axum::http::Request::from_parts(parts, body)).await {
        Ok(r) => {
            let (head, body) = r.into_parts();
            let rx = st.engine.status.clone();
            axum::response::Response::from_parts(head, st.opts.downloads.pace(ticket, Body::new(body), move || crate::downloads::capture_busy(&rx.borrow())))
        }
        Err(e) => match e {},
    }
}

#[derive(Deserialize)]
struct ManualExposure { enabled: bool }
/// Long exposure mode on or off: the camera exposes only when asked, or all the time.
async fn camera_manual_exposure(s: State<AppState>, Json(b): Json<ManualExposure>) -> Res {
    run(s, Command::SetManualExposure { enabled: b.enabled }).await
}
/// One exposure (long exposure mode): shown on the live view, kept for a plate solve.
#[derive(Deserialize)]
struct LastExposure { format: Option<String> }
/// Saves the picture of the last exposure (long exposure mode), as FITS (default) or PNG.
async fn capture_last_exposure(s: State<AppState>, body: Option<Json<LastExposure>>) -> Res {
    run(s, Command::SaveLastExposure { format: body.and_then(|b| b.0.format) }).await
}
#[derive(Deserialize, Default)]
struct SolveBody { #[serde(default)] blind: bool }
/// Plate solve the picture on the screen; `{"blind": true}` solves without the optical setup's scale (an unknown or wrong focal length).
async fn plate_solve(s: State<AppState>, body: Option<Json<SolveBody>>) -> Res {
    run(s, Command::PlateSolve { blind: body.map(|b| b.0.blind).unwrap_or(false) }).await
}
#[derive(Deserialize)]
struct SimSolveDelay { seconds: f64 }
/// For tests: how long the simulated plate solve takes.
async fn sim_solve_delay(s: State<AppState>, Json(b): Json<SimSolveDelay>) -> Res {
    run(s, Command::SimSolveDelay { seconds: b.seconds }).await
}
/// For tests: forgets the last plate solve and the finished runs, and puts the simulated solver back.
async fn sim_reset(s: State<AppState>) -> Res {
    s.opts.night.forget_results();
    run(s, Command::SimReset).await
}
#[derive(Deserialize)]
struct CollimStart { telescope: String }
/// `GET /api/collimation`: the session while one runs, else what the active optical setup remembers.
async fn collim_get(State(st): State<AppState>) -> Res {
    let s = st.engine.status_now();
    Json(json!({ "running": s.collimation.is_some(), "collimation": s.collimation, "saved": s.collimation_saved })).into_response()
}
/// `POST /api/collimation/start {telescope}`: starts the collimation aid on the camera's live video.
async fn collim_start(s: State<AppState>, Json(b): Json<CollimStart>) -> Res {
    run(s, Command::Collimation(CollimCmd::Start { telescope: b.telescope })).await
}
#[derive(Deserialize)]
struct CollimTeach { step: String }
/// `POST /api/collimation/teach {step}`: one step of teaching the screws.
async fn collim_teach(s: State<AppState>, Json(b): Json<CollimTeach>) -> Res {
    run(s, Command::Collimation(CollimCmd::Teach { step: b.step })).await
}
#[derive(Deserialize)]
struct CollimSide { step: String }
/// `POST /api/collimation/side {step}`: a Newtonian's check on the other side of focus (`begin`, `take`, `back`, `cancel`).
async fn collim_side(s: State<AppState>, Json(b): Json<CollimSide>) -> Res {
    run(s, Command::Collimation(CollimCmd::Side { step: b.step })).await
}
/// `GET /api/collimation/ring.png`: the averaged ring (the window round the star) as a grey PNG.
async fn collim_ring(State(st): State<AppState>) -> Res {
    use base64::Engine as _;
    match st.engine.call(Command::Collimation(CollimCmd::Ring)).await {
        Ok(v) => match v["png"].as_str().and_then(|p| base64::engine::general_purpose::STANDARD.decode(p).ok()) {
            Some(bytes) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "no-store")], bytes).into_response(),
            None => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": "no picture" }))).into_response(),
        },
        Err(e) => (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response(),
    }
}
#[derive(Deserialize)]
struct SimCollim { screw: Option<String>, quarters: Option<f64>, star_x: Option<f64>, star_y: Option<f64>, side: Option<f64>, reset: Option<bool> }
/// For tests and the simulator: turn a screw of the made-up telescope of the collimation scene, move its star or start again.
async fn sim_collimation(s: State<AppState>, Json(b): Json<SimCollim>) -> Res {
    let screw = b.screw.as_deref().and_then(|l| ["A", "B", "C"].iter().position(|x| *x == l));
    let star = match (b.star_x, b.star_y) { (Some(x), Some(y)) => Some((x, y)), _ => None };
    run(s, Command::Collimation(CollimCmd::SimTurn { screw, quarters: b.quarters.unwrap_or(0.0), star_px: star, side: b.side, reset: b.reset.unwrap_or(false) })).await
}
/// Stops the plate solve that is running.
async fn solve_cancel(s: State<AppState>) -> Res {
    run(s, Command::SolveCancel).await
}
#[derive(Deserialize)]
struct SimSolveScale { scale_arcsec_px: Option<f64> }
/// For tests: the scale the simulated plate solve answers.
async fn sim_solve_scale(s: State<AppState>, Json(b): Json<SimSolveScale>) -> Res {
    run(s, Command::SimSolveScale { scale: b.scale_arcsec_px }).await
}
#[derive(Deserialize)]
struct SimPolarBody {
    /// `false` removes the simulated polar axis (the simulated mount goes back to a perfect one that does not follow a slew).
    #[serde(default = "yes")]
    enabled: bool,
    /// How far the axis is too high / east of the pole (the true pole, or the refracted one with `aim_refracted_pole`), arcminutes on the sky.
    /// Both are required to set an axis (an empty body changes nothing: the route walk of the tests sends one, and the hook is process-wide).
    alt_error_arcmin: Option<f64>,
    az_error_arcmin: Option<f64>,
    /// Noise on each coordinate of the simulated solve, arcseconds.
    #[serde(default)]
    solve_noise_arcsec: f64,
    /// What the "screws" have moved the axis since (up, east), arcminutes: change them while the live loop runs.
    #[serde(default)]
    screw_alt_arcmin: f64,
    #[serde(default)]
    screw_az_arcmin: f64,
    /// The place the geometry is for; the box's own site when left out.
    #[serde(default)]
    latitude_deg: Option<f64>,
    #[serde(default)]
    longitude_east_deg: Option<f64>,
    /// The errors are measured from the refracted pole (what `/api/polar/measure` aims at by default) instead of the true one (the default, the pole the run aims at).
    #[serde(default)]
    aim_refracted_pole: bool,
    /// The next this many simulated solves find nothing (the run retries, then fails with a reason).
    #[serde(default)]
    fail_solves: u32,
}
fn yes() -> bool { true }
/// For tests: the simulated mount gets a real polar axis and the simulated plate solve is computed from it (`polar::simulated_fix`).
async fn sim_polar(State(st): State<AppState>, Json(b): Json<SimPolarBody>) -> Res {
    if !b.enabled {
        skyctl_mount::simulator::set_sim_polar(None);
        return (StatusCode::OK, Json(json!({ "enabled": false }))).into_response();
    }
    let (Some(alt_err), Some(az_err)) = (b.alt_error_arcmin, b.az_error_arcmin) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "alt_error_arcmin and az_error_arcmin are required" }))).into_response();
    };
    let site = st.engine.status.borrow().site.as_ref().map(|x| (x.latitude, x.longitude));
    let (Some(lat), Some(lon)) = (b.latitude_deg.or(site.map(|x| x.0)), b.longitude_east_deg.or(site.map(|x| x.1))) else {
        return (StatusCode::CONFLICT, Json(crate::api::error_body(&crate::msg::keyed("polar.error.no_site", &[])))).into_response();
    };
    let all = [alt_err, az_err, b.solve_noise_arcsec, b.screw_alt_arcmin, b.screw_az_arcmin, lat, lon];
    if !all.iter().all(|v| v.is_finite()) || b.solve_noise_arcsec < 0.0 || alt_err.abs() > 6000.0 || az_err.abs() > 6000.0 || lat.abs() > 90.0 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "values out of range" }))).into_response();
    }
    crate::polar::set_sim_fail_solves(b.fail_solves);
    skyctl_mount::simulator::set_sim_polar(Some(skyctl_mount::simulator::SimPolar {
        alt_error_arcmin: alt_err, az_error_arcmin: az_err, solve_noise_arcsec: b.solve_noise_arcsec,
        screw_alt_arcmin: b.screw_alt_arcmin, screw_az_arcmin: b.screw_az_arcmin, latitude_deg: lat, longitude_east_deg: lon, aim_refracted_pole: b.aim_refracted_pole, for_sky: None,
    }));
    (StatusCode::OK, Json(json!({ "enabled": true, "latitude_deg": lat, "longitude_east_deg": lon }))).into_response()
}
/// The polar alignment run (PA-3, `engine/polar.rs`): `status.polar` is its state; these routes are the only things that start, continue and end it.
#[derive(Deserialize)]
struct PolarStartBody {
    /// `box` (the box turns the mount's right-ascension axis) or `hand` (the person does, and says when).
    #[serde(default = "polar_box")]
    mode: String,
    /// `west` or `east`.
    direction: String,
    #[serde(default = "polar_step")]
    step_deg: f64,
    #[serde(default)]
    tube_side: Option<String>,
    #[serde(default)]
    counterweight_down: bool,
    #[serde(default = "polar_margin")]
    margin_deg: f64,
    /// The person has been told the direction and the whole turn and said yes (required when the box turns the mount).
    #[serde(default)]
    confirm: bool,
}
fn polar_box() -> String { "box".into() }
fn polar_step() -> f64 { 30.0 }
fn polar_margin() -> f64 { 5.0 }
fn polar_dir(s: &str) -> Option<skyctl_sky::polar::Direction> {
    match s { "west" => Some(skyctl_sky::polar::Direction::West), "east" => Some(skyctl_sky::polar::Direction::East), _ => None }
}
#[derive(Deserialize, Default)]
struct HandSearchBody { #[serde(default)] max_looks: Option<usize>, #[serde(default)] radius_deg: Option<f64>, #[serde(default)] allow_unsynced_clock: bool }
/// Starts the search for a target by hand: a spiral of Go tos around where the mount points (issue #1333). Moves the mount.
async fn hand_search_start(s: State<AppState>, body: axum::body::Bytes) -> Res {
    let b: HandSearchBody = if body.iter().all(|c| c.is_ascii_whitespace()) { HandSearchBody::default() } else {
        match serde_json::from_slice(&body) { Ok(b) => b, Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("not valid JSON: {e}") }))).into_response() }
    };
    run(s, Command::HandSearchStart { max_looks: b.max_looks, radius_deg: b.radius_deg, allow_unsynced_clock: b.allow_unsynced_clock }).await
}
async fn hand_search_stop(s: State<AppState>) -> Res { run(s, Command::HandSearchStop).await }
async fn polar_start(s: State<AppState>, Json(b): Json<PolarStartBody>) -> Res {
    let bad = |key: &str| (StatusCode::BAD_REQUEST, Json(error_body(&crate::msg::keyed(key, &[])))).into_response();
    let Some(direction) = polar_dir(&b.direction) else { return bad("polar.check.bad_direction") };
    let mode = match b.mode.as_str() { "box" => crate::polarrun::Mode::Box, "hand" => crate::polarrun::Mode::Hand, _ => return bad("polar.run.bad_mode") };
    if !b.margin_deg.is_finite() || !(0.0..=30.0).contains(&b.margin_deg) || !b.step_deg.is_finite() { return bad("polar.check.bad_step") }
    let tube_side = match b.tube_side.as_deref() { None => None, Some(t) => match polar_dir(t) { Some(d) => Some(d), None => return bad("polar.check.bad_direction") } };
    let req = crate::engine::RunReq { mode, direction, step_deg: b.step_deg, tube_side, counterweight_down: b.counterweight_down, confirm: b.confirm, margin_deg: b.margin_deg, settle_s: None, idle_stop_s: None, turn_cap_s: None };
    run(s, Command::PolarStart(Box::new(req))).await
}
async fn polar_continue(s: State<AppState>) -> Res { run(s, Command::PolarContinue).await }
#[derive(Deserialize, Default)]
struct PolarConfirm { #[serde(default)] confirm: bool }
async fn polar_return(s: State<AppState>, Json(b): Json<PolarConfirm>) -> Res { run(s, Command::PolarReturn { confirm: b.confirm }).await }
async fn polar_measure_again(s: State<AppState>, Json(b): Json<PolarConfirm>) -> Res { run(s, Command::PolarMeasureAgain { confirm: b.confirm }).await }
#[derive(Deserialize)]
struct PolarUpdatesBody { on: bool }
async fn polar_updates(s: State<AppState>, Json(b): Json<PolarUpdatesBody>) -> Res { run(s, Command::PolarUpdates { on: b.on }).await }
async fn polar_finish(s: State<AppState>) -> Res { run(s, Command::PolarFinish).await }
async fn polar_stop(s: State<AppState>) -> Res { run(s, Command::PolarStop).await }
/// What the polar alignment remembers for the optical setup in use (`polarsaved.rs`): the settings of the last run and the last results, newest first.
async fn polar_saved(State(st): State<AppState>) -> Json<serde_json::Value> {
    let file = st.storage.config_file();
    let setup = crate::setups::Setups::load(file).active;
    let e = crate::polarsaved::load(file, setup.as_deref());
    Json(json!({ "setup": setup, "settings": e.settings, "last": e.results.first(), "results": e.results }))
}
async fn camera_expose(s: State<AppState>) -> Res {
    run(s, Command::Expose).await
}

async fn storage_get(State(st): State<AppState>) -> Response {
    // the folder's size is counted in the background and only while nothing is recorded; the answer never waits for the drive for more than 1.5 s
    let rx = st.engine.status.clone();
    st.storage.refresh_folder_used(move || rx.borrow().capture.state != "idle");
    match st.storage.snapshot(std::time::Duration::from_millis(1500), |s| json!({ "current": s.info(), "candidates": s.candidates() })).await {
        Some(v) => Json(v).into_response(),
        None => (StatusCode::SERVICE_UNAVAILABLE, Json(json!({ "error": "the drive did not answer yet" }))).into_response(),
    }
}

#[derive(Deserialize)]
struct StoragePath {
    #[serde(default)]
    path: String,
    /// A device of `GET /api/storage/devices` instead of a path: its own SkyCtl folder is used (ADR 0096, the folder rule).
    #[serde(default)]
    device: Option<String>,
    /// With `device`: copy the darks and flats library of the capture drive to the new one right after the switch (one transfer job).
    #[serde(default)]
    with_calibration: bool,
}
async fn storage_put(State(st): State<AppState>, axum::Extension(who): axum::Extension<crate::access_http::Principal>, Json(mut b): Json<StoragePath>) -> Res {
    if st.engine.status.borrow().capture.state != "idle" {
        return (StatusCode::CONFLICT, Json(json!({ "error": "a capture is running" }))).into_response();
    }
    let mut old_capture: Option<String> = None;
    if let Some(id) = b.device.clone() {
        let st2 = st.clone();
        let found = tokio::task::spawn_blocking(move || crate::devices::discover(&st2.storage)).await.unwrap_or_default();
        let Some(d) = found.iter().find(|d| d.id == id) else { return (StatusCode::NOT_FOUND, Json(crate::api::error_body(&crate::msg::keyed("error.transfer.unknown_device", &[])))).into_response() };
        if d.read_only || d.duplicate_id {
            return (StatusCode::BAD_REQUEST, Json(crate::api::error_body(&d.problem.clone().unwrap_or_else(|| crate::msg::keyed("transfer.check.read_only", &[("drive", d.label.clone())]))))).into_response();
        }
        old_capture = found.iter().find(|x| x.capture).map(|x| x.id.clone());
        b.path = d.root.display().to_string();
    }
    let s = st.storage.clone();
    let admin = who.is_admin();
    let (want_library, new_device) = (b.with_calibration, b.device.clone());
    match tokio::task::spawn_blocking(move || s.select_as(std::path::Path::new(&b.path), admin)).await {
        Ok(Ok(info)) => {
            let mut v = json!(info);
            if want_library {
                if let (Some(from), Some(to)) = (old_capture, new_device) {
                    v["library_copy"] = crate::transferapi::start_library_copy(&st, &from, &to).await;
                }
            }
            Json(v).into_response()
        }
        Ok(Err(e)) => (if e.starts_with("only an admin") { StatusCode::FORBIDDEN } else { StatusCode::BAD_REQUEST }, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct ReserveBody { gb: f64 }
/// How much of the internal disk is always kept free (2 to 100 GB).
async fn storage_reserve(State(st): State<AppState>, Json(b): Json<ReserveBody>) -> Res {
    match st.storage.set_reserve_gb(b.gb) {
        Ok(gb) => Json(json!({ "reserve_gb": gb })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

const CATALOG: &str = include_str!("../data/catalog.json");

/// Device card data: what the device reports now (`live`) and the vendor catalog entry matching it (`catalog`, or null).
async fn datasheet(State(st): State<AppState>, axum::extract::Path(kind): axum::extract::Path<String>) -> Res {
    let cat: Value = serde_json::from_str(CATALOG).unwrap_or_default();
    let status = st.engine.status.borrow().clone();
    let (live, name, list) = match kind.as_str() {
        "camera" => {
            let Some(c) = &status.camera else { return (StatusCode::NOT_FOUND, Json(json!({ "error": "no camera open" }))).into_response() };
            (json!({ "model": c.name, "width": c.width, "height": c.height, "bits": (c.bits > 0).then_some(c.bits), "pixel_um": status.optics.pixel_size_um }), c.name.clone(), "cameras")
        }
        "mount" => {
            let Some(m) = &status.mount else { return (StatusCode::NOT_FOUND, Json(json!({ "error": "no mount connected" }))).into_response() };
            (json!({ "model": m.info, "tracking": m.tracking }), m.info.clone(), "mounts")
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    // the longest matching name wins ("Apollo-M MINI" beats "Apollo-M")
    let lname = name.to_lowercase();
    let entry = cat[list].as_array().and_then(|a| a.iter().filter(|e| e["match"].as_str().is_some_and(|m| lname.contains(&m.to_lowercase()))).max_by_key(|e| e["match"].as_str().map_or(0, str::len))).cloned();
    Json(json!({ "live": live, "catalog": entry })).into_response()
}

#[derive(Deserialize)]
struct GuideParamsBody { window_s: f64, deadband_px: f64, gain: f64, speed: f64, fast_speed: f64, fast_above_px: f64, pause_while_recording: Option<bool> }
async fn guide_params(s: State<AppState>, Json(b): Json<GuideParamsBody>) -> Res {
    run(s, Command::SetGuideParams { window_s: b.window_s, deadband_px: b.deadband_px, gain: b.gain, speed: b.speed, fast_speed: b.fast_speed, fast_above_px: b.fast_above_px, pause_while_recording: b.pause_while_recording }).await
}

/// "Real-length pulses" (issue #540): guide pulses as long as the calibrated rate asks (each command at most 2.5 s, re-issued back to back), over a USB
/// mount link only; over Bluetooth the 0.4 s cap stays. Off by default.
#[derive(Deserialize)]
struct RealPulsesBody { enabled: bool }
async fn guide_real_pulses(s: State<AppState>, Json(b): Json<RealPulsesBody>) -> Res {
    run(s, Command::SetGuideRealPulses { enabled: b.enabled }).await
}

/// The Aggressiveness slider (0 gentle ... 100 firm): the window, dead band, gain and fast threshold from one number, by the mapping in
/// `skyctl_tracking::aggressiveness` (the Moon profile has its own, whose firm end is the Moon's preset). The speeds and the pause switch are kept.
/// A running guider takes the numbers at its next judgement. Answers with what was set.
#[derive(Deserialize)]
struct AggressivenessBody { level: f64 }
async fn guide_aggressiveness(s: State<AppState>, Json(b): Json<AggressivenessBody>) -> Res {
    use skyctl_tracking::aggressiveness::{tuning, Baseline};
    if !(0.0..=100.0).contains(&b.level) {
        return (StatusCode::BAD_REQUEST, Json(error_body("level must be between 0 and 100"))).into_response();
    }
    let st = s.engine.status.borrow().clone();
    let baseline = match st.profile { "moon" => Baseline::Moon, "planet" => Baseline::Planet, _ => Baseline::Standard };
    let t = tuning(b.level, baseline);
    let cur = &st.guide_params;
    let res = s.engine.call(Command::SetGuideParams { window_s: t.window_s, deadband_px: t.deadband_px, gain: t.gain, speed: cur.speed, fast_speed: cur.fast_speed, fast_above_px: t.fast_above_px, pause_while_recording: None }).await;
    match res {
        Ok(_) => Json(json!({ "level": b.level, "baseline": match baseline { Baseline::Moon => "moon", Baseline::Planet => "planet", Baseline::Standard => "standard" }, "window_s": t.window_s, "deadband_px": t.deadband_px, "gain": t.gain, "fast_above_px": t.fast_above_px })).into_response(),
        Err(e) => (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response(),
    }
}

#[derive(Deserialize)]
struct DarksBody { name: Option<String>, frames: Option<u32>, series: Option<Vec<crate::engine::DarkRequest>> }
async fn capture_darks(s: State<AppState>, Json(b): Json<DarksBody>) -> Res {
    match b.series {
        Some(series) => run(s, Command::CaptureDarkSeries { name: b.name, frames: b.frames, series }).await,
        None => run(s, Command::CaptureDarks { name: b.name, frames: b.frames }).await,
    }
}
#[derive(Deserialize)]
struct CheckBody { lanes: Vec<crate::engine::CheckLane> }
async fn calibration_check(s: State<AppState>, Json(b): Json<CheckBody>) -> Res {
    if b.lanes.len() > 16 {
        return (StatusCode::BAD_REQUEST, Json(error_body(&crate::msg::keyed("error.a_dark_series_needs_1_to", &[])))).into_response();
    }
    run(s, Command::CalibrationCheck { lanes: b.lanes }).await
}
#[derive(Deserialize)]
struct FlatDarksBody { flat: Option<String>, frames: Option<u32> }
async fn capture_flat_darks(s: State<AppState>, Json(b): Json<FlatDarksBody>) -> Res {
    run(s, Command::CaptureFlatDarks { flat: b.flat, frames: b.frames }).await
}
async fn darks_applied(s: State<AppState>, Json(b): Json<FlatApplied>) -> Res {
    run(s, Command::SetDarkApplied { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct SessionLogBody { enabled: bool, frame_every_s: Option<f64> }
async fn session_log(s: State<AppState>, Json(b): Json<SessionLogBody>) -> Res {
    run(s, Command::SetSessionLog { enabled: b.enabled, frame_every_s: b.frame_every_s }).await
}

/// The OpenAPI 3.1 description of this API (see `openapi.rs`).
async fn openapi_json() -> Json<Value> {
    Json(crate::openapi::document())
}

/// A browsable page over the description, grouped by safety tag.
async fn openapi_docs() -> axum::response::Html<&'static str> {
    axum::response::Html(crate::openapi::DOCS_PAGE)
}

/// Lists the files in the logs folder (events, session logs, lost-frame pictures), newest first; fetch them from /files/<path>.
async fn debug_logs(State(st): State<AppState>) -> Json<Value> {
    let root = st.storage.dir();
    let mut out: Vec<(std::time::SystemTime, String, u64, &'static str)> = Vec::new();
    for (base, label, prefix) in [(root.join("logs"), "drive", root.clone()), (st.storage.internal_log_dir(), "internal", st.storage.internal_log_dir())] {
        let mut stack = vec![base];
        while let Some(d) = stack.pop() {
            let Ok(rd) = std::fs::read_dir(&d) else { continue };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() { stack.push(p); continue }
                if let (Ok(m), Ok(rel)) = (e.metadata(), p.strip_prefix(&prefix)) {
                    let rel = rel.to_string_lossy().into_owned();
                    out.push((m.modified().unwrap_or(std::time::UNIX_EPOCH), if label == "internal" { format!("internal/{rel}") } else { rel }, m.len(), label));
                }
            }
        }
    }
    out.sort_by(|a, b| b.0.cmp(&a.0));
    out.truncate(500);
    Json(json!(out.into_iter().map(|(t, p, n, w)| json!({ "path": p, "bytes": n, "where": w, "modified_unix": t.duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) })).collect::<Vec<_>>()))
}

/// Serves a file of the internal logs (events, mount commands): `GET /api/debug/internal/<day>/<file>`.
async fn debug_internal(State(st): State<AppState>, axum::extract::Path(path): axum::extract::Path<String>, req: axum::extract::Request) -> Res {
    if path.split('/').any(|c| c == ".." || c.is_empty()) {
        return StatusCode::BAD_REQUEST.into_response();
    }
    let (mut parts, body) = req.into_parts();
    parts.uri = match format!("/{path}").parse() { Ok(u) => u, Err(_) => return StatusCode::BAD_REQUEST.into_response() };
    match ServeDir::new(st.storage.internal_log_dir()).oneshot(axum::http::Request::from_parts(parts, body)).await {
        Ok(r) => r.into_response(),
        Err(e) => match e {},
    }
}

/// The last `n` (default 300) lines of the newest mount command log (`logs/<date>/mount.jsonl`): every command and reply.
/// `?skip_polls=1` leaves out the status polls (`:GU#`, `:GAST#`, `:Gps#`) that make up most of it.
async fn debug_mount(State(st): State<AppState>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let n: usize = q.get("n").and_then(|v| v.parse().ok()).unwrap_or(300).min(5000);
    let skip = q.get("skip_polls").is_some_and(|v| v != "0");
    let mut days: Vec<_> = std::fs::read_dir(st.storage.internal_log_dir()).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    days.sort();
    let mut lines: Vec<Value> = Vec::new();
    for d in days.iter().rev() {
        if let Ok(t) = std::fs::read_to_string(d.join("mount.jsonl")) {
            let mut v: Vec<Value> = t.lines().filter_map(|l| serde_json::from_str::<Value>(l).ok())
                .filter(|e| !skip || !matches!(e["cmd"].as_str(), Some(":GU#" | ":GAST#" | ":Gps#" | ":GVP#"))).collect();
            v.extend(lines);
            lines = v;
            if lines.len() >= n { break; }
        }
    }
    let cut = lines.len().saturating_sub(n);
    Json(json!(lines.split_off(cut)))
}

/// The last `n` (default 200) lines of the newest events log: tracking, guiding, exposure, lane and flip events.
async fn debug_events(State(st): State<AppState>, axum::extract::Query(q): axum::extract::Query<std::collections::HashMap<String, String>>) -> Json<Value> {
    let n: usize = q.get("n").and_then(|v| v.parse().ok()).unwrap_or(200).min(5000);
    let mut days: Vec<_> = std::fs::read_dir(st.storage.internal_log_dir()).map(|r| r.flatten().map(|e| e.path()).collect()).unwrap_or_default();
    days.sort();
    let mut lines: Vec<Value> = Vec::new();
    for d in days.iter().rev() {
        if let Ok(t) = std::fs::read_to_string(d.join("events.jsonl")) {
            let mut v: Vec<Value> = t.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
            v.extend(lines);
            lines = v;
            if lines.len() >= n { break; }
        }
    }
    let skip = lines.len().saturating_sub(n);
    Json(json!(lines.split_off(skip)))
}

#[derive(Deserialize)]
struct LostFramesBody { enabled: bool }
async fn lost_frames(s: State<AppState>, Json(b): Json<LostFramesBody>) -> Res {
    run(s, Command::SetLostFrames { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct RoiBody { fraction: Option<f64>, x: Option<u32>, y: Option<u32>, width: Option<u32>, height: Option<u32> }
/// `{fraction}` for a centred region, or `{x, y, width, height}` in sensor pixels.
fn roi_command(b: RoiBody) -> Result<Command, String> {
    let region = match (b.x, b.y, b.width, b.height) {
        (None, None, None, None) => None,
        (Some(x), Some(y), Some(width), Some(height)) => Some(skyctl_core::Roi { x, y, width, height }),
        _ => return Err("a region needs all of x, y, width and height".into()),
    };
    if region.is_some() && b.fraction.is_some() {
        return Err("give either a fraction or a region, not both".into());
    }
    Ok(Command::SetRoi { fraction: b.fraction, region })
}
async fn camera_roi(s: State<AppState>, Json(b): Json<RoiBody>) -> Res {
    match roi_command(b) {
        Ok(cmd) => run(s, cmd).await,
        Err(e) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize)]
struct FocusBody { enabled: bool, #[serde(default)] reset: bool }
/// Focus assist: a sharpness score and its history while the user turns the focuser by hand.
async fn focus(s: State<AppState>, Json(b): Json<FocusBody>) -> Res {
    run(s, Command::SetFocus { enabled: b.enabled, reset: b.reset }).await
}

#[derive(Deserialize)]
struct KeepFramesBody { enabled: bool }
/// Whether the individual frames of a new dark or flat are kept next to its master (off by default; ADR 0033).
async fn calibration_keep_frames(s: State<AppState>, Json(b): Json<KeepFramesBody>) -> Res {
    run(s, Command::SetKeepCalibrationFrames { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct PlanBody { kind: String, choice: Value }
/// What the recorder and the stacker apply for one step of the line, for the open camera and the profile (ADR 0033, addendum): `auto` (the best
/// fit), `skip` (none) or `{"file"}` (that master while it fits); `default` forgets the choice (the profile's default again). Kept in the settings file (`calibration_plan`) and shown by `GET /api/calibration`.
/// Refused while a recording runs: its stacks must not change calibration half-way.
async fn calibration_plan(State(st): State<AppState>, Json(b): Json<PlanBody>) -> Res {
    let bad = |m: String| (StatusCode::BAD_REQUEST, Json(error_body(&m))).into_response();
    let Some(step) = crate::catalog::Step::parse(&b.kind) else { return bad(crate::msg::keyed("error.the_calibration_kind_must_be_dark_flat_or", &[])) };
    // `"default"` forgets the plan: the step follows the profile's default again (what a test or a reset wants)
    let pick = match crate::catalog::Pick::from_json(&b.choice) {
        Some(crate::catalog::Pick::File(f)) if !f.starts_with("calibration/") || f.split('/').any(|c| c == "..") => None,
        p => p.map(Some).or_else(|| (b.choice == json!("default")).then_some(None)),
    };
    let Some(pick) = pick else { return bad(crate::msg::keyed("error.the_calibration_choice_must_be_auto_skip_or", &[])) };
    let s = st.engine.status_now();
    let Some(camera) = s.camera.as_ref().map(|c| c.name.clone()) else { return bad(crate::msg::keyed("error.no_camera_open", &[])) };
    if s.capture.state != "idle" && s.capture.state != "flats" {
        return bad(crate::msg::keyed("error.the_calibration_plan_waits_for_the_recording", &[]));
    }
    let profile = s.profile;
    let file = st.storage.config_file();
    let result = crate::config::update(file, |m| {
        let plans = crate::catalog::Plans::from_config(m);
        m.insert("calibration_plan".into(), match &pick { Some(p) => plans.with(&camera, profile, step, p), None => plans.without(&camera, profile, step) });
    });
    match result {
        Ok(()) => Json(crate::catalog::Plans::from_config(&crate::config::read(file)).to_json(&camera, profile)).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct MastersBody { dry_run: Option<bool>, remove_frames: Option<bool> }
/// Turns the raw darks and flats of the library into float masters (ADR 0033). It only runs when asked, and only says what it would do
/// unless `dry_run` is false; the frames are deleted only with `remove_frames`. A real run is refused while something is being recorded.
async fn calibration_masters(State(st): State<AppState>, body: Option<Json<MastersBody>>) -> Res {
    let b = body.map(|b| b.0).unwrap_or_default();
    let (dry_run, remove_frames) = (b.dry_run.unwrap_or(true), b.remove_frames.unwrap_or(false));
    if !dry_run && st.engine.status.borrow().capture.state != "idle" {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "a recording or capture is running: convert the calibration library when it has finished" }))).into_response();
    }
    let root = st.storage.dir();
    match tokio::task::spawn_blocking(move || crate::calmaster::migrate(&root, dry_run, remove_frames)).await {
        Ok(Ok(r)) => Json(serde_json::to_value(r).unwrap_or_default()).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct CatalogBody { path: Option<String> }
/// Rebuilds `catalog.json` in the recording folders under `path` (a day or one folder; none: every day), for example after new darks or flats.
async fn catalog_refresh(s: State<AppState>, body: Option<Json<CatalogBody>>) -> Res {
    run(s, Command::RefreshCatalog { path: body.and_then(|b| b.0.path) }).await
}

#[derive(Deserialize)]
struct CatalogExportBody { path: String }
/// Copies the calibration files a recording folder's catalog names into the folder, so it is complete when copied to another computer.
async fn catalog_export(s: State<AppState>, Json(b): Json<CatalogExportBody>) -> Res {
    run(s, Command::ExportCatalog { path: b.path }).await
}

/// The short tags used in folder and file names, for the cameras and optical setups seen so far.
async fn tags_get(s: State<AppState>) -> Res { run(s, Command::GetTags).await }

#[derive(Deserialize)]
struct TagBody { scope: String, full: String, tag: String }
/// Renames a tag; new folders and files use it, existing ones keep their names.
async fn tags_put(s: State<AppState>, Json(b): Json<TagBody>) -> Res {
    run(s, Command::SetTag { scope: b.scope, full: b.full, tag: b.tag }).await
}

#[derive(Deserialize)]
struct AutoSiteBody { enabled: bool }

#[derive(Deserialize)]
struct GotoSpeedBody { x: f64 }

/// The Go to top speed is switched off (issue #678, a Home that ran away on a real Wave 150i in 0.29.0): any value but 0 is refused here, before the
/// engine, with a keyed error; 0 (the board's own speed, what is always sent) changes nothing. The engine and the setting file are never reached.
async fn goto_speed_put(State(_st): State<AppState>, Json(b): Json<GotoSpeedBody>) -> Res {
    if b.x == 0.0 { return Json(json!({})).into_response(); }
    let e = crate::msg::keyed("error.goto_speed_is_not_available", &[("x", b.x.to_string())]);
    (StatusCode::BAD_REQUEST, Json(error_body(&e))).into_response()
}

#[derive(Deserialize)]
struct ProfileBody { id: String }
/// What is being imaged (`sun_white`, `sun_ha`, `moon`, `planet`, `other`). The API accepts any profile with any setting: the profile adapts the UI and the FITS headers, it does not refuse anything.
async fn profile(s: State<AppState>, Json(b): Json<ProfileBody>) -> Res {
    run(s, Command::SetProfile { id: b.id }).await
}

#[derive(Deserialize)]
struct ColourBody { mode: String, r: Option<f64>, b: Option<f64> }
async fn colour(s: State<AppState>, Json(b): Json<ColourBody>) -> Res {
    run(s, Command::SetColour { mode: b.mode, r: b.r.unwrap_or(1.0), b: b.b.unwrap_or(1.0) }).await
}

#[derive(Deserialize)]
struct CoronagraphBody { enabled: bool, scale: Option<f64> }
async fn coronagraph(s: State<AppState>, Json(b): Json<CoronagraphBody>) -> Res {
    run(s, Command::SetCoronagraph { enabled: b.enabled, scale: b.scale.unwrap_or(1.03) }).await
}

#[derive(Deserialize)]
struct FlatApplied { enabled: bool }
async fn flats_applied(s: State<AppState>, Json(b): Json<FlatApplied>) -> Res {
    run(s, Command::SetFlatApplied { enabled: b.enabled }).await
}

#[derive(Deserialize)]
struct PathQuery {
    path: String,
    #[serde(default)]
    device: Option<String>,
}
/// Header, timing and brightness statistics of one SER file, with a "mostly dark" flag.
async fn file_stats(State(st): State<AppState>, axum::extract::Query(q): axum::extract::Query<PathQuery>) -> Res {
    let device = match crate::transferapi::root_for(&st, q.device.as_deref()).await {
        Ok(r) => r,
        Err(r) => return r,
    };
    let p = match &device {
        None => st.storage.capture_path(&q.path),
        Some(root) => crate::devices::path_under(root, &q.path),
    };
    let p = match p {
        Ok(p) => p,
        Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
    };
    match tokio::task::spawn_blocking(move || crate::files::ser_stats(&p, 12)).await {
        Ok(Ok(s)) => Json(json!(s)).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct DeleteBody { path: String, #[serde(default)] confirm: bool }
/// Deletes one capture. Needs `confirm: true`; refused while recording (the file may be the one being written).
async fn file_delete(State(st): State<AppState>, Json(b): Json<DeleteBody>) -> Res {
    if !b.confirm {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "deleting is permanent: send {\"confirm\": true}" }))).into_response();
    }
    if st.engine.status.borrow().capture.state != "idle" {
        return (StatusCode::CONFLICT, Json(json!({ "error": "a capture is running or still writing" }))).into_response();
    }
    let root = st.storage.dir();
    if let Err(e) = st.storage.capture_path(&b.path) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response();
    }
    match tokio::task::spawn_blocking(move || { let r = crate::files::delete(&root, &b.path); crate::browse::forget_under(&root.join(&b.path)); r }).await {
        Ok(Ok(freed)) => Json(json!({ "freed": freed })).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct EjectBody {
    #[serde(default)]
    mount_point: String,
    /// A device of `GET /api/storage/devices`: refused while anything uses it (`in_use_by`).
    #[serde(default)]
    device: Option<String>,
}
/// Flush, unmount and power off a removable drive. Refused while anything is being recorded or written.
async fn storage_eject(State(st): State<AppState>, Json(mut b): Json<EjectBody>) -> Res {
    if let Some(id) = b.device.clone() {
        let devices = crate::transferapi::devices_with_use(&st).await;
        let Some(d) = devices.iter().find(|d| d.id == id) else { return (StatusCode::NOT_FOUND, Json(error_body(&crate::msg::keyed("error.transfer.unknown_device", &[])))).into_response() };
        if !d.in_use_by.is_empty() {
            return (StatusCode::CONFLICT, Json(error_body(&crate::msg::keyed("error.transfer.eject_in_use", &[("drive", d.label.clone()), ("by", d.in_use_by.join(", "))])))).into_response();
        }
        b.mount_point = d.mount.display().to_string();
    }
    if st.engine.status.borrow().capture.state != "idle" {
        return (StatusCode::CONFLICT, Json(json!({ "error": "not now: a recording is running, or frames are still being written or stacked. Wait until it finishes (or stop it), then eject." }))).into_response();
    }
    // our own open files first: the session log keeps a file on the drive open while it is on
    if st.engine.status.borrow().session_log.enabled {
        let _ = run(State(st.clone()), Command::SetSessionLog { enabled: false, frame_every_s: None }).await;
    }
    let s = st.storage.clone();
    match tokio::task::spawn_blocking(move || s.eject(std::path::Path::new(&b.mount_point))).await {
        Ok(Ok(msg)) => Json(json!({ "message": msg })).into_response(),
        Ok(Err(e)) => {
            let mut v = json!({ "error": e });
            if let Some((k, p)) = crate::msg::lookup(&e) {
                v["error_key"] = json!(k);
                v["error_params"] = Value::Object(p);
            }
            (StatusCode::BAD_REQUEST, Json(v)).into_response()
        }
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize)]
struct Optics {
    focal_length_mm: Option<f64>,
    #[serde(default = "one_f")]
    focal_multiplier: f64,
    pixel_size_um: Option<f64>,
    #[serde(default = "one")]
    binning: u32,
}
fn one() -> u32 { 1 }
fn one_f() -> f64 { 1.0 }
async fn optics_put(s: State<AppState>, Json(b): Json<Optics>) -> Res {
    run(s, Command::SetOptics { focal_length_mm: b.focal_length_mm, focal_multiplier: b.focal_multiplier, pixel_size_um: b.pixel_size_um, binning: b.binning }).await
}

/// Like `run`, but an unknown setup name is a 404.
async fn run_setup(st: State<AppState>, cmd: Command) -> Res {
    match st.engine.call(cmd).await {
        Ok(v) => Json(v).into_response(),
        Err(e) => (if e.starts_with(crate::setups::NOT_FOUND) { StatusCode::NOT_FOUND } else { StatusCode::BAD_REQUEST }, Json(json!({ "error": e }))).into_response(),
    }
}
/// Sets the power choices: `keep_awake` (recording, always, never), `low_battery_stop`, `low_battery_percent`, `low_battery_poweroff`, `undervoltage_stop_s`;
/// the fields sent are merged into the settings in force. What the machine reports (the battery, the supply, whether it can sleep) is in `status.power`.
async fn power_put(s: State<AppState>, Json(b): Json<Value>) -> Res {
    run(s, Command::SetPowerSettings { patch: b }).await
}

#[derive(Deserialize)]
struct SimPowerBody { battery_percent: Option<f64>, #[serde(default)] charging: bool, #[serde(default)] on_ac: bool, #[serde(default)] undervoltage: bool, input_v: Option<f64>, #[serde(default)] can_sleep: bool, #[serde(default)] has_lid: bool, #[serde(default)] clear: bool }
/// Test hook for the simulated camera only: what the power readings say, instead of the machine's own.
async fn sim_power(s: State<AppState>, Json(b): Json<SimPowerBody>) -> Res {
    run(s, Command::SimPower { battery_percent: b.battery_percent, charging: b.charging, on_ac: b.on_ac, undervoltage: b.undervoltage, input_v: b.input_v, can_sleep: b.can_sleep, has_lid: b.has_lid, clear: b.clear }).await
}

#[derive(Deserialize)]
struct SamplingQuery { seeing: Option<String> }
/// The sampling report of the optical setup in use: under-sampled, about right or over-sampled for the profile and the seeing (`?seeing=good|average|poor`,
/// default average), with the field of view and suggestions that would change it.
async fn optics_sampling(s: State<AppState>, axum::extract::Query(q): axum::extract::Query<SamplingQuery>) -> Res {
    run(s, Command::OpticsSampling { seeing: q.seeing.unwrap_or_else(|| "average".into()) }).await
}

/// The saved optical setups (trains), the active one and whether it was changed after saving.
async fn setups_list(s: State<AppState>) -> Res { run(s, Command::ListSetups).await }
/// Saves a setup (creates or replaces). Fields missing from the body come from the optics and profile in use now, so an empty body is "save as".
async fn setup_put(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>, body: axum::body::Bytes) -> Res {
    let body: Value = if body.iter().all(|b| b.is_ascii_whitespace()) {
        json!({})
    } else {
        match serde_json::from_slice(&body) {
            Ok(v) => v,
            Err(e) => return (StatusCode::BAD_REQUEST, Json(json!({ "error": format!("not valid JSON: {e}") }))).into_response(),
        }
    };
    run_setup(s, Command::SaveSetup { name, body }).await
}
async fn setup_delete(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>) -> Res { run_setup(s, Command::DeleteSetup { name }).await }
/// Keeps the person's own telescope drawing (ADR 0091). The body is the pasted text; the server is the authority on what it may hold.
async fn drawing_put(st: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>, body: axum::body::Bytes) -> Response {
    let Ok(text) = String::from_utf8(body.to_vec()) else {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "the drawing is not text" }))).into_response();
    };
    match st.engine.call(Command::SaveDrawing { name, text }).await {
        Ok(v) if v["refused"] == true => {
            let error = v["problems"][0]["text"].as_str().unwrap_or("the drawing was refused");
            (StatusCode::BAD_REQUEST, Json(json!({ "error": error, "problems": v["problems"], "ignored": v["ignored"] }))).into_response()
        }
        Ok(v) => Json(v).into_response(),
        Err(e) => (if e.starts_with(crate::setups::NOT_FOUND) { StatusCode::NOT_FOUND } else { StatusCode::BAD_REQUEST }, Json(json!({ "error": e }))).into_response(),
    }
}
/// Checks a pasted drawing and stores nothing: the same validator as the save, so the page shows exactly what a save would refuse.
async fn drawing_check(Json(b): Json<DrawingText>) -> Json<Value> {
    Json(match crate::drawing::validate(&b.text) {
        Ok(a) => json!({ "drawing": a.drawing, "problems": [], "ignored": a.ignored }),
        Err(r) => json!({ "drawing": null, "problems": r.problems, "ignored": r.ignored }),
    })
}
#[derive(Deserialize)]
struct DrawingText { text: String }
async fn drawing_delete(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>) -> Response { run_setup(s, Command::ResetDrawing { name }).await.into_response() }
/// The offset between the guide camera and the main camera of a setup (issue #1334): stored, or measured from two positions. Moves nothing.
async fn guide_offset_put(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>, Json(body): Json<Value>) -> Res { run_setup(s, Command::SetGuideOffset { name, body }).await }
async fn guide_offset_delete(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>) -> Res { run_setup(s, Command::ClearGuideOffset { name }).await }
#[derive(Deserialize)]
struct GuideCorrectBody { ra_hours: f64, dec_deg: f64, #[serde(default)] side: Option<String> }
async fn guide_offset_correct(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>, Json(b): Json<GuideCorrectBody>) -> Res {
    run_setup(s, Command::CorrectGuideSolve { name, ra_hours: b.ra_hours, dec_deg: b.dec_deg, side: b.side }).await
}
/// Makes a setup the current optics and profile and re-selects its flat and dark. Moves nothing, starts nothing.
async fn setup_apply(s: State<AppState>, axum::extract::Path(name): axum::extract::Path<String>) -> Res { run_setup(s, Command::ApplySetup { name }).await }

#[derive(Deserialize)]
struct PreviewSettings {
    stretch: bool,
    /// The faint-object stretch on top of `stretch`; left out means off, so the solar screen's switch never leaves it behind.
    #[serde(default)]
    faint: bool,
}
async fn preview_get(State(st): State<AppState>) -> Json<Value> {
    Json(json!({ "stretch": st.stretch.load(std::sync::atomic::Ordering::Relaxed), "faint": crate::preview::faint() }))
}
async fn preview_put(State(st): State<AppState>, Json(b): Json<PreviewSettings>) -> Json<Value> {
    crate::preview::set_faint(b.faint);
    st.stretch.store(b.stretch, std::sync::atomic::Ordering::Relaxed);
    // kept across a restart (the picture would otherwise come back unstretched); the faint-object stretch is not: the solar screen's switch never leaves it behind
    let _ = crate::config::set(st.storage.config_file(), "preview_stretch", json!(b.stretch));
    Json(json!({ "stretch": b.stretch, "faint": b.faint }))
}

/// Serial devices that could be a mount: stable `/dev/serial/by-id/*` names when available.
/// Which of the serial ports has a mount we can drive on it, and which driver: asks each port a read-only question of each protocol
/// (a few hundred milliseconds a port). Not while a mount is connected (its port is in use): the list comes back without answers.
async fn mount_detect(State(st): State<AppState>) -> Json<Value> {
    let connected = st.engine.status.borrow().mount.is_some();
    let Json(ports) = mount_ports().await;
    let list: Vec<Value> = ports.as_array().cloned().unwrap_or_default();
    if connected {
        return Json(json!(list));
    }
    let found = tokio::task::spawn_blocking(move || {
        list.into_iter()
            .map(|mut p| {
                if let Some((driver, model)) = p["path"].as_str().and_then(skyctl_mount::detect) {
                    p["driver"] = json!(driver);
                    p["model"] = json!(model);
                }
                p
            })
            .collect::<Vec<_>>()
    })
    .await
    .unwrap_or_default();
    Json(json!(found))
}

async fn mount_ports() -> Json<Value> {
    let mut ports: Vec<Value> = vec![];
    // Windows' `COM` ports and a Mac's `/dev/cu.*`: neither has `/dev/serial/by-id`
    #[cfg(any(windows, target_os = "macos"))]
    ports.extend(skyctl_core::serial::system_ports().into_iter().map(|(path, label)| json!({ "path": path, "label": label })));
    if let Ok(d) = std::fs::read_dir("/dev/serial/by-id") {
        for e in d.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            ports.push(json!({ "path": format!("/dev/serial/by-id/{name}"), "label": name }));
        }
    }
    if ports.is_empty() && cfg!(not(target_os = "macos")) {
        for pat in ["ttyACM", "ttyUSB"] {
            if let Ok(d) = std::fs::read_dir("/dev") {
                for e in d.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if name.starts_with(pat) {
                        ports.push(json!({ "path": format!("/dev/{name}"), "label": name }));
                    }
                }
            }
        }
    }
    ports.sort_by(|a, b| a["path"].as_str().cmp(&b["path"].as_str()));
    Json(json!(ports))
}

#[derive(Deserialize)]
struct StartupBody { enabled: bool }
async fn startup_put(s: State<AppState>, Json(b): Json<StartupBody>) -> Res {
    run(s, Command::SetStartup { enabled: b.enabled }).await
}

/// UI preferences (slew speed, form fields, ...) kept on the Pi so they survive reboots and follow the user
/// between devices. Stored under the `ui` key of the settings file.
async fn ui_get(State(st): State<AppState>) -> Json<Value> {
    let file = st.storage.config_file().to_path_buf();
    let v = tokio::task::spawn_blocking(move || crate::config::read(&file).get("ui").cloned().unwrap_or_else(|| json!({}))).await.unwrap_or_default();
    Json(v)
}

#[derive(Deserialize)]
struct UiSetting { key: String, value: Value }
async fn ui_put(State(st): State<AppState>, Json(b): Json<UiSetting>) -> Res {
    let ok_key = !b.key.is_empty() && b.key.len() <= 64 && b.key.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !ok_key || b.value.to_string().len() > 4096 {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "invalid key or value too large" }))).into_response();
    }
    let file = st.storage.config_file().to_path_buf();
    let r = tokio::task::spawn_blocking(move || {
        // two settings sent at the same moment (the page saves a choice and what it caused together) each read the file, change one key and write it: without
        // this lock the second write brings back the first one's old value
        static UI_WRITE: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let _one_at_a_time = UI_WRITE.lock().unwrap_or_else(|e| e.into_inner());
        let mut ui = crate::config::read(&file).get("ui").cloned().and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if ui.len() >= 200 && !ui.contains_key(&b.key) {
            return Err("too many settings".to_string());
        }
        ui.insert(b.key, b.value);
        crate::config::set(&file, "ui", Value::Object(ui))
    })
    .await;
    match r {
        Ok(Ok(())) => Json(json!({})).into_response(),
        Ok(Err(e)) => (StatusCode::BAD_REQUEST, Json(json!({ "error": e }))).into_response(),
        Err(e) => (StatusCode::INTERNAL_SERVER_ERROR, Json(json!({ "error": e.to_string() }))).into_response(),
    }
}

#[derive(Deserialize, Default)]
struct Confirm { #[serde(default)] confirm: bool, #[serde(default)] switched_on_at_home: bool }

/// Home after the link of a Sky-Watcher was lost: `switched_on_at_home` is the owner's word that it was switched on at its home position (issue #600).
async fn mount_home(s: State<AppState>, body: Option<Json<Confirm>>) -> Res {
    let switched_on_at_home = body.as_ref().is_some_and(|b| b.0.switched_on_at_home);
    mount_motion(s, body, Command::MountHome { switched_on_at_home }).await
}

/// Going home MOVES the mount: refuse unless the caller says it is sure (the UI asks the user first).
async fn mount_motion(s: State<AppState>, body: Option<Json<Confirm>>, cmd: Command) -> Res {
    if !body.map(|b| b.0.confirm).unwrap_or(false) {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "this moves the mount: send {\"confirm\": true}" }))).into_response();
    }
    run(s, cmd).await
}

#[cfg(test)]
mod busy_camera_tests {
    use super::*;

    #[test]
    fn a_camera_stuck_in_its_driver_is_a_retryable_503_not_a_400() {
        let stuck = skyctl_core::Error::Camera(format!("the camera is not answering ({}); try again in a few seconds", crate::engine::BUSY_MARK)).to_string();
        assert!(crate::engine::is_camera_busy(&stuck));
        let r = engine_busy(&stuck);
        assert_eq!(r.status(), StatusCode::SERVICE_UNAVAILABLE);
        assert_eq!(r.headers().get(header::RETRY_AFTER).and_then(|v| v.to_str().ok()), Some("3"));
        // an ordinary refusal of the request is not mistaken for it
        assert!(!crate::engine::is_camera_busy("camera: the value is out of range"));
        assert!(!crate::engine::is_camera_busy("no camera open"));
    }
}

#[cfg(test)]
mod ble_tests {
    use super::connect_device;

    #[test]
    fn usb_form_is_unchanged() {
        assert_eq!(connect_device(None, Some("/dev/ttyACM0".into())).unwrap().as_deref(), Some("/dev/ttyACM0"));
        assert_eq!(connect_device(Some("usb"), Some(String::new())).unwrap(), None);
    }

    #[test]
    fn ble_address_is_validated_and_prefixed() {
        assert_eq!(connect_device(Some("ble"), Some("aa:bb:cc:dd:ee:01".into())).unwrap().as_deref(), Some("ble:AA:BB:CC:DD:EE:01"));
        assert!(connect_device(Some("ble"), None).is_err());
        assert!(connect_device(Some("ble"), Some("/dev/ttyACM0".into())).is_err());
        assert!(connect_device(Some("ble"), Some("AA:BB:CC:DD:EE".into())).is_err());
        assert!(connect_device(Some("wifi"), None).is_err());
    }
}

#[derive(Deserialize)]
struct GotoBody {
    /// "sun" (default) or moon, mercury, venus, mars, jupiter, saturn, uranus, neptune.
    target: Option<String>,
    #[serde(default)]
    confirm: bool,
    #[serde(default)]
    allow_unsynced_clock: bool,
    /// Planets and the Moon only: the Sun is never approached below the horizon.
    #[serde(default)]
    allow_below_horizon: bool,
}

/// Go to MOVES the mount (and then switches tracking on at the target's rate): explicit confirmation required.
async fn goto_target(s: State<AppState>, body: Option<Json<GotoBody>>) -> Res {
    let b = body.map(|b| b.0).unwrap_or(GotoBody { target: None, confirm: false, allow_unsynced_clock: false, allow_below_horizon: false });
    if !b.confirm {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "this moves the mount: send {\"confirm\": true}" }))).into_response();
    }
    run(s, Command::MountGoto { target: b.target.unwrap_or_else(|| "sun".into()), allow_unsynced_clock: b.allow_unsynced_clock, allow_below_horizon: b.allow_below_horizon }).await
}

/// The original endpoint, kept: Go to the Sun.
async fn goto_sun(s: State<AppState>, body: Option<Json<GotoBody>>) -> Res {
    let mut b = body.map(|b| b.0).unwrap_or(GotoBody { target: None, confirm: false, allow_unsynced_clock: false, allow_below_horizon: false });
    b.target = Some("sun".into());
    goto_target(s, Some(Json(b))).await
}

#[derive(Deserialize)]
struct MountQ { what: String }
/// Asks the mount a read-only question by name (GAT: why tracking is off, GTa: its meridian behaviour, GU: status flags, GLC/GLH/GLL: altitude limits...).
async fn mount_query(s: State<AppState>, axum::extract::Query(q): axum::extract::Query<MountQ>) -> Res {
    run(s, Command::MountQuery { what: q.what }).await
}

#[derive(Deserialize)]
struct FlipBody { #[serde(default)] confirm: bool, #[serde(default)] record_only: bool, #[serde(default)] restore: bool }

/// Meridian flip assist. Recording only changes nothing on the mount; the rest MOVES the mount: confirmation required.
async fn mount_flip(s: State<AppState>, Json(b): Json<FlipBody>) -> Res {
    if !b.record_only && !b.confirm {
        return (StatusCode::BAD_REQUEST, Json(json!({ "error": "this moves the mount: send {\"confirm\": true}" }))).into_response();
    }
    run(s, Command::StartFlip { record_only: b.record_only, restore: b.restore }).await
}

/// Forgets the stored flip jump of this mount and site.
async fn mount_flip_jump_clear(s: State<AppState>) -> Res { run(s, Command::ClearFlipJump).await }

#[derive(Deserialize)]
struct FlipAnswerBody { answer: String, #[serde(default)] recording: Option<String> }
/// The answer to the question a flip asks when it could not bring the target back to its framing: `resume` goes on at the best framing now,
/// `recentre` tries again (ADR 0079). Without an answer the flip goes on by itself after 60 s.
async fn mount_flip_answer(s: State<AppState>, Json(b): Json<FlipAnswerBody>) -> Res {
    run(s, Command::FlipAnswer { answer: b.answer, recording: b.recording }).await
}

#[derive(Deserialize)]
struct AutoFlipBody { enabled: bool, record_min: Option<f64>, flip_min: Option<f64> }
async fn mount_autoflip(s: State<AppState>, Json(b): Json<AutoFlipBody>) -> Res {
    run(s, Command::SetAutoFlip { enabled: b.enabled, record_min: b.record_min.unwrap_or(5.0), flip_min: b.flip_min.unwrap_or(1.0) }).await
}

#[derive(Deserialize)]
struct FlipRotationBody { rotate_recordings: Option<bool>, rotate_live: Option<bool> }
/// Turning frames over after a flip that turned the mount over (issue #81). A setting only: it moves nothing,
/// and both options are off by default. `status.flip_rotation` carries them and whether it is in effect.
async fn mount_flip_rotation(s: State<AppState>, Json(b): Json<FlipRotationBody>) -> Res {
    run(s, Command::SetFlipRotation { rotate_recordings: b.rotate_recordings, rotate_live: b.rotate_live }).await
}

#[derive(Deserialize)]
struct FlipAutofocusBody { enabled: Option<bool>, span: Option<u32> }
/// Focusing after a meridian flip: on by default, it runs only when a focuser is connected (Sun, Moon and planet profiles). A setting only: it
/// moves nothing by itself. `status.flip_autofocus` carries it.
async fn mount_flip_autofocus(s: State<AppState>, Json(b): Json<FlipAutofocusBody>) -> Res {
    run(s, Command::SetFlipAutofocus { enabled: b.enabled, span: b.span }).await
}

#[derive(Deserialize)]
struct SimClockBody { #[serde(default)] time_offset_s: i64, latitude_deg: Option<f64>, longitude_east_deg: Option<f64> }
/// Test hook for the simulated mount only: what it holds as its site and clock, so a mismatch can be exercised without hardware.
async fn sim_mount_clock(s: State<AppState>, Json(b): Json<SimClockBody>) -> Res {
    run(s, Command::SimMountClock { time_offset_s: b.time_offset_s, latitude_deg: b.latitude_deg, longitude_east_deg: b.longitude_east_deg }).await
}

/// Test hook for the simulated camera only: it drops as if unplugged (what tracking and guiding do afterwards is the point).
async fn sim_camera_drop(s: State<AppState>) -> Res {
    run(s, Command::SimCameraDrop).await
}

#[derive(Deserialize)]
struct SiteBody { latitude: f64, longitude: f64 }
async fn site_put(s: State<AppState>, Json(b): Json<SiteBody>) -> Res {
    run(s, Command::SetSite { latitude: b.latitude, longitude: b.longitude }).await
}

#[cfg(test)]
mod catalog_tests {
    use super::*;

    /// The device name a ZWO camera reports through the SDK, as the datasheet endpoint matches it.
    fn entry_for(name: &str) -> Value {
        let cat: Value = serde_json::from_str(CATALOG).unwrap();
        let l = name.to_lowercase();
        cat["cameras"].as_array().unwrap().iter()
            .filter(|e| e["match"].as_str().is_some_and(|m| l.contains(&m.to_lowercase())))
            .max_by_key(|e| e["match"].as_str().map_or(0, str::len)).cloned().unwrap_or_default()
    }

    #[test]
    fn the_asi533_shows_its_hcg_and_unity_gain_marks() {
        let e = entry_for("ZWO ASI533MC Pro");
        assert_eq!(e["hcg_gain"], 100);
        assert_eq!(e["unity_gain"], 100);
        assert!(e["hcg_note"].as_str().is_some_and(|n| !n.is_empty()));
    }

    #[test]
    fn zwo_cameras_with_a_verified_switch_point_have_it() {
        for (name, gain) in [("ZWO ASI294MC Pro", 120), ("ZWO ASI662MC", 200), ("ZWO ASI2600MC Pro", 100), ("ZWO ASI2600MM Pro", 100), ("ZWO ASI664MC", 180), ("ZWO ASI462MM", 80)] {
            assert_eq!(entry_for(name)["hcg_gain"], gain, "{name}");
        }
    }

    #[test]
    fn the_asi2600_mono_and_colour_and_the_asi462_pick_their_own_entry() {
        assert_eq!(entry_for("ZWO ASI2600MM Pro")["model"], "ASI2600MM Pro");
        assert_eq!(entry_for("ZWO ASI2600MC Pro")["model"], "ASI2600MC Pro");
        assert_eq!(entry_for("ZWO ASI462MM")["model"], "ASI462MM");
        assert_eq!(entry_for("ZWO ASI2600MM Pro")["qe_peak_pct"], 91);
    }

    /// The ToupTek camera tried on 2026-12-10 is known by the name libtoupcam gives it, with what the SDK reports (no guessed product name).
    #[test]
    fn the_touptek_camera_is_found_under_its_sdk_name() {
        let e = entry_for("GPCMOS02000KMA");
        assert_eq!((e["vendor"].as_str(), e["model"].as_str()), (Some("ToupTek"), Some("GPCMOS02000KMA")));
        assert_eq!(e["pixel_um"], 2.9);
        assert_eq!(e["resolution"], "1920 x 1080");
        let c = crate::sampling::catalogue_cameras();
        assert!(c.iter().any(|(n, px, sz)| n == "GPCMOS02000KMA" && *px == 2.9 && *sz == Some((1920, 1080))), "the suggestions list it too");
    }

    fn mount_for(info: &str) -> Value {
        let cat: Value = serde_json::from_str(CATALOG).unwrap();
        let l = info.to_lowercase();
        cat["mounts"].as_array().unwrap().iter()
            .filter(|e| e["match"].as_str().is_some_and(|m| l.contains(&m.to_lowercase())))
            .max_by_key(|e| e["match"].as_str().map_or(0, str::len)).cloned().unwrap_or_default()
    }

    #[test]
    fn the_zwo_mounts_pick_their_own_entry() {
        for (info, model) in [
            ("ZWO AM5 on /dev/ttyACM0", "AM5 / AM5N"), ("ZWO AM5N on /dev/serial/by-id/usb-ZWO", "AM5 / AM5N"), ("ZWO AM5 over Bluetooth", "AM5 / AM5N"),
            ("ZWO AM7 on /dev/ttyACM0", "AM7"), ("ZWO AM3 on /dev/ttyACM0", "AM3"), ("ZWO AM3N on /dev/ttyACM0", "AM3"),
        ] {
            assert_eq!(mount_for(info)["model"], model, "{info}");
        }
        let am5 = mount_for("ZWO AM5 on /dev/ttyACM0");
        assert_eq!(am5["image"], "zwo-am5.webp");
        assert!(am5["sources"].as_array().is_some_and(|s| !s.is_empty()));
        assert!(am5["notes"].as_str().unwrap().contains("0.25x to 1440x"));
        assert!(mount_for("ZWO AM7 on /dev/ttyACM0")["notes"].as_str().unwrap().contains("Not yet tested"));
    }

    #[test]
    fn every_picture_named_in_the_catalog_exists() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web/public/devices");
        let cat: Value = serde_json::from_str(CATALOG).unwrap();
        for list in ["cameras", "mounts"] {
            for e in cat[list].as_array().unwrap() {
                if let Some(img) = e["image"].as_str() {
                    assert!(dir.join(img).is_file(), "{} names {img}, which is not in web/public/devices", e["match"]);
                    assert!(e["image_source"].as_str().is_some_and(|s| s.starts_with("https://")), "{} has a picture but no image_source", e["match"]);
                }
            }
        }
    }
}

#[cfg(test)]
mod roi_body_tests {
    use super::*;
    fn body(j: serde_json::Value) -> Result<Command, String> { roi_command(serde_json::from_value(j).unwrap()) }

    #[test]
    fn a_fraction_or_a_whole_region_and_nothing_in_between() {
        assert!(matches!(body(json!({ "fraction": 0.5 })), Ok(Command::SetRoi { fraction: Some(_), region: None })));
        assert!(matches!(body(json!({ "x": 2, "y": 4, "width": 640, "height": 480 })), Ok(Command::SetRoi { fraction: None, region: Some(_) })));
        assert!(body(json!({ "x": 2, "width": 640 })).err().unwrap().contains("all of"));
        assert!(body(json!({ "fraction": 0.5, "x": 2, "y": 4, "width": 640, "height": 480 })).err().unwrap().contains("either"));
    }
}

#[cfg(test)]
mod cooler_body_tests {
    use super::*;

    #[test]
    fn the_retired_immediate_field_is_ignored() {
        let b: CoolerBody = serde_json::from_value(json!({ "on": false, "immediate": true })).unwrap();
        assert_eq!(b.on, Some(false));
    }
}

#[cfg(test)]
mod page_cache_tests {
    use super::*;
    use tower_http::services::ServeDir;

    #[tokio::test]
    async fn the_page_is_never_answered_304_or_cached_but_hashed_files_keep_their_caching() {
        let d = std::env::temp_dir().join(format!("rf-pagecache-{}", std::process::id()));
        std::fs::create_dir_all(d.join("assets")).unwrap();
        std::fs::write(d.join("index.html"), "<html>new</html>").unwrap();
        std::fs::write(d.join("assets/index-abc.js"), "x").unwrap();
        let app = || Router::new().fallback_service(ServeDir::new(&d)).layer(axum::middleware::from_fn(no_stale_pages));
        // what a browser sends when it kept yesterday's page: the date of the file itself
        let lm = ServeDir::new(&d).oneshot(axum::http::Request::get("/index.html").body(Body::empty()).unwrap()).await.unwrap().headers().get(header::LAST_MODIFIED).cloned().unwrap();
        let get = |p: &str| axum::http::Request::get(p).header(header::IF_MODIFIED_SINCE, lm.clone()).body(Body::empty()).unwrap();
        for p in ["/", "/index.html"] {
            let r = app().oneshot(get(p)).await.unwrap();
            assert_eq!(r.status(), StatusCode::OK, "{p} must be read again, not 304");
            assert!(r.headers().get(header::LAST_MODIFIED).is_none() && r.headers().get(header::ETAG).is_none());
            assert!(r.headers()[header::CACHE_CONTROL].to_str().unwrap().contains("no-store"));
        }
        let r = app().oneshot(get("/assets/index-abc.js")).await.unwrap();
        assert_eq!(r.status(), StatusCode::NOT_MODIFIED, "a hashed file keeps its conditional caching");
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[cfg(test)]
mod stall_tests {
    use super::*;
    use std::time::Duration;

    async fn get_status(engine: crate::engine::Handle, dir: &std::path::Path) -> Value {
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let st = AppState { engine, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() };
        let app = router(st, dir.to_path_buf());
        let r = app.oneshot(axum::http::Request::get("/api/status").body(Body::empty()).unwrap()).await.unwrap();
        let bytes = axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap();
        serde_json::from_slice(&bytes).unwrap()
    }

    #[tokio::test]
    async fn the_status_says_when_the_engine_has_not_turned_and_needs_no_engine_to_say_it() {
        let dir = std::env::temp_dir().join(format!("rf-stall-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (live, _t) = crate::engine::spawn(storage, Default::default(), Default::default());
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(get_status(live.clone(), &dir).await["engine_stalled_s"], Value::Null, "a turning engine is not stalled");
        // an engine held in a device call is one whose last turn is old: the same handle with a heartbeat that stopped 12 s ago
        let mut held = live.clone();
        held.heartbeat = std::sync::Arc::new(crate::heartbeat::Heartbeat::default());
        held.heartbeat.pretend_last_beat_was(Duration::from_secs(12));
        let s = get_status(held.clone(), &dir).await;
        let secs = s["engine_stalled_s"].as_f64().expect("the status says the engine is stalled");
        assert!((11.5..14.0).contains(&secs), "{secs}");
        // the engine turns again: the field is gone
        held.heartbeat.beat();
        assert_eq!(get_status(held, &dir).await["engine_stalled_s"], Value::Null);
    }
}

#[cfg(test)]
mod journal_ws_tests {
    use super::*;
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::Message as M;

    fn app_for(engine: crate::engine::Handle, dir: &std::path::Path) -> Router {
        app_with(engine, dir, Options::default())
    }
    fn app_with(engine: crate::engine::Handle, dir: &std::path::Path, opts: Options) -> Router {
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        router(AppState { engine, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.to_path_buf())
    }

    async fn serve(engine: crate::engine::Handle, dir: &std::path::Path) -> std::net::SocketAddr {
        serve_with(engine, dir, Options::default()).await
    }
    async fn serve_with(engine: crate::engine::Handle, dir: &std::path::Path, opts: Options) -> std::net::SocketAddr {
        let app = app_with(engine, dir, opts);
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let a = l.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(l, app).await.unwrap() });
        a
    }

    type Ws = tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>>;
    async fn next_json(ws: &mut Ws) -> Value {
        loop {
            if let M::Text(t) = tokio::time::timeout(Duration::from_secs(5), ws.next()).await.expect("a message in time").unwrap().unwrap() {
                return serde_json::from_str(&t).unwrap();
            }
        }
    }
    /// The next message that is an event or a gap (not a status snapshot, not the welcome).
    async fn next_journal(ws: &mut Ws) -> Value {
        loop {
            let v = next_json(ws).await;
            if matches!(v["type"].as_str(), Some("event") | Some("gap")) { return v; }
        }
    }
    async fn welcome(ws: &mut Ws) -> Value {
        loop {
            let v = next_json(ws).await;
            if v["type"] == "welcome" { return v; }
            assert!(v.get("version").is_some(), "before the welcome only statuses come: {v}");
        }
    }

    fn setup(name: &str) -> (std::path::PathBuf, crate::engine::Handle) {
        let dir = std::env::temp_dir().join(format!("rf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage, Default::default(), Default::default());
        (dir, h)
    }

    fn fast_ping() -> Options { Options { ws_ping_interval: Duration::from_millis(100), ws_missed_pings: 3, ..Default::default() } }

    #[tokio::test]
    async fn the_server_pings_within_the_interval_and_a_client_that_answers_is_never_dropped() {
        let (dir, h) = setup("ws-ping");
        let a = serve_with(h.clone(), &dir, fast_ping()).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        let (mut pings, started) = (0, std::time::Instant::now());
        // five times the silence limit (3 intervals): the reading client answers every ping by itself, so it must still be served
        while started.elapsed() < Duration::from_millis(1500) {
            match tokio::time::timeout(Duration::from_secs(2), ws.next()).await.expect("the socket stays alive while it answers").expect("not closed").expect("no error") {
                M::Ping(_) => pings += 1,
                M::Close(_) => panic!("a client that answers was dropped"),
                _ => {}
            }
        }
        assert!(pings >= 5, "a ping every interval, got {pings}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_client_that_never_answers_a_ping_is_dropped_after_the_missed_intervals() {
        let (dir, h) = setup("ws-dead");
        let a = serve_with(h.clone(), &dir, fast_ping()).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        // a dead link: nothing is read, so nothing is answered, for much longer than 3 intervals
        tokio::time::sleep(Duration::from_millis(800)).await;
        // what the server sent before it gave up is still readable; then the stream ends (answers sent while reading come too late to count)
        let end = tokio::time::timeout(Duration::from_secs(5), async { while let Some(Ok(_)) = ws.next().await {} }).await;
        assert!(end.is_ok(), "the server closed the silent client");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_status_socket_is_told_the_rig_and_how_many_others_are_open() {
        let (dir, h) = setup("ws-watching");
        let a = serve(h.clone(), &dir).await;
        let (mut first, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        let v = next_json(&mut first).await;
        assert_eq!((v["access"]["watching"].as_u64(), v["rig"].is_object()), (Some(0), true), "{v}");
        let (mut second, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        assert_eq!(next_json(&mut second).await["access"]["watching"].as_u64(), Some(1));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_client_that_never_says_hello_gets_bare_status_snapshots_and_nothing_else() {
        let (dir, h) = setup("ws-old");
        h.journal.append(json!({ "event": "x", "detail": {} }));
        let a = serve(h.clone(), &dir).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        let first = next_json(&mut ws).await;
        assert!(first.get("version").is_some() && first["epoch"] == h.journal.epoch(), "the first message is the status snapshot");
        // the old-style message of the first draft is not a hello either
        ws.send(M::Text(json!({ "resume": { "epoch": h.journal.epoch(), "since": 0 } }).to_string())).await.unwrap();
        h.journal.append(json!({ "event": "y", "detail": {} }));
        for _ in 0..4 {
            let v = next_json(&mut ws).await;
            assert!(v.get("type").is_none() && v.get("version").is_some(), "only a bare status, as before the journal existed: {v}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_client_that_resumes_gets_exactly_the_events_it_missed_then_the_live_ones() {
        let (dir, h) = setup("ws-resume");
        // the engine journals things of its own now and then: follow our own events by their seq
        let seqs: Vec<u64> = (0..5).map(|i| h.journal.append(json!({ "event": "mine", "detail": { "i": i } }))["seq"].as_u64().unwrap()).collect();
        let a = serve(h.clone(), &dir).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        assert!(next_json(&mut ws).await.get("version").is_some());
        // the client saw up to the second of ours
        ws.send(M::Text(json!({ "type": "hello", "resume": { "epoch": h.journal.epoch(), "since": seqs[1] } }).to_string())).await.unwrap();
        let w = welcome(&mut ws).await;
        assert_eq!((w["epoch"].as_str(), w["role"].as_str(), w["box_id"].as_str()), (Some(h.journal.epoch()), Some("admin"), Some(h.journal.box_id())));
        assert!(w["head"].as_u64().unwrap() >= *seqs.last().unwrap());
        let mut got = vec![];
        while got.len() < 3 {
            let m = next_journal(&mut ws).await;
            let e = &m;
            assert_eq!(m["type"], "event");
            assert!(m["severity"].is_string() && m["v"] == 1);
            assert!(e["seq"].as_u64().unwrap() > seqs[1], "nothing at or before `since`");
            if e["event"] == "mine" { got.push(e["seq"].as_u64().unwrap()); }
        }
        assert_eq!(got, seqs[2..].to_vec());
        let live = h.journal.append(json!({ "event": "live", "detail": {} }))["seq"].as_u64().unwrap();
        loop {
            let m = next_journal(&mut ws).await;
            let s = m["seq"].as_u64().unwrap();
            assert!(s > *seqs.last().unwrap(), "no duplicate of what was already sent");
            if m["event"] == "live" { assert_eq!(s, live); break; }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_resume_from_another_epoch_gets_an_epoch_changed_gap_and_a_flood_gets_a_dropped_gap() {
        let (dir, h) = setup("ws-gap");
        let a = serve(h.clone(), &dir).await;
        let (mut ws, _) = tokio_tungstenite::connect_async(format!("ws://{a}/api/ws")).await.unwrap();
        next_json(&mut ws).await;
        ws.send(M::Text(json!({ "type": "hello", "resume": { "epoch": "an-older-run", "since": 99999 } }).to_string())).await.unwrap();
        // the reset marker comes first, then whatever this run already journalled
        let g = loop { let m = next_journal(&mut ws).await; if m["type"] == "gap" { break m; } };
        assert_eq!(g["reason"], "epoch_changed");
        assert_eq!(g["epoch"], h.journal.epoch());
        // a flood: more events than the per-second cap at once; the extra ones are counted in a gap, never lost silently
        let n = crate::journal::WS_EVENTS_PER_SECOND + 30;
        for i in 0..n { h.journal.append(json!({ "event": "flood_test", "detail": { "i": i } })); }
        let (mut events, mut gapped) = (0usize, 0u64);
        while (events as u64 + gapped) < n as u64 {
            let m = next_journal(&mut ws).await;
            if m["type"] == "event" { if m["event"] == "flood_test" { events += 1; } } else if m["reason"] == "dropped" { gapped += m["lost"].as_u64().unwrap_or(0); }
        }
        assert!(events <= crate::journal::WS_EVENTS_PER_SECOND + 1, "{events} events in one second");
        assert!(events as u64 + gapped >= n as u64, "every event was either sent or counted in a gap");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_rest_route_answers_since_and_tells_a_new_epoch() {
        let (dir, h) = setup("rest");
        for _ in 0..3 { h.journal.append(json!({ "event": "e", "detail": {} })); }
        let app = app_for(h.clone(), &dir);
        let get = |uri: String| { let app = app.clone(); async move {
            let r = app.oneshot(axum::http::Request::get(uri).body(Body::empty()).unwrap()).await.unwrap();
            serde_json::from_slice::<Value>(&axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap()).unwrap() } };
        let head = h.journal.head();
        let v = get(format!("/api/events?since={}&epoch={}", head - 2, h.journal.epoch())).await;
        assert_eq!(v["events"].as_array().unwrap().len(), 2);
        assert!(v["gap"].is_null());
        assert_eq!(v["head"], head);
        assert_eq!(v["box_id"], h.journal.box_id());
        let v = get("/api/events?since=5&epoch=old".into()).await;
        assert_eq!(v["gap"]["reason"], "epoch_changed", "a wrong epoch is a normal answer with a gap, not an error");
        assert_eq!(v["events"][0]["seq"], 1, "a reset starts from the first event of this run");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod idempotency_tests {
    use super::*;

    fn setup(name: &str) -> (std::path::PathBuf, crate::engine::Handle, Router) {
        let dir = std::env::temp_dir().join(format!("rf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        (dir, h, app)
    }

    async fn put(app: &Router, path: &str, key: Option<&str>, body: Value) -> (StatusCode, axum::http::HeaderMap, Value) {
        let mut rq = axum::http::Request::put(path).header("content-type", "application/json");
        if let Some(k) = key { rq = rq.header("Idempotency-Key", k); }
        let r = app.clone().oneshot(rq.body(Body::from(body.to_string())).unwrap()).await.unwrap();
        let (st, hd) = (r.status(), r.headers().clone());
        let v = serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 1_000_000).await.unwrap()).unwrap_or(Value::Null);
        (st, hd, v)
    }

    fn settings_events(h: &crate::engine::Handle) -> Vec<Value> {
        h.journal.since(0, 2000).events.into_iter().filter(|e| e["event"] == "eclipse_settings").collect()
    }

    #[tokio::test]
    async fn a_repeated_key_gets_the_first_answer_and_the_command_runs_once() {
        let (dir, h, app) = setup("idem-replay");
        let (s1, h1, v1) = put(&app, "/api/eclipse", Some("key-one"), json!({ "mode": "off" })).await;
        assert_eq!(s1, StatusCode::OK);
        assert!(h1.get("idempotent-replay").is_none());
        assert_eq!(h1["x-request-id"], "key-one");
        let (s2, h2, v2) = put(&app, "/api/eclipse", Some("key-one"), json!({ "mode": "off" })).await;
        assert_eq!(s2, s1);
        assert_eq!(h2["idempotent-replay"], "true");
        assert_eq!(h2["x-request-id"], "key-one");
        assert_eq!(v2, v1, "the stored answer");
        assert_eq!(settings_events(&h).len(), 1, "the command ran once");
        // the event the request caused carries its id
        assert_eq!(settings_events(&h)[0]["request_id"], "key-one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_same_key_for_another_body_or_path_is_refused_and_runs_nothing() {
        let (dir, h, app) = setup("idem-conflict");
        let (s, ..) = put(&app, "/api/eclipse", Some("k"), json!({ "mode": "off" })).await;
        assert_eq!(s, StatusCode::OK);
        let (s, _, v) = put(&app, "/api/eclipse", Some("k"), json!({ "mode": "auto" })).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY, "{v}");
        let (s, ..) = put(&app, "/api/capture/auto-resume", Some("k"), json!({ "mode": "off" })).await;
        assert_eq!(s, StatusCode::UNPROCESSABLE_ENTITY);
        assert_eq!(settings_events(&h).len(), 1);
        let (s, ..) = put(&app, "/api/eclipse", Some("bad key"), json!({})).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "a key has no spaces");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn without_a_key_every_request_runs_and_has_an_id_of_its_own() {
        let (dir, h, app) = setup("idem-none");
        let (s1, h1, _) = put(&app, "/api/eclipse", None, json!({ "mode": "off" })).await;
        let (s2, h2, _) = put(&app, "/api/eclipse", None, json!({ "mode": "off" })).await;
        assert_eq!((s1, s2), (StatusCode::OK, StatusCode::OK));
        assert!(h1.get("idempotent-replay").is_none() && h2.get("idempotent-replay").is_none());
        let ev = settings_events(&h);
        assert_eq!(ev.len(), 2, "both ran");
        assert_eq!(ev[0]["request_id"], h1["x-request-id"].to_str().unwrap());
        assert_eq!(ev[1]["request_id"], h2["x-request-id"].to_str().unwrap());
        assert_ne!(h1["x-request-id"], h2["x-request-id"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn the_store_keeps_the_last_256_keys_only() {
        let s = crate::idempotency::Store::default();
        for i in 0..crate::idempotency::CAPACITY + 10 { let _ = s.slot_for_test(&format!("k{i}")); }
        assert!(s.len_for_test() <= crate::idempotency::CAPACITY);
    }
}

#[cfg(test)]
mod test_routes_tests {
    use super::*;

    async fn status_of(opts: Options, method: &str, path: &str) -> StatusCode {
        let dir = std::env::temp_dir().join(format!("rf-testroutes-{}-{}", std::process::id(), opts.test_routes));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (engine, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = router(AppState { engine, storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        let rq = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(Body::from("{}")).unwrap();
        let st = app.oneshot(rq).await.unwrap().status();
        let _ = std::fs::remove_dir_all(&dir);
        st
    }

    #[tokio::test]
    async fn the_simulator_routes_answer_404_unless_the_opt_in_is_set() {
        for path in TEST_ROUTES {
            let method = if path.contains("solve") { "PUT" } else { "POST" };
            assert_eq!(status_of(Options::default(), method, path).await, StatusCode::NOT_FOUND, "{path} must be off in production");
            assert_ne!(status_of(Options { test_routes: true, ..Default::default() }, method, path).await, StatusCode::NOT_FOUND, "{path} must be served with the opt-in");
        }
    }
}

#[cfg(test)]
mod calibration_plan_tests {
    use super::*;

    async fn call(app: &Router, method: &str, path: &str, body: Value) -> (StatusCode, Value) {
        let rq = axum::http::Request::builder().method(method).uri(path).header("content-type", "application/json").body(Body::from(body.to_string())).unwrap();
        let r = app.clone().oneshot(rq).await.unwrap();
        let st = r.status();
        (st, serde_json::from_slice(&axum::body::to_bytes(r.into_body(), 4_000_000).await.unwrap()).unwrap_or(Value::Null))
    }

    async fn until(h: &crate::engine::Handle, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
        let t0 = std::time::Instant::now();
        while t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(std::time::Duration::from_millis(100)).await;
        }
        panic!("{what}");
    }

    #[tokio::test]
    async fn the_plan_route_validates_saves_and_shows_the_plan_and_a_dark_run_holds_the_camera_with_a_409() {
        let _turn = crate::engine::real_time_turn().await;
        let dir = std::env::temp_dir().join(format!("rf-calplan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() }, dir.clone());
        // without a camera there is nothing to plan for
        let (s, v) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "dark", "choice": "skip" })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(v["key"], "error.no_camera_open");
        h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(crate::engine::Command::StopTracking).await.unwrap();
        // what is not a plan is refused with its key
        for body in [json!({ "kind": "bias", "choice": "skip" }), json!({ "kind": "dark", "choice": "maybe" }), json!({ "kind": "dark", "choice": { "file": "" } }),
                     json!({ "kind": "dark", "choice": { "file": "/etc/passwd" } }), json!({ "kind": "dark", "choice": { "file": "calibration/../../x" } })] {
            let (s, v) = call(&app, "PUT", "/api/calibration/plan", body.clone()).await;
            assert_eq!(s, StatusCode::BAD_REQUEST, "{body} {v}");
            assert!(v["key"].as_str().is_some_and(|k| k.starts_with("error.the_calibration_")), "{v}");
        }
        // a plan is saved in the settings file, answered, and shown with the library
        let (s, v) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "flat", "choice": "skip" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!((v["flat"].clone(), v["dark"].clone(), v["defaulted"].clone()), (json!("skip"), json!("auto"), json!([])));
        let (s, _) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "dark", "choice": { "file": "calibration/cam/darks/d_master.fits" } })).await;
        assert_eq!(s, StatusCode::OK);
        let saved = crate::config::read(&dir.join("cfg.json"));
        let entry = saved["calibration_plan"].as_object().unwrap().values().next().unwrap().clone();
        assert_eq!((entry["flat"].clone(), entry["dark"].clone()), (json!("skip"), json!({ "file": "calibration/cam/darks/d_master.fits" })));
        let (s, lib) = call(&app, "GET", "/api/calibration", json!({})).await;
        assert_eq!(s, StatusCode::OK);
        assert_eq!((lib["plan"]["flat"].clone(), lib["plan"]["dark"].clone(), lib["flat"]["match"].clone(), lib["dark"]["match"].clone()), (json!("skip"), json!({ "file": "calibration/cam/darks/d_master.fits" }), json!("skipped"), json!("pin_missing")));
        let (s, _) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "dark", "choice": "auto" })).await;
        assert_eq!(s, StatusCode::OK);

        // E2: while a dark is being taken the camera's exposure and gain are held (409), other controls and a plan are not
        h.call(crate::engine::Command::CaptureDarks { name: None, frames: Some(500) }).await.unwrap_or_else(|e| panic!("{e}"));
        until(&h, "the dark run", |s| s.capture.state == "flats").await;
        let (s, v) = call(&app, "PUT", "/api/camera/control", json!({ "id": "gain", "value": 90.0 })).await;
        assert_eq!(s, StatusCode::CONFLICT, "{v}");
        assert_eq!(v["key"], "error.not_while_a_dark_or_flat_is_being_taken");
        let (s, _) = call(&app, "PUT", "/api/camera/control", json!({ "id": "sim_scene", "value": 0.0 })).await;
        assert_eq!(s, StatusCode::OK);
        let (s, _) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "dark", "choice": "skip" })).await;
        assert_eq!(s, StatusCode::OK, "a dark run is not a recording: the plan can be changed");
        h.call(crate::engine::Command::CaptureStop).await.unwrap();
        until(&h, "idle", |s| s.capture.state == "idle").await;
        // a recording: the plan waits for it
        h.call(crate::engine::Command::CaptureBursts { name: Some("p".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
        until(&h, "a recording", |s| s.capture.state != "idle").await;
        let (s, v) = call(&app, "PUT", "/api/calibration/plan", json!({ "kind": "dark", "choice": "auto" })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        assert_eq!(v["key"], "error.the_calibration_plan_waits_for_the_recording");
        h.call(crate::engine::Command::CaptureStop).await.unwrap();
        until(&h, "idle", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod preview_stretch_tests {
    use super::*;

    #[tokio::test]
    async fn the_auto_stretch_is_kept_in_the_settings_for_the_next_start() {
        let dir = std::env::temp_dir().join(format!("rf-preview-stretch-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (engine, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        let st = AppState { engine, storage: storage.clone(), stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts: Default::default() };
        preview_put(State(st.clone()), Json(PreviewSettings { stretch: true, faint: true })).await;
        let cfg = crate::config::read(storage.config_file());
        assert_eq!(cfg.get("preview_stretch"), Some(&json!(true)));
        assert!(cfg.get("faint").is_none() && cfg.get("preview_faint").is_none(), "the faint-object stretch is not kept");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(test)]
mod download_yield_tests {
    use super::*;
    use futures_util::StreamExt;

    async fn until(h: &crate::engine::Handle, what: &str, f: impl Fn(&crate::status::Status) -> bool) {
        let t0 = std::time::Instant::now();
        while t0.elapsed().as_secs_f64() < 30.0 * crate::engine::test_slack() {
            if f(&h.status.borrow()) { return; }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        panic!("{what}");
    }

    fn get(path: &str, range: Option<&str>) -> axum::http::Request<Body> {
        let mut b = axum::http::Request::get(path);
        if let Some(r) = range { b = b.header(header::RANGE, r); }
        b.body(Body::empty()).unwrap()
    }

    /// Reads the first chunk, says what the governor shows, then reads the rest.
    async fn read(app: &Router, gov: &crate::downloads::DownloadGovernor, path: &str, range: Option<&str>) -> (StatusCode, Vec<u8>, Option<crate::downloads::DownloadsStatus>) {
        let r = app.clone().oneshot(get(path, range)).await.unwrap();
        let code = r.status();
        let mut s = r.into_body().into_data_stream();
        let mut out = s.next().await.unwrap().unwrap().to_vec();
        let mid = gov.status();
        while let Some(c) = s.next().await { out.extend_from_slice(&c.unwrap()); }
        (code, out, mid)
    }

    #[tokio::test]
    async fn a_download_while_the_simulator_records_is_slowed_and_whole_and_at_full_speed_when_idle() {
        let _turn = crate::engine::real_time_turn().await;
        let dir = std::env::temp_dir().join(format!("rf-dl-yield-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let storage = std::sync::Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        // 600 kB of recognisable bytes; while recording 2 MB/s is allowed, so the download takes about 0.3 s
        let bytes: Vec<u8> = (0..600_000u32).map(|i| (i % 251) as u8).collect();
        let name = "day1/file.bin";
        std::fs::create_dir_all(storage.dir().join("day1")).unwrap();
        std::fs::write(storage.dir().join(name), &bytes).unwrap();
        let gov = std::sync::Arc::new(crate::downloads::DownloadGovernor::new(2, 2_000_000, 0));
        let opts = Options { downloads: gov.clone(), ..Default::default() };
        let app = router(AppState { engine: h.clone(), storage, stretch: Default::default(), demand: Default::default(), access: crate::access_http::Access::temp(), opts }, dir.clone());
        let path = format!("/files/{name}");

        // idle: whole, and not slowed
        let (code, got, mid) = read(&app, &gov, &path, None).await;
        assert_eq!((code, got == bytes), (StatusCode::OK, true));
        assert!(mid.as_ref().is_some_and(|m| !m.throttled), "idle: {mid:?}");
        assert_eq!(gov.status(), None);

        // recording: slowed, whole, a range and a resume still work
        h.call(crate::engine::Command::OpenCamera { driver: "simulator".into(), id: "sim0".into() }).await.unwrap();
        until(&h, "a frame", |s| s.camera.as_ref().is_some_and(|c| c.width > 0)).await;
        h.call(crate::engine::Command::CaptureBursts { name: Some("dl".into()), frames: Some(100_000), seconds: None, interval_s: None, bursts: None, format: Some("ser".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await.unwrap();
        until(&h, "a recording", |s| s.capture.state != "idle").await;
        let t0 = std::time::Instant::now();
        let (code, got, mid) = read(&app, &gov, &path, None).await;
        assert_eq!((code, got == bytes), (StatusCode::OK, true), "the bytes are the file's");
        assert!(mid.as_ref().is_some_and(|m| m.throttled && m.active == 1), "recording: {mid:?}");
        assert!(t0.elapsed().as_secs_f64() >= 0.25, "600 kB at 2 MB/s is not instant: {:?}", t0.elapsed());
        let (code, got, _) = read(&app, &gov, &path, Some("bytes=1000-1999")).await;
        assert_eq!((code, got), (StatusCode::PARTIAL_CONTENT, bytes[1000..2000].to_vec()));
        let (code, got, _) = read(&app, &gov, &path, Some("bytes=599000-")).await;
        assert_eq!((code, got), (StatusCode::PARTIAL_CONTENT, bytes[599_000..].to_vec()), "a resume");
        // the status carries it
        h.call(crate::engine::Command::CaptureStop).await.unwrap();
        until(&h, "idle", |s| s.capture.state == "idle" && s.capture.stopping.is_none()).await;
        let _ = std::fs::remove_dir_all(&dir);
    }
}
