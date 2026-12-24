//! celestron-probe: asks a Celestron hand control on a serial port what it can do, and writes celestron-report.txt.
//! A diagnostic tool for one job; it is not part of SkyCtl and uses no network.

mod probe;

use probe::{Console, Link, Probe, Report};
use serialport::{ClearBuffer, SerialPort, SerialPortType};
use std::io::{self, BufRead, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

static ABORT: AtomicBool = AtomicBool::new(false);
static FINISHED: AtomicBool = AtomicBool::new(false);

/// Ctrl+C, Ctrl+Break and the window's X: ask the program to stop, and on closing give it time to send the stop command.
#[cfg(windows)]
mod ctrl {
    use super::{Ordering, ABORT, FINISHED};

    #[link(name = "kernel32")]
    extern "system" {
        fn SetConsoleCtrlHandler(
            handler: Option<unsafe extern "system" fn(u32) -> i32>,
            add: i32,
        ) -> i32;
    }

    unsafe extern "system" fn handler(kind: u32) -> i32 {
        ABORT.store(true, Ordering::SeqCst);
        // 2 = close, 5 = log off, 6 = shutdown: Windows ends the process when this returns
        if kind >= 2 {
            let mut waited = 0;
            while !FINISHED.load(Ordering::SeqCst) && waited < 4500 {
                std::thread::sleep(std::time::Duration::from_millis(50));
                waited += 50;
            }
        }
        1
    }

    pub fn install() {
        // SAFETY: a handler with the signature Windows expects, which only touches atomics and sleeps
        unsafe {
            SetConsoleCtrlHandler(Some(handler), 1);
        }
    }
}

#[cfg(not(windows))]
mod ctrl {
    pub fn install() {}
}

struct Serial {
    port: Box<dyn SerialPort>,
    start: Instant,
}

impl Link for Serial {
    fn send(&mut self, bytes: &[u8]) -> io::Result<()> {
        self.port.write_all(bytes)
    }

    fn recv(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.port.read(buf) {
            Ok(n) => {
                if n == 0 {
                    std::thread::sleep(Duration::from_millis(10));
                }
                Ok(n)
            }
            Err(e)
                if matches!(
                    e.kind(),
                    io::ErrorKind::TimedOut
                        | io::ErrorKind::Interrupted
                        | io::ErrorKind::WouldBlock
                ) =>
            {
                Ok(0)
            }
            Err(e) => Err(e),
        }
    }

    fn discard_input(&mut self) {
        let _ = self.port.clear(ClearBuffer::Input);
    }

    fn now_ms(&mut self) -> u64 {
        self.start.elapsed().as_millis() as u64
    }

    fn sleep_ms(&mut self, ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

struct Screen;

impl Console for Screen {
    fn say(&mut self, text: &str) {
        // never panic on a closed window: the stop command still has to go out
        let _ = writeln!(io::stdout(), "{text}");
    }

    fn ask(&mut self) -> Option<String> {
        let _ = io::stdout().flush();
        let mut s = String::new();
        match io::stdin().lock().read_line(&mut s) {
            Ok(n) if n > 0 => Some(s),
            _ => None,
        }
    }
}

/// Next to the program; if that folder cannot be written (run from inside a zip, a protected folder), the current or the temporary folder.
fn create_report() -> (Option<std::fs::File>, Option<PathBuf>) {
    let dirs = [
        std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(PathBuf::from)),
        std::env::current_dir().ok(),
        Some(std::env::temp_dir()),
    ];
    for dir in dirs.into_iter().flatten() {
        let path = dir.join("celestron-report.txt");
        if let Ok(f) = std::fs::File::create(&path) {
            return (Some(f), Some(path));
        }
    }
    (None, None)
}

const PROLIFIC_HELP: &str = "The cable's Prolific driver does not accept its chip. See \"The Prolific driver problem\" in README.txt.";

/// Lists the ports (never a serial number) and returns their names, USB ones first.
fn list_ports(con: &mut Screen, rep: &mut Report) -> Vec<String> {
    let mut ports = match serialport::available_ports() {
        Ok(p) => p,
        Err(e) => {
            rep.line(format!("Listing the serial ports failed: {:?}", e.kind()));
            Vec::new()
        }
    };
    ports.sort_by_key(|p| {
        (
            !matches!(p.port_type, SerialPortType::UsbPort(_)),
            p.port_name.len(),
            p.port_name.clone(),
        )
    });
    let mut names = Vec::new();
    rep.line(format!("Serial ports found: {}", ports.len()));
    for p in ports {
        let (what, skip) = match &p.port_type {
            SerialPortType::UsbPort(u) => (
                format!(
                    "USB {:04X}:{:04X} {}",
                    u.vid,
                    u.pid,
                    u.product.as_deref().unwrap_or("")
                ),
                false,
            ),
            SerialPortType::BluetoothPort => ("Bluetooth (not tried)".into(), true),
            SerialPortType::PciPort => ("built-in".into(), false),
            SerialPortType::Unknown => ("unknown kind".into(), false),
        };
        let line = format!("  {}: {what}", p.port_name);
        con.say(&line);
        rep.line(line);
        let up = what.to_uppercase();
        if up.contains("DO NOT SUPPORT")
            || up.contains("NOT PROLIFIC")
            || up.contains("CONTACT YOUR SUPPLIER")
        {
            con.say(PROLIFIC_HELP);
            rep.line(PROLIFIC_HELP);
        }
        if !skip {
            names.push(p.port_name);
        }
    }
    names
}

fn run(con: &mut Screen, rep: &mut Report) {
    let names = list_ports(con, rep);
    for name in &names {
        if ABORT.load(Ordering::SeqCst) {
            return;
        }
        con.say(&format!("Trying {name}..."));
        rep.line(format!("Trying {name}"));
        let port = match serialport::new(name, 9600)
            .timeout(Duration::from_millis(50))
            .open()
        {
            Ok(p) => p,
            Err(e) => {
                let line = format!(
                    "  {name} could not be opened ({:?}). Is another program using it?",
                    e.kind()
                );
                con.say(&line);
                rep.line(line);
                continue;
            }
        };
        let mut probe = Probe::new(
            Serial {
                port,
                start: Instant::now(),
            },
            con,
            rep,
            &ABORT,
        );
        if probe.answers_echo() {
            probe
                .con
                .say(&format!("Found a Celestron hand control on {name}."));
            probe.rep.line(format!("Hand control found on {name}"));
            probe.run();
            return;
        }
    }
    for line in [
        "",
        "No Celestron hand control answered.",
        "Check: the mount is switched on; the cable goes into the HAND CONTROL (not the mount);",
        "no other program (CPWI, Stellarium, SkyPortal, ASCOM) is open; and Device Manager shows a COM port without a warning.",
        "README.txt explains the Prolific driver problem.",
    ] {
        con.say(line);
        rep.line(line);
    }
}

fn main() {
    ctrl::install();
    let mut con = Screen;
    let (file, path) = create_report();
    let mut rep = Report::new(file);
    rep.line(format!(
        "celestron-probe {} (diagnostic; contains no site, time, serial numbers or names)",
        env!("CARGO_PKG_VERSION")
    ));
    con.say(
        "Celestron mount probe. It first only READS from the mount; it asks before anything moves.",
    );
    con.say("Switch the mount on, plug the cable into the hand control, and close other telescope programs.");
    con.say("Press Enter to start.");
    if con.ask().is_some() && !ABORT.load(Ordering::SeqCst) {
        // a fault in here still reaches the stop command (Probe's Drop) and the last lines below
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(&mut con, &mut rep)))
            .is_err()
        {
            con.say("The program hit a fault. If the telescope is moving, SWITCH THE MOUNT OFF.");
            rep.line("The program hit a fault (panic).");
        }
    }
    FINISHED.store(true, Ordering::SeqCst);
    con.say("");
    match path {
        Some(p) => con.say(&format!("Done. Please send this file: {}", p.display())),
        None => con.say(
            "Done, but the report file could not be written. Please copy the text of this window.",
        ),
    }
    con.say("Press Enter to close this window.");
    // after Ctrl+C one read may come back at once with nothing
    if con.ask().is_none() {
        std::thread::sleep(Duration::from_millis(300));
        let _ = con.ask();
    }
}
