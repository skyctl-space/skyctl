//! SkyCtl for Windows and macOS: a window on the server's own web page, a tray (menu bar) icon, one instance, and updates
//! installed only on the person's click while the server is idle. It holds no app logic, and the page gets no Tauri API (there is no capability file).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod server;
mod shlog;
mod upd;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use server::{Server, PORT};
use skyctl_shell_logic::{busy, Stop};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
#[cfg(target_os = "macos")]
use tauri::menu::Submenu;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::webview::NewWindowResponse;
use tauri::{AppHandle, Manager, Url, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent, Wry};
use tauri_plugin_autostart::ManagerExt;
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
use tauri_plugin_updater::UpdaterExt;

struct Shell {
    server: Server,
    /// One of start, stop and update at a time.
    turn: Mutex<()>,
    /// The bundled "starting" page, to go back to when the server is not there.
    splash: Mutex<Option<Url>>,
    update_item: Mutex<Option<MenuItem<Wry>>>,
}

/// The system, in the words the person reads.
const SYSTEM: &str = if cfg!(target_os = "macos") { "macOS" } else { "Windows" };
/// Where the icon sits.
const TRAY: &str = if cfg!(target_os = "macos") { "menu bar" } else { "tray" };

/// The app's folder, `%LOCALAPPDATA%\app.skyctl.desktop` or `~/Library/Application Support/app.skyctl.desktop`, known before Tauri is up so
/// that the log starts with the first line.
fn state_dir() -> PathBuf {
    #[cfg(target_os = "macos")]
    if let Some(home) = std::env::var_os("HOME") {
        return PathBuf::from(home).join("Library/Application Support/app.skyctl.desktop");
    }
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join("app.skyctl.desktop")
}

fn server_exe() -> std::io::Result<PathBuf> {
    let exe = std::env::current_exe()?;
    Ok(exe.with_file_name(if cfg!(windows) { "skyctl-server.exe" } else { "skyctl-server" }))
}

/// The diagnostics zip at `out`. Works without the server: that is why it is the shell that makes it.
fn diagnostics(state: &Path, out: &Path, version: &str) -> Result<(), String> {
    let exe = server_exe().map_err(|e| e.to_string())?;
    let options = skyctl_windiag::Options { state, server_exe: &exe, port: PORT, out, app_version: version, stamp: &shlog::stamp(), camera_test: true };
    let made = skyctl_windiag::collect(&options);
    shlog::log(&match &made {
        Ok(()) => "diagnostics saved".to_string(),
        Err(e) => format!("diagnostics: {e}"),
    });
    made
}

fn main() {
    let context = tauri::generate_context!();
    let version = context.config().version.clone().unwrap_or_else(|| "0.0.0".into());
    shlog::start(&state_dir());
    let args: Vec<String> = std::env::args().collect();
    shlog::log(&format!("SkyCtl {version} started with {:?}", args.get(1..).unwrap_or_default()));
    // `SkyCtl.exe --diagnostics <file.zip>`: the same file as the tray's menu, without a window (and beside a running app)
    if let Some(i) = args.iter().position(|a| a == "--diagnostics") {
        let out = args.get(i + 1).map(PathBuf::from);
        std::process::exit(match out.map(|out| diagnostics(&state_dir(), &out, &version)) {
            Some(Ok(())) => 0,
            _ => 1,
        });
    }
    let app = tauri::Builder::default()
        // first: a second start hands its arguments to the running app and ends
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if args.iter().any(|a| a == "--quit") {
                quit(app.clone(), false);
            } else {
                open(app.clone());
            }
        }))
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec!["--hidden"])))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .setup(setup)
        .on_menu_event(|app, event| {
            if event.id.as_ref() == "app-quit" {
                quit(app.clone(), true);
            }
        })
        .on_window_event(|window, event| {
            // closing the window does not stop SkyCtl: phones and a recording go on; the tray quits
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(context)
        .inspect_err(|e| shlog::log(&format!("SkyCtl could not start: {e}")))
        .expect("SkyCtl could not start");
    app.run(|_app, _event| {
        // macOS: a click on the Dock icon brings the window back
        #[cfg(target_os = "macos")]
        if let tauri::RunEvent::Reopen { .. } = _event {
            open(_app.clone());
        }
    });
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let exe_dir = std::env::current_exe()?.parent().ok_or("no program folder")?.to_path_buf();
    let server = Server {
        exe: exe_dir.join(if cfg!(windows) { "skyctl-server.exe" } else { "skyctl-server" }),
        web: app.path().resource_dir()?.join("web"),
        state: app.path().app_local_data_dir()?,
        recordings: app.path().picture_dir()?.join("SkyCtl"),
        version: app.package_info().version.to_string(),
        watched: Default::default(),
        stopping: Default::default(),
    };
    app.manage(Arc::new(Shell { server, turn: Mutex::new(()), splash: Mutex::new(None), update_item: Mutex::new(None) }));
    let handle = app.handle().clone();
    if std::env::args().any(|a| a == "--quit") {
        quit(handle, false);
        return Ok(());
    }
    // the updater is in the configuration only in a build made with the project's update key
    let updates = app.config().plugins.0.contains_key("updater");
    if updates {
        handle.plugin(tauri_plugin_updater::Builder::new().build())?;
    }
    let hidden = std::env::args().any(|a| a == "--hidden");
    let window = window(&handle, !hidden)?;
    *shell(&handle).splash.lock().unwrap() = window.url().ok();
    #[cfg(target_os = "macos")]
    app_menu(&handle)?;
    tray(&handle, updates)?;
    open_in(handle.clone(), !hidden);
    watch(handle.clone());
    if updates {
        upd::start(&handle);
        let handle = handle.clone();
        std::thread::spawn(move || loop {
            std::thread::sleep(Duration::from_secs(20));
            check_for_update(&handle, false);
            std::thread::sleep(Duration::from_secs(24 * 60 * 60));
        });
    }
    Ok(())
}

fn shell(app: &AppHandle) -> Arc<Shell> {
    app.state::<Arc<Shell>>().inner().clone()
}

fn page() -> Url {
    Url::parse(&format!("http://localhost:{PORT}/")).expect("a fixed address")
}

/// The menu bar at the top of the screen. Its Quit is ours, so that Cmd+Q asks the server first, as the menu bar icon's does; the Edit menu is
/// what gives the page copy and paste.
#[cfg(target_os = "macos")]
fn app_menu(app: &AppHandle) -> tauri::Result<()> {
    let quit = MenuItem::with_id(app, "app-quit", "Quit SkyCtl", true, Some("Cmd+Q"))?;
    let skyctl = Submenu::with_items(app, "SkyCtl", true, &[&PredefinedMenuItem::hide(app, None)?, &PredefinedMenuItem::hide_others(app, None)?, &PredefinedMenuItem::separator(app)?, &quit])?;
    let edit = Submenu::with_items(app, "Edit", true, &[&PredefinedMenuItem::undo(app, None)?, &PredefinedMenuItem::redo(app, None)?, &PredefinedMenuItem::separator(app)?, &PredefinedMenuItem::cut(app, None)?, &PredefinedMenuItem::copy(app, None)?, &PredefinedMenuItem::paste(app, None)?, &PredefinedMenuItem::select_all(app, None)?])?;
    let window = Submenu::with_items(app, "Window", true, &[&PredefinedMenuItem::minimize(app, None)?, &PredefinedMenuItem::fullscreen(app, None)?, &PredefinedMenuItem::close_window(app, None)?])?;
    app.set_menu(Menu::with_items(app, &[&skyctl, &edit, &window])?)?;
    Ok(())
}

/// Our own page (the server's) or the bundled splash. Anything else is the person's browser's business.
fn ours(url: &Url) -> bool {
    match (url.scheme(), url.host_str()) {
        ("tauri", _) | (_, Some("tauri.localhost")) | ("about", _) => true,
        ("http", Some("localhost" | "127.0.0.1")) => url.port_or_known_default() == Some(PORT),
        _ => false,
    }
}

fn outside(url: &Url) {
    if matches!(url.scheme(), "http" | "https") {
        let _ = tauri_plugin_opener::open_url(url.as_str(), None::<&str>);
    }
}

fn window(app: &AppHandle, visible: bool) -> tauri::Result<WebviewWindow> {
    let builder = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()));
    // the page greys what this window cannot do: WKWebView does not give a page the computer's location (a browser on the same Mac does)
    #[cfg(target_os = "macos")]
    let builder = builder.initialization_script("window.__SKYCTL_SHELL__ = 'macos'");
    builder
        .title("SkyCtl")
        .inner_size(1280.0, 820.0)
        .min_inner_size(400.0, 500.0)
        .visible(visible)
        .on_navigation(|url| {
            if ours(url) {
                return true;
            }
            outside(url);
            false
        })
        .on_new_window(|url, _| {
            outside(&url);
            NewWindowResponse::Deny
        })
        .build()
}

/// Writes a line on the splash page (which has no script and no API of its own).
fn say(app: &AppHandle, text: &str) {
    let Some(w) = app.get_webview_window("main") else { return };
    if w.url().is_ok_and(|u| u.scheme() == "http" && u.host_str() == Some("localhost")) {
        if let Some(splash) = shell(app).splash.lock().unwrap().clone() {
            let _ = w.navigate(splash);
            std::thread::sleep(Duration::from_millis(500));
        }
    }
    let quoted = serde_json::Value::from(text).to_string();
    let _ = w.eval(&format!("document.getElementById('msg').textContent = {quoted}"));
}

fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window("main") {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

fn open(app: AppHandle) {
    open_in(app, true);
}

/// Starts or finds the server and shows its page.
fn open_in(app: AppHandle, visible: bool) {
    std::thread::spawn(move || {
        if visible {
            show(&app);
        }
        let s = shell(&app);
        let _turn = s.turn.lock().unwrap();
        match s.server.ensure() {
            Ok(()) => {
                if let Some(w) = app.get_webview_window("main") {
                    if w.url().map_or(true, |u| u.port_or_known_default() != Some(PORT)) {
                        let _ = w.navigate(page());
                    }
                }
            }
            Err(why) => {
                shlog::log(&why);
                // the splash may still be loading
                std::thread::sleep(Duration::from_secs(1));
                say(&app, &format!("{why}. To report it: \"Save diagnostics...\" in the menu of the {TRAY} icon."));
                show(&app);
            }
        }
    });
}

/// Says so when the server goes away by itself (it is not started again behind the person's back).
fn watch(app: AppHandle) {
    std::thread::spawn(move || {
        let (mut seen, mut misses) = (false, 0u32);
        loop {
            std::thread::sleep(Duration::from_secs(5));
            if Server::answering() {
                (seen, misses) = (true, 0);
                continue;
            }
            misses += 1;
            if seen && misses == 3 {
                seen = false;
                let s = shell(&app);
                let _turn = s.turn.lock().unwrap();
                if s.server.our_pid().is_none() {
                    say(&app, &format!("The SkyCtl server stopped. Choose \"Open SkyCtl\" in the {TRAY} menu to start it again, or \"Save diagnostics...\" to report it."));
                }
            }
        }
    });
}

fn info(app: &AppHandle, kind: MessageDialogKind, text: String) {
    shlog::log(&format!("told the person: {text}"));
    app.dialog().message(text).title("SkyCtl").kind(kind).show(|_| {});
}

fn ask(app: &AppHandle, text: String, yes: &str, no: &str) -> bool {
    app.dialog().message(text).title("SkyCtl").buttons(MessageDialogButtons::OkCancelCustom(yes.into(), no.into())).blocking_show()
}

/// Stops the server and ends the app; refused, with the reason, while the server is working.
fn quit(app: AppHandle, confirm: bool) {
    std::thread::spawn(move || {
        let s = shell(&app);
        if Server::answering() {
            if s.server.our_pid().is_none() {
                // started by hand or by somebody else: not ours to stop
                if !confirm || ask(&app, "The SkyCtl server was not started by this app and keeps running. Close the app?".into(), "Close", "Cancel") {
                    app.exit(0);
                }
                return;
            }
            if let Some(why) = busy(&s.server.status(), Stop::Quit) {
                info(&app, MessageDialogKind::Warning, format!("Not now: {why}.\n\nStop it in SkyCtl first. Closing the window leaves it running."));
                return;
            }
            if confirm && !ask(&app, "Quit SkyCtl? The server stops, and phones lose their connection.".into(), "Quit", "Cancel") {
                return;
            }
        }
        let _turn = s.turn.lock().unwrap();
        // a person may have started a recording while the question was on screen
        if Server::answering() && s.server.our_pid().is_some() {
            if let Some(why) = busy(&s.server.status(), Stop::Quit) {
                info(&app, MessageDialogKind::Warning, format!("Not now: {why}."));
                return;
            }
        }
        match s.server.stop() {
            Ok(()) => app.exit(0),
            Err(why) => info(&app, MessageDialogKind::Error, format!("{why}. The log is {}", s.server.log_file().display())),
        }
    });
}

/// Looks for an update. `asked`: the person chose it in the menu, so the answer is said even when there is nothing.
fn check_for_update(app: &AppHandle, asked: bool) {
    let found = tauri::async_runtime::block_on(async { app.updater()?.check().await });
    let s = shell(app);
    match found {
        Ok(Some(u)) => {
            if let Some(item) = s.update_item.lock().unwrap().as_ref() {
                let _ = item.set_text(format!("Update to {}...", u.version));
            }
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.set_title(&format!("SkyCtl (update {} available, see the {TRAY} icon)", u.version));
            }
            if asked {
                install(app, u);
            }
        }
        Ok(None) if asked => info(app, MessageDialogKind::Info, "This is the newest version.".into()),
        Err(e) if asked => info(app, MessageDialogKind::Warning, format!("Could not look for an update: {e}")),
        Err(e) => shlog::log(&format!("could not look for an update: {e}")),
        _ => {}
    }
}

/// Downloads, checks the signature (the updater does), and installs: only on the person's yes and only while the server is idle.
fn install(app: &AppHandle, update: tauri_plugin_updater::Update) {
    let s = shell(app);
    let idle = || -> Result<(), String> {
        if !Server::answering() {
            return Ok(());
        }
        if s.server.our_pid().is_none() {
            return Err("the server was not started by this app: stop it first".into());
        }
        busy(&s.server.status(), Stop::Update).map_or(Ok(()), |why| Err(why.to_string()))
    };
    let not_now = |why: String| info(app, MessageDialogKind::Warning, format!("The update waits: {why}."));
    if skyctl_shell_logic::updates::pinned(&skyctl_shell_logic::updates::dir(&s.server.state)) {
        return not_now("this version is pinned (Settings > Updates > Stay on this version)".into());
    }
    if let Err(why) = idle() {
        return not_now(why);
    }
    if !ask(app, format!("Update SkyCtl to {}? It closes and installs; phones lose their connection for a moment.", update.version), "Update", "Later") {
        return;
    }
    let bytes = match tauri::async_runtime::block_on(update.download(|_, _| {}, || {})) {
        Ok(b) => b,
        Err(e) => return info(app, MessageDialogKind::Error, format!("The download failed: {e}")),
    };
    let _turn = s.turn.lock().unwrap();
    // checked again: the download took a while
    if let Err(why) = idle() {
        return not_now(why);
    }
    if let Err(why) = s.server.stop() {
        return info(app, MessageDialogKind::Error, why);
    }
    // on Windows this starts the installer and ends the app; on macOS it replaces the app in place, which is then started again
    match update.install(bytes) {
        Ok(()) => {
            #[cfg(target_os = "macos")]
            app.restart();
        }
        Err(e) => {
            info(app, MessageDialogKind::Error, format!("The update could not be installed: {e}"));
            let _ = s.server.ensure();
        }
    }
}

/// Asks where, makes the zip and shows it in its folder.
fn save_diagnostics(app: AppHandle, item: MenuItem<Wry>) {
    let _ = item.set_enabled(false);
    std::thread::spawn(move || {
        let s = shell(&app);
        let mut dialog = app.dialog().file().set_file_name(format!("skyctl-diag-{}.zip", shlog::stamp())).add_filter("Zip", &["zip"]);
        if let Ok(desktop) = app.path().desktop_dir() {
            dialog = dialog.set_directory(desktop);
        }
        if let Some(Ok(out)) = dialog.blocking_save_file().map(|f| f.into_path()) {
            let _ = item.set_text("Saving diagnostics...");
            match diagnostics(&s.server.state, &out, &s.server.version) {
                Ok(()) => {
                    let _ = tauri_plugin_opener::reveal_item_in_dir(&out);
                    info(&app, MessageDialogKind::Info, format!("Saved to {}.\n\nAttach it to an issue on GitHub (github.com/skyctl-space/skyctl/issues) and say what was wrong. Your site, passwords, serial numbers and {SYSTEM} account name are removed.", out.display()));
                }
                Err(e) => info(&app, MessageDialogKind::Error, format!("The diagnostics could not be saved: {e}")),
            }
        }
        let _ = item.set_text("Save diagnostics...");
        let _ = item.set_enabled(true);
    });
}

fn tray(app: &AppHandle, updates: bool) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let autostart_text = if cfg!(target_os = "macos") { "Start at login" } else { "Start with Windows" };
    let autostart = CheckMenuItem::with_id(app, "autostart", autostart_text, true, app.autolaunch().is_enabled().unwrap_or(false), None::<&str>)?;
    let menu = Menu::new(app)?;
    menu.append(&item("open", "Open SkyCtl")?)?;
    menu.append(&item("browser", "Open in the browser")?)?;
    menu.append(&item("logs", "Open the logs folder")?)?;
    let diag = item("diag", "Save diagnostics...")?;
    menu.append(&diag)?;
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&autostart)?;
    if updates {
        let u = item("update", "Check for updates...")?;
        menu.append(&u)?;
        *shell(app).update_item.lock().unwrap() = Some(u);
    }
    menu.append(&PredefinedMenuItem::separator(app)?)?;
    menu.append(&item("quit", "Quit SkyCtl")?)?;
    let mut tray = TrayIconBuilder::with_id("main")
        .tooltip("SkyCtl")
        .menu(&menu)
        // a menu bar icon opens its menu on a click, a Windows tray icon opens the window
        .show_menu_on_left_click(cfg!(target_os = "macos"))
        .on_tray_icon_event(|tray, event| {
            if let (false, TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. }) = (cfg!(target_os = "macos"), event) {
                open(tray.app_handle().clone());
            }
        })
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => open(app.clone()),
            "browser" => outside(&page()),
            "logs" => {
                let _ = tauri_plugin_opener::open_path(shell(app).server.state.clone(), None::<&str>);
            }
            "diag" => save_diagnostics(app.clone(), diag.clone()),
            "autostart" => {
                let a = app.autolaunch();
                let on = a.is_enabled().unwrap_or(false);
                if let Err(e) = if on { a.disable() } else { a.enable() } {
                    info(app, MessageDialogKind::Warning, format!("Could not change \"{autostart_text}\": {e}"));
                }
                let _ = autostart.set_checked(a.is_enabled().unwrap_or(false));
            }
            "update" => {
                let app = app.clone();
                std::thread::spawn(move || check_for_update(&app, true));
            }
            "quit" => quit(app.clone(), true),
            _ => {}
        });
    // the menu bar wants a template picture (black and alpha, recoloured by macOS for a light or a dark bar); Windows keeps the app's own icon
    #[cfg(target_os = "macos")]
    {
        tray = tray.icon(tauri::include_image!("icons/tray-macos.png")).icon_as_template(true);
    }
    #[cfg(not(target_os = "macos"))]
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
