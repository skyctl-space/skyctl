//! The Guiding Assistant in the engine (slice GA3, docs/project/deep-sky/guiding-assistant/server-design.md). The pure parts are
//! `skyctl_tracking::guideassist`; this file is the wiring.
//!
//! It runs inside a star guider that is guiding. While it measures, the guider goes on finding the star every frame and **sends nothing**. The
//! backlash test then sends Dec guide pulses through the one pulse path (`star_send`, ended and stopped by `step_star_guide`), so a Stop motion, a
//! lost mount and a shutdown end it as they end guiding. Corrections are never left off: they are off only while `run` is `Some`, and every way
//! out (the time is over, the person stops it, the star or the frames are lost, the camera drops, the guider stops) takes `run`. It ends by itself
//! after the time asked for, so a closed page changes nothing.

use super::star_guide::*;
use super::*;
use skyctl_tracking::guideassist::{recommend, BacklashAction, BacklashParams, BacklashTest, MeasureStats, Measured, Sample, MAX_SECONDS, MIN_SECONDS};
use skyctl_tracking::phd2::smartmove::{min_move_recs, smart_default_min_move, MinMoveContext};
use skyctl_tracking::starguide::{Measurement, StarTracker, TrackParams};
use skyctl_tracking::starwatch::{StarWatch, WatchParams};

/// A run that sees no usable star (or no frame) for this long ends.
const LOST_LIMIT: Duration = Duration::from_secs(30);
/// A measurement the person stops early still gives a result when it has run this long (seconds).
const PARTIAL_SECONDS: f64 = 30.0;
/// The results kept for each camera and mount.
const KEPT: usize = 3;
/// The most points sent for the live plot.
const LIVE_POINTS: usize = 300;
const KEY: &str = "star_assistant_results";

pub(super) struct AssistRun {
    seconds: f64,
    backlash: bool,
    /// The last frame in which the star was measured (or the last pulse sent).
    seen: Instant,
    stats: MeasureStats,
    scale: f64,
    dec_deg: f64,
    /// Set when the measurement is over and the backlash test runs.
    measured: Option<Measured>,
    test: Option<BacklashTest>,
    tracker: Option<StarTracker>,
}

#[derive(Default)]
pub(super) struct AssistUnit {
    pub(super) run: Option<AssistRun>,
    /// Why the last run did not finish (a word; cleared by the next start).
    failed: Option<String>,
    /// The last run of this process ended with a result.
    done: bool,
}

fn round(v: f64, places: i32) -> f64 { let k = 10f64.powi(places); (v * k).round() / k }

fn thin<T: Clone>(v: &[T], max: usize) -> Vec<T> {
    let step = v.len().div_ceil(max).max(1);
    v.iter().step_by(step).cloned().collect()
}

/// The numbers of a measurement, in arc seconds.
fn numbers(m: &Measured, scale: f64, dec_deg: f64) -> Value {
    let dec_drift = m.dec_drift_px_s * scale * 60.0;
    json!({
        "frames": m.frames, "seconds": round(m.seconds, 0),
        "seeing_arcsec": round(((m.hf_ra_px * m.hf_ra_px + m.hf_dec_px * m.hf_dec_px) / 2.0).sqrt() * scale, 2),
        "hf_ra_arcsec": round(m.hf_ra_px * scale, 2), "hf_dec_arcsec": round(m.hf_dec_px * scale, 2),
        "ra_drift_arcsec_min": round(m.ra_drift_px_s * scale * 60.0, 2), "dec_drift_arcsec_min": round(dec_drift, 2),
        // the corrections a one-way guider would need: against the drift
        "dec_pull": if m.dec_drift_px_s > 0.0 { "south" } else { "north" },
        "ra_peak_arcsec": round(m.ra_peak_px * scale, 1), "ra_rate_arcsec_s": round(m.ra_rate_max_px_s * scale, 2),
        "polar_arcmin": skyctl_tracking::guideassist::polar_error_arcmin(dec_drift, dec_deg).map(|v| round(v, 1)),
        "dec_deg": round(dec_deg, 1),
    })
}

fn trace_of(t: &BacklashTest, scale: f64) -> Vec<Value> {
    t.trace().iter().map(|p| json!({ "leg": p.leg.word(), "dec_arcsec": round(p.dec_px * scale, 1) })).collect()
}

fn results_in(file: &std::path::Path, ctx: &crate::calstore::Context) -> Vec<Value> {
    let all = crate::config::read(file).remove(KEY).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let mine = json!(ctx);
    all.into_iter().filter(|e| e.get("context") == Some(&mine)).filter_map(|e| e.get("result").cloned()).collect()
}

/// Adds a result, keeping the newest [`KEPT`] of each rig and 16 rigs' worth in all.
fn save_result(file: &std::path::Path, ctx: &crate::calstore::Context, result: &Value) -> Result<(), String> {
    let mut all = crate::config::read(file).remove(KEY).and_then(|v| v.as_array().cloned()).unwrap_or_default();
    let mine = json!(ctx);
    all.insert(0, json!({ "context": mine, "result": result }));
    let mut n = 0;
    all.retain(|e| if e.get("context") == Some(&mine) { n += 1; n <= KEPT } else { true });
    all.truncate(KEPT * 16);
    crate::config::set(file, KEY, Value::Array(all))
}

impl Engine {
    pub(super) fn cmd_guide_assistant_start(&mut self, seconds: f64, backlash: bool) -> Reply {
        if self.assist.run.is_some() { return Err(crate::msg::keyed("error.guide.assistant_running", &[])); }
        if !(MIN_SECONDS..=MAX_SECONDS).contains(&seconds) { return Err(crate::msg::keyed("error.guide.assistant_seconds", &[])); }
        if self.star.phase != StarPhase::Guiding { return Err(crate::msg::keyed("error.guide.assistant_needs_guiding", &[])); }
        if self.star.watch.is_lost() { return Err(crate::msg::keyed("error.guide.assistant_needs_star", &[])); }
        self.require_no_field_rotation()?;
        self.require_not_parked()?;
        if !self.mnt.tracking { return Err(crate::msg::keyed("error.enable_the_mount_s_sky_tracking", &[])); }
        let facts = self.motion_facts(self.now());
        if facts.goto || facts.flip || facts.polar_turn || self.focus.autofocus.is_some() { return Err(crate::msg::keyed("error.guide.assistant_busy", &[])); }
        if self.out.status.capture.state != "idle" { return Err(crate::msg::keyed("error.a_recording_is_running", &[])); }
        // a calibration made on the other side of the pier is not this side's
        if let (Some(a), Some(b)) = (self.star.cal_info.and_then(|i| i.side), self.pier_side_now()) {
            if a != b { return Err(crate::msg::keyed("error.guide.assistant_side", &[])); }
        }
        let scale = self.star_scale()
            .ok_or_else(|| crate::msg::keyed("error.guide.optics_needed", &[]))?;
        let cal = self.star.guide.as_ref().map(|g| g.cal).ok_or_else(|| crate::msg::keyed("error.guide.assistant_needs_guiding", &[]))?;
        let now = self.now();
        let dec_deg = self.mnt.pointing.map(|((_, d), _)| d).unwrap_or(cal.dec_deg);
        self.star.dither = None;
        self.star.watch.set_settling(false);
        self.assist = AssistUnit { run: Some(AssistRun { seconds, backlash, seen: now, stats: MeasureStats::new(self.guide_exposure_s()), scale, dec_deg, measured: None, test: None, tracker: None }), failed: None, done: false };
        self.guide_subframe_release(); // it looks for stars over the whole frame
        self.event("guide_assistant_started", json!({ "source": "guide_camera", "seconds": seconds, "backlash": backlash }));
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::Note(format!("Guiding Assistant: measuring for {seconds:.0} s, corrections off")));
        self.refresh_star_status();
        self.publish();
        Ok(json!({}))
    }

    /// `POST /api/guide/assistant/stop`: ends the run at once; the guider corrects again. A measurement long enough still gives its result.
    pub(super) fn cmd_guide_assistant_stop(&mut self) -> Reply {
        let Some(run) = self.assist.run.as_ref() else { return Ok(json!({})) };
        let enough = run.measured.is_some() || run.stats.samples().last().zip(run.stats.samples().first()).is_some_and(|(b, a)| b.t - a.t >= PARTIAL_SECONDS);
        // a pulse of the backlash test is cut short (a pulse of guiding still ending is left to end)
        if run.test.is_some() && self.star.seg_end.is_some() {
            self.star.segs.clear();
            self.star.seg_end = None;
            if let Some(mut m) = self.mnt.mount.port() { let _ = m.guide(RadPerSec(0.0), RadPerSec(0.0)); }
            self.end_pulse();
            self.star.pulse_end = self.now();
        }
        if enough { self.assist_finish("stopped") } else { self.assist_abort("stopped"); }
        self.publish();
        Ok(json!({}))
    }

    /// The run ends with nothing to show. Quiet when there is none.
    pub(super) fn assist_abort(&mut self, why: &str) {
        if self.assist.run.take().is_none() { return; }
        self.assist.failed = Some(why.to_string());
        self.event("guide_assistant_failed", json!({ "source": "guide_camera", "reason": why }));
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::Note(format!("Guiding Assistant ended without a result: {why}")));
        if why != "stopped" && why != "guiding_stopped" { self.notice_key("warning", "notice.guide.assistant_failed", &[]); }
        self.assist_guide_again();
    }

    /// The guider corrects again, from a clean state: nothing it saw while it was left alone counts against it.
    fn assist_guide_again(&mut self) {
        if let Some(g) = self.star.guide.as_mut() { g.reset(); }
        self.star.confirmed = 0;
        self.star.errors.clear();
        self.star.lost_since = None;
        self.star.watch = StarWatch::new(WatchParams::guide_camera());
        self.star.drift = skyctl_tracking::starwatch::DriftAgainst::new(skyctl_tracking::starwatch::DRIFT_AGAINST_S);
        self.star.drifting_against = false;
        self.refresh_star_status();
    }

    /// Every turn of the loop: a run that has stopped seeing the star ends, so that corrections are never off for long.
    pub(super) fn step_guide_assistant(&mut self) {
        let Some(run) = self.assist.run.as_ref() else { return };
        let limit = LOST_LIMIT + Duration::from_secs_f64(self.guide_exposure_s() * 2.0);
        if self.star.seg_end.is_none() && self.now().saturating_duration_since(run.seen) >= limit {
            self.assist_abort("no_star");
            self.publish();
        }
    }

    /// A guide frame while the Assistant runs (instead of the guiding one).
    pub(super) fn assist_frame(&mut self, now: Instant, w: usize, h: usize, data: &[u16]) {
        let t = now.saturating_duration_since(self.star.t0).as_secs_f64();
        let exposure = Duration::from_secs_f64(self.guide_exposure_s());
        let clean = self.star.seg_end.is_none() && now.checked_sub(exposure).unwrap_or(now) >= self.star.pulse_end + SETTLE_AFTER_PULSE;
        let Some(cal) = self.star.guide.as_ref().map(|g| g.cal) else { return };
        let Some(run) = self.assist.run.as_mut() else { return };
        if run.test.is_some() {
            if !clean { return; }
            let Some(tr) = run.tracker.as_mut() else { return };
            let m = tr.measure(w, h, data);
            // the offset from the stars' own references, not a place in the picture: the primary star may be changed for another one
            let dec = m.offset.map(|o| cal.to_axes(o).1);
            if dec.is_some() { run.seen = now; }
            let Some(test) = run.test.as_mut() else { return };
            if !matches!(test.next_action(), BacklashAction::Measure) { return; }
            let act = test.measured(dec, t);
            return self.assist_act(act);
        }
        let Some(tr) = self.star.tracker.as_mut() else { return };
        let m: Measurement = tr.measure(w, h, data);
        self.star.stars = m.used as u32;
        self.star.last_snr = Some(m.snr).filter(|_| m.offset.is_some());
        self.star.last_error = m.offset.map(|o| o.len());
        self.star_sample(&m);
        self.star_log_frame(self.star.frames as u32, t, &m, None, vec![]);
        let Some(run) = self.assist.run.as_mut() else { return };
        // a frame taken while the last pulse of guiding was still running or settling is read but does not count
        let Some(off) = m.offset.filter(|_| clean && !m.quality.mass_jump && !m.quality.low_snr) else { return };
        run.seen = now;
        let (ra, dec) = cal.to_axes(off);
        run.stats.push(Sample { t, ra, dec });
        if !run.stats.samples().first().is_some_and(|a| t - a.t >= run.seconds) { return; }
        let Some(measured) = run.stats.measured() else { return self.assist_abort("no_star") };
        run.measured = Some(measured);
        if !run.backlash { return self.assist_finish("done"); }
        // the test follows the star itself, over a larger search: it moves a long way
        let Some(tracker) = StarTracker::lock_on(w, h, data, TrackParams { search_radius: 45.0, ..TrackParams::default() }) else { return self.assist_finish("done") };
        run.tracker = Some(tracker);
        run.test = Some(BacklashTest::new(BacklashParams::new(cal.dec_rate, measured.dec_drift_px_s, measured.hf_dec_px)));
        let detail = numbers(&measured, run.scale, run.dec_deg);
        self.event("guide_assistant_measured", detail);
        self.refresh_star_status();
        self.publish();
    }

    /// The last part of a pulse ended: the backlash test asks for a frame.
    pub(super) fn assist_pulse_done(&mut self) {
        let now = self.now();
        let Some(run) = self.assist.run.as_mut() else { return };
        run.seen = now;
        if let Some(t) = run.test.as_mut() { t.pulsed(); }
    }

    fn assist_act(&mut self, act: BacklashAction) {
        match act {
            BacklashAction::Measure => {}
            BacklashAction::Pulse(ms) => {
                let mut segs: std::collections::VecDeque<PulseSeg> = plan_pulses(0.0, ms, STAR_GUIDE_SPEED).into();
                match segs.pop_front() {
                    Some(first) => { self.star.segs = segs; self.star_send(first); }
                    // too short to send: it counts as done
                    None => self.assist_pulse_done(),
                }
            }
            BacklashAction::Done | BacklashAction::Failed(_) => {
                self.assist_finish("done");
                self.publish();
            }
        }
    }

    /// The result of what was measured: the numbers, the backlash, what to set. Saved, told, and the guider corrects again.
    fn assist_finish(&mut self, how: &str) {
        if self.assist.run.as_ref().is_none_or(|r| r.measured.is_none() && r.stats.measured().is_none()) { return self.assist_abort("no_star"); }
        let Some(run) = self.assist.run.take() else { return };
        let Some(m) = run.measured.or_else(|| run.stats.measured()) else { return };
        let settings = self.star_settings();
        let now_mode = crate::starsettings::parse(&settings.dec_mode).unwrap_or(skyctl_tracking::starguide::DecMode::Both);
        let judged = run.test.as_ref().and_then(|t| t.result());
        let backlash = judged.and_then(|r| r.ok());
        let note = match judged {
            Some(Ok(_)) => None,
            Some(Err(e)) => Some(e.word()),
            None if !run.backlash => Some("not_asked"),
            None => Some("stopped"),
        };
        // PHD2's recommendation of the minimum moves (its `GetMinMoveRecs`) from the Dec series of the run. The Assistant measures with the stars
        // guiding uses, so the multi-star gain is already in the numbers (no 0.9 and no lower floor), and no mount reports high-precision encoders.
        let smart = smart_default_min_move(run.scale);
        let ctx = MinMoveContext { scale_arcsec_px: run.scale, multistar: false, hp_encoders: false };
        let mm = min_move_recs(&run.stats.dec_series(), ctx, smart);
        let r = recommend(&m, backlash, (now_mode, settings.backlash_ms), (mm.ra, mm.dec), mm.is_smart_default);
        let dots: Vec<Value> = thin(run.stats.samples(), 120).iter().map(|s| json!([round(s.ra * run.scale, 2), round(s.dec * run.scale, 2)])).collect();
        let mut result = numbers(&m, run.scale, run.dec_deg);
        result["at_unix"] = json!(chrono::Utc::now().timestamp());
        result["scale_arcsec_px"] = json!(round(run.scale, 3));
        result["backlash"] = backlash.map_or(Value::Null, |b| json!({ "ms": round(b.ms, 0), "at_least": b.at_least, "arcsec": round(b.px * run.scale, 1) }));
        result["backlash_note"] = json!(note);
        result["trace"] = json!(run.test.as_ref().map(|t| trace_of(t, run.scale)).unwrap_or_default());
        result["dots"] = json!(dots);
        result["before"] = json!({ "min_move_px": settings.min_move(Some(run.scale)), "min_move_auto": settings.min_move_auto, "dec_mode": settings.dec_mode, "backlash_ms": settings.backlash_ms });
        // `min_move_auto` is true where PHD2's estimate was not credible and the smart default is what it recommends: applying that puts the axis back on Auto
        result["recommended"] = json!({ "min_move_px": { "ra": round(r.min_move_ra_px, 2), "dec": round(r.min_move_dec_px, 2) }, "min_move_auto": { "ra": r.min_move_is_smart_default, "dec": r.min_move_is_smart_default }, "dec_mode": crate::starsettings::word(r.dec_mode), "backlash_ms": r.backlash_ms });
        if let Some(ctx) = self.star_cal_context() {
            if let Err(e) = save_result(self.storage.config_file(), &ctx, &result) { log::warn!("the Guiding Assistant's result was not saved: {e}"); }
        }
        self.assist.done = true;
        let mut brief = result.clone();
        if let Some(o) = brief.as_object_mut() { o.remove("dots"); o.remove("trace"); o.insert("how".into(), json!(how)); }
        if judged.is_some() { self.event("guide_assistant_backlash", json!({ "source": "guide_camera", "ms": backlash.map(|b| round(b.ms, 0)), "note": note })); }
        self.event("guide_assistant_done", brief);
        self.star_log_event(skyctl_tracking::guidelog::LogEvent::Note(format!(
            "Guiding Assistant: seeing {} arcsec, Dec drift {} arcsec/min, polar error {} arcmin, backlash {}", result["seeing_arcsec"], result["dec_drift_arcsec_min"],
            result["polar_arcmin"], backlash.map_or_else(|| "not measured".to_string(), |b| format!("{:.0} ms", b.ms)))));
        let seeing = format!("{:.2}", result["seeing_arcsec"].as_f64().unwrap_or(0.0));
        let drift = format!("{:.1}", result["dec_drift_arcsec_min"].as_f64().unwrap_or(0.0).abs());
        match backlash {
            Some(b) => self.notice_key("info", "notice.guide.assistant_done_backlash", &[("seeing", seeing), ("drift", drift), ("backlash", format!("{:.1}", b.ms / 1000.0))]),
            None => self.notice_key("info", "notice.guide.assistant_done", &[("seeing", seeing), ("drift", drift)]),
        }
        self.assist_guide_again();
    }

    /// What `status.guide.assistant` says: absent while nothing runs.
    pub(super) fn assist_status(&self) -> Option<crate::status::GuideAssistantStatus> {
        let run = self.assist.run.as_ref()?;
        let elapsed = run.stats.samples().last().zip(run.stats.samples().first()).map_or(0.0, |(b, a)| b.t - a.t);
        Some(crate::status::GuideAssistantStatus {
            phase: if run.test.is_some() { "backlash" } else { "measuring" }, elapsed_s: round(elapsed.min(run.seconds), 0), seconds: run.seconds, backlash: run.backlash,
        })
    }

    /// `GET /api/guide/assistant`: the run going on with its live numbers, and the last results of this camera on this mount.
    pub(super) fn cmd_guide_assistant(&mut self) -> Reply {
        let results = self.star_cal_context().map(|c| results_in(self.storage.config_file(), &c)).unwrap_or_default();
        let status = self.assist_status();
        let live = self.assist.run.as_ref().zip(status.as_ref()).map(|(run, st)| {
            let t0 = run.stats.samples().first().map_or(0.0, |s| s.t);
            let samples: Vec<Value> = thin(run.stats.samples(), LIVE_POINTS).iter().map(|s| json!([round(s.t - t0, 1), round(s.ra * run.scale, 2), round(s.dec * run.scale, 2)])).collect();
            let mut v = json!({ "elapsed_s": st.elapsed_s, "seconds": st.seconds, "backlash": st.backlash, "samples": samples, "numbers": run.measured.or_else(|| run.stats.measured()).map(|m| numbers(&m, run.scale, run.dec_deg)) });
            if let Some(t) = run.test.as_ref() {
                let (step, steps) = t.progress();
                v["leg"] = json!(t.leg().word());
                v["step"] = json!(step);
                v["steps"] = json!(steps);
                v["trace"] = json!(trace_of(t, run.scale));
            }
            v
        });
        let state = match &status { Some(s) => s.phase, None if self.assist.failed.is_some() => "failed", None if self.assist.done => "done", None => "idle" };
        Ok(json!({ "state": state, "reason": self.assist.failed, "live": live, "results": results }))
    }
}
