//! The server process: find it, start it, ask it, stop it. The server is NOT tied to the shell's life: if the window app crashes or is
//! killed, a recording goes on, and the next start of the shell attaches to the running server.

use std::fs::File;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde_json::Value;

use crate::shlog::{log, stamp};

/// The server's default port for the person's own computer (it also tries 80, for phones).
pub const PORT: u16 = 8080;
/// The longest stop: the server's own watchdog ends it after 150 s while it writes a recording out.
const STOP_WAIT: Duration = Duration::from_secs(170);

pub struct Server {
    pub exe: PathBuf,
    pub web: PathBuf,
    /// Settings, the server's log and the pid file.
    pub state: PathBuf,
    /// The default folder of recordings (a folder chosen in the app's Settings wins).
    pub recordings: PathBuf,
    pub version: String,
    /// The server process whose end is being waited for.
    pub watched: Arc<Mutex<Option<u32>>>,
    /// Set while this app asks the server to stop: that end is not a crash.
    pub stopping: Arc<AtomicBool>,
}

impl Server {
    pub fn log_file(&self) -> PathBuf {
        self.state.join("server.log")
    }

    fn pid_file(&self) -> PathBuf {
        self.state.join("server.pid")
    }

    fn get(path: &str, token: Option<&str>) -> Option<Value> {
        // 127.0.0.1 and not `localhost`: the server listens on IPv4, and no proxy setting is read
        let mut r = ureq::get(&format!("http://127.0.0.1:{PORT}{path}")).timeout(Duration::from_secs(5));
        if let Some(t) = token {
            r = r.set("Authorization", &format!("Bearer {t}"));
        }
        serde_json::from_reader(r.call().ok()?.into_reader()).ok()
    }

    /// Whether a SkyCtl server answers on the port.
    pub fn answering() -> bool {
        Self::get("/api/hello", None).is_some_and(|v| skyctl_shell_logic::is_skyctl(&v))
    }

    /// The version the answering server says it is (`/api/hello`).
    pub fn hello_version() -> Option<String> {
        Self::get("/api/hello", None).filter(skyctl_shell_logic::is_skyctl).and_then(|v| v["version"].as_str().map(str::to_string))
    }

    /// `GET /api/status`, with the box's own read-only token (written by the server next to its settings) when a password is set.
    pub fn status(&self) -> Value {
        let token = std::fs::read_to_string(self.state.join("local-read-token")).ok();
        Self::get("/api/status", token.as_deref().map(str::trim)).unwrap_or(Value::Null)
    }

    /// The pid of the server this app (or an earlier run of it) started, if that process still runs.
    pub fn our_pid(&self) -> Option<u32> {
        let pid: u32 = std::fs::read_to_string(self.pid_file()).ok()?.trim().parse().ok()?;
        os::image_of(pid).filter(|p| os::same_file(p, &self.exe)).map(|_| pid)
    }

    /// Records what a server that ended by itself last said.
    fn record(&self, exit: Option<u32>) {
        match skyctl_windiag::record_crash(&self.state, &stamp(), exit, &self.version) {
            Ok(p) => log(&format!("crash recorded in {}", p.display())),
            Err(e) => log(&format!("the crash could not be recorded: {e}")),
        }
    }

    /// Waits, in a thread, for the server `pid` to end (with `child`, when this app started it) and keeps a record when nobody asked it to.
    fn watch_exit(&self, pid: u32, child: Option<Child>) {
        {
            let mut watched = self.watched.lock().unwrap();
            if *watched == Some(pid) {
                return;
            }
            *watched = Some(pid);
        }
        let s = Server {
            exe: self.exe.clone(),
            web: self.web.clone(),
            state: self.state.clone(),
            recordings: self.recordings.clone(),
            version: self.version.clone(),
            watched: self.watched.clone(),
            stopping: self.stopping.clone(),
        };
        std::thread::spawn(move || {
            let exit = match child {
                Some(mut c) => c.wait().ok().and_then(|s| s.code()).map(|c| c as u32),
                None => os::wait_exit(pid),
            };
            let asked = s.stopping.load(Ordering::SeqCst);
            log(&format!("the server (pid {pid}) ended, exit code {}{}", skyctl_windiag::exit_text(exit), if asked { ", as asked" } else { "" }));
            if !asked && (exit != Some(0) || !skyctl_windiag::stopped_cleanly(&s.state)) {
                s.record(exit);
                // recorded once: the next start must not record it again
                if std::fs::read_to_string(s.pid_file()).is_ok_and(|t| t.trim() == pid.to_string()) {
                    let _ = std::fs::remove_file(s.pid_file());
                }
            }
        });
    }

    /// Attaches to a running server or starts one, and waits until it answers.
    pub fn ensure(&self) -> Result<(), String> {
        self.stopping.store(false, Ordering::SeqCst);
        if Self::answering() {
            if let Some(pid) = self.our_pid() {
                self.watch_exit(pid, None);
            }
            return Ok(());
        }
        match self.our_pid() {
            Some(pid) => self.watch_exit(pid, None),
            None => self.start().inspect_err(|e| log(e))?,
        }
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(60) {
            std::thread::sleep(Duration::from_millis(300));
            if Self::answering() {
                return Ok(());
            }
            if self.our_pid().is_none() {
                break;
            }
        }
        Err(format!("The server did not start. Is another program using port {PORT}? Its log is {}", self.log_file().display()))
    }

    fn start(&self) -> Result<(), String> {
        let fail = |what: &str, e: std::io::Error| format!("{what}: {e}");
        std::fs::create_dir_all(&self.state).map_err(|e| fail("cannot make the settings folder", e))?;
        std::fs::create_dir_all(&self.recordings).map_err(|e| fail("cannot make the recordings folder", e))?;
        // a pid file left behind and a log with no clean stop: the last server died while nobody was watching
        if self.pid_file().exists() && !skyctl_windiag::stopped_cleanly(&self.state) {
            self.record(None);
        }
        let _ = std::fs::remove_file(self.pid_file());
        for (from, to) in [("server.log.2", "server.log.3"), ("server.log.1", "server.log.2"), ("server.log", "server.log.1")] {
            let _ = std::fs::rename(self.state.join(from), self.state.join(to));
        }
        let out = File::create(self.log_file()).map_err(|e| fail("cannot write the server's log", e))?;
        let mut c = Command::new(&self.exe);
        c.arg("--web-dir").arg(&self.web)
            .arg("--config-file").arg(self.state.join("skyctl.json"))
            .arg("--data-dir").arg(&self.recordings)
            .current_dir(&self.state)
            .env("RUST_BACKTRACE", "1")
            .stdin(Stdio::null())
            .stderr(out.try_clone().map_err(|e| fail("log", e))?)
            .stdout(out);
        os::prepare(&mut c);
        let child = c.spawn().map_err(|e| fail("cannot start the server", e))?;
        let pid = child.id();
        std::fs::write(self.pid_file(), pid.to_string()).map_err(|e| fail("cannot write the pid file", e))?;
        log(&format!("started the server, pid {pid}"));
        self.watch_exit(pid, Some(child));
        Ok(())
    }

    /// Asks the server to stop as Ctrl+C does (it flushes and puts the devices back) and waits for it. The caller has checked that it is idle.
    pub fn stop(&self) -> Result<(), String> {
        let Some(pid) = self.our_pid() else { return Ok(()) };
        log(&format!("asking the server (pid {pid}) to stop"));
        self.stopping.store(true, Ordering::SeqCst);
        if let Err(e) = os::interrupt_and_wait(pid, STOP_WAIT) {
            self.stopping.store(false, Ordering::SeqCst);
            log(&e);
            return Err(e);
        }
        let _ = std::fs::remove_file(self.pid_file());
        Ok(())
    }
}

#[cfg(windows)]
mod os {
    use std::os::windows::process::CommandExt;
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::Duration;

    use windows_sys::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows_sys::Win32::System::Console::{AttachConsole, FreeConsole, GenerateConsoleCtrlEvent, SetConsoleCtrlHandler, CTRL_C_EVENT};
    use windows_sys::Win32::System::Threading::{
        GetExitCodeProcess, OpenProcess, QueryFullProcessImageNameW, WaitForSingleObject, CREATE_NO_WINDOW, INFINITE, PROCESS_QUERY_LIMITED_INFORMATION,
        PROCESS_SYNCHRONIZE,
    };

    pub fn prepare(c: &mut Command) {
        // its own hidden console: that is what Ctrl+C is sent to. NOT a new process group, which would switch Ctrl+C off in the child.
        unsafe { SetConsoleCtrlHandler(None, 0) };
        c.creation_flags(CREATE_NO_WINDOW);
    }

    /// The program file of a running process.
    pub fn image_of(pid: u32) -> Option<PathBuf> {
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut buf = [0u16; 32768];
            let mut len = buf.len() as u32;
            let running = WaitForSingleObject(h, 0) != WAIT_OBJECT_0;
            let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut len) != 0;
            CloseHandle(h);
            (running && ok).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
        }
    }

    pub fn same_file(a: &Path, b: &Path) -> bool {
        let norm = |p: &Path| p.canonicalize().map(|p| p.to_string_lossy().to_lowercase()).ok();
        norm(a).is_some() && norm(a) == norm(b)
    }

    /// Blocks until the process ends; its exit code.
    pub fn wait_exit(pid: u32) -> Option<u32> {
        // SAFETY: the handle is checked and closed here.
        unsafe {
            let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return None;
            }
            let mut code = 0;
            let ok = WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0 && GetExitCodeProcess(h, &mut code) != 0;
            CloseHandle(h);
            ok.then_some(code)
        }
    }

    pub fn interrupt_and_wait(pid: u32, wait: Duration) -> Result<(), String> {
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if h.is_null() {
                return Ok(());
            }
            FreeConsole();
            let attached = AttachConsole(pid) != 0;
            let sent = attached && {
                SetConsoleCtrlHandler(None, 1); // not ourselves
                GenerateConsoleCtrlEvent(CTRL_C_EVENT, 0) != 0
            };
            if attached {
                FreeConsole();
            }
            let ended = sent && WaitForSingleObject(h, wait.as_millis() as u32) == WAIT_OBJECT_0;
            SetConsoleCtrlHandler(None, 0);
            CloseHandle(h);
            match (sent, ended) {
                (false, _) => Err("the server could not be asked to stop".into()),
                (true, false) => Err("the server did not stop in time".into()),
                (true, true) => Ok(()),
            }
        }
    }
}

/// macOS (and, so that the shell type-checks and can be run by a developer, Linux).
#[cfg(not(windows))]
mod os {
    use std::path::{Path, PathBuf};
    use std::process::Command;
    use std::time::{Duration, Instant};

    pub fn prepare(c: &mut Command) {
        // a process group of its own: a signal to the app (a terminal's Ctrl+C) is not the server's
        std::os::unix::process::CommandExt::process_group(c, 0);
    }

    pub fn wait_exit(pid: u32) -> Option<u32> {
        while image_of(pid).is_some() {
            std::thread::sleep(Duration::from_secs(1));
        }
        None
    }

    pub fn image_of(pid: u32) -> Option<PathBuf> {
        let out = Command::new("ps").args(["-p", &pid.to_string(), "-o", "comm="]).output().ok()?;
        let name = String::from_utf8_lossy(&out.stdout).trim().to_string();
        (out.status.success() && !name.is_empty()).then(|| PathBuf::from(name))
    }

    pub fn same_file(a: &Path, b: &Path) -> bool {
        // macOS's `ps -o comm=` gives the whole path; Linux's only the name
        if cfg!(target_os = "macos") {
            a.canonicalize().is_ok_and(|a| b.canonicalize().is_ok_and(|b| a == b))
        } else {
            a.file_name() == b.file_name()
        }
    }

    pub fn interrupt_and_wait(pid: u32, wait: Duration) -> Result<(), String> {
        let _ = Command::new("kill").args(["-INT", &pid.to_string()]).status();
        let t = Instant::now();
        while image_of(pid).is_some() {
            if t.elapsed() > wait {
                return Err("the server did not stop in time".into());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        Ok(())
    }
}
