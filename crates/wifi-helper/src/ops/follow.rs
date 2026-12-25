//! Dual mode's follower (docs/project/wifi-hotspot-and-client.md, 3.6). One radio has one channel: the hotspot must be where the network is.
//! `follow` looks every [`TICK_MS`] and, when the network's channel has held long enough, restarts the hotspot there; where no hotspot may be, it
//! takes it down and brings it back later.
//!
//! The network's connection always wins: the follower never touches the client's profile or connection, does nothing while a trial waits for Keep
//! (that is a person's change), looks again under the helper's lock before it changes anything, and drops a hotspot that the person turned off.

use super::*;
use std::collections::VecDeque;

pub const TICK_MS: u64 = 10_000;
/// The network must sit on a new channel this long before the hotspot moves.
pub const STABLE_MS: u64 = 30_000;
/// A channel no hotspot may use is acted on at the second look: the hotspot should not stay there.
pub const BLOCKED_MS: u64 = 10_000;
/// After [`MOVES_PER_WINDOW`] moves within [`WINDOW_MS`] (a mesh, a weak spot), the channel must hold this long.
pub const FLAPPING_STABLE_MS: u64 = 300_000;
pub const MOVES_PER_WINDOW: usize = 4;
pub const WINDOW_MS: u64 = 600_000;
/// The network gone this long with the hotspot up: the radio is left to it, for [`MAKE_WAY_MS`], once per loss.
pub const CLIENT_GONE_MS: u64 = 60_000;
pub const MAKE_WAY_MS: u64 = 60_000;
/// After a hotspot that would not start.
pub const RETRY_MS: u64 = 60_000;

/// What the follower remembers between two looks (nothing that matters after a restart of it).
#[derive(Debug, Default)]
pub struct Memo {
    candidate: Option<(u32, u64)>,
    moves: VecDeque<u64>,
    gone_since: Option<u64>,
    made_way: bool,
    retry_after: u64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Tick {
    /// There is no dual hotspot, up or waiting: the follower ends.
    Done,
    Idle,
    /// The running hotspot was restarted on this channel.
    Moved(u32),
    /// The hotspot was taken down to wait.
    Waits(Waiting),
    /// The waiting hotspot is on again, on this channel.
    Back(u32),
}

struct Look {
    cfg: Config,
    run: Option<HotspotRun>,
    wait: Option<Suspended>,
    trial: bool,
}

fn look(ctx: &Ctx) -> Look {
    let st = load_state(&ctx.paths);
    let boot = ctx.clock.boot_id();
    Look {
        cfg: load_config(&ctx.paths),
        trial: st.trial.as_ref().is_some_and(|t| t.boot_id == boot),
        run: st.hotspot.filter(|h| h.boot_id == boot),
        wait: st.suspended.filter(|s| s.boot_id == boot),
    }
}

/// The loop of the follower's unit.
pub fn follow(ctx: &Ctx) {
    let mut memo = Memo::default();
    loop {
        match tick(ctx, &mut memo) {
            Ok(Tick::Done) => return,
            Ok(_) => {}
            Err(e) => ctx.log(&format!("follow: {e}")),
        }
        ctx.clock.sleep_ms(TICK_MS);
    }
}

/// One look, and at most one change.
pub fn tick(ctx: &Ctx, memo: &mut Memo) -> Result<Tick> {
    ctx.quiet.set(true);
    let r = tick_quietly(ctx, memo);
    ctx.quiet.set(false);
    r
}

fn tick_quietly(ctx: &Ctx, memo: &mut Memo) -> Result<Tick> {
    let now = ctx.clock.mono_ms();
    let l = look(ctx);
    // a change waits for Keep: it is the person's, and it may yet go back
    if l.trial {
        memo.candidate = None;
        memo.gone_since = None;
        return Ok(Tick::Idle);
    }
    // a hotspot that sits on the radio itself and did not start again: there is no channel to follow, only the trying
    let on_radio = |w: &Suspended| w.reason == Waiting::Restore && (l.cfg.mode != Mode::Both || w.profile == keyfile::HOTSPOT_RADIO_PROFILE);
    if let (None, Some(w)) = (&l.run, &l.wait) {
        if on_radio(w) {
            return retry_on_radio(ctx, memo, w);
        }
    }
    let dual_up = l.run.as_ref().is_some_and(|r| r.iface == AP_IFACE);
    if l.cfg.mode != Mode::Both || !(dual_up || (l.run.is_none() && l.wait.is_some())) {
        return Ok(Tick::Done);
    }
    if l.wait.as_ref().and_then(|w| w.deadline_ms).is_some_and(|d| now >= d) {
        let _lock = Lock::take(ctx)?;
        let mut st = load_state(&ctx.paths);
        st.suspended = None;
        save_state(&ctx.paths, &st)?;
        return Ok(Tick::Done);
    }
    let Some(radio) = radio::managed_radio(ctx) else { return Ok(Tick::Idle) };
    let joined = devices(ctx).iter().any(|(d, _, s)| d == &radio.iface && s.starts_with("connected"));
    let client = if joined { radio::client_channel(ctx, &radio) } else { None };

    let Some((ch, mhz)) = client else {
        // roaming, out of range or between two access points: nothing is decided from no channel
        memo.candidate = None;
        let since = *memo.gone_since.get_or_insert(now);
        if let Some(run) = &l.run {
            if !memo.made_way && now - since >= CLIENT_GONE_MS {
                let channel = run.channel.or_else(|| profile_channel(ctx, &run.profile));
                let done = take_down(ctx, Waiting::Client, channel)?;
                memo.made_way |= done;
                return Ok(if done { Tick::Waits(Waiting::Client) } else { Tick::Idle });
            }
        } else if let Some(w) = &l.wait {
            // no network for a minute, whatever the hotspot waited for: it comes back where it last was, so that nobody is left without a way in
            if now - since >= MAKE_WAY_MS && now.saturating_sub(w.since_ms) >= MAKE_WAY_MS && now >= memo.retry_after {
                let channel = profile_channel(ctx, &w.profile).unwrap_or(6);
                memo.made_way = true; // and it stays: the radio is not taken from it again until the network has been back
                return put_up(ctx, memo, &radio, channel);
            }
        }
        return Ok(Tick::Idle);
    };
    memo.gone_since = None;
    memo.made_way = false;
    if let Some(run) = &l.run {
        if run.channel.or_else(|| profile_channel(ctx, &run.profile)) == Some(ch) {
            memo.candidate = None;
            return Ok(Tick::Idle);
        }
    }
    let since = match memo.candidate {
        Some((c, since)) if c == ch => since,
        _ => {
            memo.candidate = Some((ch, now));
            now
        }
    };
    let held = now - since;
    let blocked = radio::phy_info(ctx, &radio).and_then(|i| radio::ap_channel_problem(&radio::parse_phy_channels(&i), ch, mhz)).is_some();
    if blocked {
        if l.run.is_some() {
            if held >= BLOCKED_MS && take_down(ctx, Waiting::Channel, Some(ch))? {
                return Ok(Tick::Waits(Waiting::Channel));
            }
        } else if l.wait.as_ref().is_some_and(|w| w.reason != Waiting::Channel || w.channel != Some(ch)) {
            // the status bar names the channel the network is on now
            let _lock = Lock::take(ctx)?;
            let mut st = load_state(&ctx.paths);
            if let Some(w) = st.suspended.as_mut() {
                w.reason = Waiting::Channel;
                w.channel = Some(ch);
                save_state(&ctx.paths, &st)?;
            }
        }
        return Ok(Tick::Idle);
    }
    while memo.moves.front().is_some_and(|t| now - t > WINDOW_MS) {
        memo.moves.pop_front();
    }
    let need = if memo.moves.len() >= MOVES_PER_WINDOW { FLAPPING_STABLE_MS } else { STABLE_MS };
    if held < need || now < memo.retry_after {
        return Ok(Tick::Idle);
    }
    put_up(ctx, memo, &radio, ch)
}

/// The waiting hotspot on the radio itself, tried until it starts, the person turns it off or its time is up.
fn retry_on_radio(ctx: &Ctx, memo: &mut Memo, w: &Suspended) -> Result<Tick> {
    let now = ctx.clock.mono_ms();
    let expired = w.deadline_ms.is_some_and(|d| now >= d);
    if !expired && (now < memo.retry_after || radio::managed_radio(ctx).is_none()) {
        return Ok(Tick::Idle);
    }
    let _lock = Lock::take(ctx)?;
    ctx.quiet.set(false);
    let mut st = load_state(&ctx.paths);
    let Some(w) = st.suspended.clone().filter(|s| s.reason == Waiting::Restore && st.hotspot.is_none() && st.trial.is_none()) else { return Ok(Tick::Idle) };
    if expired {
        st.suspended = None;
        save_state(&ctx.paths, &st)?;
        return Ok(Tick::Done);
    }
    memo.retry_after = now + RETRY_MS;
    if let Err(e) = restore_hotspot(ctx, &load_config(&ctx.paths), &w) {
        ctx.log(&format!("wifi_ap_waiting: the hotspot did not start yet: {}", e.code));
        return Ok(Tick::Waits(Waiting::Restore));
    }
    ctx.log("wifi_ap_resumed: the hotspot is on again");
    let channel = load_state(&ctx.paths).hotspot.and_then(|h| h.channel).unwrap_or(0);
    Ok(Tick::Back(channel))
}

fn profile_channel(ctx: &Ctx, profile: &str) -> Option<u32> {
    read_profile(ctx, profile).and_then(|t| keyfile::get(&t, "wifi", "channel")).and_then(|c| c.parse().ok())
}

/// Everything that must still be true once the lock is held: the person may have turned the hotspot off, or begun a change.
fn still(ctx: &Ctx) -> Option<Look> {
    let mut l = look(ctx);
    l.run = l.run.filter(|r| r.iface == AP_IFACE); // never a hotspot that sits on the radio itself
    (!l.trial && l.cfg.mode == Mode::Both && (l.run.is_some() || l.wait.is_some())).then_some(l)
}

/// Takes the running hotspot down and remembers that it waits. Returns false when there is no longer a dual hotspot to take down.
fn take_down(ctx: &Ctx, reason: Waiting, channel: Option<u32>) -> Result<bool> {
    let _lock = Lock::take(ctx)?;
    ctx.quiet.set(false);
    let Some(run) = still(ctx).and_then(|l| l.run).filter(|r| r.iface == AP_IFACE) else { return Ok(false) };
    ctx.log(match reason {
        Waiting::Channel => "wifi_ap_waiting: the network is on a channel where a hotspot is not allowed; the hotspot is off until it moves",
        Waiting::Client => "wifi_ap_waiting: the network did not come back; the hotspot leaves it the radio for a minute",
        Waiting::Failed => "wifi_ap_waiting: the hotspot would not start on the network's channel",
        Waiting::Restore => "wifi_ap_waiting: the hotspot did not start again yet",
    });
    drop_ap(ctx, &run.profile);
    let mut st = load_state(&ctx.paths);
    st.hotspot = None;
    st.suspended = Some(Suspended { boot_id: run.boot_id, profile: run.profile, deadline_ms: run.deadline_ms, rescue: run.rescue, reason, channel, since_ms: ctx.clock.mono_ms() });
    save_state(&ctx.paths, &st)?;
    Ok(true)
}

/// The access point first, then its DHCP and the forwarding drop, then the virtual interface (an idle one may still hold the radio).
fn drop_ap(ctx: &Ctx, profile: &str) {
    nm_down(ctx, profile);
    stop_dhcp(ctx);
    remove_ap0(ctx);
}

fn bring_up_on(ctx: &Ctx, radio: &Radio, profile: &str, channel: u32) -> Result<()> {
    let text = read_profile(ctx, profile).ok_or_else(|| HelperError::new("no_hotspot", "the hotspot's profile is gone"))?;
    let wanted = keyfile::set(&keyfile::set(&text, "wifi", "channel", &channel.to_string()), "wifi", "band", band_of(channel));
    if wanted != text {
        write_profile(ctx, profile, &wanted)?;
        nm_reload(ctx)?;
    }
    ensure_ap0(ctx, radio)?;
    install_forward_drop(ctx, AP_IFACE)?;
    nm_up(ctx, profile, Some(AP_IFACE))?;
    start_dhcp(ctx, AP_IFACE)
}

/// Restarts the running hotspot on `ch`, or brings the waiting one back there.
fn put_up(ctx: &Ctx, memo: &mut Memo, radio: &Radio, ch: u32) -> Result<Tick> {
    let _lock = Lock::take(ctx)?;
    ctx.quiet.set(false);
    let Some(l) = still(ctx) else { return Ok(Tick::Idle) };
    let now = ctx.clock.mono_ms();
    // the network moved again while we waited for the lock: look again
    if let Some((c, _)) = radio::client_channel(ctx, radio) {
        if c != ch && devices(ctx).iter().any(|(d, _, s)| d == &radio.iface && s.starts_with("connected")) {
            return Ok(Tick::Idle);
        }
    }
    let (profile, deadline, rescue) = match (&l.run, &l.wait) {
        (Some(r), _) => (r.profile.clone(), r.deadline_ms, r.rescue),
        (None, Some(w)) => (w.profile.clone(), w.deadline_ms, w.rescue),
        (None, None) => return Ok(Tick::Idle),
    };
    let restart = l.run.is_some();
    if restart {
        nm_down(ctx, &profile);
    }
    memo.moves.push_back(now);
    memo.candidate = None;
    if let Err(e) = bring_up_on(ctx, radio, &profile, ch) {
        ctx.log(&format!("wifi_ap_waiting: the hotspot did not start on channel {ch}: {}", e.code));
        memo.retry_after = now + RETRY_MS;
        drop_ap(ctx, &profile);
        // a hotspot that is still not back from a change that went back keeps saying so
        let restoring = l.wait.as_ref().is_some_and(|w| w.reason == Waiting::Restore);
        let reason = match e.code {
            "ap_channel_not_allowed" => Waiting::Channel,
            _ if restoring => Waiting::Restore,
            _ => Waiting::Failed,
        };
        let mut st = load_state(&ctx.paths);
        st.hotspot = None;
        st.suspended = Some(Suspended { boot_id: ctx.clock.boot_id(), profile, deadline_ms: deadline, rescue, reason, channel: Some(ch), since_ms: now });
        save_state(&ctx.paths, &st)?;
        return Ok(Tick::Waits(reason));
    }
    let mut st = load_state(&ctx.paths);
    let moved = l.run.as_ref().map_or(0, |r| r.rechannelled + 1);
    st.suspended = None;
    st.hotspot = Some(HotspotRun { boot_id: ctx.clock.boot_id(), iface: AP_IFACE.into(), profile, deadline_ms: deadline, rescue, previous: None, channel: Some(ch), rechannelled: moved });
    save_state(&ctx.paths, &st)?;
    if let (false, Some(d)) = (restart, deadline) {
        // the way the hotspot ends, again (its timer went by while it waited, or the box forgot it)
        schedule(ctx, HOTSPOT_TIMER, d.saturating_sub(now) / 1000, "hotspot-expire")?;
    }
    ctx.log(&format!("{}: the hotspot is on channel {ch}", if restart { "wifi_ap_rechannelled" } else { "wifi_ap_resumed" }));
    Ok(if restart { Tick::Moved(ch) } else { Tick::Back(ch) })
}
