//! Player One cameras through the vendor SDK (`libPlayerOneCamera`), wrapped by
//! the `playerone-sdk` crate. These cameras are *not* V4L2/UVC devices (ADR 0006).
//!
//! Capture uses the SDK's continuous (video) mode: the exposure is armed once and the camera free-runs,
//! and each `capture` just fetches the next frame. The wrapper's one-shot `capture()` re-arms the camera
//! for every frame, which on the Apollo-M MINI capped it at ~8 fps regardless of exposure time.
//! Changing a setting stops the stream first; the next `capture` restarts it.
//!
//! Verified on real hardware: enumeration, opening, controls (an Apollo-M MINI on a Raspberry Pi 5).

use playerone_sdk::{Camera as PoaCamera, ImageFormat};
use crate::sdkguard::{guard, guard_opt};
use std::mem::ManuallyDrop;
use std::time::Duration;
use rustflare_core::camera::*;
use rustflare_core::{Error, Frame, PixelFormat, Result};

pub struct PlayerOneDriver;

fn err<E: std::fmt::Display>(e: E) -> Error { Error::Camera(e.to_string()) }

impl CameraDriver for PlayerOneDriver {
    fn name(&self) -> &'static str { "playerone" }

    fn enumerate(&self) -> Result<Vec<CameraInfo>> {
        guard(|| {
        let all = PoaCamera::all_cameras();
        Ok(all
            .iter()
            .map(|c| {
                let p = c.properties();
                let same = all.iter().filter(|o| o.properties().camera_model_name == p.camera_model_name).count();
                CameraInfo {
                    driver: "playerone".into(),
                    id: c.camera_id().to_string(),
                    name: crate::display_name(&p.camera_model_name, &p.serial_number, same),
                }
            })
            .collect())
        })
    }

    fn open(&self, id: &str) -> Result<Box<dyn Camera>> {
        let want: i32 = id.parse().map_err(|_| Error::Invalid(format!("camera id {id}")))?;
        guard(|| open_camera(want, id))
    }
}

fn open_camera(want: i32, id: &str) -> Result<Box<dyn Camera>> {
        let desc = PoaCamera::all_cameras()
            .into_iter()
            .find(|c| c.camera_id() == want)
            .ok_or_else(|| Error::NotFound(format!("Player One camera {id}")))?;
        let mut cam = desc.open().map_err(err)?;
        let (w, h) = (cam.properties().max_width, cam.properties().max_height);
        cam.set_image_size(w, h).map_err(err)?;
        cam.set_image_format(ImageFormat::RAW16).map_err(err)?;
        // the bounds query is slow, so ask once: a cooled camera lists a writable target temperature
        let target_range = if cam.properties().is_has_cooler { cam.config_bounds().target_temperature.map(|b| (b.min, b.max)) } else { None };
        Ok(Box::new(PoaCam { cam: ManuallyDrop::new(cam), format: ImageFormat::RAW16, streaming: false, bin: 1, target_range }))
}

struct PoaCam {
    /// In a `ManuallyDrop` so that the SDK crate's own close (which can panic) runs under a guard in our `Drop`.
    cam: ManuallyDrop<PoaCamera>,
    format: ImageFormat,
    /// True while the camera is in continuous exposure mode.
    streaming: bool,
    /// Binning: the frame is the region (in sensor pixels) divided by this.
    bin: u32,
    /// The target temperature range of a cooled camera (`None`: no cooler).
    target_range: Option<(i64, i64)>,
}

impl PoaCam {
    fn stop_stream(&mut self) {
        if self.streaming {
            let _ = guard(|| self.cam.stop_exposure().map_err(err));
            self.streaming = false;
        }
    }
}

impl Drop for PoaCam {
    fn drop(&mut self) {
        // The SDK requires stopping a running exposure before closing the camera.
        self.stop_stream();
        // Closing a camera that is no longer open must not panic out of a destructor (that would abort during an unwind).
        let cam = &mut self.cam;
        // SAFETY: `cam` is not used again after this.
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| unsafe { ManuallyDrop::drop(cam) }));
    }
}

impl Camera for PoaCam {
    fn info(&self) -> CameraInfo {
        let p = self.cam.properties();
        let same = guard_opt(|| Some(PoaCamera::all_cameras().iter().filter(|o| o.properties().camera_model_name == p.camera_model_name).count()))
            .unwrap_or(1);
        CameraInfo {
            driver: "playerone".into(),
            id: self.cam.id().to_string(),
            name: crate::display_name(&p.camera_model_name, &p.serial_number, same),
        }
    }

    fn halt_stream(&mut self) { self.stop_stream() }
    fn bayer(&self) -> Option<rustflare_core::BayerPattern> {
        use playerone_sdk::BayerPattern as B;
        let p = self.cam.properties();
        // A binned colour frame keeps its Bayer pattern: measured on a Uranus-C Pro (2026-12-12, issue #224) the four Bayer phases keep their ratios to
        // four decimals at 2x2, 3x3 and 4x4 and the noise within a phase falls as 1/N, so the camera averages pixels of the SAME colour, as the ASI533MC does.
        if !p.is_color_camera {
            return None;
        }
        match p.bayer_pattern {
            B::RG => Some(rustflare_core::BayerPattern::Rggb),
            B::BG => Some(rustflare_core::BayerPattern::Bggr),
            B::GR => Some(rustflare_core::BayerPattern::Grbg),
            B::GB => Some(rustflare_core::BayerPattern::Gbrg),
            B::MONO => None,
        }
    }

    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        guard(|| {
        let b = self.cam.config_bounds();
        let (exp, _) = self.cam.exposure().map_err(err)?;
        let (gain, _) = self.cam.gain().map_err(err)?;
        let offset = self.cam.offset().map_err(err)?;
        let d = |id: &str, label: &str, min: i64, max: i64, v: i64, unit: Option<&str>, log| ControlDesc {
            id: id.into(), label: label.into(), min: min as f64, max: max as f64, step: 1.0,
            value: v as f64, unit: unit.map(String::from), log,
        };
        Ok(vec![
            d(CTRL_EXPOSURE_US, "Exposure", b.exposure.min, b.exposure.max, exp, Some("µs"), true),
            d(CTRL_GAIN, "Gain", b.gain.min, b.gain.max, gain, None, false),
            d(CTRL_OFFSET, "Offset", b.offset.min, b.offset.max, offset, None, false),
            d(CTRL_HIGH_BIT_DEPTH, "16-bit output", 0, 1, (self.format == ImageFormat::RAW16) as i64, None, false),
        ])
    })
    }

    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        guard(|| {
        self.stop_stream(); // settings are applied with the exposure stopped; capture() restarts it
        let v = value.round() as i64;
        match id {
            CTRL_EXPOSURE_US => self.cam.set_exposure(v, false).map_err(err),
            CTRL_GAIN => self.cam.set_gain(v, false).map_err(err),
            CTRL_OFFSET => self.cam.set_offset(v).map_err(err),
            CTRL_HIGH_BIT_DEPTH => {
                let f = if value >= 0.5 { ImageFormat::RAW16 } else { ImageFormat::RAW8 };
                self.cam.set_image_format(f).map_err(err)?;
                self.format = f;
                Ok(())
            }
            _ => Err(Error::Invalid(format!("unknown control {id}"))),
        }
    })
    }

    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        guard(|| {
        let (w, h) = self.cam.image_size();
        let (pf, bpp) = match self.format {
            ImageFormat::RAW16 => (PixelFormat::Mono16, 2),
            _ => (PixelFormat::Mono8, 1),
        };
        if !self.streaming {
            self.cam.start_exposure().map_err(err)?; // continuous mode: arm once, then just fetch frames
            self.streaming = true;
        }
        // Ask whether a picture is ready instead of making the SDK wait: its own wait ends with "operation failed" (not a timeout) when it runs out
        // in the middle of an exposure or of a transfer. Only when the picture is ready is the (blocking) transfer asked for, with a generous limit.
        let deadline = std::time::Instant::now() + timeout;
        loop {
            match self.cam.is_image_ready() {
                Ok(true) => break,
                Ok(false) => {}
                Err(e) => { self.stop_stream(); return Err(err(e)); } // re-arm on the next call
            }
            // the exposure is still running (a long one outlasts the wait): not a failure, the camera keeps exposing
            if std::time::Instant::now() >= deadline { return Err(Error::Timeout); }
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut buf = self.cam.create_image_buffer();
        if let Err(e) = self.cam.get_image_data(&mut buf, Some(10_000)) {
            self.stop_stream(); // re-arm on the next call
            return Err(err(e));
        }
        buf.truncate(w as usize * h as usize * bpp);
        Ok(Frame::new(w, h, pf, buf))
    })
    }

    fn temperature_c(&mut self) -> Option<f64> {
        guard_opt(|| { self.cam.temperature().ok() })
    }

    /// A camera that says it has a cooler assembly and lists a target temperature has one. Fan and window heater are not offered: the SDK
    /// only has power percentages for them, which the camera manages by itself when the cooler is on.
    fn cooler(&mut self) -> Option<CoolerStatus> {
        guard_opt(|| {
        let (min, max) = self.target_range?;
        Some(CoolerStatus {
            on: self.cam.cooler().unwrap_or(false),
            target_c: self.cam.target_temp().ok().map(|v| v as f64),
            target_min_c: Some(min as f64),
            target_max_c: Some(max as f64),
            power_pct: self.cam.cooler_power().ok().map(|v| v as f64),
            fan: None,
            heater: None,
        })
    })
    }

    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> {
        guard(|| {
        let (min, max) = self.target_range.ok_or_else(|| Error::Unsupported("cooler on this camera".into()))?;
        if req.fan.is_some() || req.heater.is_some() {
            return Err(Error::Unsupported("fan and heater switches on this camera".into()));
        }
        // the target first, so a cooler switched on does not first chase an old target
        if let Some(t) = req.target_c {
            self.cam.set_target_temperature((t.round() as i64).clamp(min, max)).map_err(err)?;
        }
        if let Some(on) = req.on {
            self.cam.set_cooler(on).map_err(err)?;
        }
        Ok(())
    })
    }

    fn sensor_size(&self) -> Option<(u32, u32)> {
        let p = self.cam.properties();
        Some((p.max_width, p.max_height))
    }

    fn roi_limits(&self) -> RoiLimits { let b = self.bin.max(1); RoiLimits { step_x: 2 * b, step_y: 2 * b, step_w: 4 * b, step_h: 4 * b, min_w: 64 * b, min_h: 64 * b } }

    fn binning_modes(&self) -> Vec<u32> {
        let b = &self.cam.properties().bins;
        if b.is_empty() { vec![1] } else { b.clone() }
    }

    fn binning(&self) -> u32 { self.bin }

    /// The SDK divides the image size and the start position by the binning when it is set, so the whole sensor is set again afterwards.
    fn set_binning(&mut self, bin: u32) -> Result<()> {
        guard(|| {
        if !self.binning_modes().contains(&bin) {
            return Err(Error::Invalid(format!("binning {bin} is not available on this camera (it takes {:?})", self.binning_modes())));
        }
        self.stop_stream();
        self.cam.set_image_start_pos(0, 0).map_err(err)?;
        self.cam.set_bin(bin).map_err(err)?;
        let p = self.cam.properties();
        let (w, h) = (p.max_width / bin / 4 * 4, p.max_height / bin / 4 * 4); // both on the same step: a square sensor stays square
        self.cam.set_image_size(w, h).map_err(err)?;
        self.cam.set_image_start_pos(0, 0).map_err(err)?;
        self.bin = bin;
        Ok(())
    })
    }

    /// In sensor pixels, whatever the binning (the SDK's own numbers are binned pixels).
    fn roi(&self) -> Option<rustflare_core::Roi> {
        guard_opt(|| {
        let (w, h) = self.cam.image_size();
        let (x, y) = self.cam.image_start_pos().ok()?;
        let b = self.bin.max(1);
        Some(rustflare_core::Roi { x: x * b, y: y * b, width: w * b, height: h * b })
    })
    }

    fn set_roi(&mut self, roi: rustflare_core::Roi) -> Result<()> {
        guard(|| {
        let p = self.cam.properties();
        let (mw, mh) = (p.max_width, p.max_height);
        // the SDK wants width a multiple of 4, height of 2, and the window inside the sensor
        let b = self.bin.max(1);
        let (w, h) = (roi.width / b / 4 * 4, roi.height / b / 2 * 2);
        let (x, y) = (roi.x / b / 2 * 2, roi.y / b / 2 * 2);
        if w == 0 || h == 0 || (x + w) * b > mw || (y + h) * b > mh {
            return Err(Error::Invalid("region outside the sensor".into()));
        }
        self.stop_stream();
        // growing: the start position first would be out of range for the old size, so go through the origin
        self.cam.set_image_start_pos(0, 0).map_err(err)?;
        self.cam.set_image_size(w, h).map_err(err)?;
        self.cam.set_image_start_pos(x, y).map_err(err)
    })
    }

    fn pixel_size_um(&self) -> Option<f64> {
        let p = self.cam.properties().pixel_size;
        (p > 0.0).then_some(p)
    }
}
