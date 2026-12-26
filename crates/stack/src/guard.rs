//! The stacker as a child of the server on macOS, where there is no systemd (nor a Windows job object) to end it: it ends itself when the
//! server's pipe closes, so none is left behind, and when its own allocations pass the service's memory limit (`MemoryMax`), so a stack that
//! would eat the machine ends instead. The allocations are counted, not the process's size: the shared frame ring it reads is the recorder's.

/// Set by the server: standard input is a pipe that closes when the server ends.
pub const PARENT_ENV: &str = "SKYCTL_STACK_PARENT";
/// The most the stacker may allocate, in MB.
pub const LIMIT_ENV: &str = "SKYCTL_STACK_LIMIT_MB";

#[repr(C)]
#[derive(Default)]
struct MallocStatistics {
    blocks_in_use: u32,
    size_in_use: usize,
    max_size_in_use: usize,
    size_allocated: usize,
}

extern "C" {
    fn malloc_zone_statistics(zone: *mut std::ffi::c_void, stats: *mut MallocStatistics);
}

/// What this process has allocated, over all its allocator's zones.
pub fn allocated_bytes() -> u64 {
    let mut s = MallocStatistics::default();
    // SAFETY: a null zone asks for the sum of all zones; the structure is the documented one.
    unsafe { malloc_zone_statistics(std::ptr::null_mut(), &mut s) };
    s.size_in_use as u64
}

/// Starts the two watches the environment asks for. Does nothing when the program was started by a person.
pub fn start() {
    if std::env::var_os(PARENT_ENV).is_some() {
        std::thread::spawn(|| {
            // nothing is ever written to the pipe: a read ends only when the server is gone
            let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
            println!("the server has ended: the stacker ends too");
            std::process::exit(0);
        });
    }
    let Some(limit) = std::env::var(LIMIT_ENV).ok().and_then(|v| v.parse::<u64>().ok()) else { return };
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(1));
        let used = allocated_bytes() >> 20;
        if used > limit {
            println!("the stacker holds {used} MB, over its limit of {limit} MB: it ends and is started again");
            std::process::exit(75);
        }
    });
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_allocation_is_counted() {
        let before = super::allocated_bytes();
        let v = std::hint::black_box(vec![1u8; 64 << 20]);
        assert!(super::allocated_bytes() >= before + (60 << 20));
        drop(v);
    }
}
