//! Switched 12 V power outputs of a box that declares them (ADR 0095): the trait, the sysfs PWM driver and the simulator.
//!
//! The kernel holds the state of an output, so nothing here switches anything when it is made, dropped or restarted: a mount or a camera on a port
//! must not lose power because the application did.

use std::path::PathBuf;

use crate::error::{Error, Result};

/// What one output is doing, as the kernel holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OutputState {
    pub on: bool,
    /// Percent of full power, 1 to 100 while on; 0 while off (an output keeps no power setting of its own when off).
    pub duty: u8,
}

impl OutputState {
    pub const OFF: OutputState = OutputState { on: false, duty: 0 };

    pub fn at(duty: u8) -> OutputState {
        match duty.min(100) {
            0 => OutputState::OFF,
            d => OutputState { on: true, duty: d },
        }
    }
}

/// The outputs of a box, by index in the order the box declares them.
pub trait PowerOutputs: Send {
    fn count(&self) -> usize;
    fn read(&mut self, index: usize) -> Result<OutputState>;
    fn write(&mut self, index: usize, state: OutputState) -> Result<()>;
}

/// Outputs as PWM channel folders (`period`, `duty_cycle`, `enable`), one per port: the kernel's `/sys/class/pwm/pwmchipN/pwmM`, or a link to it that
/// the box's own system keeps (Nightbase: `/run/nightbase/power/dc1`). The folder must already exist (exported) and be writable. Each port has the
/// software PWM period its box declares.
pub struct SysfsPwm {
    ports: Vec<(PathBuf, u64)>,
}

impl SysfsPwm {
    /// `(channel folder, period in nanoseconds)` per port.
    pub fn new(ports: Vec<(PathBuf, u64)>) -> Self {
        SysfsPwm { ports }
    }

    fn port(&self, index: usize) -> Result<&(PathBuf, u64)> {
        self.ports.get(index).ok_or_else(|| Error::Power(format!("there is no power output {index}")))
    }

    fn get(dir: &std::path::Path, name: &str) -> Result<u64> {
        let file = dir.join(name);
        let text = std::fs::read_to_string(&file).map_err(|e| Error::Power(format!("cannot read {}: {e}", file.display())))?;
        text.trim().parse().map_err(|_| Error::Power(format!("{} does not hold a number", file.display())))
    }

    fn put(dir: &std::path::Path, name: &str, value: u64) -> Result<()> {
        let file = dir.join(name);
        std::fs::write(&file, value.to_string()).map_err(|e| {
            let text = format!("cannot write {}: {e}", file.display());
            if e.kind() == std::io::ErrorKind::PermissionDenied { Error::PowerDenied(text) } else { Error::Power(text) }
        })
    }
}

impl PowerOutputs for SysfsPwm {
    fn count(&self) -> usize {
        self.ports.len()
    }

    fn read(&mut self, index: usize) -> Result<OutputState> {
        let d = &self.port(index)?.0;
        let (enable, period, duty) = (Self::get(d, "enable")?, Self::get(d, "period")?, Self::get(d, "duty_cycle")?);
        if enable == 0 || duty == 0 || period == 0 {
            return Ok(OutputState::OFF);
        }
        // rounded, and never 0 for an output that does give power
        Ok(OutputState { on: true, duty: ((duty.min(period) * 100 + period / 2) / period).max(1) as u8 })
    }

    fn write(&mut self, index: usize, state: OutputState) -> Result<()> {
        let (d, wanted) = self.port(index)?;
        if !state.on || state.duty == 0 {
            // disabled before the duty is cleared, as Nightbase's own tool does; a channel never used has nothing to clear
            Self::put(d, "enable", 0)?;
            return if Self::get(d, "period")? == 0 { Ok(()) } else { Self::put(d, "duty_cycle", 0) };
        }
        let period = Self::get(d, "period")?;
        if period != *wanted {
            // the kernel refuses a duty longer than the period, and any duty while the period is 0
            if period != 0 {
                Self::put(d, "duty_cycle", 0)?;
            }
            Self::put(d, "period", *wanted)?;
        }
        Self::put(d, "duty_cycle", wanted * u64::from(state.duty.min(100)) / 100)?;
        Self::put(d, "enable", 1)?;
        // the kernel is asked, not trusted: what it holds now is what the page will show
        if Self::get(d, "enable")? != 1 {
            return Err(Error::Power(format!("{} still reads 0 after 1 was written", d.join("enable").display())));
        }
        Ok(())
    }
}

/// Outputs in memory, for the simulator and the browser tests.
pub struct SimOutputs {
    states: Vec<OutputState>,
}

impl SimOutputs {
    pub fn new(states: Vec<OutputState>) -> Self {
        SimOutputs { states }
    }
}

impl PowerOutputs for SimOutputs {
    fn count(&self) -> usize {
        self.states.len()
    }

    fn read(&mut self, index: usize) -> Result<OutputState> {
        self.states.get(index).copied().ok_or_else(|| Error::Power(format!("there is no power output {index}")))
    }

    fn write(&mut self, index: usize, state: OutputState) -> Result<()> {
        let s = self.states.get_mut(index).ok_or_else(|| Error::Power(format!("there is no power output {index}")))?;
        *s = if state.on { OutputState::at(state.duty) } else { OutputState::OFF };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-pwm-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["period", "duty_cycle", "enable"] {
            std::fs::write(d.join(f), "0\n").unwrap();
        }
        d
    }
    fn file(d: &std::path::Path, f: &str) -> String {
        std::fs::read_to_string(d.join(f)).unwrap().trim().to_string()
    }

    #[test]
    fn a_fresh_channel_reads_off_and_is_given_a_period_when_switched_on() {
        let d = fake("fresh");
        let mut o = SysfsPwm::new(vec![(d.clone(), 10_000_000)]);
        assert_eq!(o.read(0).unwrap(), OutputState::OFF);
        o.write(0, OutputState::at(100)).unwrap();
        assert_eq!((file(&d, "period"), file(&d, "duty_cycle"), file(&d, "enable")), ("10000000".into(), "10000000".into(), "1".into()));
        assert_eq!(o.read(0).unwrap(), OutputState::at(100));
        o.write(0, OutputState::at(40)).unwrap();
        assert_eq!(o.read(0).unwrap(), OutputState::at(40));
        o.write(0, OutputState::OFF).unwrap();
        assert_eq!((file(&d, "duty_cycle"), file(&d, "enable")), ("0".into(), "0".into()));
        assert_eq!(o.read(0).unwrap(), OutputState::OFF);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn what_another_program_set_is_read_whatever_its_period() {
        let d = fake("other");
        std::fs::write(d.join("period"), "1000").unwrap();
        std::fs::write(d.join("duty_cycle"), "500").unwrap();
        std::fs::write(d.join("enable"), "1").unwrap();
        assert_eq!(SysfsPwm::new(vec![(d.clone(), 10_000_000)]).read(0).unwrap(), OutputState::at(50));
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn a_missing_channel_is_an_error_not_off() {
        let mut o = SysfsPwm::new(vec![(PathBuf::from("/nonexistent/skyctl/dc1"), 10_000_000)]);
        assert!(o.read(0).is_err());
        assert!(o.write(0, OutputState::OFF).is_err());
        assert!(o.read(1).is_err());
    }

    #[test]
    fn a_file_the_user_may_not_write_is_a_denied_error_and_nothing_is_enabled() {
        use std::os::unix::fs::PermissionsExt;
        let d = fake("denied");
        std::fs::set_permissions(d.join("period"), std::fs::Permissions::from_mode(0o444)).unwrap();
        // root ignores the mode: the test only means something for an ordinary user
        if std::fs::OpenOptions::new().write(true).open(d.join("period")).is_ok() {
            std::fs::remove_dir_all(d).ok();
            return;
        }
        let mut o = SysfsPwm::new(vec![(d.clone(), 10_000_000)]);
        assert!(matches!(o.write(0, OutputState::at(100)), Err(Error::PowerDenied(_))));
        assert_eq!(file(&d, "enable"), "0");
        assert_eq!(o.read(0).unwrap(), OutputState::OFF);
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn the_period_is_written_before_the_enable_and_an_enable_that_does_not_stick_is_an_error() {
        let d = fake("stick");
        // an `enable` the kernel quietly leaves at 0 (here a link to /dev/null, which takes a write and reads back nothing)
        std::fs::remove_file(d.join("enable")).unwrap();
        std::os::unix::fs::symlink("/dev/null", d.join("enable")).unwrap();
        let mut o = SysfsPwm::new(vec![(d.clone(), 10_000_000)]);
        let e = o.write(0, OutputState::at(100)).unwrap_err();
        assert!(matches!(e, Error::Power(_)), "{e}");
        assert_eq!(file(&d, "period"), "10000000", "the period was set first");
        std::fs::remove_dir_all(d).ok();
    }

    #[test]
    fn channels_reached_through_links_like_the_boxs_run_folder_are_switched_on_and_off() {
        let real = fake("links-real");
        let links = std::env::temp_dir().join(format!("skyctl-pwm-links-{}", std::process::id()));
        std::fs::create_dir_all(&links).unwrap();
        let link = links.join("dc1");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        let mut o = SysfsPwm::new(vec![(link, 10_000_000)]);
        o.write(0, OutputState::at(100)).unwrap();
        assert_eq!((file(&real, "period"), file(&real, "enable")), ("10000000".into(), "1".into()));
        assert_eq!(o.read(0).unwrap(), OutputState::at(100));
        o.write(0, OutputState::OFF).unwrap();
        assert_eq!((file(&real, "enable"), file(&real, "duty_cycle")), ("0".into(), "0".into()));
        std::fs::remove_dir_all(real).ok();
        std::fs::remove_dir_all(links).ok();
    }
}
