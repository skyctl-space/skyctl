//! A camera that is plugged in but cannot be used because its vendor library is not installed: said in the status (so in the status bar), not only in a log.
//!
//! The libraries are loaded at run time (ADR 0014) and ship with the package in /opt/skyctl/lib (ADR 0043), so a build or machine without them (a developer build, an unsupported architecture) simply lists no ZWO camera, and a person with a camera on the bus
//! has no way to know why. A small thread looks at the USB bus every few seconds (Linux: the files under /sys, no `lsusb`, no SDK) and, for a
//! device of a vendor whose library is missing, publishes what is wrong and how to fix it. Nothing here opens a camera.

use schemars::JsonSchema;
use serde::Serialize;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// One camera that is on the USB bus and cannot be used for want of its vendor library.
#[derive(Clone, Debug, PartialEq, Serialize, JsonSchema)]
pub struct SdkProblem {
    /// The driver that would have listed it (`asi`).
    pub driver: String,
    pub vendor: String,
    /// The product string the device reports (`ASI715MC`), or empty.
    pub product: String,
    /// `missing` (no library found), `cannot_load` (a library is there and could not be loaded); on Windows also `no_driver` (Windows has no
    /// driver for the device) and `not_supported` (SkyCtl does not use this maker's devices on Windows yet).
    pub kind: String,
    /// One line, for the status bar.
    pub text: String,
    /// What to do, for the opened bar and the diagnostics.
    pub detail: String,
}

/// A USB device as far as this check needs it.
#[derive(Clone, Debug, PartialEq)]
pub struct UsbDevice {
    pub vendor: u16,
    /// The USB product id (`f001` for a Player One filter wheel), 0 when it could not be read.
    pub product_id: u16,
    pub product: String,
    /// Windows has no driver for it (never set on Linux, which needs none for these).
    pub no_driver: bool,
}

/// The vendor and product ids of a Windows hardware id (`USB\VID_03C3&PID_715A&REV_0000`).
#[cfg(any(windows, test))]
pub fn ids_of(hardware_id: &str) -> Option<(u16, u16)> {
    let id = hardware_id.to_ascii_uppercase();
    let hex = |tag: &str| id.split_once(tag).and_then(|(_, rest)| u16::from_str_radix(rest.get(..4)?, 16).ok());
    Some((hex("VID_")?, hex("PID_")?))
}

/// Every USB device below `dir` (`/sys/bus/usb/devices`): its vendor id and product string. Interfaces (`1-2:1.0`) have no `idVendor` and are skipped.
pub fn usb_devices(dir: &Path) -> Vec<UsbDevice> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let Some(vendor) = std::fs::read_to_string(p.join("idVendor")).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()) else { continue };
        let product = std::fs::read_to_string(p.join("product")).map(|s| s.trim().to_string()).unwrap_or_default();
        let product_id = std::fs::read_to_string(p.join("idProduct")).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()).unwrap_or(0);
        out.push(UsbDevice { vendor, product_id, product, no_driver: false });
    }
    out
}

const ZWO: u16 = 0x03c3;

/// What the ZWO SDK says about itself: loaded, or the reason it was not.
#[derive(Clone, Debug, PartialEq)]
pub enum SdkState {
    Loaded,
    Failed(String),
}

const STEPS: &str = if cfg!(target_os = "linux") { "SkyCtl's package skyctl-driver-zwo ships ZWO's libraries in /opt/skyctl/lib, so this build has none for this computer or they were removed: reinstall it (sudo apt install --reinstall skyctl-driver-zwo), or, for a developer build, install the package libasi, which is in a section of the archive that is off by default (Ubuntu: multiverse, Debian: non-free). \
Ubuntu: sudo apt install software-properties-common && sudo add-apt-repository multiverse && sudo apt update && sudo apt install libasi. \
Debian 12: sudo sed -i -E '/^deb /{/non-free( |$)/!s/$/ non-free/}' /etc/apt/sources.list && sudo apt update && sudo apt install libasi. \
Debian 13: sudo sed -i 's/^Components: .*/Components: main contrib non-free non-free-firmware/' /etc/apt/sources.list.d/debian.sources && sudo apt update && sudo apt install libasi. \
Or set SKYCTL_ASI_LIB (SKYCTL_EFW_LIB) to ZWO's library. Then: sudo systemctl restart skyctl. (An old copy of the SDK put in /usr/lib by hand is not used first any more, but a copy named by SKYCTL_ASI_LIB is: unset it if it is too old for a recent camera.)" } else { "SkyCtl ships ZWO's libraries with the app, so this build has none for this computer or they were removed: reinstall SkyCtl. Or set SKYCTL_ASI_LIB (SKYCTL_EFW_LIB) to ZWO's library, then restart SkyCtl." };

/// USB vendor id 0547. ToupTek's cameras and EFW use it (a 290M answers `0547:1368` "USB2.0 Camera", the EFW `0547:bf10` "FILTERWHEEL", both
/// made by "TT"), but it was first Anchor Chips', now Cypress's: a Cypress EZ-USB development board has it too, which is why the message says
/// "a ToupTek device (USB vendor 0547)" and names what it saw rather than asserting a camera.
pub(crate) const TOUPTEK: u16 = 0x0547;

/// How to get libtoupcam when the package's own copy is not there. The package ships it (ToupTek support allowed it, 2026-12-14: ADR 0043, addendum), so a package for
/// this computer has it and this build lacks it (built without it, another CPU architecture, removed).
const TOUPTEK_STEPS: &str = if cfg!(target_os = "linux") { "SkyCtl's package skyctl-driver-toupcam ships ToupTek's library in /opt/skyctl/lib, so this build has none for this computer or it was removed: reinstall it (sudo apt install --reinstall skyctl-driver-toupcam). \
Or on Ubuntu: install the package libtoupcam of the INDI drivers: sudo apt install software-properties-common && sudo add-apt-repository ppa:mutlaqja/ppa && sudo apt update && sudo apt install libtoupcam. \
Debian, Raspberry Pi OS or any other system: download ToupTek's SDK (toupcamsdk, from touptek-astro.com), copy its libtoupcam.so for this computer (linux/x64, or linux/arm64 on a Raspberry Pi) to /usr/local/lib and run sudo ldconfig, and install the udev rule that comes with it (99-toupcam.rules, in /etc/udev/rules.d); or leave the file where it is and name it in the service: sudo systemctl edit skyctl, then add [Service] and Environment=SKYCTL_TOUPCAM_LIB=/full/path/libtoupcam.so. \
Then: sudo systemctl restart skyctl." } else { "SkyCtl ships ToupTek's library with the app, so this build has none for this computer or it was removed: reinstall SkyCtl. Or set SKYCTL_TOUPCAM_LIB to ToupTek's library, then restart SkyCtl." };

/// A ToupTek device that is a filter wheel (the EFW reports "FILTERWHEEL").
fn is_toup_wheel(d: &UsbDevice) -> bool {
    d.product.to_lowercase().contains("filterwheel") || d.product.to_lowercase().contains("filter wheel")
}

/// A ZWO device that is a filter wheel (the EFW lists itself as "EFW" or "ZWO EFW"; the product string is the only thing read, as for cameras).
/// Not confirmed on a real EFW; if the string differs the wheel is counted with the cameras, as before.
fn is_efw(d: &UsbDevice) -> bool {
    d.product.to_lowercase().contains("efw")
}

/// USB vendor id a0a0: Player One's cameras (linked in through `playerone-sdk-sys`, nothing to check) and its filter wheel.
const PLAYER_ONE: u16 = 0xa0a0;

/// A Player One device that is a filter wheel: product id `f001` (the SDK's own udev rule names it) or "wheel" in the product string.
fn is_poa_wheel(d: &UsbDevice) -> bool {
    d.vendor == PLAYER_ONE && (d.product_id == 0xf001 || d.product.to_lowercase().contains("wheel"))
}

fn poa_wheel_problems(devices: &[UsbDevice], sdk: &SdkState) -> Vec<SdkProblem> {
    let wheels: Vec<&UsbDevice> = devices.iter().filter(|d| is_poa_wheel(d)).collect();
    let SdkState::Failed(why) = sdk else { return vec![] };
    if wheels.is_empty() { return vec![]; }
    let product = wheels.iter().map(|d| d.product.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    let what = if product.is_empty() { "A Player One filter wheel".to_string() } else { format!("A Player One filter wheel ({product})") };
    let (kind, text, detail) = if why.contains("not found") {
        ("missing", format!("{what} is plugged in, but the Player One SDK is not installed"), format!("{what} is on the USB bus, but Player One's filter wheel library (libPlayerOnePW) was not found, so the wheel cannot be listed or used. {POA_STEPS}"))
    } else {
        ("cannot_load", format!("{what} is plugged in, but the Player One SDK would not load"), format!("{what} is on the USB bus, but Player One's filter wheel library (libPlayerOnePW) could not be loaded: {why}. {POA_STEPS}"))
    };
    vec![SdkProblem { driver: "playerone".into(), vendor: "Player One".into(), product, kind: kind.into(), text, detail }]
}

const POA_STEPS: &str = if cfg!(target_os = "linux") { "SkyCtl's package skyctl-driver-playerone ships Player One's filter wheel library in /opt/skyctl/lib, so this build has none for this computer or it was removed: reinstall it (sudo apt install --reinstall skyctl-driver-playerone). Or download Player One's filter wheel SDK (player-one-astronomy.com, Software, SDK), copy lib/x64 (lib/arm64 on a Raspberry Pi) libPlayerOnePW.so.1.2.3 to /usr/local/lib as libPlayerOnePW.so and run sudo ldconfig, or set SKYCTL_PLAYERONE_WHEEL_LIB to the file (sudo systemctl edit skyctl, then [Service] and Environment=SKYCTL_PLAYERONE_WHEEL_LIB=/full/path/libPlayerOnePW.so). Then: sudo systemctl restart skyctl." } else { "SkyCtl ships Player One's filter wheel library with the app, so this build has none for this computer or it was removed: reinstall SkyCtl. Or set SKYCTL_PLAYERONE_WHEEL_LIB to the library's file, then restart SkyCtl." };

/// USB vendor id 1618: QHY's cameras, in the loader state (before the firmware is uploaded) and running.
pub(crate) const QHY: u16 = 0x1618;

/// How to get libqhyccd when the package's own copy is not there. The package ships it (the owner's decision of 2026-12-14, ADR 0055), so a package for this
/// computer has it and this build lacks it (built without it, another CPU architecture, removed).
const QHY_STEPS: &str = if cfg!(target_os = "linux") { "SkyCtl's package skyctl-driver-qhy ships QHY's library and firmware in /opt/skyctl/lib, so this build has none for this computer or it was removed: reinstall it (sudo apt install --reinstall skyctl-driver-qhy). \
Or on Ubuntu: install the package libqhy of the INDI drivers: sudo apt install software-properties-common && sudo add-apt-repository ppa:mutlaqja/ppa && sudo apt update && sudo apt install libqhy. \
Debian, Raspberry Pi OS or any other system: download QHY's SDK for Linux (qhyccd.com, Downloads), copy its libqhyccd.so.20 for this computer to /usr/local/lib and run sudo ldconfig (do NOT run the install.sh of that SDK: it replaces the system's fxload), or leave the file where it is and name it in the service: sudo systemctl edit skyctl, then add [Service] and Environment=SKYCTL_QHY_LIB=/full/path/libqhyccd.so.20. \
Then: sudo systemctl restart skyctl." } else { "SkyCtl ships QHY's library and firmware with the app, so this build has none for this computer or it was removed: reinstall SkyCtl. Or set SKYCTL_QHY_LIB to QHY's library, then restart SkyCtl." };

/// A QHY device (USB vendor 1618) on the bus while libqhyccd is missing or would not load: one message for all of them.
pub(crate) fn qhy_problems(devices: &[UsbDevice], qhy: &SdkState) -> Vec<SdkProblem> {
    let qhy_devices: Vec<&UsbDevice> = devices.iter().filter(|d| d.vendor == QHY).collect();
    let (SdkState::Failed(why), false) = (qhy, qhy_devices.is_empty()) else { return vec![] };
    let product = qhy_devices.iter().map(|d| d.product.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    let what = if product.is_empty() { "A QHY camera (USB vendor 1618)".to_string() } else { format!("A QHY camera (USB vendor 1618: {product})") };
    let (kind, text, detail) = if why.contains("not found") {
        ("missing", format!("{what} is plugged in, but the QHY SDK (libqhyccd) is not installed"), format!("{what} is on the USB bus, but the QHY library (libqhyccd) was not found, so it cannot be listed or used. {QHY_STEPS}"))
    } else {
        ("cannot_load", format!("{what} is plugged in, but the QHY SDK (libqhyccd) would not load"), format!("{what} is on the USB bus, but the QHY library (libqhyccd) could not be loaded: {why}. A library for another architecture, or a missing libusb-1.0-0 or libstdc++6, are the usual reasons. {QHY_STEPS}"))
    };
    vec![SdkProblem { driver: "qhy".into(), vendor: "QHY".into(), product, kind: kind.into(), text, detail }]
}

/// The problems the devices on the bus and the state of the vendor SDKs add up to. One entry per vendor and library (several cameras of one maker say it once).
pub fn problems(devices: &[UsbDevice], zwo: &SdkState, efw: &SdkState, toup: &SdkState, poa_wheel: &SdkState) -> Vec<SdkProblem> {
    let mut out = zwo_problems(devices, zwo, efw);
    out.extend(poa_wheel_problems(devices, poa_wheel));
    let toup_devices: Vec<&UsbDevice> = devices.iter().filter(|d| d.vendor == TOUPTEK).collect();
    if let (SdkState::Failed(why), false) = (toup, toup_devices.is_empty()) {
        // one message for the cameras and the wheels: both go through libtoupcam
        let product = toup_devices.iter().map(|d| d.product.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        let wheel = toup_devices.iter().any(|d| is_toup_wheel(d));
        let camera = toup_devices.iter().any(|d| !is_toup_wheel(d));
        let kind_word = match (camera, wheel) { (true, true) => "camera or filter wheel", (false, true) => "filter wheel", _ => "camera" };
        let what = if product.is_empty() { format!("A ToupTek {kind_word} (USB vendor 0547)") } else { format!("A ToupTek {kind_word} (USB vendor 0547: {product})") };
        let missing = why.contains("not found");
        let (kind, text, detail) = if missing {
            ("missing", format!("{what} is plugged in, but the ToupTek SDK (libtoupcam) is not installed"), format!("{what} is on the USB bus, but the ToupTek library (libtoupcam) was not found, so it cannot be listed or used. {TOUPTEK_STEPS}"))
        } else {
            ("cannot_load", format!("{what} is plugged in, but the ToupTek SDK (libtoupcam) would not load"), format!("{what} is on the USB bus, but the ToupTek library (libtoupcam) could not be loaded: {why}. A library for another architecture, or one too old for the app (it needs Toupcam_EnumV2 and the pull mode of SDK 50 or later), are the usual reasons. {TOUPTEK_STEPS}"))
        };
        out.push(SdkProblem { driver: "toupcam".into(), vendor: "ToupTek".into(), product, kind: kind.into(), text, detail });
    }
    out
}

fn zwo_problems(devices: &[UsbDevice], zwo: &SdkState, efw: &SdkState) -> Vec<SdkProblem> {
    let mut out = vec![];
    let zwo_devices: Vec<&UsbDevice> = devices.iter().filter(|d| d.vendor == ZWO && !is_efw(d)).collect();
    let efw_devices: Vec<&UsbDevice> = devices.iter().filter(|d| d.vendor == ZWO && is_efw(d)).collect();
    if let (SdkState::Failed(why), false) = (zwo, zwo_devices.is_empty()) {
        let product = zwo_devices.iter().map(|d| d.product.as_str()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        let what = if product.is_empty() { "A ZWO camera".to_string() } else { format!("A ZWO camera ({product})") };
        let missing = why.contains("not found");
        let (kind, text, detail) = if missing {
            ("missing", format!("{what} is plugged in, but the ZWO SDK is not installed"), format!("{what} is on the USB bus, but the ZWO camera library (libASICamera2) was not found, so the camera cannot be listed or used. {STEPS}"))
        } else {
            ("cannot_load", format!("{what} is plugged in, but the ZWO SDK would not load"), format!("{what} is on the USB bus, but the ZWO camera library (libASICamera2) could not be loaded: {why}. A library for another architecture, a missing dependency (libusb-1.0-0, libstdc++6) or a copy named by SKYCTL_ASI_LIB that is too old for the app or the camera are the usual reasons. {STEPS}"))
        };
        out.push(SdkProblem { driver: "asi".into(), vendor: "ZWO".into(), product, kind: kind.into(), text, detail });
    }
    if let (SdkState::Failed(why), false) = (efw, efw_devices.is_empty()) {
        let product = efw_devices.iter().map(|d| d.product.as_str()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
        let what = if product.is_empty() { "A ZWO filter wheel".to_string() } else { format!("A ZWO filter wheel ({product})") };
        let missing = why.contains("not found");
        let (kind, text, detail) = if missing {
            ("missing", format!("{what} is plugged in, but the ZWO SDK is not installed"), format!("{what} is on the USB bus, but the ZWO filter wheel library (libEFWFilter) was not found, so the wheel cannot be listed or used. {STEPS}"))
        } else {
            ("cannot_load", format!("{what} is plugged in, but the ZWO SDK would not load"), format!("{what} is on the USB bus, but the ZWO filter wheel library (libEFWFilter) could not be loaded: {why}. {STEPS}"))
        };
        out.push(SdkProblem { driver: "efw".into(), vendor: "ZWO".into(), product, kind: kind.into(), text, detail });
    }
    out
}

/// One HID interface of a ZWO accessory (the EAF focuser `03c3:1f10`, the EFW filter wheel `03c3:1f01`, the CAA rotator `03c3:1f20`) as the
/// kernel shows it under `/sys/bus/usb/devices`.
///
/// ZWO's EAF, EFW and CAA libraries (Linux) contain hidapi's hidraw back end: they list the devices with libudev (subsystem `hidraw`) and open
/// `/dev/hidrawN`; there is no libusb in them and nothing that detaches or binds a kernel driver (checked on the bundled 1.8.5 / 1.8.6 / 1.6.1
/// libraries, 2026-12-26). So the accessory is listed only while the kernel's `usbhid` driver holds its HID interface (which makes the hidraw
/// node) and the node is readable and writable by the app. A reporter's EAF sat on the bus with its interface held by nothing (`Driver=[none]`,
/// no `/dev/hidraw*`): the SDK then lists nothing and the app offered only the simulator, without a word (issue #1204).
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(windows, allow(dead_code))]
pub struct ZwoHid {
    /// The interface's name in sysfs (`1-2.3:1.0`): what `/sys/bus/usb/drivers/usbhid/bind` takes.
    pub interface: String,
    pub product_id: u16,
    /// The product string the device reports (`ZWO EFF` for an EAF), or empty.
    pub product: String,
    /// The kernel driver that holds the interface (`usbhid`), `None` when none does.
    pub driver: Option<String>,
    /// The hidraw nodes the kernel made for it (`hidraw0`).
    pub hidraw: Vec<String>,
}

/// A name from sysfs that may be written into a shell command in a message: a USB interface (`1-2.3:1.0`) or a node (`hidraw0`).
#[cfg_attr(windows, allow(dead_code))] // Linux reads sysfs; Windows has its own check
fn sysfs_name_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | ':'))
}

/// The HID interfaces (`bInterfaceClass` 03) of the ZWO devices below `dir` (`/sys/bus/usb/devices`). Reads files only; opens no device.
#[cfg_attr(windows, allow(dead_code))] // Linux reads sysfs; Windows has its own check
pub fn zwo_hid_interfaces(dir: &Path) -> Vec<ZwoHid> {
    let read = |p: &Path| std::fs::read_to_string(p).map(|s| s.trim().to_string()).ok();
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        let Some((device, _)) = name.split_once(':') else { continue };
        if !sysfs_name_ok(&name) { continue; }
        let iface = e.path();
        let dev = dir.join(device);
        if read(&dev.join("idVendor")).and_then(|v| u16::from_str_radix(&v, 16).ok()) != Some(ZWO) { continue; }
        if read(&iface.join("bInterfaceClass")).as_deref() != Some("03") { continue; }
        let driver = std::fs::read_link(iface.join("driver")).ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_string()));
        // the HID device under the interface (`0003:03C3:1F10.0001`) has a `hidraw` folder with the node's name in it
        let mut hidraw: Vec<String> = std::fs::read_dir(&iface).into_iter().flatten().flatten()
            .flat_map(|h| std::fs::read_dir(h.path().join("hidraw")).into_iter().flatten().flatten())
            .map(|n| n.file_name().to_string_lossy().to_string())
            .filter(|n| n.starts_with("hidraw") && sysfs_name_ok(n))
            .collect();
        hidraw.sort();
        let product_id = read(&dev.join("idProduct")).and_then(|v| u16::from_str_radix(&v, 16).ok()).unwrap_or(0);
        let product = read(&dev.join("product")).unwrap_or_default();
        out.push(ZwoHid { interface: name, product_id, product, driver, hidraw });
    }
    out.sort_by(|a, b| a.interface.cmp(&b.interface));
    out
}

/// Which accessory a ZWO HID device is: by product id, else by its product string.
#[cfg_attr(windows, allow(dead_code))] // Linux reads sysfs; Windows has its own check
fn zwo_hid_driver(h: &ZwoHid) -> &'static str {
    let p = h.product.to_lowercase();
    match h.product_id {
        0x1f10 => "eaf",
        0x1f01 => "efw",
        0x1f20 => "caa",
        _ if p.contains("eaf") || p.contains("eff") => "eaf",
        _ if p.contains("efw") => "efw",
        _ if p.contains("caa") => "caa",
        _ => "zwo_hid",
    }
}

/// What is wrong with the HID interfaces of ZWO accessories, one entry per interface: held by no driver (`hid_unbound`), held but with no hidraw
/// node (`hid_no_node`), or a node this process may not read and write (`hid_no_access`). `usable` says whether this process may read and write
/// a `/dev` node. Each case means ZWO's library cannot list or open the device, whatever else is right.
#[cfg_attr(windows, allow(dead_code))] // Linux reads sysfs; Windows has its own check
pub fn zwo_hid_problems(hids: &[ZwoHid], usable: &dyn Fn(&str) -> bool) -> Vec<SdkProblem> {
    let mut out = vec![];
    for h in hids {
        let driver = zwo_hid_driver(h);
        let noun = match driver { "eaf" => "ZWO EAF focuser", "efw" => "ZWO EFW filter wheel", "caa" => "ZWO CAA rotator", _ => "ZWO USB accessory" };
        let what = if h.product.is_empty() { format!("{noun} (USB 03c3:{:04x})", h.product_id) } else { format!("{noun} ({}, USB 03c3:{:04x})", h.product, h.product_id) };
        let i = &h.interface;
        let report = format!("If it happens again, run `lsusb -t` and `sudo dmesg | grep -i -E 'usbhid|hid-generic|hidraw|{}'` before you replug, and add what they print (or a skyctl-diag bundle) to a bug report.", i.split(':').next().unwrap_or(i));
        let (kind, text, detail) = match (&h.driver, h.hidraw.first()) {
            (None, _) => ("hid_unbound", format!("{what} is plugged in, but no kernel driver holds it"),
                format!("{what} is on the USB bus, but its HID interface {i} is held by no kernel driver, so there is no /dev/hidraw node for it and ZWO's library cannot list it. Unplug it and plug it in again, or give it back to the kernel's HID driver without unplugging: echo {i} | sudo tee /sys/bus/usb/drivers/usbhid/bind. Then press Rescan on the Focus tab (the Filters card for a wheel). {report}")),
            (Some(d), None) => ("hid_no_node", format!("{what} is plugged in, but the kernel made no hidraw device for it"),
                format!("{what} is on the USB bus and its HID interface {i} is held by the kernel driver {d}, but there is no /dev/hidraw node for it, so ZWO's library cannot list it. A kernel without hidraw (CONFIG_HIDRAW) or another driver that took the interface are the usual reasons. Unplug it and plug it in again; if that does not help, check `ls -l /dev/hidraw*` and `lsusb -t`. {report}")),
            (Some(_), Some(node)) if !usable(&format!("/dev/{node}")) => ("hid_no_access", format!("{what} is plugged in, but SkyCtl may not open it"),
                format!("{what} is /dev/{node}, which SkyCtl's service may not read and write, so ZWO's library cannot open it. SkyCtl's package installs a udev rule that gives ZWO's HID devices to the group plugdev (mode 0664) and puts the user skyctl in that group: check `ls -l /dev/{node}` (root plugdev, crw-rw-r--) and `id skyctl`, then run sudo udevadm control --reload-rules && sudo udevadm trigger --subsystem-match=hidraw, or unplug it and plug it in again, and restart the app (sudo systemctl restart skyctl).")),
            _ => continue,
        };
        out.push(SdkProblem { driver: driver.into(), vendor: "ZWO".into(), product: h.product.clone(), kind: kind.into(), text, detail });
    }
    out
}

/// The interfaces seen in the same state at this look and at the one before (5 s earlier). A device being plugged in has its interface
/// without a driver, and then its node without udev's group and mode, for a moment: only a state that lasted is judged.
#[cfg_attr(windows, allow(dead_code))] // Linux reads sysfs; Windows has its own check
pub fn zwo_hid_settled(now: &[ZwoHid], before: &[ZwoHid]) -> Vec<ZwoHid> {
    now.iter().filter(|h| before.contains(h)).cloned().collect()
}

/// True when this process may read and write `path` (`access(2)` with the service's own user and groups).
#[cfg(unix)]
fn node_usable(path: &str) -> bool {
    let Ok(c) = std::ffi::CString::new(path) else { return false };
    // SAFETY: a valid NUL-terminated string; access(2) only reads it
    unsafe { libc::access(c.as_ptr(), libc::R_OK | libc::W_OK) == 0 }
}

/// The state of the ZWO SDK (this process tries to load it once and keeps the answer).
#[cfg(feature = "asi")]
fn zwo_state() -> SdkState {
    match skyctl_camera::asi::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

/// Without the `asi` feature the app has no ZWO driver at all: nothing to say.
#[cfg(not(feature = "asi"))]
fn zwo_state() -> SdkState {
    SdkState::Loaded
}

/// The state of the ZWO filter wheel library (`libEFWFilter`, in the same package as `libASICamera2`).
#[cfg(feature = "efw")]
fn efw_state() -> SdkState {
    match skyctl_filterwheel::efw::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

#[cfg(not(feature = "efw"))]
fn efw_state() -> SdkState {
    SdkState::Loaded
}

/// The state of Player One's filter wheel library (`libPlayerOnePW`).
#[cfg(feature = "playerone-wheel")]
fn poa_wheel_state() -> SdkState {
    match skyctl_filterwheel::playerone::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

#[cfg(not(feature = "playerone-wheel"))]
fn poa_wheel_state() -> SdkState {
    SdkState::Loaded
}

/// The state of ToupTek's `libtoupcam` (cameras and EFW).
#[cfg(feature = "toupcam")]
fn toup_state() -> SdkState {
    match skyctl_camera::toupcam::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

/// Without the `toupcam` feature the app has no ToupTek driver: nothing to say.
#[cfg(not(feature = "toupcam"))]
fn toup_state() -> SdkState {
    SdkState::Loaded
}

/// The state of QHY's `libqhyccd`. Only asked while a QHY device (USB vendor 1618) is on the bus, so a computer without one never loads it.
#[cfg(feature = "qhy")]
fn qhy_state() -> SdkState {
    match skyctl_camera::qhy::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

/// Without the `qhy` feature the app has no QHY driver: nothing to say.
#[cfg(not(feature = "qhy"))]
fn qhy_state() -> SdkState {
    SdkState::Loaded
}

/// The ToupTek SDK as the About block acknowledges it (ToupTek support asked for the acknowledgement and the SDK version, 2026-12-14, ADR 0043 addendum).
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct ToupSdkInfo {
    /// The version of the library in use (`Toupcam_Version()`, for example `60.33015.20261024`) once it is loaded; before that, or when it reports none, the version the
    /// package ships (`vendor/sdk-manifest.json`, compiled in). `None` where no ToupTek library is packaged for this CPU.
    pub version: Option<String>,
    /// True once the library is loaded (it loads when the cameras are first listed).
    pub loaded: bool,
    /// True when the library in use is the copy that ships with SkyCtl, or, before it is loaded, when that copy is installed.
    pub bundled: bool,
}

/// The manifest of the vendor libraries, compiled in so the About block can name the packaged ToupTek version without a file to read at run time.
#[cfg_attr(windows, allow(dead_code))] // Linux's packaged versions; Windows reads desktop/shell/vendor-dlls.json
const MANIFEST: &str = include_str!("../../../vendor/sdk-manifest.json");

/// The version of the DLL the Windows installer ships for `file` (`desktop/shell/vendor-dlls.json`, compiled in): the version after "SDK ".
#[cfg(windows)]
fn windows_dll_version(file: &str) -> Option<String> {
    let m: serde_json::Value = serde_json::from_str(include_str!("../../../desktop/shell/vendor-dlls.json")).ok()?;
    let v = m["files"].as_array()?.iter().find(|f| f["file"] == file)?["version"].as_str()?;
    v.rsplit(' ').next().map(String::from)
}

/// The ToupTek SDK version the manifest lists for `arch` (`arm64` or `amd64`).
#[cfg_attr(windows, allow(dead_code))] // Linux's packaged versions; Windows reads desktop/shell/vendor-dlls.json
pub fn manifest_toupcam_version(manifest: &str, arch: &str) -> Option<String> {
    let m: serde_json::Value = serde_json::from_str(manifest).ok()?;
    m["files"].as_array()?.iter()
        .find(|f| f["vendor"] == "ToupTek" && f["arch"] == arch && f["file"] == "libtoupcam.so" && f["packaged"].as_bool().unwrap_or(true))
        .and_then(|f| f["sdk_version"].as_str().map(String::from))
}

/// What this machine's build would package: `arm64` on aarch64, `amd64` on x86-64.
#[cfg_attr(windows, allow(dead_code))] // Linux's packaged versions; Windows reads desktop/shell/vendor-dlls.json
fn this_arch() -> &'static str { if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" } }

/// The macOS that ZWO's EAF library needs, when this Mac is older than it; `None` everywhere else.
pub fn eaf_needs_macos() -> Option<u32> {
    #[cfg(feature = "eaf")]
    if skyctl_focuser::eaf::needs_newer_macos().is_some() {
        return Some(skyctl_focuser::eaf::MAC_MIN_MAJOR);
    }
    None
}

/// The state of the ToupTek SDK for the status. Never loads the library (only looks at what has been loaded).
pub fn toupcam_info() -> ToupSdkInfo {
    #[cfg(not(windows))]
    let packaged = || skyctl_core::vendorlib::installed_sdk_version(&skyctl_core::vendorlib::bundled_dirs(), "toupcam").or_else(|| manifest_toupcam_version(MANIFEST, this_arch()));
    #[cfg(windows)]
    let packaged = || windows_dll_version("toupcam.dll");
    #[cfg(feature = "toupcam")]
    if let Some(st) = skyctl_camera::toupcam::sdk_status_if_loaded() {
        if let (None, Some(p)) = (&st.error, &st.path) {
            return ToupSdkInfo { version: st.version.clone().or_else(packaged), loaded: true, bundled: skyctl_core::vendorlib::is_bundled(p, &skyctl_core::vendorlib::bundled_dirs()) };
        }
    }
    let bundled = skyctl_core::vendorlib::bundled_dirs().iter().any(|d| d.join(if cfg!(windows) { "toupcam.dll" } else if cfg!(target_os = "macos") { "libtoupcam.dylib" } else { "libtoupcam.so" }).is_file());
    ToupSdkInfo { version: packaged(), loaded: false, bundled }
}

/// The QHY SDK as the About block acknowledges it (ADR 0055). Same meaning as [`ToupSdkInfo`].
#[derive(Clone, Debug, Default, PartialEq, Serialize, JsonSchema)]
pub struct QhySdkInfo {
    /// The version of the library in use (its own `GetQHYCCDSDKVersion`, as `26.07.28`) once it is loaded; before that, the version the package ships. `None` where no QHY library is packaged for this CPU.
    pub version: Option<String>,
    /// True once the library is loaded (it loads only when a QHY device is on the USB bus and the cameras are listed).
    pub loaded: bool,
    /// True when the library in use is the copy that ships with SkyCtl, or, before it is loaded, when that copy is installed.
    pub bundled: bool,
}

/// The SDK version the manifest lists for `vendor`, the installed file name `file` and `arch`.
#[cfg_attr(windows, allow(dead_code))] // Linux's packaged versions; Windows reads desktop/shell/vendor-dlls.json
pub fn manifest_sdk_version(manifest: &str, vendor: &str, file: &str, arch: &str) -> Option<String> {
    let m: serde_json::Value = serde_json::from_str(manifest).ok()?;
    m["files"].as_array()?.iter()
        .find(|f| f["vendor"] == vendor && f["arch"] == arch && f["file"] == file && f["packaged"].as_bool().unwrap_or(true))
        .and_then(|f| f["sdk_version"].as_str().map(String::from))
}

/// The state of the QHY SDK for the status. Never loads the library.
pub fn qhy_info() -> QhySdkInfo {
    #[cfg(not(windows))]
    let packaged = || skyctl_core::vendorlib::installed_sdk_version(&skyctl_core::vendorlib::bundled_dirs(), "qhy").or_else(|| manifest_sdk_version(MANIFEST, "QHY", "libqhyccd.so", this_arch()));
    #[cfg(windows)]
    let packaged = || windows_dll_version("qhyccd.dll");
    #[cfg(feature = "qhy")]
    if let Some(st) = skyctl_camera::qhy::sdk_status_if_loaded() {
        if let (None, Some(p)) = (&st.error, &st.path) {
            return QhySdkInfo { version: st.version.clone().or_else(packaged), loaded: true, bundled: skyctl_core::vendorlib::is_bundled(p, &skyctl_core::vendorlib::bundled_dirs()) };
        }
    }
    let bundled = skyctl_core::vendorlib::bundled_dirs().iter().any(|d| d.join(if cfg!(windows) { "qhyccd.dll" } else if cfg!(target_os = "macos") { "libqhyccd.dylib" } else { "libqhyccd.so" }).is_file());
    QhySdkInfo { version: packaged(), loaded: false, bundled }
}

/// USB vendor id f266: SVBONY's cameras (the id of INDI's udev rule).
pub(crate) const SVBONY: u16 = 0xf266;

/// How to get libSVBCameraSDK when the package's own copy is not there (the package ships it, the owner's decision of 2026-12-24, ADR 0043 addendum).
const SVBONY_STEPS: &str = if cfg!(target_os = "linux") { "SkyCtl's package skyctl-driver-svbony ships SVBONY's library in /opt/skyctl/lib, so this build has none for this computer or it was removed: reinstall it (sudo apt install --reinstall skyctl-driver-svbony). Or install INDI's package libsvbony, or SVBONY's SDK (copy its libSVBCameraSDK.so to /usr/local/lib and run sudo ldconfig), or set SKYCTL_SVBONY_LIB in the service (sudo systemctl edit skyctl). Then: sudo systemctl restart skyctl" } else { "SkyCtl ships SVBONY's library with the app, so this build has none for this computer or it was removed: reinstall SkyCtl. Or set SKYCTL_SVBONY_LIB to the library, then restart SkyCtl." };

/// An SVBONY device (USB vendor f266) on the bus while libSVBCameraSDK is missing or would not load.
pub(crate) fn svbony_problems(devices: &[UsbDevice], svbony: &SdkState) -> Vec<SdkProblem> {
    let found: Vec<&UsbDevice> = devices.iter().filter(|d| d.vendor == SVBONY).collect();
    let (SdkState::Failed(why), false) = (svbony, found.is_empty()) else { return vec![] };
    let product = found.iter().map(|d| d.product.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    let what = if product.is_empty() { "An SVBONY camera (USB vendor f266)".to_string() } else { format!("An SVBONY camera (USB vendor f266: {product})") };
    let (kind, text, detail) = if why.contains("not found") {
        ("missing", format!("{what} is plugged in, but the SVBONY SDK (libSVBCameraSDK) is not installed"), format!("{what} is on the USB bus, but the SVBONY library (libSVBCameraSDK) was not found, so it cannot be listed or used. {SVBONY_STEPS}"))
    } else {
        ("cannot_load", format!("{what} is plugged in, but the SVBONY SDK (libSVBCameraSDK) would not load"), format!("{what} is on the USB bus, but the SVBONY library (libSVBCameraSDK) could not be loaded: {why}. A library for another architecture, or a missing libusb-1.0-0 or libstdc++6, are the usual reasons. {SVBONY_STEPS}"))
    };
    vec![SdkProblem { driver: "svbony".into(), vendor: "SVBONY".into(), product, kind: kind.into(), text, detail }]
}

/// The state of SVBONY's `libSVBCameraSDK`. Only asked while an SVBONY device is on the bus.
#[cfg(feature = "svbony")]
fn svbony_state() -> SdkState {
    match skyctl_camera::svbony::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

/// Without the `svbony` feature the app has no SVBONY driver: nothing to say.
#[cfg(not(feature = "svbony"))]
fn svbony_state() -> SdkState {
    SdkState::Loaded
}

/// The states of the makers' libraries as `windows_problems` needs them.
#[cfg(any(windows, test))]
pub struct WindowsSdks {
    pub zwo: SdkState,
    pub efw: SdkState,
    pub poa_camera: SdkState,
    pub poa_wheel: SdkState,
    pub toup: SdkState,
    pub qhy: SdkState,
    pub svbony: SdkState,
}

/// The same on Windows, where the first thing that goes wrong is that the maker's driver is not installed, and where the library's own
/// message already says where to put it.
#[cfg(any(windows, test))]
pub fn windows_problems(devices: &[UsbDevice], sdk: &WindowsSdks) -> Vec<SdkProblem> {
    let names = |ds: &[&UsbDevice]| ds.iter().map(|d| d.product.trim()).filter(|p| !p.is_empty()).collect::<Vec<_>>().join(", ");
    let named = |what: &str, product: &str| if product.is_empty() { what.to_string() } else { format!("{what} ({product})") };
    let problem = |driver: &str, vendor: &str, product: String, kind: &str, text: String, detail: String| SdkProblem { driver: driver.into(), vendor: vendor.into(), product, kind: kind.into(), text, detail };
    let library = |driver: &str, vendor: &str, what: &str, ds: &[&UsbDevice], state: &SdkState| -> Option<SdkProblem> {
        let SdkState::Failed(why) = state else { return None };
        if ds.is_empty() {
            return None;
        }
        let product = names(ds);
        let what = named(what, &product);
        let (kind, said) = if why.contains("not found") { ("missing", "is not there") } else { ("cannot_load", "would not load") };
        Some(problem(driver, vendor, product, kind, format!("{what} is plugged in, but {vendor}'s library {said}"), why.clone()))
    };
    // ZWO's focusers and rotators are HID devices with no library shown here, and their names say which they are
    let accessory = |d: &UsbDevice| ["eaf", "caa"].iter().any(|n| d.product.to_lowercase().contains(n));
    let of = |keep: &dyn Fn(&UsbDevice) -> bool| devices.iter().filter(|d| keep(d)).collect::<Vec<_>>();
    let mut out = Vec::new();
    // one maker's camera library each: a device Windows has no driver for is said before anything about the library
    for (driver, vendor, noun, ds, state) in [
        ("asi", "ZWO", "A ZWO camera", of(&|d| d.vendor == ZWO && !is_efw(d) && !accessory(d)), &sdk.zwo),
        ("playerone", "Player One", "A Player One camera", of(&|d| d.vendor == PLAYER_ONE && !is_poa_wheel(d)), &sdk.poa_camera),
        ("toupcam", "ToupTek", "A ToupTek device", of(&|d| d.vendor == TOUPTEK), &sdk.toup),
        ("qhy", "QHY", "A QHY camera", of(&|d| d.vendor == QHY), &sdk.qhy),
        ("svbony", "SVBONY", "An SVBONY camera", of(&|d| d.vendor == SVBONY), &sdk.svbony),
    ] {
        let (without, with): (Vec<&UsbDevice>, Vec<&UsbDevice>) = ds.into_iter().partition(|d| d.no_driver);
        if !without.is_empty() {
            let product = names(&without);
            let what = named(noun, &product);
            out.push(problem(driver, vendor, product, "no_driver", format!("{what} is plugged in, but Windows has no driver for it"), format!("Install {vendor}'s camera driver for Windows (from {vendor}'s website), then unplug {what} and plug it in again.")));
        }
        out.extend(library(driver, vendor, noun, &with, state));
    }
    out.extend(library("efw", "ZWO", "A ZWO filter wheel", &of(&|d| d.vendor == ZWO && is_efw(d)), &sdk.efw));
    out.extend(library("playerone", "Player One", "A Player One filter wheel", &of(&|d| is_poa_wheel(d)), &sdk.poa_wheel));
    out
}

/// Player One's camera library: loaded at run time only on Windows (Linux links it through `playerone-sdk-sys`).
#[cfg(windows)]
fn poa_camera_state() -> SdkState {
    #[cfg(feature = "playerone")]
    if let Some(e) = skyctl_camera::playerone::sdk_error() {
        return SdkState::Failed(e);
    }
    SdkState::Loaded
}

/// Starts the thread that looks at the bus every 5 s and returns what it publishes.
pub fn spawn() -> Arc<Mutex<Vec<SdkProblem>>> {
    let shared: Arc<Mutex<Vec<SdkProblem>>> = Arc::new(Mutex::new(vec![]));
    let out = shared.clone();
    let _ = std::thread::Builder::new().name("sdkcheck".into()).spawn(move || {
        #[cfg(not(windows))]
        let mut hids_before: Vec<ZwoHid> = vec![];
        loop {
            #[cfg(windows)]
            {
                let devices = crate::platform::devices::usb_devices();
                // a library is loaded only when one of its maker's devices is on the bus
                let ask = |vendor: u16, state: fn() -> SdkState| if devices.iter().any(|d| d.vendor == vendor) { state() } else { SdkState::Loaded };
                let found = windows_problems(&devices, &WindowsSdks {
                    zwo: ask(ZWO, zwo_state),
                    efw: ask(ZWO, efw_state),
                    poa_camera: ask(PLAYER_ONE, poa_camera_state),
                    poa_wheel: ask(PLAYER_ONE, poa_wheel_state),
                    toup: ask(TOUPTEK, toup_state),
                    qhy: ask(QHY, qhy_state),
                    svbony: ask(SVBONY, svbony_state),
                });
                if let Ok(mut g) = out.lock() {
                    if *g != found {
                        *g = found;
                    }
                }
            }
            #[cfg(not(windows))]
            let dir = Path::new("/sys/bus/usb/devices");
            #[cfg(not(windows))]
            if dir.is_dir() {
                let devices = usb_devices(dir);
                let mut found = problems(&devices, &zwo_state(), &efw_state(), &toup_state(), &poa_wheel_state());
                // asked only when a QHY device is on the bus: the library is not loaded for a computer that has none
                if devices.iter().any(|d| d.vendor == QHY) {
                    found.extend(qhy_problems(&devices, &qhy_state()));
                }
                if devices.iter().any(|d| d.vendor == SVBONY) {
                    found.extend(svbony_problems(&devices, &svbony_state()));
                }
                // a ZWO focuser, wheel or rotator whose HID interface the SDK cannot reach (issue #1204)
                let hids = zwo_hid_interfaces(dir);
                found.extend(zwo_hid_problems(&zwo_hid_settled(&hids, &hids_before), &node_usable));
                hids_before = hids;
                if let Ok(mut g) = out.lock() {
                    if *g != found {
                        *g = found;
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(5));
        }
    });
    shared
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_says_whether_the_driver_or_the_library_is_what_is_missing() {
        assert_eq!(ids_of(r"USB\VID_03C3&PID_715A&REV_0000"), Some((0x03c3, 0x715a)));
        assert_eq!(ids_of(r"USB\ROOT_HUB30"), None);
        let failed = |why: &str| SdkState::Failed(why.into());
        let all = |zwo: SdkState| WindowsSdks { zwo, efw: SdkState::Loaded, poa_camera: SdkState::Loaded, poa_wheel: SdkState::Loaded, toup: SdkState::Loaded, qhy: SdkState::Loaded, svbony: SdkState::Loaded };
        let missing = || failed("ZWO's camera library (ASICamera2.dll) was not found: put it in lib");
        let camera = |no_driver| UsbDevice { no_driver, ..dev(ZWO, "ASI715MC") };
        let p = windows_problems(&[camera(true)], &all(missing()));
        assert_eq!((p.len(), p[0].kind.as_str()), (1, "no_driver"), "{p:?}");
        assert!(p[0].detail.contains("ZWO's camera driver") && !p[0].detail.contains("sudo"), "{p:?}");
        let p = windows_problems(&[camera(false)], &all(missing()));
        assert!(p[0].kind == "missing" && p[0].detail.contains("ASICamera2.dll"), "{p:?}");
        assert!(windows_problems(&[camera(false), dev(ZWO, "ZWO EAF"), dev(ZWO, "CAA")], &all(SdkState::Loaded)).is_empty());
        // the other makers: each says its own library, and a device without a driver says that
        let devices = [dev(QHY, ""), dev(TOUPTEK, "USB2.0 Camera"), dev(PLAYER_ONE, "Mars-C"), dev(SVBONY, "SV305")];
        assert!(windows_problems(&devices, &all(SdkState::Loaded)).is_empty());
        let broken = WindowsSdks { poa_camera: failed("X was not found"), toup: failed("Y was not found"), qhy: failed("Z could not be loaded"), svbony: failed("W was not found"), ..all(SdkState::Loaded) };
        let p = windows_problems(&devices, &broken);
        assert_eq!(p.iter().map(|p| (p.driver.as_str(), p.kind.as_str())).collect::<Vec<_>>(), [("playerone", "missing"), ("toupcam", "missing"), ("qhy", "cannot_load"), ("svbony", "missing")], "{p:?}");
        let p = windows_problems(&[UsbDevice { no_driver: true, ..dev(QHY, "") }], &all(SdkState::Loaded));
        assert_eq!((p[0].driver.as_str(), p[0].kind.as_str()), ("qhy", "no_driver"), "{p:?}");
    }

    fn dev(vendor: u16, product: &str) -> UsbDevice {
        UsbDevice { vendor, product_id: 0, product: product.into(), no_driver: false }
    }

    #[test]
    fn an_svbony_camera_without_its_library_is_said_and_without_one_nothing_is() {
        let missing = SdkState::Failed("SVBONY camera SDK (libSVBCameraSDK) not found. ...".into());
        let p = svbony_problems(&[dev(0x1d6b, "hub"), dev(SVBONY, "SV705C")], &missing);
        assert_eq!((p.len(), p[0].driver.as_str(), p[0].kind.as_str(), p[0].product.as_str()), (1, "svbony", "missing", "SV705C"));
        assert!(p[0].detail.contains("SKYCTL_SVBONY_LIB"), "{:?}", p[0]);
        assert!(svbony_problems(&[dev(0x1d6b, "hub")], &missing).is_empty());
        assert!(svbony_problems(&[dev(SVBONY, "SV705C")], &SdkState::Loaded).is_empty());
        assert_eq!(svbony_problems(&[dev(SVBONY, "")], &SdkState::Failed("wrong ELF class".into()))[0].kind, "cannot_load");
    }

    #[test]
    fn a_zwo_camera_without_its_library_is_said_and_without_a_zwo_camera_nothing_is() {
        let missing = SdkState::Failed("ZWO ASI SDK (libASICamera2) not found. Install the package `libasi` ...".into());
        let p = zwo_problems(&[dev(0x1d6b, "xHCI Host Controller"), dev(ZWO, "ASI715MC")], &missing, &SdkState::Loaded);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].kind.as_str(), p[0].product.as_str()), ("asi", "missing", "ASI715MC"));
        assert!(p[0].text.contains("ASI715MC") && p[0].detail.contains("SkyCtl") && (!cfg!(target_os = "linux") || (p[0].detail.contains("/opt/skyctl/lib") && p[0].detail.contains("multiverse") && p[0].detail.contains("non-free") && p[0].detail.contains("systemctl restart"))), "{:?}", p[0]);
        // no ZWO device: a machine without a ZWO camera is not told about a library it does not need
        assert!(zwo_problems(&[dev(0x1d6b, "hub")], &missing, &SdkState::Loaded).is_empty());
        // the library loaded: nothing to say
        assert!(zwo_problems(&[dev(ZWO, "ASI715MC")], &SdkState::Loaded, &SdkState::Loaded).is_empty());
    }

    #[test]
    fn a_library_that_is_there_but_would_not_load_says_why_and_two_cameras_are_one_message() {
        let bad = SdkState::Failed("libASICamera2.so: wrong ELF class: ELFCLASS32".into());
        let p = zwo_problems(&[dev(ZWO, "ASI533MC Pro"), dev(ZWO, "ASI120MM Mini")], &bad, &SdkState::Loaded);
        assert_eq!(p.len(), 1);
        assert_eq!(p[0].kind, "cannot_load");
        assert_eq!(p[0].product, "ASI533MC Pro, ASI120MM Mini");
        assert!(p[0].detail.contains("wrong ELF class"));
    }

    #[test]
    fn a_zwo_filter_wheel_without_libefwfilter_is_said_separately_from_the_camera_library() {
        let missing = SdkState::Failed("ZWO's filter wheel library (libEFWFilter.so) was not found: install the package libasi (tried libEFWFilter.so: cannot open shared object file)".into());
        // a wheel alone: one message, about the wheel; the camera library being fine says nothing
        let p = zwo_problems(&[dev(ZWO, "EFW")], &SdkState::Loaded, &missing);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].kind.as_str(), p[0].product.as_str()), ("efw", "missing", "EFW"));
        assert!(p[0].text.contains("filter wheel") && p[0].detail.contains("libEFWFilter") && (!cfg!(target_os = "linux") || p[0].detail.contains("multiverse")), "{:?}", p[0]);
        // a wheel and a camera, both libraries missing: two messages
        let both = SdkState::Failed("ZWO ASI SDK (libASICamera2) not found".into());
        let p = zwo_problems(&[dev(ZWO, "ASI533MC Pro"), dev(ZWO, "EFW")], &both, &missing);
        assert_eq!(p.iter().map(|x| x.driver.as_str()).collect::<Vec<_>>(), vec!["asi", "efw"]);
        assert_eq!(p[0].product, "ASI533MC Pro");
        // a wheel that is not plugged in, or a library that loaded: nothing
        assert!(zwo_problems(&[dev(ZWO, "ASI533MC Pro")], &SdkState::Loaded, &missing).is_empty());
        assert!(zwo_problems(&[dev(ZWO, "EFW")], &SdkState::Loaded, &SdkState::Loaded).is_empty());
        let bad = SdkState::Failed("libEFWFilter.so: wrong ELF class".into());
        assert_eq!(zwo_problems(&[dev(ZWO, "EFW")], &SdkState::Loaded, &bad)[0].kind, "cannot_load");
    }

    #[test]
    fn the_bus_is_read_from_sysfs_style_folders_and_interfaces_are_skipped() {
        let d = std::env::temp_dir().join(format!("rf-sdkcheck-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(d.join("2-3")).unwrap();
        std::fs::write(d.join("2-3/idVendor"), "03c3\n").unwrap();
        std::fs::write(d.join("2-3/product"), "ASI715MC\n").unwrap();
        std::fs::write(d.join("2-3/idProduct"), "0715\n").unwrap();
        std::fs::create_dir_all(d.join("2-3:1.0")).unwrap(); // an interface: no idVendor
        std::fs::create_dir_all(d.join("usb2")).unwrap();
        std::fs::write(d.join("usb2/idVendor"), "1d6b\n").unwrap(); // a root hub with no product string
        let mut found = usb_devices(&d);
        found.sort_by_key(|x| x.vendor);
        assert_eq!(found, vec![UsbDevice { vendor: 0x03c3, product_id: 0x0715, product: "ASI715MC".into(), no_driver: false }, dev(0x1d6b, "")]);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A sysfs-like tree: an EAF on `1-2.3` with its HID interface `1-2.3:1.0`, held by `driver` (a link, as in sysfs) with the nodes `hidraw`.
    #[cfg(unix)]
    fn eaf_tree(d: &Path, driver: Option<&str>, hidraw: &[&str]) {
        let _ = std::fs::remove_dir_all(d);
        let dev = d.join("1-2.3");
        std::fs::create_dir_all(&dev).unwrap();
        std::fs::write(dev.join("idVendor"), "03c3\n").unwrap();
        std::fs::write(dev.join("idProduct"), "1f10\n").unwrap();
        std::fs::write(dev.join("product"), "ZWO EFF\n").unwrap();
        let iface = d.join("1-2.3:1.0");
        std::fs::create_dir_all(&iface).unwrap();
        std::fs::write(iface.join("bInterfaceClass"), "03\n").unwrap();
        if let Some(name) = driver {
            let target = d.join("drivers").join(name);
            std::fs::create_dir_all(&target).unwrap();
            std::os::unix::fs::symlink(&target, iface.join("driver")).unwrap();
        }
        for n in hidraw {
            std::fs::create_dir_all(iface.join("0003:03C3:1F10.0001/hidraw").join(n)).unwrap();
        }
        // a ZWO camera's vendor-specific interface (class ff) and another maker's HID device: neither is looked at
        std::fs::create_dir_all(d.join("2-1")).unwrap();
        std::fs::write(d.join("2-1/idVendor"), "03c3\n").unwrap();
        std::fs::create_dir_all(d.join("2-1:1.0")).unwrap();
        std::fs::write(d.join("2-1:1.0/bInterfaceClass"), "ff\n").unwrap();
        std::fs::create_dir_all(d.join("3-1")).unwrap();
        std::fs::write(d.join("3-1/idVendor"), "046d\n").unwrap();
        std::fs::create_dir_all(d.join("3-1:1.0")).unwrap();
        std::fs::write(d.join("3-1:1.0/bInterfaceClass"), "03\n").unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_zwo_hid_interface_is_read_with_its_driver_and_hidraw_node_and_nothing_else_is() {
        let d = std::env::temp_dir().join(format!("rf-sdkcheck-hid-{}", std::process::id()));
        eaf_tree(&d, Some("usbhid"), &["hidraw0"]);
        let found = zwo_hid_interfaces(&d);
        assert_eq!(found, vec![ZwoHid { interface: "1-2.3:1.0".into(), product_id: 0x1f10, product: "ZWO EFF".into(), driver: Some("usbhid".into()), hidraw: vec!["hidraw0".into()] }]);
        // the reporter's state: the interface held by nothing, no node
        eaf_tree(&d, None, &[]);
        let found = zwo_hid_interfaces(&d);
        assert_eq!((found.len(), found[0].driver.as_ref(), found[0].hidraw.len()), (1, None, 0));
        let _ = std::fs::remove_dir_all(&d);
    }

    fn eaf(driver: Option<&str>, hidraw: &[&str]) -> ZwoHid {
        ZwoHid { interface: "1-2.3:1.0".into(), product_id: 0x1f10, product: "ZWO EFF".into(), driver: driver.map(String::from), hidraw: hidraw.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn an_eaf_whose_hid_interface_has_no_driver_is_said_with_the_command_that_gives_it_back() {
        let yes = |_: &str| true;
        let p = zwo_hid_problems(&[eaf(None, &[])], &yes);
        assert_eq!((p.len(), p[0].driver.as_str(), p[0].kind.as_str(), p[0].vendor.as_str()), (1, "eaf", "hid_unbound", "ZWO"), "{p:?}");
        assert!(p[0].text.contains("EAF") && p[0].detail.contains("echo 1-2.3:1.0 | sudo tee /sys/bus/usb/drivers/usbhid/bind") && p[0].detail.contains("Rescan"), "{p:?}");
        // held by the driver and with its node: nothing to say
        assert!(zwo_hid_problems(&[eaf(Some("usbhid"), &["hidraw0"])], &yes).is_empty());
        // held but no node (a kernel without hidraw)
        assert_eq!(zwo_hid_problems(&[eaf(Some("usbhid"), &[])], &yes)[0].kind, "hid_no_node");
        // a node the service may not open: the permissions, with the node's name
        let p = zwo_hid_problems(&[eaf(Some("usbhid"), &["hidraw3"])], &|n: &str| n != "/dev/hidraw3");
        assert_eq!(p[0].kind, "hid_no_access");
        assert!(p[0].detail.contains("ls -l /dev/hidraw3") && p[0].detail.contains("plugdev"), "{p:?}");
        // the wheel and the rotator by product id, with their own names
        let wheel = ZwoHid { product_id: 0x1f01, product: "ZWO EFW".into(), ..eaf(None, &[]) };
        let rotator = ZwoHid { product_id: 0x1f20, product: String::new(), interface: "1-4:1.0".into(), ..eaf(None, &[]) };
        let p = zwo_hid_problems(&[wheel, rotator], &yes);
        assert_eq!(p.iter().map(|x| x.driver.as_str()).collect::<Vec<_>>(), ["efw", "caa"]);
        assert!(p[1].text.contains("CAA rotator (USB 03c3:1f20)"), "{p:?}");
    }

    #[test]
    fn a_state_seen_once_while_a_device_is_being_plugged_in_is_not_judged() {
        let plugging = eaf(None, &[]);
        let bound = eaf(Some("usbhid"), &["hidraw0"]);
        // first look: nothing before, nothing judged
        assert!(zwo_hid_settled(&[plugging.clone()], &[]).is_empty());
        // the driver took it at the next look: what is judged is only what lasted
        assert!(zwo_hid_settled(&[bound.clone()], &[plugging.clone()]).is_empty());
        // held by nothing two looks in a row: judged
        assert_eq!(zwo_hid_settled(&[plugging.clone()], &[plugging.clone()]), vec![plugging]);
    }

    #[test]
    fn a_sysfs_name_that_could_break_out_of_the_command_is_refused() {
        assert!(sysfs_name_ok("1-2.3:1.0") && sysfs_name_ok("hidraw12"));
        for bad in ["", "1-2;rm -rf /", "a b", "1-2.3:1.0`x`", "$(x)"] {
            assert!(!sysfs_name_ok(bad), "{bad}");
        }
    }

    #[test]
    fn the_vendor_manifest_is_well_formed_and_names_the_touptek_sdk_for_both_architectures() {
        let m: serde_json::Value = serde_json::from_str(MANIFEST).expect("vendor/sdk-manifest.json is JSON");
        assert!(m["release_tag"].as_str().unwrap().starts_with("vendor-sdks-"));
        let files = m["files"].as_array().unwrap();
        let mut seen = std::collections::HashSet::new();
        for f in files {
            let s = |k: &str| f[k].as_str().unwrap_or_else(|| panic!("{k} missing in {f}")).to_string();
            let (arch, asset, sha) = (s("arch"), s("asset"), s("sha256"));
            assert!(arch == "arm64" || arch == "amd64", "{asset}: arch {arch}");
            assert!(asset.ends_with(&s("file")), "{asset} is named after the installed file {}", s("file"));
            assert!(sha.len() == 64 && sha.chars().all(|c| c.is_ascii_hexdigit()), "{asset}: sha256 {sha}");
            assert!(f["size"].as_u64().unwrap() > 0, "{asset}: size");
            assert!(!s("sdk_version").is_empty() && !s("source").is_empty() && !s("licence").is_empty() && !s("origin_file").is_empty(), "{asset}");
            assert!(f["packaged"].is_boolean(), "{asset}: packaged");
            assert!(seen.insert(asset.clone()), "{asset} listed twice");
        }
        for arch in ["arm64", "amd64"] {
            let v = manifest_toupcam_version(MANIFEST, arch).unwrap_or_else(|| panic!("no ToupTek libtoupcam.so for {arch}"));
            assert!(v.starts_with("60."), "{v}: Toupcam_Version() reads 60.<build>.<date>");
            let f = files.iter().find(|f| f["vendor"] == "ToupTek" && f["arch"] == arch).unwrap();
            assert_eq!(f["asset"], format!("toupcam-{arch}-libtoupcam.so"));
            assert!(f["licence"].as_str().unwrap().contains("no licence"), "the licence note says there is none: {}", f["licence"]);
        }
        assert_eq!(manifest_toupcam_version(MANIFEST, "armhf"), None);
        assert_eq!(manifest_toupcam_version("not json", "arm64"), None);
    }

    #[test]
    fn the_manifest_names_the_qhy_library_and_its_firmware_for_both_architectures() {
        let m: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
        let files = m["files"].as_array().unwrap();
        for arch in ["arm64", "amd64"] {
            assert_eq!(manifest_sdk_version(MANIFEST, "QHY", "libqhyccd.so", arch).as_deref(), Some("26.07.28"));
            let lib = files.iter().find(|f| f["vendor"] == "QHY" && f["arch"] == arch && f["file"] == "libqhyccd.so").unwrap();
            assert_eq!(lib["asset"], format!("qhy-{arch}-libqhyccd.so"));
            let fw = files.iter().find(|f| f["vendor"] == "QHY" && f["arch"] == arch && f["file"] == "qhy-firmware.tar").unwrap_or_else(|| panic!("firmware for {arch}"));
            assert_eq!(fw["asset"], format!("qhy-{arch}-qhy-firmware.tar"));
            for f in [lib, fw] {
                let lic = f["licence"].as_str().unwrap();
                assert!(lic.contains("no licence") && lic.contains("2026-12-14") && lic.contains("ADR 0055"), "the licence field says what the situation is: {lic}");
            }
        }
        assert_eq!(manifest_sdk_version(MANIFEST, "QHY", "libqhyccd.so", "armhf"), None);
        assert_eq!(manifest_sdk_version(MANIFEST, "ToupTek", "libqhyccd.so", "arm64"), None, "vendor and file must both match");
    }

    #[test]
    fn the_qhy_info_names_a_version_without_loading_the_library() {
        let i = qhy_info();
        assert!(!i.loaded, "nothing in a unit test has opened libqhyccd");
        assert_eq!(i.version.as_deref(), Some("26.07.28"), "the packaged version is the fallback");
    }

    #[test]
    fn a_qhy_device_without_libqhyccd_is_said_once_with_the_install_steps() {
        let missing = SdkState::Failed("QHY SDK (libqhyccd) not found. The SkyCtl package ships it in /opt/skyctl/lib ... (libqhyccd.so: cannot open shared object file)".into());
        let p = qhy_problems(&[dev(QHY, "QHY5III585C"), dev(QHY, ""), dev(0x1d6b, "hub")], &missing);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].vendor.as_str(), p[0].kind.as_str(), p[0].product.as_str()), ("qhy", "QHY", "missing", "QHY5III585C"));
        assert!(p[0].text.contains("USB vendor 1618") && p[0].text.contains("not installed"), "{:?}", p[0]);
        for need in ["/opt/skyctl/lib", "ppa:mutlaqja/ppa", "libqhy", "SKYCTL_QHY_LIB", "install.sh", "systemctl restart"] {
            assert!(!cfg!(target_os = "linux") || p[0].detail.contains(need), "{need} in {:?}", p[0].detail);
        }
        // a library there that would not load says why
        let bad = SdkState::Failed("libqhyccd.so: wrong ELF class: ELFCLASS32".into());
        let p = qhy_problems(&[dev(QHY, "")], &bad);
        assert_eq!(p[0].kind, "cannot_load");
        assert!(p[0].detail.contains("wrong ELF class") && p[0].text.starts_with("A QHY camera (USB vendor 1618) is plugged in"));
        // no QHY device, or the library loaded: nothing
        assert!(qhy_problems(&[dev(ZWO, "ASI715MC")], &missing).is_empty());
        assert!(qhy_problems(&[dev(QHY, "QHY5III585C")], &SdkState::Loaded).is_empty());
    }

    #[test]
    fn the_toupcam_info_names_a_version_without_loading_the_library() {
        let i = toupcam_info();
        assert!(!i.loaded, "nothing in a unit test has opened libtoupcam");
        assert!(i.version.is_some(), "the packaged version is the fallback");
    }

    #[test]
    fn a_touptek_device_without_libtoupcam_is_said_once_for_the_camera_and_the_wheel_with_the_install_steps() {
        let missing = SdkState::Failed("ToupTek SDK (libtoupcam) not found. SkyCtl does not ship it ... (libtoupcam.so: cannot open shared object file)".into());
        let ok = SdkState::Loaded;
        // the camera and the EFW seen on a real bus (2026-12-11): one message, naming both
        let p = problems(&[dev(TOUPTEK, "USB2.0 Camera"), dev(TOUPTEK, "FILTERWHEEL  "), dev(0x1d6b, "hub")], &ok, &ok, &missing, &SdkState::Loaded);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].vendor.as_str(), p[0].kind.as_str()), ("toupcam", "ToupTek", "missing"));
        assert_eq!(p[0].product, "USB2.0 Camera, FILTERWHEEL");
        assert!(p[0].text.contains("ToupTek camera or filter wheel (USB vendor 0547") && p[0].text.contains("libtoupcam"), "{}", p[0].text);
        assert!(p[0].detail.contains("SKYCTL_TOUPCAM_LIB") && (!cfg!(target_os = "linux") || (p[0].detail.contains("ppa:mutlaqja/ppa") && p[0].detail.contains("99-toupcam.rules") && p[0].detail.contains("systemctl restart"))), "{}", p[0].detail);
        // the wheel alone is called a wheel
        assert!(problems(&[dev(TOUPTEK, "FILTERWHEEL")], &ok, &ok, &missing, &SdkState::Loaded)[0].text.starts_with("A ToupTek filter wheel"));
        // a library there that would not load says why
        let bad = SdkState::Failed("libtoupcam is missing Toupcam_EnumV2 (too old?)".into());
        let p = problems(&[dev(TOUPTEK, "USB2.0 Camera")], &ok, &ok, &bad, &SdkState::Loaded);
        assert_eq!(p[0].kind, "cannot_load");
        assert!(p[0].detail.contains("Toupcam_EnumV2"));
        // no ToupTek device, or the library loaded: nothing; a ZWO problem is still said beside it
        assert!(problems(&[dev(ZWO, "ASI715MC")], &ok, &ok, &missing, &SdkState::Loaded).is_empty());
        assert!(problems(&[dev(TOUPTEK, "USB2.0 Camera")], &ok, &ok, &ok, &SdkState::Loaded).is_empty());
        let zwo_missing = SdkState::Failed("ZWO ASI SDK (libASICamera2) not found".into());
        let both = problems(&[dev(ZWO, "ASI715MC"), dev(TOUPTEK, "USB2.0 Camera")], &zwo_missing, &ok, &missing, &SdkState::Loaded);
        assert_eq!(both.iter().map(|x| x.driver.as_str()).collect::<Vec<_>>(), vec!["asi", "toupcam"]);
    }

    #[test]
    fn a_player_one_filter_wheel_without_its_library_is_said_and_a_player_one_camera_is_not() {
        let ok = SdkState::Loaded;
        let missing = SdkState::Failed("Player One's filter wheel library (libPlayerOnePW.so) was not found (tried libPlayerOnePW.so: cannot open shared object file)".into());
        let wheel = UsbDevice { vendor: PLAYER_ONE, product_id: 0xf001, product: String::new(), no_driver: false };
        let p = problems(&[wheel.clone(), dev(0x1d6b, "hub")], &ok, &ok, &ok, &missing);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].vendor.as_str(), p[0].kind.as_str()), ("playerone", "Player One", "missing"));
        assert!(p[0].text.starts_with("A Player One filter wheel is plugged in") && p[0].detail.contains("SKYCTL_PLAYERONE_WHEEL_LIB") && (!cfg!(target_os = "linux") || p[0].detail.contains("/opt/skyctl/lib")), "{:?}", p[0]);
        // a camera of the same maker (its library is linked in): nothing
        assert!(problems(&[UsbDevice { vendor: PLAYER_ONE, product_id: 0x0001, product: "Poseidon-C Pro".into(), no_driver: false }], &ok, &ok, &ok, &missing).is_empty());
        // recognised by its name when the product id is not read
        assert_eq!(problems(&[UsbDevice { vendor: PLAYER_ONE, product_id: 0, product: "Phoenix Wheel".into(), no_driver: false }], &ok, &ok, &ok, &missing).len(), 1);
        // loaded: nothing; would not load: said differently
        assert!(problems(&[wheel.clone()], &ok, &ok, &ok, &ok).is_empty());
        let bad = SdkState::Failed("libPlayerOnePW.so: wrong ELF class".into());
        assert_eq!(problems(&[wheel], &ok, &ok, &ok, &bad)[0].kind, "cannot_load");
    }
}

/// Run on a Mac with `SKYCTL_MAC_LIBS` naming a folder that `scripts/fetch-macos-vendor-libs.py` filled
/// (`cargo test -p skyctl-server --features ... -- --ignored mac_libraries`): every maker's library loads through the driver's own loader, which
/// looks up every function the driver calls. Nothing is enumerated or opened.
#[cfg(all(test, target_os = "macos", feature = "asi", feature = "playerone", feature = "toupcam", feature = "qhy", feature = "svbony", feature = "efw", feature = "eaf", feature = "caa", feature = "playerone-wheel"))]
mod mac_libraries {
    #[test]
    #[ignore = "needs the vendor libraries beside the test binary"]
    fn mac_libraries_load_through_the_drivers() {
        let from = std::path::PathBuf::from(std::env::var_os("SKYCTL_MAC_LIBS").expect("SKYCTL_MAC_LIBS: the folder the fetch script filled"));
        // the drivers look beside the running binary: put the libraries there, as the app has them
        let dirs = skyctl_core::vendorlib::bundled_dirs();
        std::fs::create_dir_all(&dirs[0]).expect("a lib folder beside the test binary");
        for f in std::fs::read_dir(&from).expect("SKYCTL_MAC_LIBS").flatten().filter(|f| f.path().extension().is_some_and(|e| e == "dylib")) {
            std::fs::copy(f.path(), dirs[0].join(f.file_name())).expect("copying a library");
        }
        let results = [
            ("asi", skyctl_camera::asi::sdk_error()),
            ("playerone", skyctl_camera::playerone::sdk_error()),
            ("toupcam", skyctl_camera::toupcam::sdk_error()),
            ("qhy", skyctl_camera::qhy::sdk_error()),
            ("svbony", skyctl_camera::svbony::sdk_error()),
            ("efw", skyctl_filterwheel::efw::sdk_error()),
            ("playerone wheel", skyctl_filterwheel::playerone::sdk_error()),
            ("eaf", skyctl_focuser::eaf::sdk_error()),
            ("caa", skyctl_rotator::caa::sdk_error()),
        ];
        let old = skyctl_focuser::eaf::needs_newer_macos();
        for (name, error) in results {
            match name {
                // ZWO's EAF library is built for macOS 27: older Macs are told so instead
                "eaf" if old.is_some() => assert_eq!(error.map(|e| e.contains("macOS 27")), Some(true)),
                _ => assert_eq!(error, None, "{name}"),
            }
        }
        // and the bundled copies are the ones that loaded
        assert!(skyctl_camera::asi::sdk_status().path.is_some_and(|p| skyctl_core::vendorlib::is_bundled(&p, &dirs)));
    }
}
