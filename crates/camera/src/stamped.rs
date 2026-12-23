//! The time a frame carries (`DATE-OBS`, the SER time stamps) is the START of its exposure, in UTC.
//!
//! Every SDK hands a frame over when exposure, readout and transfer are all done, and `Frame::new` stamps that moment. This layer sits between
//! the engine and each driver, remembers the exposure the camera is set to and moves the stamp back by it. No SDK reports a time stamp of its own
//! with a documented meaning, and none reports the readout or transfer time, so that part is not corrected (`ASSUMED_DELAY_US`, 0): a few
//! milliseconds on a small region, up to about 100 ms on a full frame of a big sensor. This is the one place that does it, so a driver never has
//! to; a driver listed in [`crate::drivers`] gets it.

use skyctl_core::{Camera, CameraDriver, CameraInfo, ControlDesc, CoolerRequest, CoolerStatus, Frame, ReadMode, Result, Roi, RoiLimits};
use skyctl_core::camera::CTRL_EXPOSURE_US;
use std::time::Duration;

/// Readout and transfer time added to the exposure when the stamp is moved back, in microseconds. No driver knows it; see the module note.
pub const ASSUMED_DELAY_US: f64 = 0.0;

/// A driver whose cameras stamp the start of the exposure.
pub struct StartStampedDriver(pub Box<dyn CameraDriver>);

impl CameraDriver for StartStampedDriver {
    fn name(&self) -> &'static str { self.0.name() }
    fn enumerate(&self) -> Result<Vec<CameraInfo>> { self.0.enumerate() }
    fn open(&self, id: &str) -> Result<Box<dyn Camera>> { Ok(Box::new(StartStamped::new(self.0.open(id)?))) }
}

/// An opened camera whose frames are stamped with the start of their exposure.
pub struct StartStamped {
    inner: Box<dyn Camera>,
    exposure_us: f64,
}

impl StartStamped {
    pub fn new(mut inner: Box<dyn Camera>) -> StartStamped {
        let exposure_us = Self::read_exposure(inner.as_mut()).unwrap_or(0.0);
        StartStamped { inner, exposure_us }
    }

    fn read_exposure(c: &mut dyn Camera) -> Option<f64> {
        c.controls().ok()?.into_iter().find(|d| d.id == CTRL_EXPOSURE_US).map(|d| d.value)
    }

    /// The driver may round or clamp the exposure, and a read mode or binning can move it: ask the camera again. `false`: it would not say.
    fn refresh(&mut self) -> bool {
        let read = Self::read_exposure(self.inner.as_mut());
        if let Some(e) = read {
            self.exposure_us = e;
        }
        read.is_some()
    }
}

impl Camera for StartStamped {
    fn info(&self) -> CameraInfo { self.inner.info() }
    fn controls(&mut self) -> Result<Vec<ControlDesc>> {
        let v = self.inner.controls()?;
        if let Some(d) = v.iter().find(|d| d.id == CTRL_EXPOSURE_US) {
            self.exposure_us = d.value;
        }
        Ok(v)
    }
    fn set_control(&mut self, id: &str, value: f64) -> Result<()> {
        self.inner.set_control(id, value)?;
        // what the camera says it holds, also when that is what it held before (a request above its longest exposure is clamped every time)
        if id == CTRL_EXPOSURE_US && !self.refresh() { self.exposure_us = value; } // the camera would not say: trust the request
        Ok(())
    }
    fn capture(&mut self, timeout: Duration) -> Result<Frame> {
        let mut f = self.inner.capture(timeout)?;
        f.arrival_to_exposure_start(self.exposure_us, ASSUMED_DELAY_US);
        Ok(f)
    }
    fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.inner.bayer() }
    fn temperature_c(&mut self) -> Option<f64> { self.inner.temperature_c() }
    fn cooler(&mut self) -> Option<CoolerStatus> { self.inner.cooler() }
    fn set_cooler(&mut self, req: &CoolerRequest) -> Result<()> { self.inner.set_cooler(req) }
    fn housekeeping(&mut self) { self.inner.housekeeping() }
    fn pixel_size_um(&self) -> Option<f64> { self.inner.pixel_size_um() }
    fn sensor_size(&self) -> Option<(u32, u32)> { self.inner.sensor_size() }
    fn roi(&self) -> Option<Roi> { self.inner.roi() }
    fn roi_limits(&self) -> RoiLimits { self.inner.roi_limits() }
    fn halt_stream(&mut self) { self.inner.halt_stream() }
    fn read_modes(&self) -> Vec<ReadMode> { self.inner.read_modes() }
    fn read_mode(&self) -> usize { self.inner.read_mode() }
    fn set_read_mode(&mut self, i: usize) -> Result<()> {
        self.inner.set_read_mode(i)?;
        self.refresh();
        Ok(())
    }
    fn binning_modes(&self) -> Vec<u32> { self.inner.binning_modes() }
    fn binning(&self) -> u32 { self.inner.binning() }
    fn set_binning(&mut self, bin: u32) -> Result<()> {
        self.inner.set_binning(bin)?;
        self.refresh();
        Ok(())
    }
    fn set_roi(&mut self, roi: Roi) -> Result<()> { self.inner.set_roi(roi) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use skyctl_core::PixelFormat;
    use std::time::{SystemTime, UNIX_EPOCH};

    /// A camera with a fake clock: every frame "arrives" at a time the test fixes, and the exposure is whatever was last set.
    struct Fake { exposure_us: f64, arrival: SystemTime, clamp_min: f64 }
    impl Camera for Fake {
        fn info(&self) -> CameraInfo { unimplemented!() }
        fn controls(&mut self) -> Result<Vec<ControlDesc>> {
            Ok(vec![ControlDesc { id: CTRL_EXPOSURE_US.into(), label: "Exposure".into(), min: 0.0, max: 1e9, step: 1.0, value: self.exposure_us, unit: None, log: true }])
        }
        fn set_control(&mut self, id: &str, v: f64) -> Result<()> {
            if id == CTRL_EXPOSURE_US { self.exposure_us = v.max(self.clamp_min); }
            Ok(())
        }
        fn capture(&mut self, _t: Duration) -> Result<Frame> {
            let mut f = Frame::new(2, 2, PixelFormat::Mono8, vec![0; 4]);
            f.captured_at = self.arrival;
            Ok(f)
        }
    }

    fn at(secs: u64, ms: u64) -> SystemTime { UNIX_EPOCH + Duration::from_millis(secs * 1000 + ms) }
    fn stamped(exposure_us: f64, clamp_min: f64) -> StartStamped {
        StartStamped::new(Box::new(Fake { exposure_us, arrival: at(1_800_000_000, 500), clamp_min }))
    }

    #[test]
    fn a_frame_is_stamped_with_the_start_of_its_exposure() {
        let mut c = stamped(250_000.0, 0.0);
        assert_eq!(c.capture(Duration::from_secs(1)).unwrap().captured_at, at(1_800_000_000, 250));
    }

    #[test]
    fn a_new_exposure_moves_the_stamp_and_the_drivers_own_rounding_counts() {
        let mut c = stamped(1_000.0, 32.0);
        c.set_control(CTRL_EXPOSURE_US, 2_000_000.0).unwrap();
        assert_eq!(c.capture(Duration::from_secs(1)).unwrap().captured_at, at(1_799_999_998, 500));
        c.set_control(CTRL_EXPOSURE_US, 10.0).unwrap(); // the camera cannot do less than 32 us: that is what it exposed
        let f = c.capture(Duration::from_secs(1)).unwrap();
        assert_eq!(at(1_800_000_000, 500).duration_since(f.captured_at).unwrap(), Duration::from_micros(32));
    }

    #[test]
    fn a_clamped_exposure_asked_twice_keeps_the_stamp_at_what_was_exposed() {
        // the second request changes nothing in the camera: the stamp must not move back by the request (frames were dated before the wheel arrived)
        let mut c2 = stamped(32.0, 32.0);
        c2.set_control(CTRL_EXPOSURE_US, 10.0).unwrap();
        let f = c2.capture(Duration::from_secs(1)).unwrap();
        assert_eq!(at(1_800_000_000, 500).duration_since(f.captured_at).unwrap(), Duration::from_micros(32));
    }

    #[test]
    fn other_controls_leave_the_exposure_alone() {
        let mut c = stamped(5_000.0, 0.0);
        c.set_control("gain", 100.0).unwrap();
        assert_eq!(c.capture(Duration::from_secs(1)).unwrap().captured_at, at(1_800_000_000, 495));
    }

    #[test]
    fn a_known_readout_delay_is_added_to_the_exposure_and_the_stamp_never_goes_before_1970() {
        let mut f = Frame::new(1, 1, PixelFormat::Mono8, vec![0]);
        f.captured_at = at(100, 0);
        f.arrival_to_exposure_start(10_000.0, 40_000.0);
        assert_eq!(f.captured_at, at(99, 950));
        f.captured_at = at(1, 0);
        f.arrival_to_exposure_start(3_600e6, 0.0);
        assert_eq!(f.captured_at, UNIX_EPOCH);
    }
}
