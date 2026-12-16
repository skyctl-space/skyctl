use super::*;

/// How old the mount's position may be for learning the pointing offset: twice the interval it is read at, never under 3 s.
pub(super) fn pointing_max_age(every_ms: u64) -> Duration {
    Duration::from_millis((2 * every_ms).max(3_000))
}

/// How often the mount is asked where it points, in ms (see `Engine::read_mount_pointing`): an iOptron whose position reads answer quickly is asked
/// every second while the pad moves it, every 2 s while it slews and every 10 s at rest; one that is slow to answer every 5 s and 30 s; any other mount every 2 s while it slews and 5 s otherwise.
pub(super) fn pointing_every_ms(ioptron: bool, pad: bool, slewing: bool, slow_reply: bool) -> u64 {
    if !ioptron {
        return if slewing { 2_000 } else { 5_000 };
    }
    match (pad, slewing, slow_reply) {
        (true, _, false) => 1_000,
        (true, _, true) => 5_000,
        (false, true, false) => 2_000,
        (false, true, true) => 5_000,
        (false, false, false) => 10_000,
        (false, false, true) => 30_000,
    }
}
