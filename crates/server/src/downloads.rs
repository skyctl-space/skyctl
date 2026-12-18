//! Downloads give way to the capture.
//!
//! A person downloading a recording from the file manager while another one is being written competes with it for the drive, the USB bus
//! and the Pi's CPU, and the capture buffer grows (reported 2026-12-18). The recording cannot be moved off the machine, the download can be
//! slowed. One governor, shared by every download route (`GET /files/*` and `GET /api/files/archive`):
//!
//! * at most `max_concurrent` downloads run at once; the others wait for their turn (they are not refused);
//! * the response body is paced: while a capture is running or still being written (`busy`), the downloads share `rate_busy` bytes per
//!   second; otherwise `rate_idle` (0 = no limit, the default). The state is read again before every pause step (at most 250 ms), so a
//!   download speeds up by itself when the recording ends.
//!
//! The pacing only wraps the body: ranges, resume and headers are those of tower-http's `ServeDir`, unchanged. Tokio's worker threads are
//! shared and nice is per thread, so no priority is set: the pause is the only lever, and it is enough because the cost is the bytes read.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use futures_util::StreamExt;
use serde::Serialize;
use tokio::time::Instant;

/// How often a paused download looks at the capture state again.
pub const STEP: Duration = Duration::from_millis(250);

pub const DEFAULT_MAX_CONCURRENT: usize = 2;
/// Total, while recording: 4 MB/s (a download of a 1 GB recording then takes 4 minutes instead of loading the Pi's bus).
pub const DEFAULT_RATE_BUSY: u64 = 4_000_000;

/// What the status says: present only while a download runs or waits.
#[derive(Clone, Serialize, Default, PartialEq, Debug, schemars::JsonSchema)]
pub struct DownloadsStatus {
    /// Downloads sending now.
    pub active: usize,
    /// Downloads waiting for a free place.
    pub waiting: usize,
    /// They are slowed because a capture is running or still being written.
    pub throttled: bool,
}

pub struct DownloadGovernor {
    sem: Arc<tokio::sync::Semaphore>,
    active: AtomicUsize,
    waiting: AtomicUsize,
    throttled: AtomicBool,
    /// Bytes per second shared by all downloads while a capture runs; 0 = no limit.
    rate_busy: u64,
    /// Bytes per second shared by all downloads otherwise; 0 = no limit.
    rate_idle: u64,
}

impl Default for DownloadGovernor {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_CONCURRENT, DEFAULT_RATE_BUSY, 0)
    }
}

impl DownloadGovernor {
    pub fn new(max_concurrent: usize, rate_busy: u64, rate_idle: u64) -> Self {
        DownloadGovernor { sem: Arc::new(tokio::sync::Semaphore::new(max_concurrent.max(1))), active: AtomicUsize::new(0), waiting: AtomicUsize::new(0), throttled: AtomicBool::new(false), rate_busy, rate_idle }
    }

    /// `SKYCTL_DOWNLOADS_MAX` (default 2), `SKYCTL_DOWNLOAD_RATE_RECORDING` (MB/s while recording, default 4, 0 = no limit),
    /// `SKYCTL_DOWNLOAD_RATE_IDLE` (MB/s otherwise, default 0 = no limit).
    pub fn from_env() -> Self {
        let mb = |name: &str, default: u64| -> u64 {
            std::env::var(name).ok().and_then(|v| v.trim().parse::<f64>().ok()).filter(|v| *v >= 0.0 && v.is_finite()).map(|v| (v * 1_000_000.0) as u64).unwrap_or(default)
        };
        let max = std::env::var("SKYCTL_DOWNLOADS_MAX").ok().and_then(|v| v.parse::<usize>().ok()).filter(|n| *n > 0).unwrap_or(DEFAULT_MAX_CONCURRENT);
        Self::new(max, mb("SKYCTL_DOWNLOAD_RATE_RECORDING", DEFAULT_RATE_BUSY), mb("SKYCTL_DOWNLOAD_RATE_IDLE", 0))
    }

    /// Waits for a place. The ticket frees it (and the count) when dropped, i.e. when the body ends or the client goes away.
    pub async fn admit(self: &Arc<Self>) -> Ticket {
        self.waiting.fetch_add(1, Ordering::SeqCst);
        let permit = self.sem.clone().acquire_owned().await.expect("the semaphore is never closed");
        self.waiting.fetch_sub(1, Ordering::SeqCst);
        self.active.fetch_add(1, Ordering::SeqCst);
        Ticket { gov: self.clone(), _permit: permit }
    }

    pub fn status(&self) -> Option<DownloadsStatus> {
        let (active, waiting) = (self.active.load(Ordering::SeqCst), self.waiting.load(Ordering::SeqCst));
        (active + waiting > 0).then(|| DownloadsStatus { active, waiting, throttled: active > 0 && self.throttled.load(Ordering::SeqCst) })
    }

    /// Bytes per second one download may use now, `None` = no limit.
    fn rate_per_stream(&self, busy: bool) -> Option<u64> {
        let total = if busy { self.rate_busy } else { self.rate_idle };
        self.throttled.store(busy && total > 0, Ordering::SeqCst);
        (total > 0).then(|| (total / self.active.load(Ordering::SeqCst).max(1) as u64).max(1))
    }

    /// The body of a download, paced. `busy` says whether a capture is running or being written (read again at every step).
    pub fn pace(self: &Arc<Self>, ticket: Ticket, body: Body, busy: impl Fn() -> bool + Send + 'static) -> Body {
        let st = Paced { inner: Box::pin(body.into_data_stream()), pacer: Pacer::default(), gov: self.clone(), busy: Box::new(busy), _ticket: ticket };
        Body::from_stream(futures_util::stream::unfold(st, |mut st| async move {
            match st.inner.next().await? {
                Ok(b) => {
                    st.wait_turn(b.len()).await;
                    Some((Ok(b), st))
                }
                Err(e) => Some((Err(std::io::Error::other(e)), st)),
            }
        }))
    }
}

pub struct Ticket {
    gov: Arc<DownloadGovernor>,
    _permit: tokio::sync::OwnedSemaphorePermit,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        if self.gov.active.fetch_sub(1, Ordering::SeqCst) == 1 {
            self.gov.throttled.store(false, Ordering::SeqCst);
        }
    }
}

/// The time at which the next chunk may go: every chunk costs `bytes / rate`.
#[derive(Default)]
struct Pacer {
    next: Option<Instant>,
}

impl Pacer {
    fn charge(&mut self, now: Instant, bytes: usize, rate: u64) {
        let start = self.next.map_or(now, |n| n.max(now));
        self.next = Some(start + Duration::from_secs_f64(bytes as f64 / rate as f64));
    }
    fn wait(&self, now: Instant) -> Duration {
        self.next.map_or(Duration::ZERO, |n| n.saturating_duration_since(now))
    }
    fn reset(&mut self) {
        self.next = None;
    }
}

struct Paced {
    inner: std::pin::Pin<Box<dyn futures_util::Stream<Item = Result<axum::body::Bytes, axum::Error>> + Send>>,
    pacer: Pacer,
    gov: Arc<DownloadGovernor>,
    busy: Box<dyn Fn() -> bool + Send>,
    _ticket: Ticket,
}

impl Paced {
    /// Holds the chunk just read until its share of the time has passed, looking at the capture state again every [`STEP`].
    async fn wait_turn(&mut self, bytes: usize) {
        let mut charged = false;
        loop {
            let now = Instant::now();
            let Some(rate) = self.gov.rate_per_stream((self.busy)()) else {
                self.pacer.reset(); // the recording ended: full speed at once
                return;
            };
            if !charged {
                self.pacer.charge(now, bytes, rate);
                charged = true;
            }
            let w = self.pacer.wait(now);
            if w.is_zero() {
                return;
            }
            tokio::time::sleep(w.min(STEP)).await;
        }
    }
}

/// A capture is running or its data is still on its way to the drive (buffer, stacker, a Stop that waits).
pub fn capture_busy(s: &crate::status::Status) -> bool {
    s.capture.state != "idle" || s.capture.buffer_queued > 0 || s.after_burst.stacking > 0 || s.capture.stopping.is_some()
}

/// Puts the downloads into a status (the HTTP side's, like the access state).
pub fn stamp(s: &mut crate::status::Status, g: &DownloadGovernor) {
    s.downloads = g.status();
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const CHUNK: usize = 64 * 1024;

    fn body_of(chunks: usize) -> Body {
        Body::from_stream(futures_util::stream::iter((0..chunks).map(|i| Ok::<_, std::io::Error>(vec![i as u8; CHUNK]))))
    }

    async fn drain(b: Body) -> Vec<u8> {
        axum::body::to_bytes(b, usize::MAX).await.unwrap().to_vec()
    }

    #[tokio::test(start_paused = true)]
    async fn while_a_capture_runs_the_bytes_flow_at_the_capped_rate_and_arrive_whole() {
        let g = Arc::new(DownloadGovernor::new(2, 1_000_000, 0));
        let t = g.admit().await;
        let t0 = Instant::now();
        let out = drain(g.pace(t, body_of(16), || true)).await; // 1 MiB at 1 MB/s
        let took = t0.elapsed().as_secs_f64();
        assert_eq!(out.len(), 16 * CHUNK);
        assert!(out.chunks(CHUNK).enumerate().all(|(i, c)| c.iter().all(|b| *b == i as u8)), "the bytes are the file's");
        assert!((1.0..1.2).contains(&took), "1 MiB at 1 MB/s takes about 1.05 s, took {took}");
    }

    #[tokio::test(start_paused = true)]
    async fn with_no_capture_a_download_is_not_slowed_at_all() {
        let g = Arc::new(DownloadGovernor::new(2, 1_000_000, 0));
        let t = g.admit().await;
        let t0 = Instant::now();
        let out = drain(g.pace(t, body_of(16), || false)).await;
        assert_eq!(out.len(), 16 * CHUNK);
        assert_eq!(t0.elapsed(), Duration::ZERO);
        assert_eq!(g.status(), None, "nothing is running any more");
    }

    #[tokio::test(start_paused = true)]
    async fn the_rate_follows_the_capture_state_while_the_download_runs() {
        let g = Arc::new(DownloadGovernor::new(2, 1_000_000, 0));
        let busy = Arc::new(AtomicBool::new(true));
        let t = g.admit().await;
        let b = busy.clone();
        let body = g.pace(t, body_of(32), move || b.load(Ordering::SeqCst)); // 2 MiB
        let t0 = Instant::now();
        let h = tokio::spawn(drain(body));
        tokio::time::sleep(Duration::from_secs(1)).await;
        assert_eq!(g.status(), Some(DownloadsStatus { active: 1, waiting: 0, throttled: true }));
        busy.store(false, Ordering::SeqCst); // the recording ends
        let out = h.await.unwrap();
        assert_eq!(out.len(), 32 * CHUNK);
        let took = t0.elapsed().as_secs_f64();
        assert!(took < 1.5, "after the recording the rest comes at once, took {took}");
    }

    #[tokio::test(start_paused = true)]
    async fn the_cap_is_shared_by_the_downloads_that_run() {
        let g = Arc::new(DownloadGovernor::new(2, 1_000_000, 0));
        let (a, b) = (g.admit().await, g.admit().await);
        let t0 = Instant::now();
        let (x, y) = tokio::join!(drain(g.pace(a, body_of(8), || true)), drain(g.pace(b, body_of(8), || true)));
        assert_eq!((x.len(), y.len()), (8 * CHUNK, 8 * CHUNK));
        let took = t0.elapsed().as_secs_f64();
        assert!((1.0..1.2).contains(&took), "two halves of 1 MB/s move 1 MiB in about a second, took {took}");
    }

    #[tokio::test(start_paused = true)]
    async fn a_third_download_waits_for_a_place_and_is_not_refused() {
        let g = Arc::new(DownloadGovernor::new(2, 0, 0));
        let (a, b) = (g.admit().await, g.admit().await);
        let g2 = g.clone();
        let third = tokio::spawn(async move { g2.admit().await });
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert!(!third.is_finished());
        assert_eq!(g.status(), Some(DownloadsStatus { active: 2, waiting: 1, throttled: false }));
        drop(a);
        let c = third.await.unwrap();
        drop((b, c));
        assert_eq!(g.status(), None);
    }

    #[test]
    fn a_dropped_download_frees_its_place() {
        let rt = tokio::runtime::Builder::new_current_thread().enable_time().build().unwrap();
        rt.block_on(async {
            let g = Arc::new(DownloadGovernor::new(1, 1_000_000, 0));
            let t = g.admit().await;
            let body = g.pace(t, body_of(4), || true);
            drop(body); // the client went away
            let _again = tokio::time::timeout(Duration::from_secs(1), g.admit()).await.expect("the place is free again");
        });
    }

    #[test]
    fn what_counts_as_busy() {
        let mut s = crate::status::Status::default();
        assert!(!capture_busy(&s));
        s.capture.buffer_queued = 3;
        assert!(capture_busy(&s));
        s.capture.buffer_queued = 0;
        s.after_burst.stacking = 1;
        assert!(capture_busy(&s));
        s.after_burst.stacking = 0;
        s.capture.state = "sequence";
        assert!(capture_busy(&s));
    }
}
