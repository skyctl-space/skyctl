//! The Go to of the sky (ADR 0070, milestone I2): a Go to a coordinate, `check_only`, and the Sun guard that covers every source.
//!
//! One place judges a Go to. `goto_judge` works out where the target is now (a body, or a J2000 point carried to the date), how high, how far from the
//! Sun, and what the mount is doing; `check_only` answers from it and moves nothing (no mount command at all: it reads only what the engine already
//! knows), the real request is judged again in full. A Go to within `SUN_GUARD_DEG` of the Sun while the Sun is up is refused whatever the target is
//! called (R2); the way past is a ticket the server issued to a `check_only` that was refused for the Sun: bound to the exact target and the mount,
//! 60 seconds, used once, kept in memory only, at most eight (R4).

use super::*;

/// The Sun guard's distance (degrees): the engine's existing number for the planets, no new threshold (ADR 0070, R2).
pub(super) const SUN_GUARD_DEG: f64 = 15.0;
/// The Sun counts as up when its centre is higher than this (degrees): the engine's own horizon rule for a target (a Go to is refused below -1).
const SUN_UP_ALT_DEG: f64 = -1.0;
/// How long a near-Sun ticket lives, and how many may be out at once.
pub(super) const TICKET_SECS: u64 = 60;
const TICKETS_MAX: usize = 8;

/// The distance of the Sun guard on this engine. A test build has no guard unless the test thread asked for one before it spawned the engine
/// (`guard_for_test`), because the Moon and the planets are where the real sky puts them on the day the tests run.
pub(super) fn default_guard() -> Option<f64> {
    #[cfg(test)]
    { return GUARD_FOR_TEST.with(|g| g.get()); }
    #[cfg(not(test))]
    { Some(SUN_GUARD_DEG) }
}

/// How long a ticket lives on this engine (60 seconds; a test build may shorten it for the engine spawned next on its thread).
pub(super) fn default_ticket_life() -> Duration {
    #[cfg(test)]
    { return TICKET_LIFE_FOR_TEST.with(|g| g.get()).unwrap_or(Duration::from_secs(TICKET_SECS)); }
    #[cfg(not(test))]
    { Duration::from_secs(TICKET_SECS) }
}

#[cfg(test)]
thread_local! {
    static GUARD_FOR_TEST: std::cell::Cell<Option<f64>> = const { std::cell::Cell::new(None) };
    static TICKET_LIFE_FOR_TEST: std::cell::Cell<Option<Duration>> = const { std::cell::Cell::new(None) };
}

#[cfg(test)]
pub(crate) fn ticket_life_for_test(life: Duration) { TICKET_LIFE_FOR_TEST.with(|g| g.set(Some(life))); }

/// Test builds: the engine spawned next on this thread guards the Sun at this distance (180 makes every target "near").
#[cfg(test)]
pub(crate) fn guard_for_test(deg: f64) { GUARD_FOR_TEST.with(|g| g.set(Some(deg))); }

/// What a Go to goes to.
#[derive(Clone, Debug)]
pub enum GotoWhat {
    /// "sun" or a body id: the engine knows where it is.
    Body(String),
    /// A J2000 point (a catalogue object the server resolved, a person's object, typed coordinates).
    Point { ra_hours: f64, dec_deg: f64, name: Option<String>, user: bool },
}

#[derive(Clone, Debug)]
pub struct GotoReq {
    pub what: GotoWhat,
    pub check_only: bool,
    pub allow_unsynced_clock: bool,
    pub allow_below_horizon: bool,
    pub allow_near_sun: bool,
    pub ticket: Option<String>,
    /// More FITS cards for the frames taken there (a mosaic panel, ADR 0092).
    pub cards: Vec<(String, String)>,
}

pub(super) struct Ticket {
    id: String,
    key: String,
    until: Instant,
}

/// Where the target is, of date, and what is true of it now.
struct Judged {
    id: &'static str,
    rate: TrackingRate,
    body: Option<skyctl_tracking::bodies::Body>,
    ra: f64,
    dec: f64,
    alt: f64,
    sun_sep: f64,
    sun_alt: f64,
    /// The binding of a ticket: the target to the arcminute (a body by its id) and the mount.
    key: String,
    now: f64,
}

fn unix_now() -> f64 { skyctl_core::clock::sky_now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0) }

fn arcmin(v: f64) -> i64 { (v * 60.0).round() as i64 }

impl Engine {
    /// The mount, for a ticket's binding.
    fn mount_binding(&mut self) -> String {
        self.mnt.mount.info().unwrap_or_default()
    }

    fn goto_judge(&mut self, what: &GotoWhat) -> Result<Judged, String> {
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        let now = unix_now();
        let (id, rate, body, (ra, dec), tkey): (&'static str, TrackingRate, Option<skyctl_tracking::bodies::Body>, (f64, f64), String) = match what {
            GotoWhat::Body(t) if t == "sun" => ("sun", TrackingRate::Solar, None, skyctl_tracking::solar::sun_equatorial(now), "body:sun".into()),
            GotoWhat::Body(t) => {
                let b = skyctl_tracking::bodies::Body::from_id(t).ok_or(format!("unknown target {t}"))?;
                (b.id(), if b == skyctl_tracking::bodies::Body::Moon { TrackingRate::Lunar } else { TrackingRate::Sidereal }, Some(b),
                    skyctl_tracking::bodies::equatorial(b, now, site.latitude, site.longitude), format!("body:{}", b.id()))
            }
            GotoWhat::Point { ra_hours, dec_deg, .. } => {
                ("point", TrackingRate::Sidereal, None, skyctl_sky::apparent::apparent_place(*ra_hours, *dec_deg, now), format!("point:{}:{}", arcmin(*ra_hours * 15.0), arcmin(*dec_deg)))
            }
        };
        let (alt, _) = skyctl_tracking::solar::alt_az(ra, dec, now, site.latitude, site.longitude);
        let (sra, sdec) = skyctl_tracking::solar::sun_equatorial(now);
        let (sun_alt, _) = skyctl_tracking::solar::alt_az(sra, sdec, now, site.latitude, site.longitude);
        let sun_sep = skyctl_tracking::solar::angular_separation_deg(ra, dec, sra, sdec);
        let key = format!("{tkey}|{}", self.mount_binding());
        Ok(Judged { id, rate, body, ra, dec, alt, sun_sep, sun_alt, key, now })
    }

    /// Is this target within the guard's distance of the Sun while the Sun is up? The Sun itself goes by its own path and is never "near".
    fn sun_blocks(&self, j: &Judged) -> bool {
        match self.goto.guard_deg {
            Some(d) => j.id != "sun" && j.sun_alt > SUN_UP_ALT_DEG && j.sun_sep < d,
            None => false,
        }
    }

    fn mint_ticket(&mut self, key: &str) -> String {
        let now = self.now();
        self.goto.tickets.retain(|t| t.until > now);
        while self.goto.tickets.len() >= TICKETS_MAX { self.goto.tickets.remove(0); }
        let id = skyctl_access::new_secret();
        self.goto.tickets.push(Ticket { id: id.clone(), key: key.to_string(), until: now + self.goto.ticket_life });
        id
    }

    /// Uses a ticket: it must be the one issued for this very target and mount, and it is gone whatever happens next.
    fn use_ticket(&mut self, ticket: Option<&str>, key: &str) -> bool {
        let now = self.now();
        self.goto.tickets.retain(|t| t.until > now);
        let Some(ticket) = ticket else { return false };
        match self.goto.tickets.iter().position(|t| t.id == ticket) {
            Some(i) => { let t = self.goto.tickets.remove(i); t.key == key }
            None => false,
        }
    }

    /// The guard of the body path (`cmd_mount_goto`): the Sun is always allowed, the rest must not be near it unless `near_sun_ok`.
    pub(super) fn body_sun_guard(&mut self, id: &str, near_sun_ok: bool) -> Result<(), String> {
        if near_sun_ok || id == "sun" { return Ok(()) }
        let j = self.goto_judge(&GotoWhat::Body(id.to_string()))?;
        if self.sun_blocks(&j) { return Err(near_sun_error(&j)); }
        Ok(())
    }

    /// The forbidden positions of the active optical setup (issue #430), for a slew to `(ra, dec)` (of date, hours and degrees) now.
    /// The target and the straight-line way from where the mount was last seen; no mount is read. No setup, or none with limits: nothing is forbidden.
    pub(super) fn limits_guard(&mut self, ra: f64, dec: f64, now: f64) -> Result<(), String> {
        let Some(site) = self.site_time.site else { return Ok(()) };
        let Some(setup) = self.cam.setups.active_setup() else { return Ok(()) };
        let Some(limits) = setup.limits else { return Ok(()) };
        let name = setup.name.clone();
        let lst = skyctl_tracking::solar::local_sidereal_hours(now, site.longitude);
        // the way there is modelled as two equatorial axes turning together: an alt-az mount takes another, so only its target is judged
        let from = match self.mnt.pointing.filter(|_| !self.alt_az()) {
            Some(((pra, pdec), at)) if at.elapsed() < Duration::from_secs(10) => Some((hour_angle_wrapped(lst, pra), pdec)),
            _ => None,
        };
        let to = (hour_angle_wrapped(lst, ra), dec);
        crate::mountlimits::check_slew(&limits, from, to, site.latitude).map_err(|v| {
            let key = match (v.what, v.at_target) {
                ("altitude", true) => "error.goto.limit_target_altitude",
                ("altitude", false) => "error.goto.limit_path_altitude",
                (_, true) => "error.goto.limit_target_hour_angle",
                (_, false) => "error.goto.limit_path_hour_angle",
            };
            let f = |x: f64| format!("{:.1}", x);
            crate::msg::keyed(key, &[("setup", name.clone()), ("value", f(v.value)), ("from", f(v.limit_from)), ("to", f(v.limit_to))])
        })
    }

    pub(super) fn cmd_goto_sky(&mut self, req: GotoReq) -> Reply {
        if req.check_only { return Ok(self.goto_check(&req)); }
        // the real request is judged again in full, whatever a check said
        let mut near_sun_ok = false;
        if req.allow_near_sun {
            let key = self.goto_judge(&req.what)?.key;
            if !self.use_ticket(req.ticket.as_deref(), &key) {
                return Err(crate::msg::keyed("error.goto.ticket_invalid", &[]));
            }
            near_sun_ok = true;
        }
        match &req.what {
            GotoWhat::Body(t) => self.cmd_mount_goto_g(t.clone(), req.allow_unsynced_clock, req.allow_below_horizon, near_sun_ok),
            GotoWhat::Point { name, .. } => self.goto_point(&req, name.clone(), near_sun_ok),
        }
    }

    /// The preflight every Go to has, read-only. The first thing that stops it, as the refusal's text.
    fn goto_preflight(&mut self) -> Result<(), String> {
        self.require_idle()?;
        self.require_not_parked()?;
        self.require_position_trusted()?;
        if !self.mnt.mount.connected() { return Err(crate::msg::keyed("error.no_mount_connected", &[])); }
        Ok(())
    }

    fn goto_point(&mut self, req: &GotoReq, name: Option<String>, near_sun_ok: bool) -> Reply {
        self.goto_point_with(req, name, near_sun_ok, true)
    }

    /// A Go to a point. `with_offset` false leaves the learned pointing offset out: the hand search steps are relative to where the mount says it is.
    pub(super) fn goto_point_with(&mut self, req: &GotoReq, name: Option<String>, near_sun_ok: bool, with_offset: bool) -> Reply {
        self.goto_preflight()?;
        let GotoWhat::Point { .. } = &req.what else { return Err("not a point".into()) };
        let site = self.site_time.site.ok_or("set your site first: Settings > Site and clock (latitude and longitude)")?;
        self.check_ntp_now();
        if self.site_time.ntp_sync == Some(false) && !req.allow_unsynced_clock {
            return Err(crate::msg::keyed("error.the_pi_s_clock_is_not_2", &[("name", "the target".to_string())]));
        }
        let j = self.goto_judge(&req.what)?;
        if !near_sun_ok && self.sun_blocks(&j) { return Err(near_sun_error(&j)); }
        if j.alt < -1.0 && !req.allow_below_horizon {
            return Err(crate::msg::keyed("error.goto.point_below_the_horizon", &[("alt", format!("{:.0}", j.alt))]));
        }
        self.limits_guard(j.ra, j.dec, j.now)?;
        self.stop_guiding_quietly();
        self.stop_tracker_for_goto(None, name.as_deref());
        let ((ra, dec), pointing_used) = if with_offset { self.with_pointing_offset((j.ra, j.dec), j.now) } else { ((j.ra, j.dec), None) };
        let st = SiteTime { latitude_deg: site.latitude, longitude_east_deg: site.longitude, unix_secs: j.now as i64, utc_offset_minutes: chrono::Local::now().offset().local_minus_utc() / 60 };
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        let from = match self.mnt.pointing {
            Some((p, at)) if at.elapsed() < Duration::from_secs(10) => Some(p),
            _ => m.equatorial().ok().flatten(),
        };
        m.set_site_time(&st).map_err(|e| e.to_string())?;
        self.site_time.sent = Some(st.unix_secs);
        let mut m = self.mnt.mount.port().ok_or("no mount connected")?;
        self.mnt.intent.begin("goto", true);
        if let Err(e) = m.goto_equatorial(ra, dec) { self.mnt.intent.end(); return Err(e.to_string()); }
        self.mnt.tracking = false; // the mount stops for the slew; tracking is switched on at arrival
        self.goto.last_point = name.clone().map(|n| (n, ra, dec));
        self.goto.last_cards = req.cards.clone();
        self.goto.state = Some(GotoState { started: self.now(), moved: false, last_check: self.now(), target: "point", rate: j.rate, body: None, attempt: 0, from, to: (ra, dec), name: name.clone() });
        self.mnt.sync_ha_ref = Some(hour_angle_wrapped(skyctl_tracking::solar::local_sidereal_hours(j.now, site.longitude), ra));
        self.event("goto", json!({ "target": "point", "name": name, "ra_hours": ra, "dec_deg": dec, "altitude_deg": j.alt, "separation_sun_deg": j.sun_sep, "pointing_offset": pointing_used, "near_sun_ticket_used": near_sun_ok }));
        Ok(json!({ "target": "point", "name": name, "ra_hours": ra, "dec_deg": dec, "altitude_deg": j.alt }))
    }

    /// `check_only`: what a Go to would do, and nothing else. It sends no command to the mount and changes nothing but the ticket store.
    fn goto_check(&mut self, req: &GotoReq) -> Value {
        let judged = self.goto_judge(&req.what);
        let j = match judged {
            Ok(j) => j,
            Err(e) => return refuse_json(&e, None),
        };
        let user = matches!(req.what, GotoWhat::Point { user: true, .. });
        let mut out = json!({
            "would": "go", "kind": "ok",
            "ra_hours": r(j.ra, 1e6), "dec_deg": r(j.dec, 1e5), "separation_sun_deg": r(j.sun_sep, 1e2), "alt_deg": r(j.alt, 1e2),
            "below_limit": j.alt < -1.0, "ends_tracking_on": true,
        });
        if let Some(((pra, pdec), _)) = self.mnt.pointing {
            out["turn_deg"] = json!(r(skyctl_tracking::solar::angular_separation_deg(pra, pdec, j.ra, j.dec), 1e1));
        }
        // what the axes would do, where the driver chooses the pose (turn_deg is the distance on the sky, which does not show a flip). The same
        // learned offset as the Go to adds, and its record of which one was used is put back: a check changes nothing
        let used = self.pointing.used;
        let ((ra, dec), _) = self.with_pointing_offset((j.ra, j.dec), j.now);
        self.pointing.used = used;
        if let Some(p) = self.mnt.mount.goto_preview(ra, dec) {
            out["flip"] = json!(p.flip);
            out["axis_turn"] = json!({ "ra_deg": r(p.ra_axis_deg, 1e1), "dec_deg": r(p.dec_axis_deg, 1e1) });
        }
        let refuse = |out: &mut Value, kind: &str, text: &str| {
            let (key, params) = crate::msg::lookup(text).map(|(k, p)| (k, Value::Object(p))).unwrap_or_default();
            out["would"] = json!("refuse");
            out["kind"] = json!(kind);
            out["reason"] = json!(text);
            out["reason_key"] = json!(key);
            out["reason_params"] = params;
        };
        // the mount's state first (a parked mount is the reason, whatever the Sun does), then the Sun, the horizon, then what the page words
        if let Err(e) = self.goto_preflight() {
            refuse(&mut out, "ok", &e);
            return out;
        }
        if self.sun_blocks(&j) {
            let e = near_sun_error(&j);
            refuse(&mut out, "sun", &e);
            let key = j.key.clone();
            let ticket = self.mint_ticket(&key);
            out["near_sun"] = json!({ "ticket": ticket, "expires_s": TICKET_SECS, "separation_deg": r(j.sun_sep, 1e1) });
            return out;
        }
        if j.alt < -1.0 && !(req.allow_below_horizon && (j.body.is_some() || matches!(req.what, GotoWhat::Point { .. }))) {
            let e = if matches!(req.what, GotoWhat::Point { .. }) {
                crate::msg::keyed("error.goto.point_below_the_horizon", &[("alt", format!("{:.0}", j.alt))])
            } else {
                crate::msg::keyed("error.is_below_the_horizon_altitude_degrees", &[("name", crate::msg::term(j.id)), ("alt", format!("{:.0}", j.alt))])
            };
            refuse(&mut out, "limit", &e);
            return out;
        }
        if let Err(e) = self.limits_guard(j.ra, j.dec, j.now) {
            refuse(&mut out, "limit", &e);
            return out;
        }
        self.check_ntp_now();
        if self.site_time.ntp_sync == Some(false) && !req.allow_unsynced_clock {
            let e = crate::msg::keyed("error.the_pi_s_clock_is_not_2", &[("name", crate::msg::term(j.id))]);
            refuse(&mut out, "ok", &e);
            return out;
        }
        // the kind: what the person is told before the red button
        let leaves = self.mnt.tracking && matches!(self.mnt.rate, TrackingRate::Solar | TrackingRate::Lunar) || self.out.status.guiding.state != "off";
        let kind = if j.alt < -1.0 { "limit" } else if user { "user" } else if leaves { "leave" } else if !self.mnt.tracking { "trackoff" } else { "ok" };
        out["kind"] = json!(kind);
        out
    }
}

fn r(v: f64, k: f64) -> f64 { (v * k).round() / k }

fn near_sun_error(j: &Judged) -> String {
    if j.id == "point" {
        crate::msg::keyed("error.goto.point_near_the_sun", &[("sep", format!("{:.0}", j.sun_sep))])
    } else {
        crate::msg::keyed("error.goto.near_the_sun", &[("name", crate::msg::term(j.id)), ("sep", format!("{:.0}", j.sun_sep))])
    }
}

fn refuse_json(text: &str, kind: Option<&str>) -> Value {
    let (key, params) = crate::msg::lookup(text).map(|(k, p)| (k, Value::Object(p))).unwrap_or_default();
    json!({ "would": "refuse", "kind": kind.unwrap_or("ok"), "reason": text, "reason_key": key, "reason_params": params })
}
