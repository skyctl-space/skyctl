//! A simulated 5-slot wheel that takes 0.4 s per slot, clockwise like a ToupTek EFW, so the screen can be tried without hardware.

use skyctl_core::{Error, FilterWheel, FilterWheelDriver, FilterWheelInfo, Result};
use std::time::{Duration, Instant};

const PER_SLOT: Duration = Duration::from_millis(400);

pub struct SimulatorDriver;

impl FilterWheelDriver for SimulatorDriver {
    fn name(&self) -> &'static str { "simulator" }
    fn enumerate(&self) -> Result<Vec<FilterWheelInfo>> {
        Ok(vec![FilterWheelInfo { driver: "simulator".into(), id: "0".into(), name: "Simulated filter wheel".into() }])
    }
    fn open(&self, id: &str) -> Result<Box<dyn FilterWheel>> {
        // "1" is a second wheel for the tests (two wheels keep separate names): it can be opened but is not listed, so the screen shows one
        let n: u32 = match id { "0" => 0, "1" => 1, _ => return Err(Error::NotFound(format!("simulated filter wheel {id}"))) };
        let mut w = SimWheel::new(5);
        w.number = n;
        Ok(Box::new(w))
    }
}

pub struct SimWheel {
    number: u32,
    slots: u32,
    at: u32,
    /// The slot it turns to and when it gets there.
    moving: Option<(u32, Instant)>,
}

impl SimWheel {
    pub fn new(slots: u32) -> SimWheel { SimWheel { number: 0, slots, at: 0, moving: None } }
}

impl FilterWheel for SimWheel {
    fn name(&self) -> String { "Simulated filter wheel".into() }
    fn identity(&self) -> Option<String> { Some(format!("simulator-{}", self.number)) }
    fn slots(&self) -> u32 { self.slots }
    fn slot_choices(&self) -> Vec<u32> { vec![5, 7, 8] }
    fn set_slots(&mut self, n: u32) -> Result<()> {
        if ![5, 7, 8].contains(&n) {
            return Err(Error::Invalid(format!("5, 7 or 8 slots, not {n}")));
        }
        self.slots = n;
        self.at %= n;
        self.moving = None;
        Ok(())
    }
    fn position(&mut self) -> Result<Option<u32>> {
        if let Some((to, when)) = self.moving {
            if Instant::now() < when {
                return Ok(None);
            }
            self.at = to;
            self.moving = None;
        }
        Ok(Some(self.at))
    }
    fn move_to(&mut self, slot: u32) -> Result<()> {
        if slot >= self.slots {
            return Err(Error::Invalid(format!("slot {} does not exist on a {}-slot wheel", slot + 1, self.slots)));
        }
        let from = self.position()?.unwrap_or(self.at);
        let steps = (slot + self.slots - from) % self.slots;
        self.moving = Some((slot, Instant::now() + PER_SLOT * steps));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_turns_clockwise_and_arrives() {
        let mut w = SimWheel::new(5);
        assert_eq!(w.position().unwrap(), Some(0));
        w.move_to(1).unwrap();
        assert_eq!(w.position().unwrap(), None);
        std::thread::sleep(PER_SLOT + Duration::from_millis(50));
        assert_eq!(w.position().unwrap(), Some(1));
        assert!(w.move_to(5).is_err());
        w.move_to(1).unwrap();
        assert_eq!(w.position().unwrap(), Some(1));
    }
}
