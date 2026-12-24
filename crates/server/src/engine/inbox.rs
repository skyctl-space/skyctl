use super::*;

/// What the engine thread waits for (PR 26, the stage 1 plan section 3.3): one input per turn of the loop.
///
/// The loop is `polls, drain the commands, wait_input, turn`. Before this, the wait was spelled out three times in `run` (a command wait with no camera,
/// a command wait while nothing is exposed, and the camera's own wait); now it is one function that says what came, and `turn` is what is done with it.
/// A camera thread (PR 27a) adds a second sender of the same inputs and changes nothing in `turn`.
pub(super) enum Input {
    /// A command from the HTTP side.
    Request(Request),
    /// The camera answered: a frame, a timeout (the wait slice ended with no frame) or an error.
    Frame(Result<Frame, Error>),
    /// A frame, a timeout or an error posted by camera thread `thread` (only with the camera thread): `classify` turns it into `Frame` or drops it.
    CameraFrame { thread: u64, result: Result<Frame, Error> },
    /// A frame, a timeout or an error from the guide camera's thread (ADR 0083): dealt with at once, in any order with the main camera's.
    GuideFrame(Result<Frame, Error>),
    /// The wait ended with nothing: the polls run again.
    Tick,
    /// Every handle is gone: the engine shuts down.
    Closed,
}

impl Engine {
    /// Manual exposure with nothing running: nothing is exposed until `Expose` (tracking, guiding, autofocus and recordings need frames and run as usual).
    fn still_idle(&self) -> bool {
        self.cam.manual_exposure && !self.cam.expose_pending && matches!(self.capture.job, Job::Idle) && self.sun.tracker.is_none() && matches!(self.guide.state, GuideState::Off) && self.focus.autofocus.is_none() && self.eclipse.rehearsal.is_none()
    }

    /// How long to wait for a command when no frame is wanted now (no camera, a manual exposure with nothing running, or the silent simulator).
    /// `None` when the camera is to be waited for.
    fn idle_wait(&self) -> Option<Duration> {
        let ms = Duration::from_millis;
        let wake = self.star.wake_in(self.now()).map(|d| d.max(ms(2)));
        let cap = |t: Duration| wake.map_or(t, |w| t.min(w));
        if !self.cam.camera.is_open() { return Some(cap(ms(100))); }
        if self.still_idle() { return Some(cap(ms(100))); }
        if self.cam.sim_silent && self.out.status.camera.as_ref().is_some_and(|c| c.driver == "simulator") { return Some(cap(ms(50))); }
        None
    }

    /// Waits for the next input. The camera's frame is read here, on the engine thread, as it always was; with a camera thread the same wait is
    /// "send the `go` token, then wait for a command or the frame" (a command that arrives meanwhile is served at once).
    ///
    /// Wait for a frame in one-second slices, so commands (a mount STOP, a new exposure) are served within a second while a long exposure runs;
    /// the camera only counts as failed when no frame has come for twice the exposure and ten seconds. The slice must stay well above the time a
    /// frame takes to come over the cable: the Player One SDK answers "operation failed" when a wait ends in the middle of a transfer (seen with
    /// 250 ms on a USB 2 port, where a full frame takes about 200 ms), which is why it is not shorter.
    pub(super) fn wait_input(&mut self, rx: &Receiver<Input>) -> Input {
        if let Some(r) = self.cam.camera.take_stash() { return Input::Frame(r); }
        if self.cam.camera.is_open() && self.still_idle() {
            // Nothing is owed while nothing exposes: whatever starts next counts its wait from then, not from the last picture (#515)
            self.cam.frame_wait = self.now();
            // and no frame publishes the status: what ends meanwhile (a sequence's last writes) must still be told
            if self.hk.last_publish.elapsed() >= Duration::from_millis(500) { self.publish(); }
        }
        if let Some(t) = self.idle_wait() { let i = Self::wait_for(rx, t); return self.classify(i); }
        let wait = self.capture_wait();
        if !self.cam.camera.threaded() { return Input::Frame(self.cam.camera.poll_frame(wait)); }
        self.cam.camera.go(wait);
        let i = Self::wait_for(rx, wait);
        self.classify(i)
    }

    fn wait_for(rx: &Receiver<Input>, timeout: Duration) -> Input {
        match rx.recv_timeout(timeout) {
            Ok(i) => i,
            Err(RecvTimeoutError::Timeout) => Input::Tick,
            Err(RecvTimeoutError::Disconnected) => Input::Closed,
        }
    }

    /// Turns what came over the wire into what the loop acts on: a frame from the current camera thread is a `Frame` (when a frame is wanted at all:
    /// one that arrives after the camera was set to manual exposure, say, is dropped, as no capture would have been made), one from an old thread is
    /// nothing, and every input of a threaded engine is also where the end of the last `Handle` is noticed.
    pub(super) fn classify(&mut self, i: Input) -> Input {
        // a camera thread keeps the inbox open, so the end of the last `Handle` is not a disconnect: look at every input, not only at a tick (a
        // camera that posts a frame every few milliseconds never lets the wait time out, and the engine would never shut down)
        // a stop asked for (SIGTERM) is the same, whoever still holds a handle
        if self.cam.camera.handles_gone() || self.hk.stop.load(std::sync::atomic::Ordering::SeqCst) { return Input::Closed; }
        match i {
            Input::CameraFrame { thread, result } if self.guide_cam.port.owns(thread) => match self.guide_cam.port.accept(thread, result) {
                Some(r) => Input::GuideFrame(r),
                None => Input::Tick,
            },
            Input::CameraFrame { thread, result } => match self.cam.camera.accept(thread, result) {
                Some(r) if self.idle_wait().is_none() => Input::Frame(r),
                _ => Input::Tick,
            },
            other => other,
        }
    }

    /// Does what the input asks. Returns false when the engine is to shut down.
    pub(super) fn turn(&mut self, input: Input) -> bool {
        match input {
            Input::Request(r) => self.dispatch(r),
            Input::Tick => {}
            Input::CameraFrame { .. } => {}
            Input::GuideFrame(r) => self.on_guide_frame(r),
            Input::Closed => return false,
            Input::Frame(Err(Error::Timeout)) if self.cam.frame_wait.elapsed() < Duration::from_secs_f64((self.exposure() / 1e6) * 2.0 + 10.0) => {}
            Input::Frame(Ok(mut frame)) => {
                self.cam.frame_wait = self.now();
                self.cam.frame_since_open = true;
                self.cam.empty_opens = 0; // a camera that gives pictures between its drops is reconnected as long as it comes back
                let was_manual = self.cam.expose_pending;
                frame.bayer = self.cam.camera.bayer();
                if let Some(c) = self.out.status.camera.as_mut() {
                    c.bayer = frame.bayer.map(|b| b.name());
                }
                self.on_frame(frame);
                if was_manual && self.wheel.spoiled {
                    self.cam.camera.halt_stream(); // taken during a turn of the filter wheel: exposed again
                } else if was_manual {
                    // one picture per trigger: the camera stops exposing until the next one
                    self.cam.expose_pending = false;
                    self.cam.camera.halt_stream();
                    self.publish();
                }
            }
            Input::Frame(Err(e)) => self.camera_failed(e),
        }
        self.poll_camera_stall(); // after every input: the news of a stall (or its end) must not wait for a quiet moment
        true
    }

    /// The camera thread's heartbeat (PR 27b). A camera that is stuck inside its driver is a stalled camera, not a stalled engine: the engine says so once
    /// (an event, a notice), keeps the number in the status rising while it lasts, and, when no frame has come for as long as a camera that does not
    /// answer is given anyway (twice the exposure and ten seconds), fails it like any camera that stopped answering. Nothing here runs without a camera thread.
    pub(super) fn poll_camera_stall(&mut self) {
        if !self.cam.camera.threaded() { return }
        match self.cam.camera.stall_news() {
            Some(true) => {
                let secs = self.cam.camera.stalled_s().unwrap_or(0.0);
                log::warn!("the camera has not answered for {secs:.1} s (stuck inside its driver)");
                self.event("camera_stalled", json!({ "seconds": secs }));
                self.notice_key("warning", "notice.camera_stalled", &[("seconds", format!("{secs:.0}"))]);
                self.publish();
            }
            Some(false) => {
                log::info!("the camera answers again");
                self.event("camera_unstalled", json!({}));
                self.publish();
            }
            None => if self.cam.camera.stalled_s().is_some() && self.hk.last_publish.elapsed() >= Duration::from_secs(1) { self.publish() },
        }
        if self.cam.camera.stalled_s().is_some() && self.cam.camera.waiting_for_frame() && self.cam.frame_wait.elapsed() >= Duration::from_secs_f64((self.exposure() / 1e6) * 2.0 + 10.0) {
            self.camera_failed(Error::Timeout);
        }
    }
}
