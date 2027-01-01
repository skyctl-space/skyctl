use super::*;

/// A burst handed to the stacker that has not been answered yet.
#[derive(Default)]
pub(super) struct PendingCal {
    pub(super) kind: &'static str,
    pub(super) rel: String,
    pub(super) enabled: bool,
    pub(super) exposure_us: Option<f64>,
    pub(super) gain: Option<f64>,
    pub(super) why: String,
    /// The file is not there (another drive, or the folder is gone): normal at a new session, shown on the line, not as a warning.
    pub(super) absent: bool,
}

impl Engine {
    /// The calibration library of the open camera for the Camera tab's Flats and darks sheet: its masters with what differs from the camera
    /// now, and the dark and flat the recorder would choose (the same `catalog::choose` it uses for every burst).
    pub(super) fn calibration_library(&self) -> Value {
        let root = self.data_dir();
        let Some(now) = self.cal_key() else { return json!({ "camera": null, "files": [], "dark": null, "flat": null, "keep_frames": self.cal.keep_frames }) };
        let lib: Vec<_> = self.scan_library().into_iter().filter(|f| f.key.camera == now.camera).collect();
        // the dark and flat the recorder applies, under the plan of this camera and profile (`catalog::choose_all`); `auto` is the plain best fit
        let plans = self.calibration_plans();
        let (d, f, fd) = crate::catalog::choose_all(&lib, &now, &plans, self.profile.as_str());
        let pick = |c: crate::catalog::Choice| json!({ "file": c.file, "match": c.quality, "differs": c.differs, "chosen": c.chosen, "exposure_us": c.taken_exposure_us });
        let (dark, flat, flat_dark) = (pick(d), pick(f), pick(fd));
        let live = { let s = self.cal.flat.lock().unwrap(); (s.dark_name.clone(), s.name.clone()) };
        let mut files: Vec<Value> = lib
            .iter()
            .map(|f| {
                let differs = crate::calkey::differences(&f.key, &now, f.kind);
                // a dark that differs in exposure only, both under 2 ms, is applied (ADR 0033, addendum)
                let short = f.kind == crate::calkey::Kind::Dark && crate::calkey::short_dark(&differs, f.key.exposure_us, now.exposure_us);
                // the entry is its saved master (ADR 0033) and, when they were kept or the library is older, its raw frames
                let stem = crate::calmaster::lib_stem(&f.rel);
                let picture = format!("{stem}_master.png");
                let in_live_view = live.0.as_ref() == Some(&picture) || live.1.as_ref() == Some(&picture);
                let master_file = root.join(format!("{stem}{}", skyctl_stack::master::SUFFIX));
                let ser_file = root.join(format!("{stem}.ser"));
                let has_master = master_file.exists();
                let frames = if has_master { skyctl_stack::master::frames_of(&master_file) } else { skyctl_stack::ser::Ser::open(&ser_file).map(|s| s.frames() as u32).ok() };
                let frames_kept = ser_file.exists();
                let frame_bytes = if frames_kept { crate::calmaster::frame_bytes(&ser_file) } else { 0 };
                // a flat: the dark that goes with it (taken at its own exposure); a dark: the flat it was taken for
                let flat_dark = (f.kind == crate::calkey::Kind::Flat).then(|| {
                    let c = crate::catalog::choose_flat_dark(&lib, f);
                    json!({ "file": c.file, "match": c.quality, "differs": c.differs })
                });
                json!({
                    "file": f.rel, "kind": if f.kind == crate::calkey::Kind::Dark { "dark" } else { "flat" }, "written_utc": f.written, "frames": frames,
                    "master": has_master.then(|| format!("{stem}{}", skyctl_stack::master::SUFFIX)), "master_bytes": has_master.then(|| master_file.metadata().map_or(0, |m| m.len())),
                    "frames_kept": frames_kept, "frame_bytes": frame_bytes,
                    "flat_exposure_us": f.flat_exposure_us, "flat_for": f.flat_for, "flat_dark": flat_dark,
                    "settings": f.key, "differs": differs, "matches": differs.is_empty() || short, "in_live_view": in_live_view, "short_exposure": short,
                    "chosen": dark["file"] == json!(f.rel) || flat["file"] == json!(f.rel),
                })
            })
            .collect();
        files.sort_by(|a, b| b["written_utc"].as_str().cmp(&a["written_utc"].as_str()));
        json!({ "camera": now.camera, "settings": now, "dark": dark, "flat": flat, "flat_dark": flat_dark, "plan": plans.to_json(&now.camera, self.profile.as_str()), "files": files, "keep_frames": self.cal.keep_frames })
    }

    /// What the recorder would apply to each lane (`POST /api/calibration/check`): the camera's settings now with the lane's exposure, gain
    /// and filter, judged by the same `catalog::choose_all` as a burst.
    pub(super) fn calibration_check(&self, lanes: Vec<CheckLane>) -> Reply {
        let Some(now) = self.cal_key() else { return Ok(json!({ "camera": null, "lanes": [] })) };
        let lib: Vec<_> = self.scan_library().into_iter().filter(|f| f.key.camera == now.camera).collect();
        let plans = self.calibration_plans();
        let out: Vec<Value> = lanes
            .into_iter()
            .map(|l| {
                let mut k = now.clone();
                k.exposure_us = Some(l.exposure_us);
                k.gain = l.gain.or(k.gain);
                k.filter = l.filter.clone().filter(|f| !f.is_empty()).or(k.filter);
                let (dark, flat, _) = crate::catalog::choose_all(&lib, &k, &plans, self.profile.as_str());
                let pick = |c: crate::catalog::Choice| {
                    let f = c.file.as_ref().and_then(|p| lib.iter().find(|f| &f.rel == p));
                    json!({ "file": c.file, "match": c.quality, "differs": c.differs, "exposure_us": c.taken_exposure_us, "gain": c.taken_gain,
                        "temp_c": f.and_then(|f| f.key.temp_c), "written_utc": f.map(|f| f.written.clone()) })
                };
                json!({ "name": l.name, "exposure_us": l.exposure_us, "gain": k.gain, "dark": pick(dark), "flat": pick(flat) })
            })
            .collect();
        Ok(json!({ "camera": now.camera, "temp_c": now.temp_c, "lanes": out }))
    }

    /// What the person decided the recorder applies (`PUT /api/calibration/plan`, kept in the settings file): read fresh, the file is small and a burst ends rarely.
    pub(super) fn calibration_plans(&self) -> crate::catalog::Plans {
        crate::catalog::Plans::from_config(&crate::config::read(self.storage.config_file()))
    }

    /// The settings the camera has now, as a calibration key; `None` without a camera.
    pub(super) fn cal_key(&self) -> Option<crate::calkey::CalKey> {
        let cam = self.out.status.camera.as_ref()?;
        let ctl = |id: &str| cam.controls.iter().find(|c| c.id == id).map(|c| c.value);
        Some(crate::calkey::CalKey {
            camera: cam.name.clone(),
            roi: self.out.status.roi.as_ref().map(|r| [r.x, r.y, r.width, r.height]),
            exposure_us: ctl(CTRL_EXPOSURE_US),
            gain: ctl("gain"),
            offset: ctl("offset"),
            bit16: ctl("high_bit_depth").map(|v| v >= 0.5),
            temp_c: self.sensor_temps().0,
            setup: self.out.status.optics.setup.active.clone(),
            binning: self.cam.camera.binning(),
            filter: self.current_filter(),
        })
    }

    /// The note beside a master (`<stem>_master.png` has `<stem>.json`).
    pub(super) fn master_note(&self, rel: &str) -> Option<Value> {
        let stem = crate::calmaster::lib_stem(rel);
        let path = crate::files::resolve(&self.storage.dir(), &format!("{stem}.json")).ok()?;
        serde_json::from_slice(&std::fs::read(path).ok()?).ok()
    }

    /// The settings a master was taken with, from its note (cached; `None` for a master from before the key was written).
    pub(super) fn master_key(&mut self, rel: &str) -> Option<crate::calkey::CalKey> {
        if let Some(k) = self.cal.master_keys.get(rel) {
            return Some(k.clone());
        }
        let k = crate::calkey::read_from_note(&self.master_note(rel)?)?;
        self.cal.master_keys.insert(rel.to_string(), k.clone());
        Some(k)
    }

    /// Loads the flat and dark remembered for the camera that was just opened, and none of another camera's. A master saved before there was
    /// one per camera is taken over only when its note says it was made with this camera. A live master is cleared only when the camera is a
    /// different one and is otherwise kept until a saved one has loaded in its place; a saved master that cannot be read (the drive is away) is
    /// remembered and tried again (`retry_calibration`).
    pub(super) fn load_calibration_for_camera(&mut self) {
        let Some(cs) = self.out.status.camera.as_ref() else { return };
        let (key, name) = (format!("{}/{}", cs.driver, cs.id), cs.name.clone());
        // a different camera that takes over the same driver and id (a 2600MC after a 533MC, both "asi/0") is a different camera: its live masters go too
        let ident = format!("{key} ({name})");
        if self.cal.camera.as_deref() != Some(ident.as_str()) {
            let mut s = self.cal.flat.lock().unwrap();
            s.field = None;
            s.name = None;
            s.flat_dark_name = None;
            s.dark = None;
            s.dark_name = None;
            s.dark_exposure_us = None;
            s.dark_gain = None;
            drop(s);
            self.cal.pending.clear();
            self.cal.lane_darks.clear();
            self.out.status.calibration.lanes.clear();
            self.cal.camera = Some(ident);
            self.hint_new_camera(&name);
        }
        self.cal.flat_filter = None; // judged again for the filter the wheel is on, once the saved flat is in
        let cfg = crate::config::read(self.storage.config_file());
        let saved = cfg.get("calibration").and_then(|c| c.get(&key)).cloned();
        let mut migrated = false;
        for kind in ["flat", "dark"] {
            let entry = match saved.as_ref().and_then(|e| e.get(kind)) {
                Some(e) => e.clone(),
                None => match cfg.get(kind) {
                    Some(old) if old.get("master").and_then(|v| v.as_str()).and_then(|m| self.master_note(m)).and_then(|n| n.get("camera").and_then(|c| c.as_str()).map(|c| c == name)) == Some(true) => { migrated = true; old.clone() }
                    _ => continue,
                },
            };
            let Some(rel) = entry.get("master").and_then(|v| v.as_str()) else { continue };
            // the choice is remembered under the driver and the id ("asi/0"), which a different camera of the same driver takes over (a 2600MC after a
            // 533MC): a master whose note names another camera is not this camera's and is not put on its live view (2026-12-10: the 533MC's dark made
            // the 2600MC's preview wrong and the sheet said "Dark applied, dark differs: camera, region, exposure, temperature")
            if let Some(other) = self.master_note(rel).and_then(|n| n.get("camera").and_then(|c| c.as_str()).map(str::to_string)) {
                if other != name {
                    log::info!("{kind}: {rel} was made with {other}, not {name}: not loaded for {key}");
                    continue;
                }
            }
            let p = PendingCal {
                kind: if kind == "flat" { "flat" } else { "dark" },
                rel: rel.to_string(),
                enabled: entry.get("enabled").and_then(|v| v.as_bool()).unwrap_or(true),
                exposure_us: entry.get("exposure_us").and_then(|v| v.as_f64()),
                gain: entry.get("gain").and_then(|v| v.as_f64()),
                ..Default::default()
            };
            self.try_load_master(p, &key);
        }
        if migrated {
            self.save_flat_choice();
        }
    }

    /// A camera this box has not met before, while another camera has already been used: its darks and flats are filed under the active optical setup,
    /// so they would mix with the other camera's. One notice, once per camera, says so and suggests a setup of its own (issue #1336). The first camera
    /// of a box, and a box with no active setup, get nothing (no reason to make one). The names are kept in the settings file only.
    fn hint_new_camera(&mut self, name: &str) {
        let cfg = crate::config::read(self.storage.config_file());
        let mut seen: Vec<String> = cfg.get("cameras_seen").and_then(|v| v.as_array()).map(|a| a.iter().filter_map(|v| v.as_str().map(String::from)).collect()).unwrap_or_default();
        if seen.iter().any(|n| n == name) { return; }
        let others = !seen.is_empty();
        seen.push(name.to_string());
        if seen.len() > 50 { seen.remove(0); }
        let _ = crate::config::set(self.storage.config_file(), "cameras_seen", json!(seen));
        let Some(setup) = self.cam.setups.active.clone() else { return };
        if others {
            // the model only: the serial number's last characters stay out of the text
            let model = name.split(" (...").next().unwrap_or(name).trim().to_string();
            self.notice_key("info", "notice.new_camera_make_a_setup", &[("camera", model), ("setup", setup)]);
        }
    }

    /// The live view's flat goes with the filter wheel (issue #1300): when the filter in the light path changes (and the first time it is known after a
    /// camera opens, so after a reconnect or a restart too), the flat the library chooses for it (the one `/api/calibration` marks `chosen`, an exact
    /// match) is loaded. When none fits, the flat stays loaded but is no longer applied and one notice says why; the Camera tab's line already says what
    /// differs. A person's own choice is left alone between filter changes: nothing happens while the filter stays the same, and a flat the person
    /// switched off is not switched on. Recordings are raw; only the live view is affected.
    pub(super) fn follow_filter_flat(&mut self) {
        let Some(filter) = self.current_filter() else { return }; // no wheel, or it is turning
        if self.cal.flat_filter.as_deref() == Some(filter.as_str()) || matches!(self.capture.job, Job::Flats(_)) {
            return;
        }
        let Some(now) = self.cal_key() else { return };
        self.cal.flat_filter = Some(filter.clone());
        let (have, enabled, live) = { let s = self.cal.flat.lock().unwrap(); (s.field.is_some(), s.enabled, s.name.clone()) };
        if !have && !self.cal.flat_auto_off && self.cal.pending.iter().all(|p| p.kind != "flat") {
            // no flat loaded: take one that fits only when the library has one for this very filter and nothing was loaded yet for the camera
            return;
        }
        let lib: Vec<_> = self.scan_library().into_iter().filter(|f| f.key.camera == now.camera).collect();
        let (_, flat, _) = crate::catalog::choose_all(&lib, &now, &self.calibration_plans(), self.profile.as_str());
        let fits = flat.file.as_ref().filter(|_| flat.quality == "exact").cloned();
        match fits {
            Some(rel) => {
                let picture = format!("{}_master.png", crate::calmaster::lib_stem(&rel));
                let was_off = self.cal.flat_auto_off;
                if live.as_deref() == Some(picture.as_str()) && have {
                    if was_off {
                        self.cal.flat.lock().unwrap().enabled = true;
                        self.cal.flat_auto_off = false;
                        self.save_flat_choice();
                        self.publish();
                    }
                    return;
                }
                let key = self.cal.camera.clone().unwrap_or_default();
                let enable = enabled || was_off;
                self.try_load_master(PendingCal { kind: "flat", rel: picture.clone(), enabled: enable, ..Default::default() }, &key);
                if self.cal.flat.lock().unwrap().name.as_deref() == Some(picture.as_str()) {
                    self.cal.flat_auto_off = false;
                    self.save_flat_choice();
                    self.event("flat_follows_filter", json!({ "filter": filter, "master": picture }));
                }
                self.publish();
            }
            None => {
                if have && enabled {
                    self.cal.flat.lock().unwrap().enabled = false;
                    self.cal.flat_auto_off = true; // not saved: after a restart the saved flat loads and this is judged again
                    self.event("flat_stopped_for_filter", json!({ "filter": filter, "master": live }));
                    self.notice_key("warning", "notice.flat_stopped_for_filter", &[("filter", filter)]);
                    self.publish();
                }
            }
        }
    }

    /// Loads one saved master; on failure it is remembered for a retry and the owner is told (once per master and reason), on success any
    /// earlier failure is cleared and the owner told it loaded.
    pub(super) fn try_load_master(&mut self, mut p: PendingCal, key: &str) {
        let res = if p.kind == "flat" {
            let fd = self.flat_dark_png_for(&p.rel);
            load_flat(&self.storage, &self.cal.flat, &p.rel, p.enabled, fd.as_deref())
        } else {
            load_dark(&self.storage, &self.cal.flat, &p.rel, p.enabled, p.exposure_us, p.gain)
        };
        let label = p.kind;
        let was = self.cal.pending.iter().position(|q| q.kind == p.kind);
        match res {
            Ok(()) => {
                log::info!("{label}: loaded {} for {key}", p.rel);
                if let Some(i) = was {
                    self.cal.pending.remove(i);
                    self.notice_key("info", "notice.your_was_loaded", &[("label", label.to_string()), ("rel", p.rel.to_string())]);
                    self.event("calibration_loaded", json!({ "kind": label, "master": p.rel, "camera": key }));
                }
            }
            Err(e) => {
                p.why = e;
                p.absent = crate::calstore::master_absent(&self.storage.dir(), &p.rel);
                // a live master of this kind that is the one named is not missing anything
                let live_same = { let s = self.cal.flat.lock().unwrap(); if p.kind == "flat" { s.name.as_deref() == Some(p.rel.as_str()) } else { s.dark_name.as_deref() == Some(p.rel.as_str()) } };
                if live_same {
                    if let Some(i) = was { self.cal.pending.remove(i); }
                    return;
                }
                let told = was.map_or(false, |i| self.cal.pending[i].rel == p.rel && self.cal.pending[i].why == p.why);
                if let Some(i) = was { self.cal.pending.remove(i); }
                if !told {
                    // a master deleted from the drive (or on a drive that is not there) is not a fault to warn about at every start
                    if p.absent { log::info!("{label}: {} is not on the drive: not used", p.rel); } else { log::warn!("{label}: cannot load {}: {}", p.rel, p.why); }
                    // a file that is not there (a new drive) is a calm state on the darks and flats line; a file that is there and cannot be read warns
                    if !p.absent { self.notice_key("warning", "notice.your_could_not_be_loaded_it", &[("label", label.to_string()), ("why", p.why.to_string())]); }
                    self.event("calibration_load_failed", json!({ "kind": label, "master": p.rel, "camera": key, "why": p.why }));
                }
                self.cal.pending.push(p);
            }
        }
    }

    /// Tries the saved masters that could not be read again, every 5 seconds while any is pending (a stat of a missing file is cheap), so a drive
    /// that comes back is noticed within seconds.
    pub(super) fn retry_calibration(&mut self) {
        if self.cal.pending.is_empty() || self.cal.pending_at.elapsed() < Duration::from_secs(5) {
            return;
        }
        self.cal.pending_at = self.now();
        let Some(key) = self.cal.camera.clone() else { return };
        let todo: Vec<PendingCal> = self.cal.pending.iter().map(|p| PendingCal { kind: p.kind, rel: p.rel.clone(), enabled: p.enabled, exposure_us: p.exposure_us, gain: p.gain, ..Default::default() }).collect();
        for p in todo {
            self.try_load_master(p, &key);
        }
        self.publish();
    }

    /// Saves the float master (`<stem>_master.fits`) of the frames in `acc`, written and read back (ADR 0033). `Err` says why it is not
    /// there; the frames must then stay.
    pub(super) fn save_master_fits(&self, stem: &std::path::Path, kind: crate::calkey::Kind, acc: &FlatAccumulator, exposure_us: f64, flat_for: Option<&str>) -> Result<PathBuf, String> {
        let data = acc.master_f32().map_err(s)?;
        let (w, h) = acc.size();
        let key = self.cal_key();
        let cards = crate::calmaster::cards(&crate::calmaster::Source { kind, frames: acc.count(), exposure_us: Some(exposure_us), key: key.as_ref(), flat_for, origin: "capture" });
        crate::calmaster::store(stem, w as usize, h as usize, &data, &cards)
    }

    /// After the note is written: records the master in it and deletes the raw frames, unless the setting keeps them. The frames are the
    /// only copy until the master has been written and read back, so a master that failed leaves them and tells the owner. Returns whether
    /// the frames are gone.
    pub(super) fn finish_calibration_frames(&mut self, stem: &std::path::Path, ser: &std::path::Path, saved: &Result<PathBuf, String>, what: &str, frames: u32, interrupted: bool) -> bool {
        match saved {
            Err(e) => {
                self.event("calibration_discarded", json!({ "kind": what.replace(' ', "_"), "frames": frames, "why": "master_not_saved", "frames_kept": ser.exists() }));
                if ser.exists() {
                    self.notice_key("warning", "notice.the_master_could_not_be_saved", &[("what", crate::msg::term_word(&what)), ("e", e.to_string())]);
                }
                false
            }
            Ok(m) => {
                self.out.status.calibration.lanes.clear(); // the library changed: the next stacks say what they get
                // journal (ADR 0054): the master is saved and read back; the file's name and the settings it was taken with, never a path
                self.event("calibration_saved", json!({ "kind": what.replace(' ', "_"), "frames": frames, "interrupted": interrupted, "master": m.file_name().map(|n| n.to_string_lossy().to_string()), "settings": self.cal_key() }));
                let keep = self.cal.keep_frames;
                crate::calmaster::mark_note(stem, m, keep || !ser.exists());
                if keep {
                    return false;
                }
                match crate::calmaster::discard_frames(ser) {
                    Ok(0) => false,
                    Ok(bytes) => {
                        self.event("calibration_frames_discarded", json!({ "kind": what, "master": rel(&self.data_dir(), m), "bytes": bytes }));
                        true
                    }
                    Err(e) => {
                        self.notice_key("warning", "notice.the_master_is_saved_but_its", &[("what", crate::msg::term_word(&what)), ("e", e.to_string())]);
                        false
                    }
                }
            }
        }
    }

    /// Installs a freshly captured master flat and turns the correction on.
    pub(super) fn install_flat(&mut self, master: &Frame, rel_png: String) {
        match skyctl_capture::FlatField::from_master(master) {
            Ok(ff) => {
                {
                    let mut s = self.cal.flat.lock().unwrap();
                    s.field = Some(std::sync::Arc::new(ff));
                    s.enabled = true;
                    s.name = Some(rel_png);
                    s.flat_dark_name = None;
                }
                self.save_flat_choice();
                self.notice_key("info", "notice.the_flat_is_applied_to_the_live_view", &[]);
                self.refresh_flat_dark(); // a flat dark of the same settings may already be in the library
            }
            Err(e) => self.out.status.error = Some(crate::msg::keyed("error.master_flat_unusable", &[("e", e.to_string())])),
        }
    }

    /// The master picture of the dark the library holds for the flat `flat_png` (a `..._master.png`): taken at the flat's own exposure, exact
    /// match only (the same rule the catalog gives the stacker). `None` when there is none or its master picture is not there.
    pub(super) fn flat_dark_png_for(&self, flat_png: &str) -> Option<String> {
        let stem = flat_png.strip_suffix("_master.png")?;
        let lib = self.scan_library();
        let flat = lib.iter().find(|f| f.kind == crate::calkey::Kind::Flat && crate::calmaster::lib_stem(&f.rel) == stem)?;
        let c = crate::catalog::choose_flat_dark(&lib, flat);
        let png = format!("{}_master.png", crate::calmaster::lib_stem(&c.file.filter(|_| c.quality == "exact")?));
        let (picture, fits) = (self.data_dir().join(&png), self.data_dir().join(format!("{}{}", crate::calmaster::lib_stem(&png), skyctl_stack::master::SUFFIX)));
        (picture.exists() || fits.exists()).then_some(png)
    }

    /// Rebuilds the live view's flat with the flat dark the library has for it now (after a flat dark was taken or a flat installed).
    pub(super) fn refresh_flat_dark(&mut self) {
        let (name, enabled) = { let s = self.cal.flat.lock().unwrap(); (s.name.clone(), s.enabled) };
        let Some(name) = name else { return };
        let fd = self.flat_dark_png_for(&name);
        if fd == self.cal.flat.lock().unwrap().flat_dark_name {
            return;
        }
        if let Err(e) = load_flat(&self.storage, &self.cal.flat, &name, enabled, fd.as_deref()) {
            log::warn!("flat: cannot rebuild {name} with its flat dark: {e}");
        }
    }

    pub(super) fn fail_flats(&mut self, f: Box<Flats>, msg: String) -> Job {
        let taken = self.out.status.capture.done;
        if let FlatPhase::Collect { writer, .. } = f.phase {
            let _ = writer.finalize();
        }
        self.event("calibration_discarded", json!({ "kind": "flat", "frames": taken, "why": "failed" }));
        self.set_exposure(f.original_exposure);
        self.out.status.error = Some(msg);
        self.finish_capture(None, "failed");
        Job::Idle
    }

    /// Remembers the master flat and dark of the open camera (config key `calibration`, by camera): each camera has its own.
    pub(super) fn save_flat_choice(&self) {
        let Some(cs) = self.out.status.camera.as_ref() else { return };
        let key = format!("{}/{}", cs.driver, cs.id);
        let s = self.cal.flat.lock().unwrap();
        let mut cfg = crate::config::read(self.storage.config_file()).get("calibration").and_then(|v| v.as_object().cloned()).unwrap_or_default();
        let mut entry = cfg.get(&key).and_then(|v| v.as_object().cloned()).unwrap_or_default();
        if let Some(name) = &s.name {
            entry.insert("flat".into(), json!({ "master": name, "enabled": s.enabled }));
        }
        if let Some(name) = &s.dark_name {
            entry.insert("dark".into(), json!({ "master": name, "enabled": s.dark_enabled, "exposure_us": s.dark_exposure_us, "gain": s.dark_gain }));
        }
        cfg.insert(key, Value::Object(entry));
        let _ = crate::config::set(self.storage.config_file(), "calibration", Value::Object(cfg));
    }

    /// The raw darks and flats of the calibration library with the settings from their notes (those from before the key was written are left out).
    pub(super) fn scan_library(&self) -> Vec<crate::catalog::LibFile> {
        let root = self.data_dir();
        let mut out = Vec::new();
        let Ok(cams) = std::fs::read_dir(root.join("calibration")) else { return out };
        for cam in cams.flatten().map(|e| e.path()).filter(|p| p.is_dir()) {
            for (sub, kind) in [("darks", crate::calkey::Kind::Dark), ("flats", crate::calkey::Kind::Flat)] {
                let Ok(rd) = std::fs::read_dir(cam.join(sub)) else { continue };
                let mut done = std::collections::HashSet::new();
                for e in rd.flatten() {
                    let name = e.file_name().to_string_lossy().to_string();
                    if !(name.ends_with(".ser") || name.ends_with(skyctl_stack::master::SUFFIX)) || name.contains("_part") || name.starts_with("._") {
                        continue;
                    }
                    // an entry is its master (ADR 0033) or, in a library from before, its raw recording; with both, the master
                    let stem = skyctl_stack::master::stem_of(&e.path());
                    if !done.insert(stem.clone()) {
                        continue;
                    }
                    let master = skyctl_stack::master::master_path(&stem);
                    let p = if master.exists() { master } else { stem.with_file_name(format!("{}.ser", stem.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default())) };
                    if !p.exists() {
                        continue;
                    }
                    let Some(note) = std::fs::read(skyctl_stack::master::note_path(&p)).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()) else { continue };
                    let Some(key) = crate::calkey::read_from_note(&note) else { continue };
                    // a flat's key holds the exposure RESTORED after it; the one it was taken at is in the details. A flat dark names its flat there.
                    let detail = |k: &str| note.get("details").and_then(|d| d.get(k)).cloned();
                    let flat_exposure_us = if kind == crate::calkey::Kind::Flat { detail("exposure_us").and_then(|v| v.as_f64()).or_else(|| note.get("exposure_us").and_then(|v| v.as_f64())) } else { None };
                    let flat_for = if kind == crate::calkey::Kind::Dark { detail("flat_for").and_then(|v| v.as_str().map(String::from)) } else { None };
                    out.push(crate::catalog::LibFile { rel: rel(&root, &p), kind, key, size: p.metadata().map_or(0, |m| m.len()), written: note.get("written_utc").and_then(|v| v.as_str()).unwrap_or("").to_string(), flat_exposure_us, flat_for });
                }
            }
        }
        // a flat dark names its flat by the file the flat had when the dark was taken (its raw recording, later perhaps only its master):
        // point it at the file the library has for that entry now, so the catalog's comparison of names still finds it
        let flats: std::collections::HashMap<String, String> = out.iter().filter(|f| f.kind == crate::calkey::Kind::Flat).map(|f| (crate::calmaster::lib_stem(&f.rel).to_string(), f.rel.clone())).collect();
        for f in out.iter_mut() {
            if let Some(now) = f.flat_for.as_deref().and_then(|ff| flats.get(crate::calmaster::lib_stem(ff))) {
                f.flat_for = Some(now.clone());
            }
        }
        out
    }

    /// Writes `catalog.json` into the recording folder `dir` (recordings in order, each with the library dark and flat that calibrate it).
    /// A finished burst rewrites it at most every 30 s unless `force`; the library and folders that hold calibration frames are left alone.
    /// Returns whether a catalog was written.
    pub(super) fn refresh_catalog(&mut self, dir: &std::path::Path, force: bool) -> bool {
        let root = self.data_dir();
        let folder = rel(&root, dir);
        if folder.is_empty() || folder.starts_with("calibration") || folder.starts_with("stacks") || folder.starts_with("logs") {
            return false;
        }
        if !force && self.hk.catalog_written.get(dir).map_or(false, |t| t.elapsed() < Duration::from_secs(30)) {
            self.hk.catalog_pending.insert(dir.to_path_buf());
            return false;
        }
        let Ok(rd) = std::fs::read_dir(dir) else { return false };
        let mut files: Vec<PathBuf> = rd.flatten().map(|e| e.path()).filter(|p| {
            let n = p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            n.ends_with(".ser") && !n.starts_with("dark_") && !n.starts_with("flat_") && !n.contains("_part") && !n.starts_with("._")
        }).collect();
        files.sort();
        let mut recordings: Vec<crate::catalog::Recording> = files.iter().map(|p| {
            let note = std::fs::read(p.with_extension("json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
            crate::catalog::Recording {
                file: p.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default(),
                start_utc: note.as_ref().and_then(|n| n.get("written_utc")).and_then(|v| v.as_str()).map(String::from),
                frames: skyctl_stack::ser::Ser::open(p).ok().map(|s| s.frames() as u32),
                key: note.as_ref().and_then(crate::calkey::read_from_note),
                profile: note.as_ref().and_then(|n| n.get("details")).and_then(|d| d.get("profile")).and_then(|v| v.as_str()).map(String::from),
            }
        }).collect();
        if recordings.is_empty() {
            return false;
        }
        // in order of when they were made (the UTC time in the notes), not of their names: old names are UTC and new ones local (ADR 0031)
        recordings.sort_by(|a, b| a.start_utc.cmp(&b.start_utc).then_with(|| a.file.cmp(&b.file)));
        let first = recordings.iter().find_map(|r| r.key.as_ref());
        let camera_tag = first.map(|k| self.tag("camera", &k.camera, &crate::layout::camera_tag_base(&k.camera)));
        let catalog = crate::catalog::build(&folder, first.map(|k| k.camera.as_str()), camera_tag.as_deref(), first.and_then(|k| k.setup.as_deref()), &recordings, &self.scan_library(), &self.calibration_plans(), self.profile.as_str());
        let path = dir.join("catalog.json");
        let tmp = dir.join("catalog.json.tmp");
        let ok = std::fs::write(&tmp, serde_json::to_vec_pretty(&catalog).unwrap_or_default()).and_then(|_| std::fs::rename(&tmp, &path)).is_ok();
        if ok {
            self.hk.catalog_pending.remove(dir);
            self.hk.catalog_written.insert(dir.to_path_buf(), self.now());
        } else {
            log::warn!("catalog: cannot write {}", path.display());
        }
        ok
    }

    /// A flat or dark run was stopped (ADR 0033, addendum). With at least `MIN_INTERRUPTED_FRAMES` frames taken, they become a master (marked
    /// "interrupted, N frames" in its note) by the same save and read back as a finished run, and only then are the raw frames deleted. With fewer
    /// they are deleted (unless the setting keeps calibration frames), and a file with no frame in it always is. `written` is the frame count of
    /// the raw file, `None` when there is none. Never deletes a raw file whose master could not be saved.
    pub(super) fn settle_interrupted(&mut self, stem: &std::path::Path, written: Option<u32>, acc: &FlatAccumulator, kind: crate::calkey::Kind, exposure_us: f64, flat_for: Option<&str>, what: &str, extra: Value) {
        let ser = stem.with_extension("ser");
        let n = acc.count();
        if n >= crate::calmaster::MIN_INTERRUPTED_FRAMES {
            let fits_res = self.save_master_fits(stem, kind, acc, exposure_us, flat_for);
            let mut details = extra;
            if let Some(o) = details.as_object_mut() {
                o.insert("frames".into(), json!(n));
                o.insert("exposure_us".into(), json!(exposure_us));
                o.insert("interrupted".into(), json!(true));
                o.insert("interrupted_note".into(), json!(format!("interrupted, {n} frames")));
                o.insert("master".into(), json!(fits_res.as_ref().ok().and_then(|m| m.file_name()).map(|f| f.to_string_lossy().to_string())));
            }
            let sc = self.sidecar(if kind == crate::calkey::Kind::Dark { "darks" } else { "flats" }, details);
            self.write_sidecar(stem, &sc);
            let gone = self.finish_calibration_frames(stem, &ser, &fits_res, what, n, true);
            if fits_res.is_ok() {
                self.notice("info", crate::msg::keyed(if gone { "notice.interrupted_run_master_frames_deleted" } else { "notice.interrupted_run_master" }, &[("what", crate::msg::term_word(&what)), ("n", n.to_string())]));
            }
            return;
        }
        self.event("calibration_discarded", json!({ "kind": what.replace(' ', "_"), "frames": n, "why": "stopped_too_early" }));
        if !ser.exists() {
            self.notice("info", crate::msg::keyed("notice.interrupted_run_too_few", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("min", crate::calmaster::MIN_INTERRUPTED_FRAMES.to_string())]));
            return;
        }
        let empty = written.unwrap_or(0) == 0 && n == 0;
        if self.cal.keep_frames && !empty {
            self.notice_key("info", "notice.the_run_was_stopped_after_frames", &[("what", crate::msg::term_word(&what)), ("n", n.to_string())]);
            return;
        }
        match crate::calmaster::discard_frames(&ser) {
            Ok(bytes) => {
                self.event("calibration_frames_discarded", json!({ "kind": what, "master": null, "interrupted_frames": n, "bytes": bytes }));
                self.notice("info", crate::msg::keyed("notice.interrupted_run_too_few_removed", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("min", crate::calmaster::MIN_INTERRUPTED_FRAMES.to_string())]));
            }
            Err(e) => self.notice_key("warning", "notice.the_run_was_stopped_after_frames_2", &[("what", crate::msg::term_word(&what)), ("n", n.to_string()), ("e", e.to_string())]),
        }
    }

    /// Removes the orphan raw calibration files (see `calmaster::orphans`), after logging an event that lists them. At start-up and after a run.
    pub(super) fn sweep_calibration_orphans(&mut self) {
        let active = match &self.capture.job { Job::Flats(f) => Some(f.stem.clone()), Job::Darks(d) => Some(d.stem.clone()), _ => None };
        let root = self.data_dir();
        let list = crate::calmaster::orphans(&root, crate::calmaster::ORPHAN_MIN_AGE, active.as_deref());
        if list.is_empty() {
            return;
        }
        let files: Vec<String> = list.iter().map(|p| rel(&root, p)).collect();
        self.event("calibration_orphans_removed", json!({ "files": files, "why": "raw calibration files older than a day with no master and no note (an interrupted run)" }));
        let gone = crate::calmaster::remove_orphans(&list);
        log::info!("removed {} orphan raw calibration file(s)", gone.len());
    }
}
