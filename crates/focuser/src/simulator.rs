//! A simulated focuser: it moves at a fixed speed, keeps its settings, and refuses what the real one refuses.

use skyctl_core::{Error, Focuser, FocuserDriver, FocuserInfo, FocuserSettings, FocuserState, Result};
use std::time::Instant;

pub struct SimulatorDriver;

impl FocuserDriver for SimulatorDriver {
    fn name(&self) -> &'static str { "simulator" }
    fn enumerate(&self) -> Result<Vec<FocuserInfo>> {
        Ok(vec![FocuserInfo { driver: "simulator".into(), id: "sim_eaf".into(), name: "Simulated focuser".into() }])
    }
    fn open(&self, id: &str) -> Result<Box<dyn Focuser>> {
        if id != "sim_eaf" { return Err(Error::NotFound(format!("focuser {id}"))); }
        Ok(Box::new(SimFocuser::new()))
    }
}

/// Steps a second.
const SPEED: f64 = 800.0;
const HARDWARE_MAX: u32 = 65_000;

pub struct SimFocuser {
    pos: f64,
    target: f64,
    at: Instant,
    settings: FocuserSettings,
}

impl SimFocuser {
    pub fn new() -> SimFocuser {
        SimFocuser { pos: 4000.0, target: 4000.0, at: Instant::now(), settings: FocuserSettings { max_step: 8000, backlash: 0, reverse: false, beep: false } }
    }

    /// Where the focuser is now: it has moved toward its target for the time since it was last asked.
    fn advance(&mut self) {
        let dt = self.at.elapsed().as_secs_f64();
        self.at = Instant::now();
        let d = self.target - self.pos;
        self.pos += d.signum() * (SPEED * dt).min(d.abs());
        skyctl_core::sim::set_sim_focus(Some(self.pos.round() as u32));
    }
}

impl Drop for SimFocuser {
    fn drop(&mut self) { skyctl_core::sim::set_sim_focus(None); }
}

impl Default for SimFocuser { fn default() -> Self { Self::new() } }

impl Focuser for SimFocuser {
    fn name(&self) -> String { "Simulated focuser".into() }
    fn hardware_max_step(&self) -> u32 { HARDWARE_MAX }
    fn state(&mut self) -> Result<FocuserState> {
        self.advance();
        Ok(FocuserState { position: self.pos.round() as u32, moving: (self.target - self.pos).abs() > 0.5, hand_control: false, temperature_c: Some(18.5) })
    }
    fn move_to(&mut self, step: u32) -> Result<()> {
        self.advance();
        if step > self.settings.max_step {
            return Err(Error::Invalid(format!("{step} is beyond the maximum position {}", self.settings.max_step)));
        }
        self.target = step as f64;
        Ok(())
    }
    fn halt(&mut self) -> Result<()> {
        self.advance();
        self.target = self.pos;
        Ok(())
    }
    fn settings(&mut self) -> Result<FocuserSettings> { Ok(self.settings) }
    fn set_settings(&mut self, s: &FocuserSettings) -> Result<()> {
        if s.max_step == 0 || s.max_step > HARDWARE_MAX { return Err(Error::Invalid(format!("the maximum position is 1 to {HARDWARE_MAX}"))); }
        if s.backlash > 999 { return Err(Error::Invalid("the backlash is 0 to 999 steps".into())); }
        self.settings = *s;
        Ok(())
    }
    fn set_position(&mut self, position: u32) -> Result<()> {
        self.advance();
        if (self.target - self.pos).abs() > 0.5 { return Err(Error::Focuser("it is moving: stop it first".into())); }
        self.pos = position as f64;
        self.target = self.pos;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_moves_at_its_speed_stops_where_told_and_refuses_beyond_the_maximum() {
        let mut f = SimFocuser::new();
        f.move_to(4400).unwrap();
        assert!(f.state().unwrap().moving);
        std::thread::sleep(std::time::Duration::from_millis(150));
        let mid = f.state().unwrap().position;
        assert!(mid > 4000 && mid < 4400, "{mid}");
        f.halt().unwrap();
        let held = f.state().unwrap();
        assert!(!held.moving && (held.position as i64 - mid as i64).abs() < 60, "{held:?}");
        assert!(f.move_to(9000).unwrap_err().to_string().contains("beyond the maximum"));
        let mut s = f.settings().unwrap();
        s.max_step = 20_000;
        f.set_settings(&s).unwrap();
        f.move_to(9000).unwrap();
    }

    #[test]
    fn a_new_zero_is_refused_while_moving() {
        let mut f = SimFocuser::new();
        f.move_to(5000).unwrap();
        assert!(f.set_position(0).is_err());
        f.halt().unwrap();
        f.set_position(0).unwrap();
        assert_eq!(f.state().unwrap().position, 0);
    }

    #[test]
    fn the_driver_lists_and_opens_it() {
        let d = SimulatorDriver;
        assert_eq!(d.enumerate().unwrap()[0].id, "sim_eaf");
        assert!(d.open("sim_eaf").is_ok());
        assert!(d.open("nope").is_err());
    }
}
