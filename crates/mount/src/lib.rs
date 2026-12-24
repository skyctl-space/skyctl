//! Mount drivers. Add a new mount by implementing `skyctl_core::Mount`
//! and adding a case to [`connect`]. Drivers: `zwo` (AM3/AM5, serial or Bluetooth), `celestron` (through the hand control, serial), `ioptron` (CEM70 series and relatives, serial), `onstep` (OnStep controllers such as the ML Astro SAL, serial), `skywatcher` (Sky-Watcher motor controllers, serial), `simulator`.

pub mod ble;
pub mod celestron;
pub mod ioptron;
pub mod onstep;
pub mod skywatcher;
pub mod simulator;
pub mod trace;
pub mod zwo;

use skyctl_core::{sim::SimSky, Error, Mount, Result};

/// Names accepted by [`connect`].
pub const DRIVERS: &[&str] = &["zwo", "celestron", "ioptron", "onstep", "skywatcher", "simulator"];

/// Finds out which driver a serial port belongs to, by asking it a read-only question of each protocol in turn. Returns the driver name and
/// the model, or `None` when nothing that this application drives answers (an unknown device, or a mount that is off).
pub fn detect(device: &str) -> Option<(&'static str, String)> {
    // first: to a Celestron hand control the other drivers' questions are commands, while their boards ignore its `K` (no leading `:`)
    if let Some(m) = celestron::probe(device) {
        return Some(("celestron", format!("Celestron {m}")));
    }
    if let Some(m) = zwo::probe(device) {
        return Some(("zwo", format!("ZWO {m}")));
    }
    if let Some(m) = ioptron::probe(device) {
        return Some(("ioptron", format!("iOptron {m}")));
    }
    if let Some(m) = onstep::probe(device) {
        return Some(("onstep", m));
    }
    skywatcher::probe(device).map(|m| ("skywatcher", m))
}

/// Prefix of a `device` string that selects the Bluetooth transport: `ble:<address>` (stored that way in the
/// startup settings, so old settings files with plain serial paths keep working).
pub const BLE_PREFIX: &str = "ble:";

/// Options that do not belong in the device string.
#[derive(Default, Clone, Debug)]
pub struct ConnectOptions {
    /// Bluetooth session opener override from the settings file (the environment variable wins over it).
    pub ble_token: Option<String>,
}

/// Connects to a mount. `device` is a serial device path, or `ble:<address>` for Bluetooth (ZWO only).
pub fn connect(driver: &str, device: Option<&str>, sky: &SimSky) -> Result<Box<dyn Mount>> {
    connect_with(driver, device, sky, &ConnectOptions::default())
}

pub fn connect_with(driver: &str, device: Option<&str>, sky: &SimSky, opts: &ConnectOptions) -> Result<Box<dyn Mount>> {
    match driver {
        "zwo" => {
            let dev = device.ok_or_else(|| Error::Invalid("ZWO mount needs a serial device path or a Bluetooth address".into()))?;
            if let Some(addr) = dev.strip_prefix(BLE_PREFIX) {
                let env = std::env::var("SKYCTL_ZWO_BLE_TOKEN").ok();
                let token = ble::resolve_token(env.as_deref(), opts.ble_token.as_deref())?;
                let (t, alive) = ble::open(addr, &token)?;
                return Ok(Box::new(zwo::Zwo::with_link(t, "Bluetooth", "ble", Some(alive))?));
            }
            Ok(Box::new(zwo::Zwo::open(dev)?))
        }
        "celestron" => {
            let dev = device.ok_or_else(|| Error::Invalid("a Celestron mount needs a serial device path (the hand control's cable)".into()))?;
            Ok(Box::new(celestron::Celestron::open(dev)?))
        }
        "ioptron" => {
            let dev = device.ok_or_else(|| Error::Invalid("an iOptron mount needs a serial device path (its USB port)".into()))?;
            Ok(Box::new(ioptron::Ioptron::open(dev)?))
        }
        "onstep" => {
            let dev = device.ok_or_else(|| Error::Invalid("an OnStep mount needs a serial device path (its USB port)".into()))?;
            Ok(Box::new(onstep::OnStep::open(dev)?))
        }
        "skywatcher" => {
            let dev = device.ok_or_else(|| Error::Invalid("a Sky-Watcher mount needs a serial device path (its USB port)".into()))?;
            Ok(Box::new(skywatcher::SkyWatcher::open(dev)?))
        }
        "simulator" => Ok(Box::new(simulator::SimMount::new(sky.clone()))),
        other => Err(Error::NotFound(format!("mount driver {other}"))),
    }
}
