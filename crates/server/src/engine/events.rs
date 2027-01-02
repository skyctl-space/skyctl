use super::*;

impl Engine {
    /// Something the user must see, and that stays until they dismiss it. Also an event in the log.
    pub(super) fn notice(&mut self, level: &'static str, text: String) {
        // a text made by `msg::keyed` (an `Err` or a message built earlier) brings its key along
        match crate::msg::lookup(&text) {
            Some((k, p)) => self.push_notice(level, text, Some(k), Some(p)),
            None => self.push_notice(level, text, None, None),
        }
    }

    /// A notice with a key and parameters (ADR 0053): the English text is made from the catalog (`data/messages.en.json`), the page translates by key.
    pub(super) fn notice_key(&mut self, level: &'static str, key: &'static str, params: &[(&str, String)]) {
        let text = crate::msg::render(key, params);
        self.push_notice(level, text, Some(key.to_string()), Some(crate::msg::params_object(params)));
    }

    pub(super) fn push_notice(&mut self, level: &'static str, text: String, key: Option<String>, params: Option<serde_json::Map<String, Value>>) {
        self.hk.notice_id += 1;
        let mut detail = json!({ "level": level, "text": text });
        if let (Some(k), Some(p)) = (&key, &params) {
            detail["key"] = json!(k);
            detail["params"] = json!(p);
        }
        self.event("notice", detail);
        log::warn!("{text}");
        let at = chrono::Local::now().format("%H:%M:%S").to_string();
        self.out.status.notices.push(crate::status::Notice { id: self.hk.notice_id, level, text, key, params, at, acked: false });
        let n = self.out.status.notices.len();
        if n > 50 {
            self.out.status.notices.drain(..n - 50);
        }
    }

    /// The notice that ended a state clears the one that began it (owner, 2026-12-30): every notice whose key starts with `prefix` is acknowledged.
    /// A state is said once: "the camera is back" leaves nothing of "stopped answering" at the top of the bar.
    pub(super) fn ack_notices_with_prefix(&mut self, prefix: &str) {
        for n in self.out.status.notices.iter_mut().filter(|n| !n.acked && n.key.as_deref().is_some_and(|k| k.starts_with(prefix))) {
            n.acked = true;
        }
    }

    /// Always-on event log (and the journal, ADR 0054): one JSON line per tracking, guiding, exposure or flip event in `<storage>/logs/<date>/events.jsonl`
    /// (small: events, not frames). Explains afterwards what the software did and when. Capped at 20 MB a day.
    pub(super) fn event(&self, kind: &str, detail: Value) {
        self.event_writer().write(kind, detail);
    }

    /// What an event line needs, copied out of the engine (a few strings and two handles): a worker thread writes an event with it later, in the
    /// same format and through the same journal, without touching the engine. The context (exposure, gain, guide state) is that of NOW.
    pub(super) fn event_writer(&self) -> EventWriter {
        let ctl = |id: &str| self.out.status.camera.as_ref().and_then(|c| c.controls.iter().find(|c| c.id == id)).map(|c| c.value);
        EventWriter {
            path: self.storage.internal_log_dir().join(crate::layout::local_stamp_now().0).join("events.jsonl"), // the folder is the local day, `t` stays UTC
            context: json!({ "exposure_us": ctl(CTRL_EXPOSURE_US), "gain": ctl("gain"), "capture": self.out.status.capture.state,
                "guide": match &self.guide.state { GuideState::Off => "off", GuideState::Calibrating(_) => "calibrating", GuideState::Guiding(_) => "guiding" },
                "mount_tracking": self.mnt.tracking }),
            journal: self.hk.journal.clone(),
            alog: self.hk.alog.clone(),
        }
    }
}

/// See [`Engine::event_writer`].
pub(super) struct EventWriter {
    path: std::path::PathBuf,
    context: Value,
    journal: std::sync::Arc<crate::journal::Journal>,
    alog: crate::asynclog::AsyncLog,
}

impl EventWriter {
    #[cfg(test)]
    pub(super) fn for_test(dir: &std::path::Path, journal: std::sync::Arc<crate::journal::Journal>) -> EventWriter {
        EventWriter { path: dir.join("events.jsonl"), context: json!({}), journal, alog: crate::asynclog::AsyncLog::new() }
    }

    pub(super) fn write(&self, kind: &str, detail: Value) {
        let now = chrono::Utc::now();
        let mut line = json!({ "t": now.to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": kind, "detail": detail });
        if let (Some(l), Some(c)) = (line.as_object_mut(), self.context.as_object()) {
            for (k, v) in c { l.insert(k.clone(), v.clone()); }
        }
        let line = self.journal.append(line); // the one choke point: the journal gives the line its seq, the disk keeps the whole line
        self.alog.append(self.path.clone(), line.to_string(), Some(20 * 1024 * 1024)); // the writer thread does the disk work
    }
}
