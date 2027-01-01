use super::*;

pub(super) fn load_power_settings(storage: &Storage) -> crate::power::PowerSettings {
    crate::config::read(storage.config_file()).get("power").and_then(|v| serde_json::from_value::<crate::power::PowerSettings>(v.clone()).ok()).filter(|s| s.validate().is_ok()).unwrap_or_default()
}

/// The setting of the sequence resume: on or off, the window in minutes, and the wait in seconds before a resume starts (not in the screen: a test sets it).
pub(super) fn load_seq_setting(storage: &Storage) -> (bool, u32, f64) {
    let c = crate::config::read(storage.config_file());
    let v = c.get("sequence_resume");
    let on = v.and_then(|v| v.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(true);
    let win = v.and_then(|v| v.get("window_min")).and_then(|v| v.as_u64()).map(|w| w as u32).filter(|w| crate::seqplan::WINDOW_RANGE_MIN.contains(w)).unwrap_or(crate::seqplan::DEFAULT_WINDOW_MIN);
    let delay = v.and_then(|v| v.get("delay_s")).and_then(|v| v.as_f64()).filter(|d| (0.0..=300.0).contains(d)).unwrap_or(10.0);
    (on, win, delay)
}

pub(super) fn load_resume(storage: &Storage) -> Option<ResumeAfterDrop> {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    let r = resume_from_json(crate::config::read(storage.config_file()).get("resume")?, now, Instant::now());
    if r.is_some() { log::info!("a restart: tracking and guiding are put back once the camera and the target are found"); }
    r
}

/// Starts the engine thread.
pub fn spawn(storage: Arc<Storage>, stretch: Arc<std::sync::atomic::AtomicBool>, demand: Arc<preview::Demand>) -> (Handle, std::thread::JoinHandle<()>) {
    spawn_with_sky(storage, stretch, demand, SimSky::new())
}

/// As `spawn`, with the simulated sky given: a test that holds a clone of it can read where the simulated Sun really is.
pub fn spawn_with_sky(storage: Arc<Storage>, stretch: Arc<std::sync::atomic::AtomicBool>, demand: Arc<preview::Demand>, sky: SimSky) -> (Handle, std::thread::JoinHandle<()>) {
    spawn_with_camera_thread(storage, stretch, demand, sky, camera_thread_from_env())
}

/// The camera runs on a thread of its own (PR 27a, `camera_thread.rs`) unless `SKYCTL_CAMERA_THREAD` is `0` (or `false`, `off`, `no`), which
/// reads it on the engine thread, as before. Read once at start.
pub fn camera_thread_from_env() -> bool {
    camera_thread_setting(std::env::var("SKYCTL_CAMERA_THREAD").ok().as_deref())
}

pub(super) fn camera_thread_setting(value: Option<&str>) -> bool {
    !value.is_some_and(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "0" | "false" | "off" | "no"))
}

/// Which path the camera runs on, as the log says it (`skyctl-diag` reads these words for its summary).
pub(super) fn camera_path(threaded: bool) -> &'static str {
    if threaded { "camera path: a thread of its own" } else { "camera path: the engine thread (SKYCTL_CAMERA_THREAD switches the camera thread off)" }
}

/// As `spawn_with_sky`, with the camera thread chosen by the caller instead of by the environment (the tests that run both ways).
pub fn spawn_with_camera_thread(storage: Arc<Storage>, stretch: Arc<std::sync::atomic::AtomicBool>, demand: Arc<preview::Demand>, sky: SimSky, camera_thread: bool) -> (Handle, std::thread::JoinHandle<()>) {
    let clock_offset_s = sky.clock_offset_s(); // 0 outside the tests that fix their sky's clock
    let heartbeat = Arc::new(crate::heartbeat::Heartbeat::default());
    // the box's id is made once and kept in the settings file (ADR 0054); it is random, never a serial number or the host name
    let box_id = match crate::config::read(storage.config_file()).get("box_id").and_then(|v| v.as_str()) {
        Some(id) if !id.is_empty() => id.to_string(),
        _ => { let id = crate::journal::new_id("b_"); let _ = crate::config::set(storage.config_file(), "box_id", json!(id)); id }
    };
    let journal = Arc::new(crate::journal::Journal::new(box_id, crate::journal::new_id("e_")));
    let guide_samples = Arc::new(crate::guidesamples::GuideSamples::default());
    let frame_tags = Arc::new(skyctl_capture::FrameTags::default());
    let (tx, rx) = mpsc::channel::<Input>();
    log::info!("{}", camera_path(camera_thread));
    let alive = Arc::new(());
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let guide_params = load_guide_params(&storage);
    let sampler = if cfg!(test) { (Arc::new(Mutex::new(crate::power::Snapshot::default())), Arc::new(Mutex::new(None))) } else { crate::power::spawn() };
    let mut first_status = Status::default();
    first_status.guide_params = GuideParamsStatus { window_s: guide_params.window.as_secs_f64(), deadband_px: guide_params.deadband_px, gain: guide_params.gain, speed: guide_params.speed, fast_speed: guide_params.fast_speed, fast_above_px: guide_params.fast_above_px, pause_while_recording: load_pause_guide(&storage), real_pulses: guide_params.real_pulses };
    let profile = crate::config::read(storage.config_file()).get("profile").and_then(|v| v.as_str()).and_then(Profile::from_id).unwrap_or(Profile::SunHa);
    first_status.profile = profile.as_str();
    let peak_stretch = Arc::new(std::sync::atomic::AtomicBool::new(profile == Profile::Planet));
    let (status_tx, status_rx) = watch::channel(first_status.clone());
    let (jpeg_tx, jpeg_rx) = watch::channel(None);
    let (guide_jpeg_tx, guide_jpeg_rx) = watch::channel(None);
    let corona: preview::SharedCorona = Default::default();
    let colour: preview::SharedColour = Default::default();
    {
        let c = crate::config::read(storage.config_file());
        if let Some(v) = c.get("colour") {
            let mut g = colour.lock().unwrap();
            g.mode = match v.get("mode").and_then(|m| m.as_str()) { Some("off") => "off", Some("manual") => "manual", _ => "auto" };
            g.r = v.get("r").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.25, 4.0);
            g.b = v.get("b").and_then(|x| x.as_f64()).unwrap_or(1.0).clamp(0.25, 4.0);
            // the last automatic gains, for the camera they were measured with (the picture is not grey until a target is seen)
            let ap = v.get("applied").and_then(|a| a.as_array()).map(|a| a.iter().filter_map(|x| x.as_f64()).collect::<Vec<_>>());
            if let (Some(ap), Some(cam)) = (ap, v.get("camera").and_then(|c| c.as_str())) {
                if ap.len() == 3 && ap.iter().all(|x| (0.25..=4.0).contains(x)) { g.pending = Some((cam.to_string(), [ap[0], ap[1], ap[2]])); g.saved = [ap[0], ap[1], ap[2]]; }
            }
        }
    }
    {
        let c = crate::config::read(storage.config_file());
        let mut g = corona.lock().unwrap();
        g.enabled = c.get("coronagraph").and_then(|v| v.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(false);
        g.scale = c.get("coronagraph").and_then(|v| v.get("scale")).and_then(|v| v.as_f64()).filter(|s| (0.8..=1.2).contains(s)).unwrap_or(1.03);
    }
    let flat: skyctl_capture::SharedFlat = Default::default();
    // masters are loaded when a camera opens: each camera has its own (see `load_calibration_for_camera`)
    // read before `storage` is moved into the engine (the group's literal comes after it)
    let after_restart = after_restart::load(storage.config_file(), &cooler_restore::boot_id(), Instant::now());
    let intent = intent::Intent::new(storage.config_file().parent().unwrap_or_else(|| std::path::Path::new("."))); // a record a previous process left is found here (intent.rs)
    let keep_cal_frames = crate::config::read(storage.config_file()).get("calibration_frames").and_then(|d| d.get("keep")).and_then(|v| v.as_bool()).unwrap_or(false);
    let guide_cam = guide_camera::GuideCamUnit::new(&storage, sky.clone(), tx.clone(), Arc::downgrade(&alive), camera_thread, guide_jpeg_tx);
    let engine = Engine {
        cam: CameraUnit {
            drivers: cams::drivers(sky.clone()).into_iter().map(Arc::from).collect(),
            camera: if camera_thread { CameraPort::closed_threaded(tx.clone(), Arc::downgrade(&alive)) } else { CameraPort::closed() },
            sky,
            controls: crate::config::read(storage.config_file()).get("camera_controls").and_then(|v| v.as_object().cloned()).unwrap_or_default(),
            controls_dirty: None,
            auto_until: Some(Instant::now() + Duration::from_secs(120)),
            last_auto_try: Instant::now() - Duration::from_secs(10),
            pixel_um: None,
            optics: skyctl_config_optics(&storage),
            setups: crate::setups::Setups::load(storage.config_file()),
            startup: crate::config::read(storage.config_file()).get("startup").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
            last_analysis: Instant::now() - Duration::from_secs(1),
            last_mean: 0.0,
            last_frame: None,
            frame_wait: Instant::now(),
            manual_exposure: false,
            expose_pending: false,
            saved_exposure: None,
            last_frame_saved: Instant::now(),
            analysis_n: 0,
            last_frame_work: Duration::ZERO,
            last_gap_event: None,
            frame_since_open: false,
            empty_opens: 0,
            camera_gave_up: false,
            sim_silent: false,
            last_frame_at: None,
            last_temp: Instant::now(),
            warmup: None,
            warmup_last: None,
            warm_minutes: crate::config::read(storage.config_file()).get("warmup_minutes").and_then(|v| v.as_object().cloned()).unwrap_or_default(),
            fps_ema: 0.0,
            rate_meter: Default::default(),
            last_preview: Instant::now(),
        },
        guide_cam,
        star: star_guide::StarGuideUnit::new(),
        assist: Default::default(),
        star_log: None,
        collim: None,
        collim_saved_cache: None,
        focus: FocusUnit {
            drivers: skyctl_focuser::drivers(),
            focuser: None,
            last_poll: Instant::now(),
            last_try: Instant::now(),
            autofocus: None,
            autofocus_result: None,
            last_back: None,
            state: None,
            found: None,
            star_span: None,
            undo: None,
            range_find: crate::config::read(storage.config_file()).get("focus_ranges").and_then(|v| v.get("find")).and_then(|v| v.as_u64()).map(|v| v as u32),
            range_refocus: crate::config::read(storage.config_file()).get("focus_ranges").and_then(|v| v.get("refocus")).and_then(|v| v.as_u64()).map(|v| v as u32),
            periodic: refocus::Periodic::load(storage.config_file()),
        },
        wheel: WheelUnit {
            drivers: skyctl_filterwheel::drivers(),
            wheel: None,
            settings: wheel::WheelSettings::default(), // loaded per wheel when it opens
            was_turning: false,
            settled_at: None,
            settle_frames: 0,
            spoiled: false,
            last_poll: Instant::now(),
            last_try: Instant::now(),
        },
        rotator: RotatorUnit {
            drivers: skyctl_rotator::drivers(),
            rotator: None,
            settings: rotator::RotatorSettings::default(), // loaded per rotator when it opens
            last_poll: Instant::now(),
            retry: rotator::Retry::default(),
            last_notice: None,
        },
        cover: CoverUnit {
            drivers: skyctl_cover::drivers(),
            cover: None,
            last_poll: Instant::now(),
            last_try: Instant::now(),
        },
        eclipse: EclipseUnit {
            occluder: Default::default(),
            last_detect: None,
            mode: match crate::config::read(storage.config_file()).get("eclipse").and_then(|v| v.get("mode")).and_then(|v| v.as_str()) { Some("off") => "off", Some("force") => "force", _ => "auto" },
            trace: crate::config::read(storage.config_file()).get("eclipse").and_then(|v| v.get("trace")).and_then(|v| v.as_bool()).unwrap_or(true),
            trace_by_us: false,
            trace_idle_since: None,
            keyframes: 0,
            last_keyframe: None,
            keyframe_due: None,
            trace_failed: false,
            logged: ("none", false),
            rehearsal: None,
            last_occluder_fit: Instant::now(),
            trace_dir: None,
        },
        mnt: MountUnit {
            mount: Mounted::default(),
            sync_readback: None,
            dispatching: None,
            request_count: 0,
            intent,
            tracking: false,
            rate: TrackingRate::Solar,
            power_on_doubt: PowerOnDoubt::None,
            rate_source: RateSource::Set,
            rate_persisted: None,
            rate_record: None,
            rate_chosen: false,
            state: MountState::default(),
            last_poll: Instant::now(),
            pointing: None,
            pointing_read_moving: false,
            own_stop_until: None,
            last_pointing_read: None,
            pointing_read_ms: None,
            poll_failures: 0,
            pending: None,
            connecting: None,
            reconnect_log: Default::default(),
            link_was_lost: false,
            sync_ha_ref: None,
            position_synced_at: None,
            tracking_off_since: None,
            tracking_off_noticed: false,
        },
        pointing: PointingState {
            store: crate::pointing::Store::default(),
            centred_since: None,
            last_learn: None,
            used: None,
            prompt_after: None,
            settled: None,
        },
        power: PowerUnit {
            off: None,
            cooler_off_armed: None,
            waiting_drop_resume: false,
            src: sampler.0,
            ntp: sampler.1,
            sdk_src: if cfg!(test) { Arc::new(Mutex::new(vec![])) } else { crate::sdkcheck::spawn() },
            override_: None,
            settings: load_power_settings(&storage),
            awake: None,
            awake_retry: Instant::now(),
            low_batt: Default::default(),
            batt_warn: Default::default(),
            uv_prev: false,
            uv_since: None,
            uv_stopped: false,
            uv_events: 0,
            lowest_v: None,
            low_stop: None,
            last_step: Instant::now() - Duration::from_secs(10),
            awake_error: None,
            sig: String::new(),
        },
        site_time: SiteTimeState {
            mount: None,
            mount_reports: None,
            sent: None,
            last_read: None,
            auto_sync_done: false,
            auto_sync_pref: crate::config::read(storage.config_file()).get("auto_sync_site_time").and_then(|v| v.as_bool()).unwrap_or(true),
            site: crate::config::read(storage.config_file()).get("site").and_then(|v| serde_json::from_value(v.clone()).ok()),
            ntp_sync: None,
            ntp_seen: None,
        },
        solve: SolveUnit {
            settings: Default::default(),
            dl: crate::solverdata::Downloader::new(),
            program: None,
            refresh: None,
            installed: Vec::new(),
            job: None,
            last: None,
            exposure_astrometry: None,
            measured_scale: None,
        },
        park: Default::default(),
        polar: Default::default(),
        hand_search: None,
        goto: GotoUnit {
            state: None,
            last_point: None,
            last_cards: vec![],
            planet_target: crate::config::read(storage.config_file()).get("planet_target").and_then(|v| v.as_str()).and_then(skyctl_tracking::bodies::Body::from_id),
            guard_deg: goto_point::default_guard(),
            tickets: Vec::new(),
            ticket_life: goto_point::default_ticket_life(),
        },
        flip: FlipUnit {
            state: None,
            last_flip: crate::config::read(storage.config_file()).get("last_flip").cloned(),
            search_limits: (Duration::from_secs(FLIP_SEARCH_TOTAL_S), Duration::from_secs(FLIP_SEARCH_DARK_S)),
            learn: None,
            learn_since: None,
            sight_event: None,
            radius_before_search: None,
            test_level: None,
            test_hold_until_sighted: false,
            auto: crate::config::read(storage.config_file()).get("auto_flip").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default(),
            rotate_recordings: crate::config::read(storage.config_file()).get("flip_rotation").and_then(|v| v.get("rotate_recordings")).and_then(|v| v.as_bool()).unwrap_or(false),
            rotate_live: crate::config::read(storage.config_file()).get("flip_rotation").and_then(|v| v.get("rotate_live")).and_then(|v| v.as_bool()).unwrap_or(false),
            rotation: None,
            auto_pre: None,
            auto_done: false,
            auto_late: false,
            started_at: None,
            auto_attempts: 0,
            auto_not_before: None,
            is_auto: false,
            summary: None,
            last_auto_check: Instant::now(),
            last_auto_warn: None,
            resume_after_flip: None,
            jump: None,
            jump_learn: None,
            afterwards: None,
            paused_for_flip: false,
            ask: None,
            answer: None,
            framing_off_px: None,
            jump_key: None,
            cloud_patience: Duration::from_secs(FLIP_CLOUD_PATIENCE_S),
            help: None,
            search_total_override: None,
            stop_kind: None,
            aborted: false,
            af_enabled: crate::config::read(storage.config_file()).get("flip_autofocus").and_then(|v| v.get("enabled")).and_then(|v| v.as_bool()).unwrap_or(true),
            af_span: crate::config::read(storage.config_file()).get("flip_autofocus").and_then(|v| v.get("span")).and_then(|v| v.as_u64()).map(|v| (v as u32).clamp(20, 5000)),
            af_after: None,
            framing_limits: (Duration::from_secs(FLIP_CENTRING_LIMIT_S), Duration::from_secs(FLIP_ASK_TIMEOUT_S), FLIP_FRAMING_TOLERANCE_PX),
        },
        guide: GuideUnit {
            params: guide_params,
            pause_while_recording: load_pause_guide(&storage),
            held_since: None,
            forced: false,
            centring: false,
            zenith_held: false,
            centring_wrong_way: None,
            cal_generation: 0,
            cal_restore_tried: None,
            cal_restore_since: None,
            cal_restored_from: None,
            cal_refused_from: None,
            cal_check: None,
            camera_gone_since: None,
            cal_side: None,
            gdiag: Default::default(),
            state: GuideState::Off,
            calibration: None,
            hold: None,
            pulse: guide::Pulse::new(),
            last_good: None,
            dead: None,
            drift_model: DriftModel::default(),
            polar: Default::default(),
            lane_prev: None,
            cal_fed: Instant::now(),
        },
        sun: SunUnit {
            model: { let mut m = crate::sunmodel::SunModel::default(); m.set_gate_floor(profile.gate_floor()); m },
            held: false,
            good_level: None,
            fail_since: None,
            fail_saved: false,
            last_event: Instant::now() - Duration::from_secs(60),
            bright_ref: 0.0,
            bright_cov: 0.0,
            held_since: None,
            dark_now: false,
            dark_sens: 0.0,
            tracker: None,
            lost: false,
            save_lost: crate::config::read(storage.config_file()).get("debug").and_then(|d| d.get("lost_frames")).and_then(|v| v.as_bool()).unwrap_or(true),
            lost_saved: 0,
            last_lost_saved: None,
            was_analysing: false,
            expected_radius: None,
            radius_samples: Default::default(),
            measured_radius: None,
            disc_radius: None,
            radius_agree: 0,
            last_exposure_change: Instant::now(),
        },
        pad: PadState {
            manual_slew_until: Instant::now(),
            stop_watch: Default::default(),
            axes: [false; 2],
            speed: [0.0; 2],
            lease: [None; 2],
        },
        plan: PlanUnit {
            paused: None,
            paused_start: None,
            current: None,
            saved: Instant::now(),
            checked: false,
            seq_pending: None,
            resume_start: None,
            drop_resume_failed: false,
            last_resume: None,
            seq_on: load_seq_setting(&storage).0,
            seq_window_min: load_seq_setting(&storage).1,
            seq_delay: Duration::from_secs_f64(load_seq_setting(&storage).2),
            last_capture: None,
            resume_at: None,
            resume_after_drop: load_resume(&storage),
            last_resume_save: Instant::now(),
        },
        hk: Housekeeping {
            alog: crate::asynclog::AsyncLog::new(),
            slog: Default::default(),
            journal: journal.clone(),
            guide_samples: guide_samples.clone(),
            frame_tags: frame_tags.clone(),
            heartbeat: heartbeat.clone(),
            last_prune: None,
            notice_id: 0,
            after_restart,
            mem_at: None,
            low_mem_noticed: None,
            mem_event_at: None,
            catalog_written: Default::default(),
            catalog_pending: Default::default(),
            usb_fw_checked: None,
            port_searches: Default::default(),
            lost_devices: Vec::new(),
            drive_link: None,
            usb_events: Vec::new(),
            last_publish: Instant::now(),
            stop: stop.clone(),
        },
        capture: CaptureUnit {
            job: Job::Idle,
            series_done: None,
            draining: None,
            draining_no: 0,
            #[cfg(test)]
            test_hold_drain: false,
            close_when_stacked: false,
            bridge: Bridge::start(&storage.config_file().with_file_name("stack.sock")),
            direct_io: crate::config::read(storage.config_file()).get("direct_io").and_then(|v| v.as_bool()).unwrap_or(false),
            stopping_since: None,
            job_no: 0,
            sink_counter: 0,
            ring_sent: None,
            buffer_mb: crate::config::read(storage.config_file()).get("capture").and_then(|c| c["buffer_mb"].as_u64()).unwrap_or(1024).clamp(64, 8192),
            buffer_cap: 0,
            last_disk_mb_s: 0.0,
            state_file: None,
        },
        after: AfterBurstUnit {
            state: AfterBurst::load(&crate::config::read(storage.config_file()).get("after_burst").cloned().unwrap_or(Value::Null)),
            jobs: Default::default(),
            behind: Default::default(),
            s_per_frame: 0.06,
            stacked: 0,
            last_note: None,
            cadence: Default::default(),
        },
        storage,
        profile,
        out: StatusOut {
            status: first_status,
            status_tx,
            preview_tx: preview::spawn(jpeg_tx, stretch, peak_stretch.clone(), flat.clone(), corona.clone(), colour.clone()),
            corona,
            peak_stretch,
            colour,
            demand,
        },
        cal: CalLibrary {
            keep_frames: keep_cal_frames,
            flat,
            master_keys: Default::default(),
            pending: Vec::new(),
            pending_at: Instant::now(),
            camera: None,
            no_library_noted: false,
            flat_filter: None,
            flat_auto_off: false,
            lane_darks: Default::default(),
        },
    };
    let jh = std::thread::Builder::new().name("engine".into()).spawn(move || { skyctl_core::clock::set_thread_offset_s(clock_offset_s); crate::threadprio::raise_guiding_thread(crate::threadprio::Which::Engine); let mut engine = engine; engine.run_guarded(rx); log::info!("shutdown: the engine thread ended") }).expect("spawn engine");
    (Handle { tx, _alive: alive, stop, status: status_rx, preview: jpeg_rx, guide_preview: guide_jpeg_rx, heartbeat, journal, guide_samples, frame_tags }, jh)
}

pub(super) fn skyctl_config_optics(storage: &Storage) -> OpticsSettings {
    crate::config::read(storage.config_file()).get("optics").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

/// Guiding tuning saved in the settings file (key `guide`); anything missing or out of range keeps the default.
pub(super) fn load_guide_params(storage: &Storage) -> GuideParams {
    let mut p = GuideParams::default();
    if let Some(g) = crate::config::read(storage.config_file()).get("guide") {
        let f = |k: &str| g.get(k).and_then(|v| v.as_f64());
        if let Some(v) = f("window_s").filter(|v| (2.0..=60.0).contains(v)) { p.window = Duration::from_secs_f64(v); }
        if let Some(v) = f("deadband_px").filter(|v| (0.0..=30.0).contains(v)) { p.deadband_px = v; }
        if let Some(v) = f("gain").filter(|v| (0.05..=1.0).contains(v)) { p.gain = v; }
        if let Some(v) = f("speed").filter(|v| (0.1..=0.9).contains(v)) { p.speed = v; }
        if let Some(v) = f("fast_speed").filter(|v| (0.1..=0.9).contains(v)) { p.fast_speed = v; }
        if let Some(v) = f("fast_above_px").filter(|v| (2.0..=200.0).contains(v)) { p.fast_above_px = v; }
        p.real_pulses = g.get("real_pulses").and_then(|v| v.as_bool()).unwrap_or(false);
    }
    p
}

pub(super) fn load_pause_guide(storage: &Storage) -> bool {
    crate::config::read(storage.config_file()).get("guide").and_then(|g| g.get("pause_while_recording")).and_then(|v| v.as_bool()).unwrap_or(false)
}

/// The master of a library entry as the 16-bit frame the live view works with. `p` is the master's picture (`..._master.png`, the name the
/// settings remember) or its FITS: when the float master (ADR 0033) is there it is read, rounded to 16 bits, and the picture is the
/// fallback for a library that has only pictures.
pub(super) fn read_master_frame(p: &std::path::Path) -> Result<Frame, String> {
    let fits = skyctl_stack::master::master_path(&skyctl_stack::master::stem_of(p));
    if fits.exists() {
        match skyctl_stack::master::read(&fits) {
            Ok(m) => {
                let data: Vec<u8> = m.data.iter().flat_map(|v| (v.round().clamp(0.0, 65535.0) as u16).to_le_bytes()).collect();
                return Ok(Frame::new(m.width as u32, m.height as u32, skyctl_core::PixelFormat::Mono16, data));
            }
            Err(e) => log::warn!("{}: {e}: the picture is used instead", fits.display()),
        }
    }
    read_png(p).map_err(|e| e.to_string())
}

/// Loads a master flat from the storage folder (`rel` relative to it) and installs it.
/// `flat_dark` is the master picture of the dark taken at the flat's own exposure (see `Engine::flat_dark_png_for`); it is taken off the flat
/// first, and a flat dark that cannot be read is left out (the flat still loads, without it).
pub(super) fn load_flat(storage: &Storage, flat: &skyctl_capture::SharedFlat, rel: &str, enabled: bool, flat_dark: Option<&str>) -> Result<(), String> {
    let m = crate::files::resolve(&storage.dir(), rel).and_then(|p| read_master_frame(&p))?;
    let fd = flat_dark.and_then(|n| {
        let r = crate::files::resolve(&storage.dir(), n).and_then(|p| read_master_frame(&p)).and_then(|f| skyctl_capture::DarkFrame::from_master(&f).map_err(|e| e.to_string()));
        r.map_err(|e| log::warn!("flat dark {n} not used: {e}")).ok().map(|d| (n.to_string(), d))
    });
    let (ff, used) = match skyctl_capture::FlatField::from_master_with_dark(&m, fd.as_ref().map(|(_, d)| d)) {
        Ok(ff) => (ff, fd.map(|(n, _)| n)),
        Err(e) if fd.is_some() => {
            log::warn!("flat dark not used for {rel}: {e}");
            (skyctl_capture::FlatField::from_master(&m).map_err(|e| e.to_string())?, None)
        }
        Err(e) => return Err(e.to_string()),
    };
    let mut s = flat.lock().unwrap();
    s.field = Some(std::sync::Arc::new(ff));
    s.enabled = enabled;
    s.name = Some(rel.to_string());
    s.flat_dark_name = used;
    Ok(())
}

/// Loads a master dark the same way; its exposure and gain are given when known.
pub(super) fn load_dark(storage: &Storage, flat: &skyctl_capture::SharedFlat, rel: &str, enabled: bool, exposure_us: Option<f64>, gain: Option<f64>) -> Result<(), String> {
    let m = crate::files::resolve(&storage.dir(), rel).and_then(|p| read_master_frame(&p))?;
    let df = skyctl_capture::DarkFrame::from_master(&m).map_err(|e| e.to_string())?;
    let mut s = flat.lock().unwrap();
    s.dark = Some(std::sync::Arc::new(df));
    s.dark_enabled = enabled;
    s.dark_name = Some(rel.to_string());
    s.dark_exposure_us = exposure_us;
    s.dark_gain = gain;
    Ok(())
}
