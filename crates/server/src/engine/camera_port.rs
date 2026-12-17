use super::*;

/// The error of a camera call: the core error, named for the port (a later camera thread adds its own cases here).
pub(super) type CameraError = Error;

/// The one way the engine reaches the open camera (PR 21, the stage 1 plan section 3.3).
///
/// It runs on the engine thread today. It is shaped so that the same calls can run on a camera thread later: a method per
/// operation, no reference to the camera leaks out, every result is an owned value, and a call that can fail returns a
/// `Result<_, CameraError>`. A closed port answers like "no camera": `None`, an empty list, or an error.
pub(super) struct CameraPort {
    camera: Option<Box<dyn Camera>>,
}

impl CameraPort {
    pub(super) fn closed() -> Self { CameraPort { camera: None } }

    pub(super) fn is_open(&self) -> bool { self.camera.is_some() }

    /// The refusal the commands give when no camera is open.
    pub(super) fn ensure_open(&self) -> Result<(), &'static str> { if self.camera.is_some() { Ok(()) } else { Err("no camera open") } }

    pub(super) fn open(&mut self, cam: Box<dyn Camera>) { self.camera = Some(cam); }

    pub(super) fn close(&mut self) { self.camera = None; }

    fn no_camera() -> CameraError { Error::Camera("no camera open".into()) }

    /// Waits up to `timeout` for the next frame (read on the calling thread here; a camera thread answers the same call later).
    pub(super) fn poll_frame(&mut self, timeout: Duration) -> Result<Frame, CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.capture(timeout)
    }

    /// The driver's small regular chores (the QHY cooler's once-a-second call, ADR 0055).
    pub(super) fn housekeeping(&mut self) { if let Some(c) = self.camera.as_mut() { c.housekeeping(); } }

    pub(super) fn halt_stream(&mut self) { if let Some(c) = self.camera.as_mut() { c.halt_stream(); } }

    pub(super) fn bayer(&self) -> Option<skyctl_core::BayerPattern> { self.camera.as_ref().and_then(|c| c.bayer()) }

    pub(super) fn temperature_c(&mut self) -> Option<f64> { self.camera.as_mut().and_then(|c| c.temperature_c()) }

    pub(super) fn controls(&mut self) -> Result<Vec<skyctl_core::ControlDesc>, CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.controls()
    }

    pub(super) fn set_control(&mut self, id: &str, value: f64) -> Result<(), CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.set_control(id, value)
    }

    pub(super) fn cooler(&mut self) -> Option<skyctl_core::CoolerStatus> { self.camera.as_mut().and_then(|c| c.cooler()) }

    pub(super) fn set_cooler(&mut self, req: &skyctl_core::CoolerRequest) -> Result<(), CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.set_cooler(req)
    }

    pub(super) fn sensor_size(&self) -> Option<(u32, u32)> { self.camera.as_ref().and_then(|c| c.sensor_size()) }

    pub(super) fn roi(&self) -> Option<skyctl_core::Roi> { self.camera.as_ref().and_then(|c| c.roi()) }

    pub(super) fn roi_limits(&self) -> skyctl_core::RoiLimits { self.camera.as_ref().map(|c| c.roi_limits()).unwrap_or_default() }

    pub(super) fn set_roi(&mut self, roi: skyctl_core::Roi) -> Result<(), CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.set_roi(roi)
    }

    pub(super) fn binning(&self) -> Option<u32> { self.camera.as_ref().map(|c| c.binning()) }

    pub(super) fn binning_modes(&self) -> Vec<u32> { self.camera.as_ref().map(|c| c.binning_modes()).unwrap_or_default() }

    pub(super) fn set_binning(&mut self, bin: u32) -> Result<(), CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.set_binning(bin)
    }

    pub(super) fn read_modes(&self) -> Vec<skyctl_core::ReadMode> { self.camera.as_ref().map(|c| c.read_modes()).unwrap_or_default() }

    pub(super) fn read_mode(&self) -> usize { self.camera.as_ref().map(|c| c.read_mode()).unwrap_or(0) }

    pub(super) fn set_read_mode(&mut self, index: usize) -> Result<(), CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.set_read_mode(index)
    }

    /// The choices the status shows (the read modes as one select).
    pub(super) fn choices(&self) -> Vec<skyctl_core::ChoiceDesc> { self.camera.as_ref().map(|c| choices_of(c.as_ref())).unwrap_or_default() }
}
