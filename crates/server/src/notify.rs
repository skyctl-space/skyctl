//! Alerts to the owner's phone when a run "needs you" (docs/project/deep-sky/notifications.md, owner's decisions of 2026-12-21).
//!
//! **What it does.** A watcher reads the status and the event journal every few seconds, works out which "needs you" situations hold now (the run waits
//! for Resume, the box refused to go back to the plan, a meridian flip asks, the plan run failed, the mount stopped answering during a run) and keeps one
//! *incident* for each. A new incident sends ONE alert; if nobody has read it (`POST /api/notify/read`) it sends ONE more after 10 minutes and nothing
//! after that. An incident that ends (the state changed) is forgotten and sends nothing. Nothing here touches the engine: it only reads.
//!
//! **Where it goes.** One push service, ntfy by default (`https://ntfy.sh`, or the person's own server): one HTTPS POST of a small JSON document to the
//! server's root, made by `curl` (a dependency of the package already, and the way `solverdata.rs` downloads). The **topic** is the secret: the box makes
//! it (a random 128-bit name) and only an Admin reads it. An optional **access token** for a protected server is kept the same way. Both are in one file
//! of the state folder (`notify.json`, mode 0600), never in the settings file, never in a log line, an event, the audit log or the journal; curl gets
//! them on its standard input, never on its command line.
//!
//! **The text** is made from keyed messages (`alert.*` in `data/messages.en.json`, ADR 0053), with the box's name and nothing else the person did not
//! type for this purpose: no coordinates, no serial numbers, no network names, no target names, no addresses. It is cleaned and cut to a length.
//!
//! **Failure** never touches the run: a send is tried three times in the background and then an event `notify_failed` is written (the code of curl's
//! exit, nothing else) and the page shows the last result.
//!
//! **Limits (said on the page and in the docs):** the alerts leave the box to the configured server; an alert is only sent while the box has internet;
//! a restart forgets which incidents were announced, so a run that still waits after a restart is announced again; the one message after 10 minutes
//! is the box's own (the phone does not repeat it).

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// The default server: the public ntfy service.
pub const DEFAULT_SERVER: &str = "https://ntfy.sh";
/// The one repeat of an alert nobody read.
pub const REPEAT_AFTER_S: f64 = 600.0;
/// How long a mount that does not answer during a run is waited for before it is an alert.
pub const MOUNT_LOST_AFTER_S: f64 = 60.0;
const FILE: &str = "notify.json";
const WATCH_EVERY: Duration = Duration::from_secs(3);
const TRIES: u32 = 3;
const MESSAGE_LIMIT: skyctl_core::TextLimit = skyctl_core::TextLimit { chars: 240, bytes: 960 };
/// The box's name in a title: shorter than a name may be, so the title fits.
const NAME_LIMIT: skyctl_core::TextLimit = skyctl_core::TextLimit { chars: 30, bytes: 120 };
const TITLE_LIMIT: skyctl_core::TextLimit = skyctl_core::TextLimit { chars: 80, bytes: 320 };

/// What is stored (the file is mode 0600).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Config {
    #[serde(default)]
    pub enabled: bool,
    #[serde(default = "default_server")]
    pub server: String,
    #[serde(default)]
    pub topic: String,
    #[serde(default)]
    pub token: Option<String>,
}

fn default_server() -> String {
    DEFAULT_SERVER.to_string()
}

impl Config {
    fn fresh() -> Config {
        Config { enabled: false, server: default_server(), topic: new_topic(), token: None }
    }
}

/// A random topic: 128 bits, so a guess is hopeless. The name is the secret.
pub fn new_topic() -> String {
    let b = skyctl_access::random_bytes::<16>();
    format!("skyctl-{}", b.iter().map(|x| format!("{x:02x}")).collect::<String>())
}

/// One message to send.
#[derive(Clone, Debug, PartialEq)]
pub struct Alert {
    pub title: String,
    pub message: String,
    /// ntfy's 1 to 5.
    pub priority: u8,
    pub tags: Vec<&'static str>,
}

/// How a message gets out. The real one is [`Curl`]; the tests and `SKYCTL_NOTIFY_SIM=1` use [`Sim`].
pub trait Sender: Send + Sync {
    /// Blocking. `Err` is a short code that is safe to show (never a URL, a topic or a token).
    fn send(&self, cfg: &Config, alert: &Alert) -> Result<(), String>;
    fn is_sim(&self) -> bool {
        false
    }
}

/// `curl`, with the request in a config read from standard input.
pub struct Curl;

fn q(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n").replace('\r', "\\r").replace('\t', "\\t")
}

/// The curl config of one send (the URL, the headers and the body): it holds the secrets, so it only goes to curl's standard input.
fn curl_config(cfg: &Config, a: &Alert) -> String {
    let body = json!({ "topic": cfg.topic, "title": a.title, "message": a.message, "priority": a.priority, "tags": a.tags }).to_string();
    let mut c = String::new();
    c.push_str(&format!("url = \"{}\"\n", q(&cfg.server)));
    c.push_str("header = \"Content-Type: application/json\"\n");
    if let Some(t) = cfg.token.as_deref().filter(|t| !t.is_empty()) {
        c.push_str(&format!("header = \"Authorization: Bearer {}\"\n", q(t)));
    }
    c.push_str(&format!("data-raw = \"{}\"\n", q(&body)));
    c
}

impl Sender for Curl {
    fn send(&self, cfg: &Config, alert: &Alert) -> Result<(), String> {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut child = Command::new("curl")
            .args(["-sS", "-f", "-o", if cfg!(windows) { "NUL" } else { "/dev/null" }, "--connect-timeout", "5", "--max-time", "10", "--proto", "=http,https", "-K", "-"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .map_err(|_| "no_curl".to_string())?;
        if let Some(mut si) = child.stdin.take() {
            let _ = si.write_all(curl_config(cfg, alert).as_bytes());
        }
        let status = child.wait().map_err(|_| "curl_failed".to_string())?;
        if status.success() {
            Ok(())
        } else {
            Err(format!("curl_{}", status.code().unwrap_or(-1)))
        }
    }
}

/// Keeps what would be sent (the browser tests and `SKYCTL_NOTIFY_SIM=1`): nothing leaves the machine.
#[derive(Default)]
pub struct Sim {
    pub sent: Mutex<Vec<Alert>>,
}

impl Sender for Sim {
    fn send(&self, _cfg: &Config, alert: &Alert) -> Result<(), String> {
        self.sent.lock().unwrap_or_else(|e| e.into_inner()).push(alert.clone());
        Ok(())
    }
    fn is_sim(&self) -> bool {
        true
    }
}

/// A "needs you" situation that holds now.
#[derive(Clone, Debug, PartialEq)]
pub struct Cond {
    /// What makes it one incident for as long as it lasts.
    pub key: String,
    /// The message key of its text and the parameters of it.
    pub text_key: &'static str,
    pub params: Vec<(String, String)>,
    /// Seconds it must have lasted before it is an alert.
    pub after_s: f64,
}

#[derive(Clone, Debug)]
struct Incident {
    first: f64,
    text_key: &'static str,
    params: Vec<(String, String)>,
    after_s: f64,
    /// A more exact text from an event (why the box did not go back), which wins over the status's.
    refined: Option<(&'static str, Vec<(String, String)>)>,
    sent: u8,
    repeat_at: f64,
    read: bool,
    /// Made while alerts were off: it never sends.
    muted: bool,
}

/// An alert that is due now.
#[derive(Clone, Debug, PartialEq)]
pub struct Due {
    pub text_key: &'static str,
    pub params: Vec<(String, String)>,
    pub repeat: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct Last {
    pub unix: f64,
    pub ok: bool,
    /// `alert` or `test`.
    pub kind: &'static str,
    /// The code of a failure.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

struct Inner {
    incidents: BTreeMap<String, Incident>,
    last: Option<Last>,
}

pub struct Notify {
    file: Option<PathBuf>,
    cfg: Mutex<Config>,
    state: Mutex<Inner>,
    sender: Arc<dyn Sender>,
}

impl Default for Notify {
    /// In memory, off, nothing stored, and it sends nothing anywhere ([`Sim`]): what a test or a box with no state folder has, so a test can never
    /// reach the internet by accident. The server's `main` always opens the real one ([`Notify::open`]).
    fn default() -> Self {
        Notify::build(None, Config::fresh(), Arc::new(Sim::default()))
    }
}

impl Notify {
    fn build(file: Option<PathBuf>, cfg: Config, sender: Arc<dyn Sender>) -> Notify {
        Notify { file, cfg: Mutex::new(cfg), state: Mutex::new(Inner { incidents: BTreeMap::new(), last: None }), sender }
    }

    /// Opens (or starts) the store in the state folder. A missing or unreadable file is a new setup: off, with a fresh topic, written at once so the
    /// topic the person subscribes to is the one that is kept. `SKYCTL_NOTIFY_SIM=1` sends nothing anywhere.
    pub fn open(state_dir: &Path) -> Notify {
        let sender: Arc<dyn Sender> = if std::env::var("SKYCTL_NOTIFY_SIM").is_ok_and(|v| v == "1") { Arc::new(Sim::default()) } else { Arc::new(Curl) };
        Notify::open_with(state_dir, sender)
    }

    pub fn open_with(state_dir: &Path, sender: Arc<dyn Sender>) -> Notify {
        let file = state_dir.join(FILE);
        let loaded = std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Config>(&b).ok()).filter(|c| !c.topic.is_empty());
        let fresh = loaded.is_none();
        let n = Notify::build(Some(file), loaded.unwrap_or_else(Config::fresh), sender);
        if fresh {
            let c = n.config();
            if let Err(e) = n.save(&c) {
                log::warn!("alerts: the settings could not be written: {e}");
            }
        }
        n
    }

    fn save(&self, c: &Config) -> std::io::Result<()> {
        let Some(f) = &self.file else { return Ok(()) };
        if let Some(d) = f.parent() {
            std::fs::create_dir_all(d)?;
        }
        skyctl_access::store::write_private(f, serde_json::to_vec_pretty(c).unwrap_or_default().as_slice())
    }

    pub fn config(&self) -> Config {
        self.cfg.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn is_sim(&self) -> bool {
        self.sender.is_sim()
    }

    /// What the Admin's page shows (the topic is the secret and the page is the one place it is shown; the token is never returned).
    pub fn view(&self) -> Value {
        let c = self.config();
        let st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let (host, secure) = host_of(&c.server);
        json!({
            "enabled": c.enabled,
            "server": c.server,
            "default_server": DEFAULT_SERVER,
            "topic": c.topic,
            "subscribe_url": format!("{}/{}", c.server, c.topic),
            "app_url": if secure { Value::String(format!("ntfy://{host}/{}", c.topic)) } else { Value::Null },
            "token_set": c.token.as_deref().is_some_and(|t| !t.is_empty()),
            "repeat_after_minutes": (REPEAT_AFTER_S / 60.0) as u32,
            "sim": self.is_sim(),
            "active": st.incidents.values().filter(|i| i.sent > 0).count(),
            "last": st.last,
        })
    }

    /// Applies an update (`{enabled?, server?, token?, new_topic?}`), all or nothing. Returns what changed, for the audit (never a value).
    pub fn update(&self, body: &Value) -> Result<Value, Refusal> {
        let Some(o) = body.as_object() else { return Err(Refusal::invalid("body")) };
        for k in o.keys() {
            if !matches!(k.as_str(), "enabled" | "server" | "token" | "new_topic") {
                return Err(Refusal::invalid(k));
            }
        }
        let mut c = self.config();
        let before = c.clone();
        if let Some(v) = o.get("enabled") {
            c.enabled = v.as_bool().ok_or_else(|| Refusal::invalid("enabled"))?;
        }
        if let Some(v) = o.get("server") {
            c.server = validate_server(v.as_str().ok_or_else(|| Refusal::invalid("server"))?).ok_or_else(|| Refusal::invalid("server"))?;
        }
        if let Some(v) = o.get("token") {
            c.token = match v {
                Value::Null => None,
                Value::String(s) if s.trim().is_empty() => None,
                Value::String(s) => Some(validate_token(s).ok_or_else(|| Refusal::invalid("token"))?),
                _ => return Err(Refusal::invalid("token")),
            };
        }
        let new_topic = match o.get("new_topic") {
            None => false,
            Some(v) => v.as_bool().ok_or_else(|| Refusal::invalid("new_topic"))?,
        };
        if new_topic {
            c.topic = new_topic_name();
        }
        if c != before {
            self.save(&c).map_err(|_| Refusal { key: "error.notify.cannot_save", field: String::new() })?;
            *self.cfg.lock().unwrap_or_else(|e| e.into_inner()) = c.clone();
        }
        Ok(json!({ "enabled": c.enabled, "enabled_changed": c.enabled != before.enabled, "server_changed": c.server != before.server, "token_changed": c.token != before.token, "topic_renewed": c.topic != before.topic }))
    }

    /// The person has read it: the repeat of what is waiting now is not sent.
    pub fn mark_read(&self) -> usize {
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut n = 0;
        for i in st.incidents.values_mut() {
            if !i.read {
                i.read = true;
                n += 1;
            }
        }
        n
    }

    /// The pure step: what holds now (`conds`) against what is known; returns the alerts that are due. An incident that no longer holds is dropped
    /// without a message. `now` is unix seconds.
    pub fn observe(&self, now: f64, conds: &[Cond]) -> Vec<Due> {
        let enabled = self.config().enabled;
        let mut st = self.state.lock().unwrap_or_else(|e| e.into_inner());
        st.incidents.retain(|k, _| conds.iter().any(|c| &c.key == k));
        let mut due = Vec::new();
        for c in conds {
            let i = st.incidents.entry(c.key.clone()).or_insert_with(|| Incident {
                first: now,
                text_key: c.text_key,
                params: c.params.clone(),
                after_s: c.after_s,
                refined: None,
                sent: 0,
                repeat_at: 0.0,
                read: false,
                muted: !enabled,
            });
            i.text_key = c.text_key;
            i.params = c.params.clone();
            i.after_s = c.after_s;
            if i.muted || !enabled {
                continue;
            }
            let (text_key, params) = i.refined.clone().unwrap_or((i.text_key, i.params.clone()));
            if i.sent == 0 && now - i.first >= i.after_s {
                i.sent = 1;
                i.repeat_at = now + REPEAT_AFTER_S;
                due.push(Due { text_key, params, repeat: false });
            } else if i.sent == 1 && !i.read && now >= i.repeat_at {
                i.sent = 2;
                due.push(Due { text_key, params, repeat: true });
            }
        }
        due
    }

    /// A more exact reason for an incident that exists (an event said why).
    pub fn refine(&self, key: &str, text_key: &'static str, params: Vec<(String, String)>) {
        if let Some(i) = self.state.lock().unwrap_or_else(|e| e.into_inner()).incidents.get_mut(key) {
            i.refined = Some((text_key, params));
        }
    }

    /// The words of an alert: the box's name, then the keyed message.
    pub fn compose(&self, d: &Due, box_name: &str) -> Alert {
        let name = skyctl_core::clean_text(box_name, NAME_LIMIT);
        let mut params: Vec<(&str, String)> = d.params.iter().map(|(k, v)| (k.as_str(), v.clone())).collect();
        params.push(("box", name.clone()));
        let title = crate::msg::render(if d.repeat { "alert.title_repeat" } else { "alert.title" }, &[("box", name)]);
        Alert {
            title: skyctl_core::clean_text(&title, TITLE_LIMIT),
            message: skyctl_core::clean_text(&crate::msg::render(d.text_key, &params), MESSAGE_LIMIT),
            priority: if d.repeat { 5 } else { 4 },
            tags: vec!["warning"],
        }
    }

    /// Sends one alert, three tries, off the async threads; records the result. A failure is returned, never raised.
    pub async fn deliver(self: &Arc<Self>, alert: Alert, kind: &'static str, retry_wait: Duration) -> Result<(), String> {
        let mut last_err = String::new();
        for attempt in 0..TRIES {
            let (me, cfg, a) = (self.clone(), self.config(), alert.clone());
            let r = tokio::task::spawn_blocking(move || me.sender.send(&cfg, &a)).await.unwrap_or_else(|_| Err("send_stopped".into()));
            match r {
                Ok(()) => {
                    self.record(kind, None);
                    return Ok(());
                }
                Err(e) => last_err = e,
            }
            if attempt + 1 < TRIES {
                tokio::time::sleep(retry_wait).await;
            }
        }
        self.record(kind, Some(last_err.clone()));
        Err(last_err)
    }

    fn record(&self, kind: &'static str, error: Option<String>) {
        self.state.lock().unwrap_or_else(|e| e.into_inner()).last = Some(Last { unix: crate::night::unix_now(), ok: error.is_none(), kind, error });
    }
}

// ---- what the person typed ------------------------------------------------------------------------------------------------------------

/// A refusal of an update: `error.notify.invalid` naming the field.
#[derive(Debug, PartialEq)]
pub struct Refusal {
    pub key: &'static str,
    pub field: String,
}

impl Refusal {
    fn invalid(field: &str) -> Refusal {
        Refusal { key: "error.notify.invalid", field: field.chars().take(40).collect() }
    }
}

fn new_topic_name() -> String {
    new_topic()
}

/// `(host[:port], https)` of a server URL that passed [`validate_server`].
fn host_of(url: &str) -> (String, bool) {
    let (secure, rest) = match url.strip_prefix("https://") {
        Some(r) => (true, r),
        None => (false, url.strip_prefix("http://").unwrap_or(url)),
    };
    (rest.trim_end_matches('/').to_string(), secure)
}

/// A server URL: `https://host[:port]`, or `http://` only for a machine of the person's own network (a loopback address, a name with no dot or ending in
/// `.local`, a private IPv4 address). No user name, no path, no query. Returns it without a trailing slash.
pub fn validate_server(raw: &str) -> Option<String> {
    let s = raw.trim().trim_end_matches('/');
    if s.len() > 200 || s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return None;
    }
    let (https, rest) = match s.strip_prefix("https://") {
        Some(r) => (true, r),
        None => (false, s.strip_prefix("http://")?),
    };
    if rest.is_empty() || rest.contains(['/', '?', '#', '@', '\\', '"']) {
        return None;
    }
    let (host, port) = match rest.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => (h, Some(p)),
        Some(_) => return None,
        None => (rest, None),
    };
    if let Some(p) = port {
        if p.parse::<u16>().ok().filter(|p| *p > 0).is_none() {
            return None;
        }
    }
    if host.is_empty() || !host.chars().all(|c| c.is_ascii_alphanumeric() || c == '.' || c == '-') || host.starts_with(['.', '-']) || host.ends_with(['.', '-']) {
        return None;
    }
    if !https && !is_local_host(host) {
        return None;
    }
    Some(s.to_string())
}

fn is_local_host(h: &str) -> bool {
    let h = h.to_ascii_lowercase();
    if h == "localhost" || h.ends_with(".local") || !h.contains('.') {
        return true;
    }
    let parts: Vec<u8> = h.split('.').filter_map(|p| p.parse().ok()).collect();
    parts.len() == 4 && (parts[0] == 127 || parts[0] == 10 || (parts[0] == 192 && parts[1] == 168) || (parts[0] == 172 && (16..=31).contains(&parts[1])))
}

/// An access token: printable ASCII, no spaces, 1 to 200 characters.
fn validate_token(s: &str) -> Option<String> {
    let t = s.trim();
    (!t.is_empty() && t.len() <= 200 && t.chars().all(|c| c.is_ascii_graphic())).then(|| t.to_string())
}

// ---- what needs the person ------------------------------------------------------------------------------------------------------------

/// The situations that hold in this status. Pure.
pub fn conditions(s: &crate::status::Status) -> Vec<Cond> {
    let mut v = Vec::new();
    if let Some(r) = s.run_recovery.as_ref().filter(|r| r.phase == "waiting_for_resume") {
        v.push(Cond { key: format!("run_wait:{}", r.run_id), text_key: "alert.run_waiting", params: vec![], after_s: 0.0 });
    }
    if let Some(h) = s.flip_help.as_ref() {
        let text_key = match h.reason {
            "search_failed" => "alert.flip.search_failed",
            "paused_by_user" => "alert.flip.paused_by_user",
            "not_turned_over" => "alert.flip.not_turned_over",
            "link_lost" => "alert.flip.link_lost",
            "cloud_wait" => "alert.flip.cloud_wait",
            _ => "alert.flip.other",
        };
        v.push(Cond { key: "flip".into(), text_key, params: vec![], after_s: 0.0 });
    }
    if let Some(p) = s.plan_run.as_ref() {
        let id = p.run_id.clone().unwrap_or_default();
        if p.state == "holding" {
            v.push(Cond { key: format!("run_no_stars:{id}"), text_key: "alert.run_no_stars", params: vec![], after_s: 0.0 });
        }
        if p.hfr_rise.is_some() && !matches!(p.state, "done" | "ended" | "stopped" | "failed") {
            v.push(Cond { key: format!("run_hfr:{id}"), text_key: "alert.run_hfr", params: vec![], after_s: 0.0 });
        }
        if p.state == "failed" {
            v.push(Cond { key: format!("run_failed:{id}"), text_key: "alert.run_failed", params: vec![], after_s: 0.0 });
        } else if !matches!(p.state, "done" | "ended" | "stopped") && s.mount.as_ref().is_some_and(|m| !m.link_up) {
            v.push(Cond { key: format!("mount_lost:{id}"), text_key: "alert.mount_lost", params: vec![], after_s: MOUNT_LOST_AFTER_S });
        }
    }
    v
}

/// The message of why the box did not go back to the plan (`run_preauth_refused`'s word).
pub fn refusal_key(why: &str) -> &'static str {
    match why {
        "too_many_recoveries" => "alert.refused.too_many_recoveries",
        "clock_doubtful" => "alert.refused.clock_doubtful",
        "mount_not_answering" => "alert.refused.mount_not_answering",
        "mount_moving" => "alert.refused.mount_moving",
        "mount_lost_its_position" => "alert.refused.mount_lost_its_position",
        "no_solve" => "alert.refused.no_solve",
        "solve_disagrees" => "alert.refused.solve_disagrees",
        "too_close_to_sun" => "alert.refused.too_close_to_sun",
        "too_low" => "alert.refused.too_low",
        "slew_too_long" => "alert.refused.slew_too_long",
        _ => "alert.refused.other",
    }
}

/// Reads the event journal for what refines an incident: the box's refusal to go back to the plan names the run.
fn refine_from(n: &Notify, ev: &Value) {
    if ev["event"] == "run_preauth_refused" {
        let (run, why) = (ev["detail"]["run"].as_str().unwrap_or(""), ev["detail"]["why"].as_str().unwrap_or(""));
        n.refine(&format!("run_wait:{run}"), refusal_key(why), vec![]);
    }
}

/// One turn of the watcher: what is due now, sent. Returns how many alerts were sent (for the tests).
pub async fn turn(n: &Arc<Notify>, status: &crate::status::Status, events: &[Value], box_name: &str, journal: &crate::journal::Journal, retry_wait: Duration) -> usize {
    let due = n.observe(crate::night::unix_now(), &conditions(status));
    for e in events {
        refine_from(n, e);
    }
    let mut sent = 0;
    for d in due {
        let alert = n.compose(&d, box_name);
        match n.deliver(alert, "alert", retry_wait).await {
            Ok(()) => sent += 1,
            Err(code) => {
                journal.append(json!({ "t": chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Millis, true), "event": "notify_failed", "detail": { "code": code, "repeat": d.repeat } }));
            }
        }
    }
    sent
}

/// The watcher: reads the status and the journal and sends what is due. It holds no handle to the engine, so it never keeps it alive.
pub fn watch(n: Arc<Notify>, status: tokio::sync::watch::Receiver<crate::status::Status>, journal: Arc<crate::journal::Journal>, config_file: PathBuf, night: Arc<crate::night::Night>) {
    tokio::spawn(async move {
        let mut seen = journal.head();
        loop {
            tokio::time::sleep(WATCH_EVERY).await;
            let mut s = status.borrow().clone();
            // what the run says lives in the HTTP side's runners, not in the engine's status
            crate::night::stamp(&mut s, &night);
            let page = journal.since(seen, 200);
            seen = page.head;
            let name = crate::boxinfo::effective_name(&crate::boxinfo::load(&config_file), journal.box_id());
            turn(&n, &s, &page.events, &name, &journal, Duration::from_secs(5)).await;
            if status.has_changed().is_err() {
                break;
            }
        }
    });
}

// ---- the routes -----------------------------------------------------------------------------------------------------------------------

use crate::access_http::{deny, no_store, Conn, Principal};
use crate::api::AppState;
use axum::extract::{Extension, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::Json;

fn refuse(r: Refusal) -> Response {
    let status = if r.key == "error.notify.cannot_save" { StatusCode::INTERNAL_SERVER_ERROR } else { StatusCode::BAD_REQUEST };
    deny(status, r.key, &[("field", r.field)])
}

/// `GET /api/notify` (Admin only: the topic is the secret).
pub async fn get(State(st): State<AppState>) -> Response {
    no_store(Json(st.opts.notify.view()).into_response())
}

/// `PUT /api/notify` `{enabled?, server?, token?, new_topic?}` (tag `security`, audited, no values in the record).
pub async fn put(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>, body: Result<Json<Value>, axum::extract::rejection::JsonRejection>) -> Response {
    let Ok(Json(b)) = body else { return refuse(Refusal::invalid("body")) };
    match st.opts.notify.update(&b) {
        Ok(changed) => {
            st.access.record("security.notify_changed", who.actor().as_ref(), Some(&conn.address), changed);
            no_store(Json(st.opts.notify.view()).into_response())
        }
        Err(r) => refuse(r),
    }
}

/// `POST /api/notify/test` (tag `security`): sends a test alert now, whether or not alerts are on, and answers how it went.
pub async fn test(State(st): State<AppState>, Extension(conn): Extension<Conn>, Extension(who): Extension<Principal>) -> Response {
    let n = st.opts.notify.clone();
    let name = crate::boxinfo::effective_name(&crate::boxinfo::load(st.storage.config_file()), st.engine.journal.box_id());
    let clean = skyctl_core::clean_text(&name, NAME_LIMIT);
    let alert = Alert {
        title: skyctl_core::clean_text(&crate::msg::render("alert.title_test", &[("box", clean.clone())]), TITLE_LIMIT),
        message: skyctl_core::clean_text(&crate::msg::render("alert.test", &[("box", clean)]), MESSAGE_LIMIT),
        priority: 3,
        tags: vec!["white_check_mark"],
    };
    let r = n.deliver(alert, "test", Duration::from_secs(1)).await;
    st.access.record("security.notify_tested", who.actor().as_ref(), Some(&conn.address), json!({ "ok": r.is_ok() }));
    match r {
        Ok(()) => no_store(Json(json!({ "ok": true })).into_response()),
        Err(code) => {
            let mut resp = deny(StatusCode::BAD_GATEWAY, "error.notify.send_failed", &[("code", code)]);
            resp.headers_mut().insert(axum::http::header::CACHE_CONTROL, axum::http::HeaderValue::from_static("no-store"));
            resp
        }
    }
}

/// `POST /api/notify/read` (tag `session`): the person has read what waits; the one repeat is not sent.
pub async fn read(State(st): State<AppState>) -> Response {
    Json(json!({ "read": st.opts.notify.mark_read() })).into_response()
}

#[cfg(test)]
mod tests;
