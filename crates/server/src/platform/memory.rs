//! The memory of the machine, the recorder and the stacker, as `memory::sample` reads it from `/proc` on Linux.
//!
//! "Available" is the smaller of the free physical memory and what may still be committed: the frame ring is a section backed by the paging
//! file, charged in full when it is made.

use crate::memory::{buffer_ceiling_mb, stacker_headroom_mb, track_private_peak, MemoryStatus};
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX};
use windows_sys::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

const MB: u64 = 1024 * 1024;

/// (total, available) in MB.
fn machine() -> (Option<u64>, Option<u64>) {
    let mut m: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    m.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    // SAFETY: the structure has its length set.
    if unsafe { GlobalMemoryStatusEx(&mut m) } == 0 {
        return (None, None);
    }
    (Some(m.ullTotalPhys / MB), Some(m.ullAvailPhys.min(m.ullAvailPageFile) / MB))
}

/// (working set, its peak, private bytes) of a process, in MB.
fn process(h: HANDLE) -> Option<(u64, u64, u64)> {
    let mut c: PROCESS_MEMORY_COUNTERS_EX = unsafe { std::mem::zeroed() };
    c.cb = std::mem::size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
    // SAFETY: the extended structure is accepted where the plain one is, told apart by the size.
    let ok = unsafe { GetProcessMemoryInfo(h, &mut c as *mut PROCESS_MEMORY_COUNTERS_EX as *mut PROCESS_MEMORY_COUNTERS, c.cb) };
    (ok != 0).then(|| (c.WorkingSetSize as u64 / MB, c.PeakWorkingSetSize as u64 / MB, c.PrivateUsage as u64 / MB))
}

fn other(pid: u32) -> Option<(u64, u64, u64)> {
    // SAFETY: the handle is checked and closed here.
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let r = process(h);
        CloseHandle(h);
        r
    }
}

/// Memory the machine can still give, in MB.
pub fn available_mb() -> Option<u64> { machine().1 }

pub fn sample(stacker_pid: Option<u32>) -> MemoryStatus {
    let (total_mb, available_mb) = machine();
    // SAFETY: the pseudo handle of this process.
    let app_rss_mb = process(unsafe { GetCurrentProcess() }).map(|p| p.0);
    let stacker = stacker_pid.and_then(|pid| other(pid).map(|p| (pid, p)));
    let mut m = MemoryStatus {
        total_mb,
        available_mb,
        app_rss_mb,
        stacker_rss_mb: stacker.map(|(_, p)| p.0),
        stacker_peak_mb: stacker.map(|(_, p)| p.1),
        stacker_private_mb: stacker.map(|(_, p)| p.2),
        stacker_private_peak_mb: stacker.map(|(pid, p)| track_private_peak(pid, p.2)),
        ..Default::default()
    };
    m.buffer_ceiling_mb = m.available_mb.map(|a| buffer_ceiling_mb(a, stacker_headroom_mb(&m)));
    m
}
