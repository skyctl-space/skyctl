use super::*;

/// The low-battery stop that has run: when, and when the computer is to be powered off (when that is switched on).
pub(super) struct LowBatteryStop {
    pub(super) at: Instant,
    pub(super) poweroff_at: Option<Instant>,
}

/// Powering the Pi off when a recording finishes by itself: the mount goes home, the stacking finishes, a countdown the owner can cancel, then
/// `systemctl poweroff` (allowed by the package's polkit rule, for that action only). Never after a stopped or failed recording, never with the camera's
/// cooler on (the cooler is the owner's), and not left armed for ever.
pub(super) struct PowerOff {
    pub(super) armed_at: Instant,
    pub(super) phase: PowerOffPhase,
    pub(super) since: Instant,
    pub(super) countdown_until: Option<Instant>,
}

#[derive(Copy, Clone, PartialEq)]
pub(super) enum PowerOffPhase { Armed, WaitingMount, WaitingStacker, Countdown }

pub(super) const POWER_OFF_ARMED_FOR: Duration = Duration::from_secs(24 * 3600);

pub(super) const POWER_OFF_MOUNT_WAIT: Duration = Duration::from_secs(10 * 60);

pub(super) const POWER_OFF_STACKER_WAIT: Duration = Duration::from_secs(3 * 3600);

/// The countdown before the power-off: 60 s (2 s in tests; `SKYCTL_POWER_OFF_COUNTDOWN_S` sets it, for the browser tests).
pub(super) fn power_off_countdown() -> Duration {
    if cfg!(test) { return Duration::from_secs(2); }
    Duration::from_secs(std::env::var("SKYCTL_POWER_OFF_COUNTDOWN_S").ok().and_then(|v| v.parse().ok()).unwrap_or(60))
}

/// `SKYCTL_POWER_OFF_DRY_RUN` set: the power-off is announced and not done (the browser tests run the whole flow on it).
pub(super) fn power_off_dry_run() -> bool { std::env::var_os("SKYCTL_POWER_OFF_DRY_RUN").is_some() }

/// Calls of the power-off in tests (it is counted, never run).
#[cfg(test)]
pub(crate) static POWER_OFF_CALLS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// The permission to power the Pi off is there: the polkit rule the package installs.
pub(super) fn power_off_available() -> bool {
    if cfg!(test) || power_off_dry_run() {
        return true;
    }
    // Asked of polkit itself: the rules folder is not readable by the account that runs the recorder, so the rule file cannot be looked for.
    // A yes is kept; a no is asked again after a minute (polkit may not have loaded the package's rule yet when the server starts).
    static ASKED: std::sync::Mutex<Option<(Instant, bool)>> = std::sync::Mutex::new(None);
    let mut asked = ASKED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((at, ok)) = *asked {
        if ok || at.elapsed() < Duration::from_secs(60) {
            return ok;
        }
    }
    let ok = std::process::Command::new("pkcheck")
        .args(["--action-id", "org.freedesktop.login1.power-off", "--process", &std::process::id().to_string()])
        .stdin(std::process::Stdio::null())
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false);
    *asked = Some((Instant::now(), ok));
    ok
}
