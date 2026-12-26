//! "Go back to the plan" (docs/project/deep-sky/unattended-nights.md, decided 2026-12-20): what the box may do BY ITSELF when a plan's run was
//! interrupted, something has to move and nobody answers. The person chose it at Start (`preauth` of `POST /api/run`, kept in the journal's
//! `run_started`); the default, `wait_for_me`, never moves anything.
//!
//! The chain, in this order, each step a line of the journal: the grace (3 minutes by default, announced in `status.run_recovery`, a **Wait** button
//! `POST /api/run/{id}/wait` stops it for good), the proof (one picture and a plate solve where the mount says it points: it must agree within one
//! degree, otherwise nothing moves, ever), the hard limits (`check`, pure), then the executor takes the run up again (`runresume::resume`, `How::Preauth`),
//! which goes to the plan's own target through the server's Go to (the Sun guard, the horizon and the mount's limits hold, never an override, never
//! `allow_unsynced_clock`). At most 3 recoveries a night. A mount whose position the solve contradicts, that reports home or parked unexpectedly, or
//! that moves with nothing of ours, is never moved automatically.

use crate::api::AppState;
use crate::night::unix_now;
use crate::runstore::{read_journal_on, Loaded, RunStore};
use serde_json::{json, Value};
use std::time::Duration;

/// The hard limits (unattended-nights.md, decision 3). The fixed ones are not fields.
#[derive(Clone, Debug, PartialEq)]
pub struct Limits {
    pub max_recoveries: u32,
    pub max_slew_deg: f64,
    pub min_sun_sep_deg: f64,
    pub min_alt_deg: f64,
    pub solve_tolerance_deg: f64,
    pub grace_s: f64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits { max_recoveries: 3, max_slew_deg: 120.0, min_sun_sep_deg: 30.0, min_alt_deg: 20.0, solve_tolerance_deg: 1.0, grace_s: 180.0 }
    }
}

/// What the box knows just before it would move the mount.
#[derive(Clone, Debug, Default)]
pub struct Facts {
    pub clock_trusted: bool,
    pub mount_link_up: bool,
    pub mount_slewing: bool,
    /// The mount says it is at home or parked, and the run did not park it itself.
    pub mount_home_or_parked: bool,
    /// How far (degrees) the plate solve of where the mount points is from where the mount says. `None`: no solve.
    pub solve_offset_deg: Option<f64>,
    pub recoveries_done: u32,
    /// The target's separation from the Sun, its altitude now and its own minimum altitude.
    pub target_sun_sep_deg: f64,
    pub target_alt_deg: f64,
    pub target_min_alt_deg: f64,
    /// The distance from where the mount points (proven) to the target.
    pub slew_deg: f64,
}

/// Why the box does not move: the word is the journal's and the end of a message key (`run.unattended.<word>`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    TooManyRecoveries,
    ClockDoubtful,
    MountNotAnswering,
    MountMoving,
    MountLostItsPosition,
    NoSolve,
    SolveDisagrees,
    TooCloseToSun,
    TooLow,
    SlewTooLong,
}

impl Refusal {
    pub fn word(self) -> &'static str {
        match self {
            Refusal::TooManyRecoveries => "too_many_recoveries",
            Refusal::ClockDoubtful => "clock_doubtful",
            Refusal::MountNotAnswering => "mount_not_answering",
            Refusal::MountMoving => "mount_moving",
            Refusal::MountLostItsPosition => "mount_lost_its_position",
            Refusal::NoSolve => "no_solve",
            Refusal::SolveDisagrees => "solve_disagrees",
            Refusal::TooCloseToSun => "too_close_to_sun",
            Refusal::TooLow => "too_low",
            Refusal::SlewTooLong => "slew_too_long",
        }
    }
}

/// The hard limits, in order. `Ok`: the box may go back to the plan's target. Pure.
pub fn check(f: &Facts, l: &Limits) -> Result<(), Refusal> {
    if f.recoveries_done >= l.max_recoveries {
        return Err(Refusal::TooManyRecoveries);
    }
    if !f.clock_trusted {
        return Err(Refusal::ClockDoubtful);
    }
    if !f.mount_link_up {
        return Err(Refusal::MountNotAnswering);
    }
    if f.mount_slewing {
        return Err(Refusal::MountMoving);
    }
    if f.mount_home_or_parked {
        return Err(Refusal::MountLostItsPosition);
    }
    match f.solve_offset_deg {
        None => return Err(Refusal::NoSolve),
        Some(o) if !o.is_finite() || o > l.solve_tolerance_deg => return Err(Refusal::SolveDisagrees),
        Some(_) => {}
    }
    if f.target_sun_sep_deg < l.min_sun_sep_deg {
        return Err(Refusal::TooCloseToSun);
    }
    if f.target_alt_deg < l.min_alt_deg.max(f.target_min_alt_deg) {
        return Err(Refusal::TooLow);
    }
    if f.slew_deg > l.max_slew_deg {
        return Err(Refusal::SlewTooLong);
    }
    Ok(())
}

/// Automatic recoveries a run has made: the `resumed` lines of `how` `preauth`.
pub fn recoveries(entries: &[crate::runstore::Entry]) -> u32 {
    entries.iter().filter(|e| e.k == "resumed" && e.text("how") == Some("preauth")).count() as u32
}

/// A `preauth_cancelled` line after the last `interrupted` line: the person said Wait.
pub fn cancelled(entries: &[crate::runstore::Entry]) -> bool {
    for e in entries.iter().rev() {
        match e.k.as_str() {
            "preauth_cancelled" => return true,
            "interrupted" | "resumed" => return false,
            _ => {}
        }
    }
    false
}

/// The pointing (RA hours, Dec degrees) of the target of the run's next work: the first target with frames left, from the plan.
fn next_target(st: &AppState, entries: &[crate::runstore::Entry], state: &crate::runstore::RunState) -> Option<(crate::planrun::TargetRun, f64, f64)> {
    let started = entries.iter().find(|e| e.k == "run_started")?;
    let plan = st.opts.plans.get(started.text("plan_id")?)?;
    let z = chrono::Local;
    let evening = started.fields.get("evening").and_then(Value::as_array).and_then(|a| Some((a.first()?.as_i64()?, a.get(1)?.as_i64()?, a.get(2)?.as_i64()?)))?;
    let done = crate::runresume::done_counts(state);
    let skipped = crate::runcontrol::skipped_targets(entries);
    let mut plan = plan;
    let panels_done = entries.iter().find(|e| e.k == "run_started").and_then(|e| e.fields.get("panels_done")).and_then(serde_json::Value::as_array).into_iter().flatten().filter_map(|v| v.as_str().map(str::to_string)).collect();
    crate::mosaic::without(&mut plan.form, &panels_done);
    let t = crate::planrun::target_runs(&plan.form, &plan.name, evening, &z, None, &done).into_iter().find(|t| !t.all_done() && !skipped.contains(&t.id))?;
    let (ra, dec) = (t.ra_h, t.dec_deg);
    Some((t, ra, dec))
}

/// Stops the grace: the person said Wait. The run stays waiting for Resume.
pub fn wait_route_effect(store: &RunStore, run_id: &str) -> bool {
    let Loaded::Run(f) = store.load_active() else { return false };
    if f.run_id != run_id || f.state.status != "waiting_for_resume" {
        return false;
    }
    let _one = crate::runstore::ONE_LINE.lock().unwrap_or_else(|e| e.into_inner());
    let Ok(mut j) = crate::runstore::Journal::open_on(store.fs(), &store.journal_path(run_id)) else { return false };
    j.append(&crate::runrec::now_utc(), "preauth_cancelled", json!({"by": "person"}).as_object().cloned().unwrap_or_default(), crate::runstore::Sync::Now).is_ok()
}

fn put(store: &RunStore, run_id: &str, k: &str, v: Value) {
    let _one = crate::runstore::ONE_LINE.lock().unwrap_or_else(|e| e.into_inner());
    if let Ok(mut j) = crate::runstore::Journal::open_on(store.fs(), &store.journal_path(run_id)) {
        let _ = j.append(&crate::runrec::now_utc(), k, v.as_object().cloned().unwrap_or_default(), crate::runstore::Sync::Now);
    }
}

fn grace_view(st: &AppState, run_id: &str, until: Option<f64>) {
    let mut g = st.opts.night.recovery.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(r) = g.as_mut().filter(|r| r.run_id == run_id) {
        r.grace_until_unix = until;
    }
}

/// The chain for a run that waits because the mount or the rotator must move. Returns what it did, for the log and the tests.
pub async fn chain(st: AppState, run_id: String, limits: Limits) -> Result<(), Refusal> {
    let night = st.opts.night.clone();
    let Some(dirs) = night.runs.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return Err(Refusal::MountNotAnswering) };
    let store = RunStore::in_state_dir(&dirs.state_dir);
    let still = |store: &RunStore| matches!(store.load_active(), Loaded::Run(f) if f.run_id == run_id && f.state.status == "waiting_for_resume");
    let read = || read_journal_on(store.fs().as_ref(), &store.journal_path(&run_id)).ok().map(|r| r.entries);
    let Some(entries) = read() else { return Err(Refusal::MountNotAnswering) };
    let started = entries.iter().find(|e| e.k == "run_started");
    // a night a person had ended is never gone back to
    if started.and_then(|e| e.text("preauth")) != Some("go_back_to_the_plan") || crate::runcontrol::end_requested(&entries) {
        return Ok(());
    }
    // 1. the grace: announced, with the time, and a Wait stops it
    let until = unix_now() + limits.grace_s;
    put(&store, &run_id, "preauth_grace", json!({"until_unix": until}));
    grace_view(&st, &run_id, Some(until));
    while unix_now() < until {
        if !still(&store) {
            grace_view(&st, &run_id, None);
            return Ok(());
        }
        if read().is_some_and(|e| cancelled(&e)) {
            grace_view(&st, &run_id, None);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(500)).await;
    }
    grace_view(&st, &run_id, None);
    if !still(&store) {
        return Ok(());
    }
    // 2. the facts: the proof is a solve of where the mount says it points
    let refuse = |why: Refusal| {
        put(&store, &run_id, "preauth_refused", json!({"why": why.word()}));
        st.engine.journal.append(json!({"t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": "run_preauth_refused", "detail": {"run": run_id, "why": why.word()}}));
        Err(why)
    };
    let entries = read().unwrap_or_default();
    let state = crate::runstore::replay(&run_id, &entries);
    let status = st.engine.status_now();
    let boot = crate::runrec::boot_now();
    let last_seen = entries.iter().rev().find(|e| e.k != "preauth_grace").and_then(|e| crate::runrec::unix_of(&e.t));
    let mut f = Facts { clock_trusted: crate::runrec::clock_trusted(boot.now_unix, last_seen, boot.ntp_synced), recoveries_done: recoveries(&entries), ..Default::default() };
    let Some(m) = status.mount.as_ref() else { return refuse(Refusal::MountNotAnswering) };
    f.mount_link_up = m.link_up;
    f.mount_slewing = m.slewing == Some(true) || status.goto.is_some();
    let parked_by_run = entries.iter().any(|e| e.k == "motion_done" && matches!(e.text("kind"), Some("park" | "home")));
    // a position in doubt (switched on again who knows where, issue #600) is a lost position, whatever parked or home say
    f.mount_home_or_parked = m.power_on_doubt == Some("position") || ((m.park == Some(skyctl_core::ParkState::Parked) || m.at_home == Some(true)) && !parked_by_run);
    if let Err(r) = check(&Facts { solve_offset_deg: Some(0.0), ..f.clone() }, &limits) {
        if !matches!(r, Refusal::TooCloseToSun | Refusal::TooLow | Refusal::SlewTooLong) {
            return refuse(r);
        }
    }
    let exposure = 5.0;
    let offset_deg = match crate::recentre::prove_position(&st, exposure).await {
        Ok(arcmin) => Some(arcmin / 60.0),
        Err(_) => None,
    };
    put(&store, &run_id, "preauth_proof", json!({"offset_deg": offset_deg}));
    f.solve_offset_deg = offset_deg;
    // 3. the target and the sky
    let Some((t, ra_h, dec)) = next_target(&st, &entries, &state) else { return refuse(Refusal::NoSolve) };
    let site = status.site.as_ref().map(|s| skyctl_sky::horizon::Site::new(s.latitude, s.longitude));
    let (now, tg) = (unix_now(), skyctl_sky::target::Target::fixed(ra_h, dec));
    if let Some(site) = site {
        f.target_sun_sep_deg = skyctl_sky::separation::sun_separation_deg(tg, site, now);
        f.target_alt_deg = tg.sampler(site, now).altitude(now);
    }
    f.target_min_alt_deg = st.opts.plans.get(started.and_then(|e| e.text("plan_id")).unwrap_or("")).and_then(|p| p.form.targets.iter().find(|x| x.id == crate::mosaic::base_id(&t.id)).and_then(|x| x.constraints.min_alt_deg)).unwrap_or(0.0);
    if let Some(floor) = site.and_then(|site| st.opts.night.horizon().alt_at(tg.alt_az(site, now).1)) {
        f.target_min_alt_deg = f.target_min_alt_deg.max(floor);
    }
    f.slew_deg = m.pointing.as_ref().map(|p| skyctl_sky::separation::separation_deg(p.ra_hours, p.dec_deg, ra_h, dec)).unwrap_or(180.0);
    if let Err(r) = check(&f, &limits) {
        return refuse(r);
    }
    if !still(&store) || read().is_some_and(|e| cancelled(&e)) {
        return Ok(());
    }
    // 4. the executor goes to the plan's target again
    match crate::runresume::resume(st.clone(), &run_id, crate::runresume::How::Preauth).await {
        Ok(_) => Ok(()),
        Err(_) => refuse(Refusal::MountNotAnswering),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn good() -> Facts {
        Facts { clock_trusted: true, mount_link_up: true, mount_slewing: false, mount_home_or_parked: false, solve_offset_deg: Some(0.2), recoveries_done: 0, target_sun_sep_deg: 90.0, target_alt_deg: 45.0, target_min_alt_deg: 30.0, slew_deg: 20.0 }
    }

    #[test]
    fn a_proven_mount_and_a_safe_target_may_go_back() {
        assert_eq!(check(&good(), &Limits::default()), Ok(()));
    }

    #[test]
    fn each_hard_limit_refuses_with_its_word() {
        let l = Limits::default();
        let cases: Vec<(Refusal, Box<dyn Fn(&mut Facts)>)> = vec![
            (Refusal::TooManyRecoveries, Box::new(|f| f.recoveries_done = 3)),
            (Refusal::ClockDoubtful, Box::new(|f| f.clock_trusted = false)),
            (Refusal::MountNotAnswering, Box::new(|f| f.mount_link_up = false)),
            (Refusal::MountMoving, Box::new(|f| f.mount_slewing = true)),
            (Refusal::MountLostItsPosition, Box::new(|f| f.mount_home_or_parked = true)),
            (Refusal::NoSolve, Box::new(|f| f.solve_offset_deg = None)),
            (Refusal::SolveDisagrees, Box::new(|f| f.solve_offset_deg = Some(1.5))),
            (Refusal::TooCloseToSun, Box::new(|f| f.target_sun_sep_deg = 29.9)),
            (Refusal::TooLow, Box::new(|f| f.target_alt_deg = 19.9)),
            (Refusal::SlewTooLong, Box::new(|f| f.slew_deg = 120.5)),
        ];
        for (want, f) in cases {
            let mut x = good();
            f(&mut x);
            assert_eq!(check(&x, &l), Err(want), "{want:?}");
        }
        // the target's own minimum altitude counts when it is higher than 20 degrees
        let mut x = good();
        x.target_alt_deg = 25.0;
        assert_eq!(check(&x, &l), Err(Refusal::TooLow));
        // a solve that is not a number is a disagreement, never a pass
        let mut x = good();
        x.solve_offset_deg = Some(f64::NAN);
        assert_eq!(check(&x, &l), Err(Refusal::SolveDisagrees));
    }

    #[test]
    fn the_checks_go_in_order_so_the_first_reason_is_the_one_said() {
        let mut x = good();
        x.recoveries_done = 3;
        x.clock_trusted = false;
        x.solve_offset_deg = None;
        assert_eq!(check(&x, &Limits::default()), Err(Refusal::TooManyRecoveries));
    }

    #[test]
    fn only_preauth_resumes_count_as_recoveries_and_a_wait_stops_until_the_next_interruption() {
        use crate::runstore::Entry;
        let e = |k: &str, how: Option<&str>| Entry { n: 1, t: "2026-12-21T00:00:00.000Z".into(), k: k.into(), fields: how.map(|h| json!({"how": h}).as_object().cloned().unwrap()).unwrap_or_default() };
        let v = vec![e("resumed", Some("preauth")), e("resumed", Some("person")), e("resumed", Some("carry_on")), e("resumed", Some("preauth"))];
        assert_eq!(recoveries(&v), 2);
        assert!(!cancelled(&[e("interrupted", None), e("preauth_grace", None)]));
        assert!(cancelled(&[e("interrupted", None), e("preauth_grace", None), e("preauth_cancelled", None)]));
        assert!(!cancelled(&[e("preauth_cancelled", None), e("interrupted", None)]), "a later interruption starts again");
    }
}
