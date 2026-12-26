//! The memory of the Mac, the recorder and the stacker, as `memory::sample` reads it from `/proc` on Linux.
//!
//! "Available" is what Activity Monitor does not count as used: everything but the programs' own memory (less what they marked purgeable), the
//! wired memory and the compressor. macOS compresses and swaps instead of refusing, so this errs on the low side on purpose. A process's size is
//! its physical footprint, which includes the shared frame ring it touched: the stacker's numbers are therefore given as resident sizes, not as
//! private ones, and the buffer sizing treats them as it does on a kernel without `RssAnon` (bounded by what the stacker can allocate).

use crate::memory::{buffer_ceiling_mb, stacker_headroom_mb, MemoryStatus};

const MB: u64 = 1024 * 1024;

fn total_bytes() -> Option<u64> {
    let mut v = 0u64;
    let mut len = std::mem::size_of::<u64>();
    // SAFETY: a terminated name, and a buffer of the size passed.
    let r = unsafe { libc::sysctlbyname(c"hw.memsize".as_ptr(), (&mut v as *mut u64).cast(), &mut len, std::ptr::null_mut(), 0) };
    (r == 0).then_some(v)
}

/// The pages macOS counts as used: programs' memory less the purgeable, wired and compressed.
pub fn used_pages(internal: u64, purgeable: u64, wired: u64, compressor: u64) -> u64 { internal.saturating_sub(purgeable) + wired + compressor }

fn used_bytes() -> Option<u64> {
    // SAFETY: the structure and its count are those of HOST_VM_INFO64.
    unsafe {
        let mut s: libc::vm_statistics64 = std::mem::zeroed();
        let mut count = (std::mem::size_of::<libc::vm_statistics64>() / std::mem::size_of::<libc::integer_t>()) as libc::mach_msg_type_number_t;
        #[allow(deprecated)] // libc points to the mach2 crate; one call does not justify it
        let host = libc::mach_host_self();
        if libc::host_statistics64(host, libc::HOST_VM_INFO64, (&mut s as *mut libc::vm_statistics64).cast(), &mut count) != 0 {
            return None;
        }
        let page = libc::sysconf(libc::_SC_PAGESIZE).max(4096) as u64;
        Some(used_pages(s.internal_page_count as u64, s.purgeable_count as u64, s.wire_count as u64, s.compressor_page_count as u64) * page)
    }
}

/// (footprint, its highest since the process started) in MB.
fn process(pid: u32) -> Option<(u64, u64)> {
    // SAFETY: the structure is the one of RUSAGE_INFO_V4.
    unsafe {
        let mut r: libc::rusage_info_v4 = std::mem::zeroed();
        let ok = libc::proc_pid_rusage(pid as libc::c_int, libc::RUSAGE_INFO_V4, (&mut r as *mut libc::rusage_info_v4).cast());
        (ok == 0).then(|| (r.ri_phys_footprint / MB, r.ri_lifetime_max_phys_footprint / MB))
    }
}

/// Memory the Mac can still give, in MB.
pub fn available_mb() -> Option<u64> { Some(total_bytes()?.saturating_sub(used_bytes()?) / MB) }

pub fn sample(stacker_pid: Option<u32>) -> MemoryStatus {
    let stacker = stacker_pid.and_then(process);
    let mut m = MemoryStatus {
        total_mb: total_bytes().map(|b| b / MB),
        available_mb: available_mb(),
        app_rss_mb: process(std::process::id()).map(|p| p.0),
        stacker_rss_mb: stacker.map(|p| p.0),
        stacker_peak_mb: stacker.map(|p| p.1.max(p.0)),
        ..Default::default()
    };
    m.buffer_ceiling_mb = m.available_mb.map(|a| buffer_ceiling_mb(a, stacker_headroom_mb(&m)));
    m
}

#[cfg(test)]
mod tests {
    #[test]
    fn used_memory_is_counted_as_activity_monitor_does() {
        assert_eq!(super::used_pages(100, 10, 20, 5), 115);
        assert_eq!(super::used_pages(5, 10, 20, 0), 20);
    }
}
