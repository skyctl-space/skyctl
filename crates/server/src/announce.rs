//! Telling the local network that the box is here (ADR 0063, setup track P6.S1.7).
//!
//! The box announces `_skyctl._tcp` and `_http._tcp` through avahi's D-Bus interface (`org.freedesktop.Avahi`, an `EntryGroup`), with a TXT record
//! of the box id, its name, the version and more, never the site, a serial number or an address. Where avahi is not there (a container, a machine
//! without it) the server logs ONE line and carries on, and looks again now and then: it never fails to start because of it. When the name, the
//! host name or the port changes, `update` publishes again. The in-process `mdns-sd` fallback of the plan is NOT built (a new dependency for a
//! case a Pi image does not have: avahi ships with Raspberry Pi OS).
//!
//! Everything that talks to the system sits behind `Publisher`, so the announcer is tested with a fake. Not yet run on a real Pi.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
use tokio::sync::watch;

/// What the announcement says. Nothing in it identifies a place: no site, no serial number, no address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Info {
    pub box_id: String,
    /// The box's name (the DNS-SD instance name, at most 63 bytes when published).
    pub name: String,
    pub version: String,
    pub mode: String,
    pub setup: String,
    pub auth: String,
    /// The port a person types: 80 when the box holds it, else 8080.
    pub port: u16,
    /// The host name at the time (a change makes the announcer publish again and read the name avahi holds).
    pub hostname: String,
}

/// The TXT record, one `key=value` per entry (RFC 6763): `txtvers=1 id name ver api mode setup auth path=/`.
pub fn txt(i: &Info) -> Vec<String> {
    vec![
        "txtvers=1".to_string(),
        format!("id={}", i.box_id),
        format!("name={}", i.name),
        format!("ver={}", i.version),
        "api=1".to_string(),
        format!("mode={}", i.mode),
        format!("setup={}", i.setup),
        format!("auth={}", i.auth),
        "path=/".to_string(),
    ]
}

/// The instance name: the box's name cut to 63 bytes at a character boundary; the box id when the name is empty.
pub fn instance_name(i: &Info) -> String {
    let n = i.name.trim();
    let n = if n.is_empty() { i.box_id.as_str() } else { n };
    let mut out = String::new();
    for c in n.chars() {
        if out.len() + c.len_utf8() > 63 {
            break;
        }
        out.push(c);
    }
    out
}

/// The two service types the box announces.
pub const SERVICE_TYPES: [&str; 2] = ["_skyctl._tcp", "_http._tcp"];

/// The system's multicast DNS responder, as the announcer needs it.
pub trait Publisher: Send + Sync {
    /// Is there a responder to talk to (avahi's bus name has an owner)?
    fn available(&self) -> bool;
    /// Publishes (or replaces) the services; returns the host name the responder holds (`astropi.local`, `astropi-2.local` after a conflict).
    fn publish(&self, info: &Info) -> Result<String, String>;
    /// Is what `publish` made still there (the responder did not restart)?
    fn still_published(&self) -> bool;
    /// The host name the responder holds now.
    fn mdns_name(&self) -> Option<String>;
}

/// The announcer: a task that keeps the services published and follows `update`.
pub struct Announcer {
    tx: watch::Sender<Info>,
    held: Arc<Mutex<Option<String>>>,
}

impl Announcer {
    /// Starts the task. `retry` is how often it looks again (the responder absent or restarted, a publish refused).
    pub fn spawn(publisher: Arc<dyn Publisher>, info: Info, retry: Duration) -> Announcer {
        let (tx, mut rx) = watch::channel(info);
        let held: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let held2 = held.clone();
        tokio::spawn(async move {
            let mut said_absent = false;
            let mut published: Option<Info> = None;
            loop {
                let want = rx.borrow_and_update().clone();
                let p = publisher.clone();
                let seen = published.clone();
                let w = want.clone();
                // one blocking step: look, and publish when something is to be done
                let step = tokio::task::spawn_blocking(move || {
                    if !p.available() {
                        return Step::Absent;
                    }
                    if seen.as_ref() == Some(&w) && p.still_published() {
                        return Step::Held(p.mdns_name());
                    }
                    match p.publish(&w) {
                        Ok(name) => Step::Published(name),
                        Err(e) => Step::Refused(e),
                    }
                })
                .await
                .unwrap_or_else(|e| Step::Refused(e.to_string()));
                match step {
                    Step::Absent => {
                        if !said_absent {
                            log::info!("announce: avahi is not running: the computer is not announced on the network (it still answers at its address); will look again");
                            said_absent = true;
                        }
                        published = None;
                        *held2.lock().unwrap() = None;
                    }
                    Step::Held(name) => *held2.lock().unwrap() = name,
                    Step::Published(name) => {
                        if said_absent {
                            log::info!("announce: avahi is there now");
                            said_absent = false;
                        }
                        log::info!("announce: {} on port {} as {name}", SERVICE_TYPES.join(" and "), want.port);
                        *held2.lock().unwrap() = Some(name);
                        published = Some(want);
                    }
                    Step::Refused(e) => {
                        log::warn!("announce: could not publish: {e}");
                        published = None;
                    }
                }
                tokio::select! {
                    r = rx.changed() => { if r.is_err() { return; } }
                    _ = tokio::time::sleep(retry) => {}
                }
            }
        });
        Announcer { tx, held }
    }

    /// Publishes again with this information (nothing happens when it is what is published).
    pub fn update(&self, info: Info) {
        self.tx.send_if_modified(|cur| {
            if *cur != info {
                *cur = info;
                true
            } else {
                false
            }
        });
    }

    /// The information as it stands now.
    pub fn info(&self) -> Info {
        self.tx.borrow().clone()
    }

    /// The name avahi holds (`astropi-2.local` after a conflict), when the box is announced.
    pub fn mdns_name(&self) -> Option<String> {
        self.held.lock().unwrap().clone()
    }
}

enum Step {
    Absent,
    Held(Option<String>),
    Published(String),
    Refused(String),
}

static GLOBAL: OnceLock<Announcer> = OnceLock::new();

/// Starts the announcer for the process (once).
pub fn start(publisher: Arc<dyn Publisher>, info: Info) {
    let _ = GLOBAL.set(Announcer::spawn(publisher, info, Duration::from_secs(30)));
}

/// The process's announcer, when it was started.
pub fn global() -> Option<&'static Announcer> {
    GLOBAL.get()
}

/// Changes what the process announces (nothing before `start`).
pub fn update_with(f: impl FnOnce(&mut Info)) {
    if let Some(a) = global() {
        let mut i = a.info();
        f(&mut i);
        a.update(i);
    }
}

/// The name avahi holds, for `status.box.mdns_name` and the page.
pub fn mdns_name() -> Option<String> {
    global().and_then(Announcer::mdns_name)
}

// ---- avahi over D-Bus -----------------------------------------------------------------------------------------------------------------

const AVAHI: &str = "org.freedesktop.Avahi";

/// The real thing: avahi-daemon on the system bus.
#[derive(Default)]
pub struct Avahi {
    state: Mutex<Option<Held>>,
}

struct Held {
    conn: zbus::blocking::Connection,
    group: zbus::zvariant::OwnedObjectPath,
    owner: String,
}

fn proxy<'a>(c: &'a zbus::blocking::Connection, path: &'a str, iface: &'a str) -> Result<zbus::blocking::Proxy<'a>, String> {
    zbus::blocking::Proxy::new(c, AVAHI, path, iface).map_err(|e| e.to_string())
}

fn owner_of(c: &zbus::blocking::Connection) -> Option<String> {
    let dbus = zbus::blocking::fdo::DBusProxy::new(c).ok()?;
    let name: zbus::names::BusName = AVAHI.try_into().ok()?;
    dbus.get_name_owner(name).ok().map(|o| o.to_string())
}

impl Avahi {
    fn fqdn(c: &zbus::blocking::Connection) -> Result<String, String> {
        proxy(c, "/", "org.freedesktop.Avahi.Server")?.call("GetHostNameFqdn", &()).map_err(|e| e.to_string())
    }
}

impl Publisher for Avahi {
    fn available(&self) -> bool {
        // Windows has no avahi and no system bus: asking would only fail ("unable to open shared memory")
        !cfg!(any(windows, target_os = "macos")) && zbus::blocking::Connection::system().ok().and_then(|c| owner_of(&c)).is_some()
    }

    fn publish(&self, info: &Info) -> Result<String, String> {
        let mut st = self.state.lock().unwrap();
        let conn = match st.take() {
            Some(h) => {
                // the old entries go before the new ones are added (a name or a port that changed must not stay)
                if let Ok(g) = proxy(&h.conn, h.group.as_str(), "org.freedesktop.Avahi.EntryGroup") {
                    let _ = g.call::<_, _, ()>("Reset", &());
                    let _ = g.call::<_, _, ()>("Free", &());
                }
                h.conn
            }
            None => zbus::blocking::Connection::system().map_err(|e| e.to_string())?,
        };
        let owner = owner_of(&conn).ok_or("avahi's bus name has no owner")?;
        let group: zbus::zvariant::OwnedObjectPath = {
            let server = proxy(&conn, "/", "org.freedesktop.Avahi.Server")?;
            server.call("EntryGroupNew", &()).map_err(|e| e.to_string())?
        };
        {
            let g = proxy(&conn, group.as_str(), "org.freedesktop.Avahi.EntryGroup")?;
            let records: Vec<Vec<u8>> = txt(info).into_iter().map(String::into_bytes).collect();
            let name = instance_name(info);
            for ty in SERVICE_TYPES {
                // interface and protocol unspecified (-1), no flags, the default domain and host
                g.call::<_, _, ()>("AddService", &(-1i32, -1i32, 0u32, name.as_str(), ty, "", "", info.port, records.clone())).map_err(|e| format!("AddService {ty}: {e}"))?;
            }
            g.call::<_, _, ()>("Commit", &()).map_err(|e| format!("Commit: {e}"))?;
        }
        let held = Self::fqdn(&conn)?;
        *st = Some(Held { conn, group, owner });
        Ok(held)
    }

    fn still_published(&self) -> bool {
        let st = self.state.lock().unwrap();
        match st.as_ref() {
            Some(h) => owner_of(&h.conn).as_deref() == Some(h.owner.as_str()),
            None => false,
        }
    }

    fn mdns_name(&self) -> Option<String> {
        let st = self.state.lock().unwrap();
        st.as_ref().and_then(|h| Self::fqdn(&h.conn).ok())
    }
}

#[cfg(test)]
pub mod fake {
    use super::*;

    /// A responder that records what it was told.
    #[derive(Default)]
    pub struct FakePublisher {
        pub present: Mutex<bool>,
        pub published: Mutex<Vec<Info>>,
        pub restarted: Mutex<bool>,
        pub fail: Mutex<bool>,
    }

    impl Publisher for FakePublisher {
        fn available(&self) -> bool {
            *self.present.lock().unwrap()
        }
        fn publish(&self, info: &Info) -> Result<String, String> {
            if *self.fail.lock().unwrap() {
                return Err("refused".into());
            }
            *self.restarted.lock().unwrap() = false;
            self.published.lock().unwrap().push(info.clone());
            Ok(format!("{}.local", info.hostname))
        }
        fn still_published(&self) -> bool {
            !*self.restarted.lock().unwrap()
        }
        fn mdns_name(&self) -> Option<String> {
            self.published.lock().unwrap().last().map(|i| format!("{}.local", i.hostname))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::fake::FakePublisher;
    use super::*;

    fn info() -> Info {
        Info {
            box_id: "b_1a2b3c".into(),
            name: "Garden scope".into(),
            version: "0.26.0".into(),
            mode: "solar".into(),
            setup: "location".into(),
            auth: "open".into(),
            port: 80,
            hostname: "skyctl-1a2b".into(),
        }
    }

    async fn until(what: &str, mut f: impl FnMut() -> bool) {
        let end = std::time::Instant::now() + Duration::from_secs_f64(10.0 * crate::engine::test_slack());
        while !f() {
            assert!(std::time::Instant::now() < end, "waited for: {what}");
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    }

    #[test]
    fn the_txt_record_has_the_agreed_keys_and_no_place() {
        let t = txt(&info());
        assert_eq!(t, ["txtvers=1", "id=b_1a2b3c", "name=Garden scope", "ver=0.26.0", "api=1", "mode=solar", "setup=location", "auth=open", "path=/"]);
        assert!(t.iter().all(|e| e.len() < 256), "a TXT entry is at most 255 bytes");
    }

    #[test]
    fn the_instance_name_is_cut_at_a_character_and_never_empty() {
        let mut i = info();
        i.name = "é".repeat(60);
        let n = instance_name(&i);
        assert!(n.len() <= 63 && n.chars().all(|c| c == 'é'));
        i.name = "  ".into();
        assert_eq!(instance_name(&i), "b_1a2b3c");
    }

    #[tokio::test]
    async fn it_waits_for_avahi_then_publishes_and_follows_a_change() {
        let f = Arc::new(FakePublisher::default());
        let a = Announcer::spawn(f.clone(), info(), Duration::from_millis(20));
        // absent: nothing published, nothing held, no failure
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(f.published.lock().unwrap().is_empty() && a.mdns_name().is_none());
        *f.present.lock().unwrap() = true;
        until("published", || !f.published.lock().unwrap().is_empty()).await;
        until("the held name", || a.mdns_name().as_deref() == Some("skyctl-1a2b.local")).await;
        // a new name is published again; the same information is not
        let mut i2 = info();
        i2.name = "Roof".into();
        i2.hostname = "roof".into();
        a.update(i2.clone());
        until("republished", || f.published.lock().unwrap().last() == Some(&i2)).await;
        until("the new held name", || a.mdns_name().as_deref() == Some("roof.local")).await;
        let n = f.published.lock().unwrap().len();
        a.update(i2);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(f.published.lock().unwrap().len(), n, "an unchanged announcement is not repeated");
        // avahi restarted: what it held is gone, the announcer publishes again by itself
        *f.restarted.lock().unwrap() = true;
        until("published again after a restart", || f.published.lock().unwrap().len() > n).await;
    }

    #[tokio::test]
    async fn a_refused_publish_is_tried_again_and_never_fatal() {
        let f = Arc::new(FakePublisher::default());
        *f.present.lock().unwrap() = true;
        *f.fail.lock().unwrap() = true;
        let a = Announcer::spawn(f.clone(), info(), Duration::from_millis(20));
        tokio::time::sleep(Duration::from_millis(80)).await;
        assert!(a.mdns_name().is_none());
        *f.fail.lock().unwrap() = false;
        until("published after the failures", || a.mdns_name().is_some()).await;
    }
}
