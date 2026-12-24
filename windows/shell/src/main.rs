//! SkyCtl for Windows (experimental): a window on the server's own web page, a tray icon, one instance, and updates installed only on the
//! person's click while the server is idle. It holds no app logic, and the page gets no Tauri API (there is no capability file).
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod server;

use std::sync::{Arc, Mutex};
use std::time::Duration;

use server::{Server, PORT};
use skyctl_shell_logic::{busy, Stop};
use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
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

fn main() {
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
        .on_window_event(|window, event| {
            // closing the window does not stop SkyCtl: phones and a recording go on; the tray quits
            if let WindowEvent::CloseRequested { api, .. } = event {
                api.prevent_close();
                let _ = window.hide();
            }
        })
        .build(tauri::generate_context!())
        .expect("SkyCtl could not start");
    app.run(|_, _| {});
}

fn setup(app: &mut tauri::App) -> Result<(), Box<dyn std::error::Error>> {
    let exe_dir = std::env::current_exe()?.parent().ok_or("no program folder")?.to_path_buf();
    let server = Server {
        exe: exe_dir.join(if cfg!(windows) { "skyctl-server.exe" } else { "skyctl-server" }),
        web: app.path().resource_dir()?.join("web"),
        state: app.path().app_local_data_dir()?,
        recordings: app.path().picture_dir()?.join("SkyCtl"),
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
    tray(&handle, updates)?;
    open_in(handle.clone(), !hidden);
    watch(handle.clone());
    if updates {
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
    WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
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
                // the splash may still be loading
                std::thread::sleep(Duration::from_secs(1));
                say(&app, &why);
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
                    say(&app, "The SkyCtl server stopped. Choose \"Open SkyCtl\" in the tray menu to start it again.");
                }
            }
        }
    });
}

fn info(app: &AppHandle, kind: MessageDialogKind, text: String) {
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
                let _ = w.set_title(&format!("SkyCtl (update {} available, see the tray icon)", u.version));
            }
            if asked {
                install(app, u);
            }
        }
        Ok(None) if asked => info(app, MessageDialogKind::Info, "This is the newest version.".into()),
        Err(e) if asked => info(app, MessageDialogKind::Warning, format!("Could not look for an update: {e}")),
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
    // on Windows this starts the installer and ends the app
    if let Err(e) = update.install(bytes) {
        info(app, MessageDialogKind::Error, format!("The update could not be installed: {e}"));
        let _ = s.server.ensure();
    }
}

fn tray(app: &AppHandle, updates: bool) -> tauri::Result<()> {
    let item = |id: &str, text: &str| MenuItem::with_id(app, id, text, true, None::<&str>);
    let autostart = CheckMenuItem::with_id(app, "autostart", "Start with Windows", true, app.autolaunch().is_enabled().unwrap_or(false), None::<&str>)?;
    let menu = Menu::new(app)?;
    menu.append(&item("open", "Open SkyCtl")?)?;
    menu.append(&item("browser", "Open in the browser")?)?;
    menu.append(&item("logs", "Open the logs folder")?)?;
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
        .tooltip("SkyCtl (experimental on Windows)")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open(tray.app_handle().clone());
            }
        })
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open" => open(app.clone()),
            "browser" => outside(&page()),
            "logs" => {
                let _ = tauri_plugin_opener::open_path(shell(app).server.state.clone(), None::<&str>);
            }
            "autostart" => {
                let a = app.autolaunch();
                let on = a.is_enabled().unwrap_or(false);
                if let Err(e) = if on { a.disable() } else { a.enable() } {
                    info(app, MessageDialogKind::Warning, format!("Could not change \"Start with Windows\": {e}"));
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
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}
