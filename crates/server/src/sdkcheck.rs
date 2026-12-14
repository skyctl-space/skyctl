//! A camera that is plugged in but cannot be used because its vendor library is not installed: said in the status (so in the status bar), not only in a log.
//!
//! The libraries are loaded at run time (ADR 0014) and ship with the package in /opt/rustflare/lib (ADR 0043), so a build or machine without them (a developer build, an unsupported architecture) simply lists no ZWO camera, and a person with a camera on the bus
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
    /// `missing` (no library found) or `cannot_load` (a library is there and could not be loaded).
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
}

/// Every USB device below `dir` (`/sys/bus/usb/devices`): its vendor id and product string. Interfaces (`1-2:1.0`) have no `idVendor` and are skipped.
pub fn usb_devices(dir: &Path) -> Vec<UsbDevice> {
    let mut out = vec![];
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        let Some(vendor) = std::fs::read_to_string(p.join("idVendor")).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()) else { continue };
        let product = std::fs::read_to_string(p.join("product")).map(|s| s.trim().to_string()).unwrap_or_default();
        let product_id = std::fs::read_to_string(p.join("idProduct")).ok().and_then(|v| u16::from_str_radix(v.trim(), 16).ok()).unwrap_or(0);
        out.push(UsbDevice { vendor, product_id, product });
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

const STEPS: &str = "RustFlare's package ships ZWO's libraries in /opt/rustflare/lib, so this build has none for this computer or they were removed: reinstall the package (sudo apt install --reinstall rustflare) from the project's releases, or, for a developer build, install the package libasi, which is in a section of the archive that is off by default (Ubuntu: multiverse, Debian: non-free). \
Ubuntu: sudo apt install software-properties-common && sudo add-apt-repository multiverse && sudo apt update && sudo apt install libasi. \
Debian 12: sudo sed -i -E '/^deb /{/non-free( |$)/!s/$/ non-free/}' /etc/apt/sources.list && sudo apt update && sudo apt install libasi. \
Debian 13: sudo sed -i 's/^Components: .*/Components: main contrib non-free non-free-firmware/' /etc/apt/sources.list.d/debian.sources && sudo apt update && sudo apt install libasi. \
Or set RUSTFLARE_ASI_LIB (RUSTFLARE_EFW_LIB) to ZWO's library. Then: sudo systemctl restart rustflare. (An old copy of the SDK put in /usr/lib by hand is not used first any more, but a copy named by RUSTFLARE_ASI_LIB is: unset it if it is too old for a recent camera.)";

/// USB vendor id 0547. ToupTek's cameras and EFW use it (a 290M answers `0547:1368` "USB2.0 Camera", the EFW `0547:bf10` "FILTERWHEEL", both
/// made by "TT"), but it was first Anchor Chips', now Cypress's: a Cypress EZ-USB development board has it too, which is why the message says
/// "a ToupTek device (USB vendor 0547)" and names what it saw rather than asserting a camera.
pub(crate) const TOUPTEK: u16 = 0x0547;

/// How to get libtoupcam when the package's own copy is not there. The package ships it (ToupTek support allowed it, 2026-12-14: ADR 0043, addendum), so a package for
/// this computer has it and this build lacks it (built without it, another CPU architecture, removed).
const TOUPTEK_STEPS: &str = "RustFlare's package ships ToupTek's library in /opt/rustflare/lib, so this build has none for this computer or it was removed: reinstall the package (sudo apt install --reinstall rustflare) from the project's releases. \
Or on Ubuntu: install the package libtoupcam of the INDI drivers: sudo apt install software-properties-common && sudo add-apt-repository ppa:mutlaqja/ppa && sudo apt update && sudo apt install libtoupcam. \
Debian, Raspberry Pi OS or any other system: download ToupTek's SDK (toupcamsdk, from touptek-astro.com), copy its libtoupcam.so for this computer (linux/x64, or linux/arm64 on a Raspberry Pi) to /usr/local/lib and run sudo ldconfig, and install the udev rule that comes with it (99-toupcam.rules, in /etc/udev/rules.d); or leave the file where it is and name it in the service: sudo systemctl edit rustflare, then add [Service] and Environment=RUSTFLARE_TOUPCAM_LIB=/full/path/libtoupcam.so. \
Then: sudo systemctl restart rustflare.";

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

const POA_STEPS: &str = "RustFlare's package ships Player One's filter wheel library in /opt/rustflare/lib, so this build has none for this computer or it was removed: reinstall the package (sudo apt install --reinstall rustflare) from the project's releases. Or download Player One's filter wheel SDK (player-one-astronomy.com, Software, SDK), copy lib/x64 (lib/arm64 on a Raspberry Pi) libPlayerOnePW.so.1.2.3 to /usr/local/lib as libPlayerOnePW.so and run sudo ldconfig, or set RUSTFLARE_PLAYERONE_WHEEL_LIB to the file (sudo systemctl edit rustflare, then [Service] and Environment=RUSTFLARE_PLAYERONE_WHEEL_LIB=/full/path/libPlayerOnePW.so). Then: sudo systemctl restart rustflare.";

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
            ("cannot_load", format!("{what} is plugged in, but the ZWO SDK would not load"), format!("{what} is on the USB bus, but the ZWO camera library (libASICamera2) could not be loaded: {why}. A library for another architecture, a missing dependency (libusb-1.0-0, libstdc++6) or a copy named by RUSTFLARE_ASI_LIB that is too old for the app or the camera are the usual reasons. {STEPS}"))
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

/// The state of the ZWO SDK (this process tries to load it once and keeps the answer).
#[cfg(feature = "asi")]
fn zwo_state() -> SdkState {
    match rustflare_camera::asi::sdk_error() {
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
    match rustflare_filterwheel::efw::sdk_error() {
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
    match rustflare_filterwheel::playerone::sdk_error() {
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
    match rustflare_camera::toupcam::sdk_error() {
        None => SdkState::Loaded,
        Some(e) => SdkState::Failed(e),
    }
}

/// Without the `toupcam` feature the app has no ToupTek driver: nothing to say.
#[cfg(not(feature = "toupcam"))]
fn toup_state() -> SdkState {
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
    /// True when the library in use is the copy that ships with RustFlare, or, before it is loaded, when that copy is installed.
    pub bundled: bool,
}

/// The manifest of the vendor libraries, compiled in so the About block can name the packaged ToupTek version without a file to read at run time.
const MANIFEST: &str = include_str!("../../../vendor/sdk-manifest.json");

/// The ToupTek SDK version the manifest lists for `arch` (`arm64` or `amd64`).
pub fn manifest_toupcam_version(manifest: &str, arch: &str) -> Option<String> {
    let m: serde_json::Value = serde_json::from_str(manifest).ok()?;
    m["files"].as_array()?.iter()
        .find(|f| f["vendor"] == "ToupTek" && f["arch"] == arch && f["file"] == "libtoupcam.so" && f["packaged"].as_bool().unwrap_or(true))
        .and_then(|f| f["sdk_version"].as_str().map(String::from))
}

/// What this machine's build would package: `arm64` on aarch64, `amd64` on x86-64.
fn this_arch() -> &'static str { if cfg!(target_arch = "aarch64") { "arm64" } else { "amd64" } }

/// The state of the ToupTek SDK for the status. Never loads the library (only looks at what has been loaded).
pub fn toupcam_info() -> ToupSdkInfo {
    let packaged = || manifest_toupcam_version(MANIFEST, this_arch());
    #[cfg(feature = "toupcam")]
    if let Some(st) = rustflare_camera::toupcam::sdk_status_if_loaded() {
        if let (None, Some(p)) = (&st.error, &st.path) {
            return ToupSdkInfo { version: st.version.clone().or_else(packaged), loaded: true, bundled: rustflare_core::vendorlib::is_bundled(p, &rustflare_core::vendorlib::bundled_dirs()) };
        }
    }
    let bundled = rustflare_core::vendorlib::bundled_dirs().iter().any(|d| d.join("libtoupcam.so").is_file());
    ToupSdkInfo { version: packaged(), loaded: false, bundled }
}

/// Starts the thread that looks at the bus every 5 s and returns what it publishes.
pub fn spawn() -> Arc<Mutex<Vec<SdkProblem>>> {
    let shared: Arc<Mutex<Vec<SdkProblem>>> = Arc::new(Mutex::new(vec![]));
    let out = shared.clone();
    let _ = std::thread::Builder::new().name("sdkcheck".into()).spawn(move || loop {
        let dir = Path::new("/sys/bus/usb/devices");
        if dir.is_dir() {
            let found = problems(&usb_devices(dir), &zwo_state(), &efw_state(), &toup_state(), &poa_wheel_state());
            if let Ok(mut g) = out.lock() {
                if *g != found {
                    *g = found;
                }
            }
        }
        std::thread::sleep(Duration::from_secs(5));
    });
    shared
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dev(vendor: u16, product: &str) -> UsbDevice {
        UsbDevice { vendor, product_id: 0, product: product.into() }
    }

    #[test]
    fn a_zwo_camera_without_its_library_is_said_and_without_a_zwo_camera_nothing_is() {
        let missing = SdkState::Failed("ZWO ASI SDK (libASICamera2) not found. Install the package `libasi` ...".into());
        let p = zwo_problems(&[dev(0x1d6b, "xHCI Host Controller"), dev(ZWO, "ASI715MC")], &missing, &SdkState::Loaded);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].kind.as_str(), p[0].product.as_str()), ("asi", "missing", "ASI715MC"));
        assert!(p[0].text.contains("ASI715MC") && p[0].detail.contains("/opt/rustflare/lib") && p[0].detail.contains("multiverse") && p[0].detail.contains("non-free") && p[0].detail.contains("systemctl restart"), "{:?}", p[0]);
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
        assert!(p[0].text.contains("filter wheel") && p[0].detail.contains("libEFWFilter") && p[0].detail.contains("multiverse"), "{:?}", p[0]);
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
        assert_eq!(found, vec![UsbDevice { vendor: 0x03c3, product_id: 0x0715, product: "ASI715MC".into() }, dev(0x1d6b, "")]);
        let _ = std::fs::remove_dir_all(&d);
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
    fn the_toupcam_info_names_a_version_without_loading_the_library() {
        let i = toupcam_info();
        assert!(!i.loaded, "nothing in a unit test has opened libtoupcam");
        assert!(i.version.is_some(), "the packaged version is the fallback");
    }

    #[test]
    fn a_touptek_device_without_libtoupcam_is_said_once_for_the_camera_and_the_wheel_with_the_install_steps() {
        let missing = SdkState::Failed("ToupTek SDK (libtoupcam) not found. RustFlare does not ship it ... (libtoupcam.so: cannot open shared object file)".into());
        let ok = SdkState::Loaded;
        // the camera and the EFW seen on a real bus (2026-12-11): one message, naming both
        let p = problems(&[dev(TOUPTEK, "USB2.0 Camera"), dev(TOUPTEK, "FILTERWHEEL  "), dev(0x1d6b, "hub")], &ok, &ok, &missing, &SdkState::Loaded);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].vendor.as_str(), p[0].kind.as_str()), ("toupcam", "ToupTek", "missing"));
        assert_eq!(p[0].product, "USB2.0 Camera, FILTERWHEEL");
        assert!(p[0].text.contains("ToupTek camera or filter wheel (USB vendor 0547") && p[0].text.contains("libtoupcam"), "{}", p[0].text);
        assert!(p[0].detail.contains("ppa:mutlaqja/ppa") && p[0].detail.contains("RUSTFLARE_TOUPCAM_LIB") && p[0].detail.contains("99-toupcam.rules") && p[0].detail.contains("systemctl restart"), "{}", p[0].detail);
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
        let wheel = UsbDevice { vendor: PLAYER_ONE, product_id: 0xf001, product: String::new() };
        let p = problems(&[wheel.clone(), dev(0x1d6b, "hub")], &ok, &ok, &ok, &missing);
        assert_eq!(p.len(), 1);
        assert_eq!((p[0].driver.as_str(), p[0].vendor.as_str(), p[0].kind.as_str()), ("playerone", "Player One", "missing"));
        assert!(p[0].text.starts_with("A Player One filter wheel is plugged in") && p[0].detail.contains("RUSTFLARE_PLAYERONE_WHEEL_LIB") && p[0].detail.contains("/opt/rustflare/lib"), "{:?}", p[0]);
        // a camera of the same maker (its library is linked in): nothing
        assert!(problems(&[UsbDevice { vendor: PLAYER_ONE, product_id: 0x0001, product: "Poseidon-C Pro".into() }], &ok, &ok, &ok, &missing).is_empty());
        // recognised by its name when the product id is not read
        assert_eq!(problems(&[UsbDevice { vendor: PLAYER_ONE, product_id: 0, product: "Phoenix Wheel".into() }], &ok, &ok, &ok, &missing).len(), 1);
        // loaded: nothing; would not load: said differently
        assert!(problems(&[wheel.clone()], &ok, &ok, &ok, &ok).is_empty());
        let bad = SdkState::Failed("libPlayerOnePW.so: wrong ELF class".into());
        assert_eq!(problems(&[wheel], &ok, &ok, &ok, &bad)[0].kind, "cannot_load");
    }
}
