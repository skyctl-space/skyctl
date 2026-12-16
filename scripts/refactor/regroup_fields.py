#!/usr/bin/env python3
"""Regroup fields of `Engine` into a named group struct (PR 18, docs/project/engine-field-groups.md).

    scripts/refactor/regroup_fields.py <group-name>     # one of the keys of GROUPS below

A RENAME OF FIELD PATHS ONLY: `self.pad_lease` becomes `self.pad.lease`. The field lines (with their doc comments) move out of
`pub struct Engine` into a new struct in `engine/state.rs`, the initial values move out of the literal in `engine/boot.rs` into a
nested literal (same expressions), and every `self.<old>` in crates/server/src becomes `self.<group>.<new>`. What the script does
not catch (a receiver that is not `self`: tests) the compiler names; fix those by the same rename.
"""
import re, sys, pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
SRC = ROOT / "crates/server/src"

# group -> (struct name, field name in Engine, [(old field, new field)])
GROUPS = {
    "mount": ("MountUnit", "mnt", [
        ("mount", "mount"), ("mount_tracking", "tracking"), ("mount_rate", "rate"), ("power_on_doubt", "power_on_doubt"),
        ("rate_source", "rate_source"), ("rate_persisted", "rate_persisted"), ("rate_record", "rate_record"),
        ("mount_state", "state"), ("last_mount_poll", "last_poll"), ("mount_pointing", "pointing"),
        ("pointing_read_moving", "pointing_read_moving"), ("own_stop_until", "own_stop_until"),
        ("last_pointing_read", "last_pointing_read"), ("pointing_read_ms", "pointing_read_ms"),
        ("mount_poll_failures", "poll_failures"), ("pending_mount", "pending"), ("mount_link_was_lost", "link_was_lost"),
        ("sync_ha_ref", "sync_ha_ref"), ("position_synced_at", "position_synced_at"),
        ("tracking_off_since", "tracking_off_since"), ("tracking_off_noticed", "tracking_off_noticed")]),
    "pad": ("PadState", "pad", [
        ("manual_slew_until", "manual_slew_until"), ("stop_watch", "stop_watch"), ("pad_axes", "axes"),
        ("pad_speed", "speed"), ("pad_lease", "lease")]),
    "pointing": ("PointingState", "pointing", [
        ("pointing", "store"), ("pointing_centred_since", "centred_since"), ("pointing_last_learn", "last_learn"),
        ("pointing_used", "used"), ("pointing_prompt_after", "prompt_after")]),
    "site_time": ("SiteTimeState", "site_time", [
        ("mount_site_time", "mount"), ("mount_reports_site_time", "mount_reports"), ("site_time_sent", "sent"),
        ("last_site_time_read", "last_read"), ("auto_sync_done", "auto_sync_done"), ("auto_sync_pref", "auto_sync_pref"),
        ("site", "site"), ("ntp_sync", "ntp_sync"), ("last_ntp_check", "last_ntp_check")]),
    "focus": ("FocusUnit", "focus", [
        ("focuser_drivers", "drivers"), ("focuser", "focuser"), ("last_focuser_poll", "last_poll"), ("last_focuser_try", "last_try"),
        ("autofocus", "autofocus"), ("autofocus_result", "autofocus_result"), ("focus", "state")]),
    "wheel": ("WheelUnit", "wheel", [
        ("wheel_drivers", "drivers"), ("wheel", "wheel"), ("wheel_settings", "settings"), ("last_wheel_poll", "last_poll"),
        ("last_wheel_try", "last_try")]),
    "rotator": ("RotatorUnit", "rotator", [
        ("rotator_drivers", "drivers"), ("rotator", "rotator"), ("rotator_settings", "settings"), ("last_rotator_poll", "last_poll"),
        ("rotator_retry", "retry"), ("last_rotator_notice", "last_notice")]),
    "cover": ("CoverUnit", "cover", [
        ("cover_drivers", "drivers"), ("cover", "cover"), ("last_cover_poll", "last_poll"), ("last_cover_try", "last_try")]),
    "solve": ("SolveUnit", "solve", [
        ("solver_settings", "settings"), ("solver_dl", "dl"), ("solver_program", "program"), ("solver_refresh", "refresh"),
        ("solver_installed", "installed"), ("solve_job", "job"), ("last_solve", "last"), ("exposure_astrometry", "exposure_astrometry"),
        ("measured_scale", "measured_scale")]),
    "power": ("PowerUnit", "power", [
        ("power_off", "off"), ("cooler_off_armed", "cooler_off_armed"), ("power_src", "src"), ("sdk_src", "sdk_src"),
        ("power_override", "override_"), ("power_settings", "settings"), ("awake", "awake"), ("awake_retry", "awake_retry"),
        ("low_batt", "low_batt"), ("batt_warn", "batt_warn"), ("uv_prev", "uv_prev"), ("uv_since", "uv_since"),
        ("uv_stopped", "uv_stopped"), ("uv_events", "uv_events"), ("lowest_v", "lowest_v"), ("low_stop", "low_stop"),
        ("last_power_step", "last_step"), ("awake_error", "awake_error"), ("power_sig", "sig")]),
    "goto": ("GotoUnit", "goto", [("goto", "state"), ("planet_target", "planet_target")]),
    "flip": ("FlipUnit", "flip", [
        ("flip", "state"), ("last_flip", "last_flip"), ("flip_search_limits", "search_limits"), ("flip_learn", "learn"),
        ("flip_learn_since", "learn_since"), ("flip_sight_event", "sight_event"), ("test_level", "test_level"), ("auto_flip", "auto"),
        ("flip_rotate_recordings", "rotate_recordings"), ("flip_rotate_live", "rotate_live"), ("flip_rotation", "rotation"),
        ("auto_pre", "auto_pre"), ("auto_done", "auto_done"), ("auto_late", "auto_late"), ("flip_started_at", "started_at"),
        ("auto_attempts", "auto_attempts"), ("auto_not_before", "auto_not_before"), ("flip_auto", "is_auto"),
        ("flip_summary", "summary"), ("last_auto_check", "last_auto_check"), ("last_auto_warn", "last_auto_warn"),
        ("resume_after_flip", "resume_after_flip")]),
    "eclipse": ("EclipseUnit", "eclipse", [
        ("occluder", "occluder"), ("last_detect", "last_detect"), ("eclipse_mode", "mode"), ("eclipse_trace", "trace"),
        ("trace_by_us", "trace_by_us"), ("trace_idle_since", "trace_idle_since"), ("eclipse_keyframes", "keyframes"),
        ("last_keyframe", "last_keyframe"), ("keyframe_due", "keyframe_due"), ("trace_failed", "trace_failed"),
        ("eclipse_logged", "logged"), ("rehearsal", "rehearsal"), ("last_occluder_fit", "last_occluder_fit"), ("trace_dir", "trace_dir")]),
    "plan": ("PlanUnit", "plan", [
        ("paused", "paused"), ("paused_start", "paused_start"), ("plan", "current"), ("plan_saved", "saved"), ("plan_checked", "checked"),
        ("seq_pending", "seq_pending"), ("resume_start", "resume_start"), ("drop_resume_failed", "drop_resume_failed"),
        ("last_resume", "last_resume"), ("seq_on", "seq_on"), ("seq_window_min", "seq_window_min"), ("seq_delay", "seq_delay"),
        ("last_capture", "last_capture"), ("resume_at", "resume_at"), ("resume_after_drop", "resume_after_drop"),
        ("last_resume_save", "last_resume_save")]),
    "cal": ("CalLibrary", "cal", [
        ("keep_cal_frames", "keep_frames"), ("flat", "flat"), ("master_keys", "master_keys"), ("pending_cal", "pending"),
        ("pending_cal_at", "pending_at"), ("cal_camera", "camera"), ("uncalibrated_warned", "uncalibrated_warned"),
        ("no_library_noted", "no_library_noted")]),
    "camera": ("CameraUnit", "cam", [
        ("drivers", "drivers"), ("camera", "camera"), ("sky", "sky"), ("camera_controls", "controls"), ("controls_dirty", "controls_dirty"),
        ("auto_until", "auto_until"), ("last_auto_try", "last_auto_try"), ("camera_pixel_um", "pixel_um"), ("optics", "optics"),
        ("setups", "setups"), ("startup", "startup"), ("last_analysis", "last_analysis"), ("last_mean", "last_mean"),
        ("last_frame", "last_frame"), ("frame_wait", "frame_wait"), ("manual_exposure", "manual_exposure"),
        ("expose_pending", "expose_pending"), ("last_frame_saved", "last_frame_saved"), ("analysis_n", "analysis_n"),
        ("last_frame_work", "last_frame_work"), ("last_gap_event", "last_gap_event"), ("frame_since_open", "frame_since_open"),
        ("empty_opens", "empty_opens"), ("camera_gave_up", "camera_gave_up"), ("sim_silent", "sim_silent"),
        ("last_frame_at", "last_frame_at"), ("last_temp", "last_temp"), ("fps_ema", "fps_ema"), ("rate_meter", "rate_meter"),
        ("last_preview", "last_preview")]),
    "capture": ("CaptureUnit", "capture", [
        ("job", "job"), ("draining", "draining"), ("draining_no", "draining_no"), ("close_when_stacked", "close_when_stacked"),
        ("bridge", "bridge"), ("direct_io", "direct_io"), ("stopping_since", "stopping_since"), ("job_no", "job_no"),
        ("sink_counter", "sink_counter"), ("ring_sent", "ring_sent"), ("buffer_mb", "buffer_mb"), ("buffer_cap", "buffer_cap"),
        ("last_disk_mb_s", "last_disk_mb_s"), ("state_file", "state_file")]),
    "after": ("AfterBurstUnit", "after", [
        ("after", "state"), ("stack_jobs", "jobs"), ("stack_s_per_frame", "s_per_frame"), ("stacked_count", "stacked"),
        ("last_stack_note", "last_note")]),
    "hk": ("Housekeeping", "hk", [
        ("alog", "alog"), ("slog", "slog"), ("journal", "journal"), ("heartbeat", "heartbeat"), ("last_prune", "last_prune"),
        ("notice_id", "notice_id"), ("mem_at", "mem_at"), ("low_mem_noticed", "low_mem_noticed"), ("mem_event_at", "mem_event_at"),
        ("catalog_written", "catalog_written"), ("catalog_pending", "catalog_pending"), ("drive_link", "drive_link"),
        ("usb_events", "usb_events"), ("last_publish", "last_publish")]),
    "out": ("StatusOut", "out", [
        ("status", "status"), ("status_tx", "status_tx"), ("preview_tx", "preview_tx"), ("corona", "corona"),
        ("peak_stretch", "peak_stretch"), ("colour", "colour"), ("demand", "demand")]),
    "guide": ("GuideUnit", "guide", [
        ("guide_params", "params"), ("pause_guide_while_recording", "pause_while_recording"), ("guide_held_since", "held_since"),
        ("guide_forced", "forced"), ("guide_centring", "centring"), ("cal_generation", "cal_generation"),
        ("cal_restore_tried", "cal_restore_tried"), ("cal_restore_since", "cal_restore_since"), ("cal_restored_from", "cal_restored_from"),
        ("cal_refused_from", "cal_refused_from"), ("cal_side", "cal_side"), ("gdiag", "gdiag"), ("guide", "state"),
        ("calibration", "calibration"), ("guide_hold", "hold"), ("pulsing", "pulsing"), ("pulse_settle_until", "pulse_settle_until"),
        ("last_good", "last_good"), ("dead", "dead"), ("drift_model", "drift_model"), ("lane_prev", "lane_prev"), ("cal_fed", "cal_fed")]),
    "sun": ("SunUnit", "sun", [
        ("sun_model", "model"), ("sun_held", "held"), ("good_level", "good_level"), ("fail_since", "fail_since"),
        ("fail_saved", "fail_saved"), ("last_sun_event", "last_event"), ("bright_ref", "bright_ref"), ("held_since", "held_since"),
        ("dark_now", "dark_now"), ("dark_sens", "dark_sens"), ("tracker", "tracker"), ("lost", "lost"), ("save_lost", "save_lost"),
        ("lost_saved", "lost_saved"), ("last_lost_saved", "last_lost_saved"), ("was_analysing", "was_analysing"),
        ("expected_radius", "expected_radius"), ("radius_samples", "radius_samples"), ("measured_radius", "measured_radius"),
        ("radius_agree", "radius_agree"), ("last_exposure_change", "last_exposure_change")]),
}


def main():
    if len(sys.argv) != 2 or sys.argv[1] not in GROUPS:
        print(__doc__); return 2
    sname, fname, pairs = GROUPS[sys.argv[1]]
    olds = {o: n for o, n in pairs}
    eng = SRC / "engine.rs"
    lines = eng.read_text().split("\n")
    start = next(i for i, l in enumerate(lines) if l.startswith("pub struct Engine {"))
    end = next(i for i in range(start, len(lines)) if lines[i] == "}")
    out, block, grp = [], [], {}
    first_at = None
    for i in range(start + 1, end):
        l = lines[i]
        if l.strip().startswith("///"):
            block.append(l); continue
        m = re.match(r"    ([a-z_0-9]+): (.*),$", l)
        if m and m.group(1) in olds:
            grp[m.group(1)] = (block + [l])
            if first_at is None: first_at = len(out)
            block = []
        else:
            out.extend(block); out.append(l); block = []
    assert len(grp) == len(olds), set(olds) - set(grp)
    out.insert(first_at, f"    {fname}: {sname},")
    lines[start + 1:end] = out
    eng.write_text("\n".join(lines))
    # the group struct
    st = SRC / "engine/state.rs"
    body = st.read_text() if st.exists() else "use super::*;\n"
    body += f"\npub(super) struct {sname} {{\n"
    for o, n in pairs:
        for l in grp[o]:
            m = re.match(r"    ([a-z_0-9]+): (.*),$", l)
            body += (f"    pub(super) {n}: {m.group(2)},\n" if m else l + "\n")
    body += "}\n"
    st.write_text(body)
    # the initial values in boot.rs
    boot = SRC / "engine/boot.rs"
    bl = boot.read_text().split("\n")
    s0 = next(i for i, l in enumerate(bl) if l.strip().startswith("let engine = Engine {"))
    e0 = next(i for i in range(s0, len(bl)) if bl[i] == "    };")
    keep, vals, at = [], {}, None
    for i in range(s0 + 1, e0):
        m = re.match(r"        ([a-z_0-9]+)(?:: (.*?))?,(\s*//.*)?$", bl[i])
        if m and m.group(1) in olds:
            vals[m.group(1)] = (m.group(2) if m.group(2) is not None else m.group(1)) + "," + (m.group(3) or "")
            if at is None: at = len(keep)
        else:
            keep.append(bl[i])
    assert len(vals) == len(olds), set(olds) - set(vals)
    lit = [f"        {fname}: {sname} {{"] + [(f"            {vals[o]}" if vals[o].rstrip(",").split("//")[0].strip().rstrip(",") == n else f"            {n}: {vals[o]}") for o, n in pairs] + ["        },"]
    keep[at:at] = lit
    bl[s0 + 1:e0] = keep
    boot.write_text("\n".join(bl))
    # the uses
    pat = re.compile(r"(?<![\w.])self\.(" + "|".join(sorted(olds, key=len, reverse=True)) + r")\b")
    for f in SRC.rglob("*.rs"):
        if f.name == "state.rs": continue
        t = f.read_text()
        n = pat.sub(lambda m: f"self.{fname}.{olds[m.group(1)]}", t)
        if n != t: f.write_text(n)


sys.exit(main())
