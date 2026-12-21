use super::camera_thread::{Snapshot, ThreadCam, ThreadMode};
use super::*;

/// The error of a camera call: the core error. A camera thread that does not answer gives `Error::Camera("the camera did not answer in time")`.
pub(super) type CameraError = Error;

/// The one way the engine reaches the open camera (PR 21 and 27a, the stage 1 plan section 3.3).
///
/// Two implementations behind one set of methods. By default (`camera_thread.rs`) the camera lives on a thread of its own and the calls run there,
/// between two captures. With `SKYCTL_CAMERA_THREAD=0` the camera sits in the port and every call runs on the engine thread. With the thread, what
/// the engine only reads (the region of interest, the binning, the read modes, the Bayer pattern) comes from a snapshot taken after every call that can
/// change it. A method gives one owned value; a closed port answers like "no camera": `None`, an empty list, or an error.
pub(super) struct CameraPort {
    camera: Option<Box<dyn Camera>>,
    /// `Some` when the camera runs on its own thread.
    mode: Option<ThreadMode>,
    thread: Option<ThreadCam>,
    /// A frame that came while the engine was draining its commands: the next wait hands it out first.
    stash: Option<Result<Frame, CameraError>>,
}

impl CameraPort {
    pub(super) fn closed() -> Self { CameraPort { camera: None, mode: None, thread: None, stash: None } }

    /// A port whose camera runs on a thread of its own: the thread posts its frames into `inbox`; `handles` says whether any `Handle` is left.
    pub(super) fn closed_threaded(inbox: mpsc::Sender<Input>, handles: std::sync::Weak<()>) -> Self {
        CameraPort { camera: None, mode: Some(ThreadMode { inbox, handles, tuning: Default::default(), next_id: 0 }), thread: None, stash: None }
    }

    /// The identifiers of this port's camera threads start at `base` (a second port, the guide camera's, must not meet the first one's in the shared inbox).
    pub(super) fn with_thread_id_base(mut self, base: u64) -> Self {
        if let Some(m) = self.mode.as_mut() { m.next_id = base; }
        self
    }

    /// Is `thread` this port's camera thread?
    pub(super) fn owns(&self, thread: u64) -> bool { self.thread.as_ref().is_some_and(|t| t.id == thread) }

    pub(super) fn threaded(&self) -> bool { self.mode.is_some() }

    pub(super) fn is_open(&self) -> bool { self.camera.is_some() || self.thread.is_some() }

    /// The refusal the commands give when no camera is open.
    pub(super) fn ensure_open(&self) -> Result<(), &'static str> { if self.is_open() { Ok(()) } else { Err("no camera open") } }

    /// Opens the camera: `make` opens it and reads from it what the engine needs (it runs on the camera thread when there is one) and returns the camera
    /// and that data. Any camera that was open is closed first.
    pub(super) fn open_with<R: Send + 'static>(&mut self, make: impl FnOnce() -> Result<(Box<dyn Camera>, R), String> + Send + 'static) -> Result<R, String> {
        self.close();
        if let Some(mode) = self.mode.as_mut() {
            let (t, r) = ThreadCam::open(mode, make)?;
            self.thread = Some(t);
            return Ok(r);
        }
        let (cam, r) = make()?;
        self.camera = Some(cam);
        Ok(r)
    }

    pub(super) fn close(&mut self) {
        self.camera = None;
        self.thread = None; // closes the camera on its thread, and waits for that
        self.stash = None;
    }

    fn no_camera() -> CameraError { Error::Camera("no camera open".into()) }

    /// A call that cannot change what the engine reads from the snapshot (a read of the temperature, the cooler, the controls).
    fn query<R: Send + 'static>(&mut self, f: impl FnOnce(&mut dyn Camera) -> R + Send + 'static) -> Result<R, CameraError> {
        if let Some(c) = self.camera.as_mut() { return Ok(f(c.as_mut())) }
        self.thread.as_ref().ok_or_else(Self::no_camera)?.call(f)
    }

    /// Tests: a read that runs where the camera runs.
    #[cfg(test)]
    pub(super) fn query_for_test<R: Send + 'static>(&mut self, f: impl FnOnce(&mut dyn Camera) -> R + Send + 'static) -> Result<R, CameraError> { self.query(f) }

    /// A call that can change a setting: the snapshot is taken again after it, on the camera thread.
    fn mutate<R: Send + 'static>(&mut self, f: impl FnOnce(&mut dyn Camera) -> R + Send + 'static) -> Result<R, CameraError> {
        if let Some(c) = self.camera.as_mut() { return Ok(f(c.as_mut())) }
        let t = self.thread.as_mut().ok_or_else(Self::no_camera)?;
        let (r, snap) = t.call(move |c| { let r = f(c); (r, Snapshot::of(c)) })?;
        t.snap = snap;
        Ok(r)
    }

    fn snap(&self) -> Option<&Snapshot> { self.thread.as_ref().map(|t| &t.snap) }

    // ---- frames (the engine's side of the rendezvous) ----

    /// Waits up to `timeout` for the next frame, on the calling thread (the default implementation; a camera thread answers through the inbox instead).
    pub(super) fn poll_frame(&mut self, timeout: Duration) -> Result<Frame, CameraError> {
        self.camera.as_mut().ok_or_else(Self::no_camera)?.capture(timeout)
    }

    /// The `go` token: lets the camera thread take the next frame (nothing when one is already out).
    pub(super) fn go(&mut self, wait: Duration) { if let Some(t) = self.thread.as_mut() { t.go(wait) } }

    /// A frame (or timeout, or error) from camera thread `thread`: `Some` when it is the one this port waits for.
    pub(super) fn accept(&mut self, thread: u64, result: Result<Frame, CameraError>) -> Option<Result<Frame, CameraError>> {
        let t = self.thread.as_mut().filter(|t| t.id == thread)?;
        t.outstanding = false;
        Some(result)
    }

    pub(super) fn stash(&mut self, r: Result<Frame, CameraError>) { self.stash = Some(r); }

    pub(super) fn take_stash(&mut self) -> Option<Result<Frame, CameraError>> { self.stash.take() }

    /// Every `Handle` is gone (only a threaded port can tell: its camera thread keeps the inbox open).
    pub(super) fn handles_gone(&self) -> bool { self.mode.as_ref().is_some_and(|m| m.handles.strong_count() == 0) }

    /// Seconds the camera thread has been silent, when that is long enough to be called a stall (`status.camera.stalled_s`).
    pub(super) fn stalled_s(&self) -> Option<f64> { self.thread.as_ref().and_then(|t| t.stalled_s()) }

    /// A capture was asked for and has not come back.
    pub(super) fn waiting_for_frame(&self) -> bool { self.thread.as_ref().is_some_and(|t| t.outstanding) }

    /// The stall is told once (the log, the events); returns true the first time since it began, or since it ended and began again.
    pub(super) fn stall_news(&mut self) -> Option<bool> {
        let t = self.thread.as_mut()?;
        let stalled = t.stalled_s().is_some();
        (stalled != t.stall_told).then(|| { t.stall_told = stalled; stalled })
    }

    // ---- the calls ----

    /// The driver's small regular chores (the QHY cooler's once-a-second call, ADR 0055). A camera thread does them itself between captures.
    pub(super) fn housekeeping(&mut self) { if let Some(c) = self.camera.as_mut() { c.housekeeping(); } }

    pub(super) fn halt_stream(&mut self) { let _ = self.mutate(|c| c.halt_stream()); }

    pub(super) fn bayer(&self) -> Option<skyctl_core::BayerPattern> {
        match self.snap() { Some(s) => s.bayer, None => self.camera.as_ref().and_then(|c| c.bayer()) }
    }

    pub(super) fn temperature_c(&mut self) -> Option<f64> { self.query(|c| c.temperature_c()).ok().flatten() }

    pub(super) fn controls(&mut self) -> Result<Vec<skyctl_core::ControlDesc>, CameraError> { self.query(|c| c.controls())? }

    pub(super) fn set_control(&mut self, id: &str, value: f64) -> Result<(), CameraError> {
        let id = id.to_string();
        self.mutate(move |c| c.set_control(&id, value))?
    }

    pub(super) fn cooler(&mut self) -> Option<skyctl_core::CoolerStatus> { self.query(|c| c.cooler()).ok().flatten() }

    pub(super) fn set_cooler(&mut self, req: &skyctl_core::CoolerRequest) -> Result<(), CameraError> {
        let req = req.clone();
        self.mutate(move |c| c.set_cooler(&req))?
    }

    pub(super) fn sensor_size(&self) -> Option<(u32, u32)> {
        match self.snap() { Some(s) => s.sensor_size, None => self.camera.as_ref().and_then(|c| c.sensor_size()) }
    }

    pub(super) fn roi(&self) -> Option<skyctl_core::Roi> {
        match self.snap() { Some(s) => s.roi, None => self.camera.as_ref().and_then(|c| c.roi()) }
    }

    pub(super) fn roi_limits(&self) -> skyctl_core::RoiLimits {
        match self.snap() { Some(s) => s.roi_limits.clone(), None => self.camera.as_ref().map(|c| c.roi_limits()).unwrap_or_default() }
    }

    pub(super) fn set_roi(&mut self, roi: skyctl_core::Roi) -> Result<(), CameraError> { self.mutate(move |c| c.set_roi(roi))? }

    pub(super) fn binning(&self) -> Option<u32> {
        match self.snap() { Some(s) => Some(s.binning), None => self.camera.as_ref().map(|c| c.binning()) }
    }

    pub(super) fn binning_modes(&self) -> Vec<u32> {
        match self.snap() { Some(s) => s.binning_modes.clone(), None => self.camera.as_ref().map(|c| c.binning_modes()).unwrap_or_default() }
    }

    pub(super) fn set_binning(&mut self, bin: u32) -> Result<(), CameraError> { self.mutate(move |c| c.set_binning(bin))? }

    pub(super) fn read_modes(&self) -> Vec<skyctl_core::ReadMode> {
        match self.snap() { Some(s) => s.read_modes.clone(), None => self.camera.as_ref().map(|c| c.read_modes()).unwrap_or_default() }
    }

    pub(super) fn read_mode(&self) -> usize {
        match self.snap() { Some(s) => s.read_mode, None => self.camera.as_ref().map(|c| c.read_mode()).unwrap_or(0) }
    }

    pub(super) fn set_read_mode(&mut self, index: usize) -> Result<(), CameraError> { self.mutate(move |c| c.set_read_mode(index))? }

    /// The choices the status shows (the read modes as one select).
    pub(super) fn choices(&self) -> Vec<skyctl_core::ChoiceDesc> {
        match self.snap() { Some(s) => s.choices.clone(), None => self.camera.as_ref().map(|c| choices_of(c.as_ref())).unwrap_or_default() }
    }
}
