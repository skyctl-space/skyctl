//! The camera thread (PR 27a, the stage 1 plan section 3.3): the second implementation of `CameraPort`, the default; `SKYCTL_CAMERA_THREAD=0` chooses the first.
//!
//! One thread per opened camera. It opens the camera, captures, runs the driver's housekeeping, runs the closures the engine sends it between two captures,
//! and closes the camera, so a vendor library sees one thread for the whole life of a handle.
//!
//! The hand-off is a strict rendezvous, never a queue: the engine sends `Capture` (the `go` token) when its turn for the previous frame is over; the
//! thread takes ONE frame (or the end of the wait), posts it into the engine's inbox and does nothing until the next `go`. The camera is therefore never a
//! frame ahead, no frame is dropped or reordered by the hand-off, and a control change lands between the same two captures as it does on one thread.
//! A hung engine stops the camera (no `go`); a hung camera stops only itself: the engine keeps turning, and the status says for how long (`stalled_s`).

use super::*;
use skyctl_core::{BayerPattern, ChoiceDesc, ReadMode, Roi, RoiLimits};
use std::sync::atomic::{AtomicI64, Ordering};

/// The shortest slice of a capture wait. The Player One SDK answers "operation failed" when a wait ends in the middle of a transfer, which is why a wait is
/// never cut shorter than this (a wait under twice this is one slice).
pub(super) const MIN_SLICE: Duration = Duration::from_millis(250);

/// How often an idle camera thread wakes to run the driver's housekeeping (the QHY cooler's once-a-second call, ADR 0055).
const IDLE_TURN: Duration = Duration::from_millis(250);

/// The deadlines of the calls between the engine and the camera thread.
#[derive(Clone, Copy)]
pub(super) struct Tuning {
    /// How long the engine waits for a closure it sent to run on the camera thread.
    pub call_deadline: Duration,
    /// The camera thread has not turned for this long: the status says it is stalled and calls fail at once.
    pub stall_after: Duration,
    /// How long opening a camera may take.
    pub open_deadline: Duration,
    /// How long closing may take before the thread is left behind.
    pub close_deadline: Duration,
}

impl Default for Tuning {
    fn default() -> Self {
        Tuning { call_deadline: Duration::from_secs(3), stall_after: Duration::from_secs(3), open_deadline: Duration::from_secs(60), close_deadline: Duration::from_secs(5) }
    }
}

/// What the engine reads of a camera without asking it: the facts that change only through a call it makes itself. Taken on the camera thread after
/// opening and after every call that can change them.
#[derive(Clone)]
pub(super) struct Snapshot {
    pub bayer: Option<BayerPattern>,
    pub sensor_size: Option<(u32, u32)>,
    pub roi: Option<Roi>,
    pub roi_limits: RoiLimits,
    pub binning: u32,
    pub binning_modes: Vec<u32>,
    pub read_modes: Vec<ReadMode>,
    pub read_mode: usize,
    pub choices: Vec<ChoiceDesc>,
}

impl Snapshot {
    pub(super) fn of(c: &dyn Camera) -> Self {
        Snapshot {
            bayer: c.bayer(), sensor_size: c.sensor_size(), roi: c.roi(), roi_limits: c.roi_limits(), binning: c.binning(), binning_modes: c.binning_modes(),
            read_modes: c.read_modes(), read_mode: c.read_mode(), choices: choices_of(c),
        }
    }
}

enum CamMsg {
    /// The `go` token: wait this long for ONE frame.
    Capture(Duration),
    /// Run this between two captures.
    Call(Box<dyn FnOnce(&mut dyn Camera) + Send>),
    Close,
}

/// The camera thread's own heartbeat (ms since the thread started), read by the engine.
struct Beat {
    start: Instant,
    last_ms: AtomicI64,
}

impl Beat {
    fn stamp(&self) { self.last_ms.store(self.start.elapsed().as_millis() as i64, Ordering::Relaxed); }
    fn age(&self) -> Duration { Duration::from_millis((self.start.elapsed().as_millis() as i64 - self.last_ms.load(Ordering::Relaxed)).max(0) as u64) }
}

/// What a port needs to start a camera thread.
pub(super) struct ThreadMode {
    /// The engine's inbox: the camera thread posts its frames here.
    pub inbox: mpsc::Sender<Input>,
    /// Alive while any `Handle` is: the engine cannot tell from the channel (the camera thread holds a sender).
    pub handles: std::sync::Weak<()>,
    pub tuning: Tuning,
    pub next_id: u64,
}

/// A running camera thread, seen from the engine.
pub(super) struct ThreadCam {
    pub id: u64,
    tx: mpsc::Sender<CamMsg>,
    beat: Arc<Beat>,
    done: mpsc::Receiver<()>,
    pub snap: Snapshot,
    /// A `go` was sent and its frame (or timeout) has not come back.
    pub outstanding: bool,
    pub tuning: Tuning,
    /// The stall has been told to the log and the events.
    pub stall_told: bool,
}

impl ThreadCam {
    /// Starts a thread that runs `make` (open the camera and read what the engine needs from it) and then serves the camera. Returns what `make` returned.
    pub(super) fn open<R: Send + 'static>(mode: &mut ThreadMode, make: impl FnOnce() -> Result<(Box<dyn Camera>, R), String> + Send + 'static) -> Result<(ThreadCam, R), String> {
        mode.next_id += 1;
        let id = mode.next_id;
        let (tx, rx) = mpsc::channel::<CamMsg>();
        let (done_tx, done) = mpsc::channel::<()>();
        let (ready_tx, ready_rx) = mpsc::sync_channel::<Result<(R, Snapshot), String>>(1);
        let beat = Arc::new(Beat { start: Instant::now(), last_ms: AtomicI64::new(0) });
        let (inbox, thread_beat) = (mode.inbox.clone(), beat.clone());
        std::thread::Builder::new().name("camera".into()).spawn(move || {
            crate::threadprio::raise_guiding_thread(crate::threadprio::Which::Camera);
            let (cam, r) = match make() {
                Ok(x) => x,
                Err(e) => { let _ = ready_tx.send(Err(e)); let _ = done_tx.send(()); return }
            };
            let snap = Snapshot::of(cam.as_ref());
            // the engine gave up waiting (a very slow open): nobody wants this camera any more, and dropping it here closes it
            if ready_tx.send(Ok((r, snap))).is_err() { drop(cam); let _ = done_tx.send(()); return }
            serve(id, rx, inbox, thread_beat, cam);
            let _ = done_tx.send(());
        }).map_err(|e| format!("the camera thread did not start: {e}"))?;
        match ready_rx.recv_timeout(mode.tuning.open_deadline) {
            Ok(Ok((r, snap))) => Ok((ThreadCam { id, tx, beat, done, snap, outstanding: false, tuning: mode.tuning, stall_told: false }, r)),
            Ok(Err(e)) => Err(e),
            Err(_) => Err("the camera did not open in time (the camera thread is still trying)".to_string()),
        }
    }

    /// The `go` token: no-op while a capture is already out.
    pub(super) fn go(&mut self, wait: Duration) {
        if self.outstanding { return }
        if self.tx.send(CamMsg::Capture(wait)).is_ok() { self.outstanding = true; }
    }

    /// Seconds the camera thread has not turned for, when that is more than the stall limit.
    pub(super) fn stalled_s(&self) -> Option<f64> {
        let age = self.beat.age();
        (age > self.tuning.stall_after).then(|| (age.as_secs_f64() * 10.0).round() / 10.0)
    }

    /// Runs `f` on the camera thread between two captures and returns what it returned; an error when the thread does not answer in time (and at once when it
    /// is known to be stalled: a hung camera must not make every call of the engine wait).
    pub(super) fn call<R: Send + 'static>(&self, f: impl FnOnce(&mut dyn Camera) -> R + Send + 'static) -> Result<R, Error> {
        if self.stalled_s().is_some() { return Err(Error::Camera(format!("the camera is not answering ({BUSY_MARK}); try again in a few seconds"))) }
        let (rtx, rrx) = mpsc::sync_channel::<R>(1);
        self.tx.send(CamMsg::Call(Box::new(move |c| { let _ = rtx.send(f(c)); }))).map_err(|_| Error::Camera("the camera thread has stopped".into()))?;
        rrx.recv_timeout(self.tuning.call_deadline).map_err(|e| match e {
            mpsc::RecvTimeoutError::Timeout => Error::Camera(format!("the camera did not answer in time ({BUSY_MARK}); try again in a few seconds")),
            mpsc::RecvTimeoutError::Disconnected => Error::Camera("the camera thread has stopped".into()),
        })
    }
}

/// What the text of a camera call that found the camera stuck inside its driver says. The caller can try again in a few seconds: the HTTP side answers
/// such an error with 503 and `Retry-After` (issue #1300), not with a 400 that says the request was wrong.
pub(crate) const BUSY_MARK: &str = "it is busy in its driver";

/// Is this error text (as a command gives it back) the camera being busy in its driver?
pub(crate) fn is_camera_busy(e: &str) -> bool {
    e.starts_with("camera: ") && e.contains(BUSY_MARK)
}

impl Drop for ThreadCam {
    /// Closing is done on the camera thread; it is waited for (a re-opened camera must not meet the old handle), but not for ever.
    fn drop(&mut self) {
        let _ = self.tx.send(CamMsg::Close);
        // a stalled thread is left behind (it closes the camera if it ever returns): waiting would stop the engine too
        if self.stalled_s().is_none() { let _ = self.done.recv_timeout(self.tuning.close_deadline); }
    }
}

/// The camera thread's loop.
fn serve(id: u64, rx: mpsc::Receiver<CamMsg>, inbox: mpsc::Sender<Input>, beat: Arc<Beat>, mut cam: Box<dyn Camera>) {
    let mut deadline: Option<Instant> = None;
    let post = |result: Result<Frame, Error>| inbox.send(Input::CameraFrame { thread: id, result }).is_ok();
    loop {
        beat.stamp();
        cam.housekeeping();
        let msg = if deadline.is_some() {
            match rx.try_recv() { Ok(m) => Some(m), Err(mpsc::TryRecvError::Empty) => None, Err(mpsc::TryRecvError::Disconnected) => break }
        } else {
            match rx.recv_timeout(IDLE_TURN) { Ok(m) => Some(m), Err(mpsc::RecvTimeoutError::Timeout) => None, Err(mpsc::RecvTimeoutError::Disconnected) => break }
        };
        match msg {
            Some(CamMsg::Close) => break,
            Some(CamMsg::Call(f)) => { f(cam.as_mut()); continue }
            Some(CamMsg::Capture(wait)) => { deadline = Some(Instant::now() + wait); continue }
            None => {}
        }
        let Some(dl) = deadline else { continue };
        let remaining = dl.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            deadline = None;
            if !post(Err(Error::Timeout)) { break }
            continue;
        }
        let slice = if remaining >= MIN_SLICE * 2 { MIN_SLICE } else { remaining };
        match cam.capture(slice) {
            Ok(mut frame) => {
                frame.bayer = cam.bayer();
                deadline = None;
                if !post(Ok(frame)) { break }
            }
            Err(Error::Timeout) => {}
            Err(e) => {
                deadline = None;
                if !post(Err(e)) { break }
            }
        }
    }
    drop(cam);
}
