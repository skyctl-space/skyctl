//! What leaves the computer. The rules of the Linux collector (`scripts/skyctl-diag`, "redaction"), plus what Windows adds: the account and
//! computer names (in paths and alone), USB instance ids, and e-mail addresses. The site, passwords, tokens, device serial numbers and Bluetooth
//! addresses go, and so do the numbers that are the site in disguise (hour angle, altitude, azimuth, sidereal time).

use std::collections::BTreeSet;

use regex::{Regex, RegexBuilder};
use serde_json::Value;

fn re(pattern: &str) -> Regex {
    RegexBuilder::new(pattern).size_limit(1 << 22).build().expect("a fixed pattern")
}

/// Account names that identify nobody (sweeping them would cut ordinary words out of the logs).
const GENERIC_NAMES: &[&str] = &["user", "users", "admin", "owner", "public", "default", "windows", "skyctl", "runneradmin"];

pub struct Redactor {
    text_rules: Vec<(Regex, &'static str)>,
    secret_key: Regex,
    sky_key: Regex,
    limit_key: Regex,
    /// Private values read from the settings and the app's answers before they were redacted: removed wherever else they turn up.
    learned: BTreeSet<String>,
    /// The account and computer names, removed as whole words in any case.
    names: Vec<Regex>,
}

impl Default for Redactor {
    fn default() -> Self {
        Self::new()
    }
}

impl Redactor {
    pub fn new() -> Self {
        let text_rules = vec![
            // paths first, so that a later rule cannot cut one in half
            (re(r#"(?i)\b(users[\\/]+)[^\\/"'\r\n:*?<>|,;()]+"#), "${1}<user>"),
            // the site as the mount answers and as it is told (ZWO, iOptron, OnStep), and the replies that carry the local sky
            (re(r#"("cmd":\s*":(?:GLS|GMGE|Gg|Gt|GS|GH|GU?LA|GL[AO]|GAC|GA|GZ)#",\s*"reply":\s*")[^"]*"#), "${1}<site removed>"),
            (re(r#":S(?:[Ll][AaOo]|[tg])[^#"\\]*#"#), ":S<site removed>#"),
            // device serial numbers
            (re(r#"(?im)\b((?:i?serial[ _]?(?:number|no)\b[ \t]*[:=#]?|i?serial[ \t]*[:=#])[ \t]*)[^\s",}]+"#), "${1}<removed>"),
            (re(r"\(([A-Z]{2,6}[0-9A-Z]{10,})\)"), "(<serial removed>)"),
            (re(r"\b(QHY[0-9A-Za-z]+)-[0-9a-f]{8,}"), "${1}-<serial removed>"),
            (re(r#"(?i)\b((?:USB|HID)\\+VID_[0-9A-F]{4}&PID_[0-9A-F]{4}(?:&MI_[0-9A-F]{2})?\\+)[^\\\s",]+"#), "${1}<serial removed>"),
            (re(r#"(?i)\b(FTDIBUS\\+VID_[0-9A-F]{4}\+PID_[0-9A-F]{4}\+)[^\\\s",]+"#), "${1}<serial removed>"),
            (re(r"(?i)(usb-[A-Za-z0-9_.]+?)_[A-Za-z0-9]{4,}-if"), "${1}_<serial removed>-if"),
            // Bluetooth and network addresses, e-mail addresses
            (re(r"\b(?:[0-9A-Fa-f]{2}[:-]){5}[0-9A-Fa-f]{2}\b"), "<mac removed>"),
            (re(r"\b[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}\b"), "<email removed>"),
            // the site and secrets in a sentence
            (re(r#"(?i)\b((?:lat(?:itude)?|lon(?:g(?:itude)?)?)"?\s*[:=]\s*)-?\d+(?:\.\d+)?"#), "${1}<removed>"),
            (re(r#"(?i)((?:password|token|ble_token|secret)"?\s*[:=]\s*)"?[^\s",}]+"#), "${1}<removed>"),
            (re(r"(?i)\b(bearer|basic)[ \t]+[A-Za-z0-9._~+/=-]{6,}"), "${1} <removed>"),
            (re(r"(?i)(^|[^A-Za-z])((?:altitude|azimuth|hour[ _]angle|meridian|sidereal time|lst|alt|az)(?:_(?:deg|h|hours|min)\w*)?)([^A-Za-z0-9]{0,4}(?:deg\w*[^A-Za-z0-9]{0,3})?)\d+(?:[.:]\d+)*"), "${1}${2}${3}<removed>"),
            (re(r"\bsk_[a-z]_[A-Za-z0-9_-]{16,}"), "<token removed>"),
            (re(r#"\$argon2[a-z0-9]*\$[^\s",}]+"#), "<hash removed>"),
            (re(r#"(?i)(skyctl_session=)[^\s;",}]+"#), "${1}<removed>"),
        ];
        Redactor {
            text_rules,
            secret_key: re(r"(?i)(^|_)(latitude|longitude|lat|lon|lng|elevation|ssid|psk|password|passwd|passphrase|token|secret|credentials?|address|mac|bssid|uuid)(_|$)|^site$|(^|_)serials?$|serial_?(number|no)|ble_?(address|token)|(password|token|secret)|(^|_)(hash|cookie|authorization)(_|$)|reset_?code|pairing_?code|tailscale_identities|^(user_?name|host_?name|computer_?name|email)$"),
            sky_key: re(r"(?i)hour_?angle|(^|_)ha(_|$)|altitude|azimuth|meridian|sidereal|(^|_)lst(_|$)|(^|_)(alt|az)(_|$)"),
            // a setting such as "min_altitude_deg" is a number the owner chose, not where the box is
            limit_key: re(r"(?i)limit|(^|_)(min|max)_"),
            learned: BTreeSet::new(),
            names: Vec::new(),
        }
    }

    /// An account or computer name, to be removed wherever it stands as a word.
    pub fn name(&mut self, name: &str) {
        let n = name.trim();
        if n.chars().count() >= 3 && !GENERIC_NAMES.contains(&n.to_lowercase().as_str()) {
            self.names.push(re(&format!(r"(?i)(^|[^\p{{L}}\p{{N}}]){}($|[^\p{{L}}\p{{N}}])", regex::escape(n))));
        }
    }

    /// A value that must not appear (the box's read-only token).
    pub fn learn_value(&mut self, v: &str) {
        if v.len() >= 4 {
            self.learned.insert(v.to_string());
        }
    }

    fn sensitive(&self, key: &str) -> bool {
        self.secret_key.is_match(key) || (self.sky_key.is_match(key) && !self.limit_key.is_match(key))
    }

    /// Reads the private values out of the settings or an answer of the app, before anything is redacted.
    pub fn learn(&mut self, v: &Value) {
        self.learn_under(v, false)
    }

    fn learn_under(&mut self, v: &Value, private: bool) {
        match v {
            Value::Object(o) => {
                for (k, x) in o {
                    let private = private || self.secret_key.is_match(k);
                    self.learn_under(x, private);
                }
            }
            Value::Array(a) => a.iter().for_each(|x| self.learn_under(x, private)),
            Value::String(s) if private => self.learn_value(s),
            Value::Number(n) if private => {
                if let Some(f) = n.as_f64().filter(|_| n.is_f64()) {
                    for s in [n.to_string(), format!("{f:.5}"), format!("{f:.4}"), format!("{f:.3}")] {
                        if s.trim_matches(|c: char| "-.0123456789".contains(c)).is_empty() && s.len() < 5 {
                            continue;
                        }
                        self.learned.insert(s);
                    }
                }
            }
            _ => {}
        }
    }

    pub fn text(&self, text: &str) -> String {
        let mut t = text.to_string();
        for (rule, with) in &self.text_rules {
            if rule.is_match(&t) {
                t = rule.replace_all(&t, *with).into_owned();
            }
        }
        // the longest first, so that a shorter value inside it does not leave a rest
        let mut learned: Vec<&String> = self.learned.iter().collect();
        learned.sort_by_key(|s| std::cmp::Reverse(s.len()));
        for n in learned {
            if t.contains(n.as_str()) {
                t = t.replace(n.as_str(), "<removed>");
            }
        }
        for n in &self.names {
            // twice: two names side by side share the separator between them
            for _ in 0..2 {
                t = n.replace_all(&t, "${1}<name>${2}").into_owned();
            }
        }
        t
    }

    /// Settings and answers of the app: a private key's value goes, whatever it is nested under.
    pub fn json(&self, v: &Value) -> Value {
        match v {
            Value::Object(o) => Value::Object(
                o.iter()
                    .map(|(k, x)| {
                        let v = if self.sensitive(k) && !x.is_boolean() && !x.is_null() { Value::from("<removed>") } else { self.json(x) };
                        (self.text(k), v)
                    })
                    .collect(),
            ),
            Value::Array(a) => Value::Array(a.iter().map(|x| self.json(x)).collect()),
            Value::String(s) => Value::from(self.text(s)),
            other => other.clone(),
        }
    }

    /// A log: each line that is JSON is redacted by its keys first, then every line by the text rules.
    pub fn log(&self, log: &str) -> String {
        let mut out = String::with_capacity(log.len());
        for line in log.lines() {
            match serde_json::from_str::<Value>(line) {
                Ok(v @ (Value::Object(_) | Value::Array(_))) => out.push_str(&self.text(&self.json(&v).to_string())),
                _ => out.push_str(&self.text(line)),
            }
            out.push('\n');
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn gone(r: &Redactor, line: &str, secrets: &[&str]) {
        let out = r.text(line);
        for s in secrets {
            assert!(!out.contains(s), "{s:?} survived in {out:?}");
        }
    }

    #[test]
    fn the_account_name_leaves_every_path_and_the_text() {
        let mut r = Redactor::new();
        r.name("Maria Lopez");
        r.name("OBSERVATORY-PC");
        for line in [
            r"loaded from C:\Users\Maria Lopez\AppData\Local\SkyCtl\lib\ASICamera2.dll",
            r#"{"path":"C:\\Users\\Maria Lopez\\Pictures\\SkyCtl"}"#,
            "/c/Users/Maria Lopez/AppData",
            r"\\?\C:\Users\someoneelse\Pictures",
            "host observatory-pc.local answers, signed in maria lopez",
        ] {
            gone(&r, line, &["Maria", "Lopez", "someoneelse", "observatory-pc", "OBSERVATORY"]);
        }
        assert_eq!(r.text(r"C:\Users\Maria Lopez\AppData"), r"C:\Users\<user>\AppData");
        // a generic account name is only removed from paths
        let mut r = Redactor::new();
        r.name("admin");
        assert_eq!(r.text("only an admin may"), "only an admin may");
        assert_eq!(r.text(r"C:\Users\admin\x"), r"C:\Users\<user>\x");
    }

    #[test]
    fn serial_numbers_addresses_tokens_and_the_site_go() {
        let r = Redactor::new();
        gone(&r, r"USB\VID_A0A0&PID_2012\5A1B2C3D4E5F", &["5A1B2C3D4E5F"]);
        gone(&r, r#""id":"USB\\VID_1A86&PID_7523\\6&2AB3&0&2""#, &["2AB3"]);
        gone(&r, r"FTDIBUS\VID_0403+PID_6001+A50285BIA\0000", &["A50285BIA"]);
        gone(&r, "serial number: ZW0123456", &["ZW0123456"]);
        gone(&r, "SerialNumber=1f2e3d4c", &["1f2e3d4c"]);
        gone(&r, "camera QHY268M-d4cd1b7c2e6f9b4a1 opened", &["d4cd1b7c"]);
        gone(&r, "connect to AA:BB:CC:11:22:33", &["AA:BB:CC"]);
        gone(&r, "mail someone@example.org", &["someone@example.org"]);
        gone(&r, "Authorization: Bearer sk_r_0123456789abcdefgh", &["0123456789abcdefgh"]);
        gone(&r, "password=hunter22 token: abcdef123", &["hunter22", "abcdef123"]);
        gone(&r, "site latitude: -33.4567 longitude=151.2", &["33.4567", "151.2"]);
        gone(&r, ":St+09*55:11# then :SLO+030270000#", &["09*55", "030270000"]);
        gone(&r, r#"{"cmd":":GMGE#","reply":"+09*55:11&-084*03:22#"}"#, &["09*55", "084*03"]);
        gone(&r, "the Sun is at altitude 41.3, hour angle -2.37 and az=181", &["41.3", "2.37", "181"]);
        // ordinary text about ports and serial mounts stays
        assert_eq!(r.text("serial port COM3 opened at 9600"), "serial port COM3 opened at 9600");
        assert_eq!(r.text("version 0.34.0, 12 frames"), "version 0.34.0, 12 frames");
    }

    #[test]
    fn private_keys_are_dropped_and_their_values_are_swept_from_the_logs() {
        let settings = json!({"site": {"latitude_deg": 9.93456, "longitude_deg": -84.08123}, "box_id": "b1", "rotators": {"serial": "CAA9988776"},
            "password_hash": "abc", "min_altitude_deg": 10, "data_dir": r"D:\sky", "ble_address": "11:22:33:44:55:66"});
        let mut r = Redactor::new();
        r.learn(&settings);
        let out = r.json(&settings).to_string();
        for s in ["9.93456", "84.08123", "CAA9988776", "abc", "11:22:33"] {
            assert!(!out.contains(s), "{s} in {out}");
        }
        assert!(out.contains(r#""min_altitude_deg":10"#) && out.contains("b1"), "{out}");
        gone(&r, "goto from 9.9346 / -84.0812 with rotator CAA9988776", &["9.9346", "84.0812", "CAA9988776"]);
        assert_eq!(r.log("{\"t\":1,\"altitude_deg\":33.2}\nplain\n"), "{\"altitude_deg\":\"<removed>\",\"t\":1}\nplain\n");
    }
}
