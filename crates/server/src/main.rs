//! SkyCtl server: camera + mount + tracking + capture, controlled from a web page.

mod access_cli;
mod aim;
mod access_http;
#[cfg(test)]
mod access_tests;
mod api;
mod collim_status;
mod openapi;
mod platesolve;
mod progress;
mod polar;
mod polarrun;
mod polarsaved;
#[cfg(test)]
mod polar_sim_tests;
mod computer;
mod power;
mod powerout;
mod remote;
mod securename;
mod wifi;
mod notify;
mod sdkcheck;
mod solverdata;
mod starfind;
mod sampling;
#[cfg(test)]
mod bench;
mod calkey;
mod calmaster;
mod calcheck;
mod calmsg;
mod calstore;
mod star_calstore;
mod pointing;
mod flipsearch;
mod flipjump;
mod guidediag;
mod guidesamples;
mod guideloganalysis;
mod catalog;
mod asynclog;
mod config;
mod coolerhistory;
mod engine;
mod heartbeat;
mod idempotency;
mod journal;
mod occluder;
#[cfg(test)]
mod eclipse_tests;
#[cfg(test)]
mod scenarios_flip_search_unattended_tests;
mod browse;
mod devices;
mod downloads;
mod dayfolders;
mod diag;
mod diag_api;
mod files;
mod fleet;
mod mdnsbrowse;
mod remoteview;
mod layout;
mod logs;
mod memory;
mod ratemeter;
mod viewrate;
mod msg;
mod preview;
mod security;
mod shutdown;
mod seqplan;
mod crashpoints;
mod rundoc;
mod plandoc;
mod plannight;
mod plancompile;
mod planstore;
mod planapi;
mod planrun;
mod runresume;
mod runguide;
mod runtriggers;
mod runend;
#[cfg(test)]
mod seq_tests;
mod runcontrol;
mod imagehistory;
mod runedit;
mod runsignals;
mod bgtasks;
mod unattended;
mod updates;
mod runfs;
mod runstore;
mod runrec;
mod rig;
mod runcheck;
mod nightrun;
#[cfg(test)]
mod simdisk;
mod boxinfo;
mod boxtime;
mod servertz;
mod sessionlog;
mod announce;
mod hostname;
mod listen;
mod drawing;
mod guideoffset;
mod handsearch;
mod setups;
mod mosaic;
mod mountlimits;
mod sitehandshake;
mod sitetime;
mod skyapi;
mod skycolour;
mod skyview;
mod skystore;
mod skyimport;
mod skystoreapi;
mod skytonight;
mod skycoming;
mod overlayapi;
mod skynights;
mod gotoapi;
mod night;
mod frametags;
mod mountwatch;
mod trackguard;
mod handrun;
mod limits;
mod livestack;
mod livestack_api;
mod stallwatch;
mod nightnodes;
mod starhfr;
mod starfocus;
mod focuscurve;
mod simguidecam;
mod starsettings;
mod starsize;
mod recentre;
mod recommend;
mod recommend_api;
mod stopwatch;
mod story;
#[cfg(test)]
mod padlease_tests;
mod stack_api;
mod stack_best;
mod guidecadence;
mod threadprio;
mod unsupported;
mod thumbs;
mod stackbridge;
#[cfg(any(windows, target_os = "macos"))]
mod platform;
mod status;
mod storage;
mod transfer;
mod transferapi;
mod sunmodel;
mod webheaders;
#[cfg(test)]
mod target_tests;

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Address to listen on (plain HTTP); then ONLY that address is used. Without it the server listens on port 80 and port 8080 (80 only if it
    /// can: otherwise 8080 alone). Without SKYCTL_PASSWORD there is no authentication: trusted networks only.
    #[arg(long, env = "SKYCTL_BIND")]
    bind: Option<String>,
    /// Default capture directory. A location chosen in the web UI (saved in --config-file) takes precedence.
    #[cfg_attr(not(any(windows, target_os = "macos")), arg(long, default_value = "data", env = "SKYCTL_DATA_DIR"))]
    #[cfg_attr(any(windows, target_os = "macos"), arg(long, default_value_os_t = platform::default_data_dir(), env = "SKYCTL_DATA_DIR"))]
    data_dir: PathBuf,
    /// Where settings chosen in the web UI are saved.
    #[cfg_attr(not(any(windows, target_os = "macos")), arg(long, default_value = "skyctl.json", env = "SKYCTL_CONFIG"))]
    #[cfg_attr(any(windows, target_os = "macos"), arg(long, default_value_os_t = platform::default_config_file(), env = "SKYCTL_CONFIG"))]
    config_file: PathBuf,
    /// Built web UI (web/dist).
    #[cfg_attr(not(any(windows, target_os = "macos")), arg(long, default_value = "web/dist", env = "SKYCTL_WEB_DIR"))]
    #[cfg_attr(any(windows, target_os = "macos"), arg(long, default_value_os_t = platform::default_web_dir(), env = "SKYCTL_WEB_DIR"))]
    web_dir: PathBuf,
    /// Where the remote listener is: the loopback address that `tailscale serve` forwards to (ADR 0069). Only a loopback address is accepted; `off` turns it off.
    #[arg(long, env = "SKYCTL_REMOTE_BIND", default_value = remote::DEFAULT_BIND)]
    remote_bind: String,
    /// Test every camera that is plugged in (list, open, read the controls, take ten short frames), print what happened and exit. Run by
    /// `skyctl-diag` with the app stopped; it runs in its own process, so a crashing camera library cannot take the app with it.
    #[arg(long)]
    diag_cameras: bool,
    /// Windows and macOS: load every maker's library once, say for each whether it loaded and from where, and exit. Nothing is listed or opened.
    #[cfg(any(windows, target_os = "macos"))]
    #[arg(long)]
    diag_libraries: bool,
    /// Windows: download the colour sky picture into the state folder and exit (what the installer offers).
    #[cfg(windows)]
    #[arg(long)]
    fetch_sky_colour: bool,
    /// Windows: exit 0 when the colour sky picture this version names is in the state folder, else 1.
    #[cfg(windows)]
    #[arg(long)]
    sky_colour_installed: bool,
    /// The folder of the access files (`auth.json`, `reset-code.json`, `audit/`). Default: the folder of the settings file (`/var/lib/skyctl` in the package).
    #[arg(long, env = "SKYCTL_STATE_DIR")]
    state_dir: Option<PathBuf>,
    /// Print a code that resets a lost password (valid 15 minutes, used once) and exit. Run it with sudo, at the box (ADR 0066).
    #[arg(long)]
    reset_password: bool,
    /// Used by `skyctl-reset.service`: when this file exists (on the boot partition), move it away and clear the password, the sessions and the tokens, then exit.
    #[arg(long, value_name = "FILE")]
    reset_from_boot_file: Option<PathBuf>,
}

fn main() -> std::io::Result<()> {
    let rt = tokio::runtime::Builder::new_multi_thread().enable_all().build()?;
    let r = rt.block_on(run());
    // a blocking task that never returns (a device or network call) must not hold the exit: the runtime waits for them at most this long
    shutdown::step("the runtime's remaining tasks", || rt.shutdown_timeout(std::time::Duration::from_secs(2)));
    r
}

async fn run() -> std::io::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,zbus=warn,tracing=warn")).init();
    skyctl_core::sim::set_planet_moons_source(overlayapi::simulated_moons); // the simulated planet's moons follow the ephemeris
    #[cfg(windows)]
    platform::priority::raise_server_process();
    // Frames are several MB. With glibc's defaults each one is a fresh mmap that is page-faulted in and unmapped again
    // (hundreds of MB/s of kernel work). Keeping big blocks on the heap lets freed frame buffers be reused as they are.
    #[cfg(target_os = "linux")]
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 128 * 1024 * 1024);
        libc::mallopt(libc::M_TRIM_THRESHOLD, 512 * 1024 * 1024);
    }
    let args = Args::parse();
    if args.diag_cameras {
        std::process::exit(diag::run());
    }
    #[cfg(any(windows, target_os = "macos"))]
    if args.diag_libraries {
        diag::libraries();
        return Ok(());
    }
    #[cfg(windows)]
    if args.fetch_sky_colour || args.sky_colour_installed {
        let root = access_cli::state_dir(args.state_dir.as_deref(), &args.config_file).join("sky").join("colour");
        std::process::exit(if args.fetch_sky_colour { skycolour::fetch_in_console(&root) } else { i32::from(!skycolour::installed(&root, &skycolour::Pin::shipped().version)) });
    }
    if args.reset_password || args.reset_from_boot_file.is_some() {
        // the box's own account commands: they read no settings and start no engine (run as root, by a person or by `skyctl-reset.service`)
        // the folder the box's own settings name (the unit loads /etc/default/skyctl; `sudo` does not, so it is read here), else /var/lib/skyctl
        #[cfg(not(any(windows, target_os = "macos")))]
        let state = access_cli::reset_state_dir(args.state_dir.as_deref(), std::path::Path::new("/etc/default/skyctl"));
        #[cfg(any(windows, target_os = "macos"))]
        let state = args.state_dir.clone().unwrap_or_else(platform::app_dir);
        std::process::exit(match &args.reset_from_boot_file {
            Some(f) => access_cli::reset_from_boot_file(f, &state),
            None => access_cli::reset_password(&state),
        });
    }
    if !args.web_dir.join("index.html").exists() {
        log::warn!("no web UI at {} (build it with `npm run build` in web/); the API still works", args.web_dir.display());
    }

    let config_file = args.config_file.clone();
    // Windows and macOS: the settings are in the person's own folder, which nothing made yet (the package makes /var/lib/skyctl on Linux)
    #[cfg(any(windows, target_os = "macos"))]
    if let Some(dir) = config_file.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }
    let storage = std::sync::Arc::new(storage::Storage::load(args.config_file, args.data_dir));
    // an existing box never sees the first-run setup (ADR 0060): decided before the engine writes anything of its own
    boxinfo::migrate(storage.config_file());
    log::info!("captures go to {}", storage.dir().display());
    #[cfg(feature = "sim-faults")]
    crashpoints::install_file_hook();
    // a save that was cut leaves `.part` files and, from older versions, short frames: set right before anything can write (no writer is alive yet)
    {
        let sw = skyctl_core::durable::sweep_fits(&storage.dir(), 200_000);
        for p in &sw.removed_parts {
            log::warn!("removed the leftover of an interrupted save: {}", p.display());
        }
        for p in &sw.whole_parts {
            log::warn!("a whole frame was never renamed (the power went between its sync and its rename); left as {}", p.display());
        }
        for p in &sw.short_files {
            log::warn!("this FITS file is shorter than its header says (an interrupted save); it is not deleted and must not be counted: {}", p.display());
        }
    }
    let stretch = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(config::read(storage.config_file()).get("preview_stretch").and_then(|v| v.as_bool()).unwrap_or(false)));
    let demand = std::sync::Arc::new(preview::Demand::default());
    let (handle, engine_thread) = engine::spawn(storage.clone(), stretch.clone(), demand.clone());
    thumbs::start(handle.status.clone()); // small pictures of counted deep-sky frames (it holds no engine handle)
    stack_api::spawn_watchdog(storage.config_file().parent().map(|p| p.to_path_buf()).unwrap_or_default());
    // it holds a handle to the engine: the engine stops (and runs shutdown()) only when every handle is gone, so it is ended before the join below
    let mut stall_watch = None;
    {
        // a frozen engine is written to the log even when nobody has the page open
        let h = handle.clone();
        stall_watch = Some(tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let mut s = status::Status::default();
                h.mark_stall(&mut s);
            }
        }));
    }
    // who may call what (ADRs 0064 to 0067): its files live next to the settings (/var/lib/skyctl in the package), 0600
    let state_dir = access_cli::state_dir(args.state_dir.as_deref(), storage.config_file());
    storage.protect(&state_dir);
    let access = access_http::Access::new(&state_dir, handle.journal.clone());
    // a password to import ONCE (the variable only: a flag would show in `ps`): hashed into the password file, ignored from then on
    access.import_env_password(&std::env::var("SKYCTL_PASSWORD").unwrap_or_default());
    match access.state() {
        skyctl_access::store::State::Open => log::warn!("the box has no password, so everyone on the network may use it (set one in Settings, Security)"),
        skyctl_access::store::State::Password => log::info!("password protection is on"),
        skyctl_access::store::State::Locked(why) => log::error!("{why}: nobody can sign in until the password is reset at the box (sudo skyctl-server --reset-password)"),
    }
    let journal = handle.journal.clone();
    let auth_word = access.auth_word();
    let tailnet = access.remote.clone();
    // the sky's own small pool and the pack (read once now, before any recording; a box without the pack says "no sky data yet")
    let mut opts = api::Options::from_env();
    opts.sky = std::sync::Arc::new(skyapi::Sky::new(skyapi::Sky::default_dirs(&state_dir)).with_store(skystore::SkyStore::open(&state_dir.join("sky"))));
    opts.sky.preload();
    // the box's 12 V outputs, when it declares any (ADR 0095): a thread of their own, which reads the engine's status for the interlocks
    {
        let (status, night) = (handle.status.clone(), opts.night.clone());
        opts.power = powerout::Power::from_env(&state_dir, &config_file, move || {
            let mut s = status.borrow().clone();
            night::stamp(&mut s, &night);
            s
        });
    }
    opts.plans = std::sync::Arc::new(planstore::PlanStore::open(&state_dir.join("plans")));
    // the Secure address (ADR 0085): nothing is sent anywhere unless the person turned it on in Settings; the task never blocks the start
    // not on Windows or macOS yet (ADR 0094): the default says it is not available
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        opts.secure = securename::SecureName::open(&state_dir, std::sync::Arc::new(securename::SystemHost { wifi: opts.wifi.clone() }), Some(journal.clone()), securename::Config::from_env());
    }
    let _secure_task = opts.secure.spawn();
    wifi::watch(opts.wifi.clone(), journal.clone());
    // what the box keeps about each version it ran: notes, Marked good, hours (ADR 0098)
    opts.updates = std::sync::Arc::new(updates::Updates::open(&state_dir, opts.desktop()));
    opts.updates.spawn_tasks();
    opts.notify = std::sync::Arc::new(notify::Notify::open(&state_dir));
    notify::watch(opts.notify.clone(), handle.status.clone(), handle.journal.clone(), config_file.clone(), opts.night.clone());
    // the persistent run (S3): what a power cut left of a night is read, its frames are counted once and it is decided whether it can go on; the
    // night plan's journal is kept from now on. Moves nothing.
    let recovered = runrec::recover_at_start(&state_dir, &storage.dir());
    opts.night.set_runs(state_dir.clone(), storage.dir());
    opts.night.set_horizon(limits::read(&config_file));
    // S4: once the devices are up the box READS them, stops a move of its own that was left running, and says what has to move. Moves nothing.
    opts.skyview_dirs = skyview::default_dirs(&state_dir);
    opts.colour_dirs = skyview::colour_dirs(&state_dir);
    opts.colour = std::sync::Arc::new(skycolour::SkyColour::new(state_dir.join("sky").join("colour")));
    opts.deep_dirs = skyview::deep_dirs(&state_dir);
    let state_night = opts.night.clone();
    // the cooler's history (deep sky): read from the status; like the other watchers it holds a handle, so it is ended before the engine is joined
    let cooler_watch = coolerhistory::spawn(handle.clone(), opts.cooler_history.clone());
    // asks the engine to stop at the signal: a handle that a task the server cannot end still holds (a page's status socket, a preview stream)
    // would otherwise keep it, and the process, running until systemd's SIGKILL (2026-12-22)
    let engine_stop = handle.clone();
    let drive = storage.clone();
    let stop_record = storage.config_file().to_path_buf();
    let state = api::AppState { engine: handle, storage, stretch, demand, opts, access };
    // F18 of #656: a public page listed before the save refused them stays honoured and is said out loud, a few at most
    for o in access_http::public_origins_at_start(&state.access).into_iter().take(3) {
        log::warn!("Security lists a public origin ({o}): it is still honoured, remove it in Settings, Security");
        let _ = state.engine.call(engine::Command::PostNotice { level: "warning", key: "notice.public_origin_listed", params: vec![("origin", o)] }).await;
    }
    let mut prologue_task = None;
    if let Some(p) = recovered.and_then(|r| r.pending) {
        let rig = runcheck::EngineRig { engine: state.engine.clone(), night: state.opts.night.clone(), app: Some(state.clone()) };
        let store = runstore::RunStore::in_state_dir(&state_dir);
        prologue_task = Some(tokio::spawn(async move { runcheck::prologue(&rig, &store, &p, &runcheck::Config::default()).await; }));
    }
    let (tls_secure, tls_access) = (state.opts.secure.clone(), state.access.clone());
    #[cfg(any(windows, target_os = "macos"))]
    let reach = state.opts.reach.clone();
    let app = api::router(state, args.web_dir);
    // SIGTERM (systemctl stop and restart, apt) and Ctrl-C end the same way: the engine's shutdown() runs once the servers are down
    let shutdown = async move {
        shutdown::wait_then_log(shutdown::signal()).await;
        // the last resort first, then the clean-stop record (the cooler restore reads it), before anything that can block
        shutdown::start_watchdog();
        shutdown::step("the clean-stop record", || engine::record_service_stop(&stop_record));
    };
    let bound = listen::bind(args.bind.as_deref()).await?;
    if let Some(why) = &bound.fallback {
        log::warn!("{why}");
        journal.append(serde_json::json!({ "event": "port_fallback", "detail": { "text": why, "serving": bound.ports() } }));
    }
    for l in &bound.listeners {
        log::info!("SkyCtl listening on http://{}", l.local_addr()?);
    }
    boxinfo::set_ports(bound.ports());
    #[cfg(any(windows, target_os = "macos"))]
    platform::diag::set_port(bound.ports().into_iter().find(|p| *p == listen::PORT_LEGACY).unwrap_or_else(|| bound.visible_port()));
    #[cfg(any(windows, target_os = "macos"))]
    platform::network::watch(reach, bound.ports().into_iter().find(|p| *p == listen::PORT_LEGACY).unwrap_or_else(|| bound.visible_port()));
    announce::start(std::sync::Arc::new(announce::Avahi::default()), announce_info(&config_file, bound.visible_port(), journal.box_id(), auth_word));
    // the remote listener (ADR 0069): loopback only, for `tailscale serve`; it never takes the box down (a taken port is a log line)
    // none on Windows or macOS (ADR 0094): remote access is not available there, so nothing listens for it
    let remote_bind = if cfg!(any(windows, target_os = "macos")) { "off" } else { args.remote_bind.as_str() };
    let remote_listener = match remote::parse_bind(remote_bind) {
        Ok(Some(a)) => match tokio::net::TcpListener::bind(a).await {
            Ok(l) => {
                log::info!("remote listener on http://{} (for tailscale serve; every request needs a session, a token or a mapped tailnet login)", l.local_addr()?);
                tailnet.set_bind(l.local_addr().ok());
                Some(l)
            }
            Err(e) => {
                log::warn!("remote listener: cannot listen on {a}: {e}; remote access is off");
                None
            }
        },
        Ok(None) => {
            log::info!("remote listener: off");
            None
        }
        Err(e) => {
            log::error!("{e}; remote access is off");
            None
        }
    };
    tailnet.watch();
    if remote_listener.is_some() {
        // serving that the person turned on and Tailscale lost (it may not survive a reboot: unverified) is applied again
        let sd = state_dir.clone();
        tokio::task::spawn_blocking(move || {
            if remote::helper::reapply_serve_if_missing(&remote::helper::Env::system(), &sd) {
                log::info!("tailscale serve was off although it had been turned on: applied again");
            }
        });
    }
    // one shutdown for all listeners
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    tokio::spawn(async move {
        let _ = shutdown.await;
        let _ = stop_tx.send(true);
    });
    let mut servers = tokio::task::JoinSet::new();
    for l in bound.listeners {
        servers.spawn(listen::serve(l, app.clone(), stop_rx.clone()));
    }
    if let Some(l) = remote_listener {
        servers.spawn(listen::serve(l, app.clone().layer(axum::middleware::from_fn(remote::mark_remote)), stop_rx.clone()));
    }
    // the Secure address's TLS listener (ADR 0085, H3): next to the plain ones, only while a good certificate exists, never replacing them
    {
        let (a, stop) = (app.clone(), stop_rx.clone());
        servers.spawn(async move {
            securename::tls::run(tls_secure, tls_access, a, std::env::var("SKYCTL_SECURE_BIND").ok(), stop).await;
            Ok(())
        });
    }
    drop(app);
    // after the signal the servers get 5 s to finish their requests; a page that holds a status stream open would otherwise keep them
    // (and the engine's shutdown() behind them) waiting until systemd gives up at TimeoutStopSec and kills the process
    let mut stopped = stop_rx.clone();
    let late = async move {
        let _ = stopped.wait_for(|s| *s).await;
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    };
    tokio::pin!(late);
    loop {
        tokio::select! {
            r = servers.join_next() => match r {
                Some(r) => r??,
                None => break,
            },
            _ = &mut late => {
                log::warn!("connections still open 5 s after the stop signal: closing them");
                servers.abort_all();
                while servers.join_next().await.is_some() {}
                break;
            }
        }
    }
    log::info!("shutdown: the web servers are down");
    // `app` (and the engine handle inside it) is dropped here; the engine stops the mount and exits.
    if let Some(w) = stall_watch { w.abort(); let _ = w.await; }
    // the prologue holds the box's state (and so a handle to the engine) while it waits for the devices: it ends here, or the join below would wait for it
    // a plan's executor, a night runner and the chain of "Go back to the plan" hold the state too: the journal says `interrupted`, then they end
    let ended = shutdown::step("ending the plan's tasks", || bgtasks::interrupt_all(&state_night));
    if ended > 0 {
        log::warn!("{ended} running task(s) of a plan were ended by the shutdown: the run is read as an interruption at the next start");
    }
    if let Some(w) = prologue_task { w.abort(); let _ = w.await; }
    cooler_watch.abort();
    let _ = cooler_watch.await;
    // the engine is told to stop, whoever still holds a handle; it runs its shutdown() (each step logged) and ends its thread
    shutdown::step_name("stopping the engine");
    let t = std::time::Instant::now();
    engine_stop.request_stop();
    drop(engine_stop);
    match tokio::time::timeout(ENGINE_STOP, tokio::task::spawn_blocking(move || engine_thread.join())).await {
        Ok(_) => log::info!("shutdown: the engine stopped: {} ms", t.elapsed().as_millis()),
        Err(_) => log::error!("shutdown: the engine did not stop within {} s; the process exits without it", ENGINE_STOP.as_secs()),
    }
    // the last writes (notes, logs) reach the drive now: on exFAT this also clears the volume's "in use" mark, so a shutdown or reboot
    // that cannot unmount the drive afterwards does not leave it "not properly unmounted"
    shutdown::step("writing the capture drive's cache out", || storage::sync_filesystem(&drive.dir()));
    Ok(())
}

/// How long the engine's own shutdown may take (a recording buffer still in RAM is written to the drive in it); the watchdog bounds the whole stop.
const ENGINE_STOP: std::time::Duration = shutdown::FLUSH_LIMIT;

/// What the box announces on the network: its id, name, mode, setup step and port (the box identity of ADR 0060). No site, no serial number.
fn announce_info(config_file: &std::path::Path, port: u16, box_id: &str, auth: &str) -> announce::Info {
    let b = boxinfo::load(config_file);
    announce::Info {
        name: boxinfo::effective_name(&b, box_id),
        box_id: box_id.to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        mode: b.mode,
        setup: b.setup.step,
        auth: auth.to_string(), // "open" or "password", from the access store (not from the environment variable, which is only imported)
        port,
        hostname: boxinfo::hostname().unwrap_or_default(),
    }
}
