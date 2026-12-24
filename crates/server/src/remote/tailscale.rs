//! Talking to the `tailscale` command (ADR 0069): `tailscale status --json`, `tailscale serve status --json` and `tailscale whois --json <ip>`.
//!
//! The binary is found on `PATH` (the `PATH` the caller gives, so a test points it at a folder with a fake one); no binary is "not installed". Every
//! call has a time limit and its output is read as JSON by the functions below, which take TEXT, so the recorded outputs in the tests need no
//! process. Nothing here changes anything: it never runs `up`, `login`, `serve`, `funnel` or `logout` (that is the install helper's job, S3.3).
//!
//! Reading is tolerant (a key missing or of another type is "unknown", never a panic): the output of `tailscale` is Tailscale's, and it changes.

use serde::Serialize;
use serde_json::Value;
use std::ffi::OsString;
use std::io::Read as _;
use std::net::IpAddr;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// How long one `tailscale` call may take before it is killed (a stuck `tailscaled` must not hold a request or the watcher).
pub const CALL_TIMEOUT: Duration = Duration::from_secs(5);
/// What `tailscale whois` says for a node that has no user: the login of a device that carries tags.
pub const TAGGED_LOGIN: &str = "tagged-devices";

#[derive(Debug)]
pub enum RunError {
    NotInstalled,
    TimedOut,
    /// The command ran and failed: its exit code (None when a signal ended it) and the first line of what it said.
    Failed(Option<i32>, String),
    Io(String),
}

impl std::fmt::Display for RunError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RunError::NotInstalled => write!(f, "tailscale is not installed"),
            RunError::TimedOut => write!(f, "tailscale did not answer in {} s", CALL_TIMEOUT.as_secs()),
            RunError::Failed(c, m) => write!(f, "tailscale failed{}: {m}", c.map(|c| format!(" ({c})")).unwrap_or_default()),
            RunError::Io(e) => write!(f, "tailscale could not be run: {e}"),
        }
    }
}

/// The `tailscale` command of this machine.
#[derive(Clone, Debug)]
pub struct Tailscale {
    /// The `PATH` to search (the process's own in production).
    path_var: Option<OsString>,
}

impl Tailscale {
    pub fn new(path_var: Option<OsString>) -> Tailscale {
        Tailscale { path_var }
    }

    /// The `tailscale` of the process's own `PATH`.
    pub fn from_env() -> Tailscale {
        Tailscale::new(std::env::var_os("PATH"))
    }

    /// The first executable file called `tailscale` in the folders of the path.
    pub fn binary(&self) -> Option<PathBuf> {
        let p = self.path_var.as_ref()?;
        std::env::split_paths(p).map(|d| d.join("tailscale")).find(|f| is_executable(f))
    }

    pub fn installed(&self) -> bool {
        self.binary().is_some()
    }

    /// Runs `tailscale <args>` and returns what it printed. Blocking (at most [`CALL_TIMEOUT`]): call it off the async threads.
    pub fn run(&self, args: &[&str]) -> Result<String, RunError> {
        let bin = self.binary().ok_or(RunError::NotInstalled)?;
        let mut tries = 0;
        let mut child = loop {
            let spawned = Command::new(&bin).args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn();
            match spawned {
                Ok(c) => break c,
                // "text file busy": a file that another thread of this process has only just written (a test's fake command, a package being updated)
                Err(e) if e.raw_os_error() == Some(26) && tries < 20 => {
                    tries += 1;
                    std::thread::sleep(Duration::from_millis(25));
                }
                Err(e) => return Err(RunError::Io(e.to_string())),
            }
        };
        // the pipes are read on threads so that a chatty command can never fill them and stall
        let out = child.stdout.take();
        let err = child.stderr.take();
        let t_out = std::thread::spawn(move || read_all(out));
        let t_err = std::thread::spawn(move || read_all(err));
        let start = Instant::now();
        let status = loop {
            match child.try_wait() {
                Ok(Some(s)) => break s,
                Ok(None) if start.elapsed() >= CALL_TIMEOUT => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(RunError::TimedOut);
                }
                Ok(None) => std::thread::sleep(Duration::from_millis(10)),
                Err(e) => return Err(RunError::Io(e.to_string())),
            }
        };
        let (stdout, stderr) = (t_out.join().unwrap_or_default(), t_err.join().unwrap_or_default());
        if status.success() {
            Ok(stdout)
        } else {
            let said = if stderr.trim().is_empty() { stdout } else { stderr };
            Err(RunError::Failed(status.code(), said.lines().next().unwrap_or("").chars().take(200).collect()))
        }
    }

    pub fn status_json(&self) -> Result<String, RunError> {
        self.run(&["status", "--json"])
    }

    pub fn serve_status_json(&self) -> Result<String, RunError> {
        self.run(&["serve", "status", "--json"])
    }

    pub fn whois_json(&self, ip: IpAddr) -> Result<String, RunError> {
        self.run(&["whois", "--json", &ip.to_string()])
    }
}

fn read_all<R: std::io::Read>(r: Option<R>) -> String {
    let mut buf = vec![];
    if let Some(mut r) = r {
        let _ = r.by_ref().take(1 << 20).read_to_end(&mut buf);
        // drain what is left so the child never blocks on a full pipe
        let _ = std::io::copy(&mut r, &mut std::io::sink());
    }
    String::from_utf8_lossy(&buf).to_string()
}

#[cfg(not(unix))]
fn is_executable(_p: &std::path::Path) -> bool {
    false
}

#[cfg(unix)]
fn is_executable(p: &std::path::Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    p.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

// ------------------------------------------------------------------------------------------------------------------------------ what `status` says

/// The states of the backend that the page tells apart (`BackendState` of `tailscale status --json`, as a snake-case word).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    NotInstalled,
    NeedsLogin,
    NeedsMachineAuth,
    Stopped,
    Starting,
    Running,
    NoState,
    /// A state this version does not know, or the daemon did not answer.
    Unknown,
}

/// The facts of `tailscale status --json` that SkyCtl uses.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Tailnet {
    pub state: State,
    /// The box's name in the tailnet, without the final dot (`name.tailnet.ts.net`).
    pub dns_name: Option<String>,
    /// The box's own tailnet addresses.
    pub ips: Vec<String>,
    /// The tailnet has HTTPS certificates on (`CertDomains` is not empty).
    pub https: bool,
    /// The names a certificate can be had for (`CertDomains`).
    pub cert_domains: Vec<String>,
    /// When the box's key expires (RFC 3339), if it does.
    pub key_expiry: Option<String>,
    /// The login that owns the box in the tailnet (`None` for a box that carries tags).
    pub login: Option<String>,
    /// The page that signs the box in, while it needs it.
    pub auth_url: Option<String>,
}

impl Tailnet {
    pub fn not_installed() -> Tailnet {
        Tailnet::empty(State::NotInstalled)
    }

    pub fn empty(state: State) -> Tailnet {
        Tailnet { state, dns_name: None, ips: vec![], https: false, cert_domains: vec![], key_expiry: None, login: None, auth_url: None }
    }

    /// The name a certificate is issued for, and so the one that goes into the public certificate logs: Tailscale's own name for the machine
    /// (`<machine name>.<tailnet>.ts.net`). It comes from `Self.DNSName`, never from the box's Name field, which is only a label (#734).
    #[allow(dead_code)] // the page reads `dns_name` from the status; this names the rule and is pinned by a test
    pub fn published_name(&self) -> Option<&str> {
        self.dns_name.as_deref()
    }

    /// Every name the box answers to on the tailnet: its MagicDNS name and the names of its certificates (lower case, no final dot).
    pub fn host_names(&self) -> Vec<String> {
        let mut v: Vec<String> = self.dns_name.iter().cloned().chain(self.cert_domains.iter().cloned()).collect();
        v.sort();
        v.dedup();
        v
    }
}

fn clean_name(s: &str) -> Option<String> {
    let n = s.trim().trim_end_matches('.').to_ascii_lowercase();
    (!n.is_empty() && n.len() <= 253 && !n.contains(char::is_whitespace)).then_some(n)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array().map(|a| a.iter().filter_map(|x| x.as_str().map(str::to_string)).collect()).unwrap_or_default()
}

/// A login that a person could have (not the placeholder of tagged devices, no control characters or spaces, not empty), in lower case.
pub fn plausible_login(s: &str) -> Option<String> {
    let l = s.trim().to_ascii_lowercase();
    (!l.is_empty() && l.len() <= 254 && l != TAGGED_LOGIN && !l.chars().any(|c| c.is_control() || c.is_whitespace())).then_some(l)
}

pub fn parse_state(word: &str) -> State {
    match word {
        "NeedsLogin" => State::NeedsLogin,
        "NeedsMachineAuth" => State::NeedsMachineAuth,
        "Stopped" => State::Stopped,
        "Starting" => State::Starting,
        "Running" => State::Running,
        "NoState" => State::NoState,
        _ => State::Unknown,
    }
}

/// Reads `tailscale status --json`.
pub fn parse_status(text: &str) -> Result<Tailnet, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("tailscale status is not JSON: {e}"))?;
    let state = v["BackendState"].as_str().map_or(State::Unknown, parse_state);
    let me = &v["Self"];
    let dns_name = me["DNSName"].as_str().and_then(clean_name);
    let mut ips = strings(&v["TailscaleIPs"]);
    if ips.is_empty() {
        ips = strings(&me["TailscaleIPs"]);
    }
    let cert_domains: Vec<String> = strings(&v["CertDomains"]).iter().filter_map(|s| clean_name(s)).collect();
    // a key that does not expire is written as a null, or as the year 1
    let key_expiry = me["KeyExpiry"].as_str().filter(|s| !s.is_empty() && !s.starts_with("0001-")).map(str::to_string);
    let login = me["UserID"].as_i64().and_then(|id| v["User"][id.to_string()]["LoginName"].as_str().and_then(plausible_login));
    let auth_url = v["AuthURL"].as_str().filter(|u| u.starts_with("https://")).map(str::to_string);
    Ok(Tailnet { state, dns_name, ips, https: !cert_domains.is_empty(), cert_domains, key_expiry, login, auth_url })
}

/// Reads `tailscale serve status --json`: is `target_port` on 127.0.0.1 served, and is any funnel on? An empty answer (nothing is served) is
/// `{}` or nothing at all.
pub fn parse_serve(text: &str, target_port: u16) -> Result<(bool, bool), String> {
    if text.trim().is_empty() {
        return Ok((false, false));
    }
    let v: Value = serde_json::from_str(text).map_err(|e| format!("tailscale serve status is not JSON: {e}"))?;
    let needle_a = format!("127.0.0.1:{target_port}");
    let needle_b = format!("localhost:{target_port}");
    let mut serving = false;
    if let Some(web) = v["Web"].as_object() {
        for site in web.values() {
            if let Some(handlers) = site["Handlers"].as_object() {
                for h in handlers.values() {
                    if h["Proxy"].as_str().is_some_and(|p| p.contains(&needle_a) || p.contains(&needle_b)) {
                        serving = true;
                    }
                }
            }
        }
    }
    let funnel = v["AllowFunnel"].as_object().is_some_and(|m| m.values().any(|x| x.as_bool() == Some(true)));
    Ok((serving, funnel))
}

// ------------------------------------------------------------------------------------------------------------------------------ what `whois` says

/// Who a tailnet address is.
#[derive(Clone, Debug, PartialEq)]
pub struct Who {
    /// The person's login, or `None` for a device that carries tags (it has no user).
    pub login: Option<String>,
    /// The device's name (without the final dot).
    pub node: Option<String>,
    pub tagged: bool,
}

/// Reads `tailscale whois --json <ip>`; the answer must be about `asked` (one of the node's addresses), or it is refused.
pub fn parse_whois(text: &str, asked: IpAddr) -> Result<Who, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("tailscale whois is not JSON: {e}"))?;
    let node = &v["Node"];
    if !node.is_object() {
        return Err("tailscale whois did not name a device".into());
    }
    let addrs: Vec<IpAddr> = strings(&node["Addresses"]).iter().filter_map(|a| a.split('/').next().and_then(|a| a.parse().ok())).collect();
    if !addrs.contains(&asked) {
        return Err("tailscale whois answered about another address".into());
    }
    let tagged = node["Tags"].as_array().is_some_and(|t| !t.is_empty());
    // a device with tags belongs to no person, whatever its profile says
    let login = if tagged { None } else { v["UserProfile"]["LoginName"].as_str().and_then(plausible_login) };
    Ok(Who { login, node: node["Name"].as_str().and_then(clean_name), tagged })
}

/// An address of the tailnet's range: 100.64.0.0/10 (also carrier-grade NAT space, so an address there proves NOTHING by itself) or the
/// tailnet's IPv6 range fd7a:115c:a1e0::/48.
pub fn in_tailnet_range(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            o[0] == 100 && (o[1] & 0xc0) == 0x40
        }
        IpAddr::V6(a) => {
            if let Some(v4) = a.to_ipv4_mapped() {
                return in_tailnet_range(IpAddr::V4(v4));
            }
            let s = a.segments();
            s[0] == 0xfd7a && s[1] == 0x115c && s[2] == 0xa1e0
        }
    }
}

/// The same address with an IPv4-mapped IPv6 address (what a dual-stack socket reports) turned back into IPv4.
pub fn unmap(ip: IpAddr) -> IpAddr {
    match ip {
        IpAddr::V6(a) => a.to_ipv4_mapped().map_or(ip, IpAddr::V4),
        v4 => v4,
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    // Made up from the shape of Tailscale's own output: names, addresses, logins and ids are invented (the 100.64.0.0/10 addresses are the tailnet range).
    pub const RUNNING: &str = r#"{
      "Version": "1.80.0",
      "BackendState": "Running",
      "AuthURL": "",
      "TailscaleIPs": ["100.101.102.103", "fd7a:115c:a1e0::1234:5678"],
      "Self": {"ID": "n1", "UserID": 4242, "HostName": "skyctl-ab12", "DNSName": "skyctl-ab12.tail-example.ts.net.",
               "TailscaleIPs": ["100.101.102.103"], "KeyExpiry": "2027-06-01T10:00:00Z", "Online": true},
      "CertDomains": ["skyctl-ab12.tail-example.ts.net"],
      "MagicDNSSuffix": "tail-example.ts.net",
      "User": {"4242": {"ID": 4242, "LoginName": "alice@example.test", "DisplayName": "Alice"}}
    }"#;
    pub const NEEDS_LOGIN: &str = r#"{"Version":"1.80.0","BackendState":"NeedsLogin","AuthURL":"https://login.example.test/a/abc123","TailscaleIPs":null,"Self":{"ID":"n1","DNSName":"","Online":false},"CertDomains":null,"User":null}"#;
    pub const STOPPED: &str = r#"{"Version":"1.80.0","BackendState":"Stopped","AuthURL":"","TailscaleIPs":null,"Self":{"ID":"n1","UserID":4242,"DNSName":"skyctl-ab12.tail-example.ts.net.","Online":false},"CertDomains":null,"User":{"4242":{"LoginName":"alice@example.test"}}}"#;
    pub const NO_CERTS: &str = r#"{"Version":"1.80.0","BackendState":"Running","TailscaleIPs":["100.101.102.103"],"Self":{"UserID":4242,"DNSName":"skyctl-ab12.tail-example.ts.net.","KeyExpiry":"0001-01-01T00:00:00Z"},"CertDomains":null,"User":{"4242":{"LoginName":"Alice@Example.test"}}}"#;
    pub const WHOIS_ALICE: &str = r#"{"Node":{"ID":7,"Name":"alices-phone.tail-example.ts.net.","Addresses":["100.100.0.7/32","fd7a:115c:a1e0::7/128"],"Tags":null},"UserProfile":{"ID":4242,"LoginName":"alice@example.test","DisplayName":"Alice"},"CapMap":{}}"#;
    pub const WHOIS_TAGGED: &str = r#"{"Node":{"ID":8,"Name":"lab-server.tail-example.ts.net.","Addresses":["100.100.0.8/32"],"Tags":["tag:server"]},"UserProfile":{"ID":1,"LoginName":"tagged-devices","DisplayName":"Tagged Devices"}}"#;
    pub const SERVE_ON: &str = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"skyctl-ab12.tail-example.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8081"}}}}}"#;
    pub const SERVE_FUNNEL: &str = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"skyctl-ab12.tail-example.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8081"}}}},"AllowFunnel":{"skyctl-ab12.tail-example.ts.net:443":true}}"#;
    pub const SERVE_OTHER: &str = r#"{"TCP":{"443":{"HTTPS":true}},"Web":{"skyctl-ab12.tail-example.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:9999"}}}}}"#;

    #[test]
    fn the_published_name_is_tailscales_machine_name_not_the_boxs_label() {
        // the label the person typed in SkyCtl never reaches `tailscale status`; the certificate carries what Tailscale calls the machine
        let t = parse_status(NO_CERTS).unwrap();
        assert_eq!(t.published_name(), Some("skyctl-ab12.tail-example.ts.net"), "lower case, no final dot");
        let shouty = NO_CERTS.replace("skyctl-ab12.tail-example", "Garden-Scope.Tail-Example");
        assert_eq!(parse_status(&shouty).unwrap().published_name(), Some("garden-scope.tail-example.ts.net"));
        assert_eq!(parse_status(NEEDS_LOGIN).unwrap().published_name(), None, "no name before the sign-in");
    }

    #[test]
    fn a_running_node_is_read() {
        let t = parse_status(RUNNING).unwrap();
        assert_eq!(t.state, State::Running);
        assert_eq!(t.dns_name.as_deref(), Some("skyctl-ab12.tail-example.ts.net"));
        assert_eq!(t.ips, vec!["100.101.102.103", "fd7a:115c:a1e0::1234:5678"]);
        assert!(t.https);
        assert_eq!(t.key_expiry.as_deref(), Some("2027-06-01T10:00:00Z"));
        assert_eq!(t.login.as_deref(), Some("alice@example.test"));
        assert_eq!(t.auth_url, None);
        assert_eq!(t.host_names(), vec!["skyctl-ab12.tail-example.ts.net"]);
    }

    #[test]
    fn a_node_that_needs_login_has_the_link_and_nothing_else() {
        let t = parse_status(NEEDS_LOGIN).unwrap();
        assert_eq!(t.state, State::NeedsLogin);
        assert_eq!(t.auth_url.as_deref(), Some("https://login.example.test/a/abc123"));
        assert!(t.ips.is_empty() && t.dns_name.is_none() && !t.https && t.login.is_none());
    }

    #[test]
    fn a_stopped_node_and_a_tailnet_without_certificates() {
        assert_eq!(parse_status(STOPPED).unwrap().state, State::Stopped);
        let t = parse_status(NO_CERTS).unwrap();
        assert!(!t.https && t.cert_domains.is_empty());
        assert_eq!(t.key_expiry, None, "the year 1 is 'never expires'");
        assert_eq!(t.login.as_deref(), Some("alice@example.test"), "logins are lower case");
    }

    #[test]
    fn nonsense_is_an_error_and_an_unknown_state_is_unknown() {
        assert!(parse_status("not json").is_err());
        assert_eq!(parse_status(r#"{"BackendState":"Hibernating"}"#).unwrap().state, State::Unknown);
        assert_eq!(parse_status("{}").unwrap().state, State::Unknown);
        assert!(parse_status(r#"{"AuthURL":"http://plain.example.test/x"}"#).unwrap().auth_url.is_none(), "only an https link is offered");
    }

    #[test]
    fn whois_names_a_person_and_refuses_a_tagged_device_and_a_wrong_address() {
        let ip: IpAddr = "100.100.0.7".parse().unwrap();
        let w = parse_whois(WHOIS_ALICE, ip).unwrap();
        assert_eq!(w.login.as_deref(), Some("alice@example.test"));
        assert_eq!(w.node.as_deref(), Some("alices-phone.tail-example.ts.net"));
        assert!(!w.tagged);
        let t = parse_whois(WHOIS_TAGGED, "100.100.0.8".parse().unwrap()).unwrap();
        assert!(t.tagged && t.login.is_none(), "a tagged device has no user");
        assert!(parse_whois(WHOIS_ALICE, "100.100.0.99".parse().unwrap()).is_err(), "an answer about another address is not an answer");
        assert!(parse_whois("{}", ip).is_err());
    }

    #[test]
    fn the_serve_status_says_whether_the_box_is_served_and_whether_a_funnel_is_on() {
        assert_eq!(parse_serve(SERVE_ON, 8081), Ok((true, false)));
        assert_eq!(parse_serve(SERVE_FUNNEL, 8081), Ok((true, true)));
        assert_eq!(parse_serve(SERVE_OTHER, 8081), Ok((false, false)));
        assert_eq!(parse_serve("", 8081), Ok((false, false)));
        assert_eq!(parse_serve("{}", 8081), Ok((false, false)));
        assert!(parse_serve("<html>", 8081).is_err());
    }

    #[test]
    fn the_tailnet_range_is_not_all_of_carrier_nat_space() {
        for yes in ["100.64.0.1", "100.101.102.103", "100.127.255.254", "fd7a:115c:a1e0::1", "::ffff:100.100.0.1"] {
            assert!(in_tailnet_range(yes.parse().unwrap()), "{yes}");
        }
        for no in ["100.63.255.255", "100.128.0.1", "10.0.0.1", "192.168.1.5", "127.0.0.1", "fd7a:115c:a1e1::1", "2001:db8::1"] {
            assert!(!in_tailnet_range(no.parse().unwrap()), "{no}");
        }
    }

    #[test]
    fn a_login_is_plausible_when_a_person_could_have_it() {
        assert_eq!(plausible_login(" Bob@Example.Test ").as_deref(), Some("bob@example.test"));
        for no in ["", "tagged-devices", "a b@example.test", "x\u{7}@y"] {
            assert!(plausible_login(no).is_none(), "{no:?}");
        }
    }

    #[test]
    fn no_binary_on_the_path_is_not_installed() {
        let t = Tailscale::new(Some(OsString::from("/nonexistent-folder-for-skyctl-tests")));
        assert!(!t.installed());
        assert!(matches!(t.status_json(), Err(RunError::NotInstalled)));
        assert!(!Tailscale::new(None).installed());
    }
}
