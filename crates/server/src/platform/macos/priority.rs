//! Priorities: macOS schedules by quality of service class rather than by `nice` for a thread. The guiding threads get the class of work a
//! person is waiting for (which also keeps them on the performance cores), the background ones the lowest, as `nice` does on Linux.

use libc::qos_class_t;

fn set(class: qos_class_t) -> Result<(), String> {
    // SAFETY: the calling thread and a documented class.
    match unsafe { libc::pthread_set_qos_class_self_np(class, 0) } {
        0 => Ok(()),
        e => Err(format!("the quality of service class was refused ({})", std::io::Error::from_raw_os_error(e))),
    }
}

/// Raises the calling thread (the engine's or a camera's).
pub fn raise_this_thread() -> Result<(), String> { set(qos_class_t::QOS_CLASS_USER_INTERACTIVE) }

/// Efficiency cores and throttled disk for the calling thread (counting files, thumbnails, the log writer). Never an error.
pub fn background_thread() { let _ = set(qos_class_t::QOS_CLASS_BACKGROUND); }

/// A little below the others (the sky's pool).
pub fn below_normal_thread() { let _ = set(qos_class_t::QOS_CLASS_UTILITY); }
