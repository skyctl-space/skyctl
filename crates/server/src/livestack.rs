//! The live stack for observing now (EAA, slice S2 of `docs/project/deep-sky/eaa.md`): frames of a Still sequence are added, as they land on the
//! drive, to a running stack (`skyctl_stack::live`), and the stack is shown as one picture that grows. No plan, no Go to: the person points the
//! mount as they like and presses Start. It is a DISPLAY product: every frame is saved as FITS exactly as in any Still sequence (the raw data stay
//! the product), and nothing here sends the mount a command. Reset and Undo touch only the stack in memory; a Snapshot writes the stacked picture
//! under `stacks/<day>/`.
//!
//! The stack is kept by this process on a blocking thread (one frame at a time, one thread), not in the separate `skyctl-stack` process of the
//! design sketch: the engine's frames are files either way, and a second process would need a file contract for the picture that nothing else
//! uses yet. Measured only on the Mac (`docs/project/live-stack.md`); not on a Pi (slice S8).

use crate::api::AppState;
use crate::engine::Command;
use serde::Serialize;
use skyctl_stack::colour::Bayer;
use skyctl_stack::live::{AddOutcome, ColourMode, Display, Layout, LiveConfig, LiveStack, Pixels, Reason};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// Frames per live stack session: "until stopped" for the engine's sequence.
const FRAMES_UNTIL_STOPPED: u32 = 100_000;
/// The longest side of the picture sent to the screen, pixels.
const SHOW_MAX_W: usize = 1600;
/// After this many frames in a row that did not align, the status says a Reset is worth offering.
pub const SUGGEST_RESET_AFTER: u32 = 5;
/// How long an Undo of a Reset is possible.
pub const UNDO_WINDOW: Duration = Duration::from_secs(10);
pub const MIN_EXPOSURE_S: f64 = 0.1;
pub const MAX_EXPOSURE_S: f64 = 600.0;
pub const DEFAULT_EXPOSURE_S: f64 = 10.0;

/// `status.live_stack`: absent until a live stack was started since the server started.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct LiveStackStatus {
    /// `running` (frames are being taken and added), `stopped` (the sequence ended; the stack stays on screen), `failed` (see `message`).
    pub state: &'static str,
    pub started_unix: f64,
    /// Seconds of one frame, as asked at the start.
    pub frame_s: f64,
    pub frames_added: u32,
    pub frames_rejected: u32,
    pub rejected_few_stars: u32,
    pub rejected_star_loss: u32,
    pub rejected_no_match: u32,
    /// Frames that did not align one after the other just now (0 after a frame that did).
    pub rejected_in_a_row: u32,
    /// Frames tagged in their FITS header (`SKYFLAGS`, `docs/reference/frame-tags.md`) that were left out because the stack was started with `skip_tagged`.
    pub frames_skipped_tagged: u32,
    /// The stack leaves out the frames that carry a tag (`skip_tagged` at Start; off by default: a tagged frame is kept and stacked like any other).
    pub skip_tagged: bool,
    /// True after `SUGGEST_RESET_AFTER` rejections in a row: the page offers Reset.
    pub reset_suggested: bool,
    /// Total exposure of the frames that are in the stack, seconds.
    pub total_exposure_s: f64,
    /// Stars the reference frame had.
    pub stars: usize,
    pub width: usize,
    pub height: usize,
    /// `auto`, `gentle` or `strong`.
    pub stretch: &'static str,
    /// `natural`, `vivid` or `mono`; `colour` is false for a mono camera (the choice does nothing then).
    pub colour_mode: &'static str,
    pub colour: bool,
    /// Counts up each time the picture changes: the page asks for `GET /api/live-stack/picture?v=<picture_seq>`.
    pub picture_seq: u64,
    /// A Reset can be taken back with `POST /api/live-stack/undo` until this time.
    pub undo_until_unix: Option<f64>,
    /// The last snapshot saved, relative to the capture folder.
    pub last_snapshot: Option<String>,
    pub message: Option<String>,
    /// What the stack is of: the name of the catalogue object the person started it from on the map (the server resolved the id; it never moves the
    /// mount), else absent. Cleared when the pointing changes (the stack starts again).
    pub target: Option<String>,
    pub target_id: Option<String>,
    /// How many times the stack started again by itself (a Go to ended, a meridian flip finished) since Start.
    pub restarts: u32,
    /// The last of those, until the next Start.
    pub restarted: Option<Restarted>,
}

/// The stack started again by itself because the mount points somewhere else: the page says it in a keyed line, the old stack is a snapshot.
#[derive(Clone, Debug, PartialEq, Serialize, schemars::JsonSchema)]
pub struct Restarted {
    /// `moved` (a Go to ended: the pointing is more than a fraction of the field away) or `flip` (a meridian flip finished).
    pub reason: &'static str,
    pub at_unix: f64,
    /// Frames the old stack had; it was saved as a snapshot when there were any.
    pub frames: u32,
    pub snapshot: Option<String>,
    /// How far the pointing moved, degrees (`moved` only).
    pub moved_deg: Option<f64>,
    /// The target the old stack was of.
    pub target: Option<String>,
}

/// The stack starts again when the pointing is farther than this part of the field's short side from where it was.
pub const MOVED_FIELD_FRACTION: f64 = 0.25;
/// Used when the picture's scale is not known (no optics entered).
const MOVED_FALLBACK_DEG: f64 = 0.2;
/// The pointing must stay off its reference this long (and the mount must not be slewing) before the stack starts again.
const MOVED_HOLD: Duration = Duration::from_secs(3);
/// A pointing older than this is not trusted.
const POINTING_MAX_AGE_S: f64 = 120.0;
/// How far from the mount's pointing a catalogue object may be for Start to name the stack after it (J2000 against the mount's own coordinates, and the
/// mount's pointing error, both well inside this).
pub const TARGET_TOLERANCE_DEG: f64 = 1.5;

/// What the watch of the pointing decided.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Moved {
    /// The pointing is `deg` degrees from the reference.
    Away(f64),
    /// A meridian flip has finished.
    Flip,
}

/// Watches the mount's pointing for the live stack: no command to the mount, only what the status already says (`mount.pointing`, `mount.slewing`, `flip`).
#[derive(Default)]
pub(crate) struct Watch {
    reference: Option<(f64, f64)>,
    flipping: bool,
    off_since: Option<Duration>,
}

impl Watch {
    /// `now` is any monotonic offset. `pointing` is (RA hours, Dec degrees, age in seconds). `limit_deg` is the distance that counts as a move.
    pub(crate) fn look(&mut self, now: Duration, flip_running: bool, slewing: bool, pointing: Option<(f64, f64, f64)>, limit_deg: f64) -> Option<Moved> {
        if flip_running {
            self.flipping = true;
            self.off_since = None;
            return None;
        }
        if self.flipping {
            // the flip is over: the picture is turned about 180 degrees whatever the pointing says; take the new pointing as the reference
            self.flipping = false;
            self.reference = None;
            self.off_since = None;
            return Some(Moved::Flip);
        }
        if slewing {
            self.off_since = None;
            return None;
        }
        let (ra, dec, age) = pointing?;
        if age > POINTING_MAX_AGE_S {
            return None;
        }
        let Some((r0, d0)) = self.reference else {
            self.reference = Some((ra, dec));
            return None;
        };
        let sep = skyctl_sky::separation::separation_deg(r0, d0, ra, dec);
        if sep <= limit_deg {
            self.off_since = None;
            return None;
        }
        let since = *self.off_since.get_or_insert(now);
        if now.saturating_sub(since) < MOVED_HOLD {
            return None;
        }
        self.reference = Some((ra, dec));
        self.off_since = None;
        Some(Moved::Away(sep))
    }
}

/// The distance that counts as a move: a quarter of the picture's short side, from the optics' scale; a fixed small angle without it.
fn moved_limit_deg(st: &crate::status::Status) -> f64 {
    let side = st.camera.as_ref().map(|c| c.width.min(c.height) as f64).filter(|n| *n > 0.0);
    match (st.optics.scale_arcsec_per_px, side) {
        (Some(sc), Some(side)) => (MOVED_FIELD_FRACTION * side * sc / 3600.0).clamp(0.01, 2.0),
        _ => MOVED_FALLBACK_DEG,
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stretch {
    Auto,
    Gentle,
    Strong,
}
impl Stretch {
    pub fn name(self) -> &'static str { match self { Stretch::Auto => "auto", Stretch::Gentle => "gentle", Stretch::Strong => "strong" } }
    pub fn parse(s: &str) -> Option<Stretch> { match s { "auto" => Some(Stretch::Auto), "gentle" => Some(Stretch::Gentle), "strong" => Some(Stretch::Strong), _ => None } }
    fn strength(self) -> f32 { match self { Stretch::Auto => 0.25, Stretch::Gentle => 0.15, Stretch::Strong => 0.35 } }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Colour {
    Natural,
    Vivid,
    Mono,
}
impl Colour {
    pub fn name(self) -> &'static str { match self { Colour::Natural => "natural", Colour::Vivid => "vivid", Colour::Mono => "mono" } }
    pub fn parse(s: &str) -> Option<Colour> { match s { "natural" => Some(Colour::Natural), "vivid" => Some(Colour::Vivid), "mono" => Some(Colour::Mono), _ => None } }
}

struct Inner {
    /// Which session the worker belongs to: a worker whose number is not the current one ends.
    session: u64,
    status: Option<LiveStackStatus>,
    /// When a Reset was done (the Undo window runs from here); the old stack itself is in the slot.
    undo_at: Option<Instant>,
    jpeg: Option<Arc<Vec<u8>>>,
    stretch: Stretch,
    colour: Colour,
    /// Set at Start: frames with a tag are not stacked (they stay on the drive).
    skip_tagged: bool,
}

/// The live stack's shared state (one per server; in `Night`).
/// The stacks themselves, behind a lock of their own: adding a frame takes a while, and a status read must never wait for it.
struct Slot {
    stack: Option<LiveStack>,
    undo: Option<LiveStack>,
}

pub struct Shared {
    inner: Mutex<Inner>,
    slot: Mutex<Slot>,
    seq: AtomicU64,
}

impl Default for Shared {
    fn default() -> Self {
        Shared { inner: Mutex::new(Inner { session: 0, status: None, undo_at: None, jpeg: None, stretch: Stretch::Auto, colour: Colour::Natural, skip_tagged: false }), slot: Mutex::new(Slot { stack: None, undo: None }), seq: AtomicU64::new(0) }
    }
}

fn unix_now() -> f64 { crate::night::unix_now() }

impl Shared {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> { self.inner.lock().unwrap_or_else(|e| e.into_inner()) }
    fn slot(&self) -> std::sync::MutexGuard<'_, Slot> { self.slot.lock().unwrap_or_else(|e| e.into_inner()) }

    pub fn status(&self) -> Option<LiveStackStatus> {
        let mut g = self.lock();
        if g.undo_at.is_some_and(|t| t.elapsed() > UNDO_WINDOW) {
            g.undo_at = None;
        }
        let undo = g.undo_at.map(|t| unix_now() + (UNDO_WINDOW.as_secs_f64() - t.elapsed().as_secs_f64()).max(0.0));
        let (stretch, colour) = (g.stretch, g.colour);
        g.status.clone().map(|mut s| {
            s.undo_until_unix = undo;
            s.stretch = stretch.name();
            s.colour_mode = colour.name();
            s
        })
    }

    pub fn picture(&self) -> Option<Arc<Vec<u8>>> { self.lock().jpeg.clone() }

    fn active(&self) -> bool { self.lock().status.as_ref().is_some_and(|s| s.state == "running") }
}

fn display_of(stretch: Stretch, colour: Colour) -> Display {
    let mut d = Display::default();
    d.strength = stretch.strength();
    d.colour = match colour { Colour::Natural => ColourMode::Natural, Colour::Vivid => ColourMode::Vivid, Colour::Mono => ColourMode::Mono };
    d
}

/// The stretched stack as a JPEG no wider than `SHOW_MAX_W` (a block mean, so the noise falls with the size).
fn render(stack: &LiveStack, stretch: Stretch, colour: Colour) -> Option<Vec<u8>> {
    let snap = stack.snapshot(&display_of(stretch, colour));
    let p = snap.picture;
    let (w, h, ch) = (p.width, p.height, p.channels);
    if w == 0 || h == 0 || p.data8.len() < w * h * ch {
        return None;
    }
    let k = w.div_ceil(SHOW_MAX_W).max(1);
    let (ow, oh) = (w / k, h / k);
    let mut rgb = Vec::with_capacity(ow * oh * 3);
    for y in 0..oh {
        for x in 0..ow {
            let mut sum = [0u32; 3];
            for dy in 0..k {
                for dx in 0..k {
                    let i = ((y * k + dy) * w + x * k + dx) * ch;
                    for c in 0..3 {
                        sum[c] += p.data8[i + if ch == 3 { c } else { 0 }] as u32;
                    }
                }
            }
            let n = (k * k) as u32;
            rgb.extend(sum.iter().map(|s| (s / n) as u8));
        }
    }
    let mut out = Vec::new();
    jpeg_encoder::Encoder::new(&mut out, 85).encode(&rgb, ow as u16, oh as u16, jpeg_encoder::ColorType::Rgb).ok()?;
    Some(out)
}

fn refuse(key: &str, params: &[(&str, String)]) -> String { crate::msg::keyed(key, params) }

/// Starts the stack and the sequence of frames it takes. `Err` is the English refusal (a key is behind it).
pub async fn start(st: &AppState, exposure_s: f64, target: Option<(String, String)>, skip_tagged: bool) -> Result<LiveStackStatus, String> {
    if !(MIN_EXPOSURE_S..=MAX_EXPOSURE_S).contains(&exposure_s) {
        return Err(refuse("error.a_live_stack_frame_is_0_1", &[("max", format!("{MAX_EXPOSURE_S}"))]));
    }
    let shared = &st.opts.night.live_stack;
    if shared.active() {
        return Err(refuse("error.a_live_stack_is_already_running", &[]));
    }
    let night = &st.opts.night;
    let Some(dirs) = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return Err(refuse("error.a_live_stack_needs_the_capture_drive", &[])) };
    st.engine.call(Command::SetControl { id: "exposure_us".into(), value: exposure_s * 1e6 }).await?;
    st.engine.call(Command::CaptureBursts { name: Some("live_stack".into()), frames: Some(FRAMES_UNTIL_STOPPED), seconds: None, interval_s: None, bursts: None, format: Some("fits".into()), on_full: None, home_when_done: false, until_stopped: false, filter: None }).await?;
    let session = {
        let mut g = shared.lock();
        g.session += 1;
        g.undo_at = None;
        g.jpeg = None;
        g.skip_tagged = skip_tagged;
        g.status = Some(LiveStackStatus {
            state: "running", started_unix: unix_now(), frame_s: exposure_s, frames_added: 0, frames_rejected: 0, rejected_few_stars: 0, rejected_star_loss: 0, rejected_no_match: 0,
            rejected_in_a_row: 0, frames_skipped_tagged: 0, skip_tagged, reset_suggested: false, total_exposure_s: 0.0, stars: 0, width: 0, height: 0, stretch: g.stretch.name(), colour_mode: g.colour.name(), colour: false,
            picture_seq: shared.seq.fetch_add(1, Ordering::Relaxed) + 1, undo_until_unix: None, last_snapshot: None, message: None,
            target_id: target.as_ref().map(|t| t.0.clone()), target: target.map(|t| t.1), restarts: 0, restarted: None,
        });
        g.session
    };
    {
        let mut sl = shared.slot();
        sl.stack = None;
        sl.undo = None;
    }
    let (st2, data_dir) = (st.clone(), dirs.data_dir.clone());
    tokio::spawn(async move { worker(st2, session, data_dir).await });
    Ok(shared.status().expect("just set"))
}

/// Ends the sequence; the stack stays on screen.
pub async fn stop(st: &AppState) -> Result<(), String> {
    st.engine.call(Command::CaptureStop).await.map(|_| ())
}

fn is_fits(f: &str) -> bool { f.to_ascii_lowercase().ends_with(".fits") }

async fn worker(st: AppState, session: u64, data_dir: std::path::PathBuf) {
    let shared = &st.opts.night.live_stack;
    let started = Instant::now();
    let mut idle_since: Option<Instant> = None;
    let mut seen_running = false;
    // the folder of this sequence (the status names it while frames are taken), the frames added so far, and the size each file had at the last look:
    // a file whose size has not changed since then is whole
    let mut folder: Option<std::path::PathBuf> = None;
    let mut done: std::collections::HashSet<String> = Default::default();
    let mut sizes: std::collections::HashMap<String, u64> = Default::default();
    let mut watch = Watch::default();
    loop {
        if shared.lock().session != session {
            return;
        }
        let now_status = st.engine.status_now();
        if let Some(m) = now_status.mount.as_ref() {
            let p = m.pointing.as_ref().map(|p| (p.ra_hours, p.dec_deg, p.age_s));
            if let Some(why) = watch.look(started.elapsed(), now_status.flip.is_some(), m.slewing == Some(true), p, moved_limit_deg(&now_status)) {
                let (sh, dd) = (st.opts.night.clone(), data_dir.clone());
                let _ = tokio::task::spawn_blocking(move || restart(&sh.live_stack, session, &dd, why)).await;
            }
        }
        let c = now_status.capture;
        if c.state != "idle" {
            seen_running = true;
            idle_since = None;
        } else if idle_since.is_none() {
            idle_since = Some(Instant::now());
        }
        if folder.is_none() && seen_running {
            folder = c.file.as_deref().and_then(|f| std::path::Path::new(f).parent().map(|_| f)).map(|f| data_dir.join(f)).filter(|p| p.is_dir());
        }
        // the sequence ended (or never showed itself) and the frames that were whole in the last seconds had their chance; a backlog that is still waiting is left (saved, not stacked)
        let over = idle_since.is_some_and(|t| t.elapsed() > Duration::from_secs(if seen_running { 3 } else { 20 }));
        if over && (seen_running || started.elapsed() > Duration::from_secs(20)) {
            let mut g = shared.lock();
            if g.session == session {
                if let Some(s) = g.status.as_mut() {
                    s.state = "stopped";
                    if s.frames_added == 0 && s.frames_rejected == 0 {
                        s.message = Some(crate::msg::keyed("error.the_live_stack_never_got_a_frame", &[]));
                    }
                }
            }
            return;
        }
        if let Some(dir) = folder.clone() {
            let mut ready: Vec<String> = Vec::new();
            if let Ok(rd) = std::fs::read_dir(&dir) {
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !is_fits(&name) || done.contains(&name) {
                        continue;
                    }
                    let len = e.metadata().map(|m| m.len()).unwrap_or(0);
                    if len > 0 && sizes.insert(name.clone(), len) == Some(len) {
                        ready.push(name);
                    }
                }
            }
            ready.sort();
            // the oldest whole frame first; the rest wait for the next look (one frame at a time keeps the stack and the status in step)
            if let Some(name) = ready.into_iter().next() {
                done.insert(name.clone());
                sizes.remove(&name);
                let (sh, path) = (st.opts.night.clone(), dir.join(&name));
                if let Ok(Err(e)) = tokio::task::spawn_blocking(move || add_file(&sh.live_stack, session, &path)).await {
                    fail(shared, session, &e);
                    return;
                }
                continue;
            }
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

fn fail(shared: &Shared, session: u64, e: &str) {
    let mut g = shared.lock();
    if g.session == session {
        if let Some(s) = g.status.as_mut() {
            s.state = "failed";
            s.message = Some(e.to_string());
        }
    }
}

/// Reads one frame (a FITS the engine wrote; it may take a moment to be whole) and adds it.
fn add_file(shared: &Shared, session: u64, path: &std::path::Path) -> Result<(), String> {
    let mut last = String::new();
    let read = (0..6).find_map(|i| {
        if i > 0 {
            std::thread::sleep(Duration::from_millis(250));
        }
        match skyctl_stack::fits::read_planes(path) {
            Ok(r) => Some(r),
            Err(e) => {
                last = e;
                None
            }
        }
    });
    let Some((w, h, mut planes, cards)) = read else { return Err(last) };
    // a frame that was taken while something was off (`SKYFLAGS`): left out of the stack when the stack was started to do so; the file is not touched
    if shared.lock().skip_tagged && !skyctl_capture::fits::read_flags(path).is_empty() {
        let mut g = shared.lock();
        if g.session == session {
            if let Some(s) = g.status.as_mut() { s.frames_skipped_tagged += 1; }
        }
        return Ok(());
    }
    let card = |k: &str| cards.iter().find(|c| c.0 == k).map(|c| c.1.clone());
    let exposure = card("EXPTIME").and_then(|v| v.trim().parse::<f64>().ok()).unwrap_or(0.0);
    let bayer = card("BAYERPAT").and_then(|b| Bayer::from_name(&b));
    let layout = bayer.map_or(Layout::Mono, Layout::Bayer);
    let px = planes.swap_remove(0);
    let mut sl = shared.slot();
    let (stretch, colour) = {
        let g = shared.lock();
        if g.session != session {
            return Ok(());
        }
        (g.stretch, g.colour)
    };
    // a frame of another size or layout starts a new stack (another camera, a binning)
    let fits = sl.stack.as_ref().is_some_and(|k| k.config().width == w && k.config().height == h && k.config().layout == layout);
    if !fits {
        let mut cfg = LiveConfig::new(w, h, layout);
        cfg.threads = 1;
        sl.stack = Some(LiveStack::new(cfg).map_err(|e| e.to_string())?);
    }
    let stack = sl.stack.as_mut().expect("set above");
    let outcome = stack.add(Pixels::F32(&px), exposure).map_err(|e| e.to_string())?;
    let stats = stack.stats().clone();
    // the stretch and the JPEG of a big stack take a moment: with the stack's lock held (it is one worker), never the status's
    let jpeg = render(stack, stretch, colour);
    drop(sl);
    let mut g = shared.lock();
    if g.session != session {
        return Ok(());
    }
    if let Some(j) = jpeg {
        g.jpeg = Some(Arc::new(j));
    } else if !fits {
        g.jpeg = None;
    }
    let seq = shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
    if let Some(s) = g.status.as_mut() {
        s.frames_added = stats.frames_added;
        s.frames_rejected = stats.frames_rejected;
        s.rejected_few_stars = stats.rejected_by_reason[Reason::TooFewStars.index_pub()];
        s.rejected_star_loss = stats.rejected_by_reason[Reason::StarLoss.index_pub()];
        s.rejected_no_match = stats.rejected_by_reason[Reason::NoMatch.index_pub()];
        s.rejected_in_a_row = match outcome { AddOutcome::Added { .. } => 0, AddOutcome::Rejected { .. } => s.rejected_in_a_row + 1 };
        s.reset_suggested = s.rejected_in_a_row >= SUGGEST_RESET_AFTER;
        s.total_exposure_s = stats.exposure_s;
        s.stars = stats.reference_stars;
        (s.width, s.height, s.colour) = (w, h, bayer.is_some());
        s.picture_seq = seq;
        s.message = None;
    }
    Ok(())
}

/// Start again: the next frame becomes the reference. The old stack is kept for `UNDO_WINDOW` (a Reset by mistake); no raw frame is touched.
pub fn reset(shared: &Shared) -> Result<(), String> {
    let mut sl = shared.slot();
    let Some(old) = sl.stack.take() else { return Err(refuse("error.there_is_no_live_stack_to_reset", &[])) };
    let fresh = LiveStack::new(old.config().clone()).map_err(|e| e.to_string())?;
    sl.undo = Some(old);
    sl.stack = Some(fresh);
    drop(sl);
    let mut g = shared.lock();
    g.undo_at = Some(Instant::now());
    g.jpeg = None;
    let seq = shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
    if let Some(s) = g.status.as_mut() {
        s.frames_added = 0;
        s.frames_rejected = 0;
        s.rejected_few_stars = 0;
        s.rejected_star_loss = 0;
        s.rejected_no_match = 0;
        s.rejected_in_a_row = 0;
        s.frames_skipped_tagged = 0;
        s.reset_suggested = false;
        s.total_exposure_s = 0.0;
        s.stars = 0;
        s.picture_seq = seq;
    }
    Ok(())
}

/// The stack starts again because the pointing changed: the old stack is saved as a snapshot (when it has frames), the new one starts at the next
/// frame, and the target's name goes (it was the old pointing's). Nothing is sent to the mount and no raw frame is touched.
fn restart(shared: &Shared, session: u64, data_dir: &std::path::Path, why: Moved) {
    if shared.lock().session != session {
        return;
    }
    let (frames, target) = shared.lock().status.as_ref().map_or((0, None), |s| (s.frames_added, s.target.clone()));
    let snap = if frames > 0 { snapshot(shared, data_dir).ok() } else { None };
    let _ = reset(shared);
    let mut g = shared.lock();
    if g.session != session {
        return;
    }
    if let Some(s) = g.status.as_mut() {
        s.restarts += 1;
        s.target = None;
        s.target_id = None;
        s.restarted = Some(Restarted {
            reason: match why { Moved::Away(_) => "moved", Moved::Flip => "flip" },
            at_unix: unix_now(), frames, snapshot: snap, target,
            moved_deg: match why { Moved::Away(d) => Some((d * 100.0).round() / 100.0), Moved::Flip => None },
        });
    }
}

/// Takes a Reset back (within `UNDO_WINDOW`). Frames added to the new stack since are left out.
pub fn undo(shared: &Shared) -> Result<(), String> {
    let mut sl = shared.slot();
    let (at, stretch, colour) = { let g = shared.lock(); (g.undo_at, g.stretch, g.colour) };
    let Some(old) = sl.undo.take().filter(|_| at.is_some_and(|t| t.elapsed() <= UNDO_WINDOW)) else { return Err(refuse("error.nothing_to_undo_on_the_live_stack", &[])) };
    let stats = old.stats().clone();
    let jpeg = render(&old, stretch, colour);
    sl.stack = Some(old);
    drop(sl);
    let mut g = shared.lock();
    g.undo_at = None;
    g.jpeg = jpeg.map(Arc::new);
    let seq = shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
    if let Some(s) = g.status.as_mut() {
        s.frames_added = stats.frames_added;
        s.frames_rejected = stats.frames_rejected;
        s.rejected_few_stars = stats.rejected_by_reason[Reason::TooFewStars.index_pub()];
        s.rejected_star_loss = stats.rejected_by_reason[Reason::StarLoss.index_pub()];
        s.rejected_no_match = stats.rejected_by_reason[Reason::NoMatch.index_pub()];
        s.rejected_in_a_row = 0;
        s.reset_suggested = false;
        s.total_exposure_s = stats.exposure_s;
        s.stars = stats.reference_stars;
        s.picture_seq = seq;
    }
    Ok(())
}

/// Changes how the stack is shown (never the stack itself) and draws the picture again.
pub fn set_display(shared: &Shared, stretch: Option<Stretch>, colour: Option<Colour>) {
    let sl = shared.slot();
    let (s, c) = {
        let mut g = shared.lock();
        if let Some(s) = stretch {
            g.stretch = s;
        }
        if let Some(c) = colour {
            g.colour = c;
        }
        (g.stretch, g.colour)
    };
    let j = sl.stack.as_ref().filter(|k| !k.is_empty()).and_then(|k| render(k, s, c));
    drop(sl);
    let mut g = shared.lock();
    if let Some(j) = j {
        g.jpeg = Some(Arc::new(j));
        let seq = shared.seq.fetch_add(1, Ordering::Relaxed) + 1;
        if let Some(st) = g.status.as_mut() {
            st.picture_seq = seq;
        }
    }
}

/// Saves the stacked picture: a PNG (what is on screen, full size) and a float FITS (the linear stack, its header says it is a live stack), under
/// `stacks/<day>/` of the capture folder. Returns the PNG's path relative to that folder.
pub fn snapshot(shared: &Shared, data_dir: &std::path::Path) -> Result<String, String> {
    let (picture, planes, stats, (w, h)) = {
        let sl = shared.slot();
        let (stretch, colour) = { let g = shared.lock(); (g.stretch, g.colour) };
        let Some(stack) = sl.stack.as_ref().filter(|k| !k.is_empty()) else { return Err(refuse("error.the_live_stack_has_no_frame_yet", &[])) };
        let snap = stack.snapshot(&display_of(stretch, colour));
        let planes: Vec<Vec<f32>> = (0..stack.config().planes()).filter_map(|c| stack.plane(c).map(|p| p.0.to_vec())).collect();
        (snap.picture, planes, stack.stats().clone(), (stack.config().width, stack.config().height))
    };
    let (day, time) = crate::layout::local_stamp_now();
    let dir = data_dir.join("stacks").join(&day);
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = format!("live_stack_{time}");
    let png_path = dir.join(format!("{stem}.png"));
    {
        let file = std::fs::File::create(&png_path).map_err(|e| e.to_string())?;
        let mut enc = png::Encoder::new(std::io::BufWriter::new(file), w as u32, h as u32);
        enc.set_color(if picture.channels == 3 { png::ColorType::Rgb } else { png::ColorType::Grayscale });
        enc.set_depth(png::BitDepth::Eight);
        let mut wr = enc.write_header().map_err(|e| e.to_string())?;
        wr.write_image_data(&picture.data8).map_err(|e| e.to_string())?;
    }
    let extra = vec![
        ("LIVESTCK".to_string(), "T".to_string(), "a live stack: a display product, the raw frames are kept".to_string()),
        ("NFRAMES".to_string(), stats.frames_added.to_string(), "frames in the stack".to_string()),
        ("NREJECT".to_string(), stats.frames_rejected.to_string(), "frames left out".to_string()),
        ("EXPTIME".to_string(), format!("{:.3}", stats.exposure_s), "total exposure of the frames in the stack, s".to_string()),
    ];
    let refs: Vec<&[f32]> = planes.iter().map(|p| p.as_slice()).collect();
    skyctl_stack::fits::write_planes(&dir.join(format!("{stem}.fits")), w, h, &refs, true, &extra).map_err(|e| e.to_string())?;
    let rel = format!("stacks/{day}/{stem}.png");
    if let Some(s) = shared.lock().status.as_mut() {
        s.last_snapshot = Some(rel.clone());
    }
    Ok(rel)
}

trait ReasonIndex {
    fn index_pub(self) -> usize;
}
impl ReasonIndex for Reason {
    fn index_pub(self) -> usize { Reason::ALL.iter().position(|r| *r == self).unwrap_or(0) }
}

#[cfg(test)]
mod tests {
    use crate::planrun::tests::{call, rig};
    use axum::http::StatusCode;
    use serde_json::json;
    use std::time::{Duration, Instant};

    async fn until_status(r: &crate::planrun::tests::Rig, what: &str, ok: impl Fn(&serde_json::Value) -> bool) -> serde_json::Value {
        let t0 = Instant::now();
        loop {
            let s = call(&r.app, "GET", "/api/live-stack", json!({})).await.1;
            if ok(&s) {
                return s;
            }
            assert!(t0.elapsed().as_secs() < (30.0 * crate::engine::test_slack()) as u64, "{what}: {s} {}", call(&r.app, "GET", "/api/status", json!({})).await.1["capture"]);
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
    }

    /// Start on the simulated star field: frames land, are aligned and added, the picture is a JPEG, a Reset can be taken back, a Snapshot saves a
    /// PNG and a FITS, and Stop ends the sequence with the stack still there. Every frame is also on the drive.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_live_stack_adds_frames_shows_a_picture_resets_undoes_and_saves() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("livestack").await;
        assert_eq!(call(&r.app, "GET", "/api/live-stack", json!({})).await.1["state"], "idle");
        assert_eq!(call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.0 })).await.0, StatusCode::BAD_REQUEST);
        assert_eq!(call(&r.app, "PUT", "/api/camera/control", json!({ "id": "sim_scene", "value": 4 })).await.0, StatusCode::OK);
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(call(&r.app, "POST", "/api/live-stack/start", json!({})).await.0, StatusCode::CONFLICT);
        let s = until_status(&r, "no two frames", |s| s["frames_added"].as_u64().unwrap_or(0) >= 2).await;
        assert_eq!(s["state"], "running");
        assert!(s["stars"].as_u64().unwrap() >= 8, "{s}");
        // the picture
        let req = axum::http::Request::builder().uri("/api/live-stack/picture").body(axum::body::Body::empty()).unwrap();
        let resp = tower::ServiceExt::oneshot(r.app.clone(), req).await.unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let b = axum::body::to_bytes(resp.into_body(), 1 << 24).await.unwrap();
        assert_eq!(&b[..2], &[0xFF, 0xD8]);
        // display
        assert_eq!(call(&r.app, "PUT", "/api/live-stack/display", json!({ "stretch": "strong", "colour": "mono" })).await.1["colour_mode"], "mono");
        assert_eq!(call(&r.app, "PUT", "/api/live-stack/display", json!({ "stretch": "huge" })).await.0, StatusCode::BAD_REQUEST);
        // snapshot
        let (s, v) = call(&r.app, "POST", "/api/live-stack/snapshot", json!({})).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let png = r.dir.join("data").join(v["path"].as_str().unwrap());
        assert!(png.is_file() && png.with_extension("fits").is_file());
        // stop; the stack stays
        assert_eq!(call(&r.app, "POST", "/api/live-stack/stop", json!({})).await.0, StatusCode::OK);
        let s = until_status(&r, "never stops", |s| s["state"] == "stopped").await;
        let n = s["frames_added"].as_u64().unwrap();
        assert!(n >= 2);
        // reset and undo
        let s = call(&r.app, "POST", "/api/live-stack/reset", json!({})).await.1;
        assert_eq!(s["frames_added"], 0);
        assert!(s["undo_until_unix"].is_number());
        let s = call(&r.app, "POST", "/api/live-stack/undo", json!({})).await.1;
        assert_eq!(s["frames_added"], n);
        assert_eq!(call(&r.app, "POST", "/api/live-stack/undo", json!({})).await.0, StatusCode::BAD_REQUEST);
    }

    /// The option to leave out tagged frames (off by default): with a tag on, every frame the camera writes carries `SKYFLAGS`; a stack started with
    /// `skip_tagged` adds none of them and counts them, and one started without the option stacks them like any other frame. The files are never touched.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_live_stack_started_to_skip_tagged_frames_leaves_them_out_and_counts_them() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("livestack-tagged").await;
        assert_eq!(call(&r.app, "PUT", "/api/camera/control", json!({ "id": "sim_scene", "value": 4 })).await.0, StatusCode::OK);
        r.h.frame_tags.set_level("focus_suspect", true);
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2, "skip_tagged": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["skip_tagged"], true);
        let s = until_status(&r, "no tagged frame is counted", |s| s["frames_skipped_tagged"].as_u64().unwrap_or(0) >= 2).await;
        assert_eq!(s["frames_added"], 0, "a tagged frame is not stacked: {s}");
        assert_eq!(call(&r.app, "POST", "/api/live-stack/stop", json!({})).await.0, StatusCode::OK);
        until_status(&r, "never stops", |s| s["state"] == "stopped").await;
        // the default: the same tagged frames are stacked
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2 })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert_eq!(v["skip_tagged"], false);
        let s = until_status(&r, "no frame is added", |s| s["frames_added"].as_u64().unwrap_or(0) >= 2).await;
        assert_eq!(s["frames_skipped_tagged"], 0, "{s}");
        assert_eq!(call(&r.app, "POST", "/api/live-stack/stop", json!({})).await.0, StatusCode::OK);
        r.h.frame_tags.clear();
    }

    fn ms(n: u64) -> std::time::Duration { std::time::Duration::from_millis(n) }

    /// The watch of the pointing: the first pointing is the reference; a move past the limit counts only after it stayed for the hold and the mount stopped
    /// slewing; a stale pointing and a slew are not judged; a finished flip counts once and takes the next pointing as the reference.
    #[test]
    fn the_pointing_watch_restarts_for_a_move_that_stayed_and_for_a_flip() {
        use super::{Moved, Watch};
        let mut w = Watch::default();
        let here = Some((5.0, 10.0, 1.0));
        assert_eq!(w.look(ms(0), false, false, here, 0.2), None); // the reference
        assert_eq!(w.look(ms(1000), false, false, Some((5.0, 10.1, 1.0)), 0.2), None); // inside the limit
        let there = Some((5.0, 12.0, 1.0));
        assert_eq!(w.look(ms(2000), false, true, there, 0.2), None); // slewing: not judged
        assert_eq!(w.look(ms(3000), false, false, there, 0.2), None); // off the reference, not yet for the hold
        assert_eq!(w.look(ms(4000), false, false, Some((5.0, 12.0, 500.0)), 0.2), None); // an old reading is not trusted
        assert_eq!(w.look(ms(3500), false, false, here, 0.2), None); // came back: the hold starts again
        assert_eq!(w.look(ms(4000), false, false, there, 0.2), None);
        let moved = w.look(ms(7500), false, false, there, 0.2);
        assert!(matches!(moved, Some(Moved::Away(d)) if (d - 2.0).abs() < 0.01), "{moved:?}");
        assert_eq!(w.look(ms(8000), false, false, there, 0.2), None); // the new place is the reference
        // a flip: nothing while it runs, one answer when it is over, the pointing after it is the new reference
        assert_eq!(w.look(ms(9000), true, false, there, 0.2), None);
        assert_eq!(w.look(ms(9500), true, true, None, 0.2), None);
        assert_eq!(w.look(ms(10_000), false, false, there, 0.2), Some(Moved::Flip));
        assert_eq!(w.look(ms(11_000), false, false, there, 0.2), None);
    }

    /// Start from the map's object: refused while the mount points elsewhere, and a body is refused; after a Go to (the user's own) the stack is named after the
    /// object, and when the mount is sent elsewhere the stack starts again by itself: the old one saved as a snapshot, the name gone, the reason keyed.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_named_live_stack_starts_again_when_the_mount_points_elsewhere() {
        let _turn = crate::engine::real_time_turn().await;
        let r = rig("livestack-named").await;
        assert_eq!(call(&r.app, "PUT", "/api/camera/control", json!({ "id": "sim_scene", "value": 4 })).await.0, StatusCode::OK);
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2, "target_id": "body:Moon" })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "{v}");
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2, "target_id": "dso:M 31" })).await;
        assert_eq!(s, StatusCode::BAD_REQUEST, "the simulated mount does not point at M 31: {v}");
        assert!(v["error"].as_str().unwrap_or("").contains("degrees away"), "{v}");
        // the person's own Go to (a separate request), then the stack from the map
        let (s, v) = call(&r.app, "POST", "/api/mount/goto", json!({ "object_id": "dso:M 31", "confirm": true })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        let t0 = Instant::now();
        loop {
            let m = r.h.status_now().mount;
            if m.as_ref().is_some_and(|m| m.slewing != Some(true)) && m.and_then(|m| m.pointing).is_some_and(|p| skyctl_sky::separation::separation_deg(p.ra_hours, p.dec_deg, 0.7123, 41.27) < 1.0) {
                break;
            }
            assert!(t0.elapsed().as_secs() < (60.0 * crate::engine::test_slack()) as u64, "the Go to never ends");
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let (s, v) = call(&r.app, "POST", "/api/live-stack/start", json!({ "exposure_s": 0.2, "target_id": "dso:M 31" })).await;
        assert_eq!(s, StatusCode::OK, "{v}");
        assert!(v["target"].is_string() && v["target_id"] == "dso:M 31", "{v}");
        until_status(&r, "no frame", |s| s["frames_added"].as_u64().unwrap_or(0) >= 2).await;
        // the mount ends up elsewhere (the watch's wiring is the e2e's; here the restart itself): the old stack is saved, the name goes, the reason is kept
        let (shared, session) = (r.st.opts.night.clone(), r.st.opts.night.live_stack.lock().session);
        super::restart(&shared.live_stack, session, &r.dir.join("data"), super::Moved::Away(2.0));
        let s = until_status(&r, "no restart", |s| s["restarts"].as_u64().unwrap_or(0) >= 1).await;
        assert!(s["target"].is_null() && s["target_id"].is_null(), "{s}");
        assert_eq!(s["restarted"]["reason"], "moved");
        assert!(s["restarted"]["frames"].as_u64().unwrap() >= 2 && s["restarted"]["target"].is_string(), "{s}");
        let snap = r.dir.join("data").join(s["restarted"]["snapshot"].as_str().expect("the old stack is saved"));
        assert!(snap.is_file() && snap.with_extension("fits").is_file());
        assert_eq!(call(&r.app, "POST", "/api/live-stack/stop", json!({})).await.0, StatusCode::OK);
    }
}
