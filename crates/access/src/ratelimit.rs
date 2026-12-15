//! Guesses are slowed per source address (ADR 0064, decision 7).
//!
//! 5 free failures; then a delay that doubles from 1 s (the 6th failure) up to 60 s; 20 failures within 10 minutes block the address for 10
//! minutes. 100 failures in an hour from all addresses together raise an alarm once (a notice). A success clears the address. The address is
//! the socket's peer: the caller never passes a forwarded header. The clock is an argument, so the schedule is tested without waiting.
//!
//! Two things keep a guesser from simply changing address (review of #507, H3): an IPv6 address counts as its /64 (a phone or a laptop has 2^64 of
//! them by SLAAC), and the box as a whole has a budget: once [`GLOBAL_BUDGET`] guesses failed in ten minutes, everyone (whatever the address) gets
//! one try per [`GLOBAL_PACE`] until the window clears, handed out in turn (a reservation made at [`Limiter::begin`], before the slow check). That pace never holds an
//! address that signed in during this run (never a loopback one: a proxy or tunnel on the box makes every remote client look like it) or a secret with
//! a schedule of its own (the reset code).

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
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
/// Failures in [`WINDOW`], from all addresses together, after which the whole box is slowed.
pub const GLOBAL_BUDGET: usize = 30;
/// The pace once the budget is spent: one try for the whole box in this time.
pub const GLOBAL_PACE: Duration = Duration::from_secs(5);

/// What an address is counted as: an IPv4 address itself (also the one inside an IPv4-mapped IPv6 one), an IPv6 address by its /64, anything
/// else (a test's name) as written.
pub fn key_of(address: &str) -> String {
    match address.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(a)) => a.to_string(),
        Ok(std::net::IpAddr::V6(a)) => match a.to_ipv4_mapped() {
            Some(v4) => v4.to_string(),
            None => {
                let s = a.segments();
                format!("{:x}:{:x}:{:x}:{:x}::/64", s[0], s[1], s[2], s[3])
            }
        },
        Err(_) => address.to_string(),
    }
}

#[derive(Default)]
struct Entry {
    /// Tries that began and have not ended: they use up the free tries, so a burst cannot get more than the rule gives.
    inflight: usize,
    failures: Vec<Instant>,
    not_before: Option<Instant>,
    blocked_until: Option<Instant>,
}

#[derive(Default)]
struct Inner {
    by_address: HashMap<String, Entry>,
    all_failures: Vec<Instant>,
    alarm_at: Option<Instant>,
    global_next: Option<Instant>,
    /// A box-wide try (the budget is spent) that has begun and not ended.
    global_inflight: usize,
    /// Addresses that signed in successfully during this run (at most [`KNOWN_MAX`]): the box-wide pace never holds them back.
    known: Vec<String>,
}

/// How many addresses that signed in are remembered.
pub const KNOWN_MAX: usize = 64;

/// A try that began ([`Limiter::begin`]): it ends with [`Limiter::fail`], [`Limiter::succeed`] or [`Limiter::release`].
#[must_use = "a try that began must end"]
pub struct Try {
    key: String,
    global: bool,
    loopback: bool,
    inner: Arc<Mutex<Inner>>,
    /// Still to be given back: a try dropped without an end (a panic, an early return) releases its reservation, counting nothing.
    armed: bool,
}

impl std::fmt::Debug for Try {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Try({})", self.key)
    }
}

impl Drop for Try {
    fn drop(&mut self) {
        if self.armed {
            let mut g = self.inner.lock().unwrap_or_else(|p| p.into_inner());
            end_in(&mut g, &self.key, self.global);
        }
    }
}

fn end_in(g: &mut Inner, key: &str, global: bool) {
    if let Some(e) = g.by_address.get_mut(key) {
        e.inflight = e.inflight.saturating_sub(1);
    }
    if global {
        g.global_inflight = g.global_inflight.saturating_sub(1);
    }
}

fn is_loopback(address: &str) -> bool {
    address.parse::<std::net::IpAddr>().is_ok_and(|a| a.is_loopback() || matches!(a, std::net::IpAddr::V6(v6) if v6.to_ipv4_mapped().is_some_and(|v4| v4.is_loopback())))
}

#[derive(Default)]
pub struct Limiter {
    inner: Arc<Mutex<Inner>>,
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

fn wait_of(t: Option<Instant>, now: Instant) -> Option<Duration> {
    t.filter(|t| *t > now).map(|t| t - now)
}

/// Failures of the last [`WINDOW`], from all addresses: is the box-wide budget spent?
fn spent(g: &Inner, now: Instant) -> bool {
    g.all_failures.iter().filter(|t| now.duration_since(**t) < WINDOW).count() >= GLOBAL_BUDGET
}

/// Addresses that signed in during this run are never held by the box-wide pace. Loopback is NOT exempt: a proxy or tunnel on the box makes every
/// remote client look like it, so an exemption would be one for the whole network.
fn exempt(g: &Inner, key: &str, _address: &str) -> bool {
    g.known.iter().any(|k| k == key)
}

fn evict_oldest(g: &mut Inner) {
    let oldest = g.by_address.iter().filter(|(_, e)| e.inflight == 0).min_by_key(|(_, e)| e.failures.last().copied()).map(|(k, _)| k.clone());
    if let Some(k) = oldest {
        g.by_address.remove(&k);
    }
}

fn failure_in(g: &mut Inner, key: &str, now: Instant) -> Failed {
    if g.by_address.len() >= MAX_ADDRESSES && !g.by_address.contains_key(key) {
        evict_oldest(g);
    }
    let e = g.by_address.entry(key.to_string()).or_default();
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

impl Limiter {
    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// May this address try now? `Err(wait)`: not for that long. Looks only: nothing is reserved or counted (see [`Limiter::begin`]).
    pub fn check(&self, address: &str, now: Instant) -> Result<(), Duration> {
        let g = self.lock();
        let key = key_of(address);
        let own = g.by_address.get(&key).and_then(|e| wait_of(e.blocked_until, now).into_iter().chain(wait_of(e.not_before, now)).max());
        let global = if spent(&g, now) && !exempt(&g, &key, address) { wait_of(g.global_next, now) } else { None };
        match own.into_iter().chain(global).max() {
            Some(d) => Err(d),
            None => Ok(()),
        }
    }

    /// How long this address waits because of ITS OWN failures (a block or a delay), not because of the box-wide pace.
    pub fn own_wait(&self, address: &str, now: Instant) -> Option<Duration> {
        let g = self.lock();
        g.by_address.get(&key_of(address)).and_then(|e| wait_of(e.blocked_until, now).into_iter().chain(wait_of(e.not_before, now)).max())
    }

    /// A wrong guess from this address (counted without a [`Try`]: tests, and what the caller has no try for).
    pub fn failure(&self, address: &str, now: Instant) -> Failed {
        let key = key_of(address);
        let mut g = self.lock();
        failure_in(&mut g, &key, now)
    }

    /// A right guess: the address starts again.
    pub fn success(&self, address: &str) {
        self.lock().by_address.remove(&key_of(address));
    }

    /// Reserves a try under the one lock, BEFORE the slow check of the password, so that a burst of requests gets the tries the rule gives and no
    /// more. Refused while this address is blocked or waits, while its free tries are used up (the ones in flight count), and, with `global` and
    /// the box-wide budget spent, while another box-wide try is in flight or the pace has not opened; the pace is taken here, at the beginning.
    /// `global: false` is for who already proved who they are, or for a secret with a schedule of its own (the reset code).
    pub fn begin(&self, address: &str, now: Instant, global: bool) -> Result<Try, Duration> {
        let key = key_of(address);
        let mut g = self.lock();
        let (own_wait, failures, inflight) = match g.by_address.get(&key) {
            Some(e) => (wait_of(e.blocked_until, now).into_iter().chain(wait_of(e.not_before, now)).max(), e.failures.iter().filter(|t| now.duration_since(**t) < WINDOW).count(), e.inflight),
            None => (None, 0, 0),
        };
        if let Some(d) = own_wait {
            return Err(d);
        }
        // the free tries are used up by the tries in flight too; after them, one try at a time
        if (failures < FREE_TRIES && failures + inflight >= FREE_TRIES) || (failures >= FREE_TRIES && inflight > 0) {
            return Err(Duration::from_secs(1));
        }
        let mut takes_global = false;
        if global && !exempt(&g, &key, address) && spent(&g, now) {
            if let Some(d) = wait_of(g.global_next, now) {
                return Err(d);
            }
            if g.global_inflight > 0 {
                return Err(GLOBAL_PACE);
            }
            g.global_next = Some(now + GLOBAL_PACE);
            g.global_inflight += 1;
            takes_global = true;
        }
        if g.by_address.len() >= MAX_ADDRESSES && !g.by_address.contains_key(&key) {
            evict_oldest(&mut g);
        }
        g.by_address.entry(key.clone()).or_default().inflight += 1;
        Ok(Try { key, global: takes_global, loopback: is_loopback(address), inner: self.inner.clone(), armed: true })
    }

    /// The try was a wrong guess.
    pub fn fail(&self, mut t: Try, now: Instant) -> Failed {
        let mut g = self.lock();
        end_in(&mut g, &t.key, t.global);
        t.armed = false;
        failure_in(&mut g, &t.key, now)
    }

    /// The try was right: the address starts again and is remembered as one that signed in (never a loopback one: a proxy or tunnel on the box
    /// makes every remote client look like it, so it must not become "known").
    pub fn succeed(&self, mut t: Try) {
        let mut g = self.lock();
        end_in(&mut g, &t.key, t.global);
        t.armed = false;
        g.by_address.remove(&t.key);
        if !t.loopback && !g.known.contains(&t.key) {
            if g.known.len() >= KNOWN_MAX {
                g.known.remove(0);
            }
            g.known.push(t.key.clone());
        }
    }

    /// The try came to no verdict (the box was busy): nothing is counted.
    pub fn release(&self, mut t: Try) {
        let mut g = self.lock();
        end_in(&mut g, &t.key, t.global);
        t.armed = false;
    }

    /// Is the box-wide budget spent, so that sign-in is being throttled? (For the status: the page says why.)
    pub fn throttled(&self, now: Instant) -> bool {
        spent(&self.lock(), now)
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
        assert!(l.check("a", now).is_ok());
        l.failure("a", now);
        assert_eq!(l.check("a", now), Err(secs(1)));
        assert_eq!(l.check("a", now + Duration::from_millis(400)), Err(Duration::from_millis(600)));
        now += secs(1);
        assert!(l.check("a", now).is_ok());
        l.failure("a", now);
        assert_eq!(l.check("a", now), Err(secs(2)));
        assert!(l.check("b", now).is_ok());
    }

    #[test]
    fn twenty_failures_block_the_address_for_ten_minutes_then_it_starts_again() {
        let l = Limiter::default();
        let t0 = Instant::now();
        let mut f = None;
        for _ in 0..BLOCK_AFTER {
            f = Some(l.failure("fast", t0));
        }
        let f = f.unwrap();
        assert!(f.blocked && f.count == BLOCK_AFTER);
        assert_eq!(l.check("fast", t0 + secs(1)), Err(secs(599)));
        assert!(l.check("fast", t0 + secs(599)).is_err());
        assert!(l.check("fast", t0 + secs(600)).is_ok());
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
            if l.failure(&format!("10.0.{}.{}", i / 200, i % 200), t0 + Duration::from_secs(i as u64)).alarm {
                alarms += 1;
            }
        }
        assert_eq!(alarms, 1);
    }

    #[test]
    fn an_ipv6_client_is_counted_by_its_64_and_an_ipv4_mapped_one_as_ipv4() {
        let l = Limiter::default();
        let t0 = Instant::now();
        for i in 0..20u16 {
            l.failure(&format!("2001:db8:1:2:{i:x}::{i:x}"), t0);
        }
        assert!(l.check("2001:db8:1:2:ffff::1", t0).is_err(), "the same /64 is blocked");
        assert!(l.check("2001:db8:1:3::1", t0).is_ok(), "another /64 is not");
        assert_eq!(key_of("::ffff:10.1.2.3"), "10.1.2.3");
        assert_eq!(key_of("10.1.2.3"), "10.1.2.3");
        assert_eq!(key_of("unknown"), "unknown");
        l.failure("::ffff:10.1.2.3", t0);
        for _ in 0..6 {
            l.failure("10.1.2.3", t0);
        }
        assert!(l.check("::ffff:10.1.2.3", t0).is_err());
    }

    fn spend_the_budget(l: &Limiter, t0: Instant) {
        for i in 0..GLOBAL_BUDGET {
            l.failure(&format!("10.2.0.{i}"), t0);
        }
    }

    #[test]
    fn once_the_box_has_had_thirty_failures_the_pace_is_one_try_in_turn_and_the_window_clears() {
        let l = Limiter::default();
        let t0 = Instant::now();
        spend_the_budget(&l, t0);
        assert!(l.throttled(t0));
        // the first try takes the pace; the next, from anyone, waits for it
        let first = l.begin("10.2.9.9", t0, true).expect("the pace opens for the first");
        let w = l.begin("10.2.9.8", t0, true).unwrap_err();
        assert!(w > Duration::from_secs(4) && w <= GLOBAL_PACE, "{w:?}");
        assert!(l.check("10.2.9.8", t0).is_err());
        l.fail(first, t0);
        assert!(l.begin("10.2.9.8", t0 + GLOBAL_PACE, true).is_ok(), "one try per pace");
        // ten minutes later the window has cleared
        let l2 = Limiter::default();
        spend_the_budget(&l2, t0);
        assert!(!l2.throttled(t0 + WINDOW + secs(1)));
        assert!(l2.begin("10.2.9.9", t0 + WINDOW + secs(1), true).is_ok());
    }

    #[test]
    fn the_owner_is_never_locked_out_by_the_pace() {
        let l = Limiter::default();
        let t0 = Instant::now();
        spend_the_budget(&l, t0);
        // loopback is NOT exempt (a tunnel on the box would make everyone look like it): the first try takes the pace, the next waits
        let first = l.begin("127.0.0.1", t0, true).expect("the pace opens for the first");
        assert!(l.begin("::1", t0, true).is_err(), "loopback waits like anyone");
        l.release(first);
        // an address that signed in during this run
        let a = l.begin("192.168.1.20", t0 + secs(6), true).unwrap();
        l.succeed(a);
        let later = t0 + secs(13);
        let held = l.begin("192.168.1.99", later, true).unwrap(); // takes the pace
        for _ in 0..3 {
            let t = l.begin("192.168.1.20", later, true).expect("a known address is not held, even with the pace taken");
            l.release(t);
        }
        // a secret with its own schedule (the reset code) does not wait for the pace either
        let t = l.begin("192.168.1.77", later, false).expect("global: false");
        l.release(t);
        // a stranger does wait
        assert!(l.begin("192.168.1.55", later, true).is_err());
        l.release(held);
        // `check` agrees
        assert!(l.check("192.168.1.20", later).is_ok() && l.check("192.168.1.55", later).is_err());
    }

    #[test]
    fn a_burst_gets_the_free_tries_and_no_more() {
        let l = Limiter::default();
        let t0 = Instant::now();
        let mut tries = vec![];
        let mut refused = 0;
        for _ in 0..18 {
            match l.begin("203.0.113.5", t0, true) {
                Ok(t) => tries.push(t),
                Err(_) => refused += 1,
            }
        }
        assert_eq!((tries.len(), refused), (FREE_TRIES, 13), "18 at once from one address: five are allowed");
        // they all fail: the sixth is allowed (the schedule), its failure earns a wait
        for t in tries {
            l.fail(t, t0);
        }
        let sixth = l.begin("203.0.113.5", t0, true).expect("the sixth try");
        l.fail(sixth, t0);
        assert!(l.begin("203.0.113.5", t0, true).is_err());
        // with the box-wide pace spent, 18 addresses at once get ONE try
        let l = Limiter::default();
        spend_the_budget(&l, t0);
        let ok = (0..18).filter_map(|i| l.begin(&format!("198.51.100.{i}"), t0, true).ok()).count();
        assert_eq!(ok, 1, "one try per opening of the pace");
        // a try that came to no verdict gives its place back and counts for nothing
        let l = Limiter::default();
        let t = l.begin("203.0.113.6", t0, true).unwrap();
        l.release(t);
        assert!(l.check("203.0.113.6", t0).is_ok());
        for _ in 0..FREE_TRIES {
            let t = l.begin("203.0.113.6", t0, true).unwrap();
            l.release(t);
        }
    }

    #[test]
    fn a_try_that_is_dropped_gives_its_place_back_and_a_loopback_signing_in_is_never_known() {
        let l = Limiter::default();
        let t0 = Instant::now();
        // a dropped try (a panic, an early return) releases its reservation and counts for nothing
        for _ in 0..(FREE_TRIES * 3) {
            let t = l.begin("203.0.113.9", t0, true).unwrap();
            drop(t);
        }
        assert!(l.check("203.0.113.9", t0).is_ok());
        spend_the_budget(&l, t0);
        let held = l.begin("203.0.113.8", t0, true).unwrap(); // takes the pace
        drop(held); // gone without an end: the pace's in-flight slot is free again
        assert!(l.begin("203.0.113.7", t0 + GLOBAL_PACE, true).is_ok(), "a dropped box-wide try must not hold every stranger for ever");
        // loopback that signed in is not remembered as a good address
        let l = Limiter::default();
        let a = l.begin("127.0.0.1", t0, true).unwrap();
        l.succeed(a);
        let b = l.begin("::1", t0, true).unwrap();
        l.succeed(b);
        spend_the_budget(&l, t0);
        let first = l.begin("203.0.113.1", t0, true).unwrap();
        assert!(l.begin("127.0.0.1", t0, true).is_err(), "loopback is held by the pace like anyone: it is not 'known'");
        l.release(first);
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
