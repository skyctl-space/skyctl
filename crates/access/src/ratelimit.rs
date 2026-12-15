//! Guesses are slowed per source address (ADR 0064, decision 7).
//!
//! 5 free failures; then a delay that doubles from 1 s (the 6th failure) up to 60 s; 20 failures within 10 minutes block the address for 10
//! minutes. 100 failures in an hour from all addresses together raise an alarm once (a notice). A success clears the address. The address is
//! the socket's peer: the caller never passes a forwarded header. The clock is an argument, so the schedule is tested without waiting.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const FREE_TRIES: usize = 5;
pub const MAX_DELAY: Duration = Duration::from_secs(60);
pub const WINDOW: Duration = Duration::from_secs(600);
pub const BLOCK_AFTER: usize = 20;
pub const BLOCK_FOR: Duration = Duration::from_secs(600);
pub const ALARM_AFTER: usize = 100;
pub const ALARM_WINDOW: Duration = Duration::from_secs(3600);
/// Addresses remembered at most (the oldest are forgotten first), so a flood of addresses cannot grow the table without end.
pub const MAX_ADDRESSES: usize = 4096;

#[derive(Default)]
struct Entry {
    failures: Vec<Instant>,
    not_before: Option<Instant>,
    blocked_until: Option<Instant>,
}

#[derive(Default)]
struct Inner {
    by_address: HashMap<String, Entry>,
    all_failures: Vec<Instant>,
    alarm_at: Option<Instant>,
}

#[derive(Default)]
pub struct Limiter {
    inner: Mutex<Inner>,
}

/// What a failure did.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub struct Failed {
    /// Failures from this address in the window, this one included.
    pub count: usize,
    /// The address is blocked now (this failure was the 20th).
    pub blocked: bool,
    /// The hundredth failure of the hour across all addresses (true once per hour).
    pub alarm: bool,
}

/// The wait after the `n`th failure in the window (`n` counts from 1).
pub fn delay_after(n: usize) -> Duration {
    if n <= FREE_TRIES {
        return Duration::ZERO;
    }
    let steps = (n - FREE_TRIES - 1).min(10) as u32;
    Duration::from_secs(1u64 << steps).min(MAX_DELAY)
}

impl Limiter {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// May this address try now? `Err(wait)`: not for that long. Does not count anything.
    pub fn check(&self, address: &str, now: Instant) -> Result<(), Duration> {
        let g = self.lock();
        let Some(e) = g.by_address.get(address) else { return Ok(()) };
        let wait = |t: Option<Instant>| t.filter(|t| *t > now).map(|t| t - now);
        match wait(e.blocked_until).into_iter().chain(wait(e.not_before)).max() {
            Some(d) => Err(d),
            None => Ok(()),
        }
    }

    /// A wrong guess from this address.
    pub fn failure(&self, address: &str, now: Instant) -> Failed {
        let mut g = self.lock();
        if g.by_address.len() >= MAX_ADDRESSES && !g.by_address.contains_key(address) {
            // forget the address whose last failure is the oldest
            let oldest = g.by_address.iter().min_by_key(|(_, e)| e.failures.last().copied()).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                g.by_address.remove(&k);
            }
        }
        let e = g.by_address.entry(address.to_string()).or_default();
        e.failures.retain(|t| now.duration_since(*t) < WINDOW);
        e.failures.push(now);
        let count = e.failures.len();
        let mut blocked = false;
        if count >= BLOCK_AFTER {
            e.blocked_until = Some(now + BLOCK_FOR);
            e.failures.clear(); // a new window starts when the block ends
            blocked = true;
        } else {
            let d = delay_after(count);
            e.not_before = (!d.is_zero()).then_some(now + d);
        }
        g.all_failures.retain(|t| now.duration_since(*t) < ALARM_WINDOW);
        g.all_failures.push(now);
        let alarm = g.all_failures.len() >= ALARM_AFTER && g.alarm_at.is_none_or(|t| now.duration_since(t) >= ALARM_WINDOW);
        if alarm {
            g.alarm_at = Some(now);
        }
        Failed { count: if blocked { BLOCK_AFTER } else { count }, blocked, alarm }
    }

    /// A right guess: the address starts again.
    pub fn success(&self, address: &str) {
        self.lock().by_address.remove(address);
    }

    pub fn addresses_remembered(&self) -> usize {
        self.lock().by_address.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn the_delay_schedule_is_free_then_1_2_4_up_to_60() {
        let got: Vec<u64> = (1..=16).map(|n| delay_after(n).as_secs()).collect();
        assert_eq!(got, vec![0, 0, 0, 0, 0, 1, 2, 4, 8, 16, 32, 60, 60, 60, 60, 60]);
    }

    #[test]
    fn five_free_tries_then_the_wait_doubles() {
        let l = Limiter::default();
        let t0 = Instant::now();
        let mut now = t0;
        for i in 1..=5 {
            assert!(l.check("a", now).is_ok(), "try {i}");
            l.failure("a", now);
        }
        // the sixth try is allowed (the fifth failure had no delay); its failure earns 1 s
        assert!(l.check("a", now).is_ok());
        l.failure("a", now);
        assert_eq!(l.check("a", now), Err(secs(1)));
        assert_eq!(l.check("a", now + Duration::from_millis(400)), Err(Duration::from_millis(600)));
        now += secs(1);
        assert!(l.check("a", now).is_ok());
        l.failure("a", now);
        assert_eq!(l.check("a", now), Err(secs(2)));
        // another address is not touched
        assert!(l.check("b", now).is_ok());
    }

    #[test]
    fn twenty_failures_block_the_address_for_ten_minutes_then_it_starts_again() {
        // an attacker that ignores the delays (the server refuses such a try, but the failure is still counted by the caller)
        let l = Limiter::default();
        let t0 = Instant::now();
        let mut f = None;
        for _ in 0..BLOCK_AFTER {
            f = Some(l.failure("fast", t0));
        }
        let f = f.unwrap();
        assert!(f.blocked && f.count == BLOCK_AFTER);
        assert_eq!(l.check("fast", t0 + secs(1)), Err(secs(599)));
        assert_eq!(l.check("fast", t0 + secs(599)).is_err(), true);
        assert!(l.check("fast", t0 + secs(600)).is_ok());
        // after the block the count starts from nothing: five free tries again
        for _ in 0..FREE_TRIES {
            l.failure("fast", t0 + secs(601));
        }
        assert!(l.check("fast", t0 + secs(601)).is_ok());
    }

    #[test]
    fn failures_older_than_the_window_are_forgotten() {
        let l = Limiter::default();
        let t0 = Instant::now();
        for _ in 0..19 {
            l.failure("a", t0);
        }
        let f = l.failure("a", t0 + secs(601));
        assert_eq!(f.count, 1);
        assert!(!f.blocked);
    }

    #[test]
    fn a_success_clears_the_address() {
        let l = Limiter::default();
        let t0 = Instant::now();
        for _ in 0..8 {
            l.failure("a", t0);
        }
        assert!(l.check("a", t0).is_err());
        l.success("a");
        assert!(l.check("a", t0).is_ok());
    }

    #[test]
    fn a_hundred_failures_in_an_hour_raise_the_alarm_once() {
        let l = Limiter::default();
        let t0 = Instant::now();
        let mut alarms = 0;
        for i in 0..150 {
            // many addresses, so none is blocked first
            if l.failure(&format!("10.0.{}.{}", i / 200, i % 200), t0 + Duration::from_secs(i as u64)).alarm {
                alarms += 1;
            }
        }
        assert_eq!(alarms, 1);
    }

    #[test]
    fn the_table_does_not_grow_without_end() {
        let l = Limiter::default();
        let t0 = Instant::now();
        for i in 0..(MAX_ADDRESSES + 500) {
            l.failure(&format!("a{i}"), t0 + Duration::from_millis(i as u64));
        }
        assert!(l.addresses_remembered() <= MAX_ADDRESSES);
    }
}
