//! CoreBluetooth (macOS) GATT backend, through `btleplug`, behind the same [`Gatt`] trait as the BlueZ one. **Never run with a real mount.**
//!
//! Two things differ from Linux. macOS does not show a device's Bluetooth address: a mount is known by an identifier (a UUID) that this Mac
//! made up for it, so a mount remembered on another computer has to be scanned for again. And the person must allow Bluetooth once (System
//! Settings > Privacy & Security > Bluetooth); an app bundle must declare `NSBluetoothAlwaysUsageDescription`.
//!
//! `btleplug` is async. Its calls run on a small runtime of this module's own, and the caller waits on a channel with a deadline (ADR 0052),
//! so the engine can call in from any thread.

use super::{is_mount, BleDevice, Gatt, CHAR_UUID};
use btleplug::api::{Central as _, CentralEvent, CentralState, Characteristic, Manager as _, Peripheral as _, ScanFilter, WriteType};
use btleplug::platform::{Adapter, Manager, Peripheral};
use futures_util::StreamExt as _;
use skyctl_core::{Error, Result};
use std::future::Future;
use std::io;
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Upper bound for any single CoreBluetooth call.
const CALL_TIMEOUT: Duration = Duration::from_secs(8);
/// How long the first use waits for the radio: the permission question is on the screen meanwhile.
const POWER_TIMEOUT: Duration = Duration::from_secs(10);
const ALLOW: &str = "allow Bluetooth for SkyCtl (or for Terminal, when it runs there) in System Settings > Privacy & Security > Bluetooth";

fn err(what: &str, e: impl std::fmt::Display) -> Error { Error::Mount(format!("Bluetooth: {what}: {e}")) }

fn runtime() -> Result<&'static tokio::runtime::Runtime> {
    static RT: OnceLock<std::io::Result<tokio::runtime::Runtime>> = OnceLock::new();
    RT.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(1).thread_name("corebluetooth").enable_time().build())
        .as_ref()
        .map_err(|e| err("runtime", e))
}

/// Runs `future` on the module's runtime and waits for it, at most `timeout`.
fn run<T: Send + 'static>(what: &str, timeout: Duration, future: impl Future<Output = btleplug::Result<T>> + Send + 'static) -> Result<T> {
    let (tx, rx) = channel();
    let task = runtime()?.spawn(async move {
        let _ = tx.send(future.await);
    });
    match rx.recv_timeout(timeout) {
        Ok(Ok(v)) => Ok(v),
        Ok(Err(btleplug::Error::PermissionDenied)) => Err(Error::Mount(format!("Bluetooth: not allowed: {ALLOW}"))),
        Ok(Err(e)) => Err(err(what, e)),
        Err(_) => {
            task.abort();
            Err(Error::Mount(format!("Bluetooth: {what}: no answer (is Bluetooth on, and did you {ALLOW}?)")))
        }
    }
}

/// The adapter, once the radio is on.
fn adapter() -> Result<Adapter> {
    let adapter = run("starting", POWER_TIMEOUT, async {
        let manager = Manager::new().await?;
        manager.adapters().await?.into_iter().next().ok_or(btleplug::Error::NoAdapterAvailable)
    })?;
    let end = Instant::now() + POWER_TIMEOUT;
    loop {
        let a = adapter.clone();
        match run("reading the radio's state", CALL_TIMEOUT, async move { a.adapter_state().await })? {
            CentralState::PoweredOn => return Ok(adapter),
            state if Instant::now() > end => {
                return Err(Error::Mount(match state {
                    CentralState::PoweredOff => "Bluetooth is off: turn it on in the Mac's settings".to_string(),
                    _ => format!("Bluetooth is not ready: {ALLOW}"),
                }))
            }
            _ => std::thread::sleep(Duration::from_millis(250)),
        }
    }
}

fn scanning<T>(adapter: &Adapter, body: impl FnOnce() -> Result<T>) -> Result<T> {
    let a = adapter.clone();
    run("starting the scan", CALL_TIMEOUT, async move { a.start_scan(ScanFilter::default()).await })?;
    let out = body();
    let a = adapter.clone();
    let _ = run("stopping the scan", CALL_TIMEOUT, async move { a.stop_scan().await });
    out
}

fn peripherals(adapter: &Adapter) -> Result<Vec<Peripheral>> {
    let a = adapter.clone();
    run("listing devices", CALL_TIMEOUT, async move { a.peripherals().await })
}

/// Lists nearby mounts, scanning for about `duration`.
pub fn scan(duration: Duration) -> Result<Vec<BleDevice>> {
    let adapter = adapter()?;
    scanning(&adapter, || {
        std::thread::sleep(duration);
        let mut out = vec![];
        for p in peripherals(&adapter)? {
            let id = p.id().to_string().to_uppercase();
            let Some(props) = run("reading a device", CALL_TIMEOUT, async move { p.properties().await })? else { continue };
            let name = props.local_name.or(props.advertisement_name).unwrap_or_default();
            let services: Vec<String> = props.services.iter().map(|u| u.to_string()).collect();
            if props.rssi.is_none() || !is_mount(&name, &services) {
                continue;
            }
            out.push(BleDevice { address: id, name, rssi: props.rssi });
        }
        out.sort_by(|a, b| b.rssi.cmp(&a.rssi));
        Ok(out)
    })
}

enum Event {
    Data(Vec<u8>),
    Lost,
}

pub struct CoreBluetoothGatt {
    /// Keeps the central manager alive for as long as the link.
    _adapter: Adapter,
    device: Peripheral,
    chr: Characteristic,
    rx: Receiver<Event>,
    tasks: Vec<tokio::task::JoinHandle<()>>,
    closed: bool,
}

/// Feeds the channel `Gatt::recv` reads: notifications, and the loss of the link.
fn listen(device: &Peripheral, adapter: &Adapter, tx: Sender<Event>) -> Result<Vec<tokio::task::JoinHandle<()>>> {
    let (d, a) = (device.clone(), adapter.clone());
    let (mut values, mut events) = run("subscribing to notifications", CALL_TIMEOUT, async move { Ok((d.notifications().await?, a.events().await?)) })?;
    let lost = tx.clone();
    let id = device.id();
    let rt = runtime()?;
    Ok(vec![
        rt.spawn(async move {
            while let Some(v) = values.next().await {
                if v.uuid.to_string().eq_ignore_ascii_case(CHAR_UUID) && tx.send(Event::Data(v.value)).is_err() {
                    return;
                }
            }
            let _ = tx.send(Event::Lost);
        }),
        rt.spawn(async move {
            while let Some(e) = events.next().await {
                if matches!(&e, CentralEvent::DeviceDisconnected(d) if *d == id) {
                    break;
                }
            }
            let _ = lost.send(Event::Lost);
        }),
    ])
}

impl CoreBluetoothGatt {
    /// Connects to the mount this Mac knows as `address` (scanning for it first) and enables notifications.
    pub fn connect(address: &str, timeout: Duration) -> Result<Self> {
        let deadline = Instant::now() + timeout;
        let adapter = adapter()?;
        let find = || -> Result<Option<Peripheral>> { Ok(peripherals(&adapter)?.into_iter().find(|p| p.id().to_string().eq_ignore_ascii_case(address))) };
        let device = scanning(&adapter, || {
            let end = deadline.min(Instant::now() + Duration::from_secs(12));
            loop {
                if let Some(p) = find()? {
                    return Ok(p);
                }
                if Instant::now() > end {
                    return Err(Error::Mount(
                        "Bluetooth: the mount was not found. Press its pairing button, close the phone app, keep the mount close; a mount \
                         chosen on another computer must be scanned for again here"
                            .into(),
                    ));
                }
                std::thread::sleep(Duration::from_millis(500));
            }
        })?;
        let d = device.clone();
        let left = deadline.saturating_duration_since(Instant::now()).max(CALL_TIMEOUT);
        let chr = run("connecting", left, async move {
            d.connect().await?;
            d.discover_services().await?;
            Ok(d.characteristics().into_iter().find(|c| c.uuid.to_string().eq_ignore_ascii_case(CHAR_UUID)))
        });
        let chr = match chr {
            Ok(Some(c)) => c,
            other => {
                drop_link(&device);
                return Err(other.err().unwrap_or_else(|| Error::Mount("Bluetooth: this device does not have the mount's control characteristic (ff01)".into())));
            }
        };
        let (tx, rx) = channel();
        // listen before subscribing so no early notification is missed
        let ready = listen(&device, &adapter, tx).and_then(|tasks| {
            let (d, c) = (device.clone(), chr.clone());
            run("enabling notifications", CALL_TIMEOUT, async move { d.subscribe(&c).await }).map(|()| tasks)
        });
        match ready {
            Ok(tasks) => Ok(CoreBluetoothGatt { _adapter: adapter, device, chr, rx, tasks, closed: false }),
            Err(e) => {
                drop_link(&device);
                Err(e)
            }
        }
    }
}

fn drop_link(device: &Peripheral) {
    let d = device.clone();
    let _ = run("disconnecting", CALL_TIMEOUT, async move { d.disconnect().await });
}

impl Gatt for CoreBluetoothGatt {
    fn write(&mut self, data: &[u8]) -> io::Result<()> {
        let (d, c, data) = (self.device.clone(), self.chr.clone(), data.to_vec());
        run("writing", CALL_TIMEOUT, async move { d.write(&c, &data, WriteType::WithResponse).await })
            .map_err(|e| io::Error::new(io::ErrorKind::BrokenPipe, e.to_string()))
    }

    fn recv(&mut self, timeout: Duration) -> io::Result<Option<Vec<u8>>> {
        match self.rx.recv_timeout(timeout) {
            Ok(Event::Data(v)) => Ok(Some(v)),
            Ok(Event::Lost) | Err(RecvTimeoutError::Disconnected) => Err(io::Error::new(io::ErrorKind::ConnectionAborted, "Bluetooth link lost")),
            Err(RecvTimeoutError::Timeout) => Ok(None),
        }
    }

    fn disconnect(&mut self) {
        if self.closed {
            return;
        }
        self.closed = true;
        drop_link(&self.device);
        for t in &self.tasks {
            t.abort();
        }
    }
}

impl Drop for CoreBluetoothGatt {
    fn drop(&mut self) { self.disconnect(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_call_that_never_answers_is_given_up_after_its_deadline() {
        let e = run::<()>("writing", Duration::from_millis(50), std::future::pending()).unwrap_err().to_string();
        assert!(e.contains("writing: no answer") && e.contains("Privacy & Security"), "{e}");
    }

    #[test]
    fn a_refused_permission_says_where_to_allow_it() {
        let e = run::<()>("starting", CALL_TIMEOUT, async { Err(btleplug::Error::PermissionDenied) }).unwrap_err().to_string();
        assert!(e.contains("not allowed") && e.contains("Privacy & Security > Bluetooth"), "{e}");
    }
}
