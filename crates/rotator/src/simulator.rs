//! A simulated rotator that turns 90 degrees a second between 0 and 360 (as a CAA does, with end stops: no move through 0), so the screen can be
//! tried without hardware. Deterministic: its angle is a function of the time since the move began.
//!
//! The ids: `0` is the listed one; `1` is a second rotator that can be opened but is not listed (two rotators keep separate settings, a test);
//! `flaky-<n>` is a rotator that can be unplugged and plugged in again under another id ([`flaky`], for the tests of the reconnection; it is
//! listed only after [`flaky::arm`]).

use skyctl_core::{Error, Result, Rotator, RotatorDriver, RotatorInfo, RotatorState};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::Instant;

/// Degrees a second.
const SPEED: f64 = 90.0;

/// A rotator that can be unplugged and plugged in again under another id, as a ZWO CAA is (its SDK id changes after a re-plug).
pub mod flaky {
    use super::*;
    pub(super) static ARMED: AtomicBool = AtomicBool::new(false);
    pub(super) static PRESENT: AtomicBool = AtomicBool::new(true);
    pub(super) static GENERATION: AtomicU32 = AtomicU32::new(0);
    /// Lists the flaky rotator (a test calls this first; the screen never does).
    pub fn arm() { ARMED.store(true, Ordering::SeqCst); PRESENT.store(true, Ordering::SeqCst); }
    /// Pulls the plug: every open handle fails, nothing is listed or opened.
    pub fn unplug() { PRESENT.store(false, Ordering::SeqCst); }
    /// Plugs it in again: the old id is gone and the id is a new one. Returns it.
    pub fn replug() -> String { PRESENT.store(true, Ordering::SeqCst); format!("flaky-{}", GENERATION.fetch_add(1, Ordering::SeqCst) + 1) }
    pub fn current_id() -> String { format!("flaky-{}", GENERATION.load(Ordering::SeqCst)) }
}

pub struct SimulatorDriver;

impl RotatorDriver for SimulatorDriver {
    fn name(&self) -> &'static str { "simulator" }
    fn enumerate(&self) -> Result<Vec<RotatorInfo>> {
        let mut v = vec![RotatorInfo { driver: "simulator".into(), id: "0".into(), name: "Simulated rotator".into() }];
        if flaky::ARMED.load(Ordering::SeqCst) && flaky::PRESENT.load(Ordering::SeqCst) {
            v.push(RotatorInfo { driver: "simulator".into(), id: flaky::current_id(), name: "Simulated rotator (flaky)".into() });
        }
        Ok(v)
    }
    fn open(&self, id: &str) -> Result<Box<dyn Rotator>> {
        let mut r = SimRotator::new();
        match id {
            "0" => {}
            "1" => r.number = 1,
            f if f.starts_with("flaky-") => {
                let gen: u32 = f[6..].parse().map_err(|_| Error::NotFound(format!("simulated rotator {id}")))?;
                if gen != flaky::GENERATION.load(Ordering::SeqCst) || !flaky::PRESENT.load(Ordering::SeqCst) {
                    return Err(Error::NotFound(format!("simulated rotator {id}")));
                }
                r.number = 9;
                r.flaky_gen = Some(gen);
            }
            _ => return Err(Error::NotFound(format!("simulated rotator {id}"))),
        }
        Ok(Box::new(r))
    }
}

pub struct SimRotator {
    number: u32,
    flaky_gen: Option<u32>,
    at: f64,
    reverse: bool,
    /// Where it goes, when it began and from where.
    moving: Option<(f64, Instant, f64)>,
}

impl SimRotator {
    pub fn new() -> SimRotator { SimRotator { number: 0, flaky_gen: None, at: 0.0, reverse: false, moving: None } }

    fn settle(&mut self) {
        if let Some((to, t0, from)) = self.moving {
            let run = t0.elapsed().as_secs_f64() * SPEED;
            let dist = (to - from).abs();
            if run >= dist {
                self.at = to;
                self.moving = None;
            } else {
                self.at = from + (to - from).signum() * run;
            }
        }
    }

    fn check_plugged(&self) -> Result<()> {
        if let Some(g) = self.flaky_gen {
            if g != flaky::GENERATION.load(Ordering::SeqCst) || !flaky::PRESENT.load(Ordering::SeqCst) {
                return Err(Error::Rotator("the simulated rotator was unplugged".into()));
            }
        }
        Ok(())
    }
}

impl Default for SimRotator {
    fn default() -> Self { Self::new() }
}

impl Rotator for SimRotator {
    fn name(&self) -> String { "Simulated rotator".into() }
    fn identity(&self) -> Option<String> { Some(if self.flaky_gen.is_some() { "simulator-flaky".to_string() } else { format!("simulator-rot-{}", self.number) }) }
    fn firmware(&self) -> Option<String> { Some("1.0.0".into()) }
    fn state(&mut self) -> Result<RotatorState> {
        self.check_plugged()?;
        self.settle();
        Ok(RotatorState { angle_deg: self.at, moving: self.moving.is_some(), hand_control: false })
    }
    fn move_to(&mut self, deg: f64) -> Result<()> {
        self.check_plugged()?;
        if !(0.0..=360.0).contains(&deg) {
            return Err(Error::Invalid(format!("{deg} degrees is outside 0 to 360")));
        }
        self.settle();
        self.moving = Some((deg, Instant::now(), self.at));
        Ok(())
    }
    fn halt(&mut self) -> Result<()> {
        self.check_plugged()?;
        self.settle();
        self.moving = None;
        Ok(())
    }
    fn reverse(&mut self) -> Result<Option<bool>> { Ok(Some(self.reverse)) }
    fn set_reverse(&mut self, on: bool) -> Result<()> { self.reverse = on; Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn it_turns_at_a_steady_speed_arrives_and_halts_where_it_is() {
        let mut r = SimRotator::new();
        assert_eq!(r.state().unwrap().angle_deg, 0.0);
        r.move_to(9.0).unwrap(); // 0.1 s
        assert!(r.state().unwrap().moving);
        std::thread::sleep(Duration::from_millis(250));
        let s = r.state().unwrap();
        assert_eq!((s.angle_deg, s.moving), (9.0, false));
        // a long move, stopped half way: it stays where it was stopped
        r.move_to(360.0).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        r.halt().unwrap();
        let a = r.state().unwrap();
        assert!(!a.moving && a.angle_deg > 9.0 && a.angle_deg < 360.0, "{a:?}");
        std::thread::sleep(Duration::from_millis(100));
        assert_eq!(r.state().unwrap().angle_deg, a.angle_deg);
    }

    #[test]
    fn it_refuses_angles_outside_its_range_and_moves_by_an_amount_from_where_it_is() {
        let mut r = SimRotator::new();
        assert!(r.move_to(361.0).is_err() && r.move_to(-1.0).is_err());
        r.move_by(18.0).unwrap(); // the default: where it is plus 18
        std::thread::sleep(Duration::from_millis(300));
        assert_eq!(r.state().unwrap().angle_deg, 18.0);
        r.move_by(-9.0).unwrap();
        std::thread::sleep(Duration::from_millis(250));
        assert_eq!(r.state().unwrap().angle_deg, 9.0);
        assert!(r.move_by(-20.0).is_err(), "below 0");
        assert_eq!(r.reverse().unwrap(), Some(false));
        r.set_reverse(true).unwrap();
        assert_eq!(r.reverse().unwrap(), Some(true));
    }

    #[test]
    fn the_listed_one_is_id_0_and_the_second_one_opens_with_another_identity() {
        let d = SimulatorDriver;
        assert!(d.enumerate().unwrap().iter().any(|i| i.id == "0"));
        assert_eq!(d.open("0").unwrap().identity().as_deref(), Some("simulator-rot-0"));
        assert_eq!(d.open("1").unwrap().identity().as_deref(), Some("simulator-rot-1"));
        assert!(d.open("7").is_err());
    }
}
