//! SkyCtl server: camera + mount + tracking + capture, controlled from a web page.

mod access_cli;
mod access_http;
#[cfg(test)]
mod access_tests;
mod api;
mod openapi;
mod platesolve;
mod power;
mod sdkcheck;
mod solverdata;
mod starfind;
mod sampling;
#[cfg(test)]
mod bench;
mod calkey;
mod calmaster;
mod calstore;
mod pointing;
mod guidediag;
mod catalog;
mod asynclog;
mod config;
mod engine;
mod heartbeat;
mod idempotency;
mod journal;
mod occluder;
#[cfg(test)]
mod eclipse_tests;
mod browse;
mod diag;
mod diag_api;
mod files;
mod layout;
mod logs;
mod memory;
mod ratemeter;
mod msg;
mod preview;
mod security;
mod seqplan;
mod boxinfo;
mod servertz;
mod sessionlog;
mod setups;
mod sitetime;
mod stopwatch;
#[cfg(test)]
mod padlease_tests;
mod stack_api;
mod stack_best;
mod stackbridge;
mod status;
mod storage;
mod sunmodel;
#[cfg(test)]
mod target_tests;

use clap::Parser;
use std::path::PathBuf;

#[derive(Parser)]
#[command(version, about)]
struct Args {
    /// Address to listen on (plain HTTP). Without SKYCTL_PASSWORD there is no authentication: trusted networks only.
    #[arg(long, default_value = "0.0.0.0:8080", env = "SKYCTL_BIND")]
    bind: String,
    /// Default capture directory. A location chosen in the web UI (saved in --config-file) takes precedence.
    #[arg(long, default_value = "data", env = "SKYCTL_DATA_DIR")]
    data_dir: PathBuf,
    /// Where settings chosen in the web UI are saved.
    #[arg(long, default_value = "skyctl.json", env = "SKYCTL_CONFIG")]
    config_file: PathBuf,
    /// A password to import (once) as the box's password: it is hashed into the password file and the variable is ignored from then on (delete it). Empty: none. Sign-in, devices and tokens are in Settings, Security.
    #[arg(long, default_value = "", env = "SKYCTL_PASSWORD", hide_env_values = true)]
    password: String,
    /// Built web UI (web/dist).
    #[arg(long, default_value = "web/dist", env = "SKYCTL_WEB_DIR")]
    web_dir: PathBuf,
    /// Test every camera that is plugged in (list, open, read the controls, take ten short frames), print what happened and exit. Run by
    /// `skyctl-diag` with the app stopped; it runs in its own process, so a crashing camera library cannot take the app with it.
    #[arg(long)]
    diag_cameras: bool,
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
    // the old names of the settings (the variables that began with the old product name) are copied to the new ones before any thread exists (set_var is only safe then), and before clap reads them
    let old_names = skyctl_core::env::adopt_legacy_names();
    tokio::runtime::Builder::new_multi_thread().enable_all().build()?.block_on(run(old_names))
}

async fn run(old_names: Vec<String>) -> std::io::Result<()> {
    env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info,zbus=warn,tracing=warn")).init();
    for line in &old_names {
        log::warn!("{line}");
    }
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
    if args.reset_password || args.reset_from_boot_file.is_some() {
        // the box's own account commands: they read no settings and start no engine (run as root, by a person or by `skyctl-reset.service`)
        let default_state = std::path::Path::new("/var/lib/skyctl");
        let state = access_cli::state_dir(args.state_dir.as_deref().or(Some(default_state)), &args.config_file);
        std::process::exit(match &args.reset_from_boot_file {
            Some(f) => access_cli::reset_from_boot_file(f, &state),
            None => access_cli::reset_password(&state),
        });
    }
    if !args.web_dir.join("index.html").exists() {
        log::warn!("no web UI at {} (build it with `npm run build` in web/); the API still works", args.web_dir.display());
    }

    if let Some(old) = config::adopt_legacy_settings(&args.config_file) {
        log::info!("first start under the new name: the settings of {} were copied to {} (the old file is kept)", old.display(), args.config_file.display());
    }
    let storage = std::sync::Arc::new(storage::Storage::load(args.config_file, args.data_dir));
    // an existing box never sees the first-run setup (ADR 0060): decided before the engine writes anything of its own
    boxinfo::migrate(storage.config_file());
    log::info!("captures go to {}", storage.dir().display());
    let stretch = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let demand = std::sync::Arc::new(preview::Demand::default());
    let (handle, engine_thread) = engine::spawn(storage.clone(), stretch.clone(), demand.clone());
    stack_api::spawn_watchdog(storage.config_file().parent().map(|p| p.to_path_buf()).unwrap_or_default());
    {
        // a frozen engine is written to the log even when nobody has the page open
        let h = handle.clone();
        tokio::spawn(async move {
            loop {
                tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                let mut s = status::Status::default();
                h.mark_stall(&mut s);
            }
        });
    }
    // who may call what (ADRs 0064 to 0067): its files live next to the settings (/var/lib/skyctl in the package), 0600
    let state_dir = access_cli::state_dir(args.state_dir.as_deref(), storage.config_file());
    storage.protect(&state_dir);
    let access = access_http::Access::new(&state_dir, handle.journal.clone());
    access.import_env_password(&args.password);
    match access.state() {
        skyctl_access::store::State::Open => log::warn!("the box has no password: everyone on the network may use it (set one in Settings, Security)"),
        skyctl_access::store::State::Password => log::info!("password protection is on"),
        skyctl_access::store::State::Locked(why) => log::error!("{why}: nobody can sign in until the password is reset at the box (sudo skyctl-server --reset-password)"),
    }
    let app = api::router(api::AppState { engine: handle, storage, stretch, demand, opts: api::Options::from_env(), access }, args.web_dir);
    let shutdown = async {
        let _ = tokio::signal::ctrl_c().await;
        log::info!("shutting down");
    };
    let listener = tokio::net::TcpListener::bind(&args.bind).await?;
    log::info!("SkyCtl listening on http://{}", listener.local_addr()?);
    boxinfo::set_ports(vec![listener.local_addr()?.port()]);
    // the peer's address goes to the access middleware (rate limits, the audit, the loopback rule)
    axum::serve(listener, app.into_make_service_with_connect_info::<std::net::SocketAddr>()).with_graceful_shutdown(shutdown).await?;
    // `app` (and the engine handle inside it) is dropped here; the engine stops the mount and exits.
    let _ = tokio::task::spawn_blocking(move || engine_thread.join()).await;
    Ok(())
}
