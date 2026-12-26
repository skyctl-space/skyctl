//! Player One cameras on Windows and macOS, through the maker's library (`PlayerOneCamera.dll`, `libPlayerOneCamera.dylib`) loaded at run time (ADR 0094).
//!
//! Linux uses `playerone.rs`, over the `playerone-sdk` crate. That crate does not build for Windows, so this is a second path, written
//! from `PlayerOneCamera.h` of the SDK 3.11.0: it does what `playerone.rs` does, call for call (continuous mode, "is a picture ready"
//! before the transfer, the start position set around a change of size or binning). It is compiled on Windows and, for its tests against
//! a fake library, in test builds elsewhere. **It has never been run with a real camera.**

use libloading::Library;
use skyctl_core::camera::*;
use skyctl_core::{BayerPattern, Error, Frame, PixelFormat, Result};
use std::ffi::{c_char, c_int, c_long, c_uchar};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

const DRIVER: &str = "playerone";
const DLL: &str = if cfg!(windows) { "PlayerOneCamera.dll" } else { "libPlayerOneCamera.so" };
/// The system's names, tried after the override and the bundled copy (on a Mac `candidates` finds the bundled `.dylib` itself).
const SYSTEM: &[&str] = if cfg!(target_os = "macos") { &["libPlayerOneCamera.dylib", "libPlayerOneCamera.3.dylib"] } else { &[DLL] };

const OK: c_int = 0;
const FALSE: c_int = 0;
const TRUE: c_int = 1;
const RAW8: c_int = 0;
const RAW16: c_int = 1;

// POAConfig
const EXPOSURE: c_int = 0;
const GAIN: c_int = 1;
const TEMPERATURE: c_int = 3;
const OFFSET: c_int = 7;
const COOLER_POWER: c_int = 16;
const TARGET_TEMP: c_int = 17;
const COOLER: c_int = 18;

/// `POAConfigValue`: `long` is 4 bytes on Windows and 8 on macOS; the union is 8 bytes (the double) on every platform.
#[repr(C)]
#[derive(Clone, Copy)]
union Value {
    int: c_long,
    float: f64,
    boolean: c_int,
}

impl Value {
    fn zero() -> Value { Value { float: 0.0 } }
    fn int(v: i64) -> Value {
        let mut x = Value::zero();
        x.int = v as c_long;
        x
    }
}

/// `POACameraProperties`.
#[repr(C)]
struct Props {
    model: [c_char; 256],
    user_id: [c_char; 16],
    camera_id: c_int,
    max_width: c_int,
    max_height: c_int,
    bit_depth: c_int,
    is_color: c_int,
    has_st4: c_int,
    has_cooler: c_int,
    usb3: c_int,
    bayer: c_int,
    pixel_size: f64,
    serial: [c_char; 64],
    sensor: [c_char; 32],
    local_path: [c_char; 256],
    bins: [c_int; 8],
    formats: [c_int; 8],
    hard_bin: c_int,
    pid: c_int,
    reserved: [c_char; 248],
}

/// `POAConfigAttributes`.
#[repr(C)]
struct Attributes {
    auto: c_int,
    writable: c_int,
    readable: c_int,
    config: c_int,
    value_type: c_int,
    max: Value,
    min: Value,
    default: Value,
    name: [c_char; 64],
    description: [c_char; 128],
    reserved: [c_char; 64],
}

// The layouts the header gives, checked at compile time for whatever is being built.
const _: () = {
    use std::mem::{offset_of, size_of};
    assert!(size_of::<Value>() == 8);
    assert!(offset_of!(Props, camera_id) == 272);
    assert!(offset_of!(Props, pixel_size) == 312);
    assert!(offset_of!(Props, bins) == 672);
    assert!(size_of::<Props>() == 992);
    assert!(offset_of!(Attributes, max) == 24);
    assert!(size_of::<Attributes>() == 304);
};

type FnCount = unsafe extern "C" fn() -> c_int;
type FnProps = unsafe extern "C" fn(c_int, *mut Props) -> c_int;
type FnId = unsafe extern "C" fn(c_int) -> c_int;
type FnAttr = unsafe extern "C" fn(c_int, c_int, *mut Attributes) -> c_int;
type FnSet = unsafe extern "C" fn(c_int, c_int, Value, c_int) -> c_int;
type FnGet = unsafe extern "C" fn(c_int, c_int, *mut Value, *mut c_int) -> c_int;
type FnPair = unsafe extern "C" fn(c_int, *mut c_int, *mut c_int) -> c_int;
type FnTwo = unsafe extern "C" fn(c_int, c_int, c_int) -> c_int;
type FnOne = unsafe extern "C" fn(c_int, c_int) -> c_int;
type FnReady = unsafe extern "C" fn(c_int, *mut c_int) -> c_int;
type FnData = unsafe extern "C" fn(c_int, *mut c_uchar, c_long, c_int) -> c_int;
type FnErrorText = unsafe extern "C" fn(c_int) -> *const c_char;
type FnVersion = unsafe extern "C" fn() -> *const c_char;

struct Api {
    _lib: Library,
    version: Option<String>,
    path: String,
    count: FnCount,
    props: FnProps,
    open: FnId,
    init: FnId,
    close: FnId,
    attributes: FnAttr,
    set_config: FnSet,
    get_config: FnGet,
    get_start: FnPair,
    set_start: FnTwo,
    get_size: FnPair,
    set_size: FnTwo,
    set_bin: FnOne,
    set_format: FnOne,
    start: FnOne,
    stop: FnId,
    ready: FnReady,
    data: FnData,
    error_text: FnErrorText,
}

fn cstr(a: &[c_char]) -> String {
    let b: Vec<u8> = a.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
    String::from_utf8_lossy(&b).trim().to_string()
}

/// The text of a `const char*` the SDK returns (a static string), `None` for a null pointer or an empty one.
fn text(p: *const c_char) -> Option<String> {
    if p.is_null() {
        return None;
    }
    // SAFETY: a NUL-terminated static string of the SDK.
    Some(unsafe { std::ffi::CStr::from_ptr(p) }.to_string_lossy().trim().to_string()).filter(|s| !s.is_empty())
}

fn candidate_names(over: Option<String>) -> Vec<String> {
    skyctl_core::vendorlib::candidates(over.filter(|p| !p.trim().is_empty()), &skyctl_core::vendorlib::bundled_dirs(), &[DLL], SYSTEM)
}

impl Api {
    fn load_from(names: &[String]) -> std::result::Result<Api, String> {
        let mut tried = Vec::new();
        for n in names {
            // SAFETY: loading a vendor shared library runs its initialisers; that is the point.
            match unsafe { Library::new(n) } {
                Ok(l) => return Self::bind(l, n),
                Err(e) => tried.push((n.clone(), e.to_string())),
            }
        }
        if !cfg!(windows) {
            let all = tried.iter().map(|(n, e)| format!("{n}: {e}")).collect::<Vec<_>>().join("; ");
            return Err(format!("Player One's camera library (libPlayerOneCamera) was not found or did not load: set SKYCTL_PLAYERONE_LIB to it (tried {all})"));
        }
        Err(skyctl_core::vendorlib::windows_load_error("Player One's camera library", DLL, "Player One's camera SDK for Windows", "SKYCTL_PLAYERONE_LIB", None, &tried, |p| std::path::Path::new(p).is_file()))
    }

    fn bind(lib: Library, name: &str) -> std::result::Result<Api, String> {
        macro_rules! sym {
            ($n:literal, $t:ty) => {
                // SAFETY: the signatures are those of PlayerOneCamera.h.
                *unsafe { lib.get::<$t>(concat!($n, "\0").as_bytes()) }.map_err(|e| format!("Player One's camera library is missing {} (too old?): {e}", $n))?
            };
        }
        // SAFETY: `const char* POAGetSDKVersion()`.
        let version = unsafe { lib.get::<FnVersion>(b"POAGetSDKVersion\0") }.ok().and_then(|f| text(unsafe { f() }));
        Ok(Api {
            count: sym!("POAGetCameraCount", FnCount),
            props: sym!("POAGetCameraProperties", FnProps),
            open: sym!("POAOpenCamera", FnId),
            init: sym!("POAInitCamera", FnId),
            close: sym!("POACloseCamera", FnId),
            attributes: sym!("POAGetConfigAttributesByConfigID", FnAttr),
            set_config: sym!("POASetConfig", FnSet),
            get_config: sym!("POAGetConfig", FnGet),
            get_start: sym!("POAGetImageStartPos", FnPair),
            set_start: sym!("POASetImageStartPos", FnTwo),
            get_size: sym!("POAGetImageSize", FnPair),
            set_size: sym!("POASetImageSize", FnTwo),
            set_bin: sym!("POASetImageBin", FnOne),
            set_format: sym!("POASetImageFormat", FnOne),
            start: sym!("POAStartExposure", FnOne),
            stop: sym!("POAStopExposure", FnId),
            ready: sym!("POAImageReady", FnReady),
            data: sym!("POAGetImageData", FnData),
            error_text: sym!("POAGetErrorString", FnErrorText),
            version,
            path: name.to_string(),
            _lib: lib,
        })
    }

    fn check(&self, code: c_int) -> Result<()> {
        if code == OK {
            return Ok(());
        }
        // SAFETY: returns a static string for any code.
        let what = text(unsafe { (self.error_text)(code) }).unwrap_or_else(|| "unknown error".into());
        Err(Error::Camera(format!("Player One SDK: {what} ({code})")))
    }

    /// The cameras on the bus; one whose properties cannot be read is left out.
    fn list(&self) -> Vec<Props> {
        // SAFETY: no arguments; then one out-parameter of the layout checked above (all zero is a valid value of it).
        let n = unsafe { (self.count)() }.clamp(0, 64);
        (0..n)
            .filter_map(|i| {
                let mut p: Props = unsafe { std::mem::zeroed() };
                (unsafe { (self.props)(i, &mut p) } == OK).then_some(p)
            })
            .collect()
    }

    fn pair(&self, f: FnPair, id: c_int) -> Result<(u32, u32)> {
        let (mut a, mut b) = (0, 0);
        // SAFETY: two int out-parameters.
        self.check(unsafe { f(id, &mut a, &mut b) })?;
        Ok((a.max(0) as u32, b.max(0) as u32))
    }

    fn get(&self, id: c_int, config: c_int) -> Result<Value> {
        let (mut v, mut auto) = (Value::zero(), FALSE);
        // SAFETY: out-parameters of the types of the header.
        self.check(unsafe { (self.get_config)(id, config, &mut v, &mut auto) })?;
        Ok(v)
    }

    /// An integer setting.
    fn int(&self, id: c_int, config: c_int) -> Result<i64> {
        // SAFETY: every bit pattern is an integer, and the setting is an integer one.
        Ok(unsafe { self.get(id, config)?.int } as i64)
    }

    fn set(&self, id: c_int, config: c_int, v: Value) -> Result<()> {
        // SAFETY: the union passed by value, as the header declares.
        self.check(unsafe { (self.set_config)(id, config, v, FALSE) })
    }

    /// `(min, max, writable)` of an integer setting.
    fn range(&self, id: c_int, config: c_int) -> Result<(i64, i64, bool)> {
        // SAFETY: all zero is a valid value of the plain struct.
        let mut a: Attributes = unsafe { std::mem::zeroed() };
        self.check(unsafe { (self.attributes)(id, config, &mut a) })?;
        Ok((unsafe { a.min.int } as i64, unsafe { a.max.int } as i64, a.writable == TRUE))
    }
}

/// The library, loaded once for the whole process.
fn api() -> &'static std::result::Result<Arc<Api>, String> {
    static API: OnceLock<std::result::Result<Arc<Api>, String>> = OnceLock::new();
    API.get_or_init(|| {
        Api::load_from(&candidate_names(std::env::var("SKYCTL_PLAYERONE_LIB").ok())).map(|a| {
            log::info!("Player One camera SDK {} loaded from {}{}", a.version.as_deref().unwrap_or("(version unknown)"), a.path, skyctl_core::vendorlib::origin_note(&a.path));
            Arc::new(a)
        })
    })
}

/// What the self-test says about the library.
pub struct SdkStatus {
    pub version: Option<String>,
    pub path: Option<String>,
    pub error: Option<String>,
}

pub fn sdk_status() -> SdkStatus {
    match api() {
        Ok(a) => SdkStatus { version: a.version.clone(), path: Some(a.path.clone()), error: None },
        Err(e) => SdkStatus { version: None, path: None, error: Some(e.clone()) },
    }
}

/// Why the library could not be loaded, or `None` when it was. Loads it.
pub fn sdk_error() -> Option<String> { api().as_ref().err().cloned() }

pub struct PlayerOneDriver;

impl CameraDriver for PlayerOneDriver {
    fn name(&self) -> &'static str { DRIVER }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        match api() {
            Ok(a) => Ok(infos(&a.list())),
            Err(e) => {
                // not an error for people without a Player One camera: say it once, list nothing
                static WARNED: OnceLock<()> = OnceLock::new();
                WARNED.get_or_init(|| log::warn!("Player One driver disabled: {e}"));
                Ok(vec![])
            }
        }
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let a = api().as_ref().map_err(|e| Error::Camera(e.clone()))?;
        open_with(a.clone(), id)
    }
}

fn infos(list: &[Props]) -> Vec<CameraInfo> {
    list.iter()
        .map(|p| {
            let model = cstr(&p.model);
            let same = list.iter().filter(|o| cstr(&o.model) == model).count();
            CameraInfo { driver: DRIVER.into(), id: p.camera_id.to_string(), name: crate::display_name(&model, &cstr(&p.serial), same) }
        })
        .collect()
}

fn open_with(api: Arc<Api>, id: &str) -> Result<Box<dyn Camera>> {
    let want: c_int = id.parse().map_err(|_| Error::Invalid(format!("camera id {id}")))?;
    let list = api.list();
    let at = list.iter().position(|p| p.camera_id == want).ok_or_else(|| Error::NotFound(format!("Player One camera {id}")))?;
    let info = infos(&list).swap_remove(at);
    let p = &list[at];
    // SAFETY (here and below): calls with the camera's id, as the header declares them.
    api.check(unsafe { (api.open)(want) })?;
    let mut cam = PoaCam {
        id: want,
        info,
        max: (p.max_width.max(0) as u32, p.max_height.max(0) as u32),
        color: p.is_color == TRUE,
        bayer: p.bayer,
        bins: p.bins.iter().take_while(|b| **b > 0).map(|b| *b as u32).collect(),
        pixel_um: p.pixel_size,
        format: RAW16,
        streaming: false,
        bin: 1,
        target_range: None,
        api: api.clone(),
    };
    // from here on a failure drops `cam`, which closes the camera
    api.check(unsafe { (api.init)(want) })?;
    api.check(unsafe { (api.set_size)(want, cam.max.0 as c_int, cam.max.1 as c_int) })?;
    api.check(unsafe { (api.set_format)(want, RAW16) })?;
    if p.has_cooler == TRUE {
        cam.target_range = api.range(want, TARGET_TEMP).ok().filter(|r| r.2).map(|r| (r.0, r.1));
    }
    Ok(Box::new(cam))
}

struct PoaCam {
    api: Arc<Api>,
    id: c_int,
    info: CameraInfo,
    max: (u32, u32),
    color: bool,
    bayer: c_int,
    bins: Vec<u32>,
    pixel_um: f64,
    format: c_int,
    /// True while the camera is in continuous exposure mode.
    streaming: bool,
    bin: u32,
    /// The target temperature range of a cooled camera (`None`: no cooler).
    target_range: Option<(i64, i64)>,
}

impl PoaCam {
    fn stop_stream(&mut self) {
        if self.streaming {
            // SAFETY: the camera's id.
            unsafe { (self.api.stop)(self.id) };
            self.streaming = false;
        }
    }

    fn size(&self) -> Result<(u32, u32)> { self.api.pair(self.api.get_size, self.id) }

    fn start_at(&self, x: u32, y: u32) -> Result<()> {
        // SAFETY: the camera's id and two ints.
        self.api.check(unsafe { (self.api.set_start)(self.id, x as c_int, y as c_int) })
    }

    fn resize(&self, w: u32, h: u32) -> Result<()> {
        // SAFETY: the camera's id and two ints.
        self.api.check(unsafe { (self.api.set_size)(self.id, w as c_int, h as c_int) })
    }
}

impl Drop for PoaCam {
    fn drop(&mut self) {
        // The SDK requires stopping a running exposure before closing the camera.
        self.stop_stream();
        // SAFETY: the camera's id; a camera that is gone answers with an error, which there is nobody to tell.
        unsafe { (self.api.close)(self.id) };
    }
}

impl Camera for PoaCam {
    fn info(&self) -> CameraInfo { self.info.clone() }

    fn halt_stream(&mut self) { self.stop_stream() }

    fn bayer(&self) -> Option<BayerPattern> {
        // a binned colour frame keeps its pattern (see playerone.rs, issue #224)
        if !self.color {
            return None;
        }
        match self.bayer {
            0 => Some(BayerPattern::Rggb),
            1 => Some(BayerPattern::Bggr),
            2 => Some(BayerPattern::Grbg),
            3 => Some(BayerPattern::Gbrg),
            _ => None,
        }
    }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let d = |id: &str, label: &str, config: c_int, unit: Option<&str>, log| -> Result<ControlDesc> {
            let (min, max, _) = self.api.range(self.id, config)?;
            Ok(ControlDesc { id: id.into(), label: label.into(), min: min as f64, max: max as f64, step: 1.0, value: self.api.int(self.id, config)? as f64, unit: unit.map(String::from), log })
        };
        Ok(vec![
            d(CTRL_EXPOSURE_US, "Exposure", EXPOSURE, Some("µs"), true)?,
            d(CTRL_GAIN, "Gain", GAIN, None, false)?,
            d(CTRL_OFFSET, "Offset", OFFSET, None, false)?,
            ControlDesc { id: CTRL_HIGH_BIT_DEPTH.into(), label: "16-bit output".into(), min: 0.0, max: 1.0, step: 1.0, value: (self.format == RAW16) as i64 as f64, unit: None, log: false },
        ])
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        self.stop_stream(); // settings are applied with the exposure stopped; capture() restarts it
        let v = Value::int(value.round() as i64);
        match id {
            CTRL_EXPOSURE_US => self.api.set(self.id, EXPOSURE, v),
            CTRL_GAIN => self.api.set(self.id, GAIN, v),
            CTRL_OFFSET => self.api.set(self.id, OFFSET, v),
            CTRL_HIGH_BIT_DEPTH => {
                let f = if value >= 0.5 { RAW16 } else { RAW8 };
                // SAFETY: the camera's id and a POAImgFormat.
                self.api.check(unsafe { (self.api.set_format)(self.id, f) })?;
                self.format = f;
                Ok(())
            }
            _ => Err(Error::Invalid(format!("unknown control {id}"))),
        }
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        let (w, h) = self.size()?;
        let (pf, bpp) = if self.format == RAW16 { (PixelFormat::Mono16, 2) } else { (PixelFormat::Mono8, 1) };
        if !self.streaming {
            // SAFETY: the camera's id and a POABool (false: continuous).
            self.api.check(unsafe { (self.api.start)(self.id, FALSE) })?;
            self.streaming = true;
        }
        // ask whether a picture is ready instead of making the SDK wait (see playerone.rs)
        let deadline = Instant::now() + timeout;
        loop {
            let mut ready = FALSE;
            // SAFETY: one POABool out-parameter.
            let code = unsafe { (self.api.ready)(self.id, &mut ready) };
            if let Err(e) = self.api.check(code) {
                self.stop_stream(); // re-arm on the next call
                return Err(e);
            }
            if ready == TRUE {
                break;
            }
            // the exposure is still running (a long one outlasts the wait): not a failure, the camera keeps exposing
            if Instant::now() >= deadline {
                return Err(Error::Timeout);
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut buf = vec![0u8; w as usize * h as usize * bpp];
        let len = c_long::try_from(buf.len()).map_err(|_| Error::Camera("Player One: the picture is too large for the SDK".into()))?;
        // SAFETY: the buffer and its length.
        let code = unsafe { (self.api.data)(self.id, buf.as_mut_ptr(), len, 10_000) };
        if let Err(e) = self.api.check(code) {
            self.stop_stream();
            return Err(e);
        }
        Ok(Frame::new(w, h, pf, buf))
    }

    fn temperature_c(&mut self) -> Option<f64> {
        // SAFETY: the temperature is a float setting.
        self.api.get(self.id, TEMPERATURE).ok().map(|v| unsafe { v.float })
    }

    fn cooler(&mut self) -> Option<CoolerStatus> {
        let (min, max) = self.target_range?;
        Some(CoolerStatus {
            // SAFETY: the cooler switch is a POABool setting.
            on: self.api.get(self.id, COOLER).map(|v| unsafe { v.boolean } == TRUE).unwrap_or(false),
            target_c: self.api.int(self.id, TARGET_TEMP).ok().map(|v| v as f64),
            target_min_c: Some(min as f64),
            target_max_c: Some(max as f64),
            power_pct: self.api.int(self.id, COOLER_POWER).ok().map(|v| v as f64),
            fan: None,
            heater: None,
        })
    }

    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        let (min, max) = self.target_range.ok_or_else(|| Error::Unsupported("cooler on this camera".into()))?;
        if req.fan.is_some() || req.heater.is_some() {
            return Err(Error::Unsupported("fan and heater switches on this camera".into()));
        }
        // the target first, so a cooler switched on does not first chase an old target
        if let Some(t) = req.target_c {
            self.api.set(self.id, TARGET_TEMP, Value::int((t.round() as i64).clamp(min, max)))?;
        }
        if let Some(on) = req.on {
            let mut v = Value::zero();
            v.boolean = on as c_int;
            self.api.set(self.id, COOLER, v)?;
        }
        Ok(())
    }

    fn sensor_size(&self) -> Option<(u32, u32)> { Some(self.max) }

    fn roi_limits(&self) -> RoiLimits { let b = self.bin.max(1); RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 4 * b, step_h: 4 * b, min_w: 64 * b, min_h: 64 * b } }

    fn binning_modes(&self) -> Vec<u32> { if self.bins.is_empty() { vec![1] } else { self.bins.clone() } }

    fn binning(&self) -> u32 { self.bin }

    fn set_binning(&mut self, bin: u32) -> Result<()> {
        if !self.binning_modes().contains(&bin) {
            return Err(Error::Invalid(format!("binning {bin} is not available on this camera (it takes {:?})", self.binning_modes())));
        }
        self.stop_stream();
        self.start_at(0, 0)?;
        // SAFETY: the camera's id and an int.
        self.api.check(unsafe { (self.api.set_bin)(self.id, bin as c_int) })?;
        self.resize(self.max.0 / bin / 4 * 4, self.max.1 / bin / 4 * 4)?; // both on the same step: a square sensor stays square
        self.start_at(0, 0)?;
        self.bin = bin;
        Ok(())
    }

    /// In sensor pixels, whatever the binning (the SDK's own numbers are binned pixels).
    fn roi(&self) -> Option<skyctl_core::Roi> {
        let (w, h) = self.size().ok()?;
        let (x, y) = self.api.pair(self.api.get_start, self.id).ok()?;
        let b = self.bin.max(1);
        Some(skyctl_core::Roi { x: x * b, y: y * b, width: w * b, height: h * b })
    }

    fn set_roi(&mut self, roi: skyctl_core::Roi) -> Result<()> {
        // the SDK wants width a multiple of 4, height of 2, and the window inside the sensor
        let b = self.bin.max(1);
        let (w, h) = (roi.width / b / 4 * 4, roi.height / b / 2 * 2);
        let (x, y) = (roi.x / b / 2 * 2, roi.y / b / 2 * 2);
        if w == 0 || h == 0 || (x + w) * b > self.max.0 || (y + h) * b > self.max.1 {
            return Err(Error::Invalid("region outside the sensor".into()));
        }
        self.stop_stream();
        // growing: the start position first would be out of range for the old size, so go through the origin
        self.start_at(0, 0)?;
        self.resize(w, h)?;
        self.start_at(x, y)
    }

    fn pixel_size_um(&self) -> Option<f64> { (self.pixel_um > 0.0).then_some(self.pixel_um) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};

    fn build_fake() -> PathBuf {
        let out = std::env::temp_dir().join(format!("skyctl-fakepoa-{}", std::process::id()));
        std::fs::create_dir_all(&out).unwrap();
        let so = out.join(format!("fakeplayerone.{}", std::env::consts::DLL_EXTENSION));
        let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fake_playerone/lib.rs");
        let rustc = std::env::var("RUSTC").unwrap_or_else(|_| "rustc".into());
        let st = std::process::Command::new(rustc).args(["--crate-type", "cdylib", "--edition", "2021", "-O", "--crate-name", "fakeplayerone", "-o"]).arg(&so).arg(&src).status().expect("rustc runs");
        assert!(st.success(), "the fake PlayerOneCamera builds");
        so
    }

    /// The whole driver against a FAKE library (a cdylib built here), so the real loader, the hand-written signatures, the struct layouts
    /// and the call order are exercised. It checks the code against our reading of PlayerOneCamera.h, not against Player One's library.
    #[test]
    fn the_runtime_loaded_driver_against_the_fake_library() {
        let so = build_fake();
        let api = Arc::new(Api::load_from(&[so.to_string_lossy().into_owned()]).expect("loads"));
        assert_eq!(api.version.as_deref(), Some("9.9.9"));
        let list = infos(&api.list());
        assert_eq!(list.iter().map(|c| (c.id.as_str(), c.name.as_str())).collect::<Vec<_>>(), [("7", "Fake-C Pro")]);
        let mut cam = open_with(api.clone(), "7").unwrap();
        assert_eq!(cam.sensor_size(), Some((640, 480)));
        assert_eq!(cam.bayer(), Some(BayerPattern::Grbg));
        assert_eq!(cam.binning_modes(), [1, 2]);
        assert_eq!(cam.pixel_size_um(), Some(2.9));
        cam.set_control(CTRL_EXPOSURE_US, 12_345.0).unwrap();
        cam.set_control(CTRL_GAIN, 120.0).unwrap();
        let c = cam.controls().unwrap();
        assert_eq!((c[0].min, c[0].max, c[0].value), (10.0, 2_000_000_000.0, 12_345.0));
        assert_eq!(c[1].value, 120.0);
        let f = cam.capture(Duration::from_secs(5)).unwrap();
        assert_eq!((f.width, f.height, f.data.len()), (640, 480, 640 * 480 * 2));
        assert!(f.data.iter().all(|b| *b == 0x5a), "the library's bytes arrive");
        cam.set_control(CTRL_HIGH_BIT_DEPTH, 0.0).unwrap();
        assert_eq!(cam.capture(Duration::from_secs(5)).unwrap().data.len(), 640 * 480);
        cam.set_roi(skyctl_core::Roi { x: 100, y: 50, width: 320, height: 240 }).unwrap();
        assert_eq!(cam.roi().unwrap(), skyctl_core::Roi { x: 100, y: 50, width: 320, height: 240 });
        cam.set_binning(2).unwrap();
        assert_eq!(cam.roi().unwrap(), skyctl_core::Roi { x: 0, y: 0, width: 640, height: 480 });
        assert!(cam.set_binning(3).is_err());
        assert_eq!(cam.temperature_c(), Some(-4.5));
        cam.set_cooler(&CoolerRequest { on: Some(true), target_c: Some(-99.0), fan: None, heater: None }).unwrap();
        let k = cam.cooler().unwrap();
        assert_eq!((k.on, k.target_c, k.target_min_c, k.power_pct), (true, Some(-50.0), Some(-50.0), Some(37.0)));
        // a camera pulled from the bus: an error with the SDK's words, not a panic
        cam.set_control(CTRL_EXPOSURE_US, 666.0).unwrap(); // the fake's "unplug"
        let e = cam.capture(Duration::from_secs(5)).unwrap_err().to_string();
        assert!(e.contains("Player One SDK: device not found (6)"), "{e}");
        drop(cam);
        assert!(matches!(open_with(api, "8"), Err(Error::NotFound(_))));
    }

    #[test]
    fn a_missing_library_is_said() {
        let e = Api::load_from(&["no-such-playerone-library".into()]).err().unwrap();
        assert!(e.contains("was not found") && e.contains("SKYCTL_PLAYERONE_LIB"), "{e}");
    }
}
