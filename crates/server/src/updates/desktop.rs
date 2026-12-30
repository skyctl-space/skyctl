//! The Windows and macOS apps (ADR 0098, decision 11): the shell is the update helper. The list of versions and their release notes come from the GitHub
//! releases of the project that carry this platform's updater file; installing is a request file in `<state>/updates/desktop/` that the shell reads
//! (`desktop/shell/logic/src/updates.rs` is the other half of this protocol); the pin is a file the shell reads before it installs anything.

use super::backend::{Backend, Fail, InstallRequest, Refreshed};
use super::version::Ver;
use crate::remote::helper::Env;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const RELEASES: &str = "https://api.github.com/repos/skyctl-space/skyctl/releases";

pub struct Desktop {
    dir: PathBuf,
    macos: bool,
    env: Env,
    /// `(version, release note)` of the releases that carry this platform's updater file, from the last look
    releases: Mutex<Vec<(Ver, String)>>,
}

/// The releases that carry the platform's updater file, as `(version, body)`: drafts and releases whose tag is not a version are not offered.
pub fn parse_releases(text: &str, macos: bool) -> Vec<(Ver, String)> {
    let Ok(Value::Array(all)) = serde_json::from_str::<Value>(text) else { return Vec::new() };
    let want = if macos { "latest-macos.json" } else { "latest.json" };
    let mut out: Vec<(Ver, String)> = all
        .iter()
        .filter(|r| r["draft"] != true)
        .filter(|r| r["assets"].as_array().is_some_and(|a| a.iter().any(|x| x["name"] == want)))
        .filter_map(|r| {
            let v = Ver::parse(r["tag_name"].as_str()?.strip_prefix('v')?)?;
            Some((v, r["body"].as_str().unwrap_or_default().chars().take(64 * 1024).collect()))
        })
        .collect();
    out.sort_by_key(|x| x.0);
    out.dedup_by_key(|x| x.0);
    out
}

impl Desktop {
    /// The shell's side is there when it has written `shell.json` in the folder (an older shell has not: the page then does not offer to install).
    pub fn detect(state: &std::path::Path, system: &'static str) -> Desktop {
        Desktop { dir: state.join("updates").join("desktop"), macos: system == "macos", env: Env::system(), releases: Mutex::new(Vec::new()) }
    }

    fn read(&self, name: &str, max: u64) -> Option<Value> {
        let p = self.dir.join(name);
        let md = std::fs::symlink_metadata(&p).ok()?;
        if !md.is_file() || md.len() > max {
            return None;
        }
        serde_json::from_str(&std::fs::read_to_string(p).ok()?).ok()
    }

    fn shell_ready(&self) -> bool {
        self.read("shell.json", 4096).is_some_and(|v| v["v"] == 1 && v["updates"] == true)
    }
}

impl Backend for Desktop {
    fn name(&self) -> &'static str {
        "shell"
    }
    fn available(&self) -> bool {
        true
    }
    fn refresh(&self) -> Result<Refreshed, Fail> {
        let mut all: Vec<(Ver, String)> = Vec::new();
        for page in 1..=3 {
            let url = format!("{RELEASES}?per_page=100&page={page}");
            let ran = self.env.run(
                "curl",
                &["--fail", "--silent", "--location", "--proto", "=https", "--max-time", "20", "--max-filesize", "8388608", "-H", "Accept: application/vnd.github+json", &url],
                Duration::from_secs(30),
            );
            if !ran.ok() {
                // 6 no such host, 7 no connection, 28 timed out, 35 TLS, 52 and 56 the line dropped: no internet, which is a normal result
                return match ran.code {
                    Some(6 | 7 | 28 | 35 | 52 | 56) => Ok(Refreshed::Offline),
                    _ if ran.timed_out => Ok(Refreshed::Offline),
                    Some(22) => Err(Fail::new("no_answer", "GitHub refused the list (rate limit?)")),
                    _ => Err(Fail::new("helper_unavailable", "curl could not be run")),
                };
            }
            let got = parse_releases(&ran.out, self.macos);
            let n = serde_json::from_str::<Value>(&ran.out).ok().and_then(|v| v.as_array().map(Vec::len)).unwrap_or(0);
            all.extend(got);
            if n < 100 {
                break;
            }
        }
        all.sort_by_key(|x| x.0);
        all.dedup_by_key(|x| x.0);
        *self.releases.lock().unwrap_or_else(|e| e.into_inner()) = all;
        Ok(Refreshed::Online)
    }
    fn versions(&self) -> Vec<Ver> {
        self.releases.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|r| r.0).collect()
    }
    fn fetch_notes(&self, v: &Ver) -> Option<String> {
        self.releases.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|r| r.0 == *v).map(|r| r.1.clone())
    }
    fn can_install(&self) -> bool {
        self.shell_ready()
    }
    fn install(&self, r: &InstallRequest) -> Result<(), Fail> {
        if !self.shell_ready() {
            return Err(Fail::new("helper_unavailable", "this app has no update support"));
        }
        let mut body = json!({"v": 1, "verb": "install", "id": r.id, "mode": r.mode, "from": r.from, "version": r.version.to_string(), "good": []});
        if let Some(x) = r.restore {
            body["restore"] = json!(x);
        }
        let tmp = self.dir.join("request.json.tmp");
        std::fs::write(&tmp, body.to_string()).and_then(|_| std::fs::rename(&tmp, self.dir.join("request.json"))).map_err(|_| Fail::new("helper_unavailable", "the request folder cannot be written"))?;
        // the shell answers by writing progress for this id: when it does not within a short time, nobody is listening
        let t = Instant::now();
        while t.elapsed() < Duration::from_secs(30) {
            if self.read("progress.json", 64 * 1024).is_some_and(|v| v["id"] == r.id.as_str()) {
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        let _ = std::fs::remove_file(self.dir.join("request.json"));
        Err(Fail::new("no_answer", "the app did not pick the request up"))
    }
    fn pin(&self, on: bool) -> Result<(), Fail> {
        std::fs::create_dir_all(&self.dir).map_err(|_| Fail::new("helper_unavailable", "the update folder cannot be written"))?;
        std::fs::write(self.dir.join("pin.json"), json!({"v": 1, "on": on}).to_string()).map_err(|_| Fail::new("helper_unavailable", "the update folder cannot be written"))
    }
    fn held(&self) -> bool {
        self.read("pin.json", 4096).is_some_and(|v| v["on"] == true)
    }
    fn progress(&self) -> Option<Value> {
        self.read("progress.json", 64 * 1024).filter(|v| v["v"] == 1)
    }
    fn copies(&self) -> Value {
        self.read("copies.json", 4 * 1024 * 1024).unwrap_or(Value::Null)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = r###"[
      {"tag_name":"v1.0.2","draft":false,"body":"## In short\n\nSteadier flip.","assets":[{"name":"latest.json"},{"name":"SkyCtl_1.0.2_x64-setup.exe"}]},
      {"tag_name":"v1.0.1","draft":false,"body":"x","assets":[{"name":"latest-macos.json"}]},
      {"tag_name":"v1.0.0","draft":true,"body":"","assets":[{"name":"latest.json"}]},
      {"tag_name":"driver-zwo-1.2","draft":false,"body":"","assets":[{"name":"latest.json"}]},
      {"tag_name":"v0.37.0","draft":false,"body":"old","assets":[{"name":"latest.json"}]}
    ]"###;

    #[test]
    fn only_releases_with_this_platforms_updater_file_are_offered() {
        let w: Vec<String> = parse_releases(LIST, false).iter().map(|r| r.0.to_string()).collect();
        assert_eq!(w, ["0.37.0", "1.0.2"]);
        let m: Vec<String> = parse_releases(LIST, true).iter().map(|r| r.0.to_string()).collect();
        assert_eq!(m, ["1.0.1"]);
        assert_eq!(parse_releases(LIST, false)[1].1, "## In short\n\nSteadier flip.");
        assert!(parse_releases("not json", false).is_empty());
    }

    #[test]
    fn the_shell_is_found_by_its_file_and_the_pin_and_the_request_are_files() {
        let d = std::env::temp_dir().join(format!("skyctl-desktop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let b = Desktop::detect(&d, "windows");
        assert!(!b.can_install(), "no shell.json: an older app");
        std::fs::create_dir_all(d.join("updates/desktop")).unwrap();
        std::fs::write(d.join("updates/desktop/shell.json"), r#"{"v":1,"updates":true}"#).unwrap();
        assert!(b.can_install());
        assert!(!b.held());
        b.pin(true).unwrap();
        assert!(b.held());
        b.pin(false).unwrap();
        assert!(!b.held());
        // nobody answers a request: it is withdrawn and the page is told
        let r = InstallRequest { id: "u-1".into(), mode: "update", from: "1.0.1".into(), version: Ver::parse("1.0.2").unwrap(), restore: None, good: vec![] };
        let t = std::thread::spawn({
            let dir = d.join("updates/desktop");
            move || {
                // the shell: sees the request, writes progress for its id
                let t = Instant::now();
                while t.elapsed() < Duration::from_secs(10) {
                    if let Ok(text) = std::fs::read_to_string(dir.join("request.json")) {
                        let v: Value = serde_json::from_str(&text).unwrap();
                        std::fs::write(dir.join("progress.json"), json!({"v": 1, "id": v["id"], "phase": "settings"}).to_string()).unwrap();
                        return v;
                    }
                    std::thread::sleep(Duration::from_millis(20));
                }
                Value::Null
            }
        });
        b.install(&r).unwrap();
        let asked = t.join().unwrap();
        assert_eq!((asked["version"].as_str(), asked["mode"].as_str(), asked["from"].as_str()), (Some("1.0.2"), Some("update"), Some("1.0.1")));
        assert_eq!(b.progress().unwrap()["phase"], "settings");
        std::fs::remove_dir_all(d).ok();
    }
}
