//! Memory: what the recorder and the stacker hold, what is free, and how big the capture buffer can be (issue #300, ADR 0035).
//!
//! Everything here reads `/proc` (Linux) and returns `None` elsewhere; the functions that decide take plain numbers so they are tested
//! without a machine.

use serde::Serialize;

/// Memory as the page shows it and the session log records it (all MB; `None` where the machine does not say).
#[derive(Clone, Debug, Default, PartialEq, Serialize, schemars::JsonSchema)]
pub struct MemoryStatus {
    pub total_mb: Option<u64>,
    /// `MemAvailable`: what a program can still get without the machine swapping. Shared memory (the frame ring) is NOT in it.
    pub available_mb: Option<u64>,
    /// `Shmem`: shared memory in use, which is the frame ring (the ring is mapped by the recorder and the stacker, counted once).
    pub shmem_mb: Option<u64>,
    /// The recorder's resident memory (which includes its part of the ring) and its proportional set size (the ring split between the
    /// processes that map it: the number to add up).
    pub app_rss_mb: Option<u64>,
    pub app_pss_mb: Option<u64>,
    /// The stacker (None while it is not connected), its resident memory now and its highest since it started.
    pub stacker_rss_mb: Option<u64>,
    pub stacker_peak_mb: Option<u64>,
    /// The stacker's PRIVATE memory (`RssAnon`: what it allocated itself, not the pages of the shared ring it maps, which are already counted
    /// as the ring), now and the highest sampled since it started. The headroom is made from these, not from the two above (2026-12-15: the
    /// ring's 4.9 GB counted twice shrank the next buffer to a sixth).
    pub stacker_private_mb: Option<u64>,
    pub stacker_private_peak_mb: Option<u64>,
    /// The frame ring of the recording that runs or is being stacked: its size, and how many frames it holds.
    pub ring_mb: Option<u64>,
    pub ring_frames: Option<usize>,
    /// Memory pressure: percent of the last 10 s in which some task waited for memory.
    pub psi_some_avg10: Option<f64>,
    /// The most the frame buffer of a recording started now may take (MB): 70 percent of what is free after setting aside what the stacker may
    /// still grow by. The same number the buffer is sized with, so the page can say what the buffer will be before a recording starts.
    pub buffer_ceiling_mb: Option<u64>,
}

fn kb(text: &str, key: &str) -> Option<u64> {
    text.lines().find(|l| l.starts_with(key))?.split_whitespace().nth(1)?.parse().ok()
}

/// `(MemTotal, MemAvailable, Shmem)` in MB from the text of `/proc/meminfo`.
pub fn parse_meminfo(text: &str) -> (Option<u64>, Option<u64>, Option<u64>) {
    (kb(text, "MemTotal:").map(|k| k / 1024), kb(text, "MemAvailable:").map(|k| k / 1024), kb(text, "Shmem:").map(|k| k / 1024))
}

/// `(VmRSS, VmHWM)` in MB from the text of `/proc/<pid>/status` (HWM is the highest resident size the process has had).
pub fn parse_status(text: &str) -> (Option<u64>, Option<u64>) {
    (kb(text, "VmRSS:").map(|k| k / 1024), kb(text, "VmHWM:").map(|k| k / 1024))
}

/// `(RssAnon, RssShmem)` in MB from the text of `/proc/<pid>/status` (Linux 4.5 and later): the process's own memory, and the shared pages it maps.
pub fn parse_status_private(text: &str) -> (Option<u64>, Option<u64>) {
    (kb(text, "RssAnon:").map(|k| k / 1024), kb(text, "RssShmem:").map(|k| k / 1024))
}

/// The highest private size sampled so far for the stacker with this pid (a new pid starts again).
pub fn track_private_peak(pid: u32, now_mb: u64) -> u64 {
    static PEAK: std::sync::Mutex<(u32, u64)> = std::sync::Mutex::new((0, 0));
    let mut g = PEAK.lock().unwrap_or_else(|e| e.into_inner());
    if g.0 != pid {
        *g = (pid, 0);
    }
    g.1 = g.1.max(now_mb);
    g.1
}

/// `Pss` in MB from the text of `/proc/<pid>/smaps_rollup`.
pub fn parse_pss(text: &str) -> Option<u64> {
    kb(text, "Pss:").map(|k| k / 1024)
}

/// Reads the memory of this machine, the recorder and (when its pid is known) the stacker. The PSS read walks every page of the process, so
/// callers sample every few seconds, not per frame.
pub fn sample(stacker_pid: Option<u32>) -> MemoryStatus {
    #[cfg(windows)]
    return crate::platform::memory::sample(stacker_pid);
    #[cfg(not(windows))]
    sample_proc(stacker_pid)
}

#[cfg(not(windows))]
fn sample_proc(stacker_pid: Option<u32>) -> MemoryStatus {
    let read = |p: &str| std::fs::read_to_string(p).ok();
    let (total_mb, available_mb, shmem_mb) = read("/proc/meminfo").map(|t| parse_meminfo(&t)).unwrap_or_default();
    let (app_rss_mb, _) = read("/proc/self/status").map(|t| parse_status(&t)).unwrap_or_default();
    let app_pss_mb = read("/proc/self/smaps_rollup").and_then(|t| parse_pss(&t));
    let (stacker_rss_mb, stacker_peak_mb) = stacker_pid.and_then(|p| read(&format!("/proc/{p}/status"))).map(|t| parse_status(&t)).unwrap_or_default();
    let (stacker_private_mb, stacker_private_peak_mb) = match (stacker_pid, stacker_pid.and_then(|p| read(&format!("/proc/{p}/status")))) {
        (Some(pid), Some(t)) => match parse_status_private(&t).0 {
            Some(a) => (Some(a), Some(track_private_peak(pid, a))),
            None => (None, None),
        },
        _ => (None, None),
    };
    let psi = read("/proc/pressure/memory").unwrap_or_default();
    let psi_some_avg10 = psi.lines().find(|l| l.starts_with("some")).and_then(|l| l.split_whitespace().find_map(|w| w.strip_prefix("avg10=")?.parse::<f64>().ok()));
    let mut m = MemoryStatus { total_mb, available_mb, shmem_mb, app_rss_mb, app_pss_mb, stacker_rss_mb, stacker_peak_mb, stacker_private_mb, stacker_private_peak_mb, ring_mb: None, ring_frames: None, psi_some_avg10, buffer_ceiling_mb: None };
    m.buffer_ceiling_mb = available_mb.map(|a| buffer_ceiling_mb(a, stacker_headroom_mb(&m)));
    m
}

/// The most the stacker's own memory can ever be (MB): the service is killed above `MemoryMax=2560M` (`packaging/skyctl-stack.service`).
pub const STACKER_PRIVATE_LIMIT_MB: u64 = 2560;

/// What the stacker may still grow by: its highest PRIVATE size so far less its private size now: memory that looks free but is about to be
/// taken by the next stack. The shared ring it maps is not in it (the ring is counted as the buffer). Zero while nothing is known; a kernel
/// that does not report `RssAnon` falls back to the resident sizes, which count the ring, and the sizing then caps that by [`stacker_private_bound_mb`].
pub fn stacker_headroom_mb(m: &MemoryStatus) -> u64 {
    let grow = match (m.stacker_private_peak_mb, m.stacker_private_mb, m.stacker_peak_mb, m.stacker_rss_mb) {
        (Some(peak), Some(now), _, _) => peak.saturating_sub(now),
        (_, _, Some(peak), Some(now)) => peak.saturating_sub(now),
        _ => 0,
    };
    grow.min(STACKER_PRIVATE_LIMIT_MB)
}

/// An upper bound on what the stacker allocates itself for a burst (MB), from what `crates/stack` does: the binned frames of the burst kept in RAM
/// (a quarter of the pixels, 4 bytes each, so half a 16-bit frame, up to its 1024 MB cache), 2 workers' full-size f32 planes (7 each) and the
/// accumulators and masks (3 more), 25 percent and 256 MB over. For the 2026-12-15 burst (300 frames of 5.46 MB) it is 1.5 GB, and the
/// stacker measured 0.9 GB.
pub fn stacker_private_bound_mb(frame_bytes: u64, burst_frames: f64) -> u64 {
    let frame_mb = frame_bytes as f64 / 1048576.0;
    let cache = (burst_frames * frame_mb / 2.0).min(1024.0);
    let planes = 17.0 * 2.0 * frame_mb;
    (((cache + planes) * 1.25 + 256.0).ceil() as u64).min(STACKER_PRIVATE_LIMIT_MB)
}

/// The most a frame buffer may take: 70 percent of the free memory after the stacker's headroom (MB).
pub fn buffer_ceiling_mb(available_mb: u64, stacker_headroom_mb: u64) -> u64 {
    available_mb.saturating_sub(stacker_headroom_mb) * 7 / 10
}

/// How big the capture buffer is for one sequence, and whether it holds two bursts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BufferPlan {
    pub frames: usize,
    /// Frames two bursts take plus a few spare (None: the sequence has no bursts of a known length, so nothing to compare with).
    pub two_bursts: Option<usize>,
    /// The sequence's burst fits twice: the next burst never overwrites the one being stacked.
    pub holds_two: bool,
    /// What stopped the buffer from being bigger: "memory" (free memory), "setting" (the configured size) or "" (nothing).
    pub limit: &'static str,
}

/// Frames of slack on top of two bursts (the frame in flight, the one the writer holds).
pub const SPARE_FRAMES: usize = 8;

/// The buffer for a sequence, decided ONCE when it starts and kept until it ends (nothing re-measures it while it runs: a buffer that shrank
/// under memory pressure, which the recorder itself caused, took the stacks away one by one on 2026-12-09).
///
/// * the configured size, but at least two bursts (plus spare) when the memory allows: two bursts is what lets the next burst be captured while
///   the last one is stacked, so a small setting no longer silently turns a stacking recording into video;
/// * never more than 70 percent of what is free, after setting aside what the stacker is known to grow by;
/// * at least 4 frames, at most 200 000.
pub fn plan_buffer(frame_bytes: u64, configured_mb: u64, available_mb: Option<u64>, stacker_headroom_mb: u64, burst_frames: Option<f64>) -> BufferPlan {
    let fb = frame_bytes.max(1);
    let two = burst_frames.filter(|b| *b > 0.0).map(|b| 2 * (b.ceil() as usize) + SPARE_FRAMES);
    let mut budget = configured_mb * 1024 * 1024;
    let mut limit = "";
    if let Some(t) = two {
        let need = t as u64 * fb;
        if need > budget {
            budget = need;
            limit = "setting";
        }
    }
    if let Some(avail) = available_mb {
        // what the stacker has been seen to grow by never counts for more than it can need for this burst (a stale or inflated reading must
        // not shrink the buffer below two bursts), and two bursts are kept whenever free memory alone allows them
        let headroom = burst_frames.filter(|b| *b > 0.0).map_or(stacker_headroom_mb, |b| stacker_headroom_mb.min(stacker_private_bound_mb(fb, b)));
        let mut cap = buffer_ceiling_mb(avail, headroom) * 1024 * 1024;
        if let Some(t) = two {
            if t as u64 * fb <= buffer_ceiling_mb(avail, 0) * 1024 * 1024 {
                cap = cap.max(t as u64 * fb);
            }
        }
        if cap < budget {
            budget = cap;
            limit = "memory";
        }
    }
    let frames = (budget / fb).clamp(4, 200_000) as usize;
    let holds_two = two.map_or(true, |t| frames >= t);
    if holds_two && limit == "setting" {
        limit = "";
    }
    BufferPlan { frames, two_bursts: two, holds_two, limit }
}

/// The sentence for a buffer that cannot hold two bursts: the numbers, and what to change.
pub fn too_small_text(plan: &BufferPlan, frame_bytes: u64, burst_frames: f64, available_mb: Option<u64>) -> String {
    let mb = |frames: usize| (frames as u64 * frame_bytes).div_ceil(1024 * 1024);
    let need = plan.two_bursts.unwrap_or(0);
    let mut s = format!(
        "The RAM buffer holds {} frames ({} MB) and a burst is {:.0} frames, so it cannot hold two bursts (it needs {need} frames, {} MB). Stacking from memory needs room for the burst being stacked and the next one: bursts that cannot wait are written as video instead, which fills the drive. ",
        plan.frames, mb(plan.frames), burst_frames, mb(need));
    match (plan.limit, available_mb) {
        ("memory", Some(a)) => s.push_str(&format!("Free memory is the limit ({a} MB free, the buffer may take 70 percent of it): close other programs, restart the recorder and the stacker, or take fewer frames per burst (at most {}), a smaller region or binning.", plan.frames.saturating_sub(SPARE_FRAMES) / 2)),
        _ => s.push_str(&format!("Raise the RAM buffer in Settings, Advanced to at least {} MB, or take fewer frames per burst (at most {}).", mb(need), plan.frames.saturating_sub(SPARE_FRAMES) / 2)),
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const FRAME: u64 = 2_457_600; // 1280 x 960 x 16 bit

    #[test]
    fn the_buffer_grows_to_two_bursts_when_the_memory_allows_it() {
        // the 2026-12-09 case: a 1024 MB setting and 300-frame bursts of 2.3 MB hold 436 frames, two bursts need 608
        let p = plan_buffer(FRAME, 1024, Some(6000), 0, Some(300.0));
        assert!(p.holds_two && p.frames >= 608, "{p:?}");
        assert_eq!(p.two_bursts, Some(608));
        assert_eq!(p.limit, "");
    }

    #[test]
    fn a_61_megapixel_frame_gets_a_small_buffer_and_the_sentence_says_what_to_change() {
        // a QHY600 frame: 9600 x 6422 x 2 bytes = 117.6 MB. The default 1024 MB holds 8 of them whatever the computer, and 4 are kept even when memory is short.
        let qhy600: u64 = 9600 * 6422 * 2;
        let p = plan_buffer(qhy600, 1024, Some(6000), 0, None);
        assert_eq!((p.frames, p.limit), (8, ""), "{p:?}");
        let p = plan_buffer(qhy600, 1024, Some(900), 0, None);
        assert!(p.frames >= 4 && p.frames < 8 && p.limit == "memory", "a small computer: the memory ceiling ({p:?})");
        let p = plan_buffer(qhy600, 1024, Some(300), 0, None);
        assert_eq!(p.frames, 4, "never fewer than 4, even where that is more than the memory allows (472 MB of 300 MB free): the recorder then waits for the drive ({p:?})");
        // a stacking burst of 100 frames needs two bursts: 207 frames, 24 GB: it does not fit and the text says what to do
        let p = plan_buffer(qhy600, 1024, Some(6000), 0, Some(100.0));
        assert!(!p.holds_two, "{p:?}");
        let text = too_small_text(&p, qhy600, 100.0, Some(6000));
        assert!(text.contains("cannot hold two bursts") && text.contains("fewer frames per burst"), "{text}");
    }

    #[test]
    fn the_ceiling_the_status_shows_is_the_one_the_buffer_is_sized_with() {
        // a page that says what the buffer will be must agree with plan_buffer: same ceiling, same frames
        let m = MemoryStatus { available_mb: Some(4033), stacker_peak_mb: Some(900), stacker_rss_mb: Some(300), ..Default::default() };
        let ceiling = buffer_ceiling_mb(4033, stacker_headroom_mb(&m));
        assert_eq!(ceiling, (4033 - 600) * 7 / 10);
        let p = plan_buffer(FRAME, 64_000, Some(4033), 600, None);
        assert_eq!(p.frames as u64, ceiling * 1024 * 1024 / FRAME);
    }

    #[test]
    fn the_buffer_never_takes_more_than_70_percent_of_what_is_free() {
        let p = plan_buffer(FRAME, 4096, Some(1000), 0, Some(300.0));
        assert_eq!(p.frames, 1000 * 1024 * 1024 * 7 / 10 / FRAME as usize);
        assert!(!p.holds_two);
        assert_eq!(p.limit, "memory");
        let text = too_small_text(&p, FRAME, 300.0, Some(1000));
        assert!(text.contains("Free memory is the limit") && text.contains("cannot hold two bursts"), "{text}");
    }

    #[test]
    fn what_the_stacker_will_still_take_is_not_counted_as_free() {
        let a = plan_buffer(FRAME, 4096, Some(3000), 0, None);
        let b = plan_buffer(FRAME, 4096, Some(3000), 2000, None);
        assert!(b.frames < a.frames / 2, "{a:?} {b:?}");
        let m = MemoryStatus { stacker_peak_mb: Some(2700), stacker_rss_mb: Some(300), ..Default::default() };
        assert_eq!(stacker_headroom_mb(&m), 2400);
        assert_eq!(stacker_headroom_mb(&MemoryStatus::default()), 0);
    }

    #[test]
    fn the_rings_shared_pages_are_not_the_stackers_headroom() {
        // owner's Pi, 2026-12-15: 8 GB, 300-frame bursts of 5.458 MB, buffer 6144 MB. The stacker's resident size peaked at 5954 MB, of which
        // about 4957 MB were the ring it maps; its own memory peaked near 900 MB. Counting the ring twice left a 150-frame buffer.
        let frame = (5.458 * 1048576.0) as u64;
        let m = MemoryStatus { available_mb: Some(6837), stacker_peak_mb: Some(5954), stacker_rss_mb: Some(290), stacker_private_peak_mb: Some(900), stacker_private_mb: Some(290), ..Default::default() };
        assert_eq!(stacker_headroom_mb(&m), 610);
        let p = plan_buffer(frame, 6144, Some(6837), stacker_headroom_mb(&m), Some(300.0));
        assert!(p.holds_two && p.frames >= 608 && p.two_bursts == Some(608), "{p:?}");
        // the old reading (resident sizes) is what made it 150 frames
        let old = MemoryStatus { stacker_private_peak_mb: None, stacker_private_mb: None, ..m.clone() };
        assert_eq!(stacker_headroom_mb(&old), 2560, "capped by the service limit");
        let p = plan_buffer(frame, 6144, Some(6837), 5664, Some(300.0));
        assert!(p.holds_two, "even a stale huge headroom is bounded by what a 300-frame burst can need: {p:?}");
    }

    #[test]
    fn a_really_large_private_footprint_still_shrinks_the_buffer() {
        // the stacker really owns 2 GB and memory is short: the headroom (bounded to 1.5 GB for this burst) is set aside and two bursts do not fit
        let frame = (5.458 * 1048576.0) as u64;
        let m = MemoryStatus { stacker_private_peak_mb: Some(2000), stacker_private_mb: Some(100), ..Default::default() };
        let h = stacker_headroom_mb(&m);
        assert_eq!(h, 1900);
        let p = plan_buffer(frame, 6144, Some(4000), h, Some(300.0));
        let without = plan_buffer(frame, 6144, Some(4000), 0, Some(300.0));
        assert!(p.frames < without.frames && !p.holds_two && p.limit == "memory", "{p:?} {without:?}");
        // and with no burst to bound it, the whole headroom counts
        let p = plan_buffer(frame, 6144, Some(4000), h, None);
        assert_eq!(p.frames as u64, buffer_ceiling_mb(4000, 1900) * 1048576 / frame);
        assert!(stacker_private_bound_mb(frame, 300.0) >= 1000 && stacker_private_bound_mb(frame, 300.0) <= 2560);
    }

    #[test]
    fn the_private_peak_is_tracked_per_process() {
        assert_eq!(track_private_peak(777_001, 300), 300);
        assert_eq!(track_private_peak(777_001, 900), 900);
        assert_eq!(track_private_peak(777_001, 100), 900);
        assert_eq!(track_private_peak(777_002, 100), 100, "a new stacker starts again");
        assert_eq!(parse_status_private("RssAnon:\t 1024 kB\nRssFile: 5 kB\nRssShmem:\t 2048 kB\n"), (Some(1), Some(2)));
    }

    #[test]
    fn a_sequence_without_bursts_has_nothing_to_hold_twice() {
        let p = plan_buffer(FRAME, 1024, Some(8000), 0, None);
        assert!(p.holds_two && p.two_bursts.is_none());
        assert_eq!(p.frames, 1024 * 1024 * 1024 / FRAME as usize);
    }

    #[test]
    fn without_a_memory_reading_the_setting_is_used() {
        let p = plan_buffer(FRAME, 512, None, 0, Some(100.0));
        assert!(p.holds_two);
        assert_eq!(p.frames, 512 * 1024 * 1024 / FRAME as usize);
    }

    #[test]
    fn the_proc_files_are_read() {
        let info = "MemTotal:        8000000 kB\nMemFree: 1 kB\nMemAvailable:    2400000 kB\nShmem:           1600000 kB\n";
        assert_eq!(parse_meminfo(info), (Some(7812), Some(2343), Some(1562)));
        assert_eq!(parse_status("Name: x\nVmHWM:\t 3200000 kB\nVmRSS:\t 1600000 kB\n"), (Some(1562), Some(3125)));
        assert_eq!(parse_pss("Rss: 10 kB\nPss:   2048 kB\n"), Some(2));
        assert_eq!(parse_pss(""), None);
    }
}
