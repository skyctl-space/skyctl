//! Serial ports that cannot freeze the engine (ADR 0052).
//!
//! `serialport` clears `O_NONBLOCK` after it opens a port, so a `write` that follows a successful `poll` is still a blocking call in the kernel. When
//! a USB serial adapter vanishes in the middle of a command, that call can sleep for good, and with it the engine thread, which owns every device
//! (issue #427). `open` keeps the descriptor non-blocking: a read or a write waits at most the port's timeout (`poll`) and then fails with `TimedOut`
//! or `WouldBlock`, which the drivers turn into their normal "device stopped answering" error.

use std::time::Duration;

/// Opens the port described by `builder` with a non-blocking descriptor. The builder's timeout is the longest a read or a write waits.
/// (Windows: `serialport` sets the same timeout on the port's reads and writes; that it holds when an adapter is pulled is not yet proven
/// on real hardware.)
pub fn open(builder: serialport::SerialPortBuilder) -> serialport::Result<Box<dyn serialport::SerialPort>> {
    #[cfg(unix)]
    {
        let port = builder.open_native()?;
        set_nonblocking(&port).map_err(|e| serialport::Error::new(serialport::ErrorKind::Io(e.kind()), e.to_string()))?;
        Ok(Box::new(port))
    }
    #[cfg(not(unix))]
    {
        builder.open()
    }
}

/// Opens `path` at `baud` with `timeout` and no other settings (the probes and the simple drivers).
pub fn open_simple(path: &str, baud: u32, timeout: Duration) -> serialport::Result<Box<dyn serialport::SerialPort>> {
    open(serialport::new(path, baud).timeout(timeout))
}

/// Makes the descriptor of an open port non-blocking.
#[cfg(unix)]
pub fn set_nonblocking(port: &serialport::TTYPort) -> std::io::Result<()> {
    use std::os::fd::AsRawFd;
    let fd = port.as_raw_fd();
    // SAFETY: fcntl on a descriptor the port owns for the whole call.
    unsafe {
        let flags = libc::fcntl(fd, libc::F_GETFL);
        if flags < 0 || libc::fcntl(fd, libc::F_SETFL, flags | libc::O_NONBLOCK) < 0 {
            return Err(std::io::Error::last_os_error());
        }
    }
    Ok(())
}

/// One serial port as far as the choice of a port needs it (what Windows says about it).
#[cfg(any(windows, target_os = "macos", test))]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PortFacts {
    /// `COM3`.
    pub name: String,
    /// USB vendor and product id, and the serial number, when it is a USB adapter.
    pub usb: Option<(u16, u16, Option<String>)>,
    /// What the device calls itself and its maker.
    pub words: String,
}

/// The port to open for `wanted`, given the ports there are now and what `wanted` was when it was last there: itself while it exists,
/// else the one port with the same USB ids and serial number (an adapter without a serial number: the one port with the same ids).
/// Never a guess between two.
#[cfg(any(windows, target_os = "macos", test))]
pub fn same_device(wanted: &str, before: Option<&(u16, u16, Option<String>)>, now: &[PortFacts]) -> String {
    if now.iter().any(|p| p.name.eq_ignore_ascii_case(wanted)) {
        return wanted.to_string();
    }
    let Some(before) = before else { return wanted.to_string() };
    let mut matches = now.iter().filter(|p| p.usb.as_ref() == Some(before));
    match (matches.next(), matches.next()) {
        (Some(one), None) => one.name.clone(),
        _ => wanted.to_string(),
    }
}

/// The `(path, label)` of the ports that could be one device of a maker: a needle (lower case) in what it calls itself, or its USB ids.
#[cfg(any(windows, target_os = "macos", test))]
pub fn pick_ports(ports: &[PortFacts], needles: &[&str], ids: &[(u16, Option<u16>)]) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = ports.iter().filter(|p| {
        let words = p.words.to_lowercase();
        needles.iter().any(|n| words.contains(n)) || p.usb.as_ref().is_some_and(|(v, pr, _)| ids.iter().any(|(iv, ip)| iv == v && ip.map_or(true, |ip| ip == *pr)))
    }).map(|p| (p.name.clone(), if p.words.is_empty() { p.name.clone() } else { format!("{} ({})", p.name, p.words) })).collect();
    out.sort();
    out
}

#[cfg(any(windows, target_os = "macos"))]
fn ports_now() -> Vec<PortFacts> {
    serialport::available_ports().unwrap_or_default().into_iter().filter(|p| usable(&p.port_name)).map(|p| match p.port_type {
        serialport::SerialPortType::UsbPort(u) => PortFacts {
            name: p.port_name,
            words: [u.manufacturer, u.product].into_iter().flatten().collect::<Vec<_>>().join(" "),
            usb: Some((u.vid, u.pid, u.serial_number)),
        },
        _ => PortFacts { name: p.port_name, ..Default::default() },
    }).collect()
}

/// Whether a listed port is one to offer. A Mac lists every adapter twice, and only the `cu.` one may be opened: opening `tty.` waits for a
/// carrier signal that no mount or focuser sends. Its Bluetooth and debug ports are not devices either.
#[cfg(any(target_os = "macos", test))]
fn mac_port(name: &str) -> bool {
    name.strip_prefix("/dev/cu.").is_some_and(|n| !n.starts_with("Bluetooth") && !n.starts_with("debug") && n != "wlan-debug")
}

#[cfg(any(windows, target_os = "macos"))]
fn usable(name: &str) -> bool {
    #[cfg(target_os = "macos")]
    return mac_port(name);
    #[cfg(not(target_os = "macos"))]
    {
        let _ = name;
        true
    }
}

/// The path to open for a saved port. Unix paths under `/dev/serial/by-id` already follow their device: unchanged.
#[cfg(not(any(windows, target_os = "macos")))]
pub fn resolve(path: &str) -> std::borrow::Cow<'_, str> { std::borrow::Cow::Borrowed(path) }

/// Windows numbers a port (`COMn`) by the adapter and often by the socket it is in, and a Mac may name one by its socket
/// (`/dev/cu.usbmodem1101`): what each port was is remembered while the program runs, so that an adapter plugged in again is found under its
/// new name.
#[cfg(any(windows, target_os = "macos"))]
pub fn resolve(path: &str) -> std::borrow::Cow<'_, str> {
    type Seen = std::collections::HashMap<String, (u16, u16, Option<String>)>;
    static SEEN: std::sync::Mutex<Option<Seen>> = std::sync::Mutex::new(None);
    let now = ports_now();
    let mut guard = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    let seen = guard.get_or_insert_with(Default::default);
    let key = path.to_ascii_uppercase();
    let found = same_device(path, seen.get(&key), &now);
    if let Some(usb) = now.iter().find(|p| p.name.eq_ignore_ascii_case(&found)).and_then(|p| p.usb.clone()) {
        seen.insert(key, usb.clone());
        seen.insert(found.to_ascii_uppercase(), usb);
    }
    std::borrow::Cow::Owned(found)
}

/// Windows and macOS: the serial ports there are (`COMn`, `/dev/cu.*`), as (path, what the USB device calls itself). Linux lists
/// `/dev/serial/by-id` instead.
#[cfg(any(windows, target_os = "macos"))]
pub fn system_ports() -> Vec<(String, String)> {
    serialport::available_ports()
        .unwrap_or_default()
        .into_iter()
        .filter(|p| usable(&p.port_name))
        .map(|p| {
            let label = match &p.port_type {
                serialport::SerialPortType::UsbPort(u) => match &u.product {
                    Some(product) => format!("{} ({product})", p.port_name),
                    None => p.port_name.clone(),
                },
                _ => p.port_name.clone(),
            };
            (p.port_name, label)
        })
        .collect()
}

/// A serial line the simple text and JSON drivers talk over: `discard` throws away what arrived without being asked for (a late answer must not be read as the answer to
/// the next question), `set_timeout` changes how long a read or a write waits (every device call has a deadline, ADR 0052). Mocks implement the defaults.
pub trait Line: std::io::Read + std::io::Write + Send {
    fn discard(&mut self) {}
    fn set_timeout(&mut self, _t: Duration) {}
}

impl Line for Box<dyn serialport::SerialPort> {
    fn discard(&mut self) {
        let _ = self.clear(serialport::ClearBuffer::Input);
    }
    fn set_timeout(&mut self, t: Duration) {
        let _ = serialport::SerialPort::set_timeout(self.as_mut(), t);
    }
}

/// USB `vendor:product` ids from a list such as `1618:0f01, 1a86:7523` (hex, a comma or a space between). A product of `*` means any product of the vendor. Anything that is
/// not an id is ignored.
pub fn parse_usb_ids(text: &str) -> Vec<(u16, Option<u16>)> {
    text.split(|c: char| c == ',' || c.is_whitespace())
        .filter_map(|t| {
            let (v, p) = t.trim().split_once(':')?;
            let v = u16::from_str_radix(v.trim(), 16).ok()?;
            let p = if p.trim() == "*" { None } else { Some(u16::from_str_radix(p.trim(), 16).ok()?) };
            Some((v, p))
        })
        .collect()
}

/// The USB vendor and product id of the device behind a tty (`ttyUSB0`, `ttyACM0`), read from `sys_tty` (`/sys/class/tty`): the folder `device` of the tty leads to the
/// USB interface (or one level below it), and the USB device with `idVendor` and `idProduct` is within three levels above.
pub fn usb_ids_of_tty(sys_tty: &std::path::Path, tty: &str) -> Option<(u16, u16)> {
    let hex = |p: &std::path::Path, f: &str| std::fs::read_to_string(p.join(f)).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok());
    let mut dir = std::fs::canonicalize(sys_tty.join(tty).join("device")).ok()?;
    for _ in 0..4 {
        if let (Some(v), Some(p)) = (hex(&dir, "idVendor"), hex(&dir, "idProduct")) {
            return Some((v, p));
        }
        dir = dir.parent()?.to_path_buf();
    }
    None
}

/// The `(path, label)` of the serial ports under `by_id` (`/dev/serial/by-id`) that could be one device of a maker: a link whose name contains one of `needles` (lower case,
/// compared without case: `qhy`), or whose USB ids (read under `sys_tty`) are in `ids`. A port is listed once. Nothing is opened: the driver confirms the device in `open`.
pub fn usb_serial_ports(by_id: &std::path::Path, sys_tty: &std::path::Path, needles: &[&str], ids: &[(u16, Option<u16>)]) -> Vec<(String, String)> {
    #[cfg(any(windows, target_os = "macos"))]
    if by_id == std::path::Path::new("/dev/serial/by-id") {
        return pick_ports(&ports_now(), needles, ids);
    }
    let mut out: Vec<(String, String)> = vec![];
    for e in std::fs::read_dir(by_id).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let lower = name.to_lowercase();
        let by_name = needles.iter().any(|n| lower.contains(n));
        let by_ids = || {
            let tty = std::fs::canonicalize(e.path()).ok()?.file_name()?.to_string_lossy().to_string();
            let (v, p) = usb_ids_of_tty(sys_tty, &tty)?;
            ids.iter().any(|(iv, ip)| *iv == v && ip.map_or(true, |ip| ip == p)).then_some(())
        };
        if by_name || by_ids().is_some() {
            out.push((by_id.join(&name).to_string_lossy().to_string(), name));
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod port_tests {
    use super::*;

    fn port(name: &str, usb: Option<(u16, u16, Option<&str>)>, words: &str) -> PortFacts {
        PortFacts { name: name.into(), usb: usb.map(|(v, p, s)| (v, p, s.map(str::to_string))), words: words.into() }
    }

    /// The Windows choice of a `COM` port: a replugged adapter is followed to its new number only when it cannot be another device.
    #[test]
    fn a_replugged_adapter_is_followed_only_when_there_is_no_doubt() {
        let ftdi = (0x0403, 0x6001, Some("A12".to_string()));
        let now = [port("COM7", Some((0x0403, 0x6001, Some("A12"))), ""), port("COM4", Some((0x1a86, 0x7523, None)), "")];
        assert_eq!(same_device("COM3", Some(&ftdi), &now), "COM7");
        assert_eq!(same_device("com7", Some(&ftdi), &now), "com7", "it is there: itself");
        assert_eq!(same_device("COM3", None, &now), "COM3", "never seen: no guess");
        assert_eq!(same_device("COM3", Some(&(0x0403, 0x6001, Some("B9".into()))), &now), "COM3", "another adapter's serial number");
        let two = [port("COM8", Some((0x1a86, 0x7523, None)), ""), port("COM9", Some((0x1a86, 0x7523, None)), "")];
        assert_eq!(same_device("COM3", Some(&(0x1a86, 0x7523, None)), &two), "COM3", "two alike: no guess");
    }

    #[test]
    fn ports_are_picked_by_what_they_call_themselves_or_by_their_ids() {
        let ports = [port("COM3", Some((0x1618, 0x0f01, None)), "QHYCCD Filter"), port("COM4", Some((0x1a86, 0x7523, None)), "wch.cn USB-SERIAL CH340"), port("COM1", None, "")];
        assert_eq!(pick_ports(&ports, &["qhy"], &[]), vec![("COM3".to_string(), "COM3 (QHYCCD Filter)".to_string())]);
        assert_eq!(pick_ports(&ports, &[], &[(0x1a86, None)]).len(), 1);
        assert!(pick_ports(&ports, &[], &[]).is_empty());
    }
}

/// Do two names point at the same serial port? Equal names do; so do a `/dev/serial/by-id` and a `/dev/serial/by-path` link to one device node.
pub fn same_port(a: &str, b: &str) -> bool {
    a == b || matches!((std::fs::canonicalize(a), std::fs::canonicalize(b)), (Ok(x), Ok(y)) if x == y)
}

/// Opens the device that was saved at the port `saved`; when that does not work (the cables were moved: the saved port is another device's socket, or
/// nothing is on it), looks at the other `candidates` (the ports its driver lists), skipping `skip` (ports another device of ours holds open), and
/// takes the first that `open` accepts. `open` must be the driver's own handshake, which reads and moves nothing: a device is known by what it answers,
/// not by the port it sat on (two CH340 adapters without serial numbers have no other name; issue #1300). Gives the port that worked, or the error of the
/// saved port when none did.
pub fn find_by_probe<T>(saved: &str, candidates: &[String], skip: &[String], mut open: impl FnMut(&str) -> Result<T, String>) -> Result<(String, T), String> {
    match open(saved) {
        Ok(t) => Ok((saved.to_string(), t)),
        Err(first) => probe_others(saved, candidates, skip, open).ok_or(first),
    }
}

/// The search half of [`find_by_probe`], for a caller that has tried the saved port already: the first of `candidates` (not `saved`, not in `skip`) that
/// `open` accepts.
pub fn probe_others<T>(saved: &str, candidates: &[String], skip: &[String], mut open: impl FnMut(&str) -> Result<T, String>) -> Option<(String, T)> {
    for c in candidates {
        if same_port(c, saved) || skip.iter().any(|s| same_port(s, c)) {
            continue;
        }
        if let Ok(t) = open(c) {
            return Some((c.clone(), t));
        }
    }
    None
}

#[cfg(test)]
mod probe_tests {
    use super::find_by_probe;

    fn ports() -> Vec<String> { ["/dev/p1", "/dev/p2", "/dev/p3"].iter().map(|s| s.to_string()).collect() }

    #[test]
    fn the_saved_port_is_tried_first_and_nothing_else_is_touched_when_it_answers() {
        let mut tried = vec![];
        let r = find_by_probe("/dev/p2", &ports(), &[], |p| { tried.push(p.to_string()); Ok::<_, String>(()) }).unwrap();
        assert_eq!(r.0, "/dev/p2");
        assert_eq!(tried, vec!["/dev/p2"]);
    }

    #[test]
    fn a_saved_port_that_answers_as_another_kind_sends_the_search_to_the_other_ports_but_not_to_ports_in_use() {
        // p1 (saved) is the other device now; p2 is held open by another of our devices; p3 is the one
        let mut tried = vec![];
        let r = find_by_probe("/dev/p1", &ports(), &["/dev/p2".to_string()], |p| { tried.push(p.to_string()); if p == "/dev/p3" { Ok(7) } else { Err(format!("{p}: not it")) } }).unwrap();
        assert_eq!((r.0.as_str(), r.1), ("/dev/p3", 7));
        assert_eq!(tried, vec!["/dev/p1", "/dev/p3"], "p2 is another device's, never opened");
    }

    #[test]
    fn when_no_port_answers_the_saved_ports_own_error_is_given() {
        let e = find_by_probe::<()>("/dev/p1", &ports(), &[], |p| Err(format!("{p}: no answer"))).unwrap_err();
        assert_eq!(e, "/dev/p1: no answer");
    }
}

#[cfg(all(test, unix))]
mod tests {
    #[test]
    fn a_mac_offers_the_call_out_device_of_each_adapter_only() {
        assert!(super::mac_port("/dev/cu.usbmodem1101"));
        assert!(super::mac_port("/dev/cu.usbserial-110"));
        assert!(!super::mac_port("/dev/tty.usbserial-110"), "opening it waits for a carrier");
        assert!(!super::mac_port("/dev/cu.Bluetooth-Incoming-Port"));
        assert!(!super::mac_port("/dev/cu.debug-console"));
        assert!(!super::mac_port("/dev/cu.wlan-debug"));
    }

    use super::*;
    use serialport::{SerialPort, TTYPort};
    use std::io::{ErrorKind, Read, Write};
    use std::time::Instant;

    #[test]
    fn a_write_to_a_port_nobody_reads_fails_within_its_timeout_instead_of_blocking() {
        // a pty pair: the master is never read, so the slave's output fills up and a blocking write would sleep for good
        let (master, mut slave) = TTYPort::pair().unwrap();
        slave.set_timeout(Duration::from_millis(200)).unwrap();
        set_nonblocking(&slave).unwrap();
        let started = Instant::now();
        let chunk = [0x55u8; 4096];
        let mut failed = None;
        for _ in 0..4096 {
            if let Err(e) = slave.write_all(&chunk) {
                failed = Some(e);
                break;
            }
        }
        let e = failed.expect("the pty buffer must fill up");
        assert!(matches!(e.kind(), ErrorKind::TimedOut | ErrorKind::WouldBlock), "{e:?}");
        assert!(started.elapsed() < Duration::from_secs(5), "took {:?}", started.elapsed());
        drop(master);
    }

    #[test]
    fn a_read_from_a_silent_port_times_out() {
        let (_master, mut slave) = TTYPort::pair().unwrap();
        slave.set_timeout(Duration::from_millis(100)).unwrap();
        set_nonblocking(&slave).unwrap();
        let started = Instant::now();
        let e = slave.read(&mut [0u8; 1]).unwrap_err();
        assert_eq!(e.kind(), ErrorKind::TimedOut);
        assert!(started.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn usb_ids_are_read_from_a_list() {
        assert_eq!(parse_usb_ids("1618:0f01, 1A86:7523 0403:*, nonsense, 12:zz"), vec![(0x1618, Some(0x0f01)), (0x1a86, Some(0x7523)), (0x0403, None)]);
        assert!(parse_usb_ids("").is_empty());
    }

    /// A made-up /dev/serial/by-id and /sys/class/tty: ports are found by a word in the name or by their USB ids, once each, and a port that is neither is not listed.
    #[test]
    fn serial_ports_are_found_by_name_or_by_usb_id() {
        let root = std::env::temp_dir().join(format!("rf-serial-ports-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let (by_id, sys, usb) = (root.join("by-id"), root.join("sys-tty"), root.join("usb"));
        for d in [&by_id, &sys, &usb] {
            std::fs::create_dir_all(d).unwrap();
        }
        // three ttys: ttyUSB0 (named QHY), ttyUSB1 (a CH340, USB ids 1a86:7523), ttyACM0 (something else)
        let mk = |tty: &str, vid: &str, pid: &str, name: &str| {
            let dev = usb.join(format!("dev-{tty}"));
            let iface = dev.join(format!("{tty}-if"));
            std::fs::create_dir_all(&iface).unwrap();
            std::fs::write(dev.join("idVendor"), format!("{vid}\n")).unwrap();
            std::fs::write(dev.join("idProduct"), format!("{pid}\n")).unwrap();
            let t = sys.join(tty);
            std::fs::create_dir_all(&t).unwrap();
            std::os::unix::fs::symlink(&iface, t.join("device")).unwrap();
            let node = root.join(tty);
            std::fs::write(&node, b"").unwrap();
            std::os::unix::fs::symlink(&node, by_id.join(name)).unwrap();
        };
        mk("ttyUSB0", "9999", "0001", "usb-QHYCCD_Filter_Wheel-if00");
        mk("ttyUSB1", "1a86", "7523", "usb-1a86_USB_Serial-if00-port0");
        mk("ttyACM0", "2341", "0043", "usb-Arduino_Uno-if00");
        let names = |v: Vec<(String, String)>| v.into_iter().map(|(_, n)| n).collect::<Vec<_>>();
        assert_eq!(names(usb_serial_ports(&by_id, &sys, &["qhy"], &[])), ["usb-QHYCCD_Filter_Wheel-if00"]);
        assert_eq!(names(usb_serial_ports(&by_id, &sys, &["qhy"], &[(0x1a86, Some(0x7523))])), ["usb-1a86_USB_Serial-if00-port0", "usb-QHYCCD_Filter_Wheel-if00"]);
        assert_eq!(names(usb_serial_ports(&by_id, &sys, &[], &[(0x2341, None)])), ["usb-Arduino_Uno-if00"], "any product of a vendor");
        assert_eq!(names(usb_serial_ports(&by_id, &sys, &["qhy"], &[(0x9999, Some(0x0001))])), ["usb-QHYCCD_Filter_Wheel-if00"], "found by name and by id: listed once");
        assert!(usb_serial_ports(&by_id, &sys, &[], &[]).is_empty());
        assert!(usb_serial_ports(&root.join("none"), &sys, &["qhy"], &[]).is_empty());
        assert_eq!(usb_ids_of_tty(&sys, "ttyUSB1"), Some((0x1a86, 0x7523)));
        assert_eq!(usb_ids_of_tty(&sys, "ttyZZ"), None);
        let _ = std::fs::remove_dir_all(&root);
    }
}
