//! A simulated flip-flat whose cap takes 3 s to open or close, with a light of 0 to 255, so the screen can be tried without hardware.

use skyctl_core::{CapState, Error, FlatCover, FlatCoverDriver, FlatCoverInfo, FlatCoverState, Result};
use std::time::{Duration, Instant};

const SWING: Duration = Duration::from_secs(3);

pub struct SimulatorDriver;

impl FlatCoverDriver for SimulatorDriver {
    fn name(&self) -> &'static str { "simulator" }
    fn enumerate(&self) -> Result<Vec<FlatCoverInfo>> {
        Ok(vec![FlatCoverInfo { driver: "simulator".into(), id: "0".into(), name: "Simulated flip-flat".into() }])
    }
    fn open(&self, id: &str) -> Result<Box<dyn FlatCover>> {
        if id != "0" {
            return Err(Error::NotFound(format!("simulated flat cover {id}")));
        }
        Ok(Box::new(SimCover::new()))
    }
}

pub struct SimCover {
    open: bool,
    /// Where the cap goes and when it gets there.
    moving: Option<(bool, Instant)>,
    light: bool,
    brightness: u32,
}

impl SimCover {
    pub fn new() -> SimCover { SimCover { open: false, moving: None, light: false, brightness: 128 } }
}

impl Default for SimCover {
    fn default() -> Self { Self::new() }
}

impl FlatCover for SimCover {
    fn name(&self) -> String { "Simulated flip-flat".into() }
    fn has_light(&self) -> bool { true }
    fn brightness_max(&self) -> u32 { 255 }
    fn state(&mut self) -> Result<FlatCoverState> {
        if let Some((to, when)) = self.moving {
            if Instant::now() >= when {
                self.open = to;
                self.moving = None;
            }
        }
        let cap = if self.moving.is_some() { CapState::Moving } else if self.open { CapState::Open } else { CapState::Closed };
        Ok(FlatCoverState { cap, light_on: self.light, brightness: Some(self.brightness) })
    }
    fn set_cap(&mut self, open: bool) -> Result<()> {
        self.state()?;
        if self.moving.is_none() && self.open == open {
            return Ok(());
        }
        self.moving = Some((open, Instant::now() + SWING));
        Ok(())
    }
    fn set_light(&mut self, on: bool) -> Result<()> {
        self.light = on;
        Ok(())
    }
    fn set_brightness(&mut self, value: u32) -> Result<()> {
        if value > 255 {
            return Err(Error::Invalid(format!("brightness 0 to 255, not {value}")));
        }
        self.brightness = value;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_swings_and_arrives_and_the_light_follows() {
        let mut c = SimCover::new();
        assert_eq!(c.state().unwrap().cap, CapState::Closed);
        c.set_cap(true).unwrap();
        assert_eq!(c.state().unwrap().cap, CapState::Moving);
        c.moving = Some((true, Instant::now())); // skip the 3 s
        assert_eq!(c.state().unwrap().cap, CapState::Open);
        c.set_light(true).unwrap();
        c.set_brightness(40).unwrap();
        let s = c.state().unwrap();
        assert!(s.light_on && s.brightness == Some(40));
        assert!(c.set_brightness(256).is_err());
    }
}
