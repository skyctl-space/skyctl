//! `auth.json`: the password, the sessions and the tokens (ADR 0064).
//!
//! * The password is an argon2id PHC string (m = 19 MiB, t = 2, p = 1, a fresh random salt inside the string).
//! * A session or a token is kept only as the SHA-256 of its 256-bit secret; the secret is shown once, to the person it was made for.
//! * The file is written to a temporary file next to it (mode 0600 from the first byte), flushed, and renamed over the old one.
//! * A corrupt or unreadable file does NOT open the box: the store is `Locked` (nobody can sign in, the page says so), until a reset.
//!
//! A pairing code, a ticket and the rate limits are in memory only (other modules).

use crate::roles::Role;
use crate::{ct_eq, new_id, new_secret, sha_hex};
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use argon2::{Algorithm, Argon2, Params, Version};
use serde::{Deserialize, Serialize};
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

pub const FILE: &str = "auth.json";
const DAY: i64 = 86_400;
/// A session made with "Remember this phone", and a paired device, lasts this long since it was last used.
pub const TTL_REMEMBER: i64 = 30 * DAY;
/// A session without it: the cookie dies with the browser; on the server it also ends after a day without use.
pub const TTL_BROWSER: i64 = DAY;
/// A session's expiry is moved forward (and written) at most this often.
const SLIDE_AFTER: i64 = 3600;
pub const MIN_PASSWORD_CHARS: usize = 8;
pub const MAX_PASSWORD_BYTES: usize = 1024;

/// Passwords that are refused (lower case). ADR 0064: the 20 most common of those long enough, and no other rule.
const COMMON: [&str; 20] = [
    "password", "password1", "password123", "12345678", "123456789", "1234567890", "87654321", "qwertyui", "qwerty123", "qwertyuiop", "11111111", "00000000",
    "iloveyou", "abc12345", "abcd1234", "letmein1", "welcome1", "admin123", "skyctl123", "raspberry",
];

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Policy {
    TooShort,
    TooLong,
    Common,
}

/// The only rules: at least 8 characters, not one of the 20 most common.
pub fn check_policy(pw: &str) -> Result<(), Policy> {
    if pw.len() > MAX_PASSWORD_BYTES {
        return Err(Policy::TooLong);
    }
    if pw.chars().count() < MIN_PASSWORD_CHARS {
        return Err(Policy::TooShort);
    }
    if COMMON.contains(&pw.to_lowercase().as_str()) {
        return Err(Policy::Common);
    }
    Ok(())
}

fn argon() -> Argon2<'static> {
    // m = 19 MiB, t = 2, p = 1: OWASP's minimum for argon2id
    Argon2::new(Algorithm::Argon2id, Version::V0x13, Params::new(19 * 1024, 2, 1, None).expect("argon2 parameters"))
}

/// The PHC string of a password (a fresh random salt each time). Takes about 50 to 250 ms: call it off the async threads.
pub fn hash_password(pw: &str) -> Result<String, String> {
    let salt = SaltString::encode_b64(&crate::random_bytes::<16>()).map_err(|e| e.to_string())?;
    argon().hash_password(pw.as_bytes(), &salt).map(|h| h.to_string()).map_err(|e| e.to_string())
}

/// Does `pw` match this PHC string? (The parameters are read from the string itself.)
pub fn verify_hash(phc: &str, pw: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(phc) else { return false };
    argon().verify_password(pw.as_bytes(), &parsed).is_ok()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SessionKind {
    /// Signed in with the password.
    Login,
    /// Made by pairing (a code or a QR).
    Pair,
}

#[derive(Clone, Serialize, Deserialize)]
struct SessionRec {
    id: String,
    hash: String,
    kind: SessionKind,
    label: String,
    role: Role,
    created: i64,
    last_seen: i64,
    last_address: String,
    expires: i64,
    ttl: i64,
    extended: i64,
}

#[derive(Clone, Serialize, Deserialize)]
struct TokenRec {
    id: String,
    hash: String,
    label: String,
    role: Role,
    created: i64,
    last_used: i64,
    expires: Option<i64>,
    /// A key that a pairing from another box's page gave (ADR 0093): the one page origin it was made for. That origin may call the box while the key lives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    origin: Option<String>,
    /// The rights of a key bound to a page, by name ([`RIGHTS_WATCH`] or [`RIGHTS_MANAGE`]). Each route says in `api-routes.json` which right reaches
    /// it, and a name the server does not know reaches nothing, so a later right is a new name and no stored key changes. Absent on a script's
    /// token, which has its role.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rights: Option<String>,
    /// Seconds of life a key bound to a page gets again each time it is used (saved at most once per [`SLIDE_AFTER`]): it ends when it is not
    /// used, not on a date. None for a script's token, which ends when it says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    slides: Option<i64>,
}

/// The right of a key made by pairing from another box's page (ADR 0093): it may watch.
pub const RIGHTS_WATCH: &str = "watch";
/// Watch, and plan and run this box's nights (ADR 0093, addendum): given only when this box's admin ticks it at pairing.
pub const RIGHTS_MANAGE: &str = "manage";

/// What holds for a key that was made for another box's page.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub origin: String,
    pub rights: String,
}

/// Another box this box's page may connect to (ADR 0093): where it is and what it is called, so that any browser can show it. Never a key.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct FleetPeer {
    pub origin: String,
    /// Empty until a browser has paired with it.
    #[serde(default)]
    pub box_id: String,
    #[serde(default)]
    pub name: String,
    /// The scope (one mount and everything on it) the box belongs to, from its `hello`.
    #[serde(default)]
    pub scope_id: String,
    /// The address of the page (of this box) that last added or paired it, as that page's browser said (`Origin`), if it is the address of a box.
    /// The keys live in that browser per page address, so a page opened at another address of this box says where the scopes are
    /// (ADR 0093, addendum of 2026-12-31). Never a key.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub added_from: String,
}

#[derive(Default, Serialize, Deserialize)]
struct Data {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    password: Option<String>,
    #[serde(default)]
    sessions: Vec<SessionRec>,
    #[serde(default)]
    tokens: Vec<TokenRec>,
    #[serde(default)]
    allowed_origins: Vec<String>,
    /// Which role a Tailscale login gets (ADR 0069): the ONLY way a tailnet identity becomes a caller. Logins are lower case.
    #[serde(default)]
    tailscale_identities: std::collections::BTreeMap<String, Role>,
    /// The other boxes this box's page may connect to (ADR 0093), never with a key. Their origins are named in the page's Content-Security-Policy.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    fleet_peers: Vec<FleetPeer>,
}

/// What a secret that was accepted stands for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Identity {
    pub kind: IdKind,
    pub id: String,
    pub label: String,
    pub role: Role,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum IdKind {
    Session,
    Token,
}

#[derive(Clone, Debug, Serialize)]
pub struct SessionInfo {
    pub id: String,
    pub kind: SessionKind,
    pub label: String,
    pub role: Role,
    pub created: i64,
    pub last_seen: i64,
    pub last_address: String,
    pub current: bool,
}

#[derive(Clone, Debug, Serialize)]
pub struct TokenInfo {
    pub id: String,
    pub label: String,
    pub role: Role,
    pub created: i64,
    pub last_used: i64,
    pub expires: Option<i64>,
    /// The page on another box that this key was made for (ADR 0093): it has its own rights, not a role's.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
    /// What that page may do on this box (`watch` or `manage`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub rights: Option<String>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Revoked {
    pub sessions: usize,
    pub tokens: usize,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum State {
    /// No password: everyone is an admin (ADR 0064).
    Open,
    Password,
    /// `auth.json` is there and cannot be read: nobody gets in until a reset. Never open.
    Locked(String),
}

struct Inner {
    data: Data,
    locked: Option<String>,
}

pub struct Store {
    dir: PathBuf,
    inner: Mutex<Inner>,
}

/// A file that did not exist, mode 0600 from its first byte, and never reached through a link.
fn new_private_file(path: &Path) -> std::io::Result<std::fs::File> {
    let mut o = std::fs::OpenOptions::new();
    o.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        o.mode(0o600).custom_flags(libc::O_NOFOLLOW);
    }
    o.open(path)
}

/// Writes `bytes` to `path` atomically with mode 0600: a temporary file in the same folder, flushed, then renamed.
pub fn write_private(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // a name nobody can guess, and `create_new`: a link planted at the name is an error, never something written through
    let tmp = path.with_extension(format!("tmp-{}", new_secret()[..16].to_string()));
    {
        let mut f = new_private_file(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = std::fs::rename(&tmp, path) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    if let Some(d) = path.parent() {
        if let Ok(dir) = std::fs::File::open(d) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

/// Writes `bytes` to `path` so a power cut leaves the old file or the new one, never an empty or half one: the temporary file `tmp` is
/// written and flushed to the disk (`sync_all`), renamed over `path`, and the folder is flushed too where the platform allows.
/// The file keeps the ordinary mode (settings and plans are not secrets; for a secret use `write_private`).
pub fn write_durable(path: &Path, tmp: &Path, bytes: &[u8]) -> std::io::Result<()> {
    {
        let mut f = std::fs::File::create(tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
    }
    if let Err(e) = std::fs::rename(tmp, path) {
        let _ = std::fs::remove_file(tmp);
        return Err(e);
    }
    if let Some(d) = path.parent() {
        if let Ok(dir) = std::fs::File::open(d) {
            let _ = dir.sync_all();
        }
    }
    Ok(())
}

impl Store {
    /// Opens (or starts) the store in `dir`. A missing file is a box with no password; one that cannot be read or understood is `Locked`.
    pub fn open(dir: &Path) -> Store {
        let _ = std::fs::create_dir_all(dir);
        let path = dir.join(FILE);
        let (data, locked) = match std::fs::read_to_string(&path) {
            Ok(text) => match serde_json::from_str::<Data>(&text) {
                Ok(d) => (d, None),
                Err(e) => (Data::default(), Some(format!("auth.json cannot be understood: {e}"))),
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (Data::default(), None),
            Err(e) => (Data::default(), Some(format!("auth.json cannot be read: {e}"))),
        };
        Store { dir: dir.to_path_buf(), inner: Mutex::new(Inner { data, locked }) }
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn save(&self, d: &Data) -> std::io::Result<()> {
        let mut d2 = serde_json::to_value(d)?;
        d2["version"] = serde_json::json!(1);
        write_private(&self.dir.join(FILE), serde_json::to_string_pretty(&d2)?.as_bytes())
    }

    pub fn state(&self) -> State {
        let g = self.lock();
        if let Some(r) = &g.locked {
            State::Locked(r.clone())
        } else if g.data.password.is_some() {
            State::Password
        } else {
            State::Open
        }
    }

    /// Is a credential needed? (A locked box needs one that nobody has.)
    pub fn is_open(&self) -> bool {
        self.state() == State::Open
    }

    /// The stored hash, for a check outside the lock.
    fn phc(&self) -> Option<String> {
        self.lock().data.password.clone()
    }

    /// Does the password match? Slow (argon2): call it off the async threads. False when there is no password.
    pub fn verify_password(&self, pw: &str) -> bool {
        match self.phc() {
            Some(phc) => verify_hash(&phc, pw),
            None => false,
        }
    }

    /// Stores a password hash. Every session except `keep_session` ends (and with `revoke_tokens`, every token); a locked store is
    /// replaced by a fresh one (only a reset reaches this for a locked box).
    pub fn set_password(&self, phc: String, keep_session: Option<&str>, revoke_tokens: bool) -> std::io::Result<Revoked> {
        let mut g = self.lock();
        let mut next = if g.locked.is_some() { Data::default() } else { Data { version: 1, password: None, sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() } };
        let before = (next.sessions.len(), next.tokens.len());
        next.sessions.retain(|s| Some(s.id.as_str()) == keep_session);
        if revoke_tokens {
            next.tokens.clear();
        }
        next.password = Some(phc);
        self.save(&next)?;
        let revoked = Revoked { sessions: before.0 - next.sessions.len(), tokens: before.1 - next.tokens.len() };
        g.data = next;
        g.locked = None;
        Ok(revoked)
    }

    /// The first password of an open box (the import of `SKYCTL_PASSWORD`, ADR 0064): false when there is a password already.
    pub fn set_password_if_none(&self, phc: String) -> std::io::Result<bool> {
        if self.state() != State::Open {
            return Ok(false);
        }
        self.set_password(phc, None, false)?;
        Ok(true)
    }

    /// Removes the password: the box is open again, every session and token ends.
    pub fn remove_password(&self) -> std::io::Result<Revoked> {
        let mut g = self.lock();
        let revoked = Revoked { sessions: g.data.sessions.len(), tokens: g.data.tokens.len() };
        // the listed origins go too: a reset is what an owner does when someone else may have been admin, and that someone may have listed a page
        let next = Data { version: 1, password: None, sessions: vec![], tokens: vec![], allowed_origins: vec![], tailscale_identities: Default::default(), fleet_peers: vec![] };
        self.save(&next)?;
        g.data = next;
        g.locked = None;
        Ok(revoked)
    }

    /// The reset by the file on the boot partition (ADR 0066), run by root before the service starts: no password, no session, no token (and,
    /// when the tailnet identities exist, none of those either). Works on a corrupt file too. Returns what it removed.
    pub fn reset_dir(dir: &Path) -> std::io::Result<Revoked> {
        let store = Store::open(dir);
        let revoked = {
            let g = store.lock();
            Revoked { sessions: g.data.sessions.len(), tokens: g.data.tokens.len() }
        };
        store.remove_password()?;
        Ok(revoked)
    }

    // ------------------------------------------------------------------ the fleet (ADR 0093)

    /// The other boxes this box's page may connect to.
    pub fn fleet_peers(&self) -> Vec<FleetPeer> {
        self.lock().data.fleet_peers.clone()
    }

    pub fn set_fleet_peers(&self, list: Vec<FleetPeer>) -> std::io::Result<()> {
        let mut g = self.lock();
        let next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: list };
        self.save(&next)?;
        g.data = next;
        Ok(())
    }

    /// Is there a live key that was made for this page origin? Revoking or expiring the key ends it: nothing else keeps the origin.
    pub fn origin_has_token(&self, origin: &str, now: i64) -> bool {
        self.lock().data.tokens.iter().any(|t| t.expires.is_none_or(|e| e > now) && t.origin.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(origin)))
    }

    /// The page a key was made for and its rights, when it was made for one. A bound key with no rights in the file may only watch.
    pub fn token_binding(&self, id: &str) -> Option<Binding> {
        let g = self.lock();
        let t = g.data.tokens.iter().find(|t| t.id == id)?;
        Some(Binding { origin: t.origin.clone()?, rights: t.rights.clone().unwrap_or_else(|| RIGHTS_WATCH.to_string()) })
    }

    /// The stored hash and page origin of the live key bound to a page whose [`crate::fleet_kid`] is `kid` (ADR 0093, addendum of 2026-12-31: the
    /// box proves it holds the key by an HMAC over a challenge, keyed with this hash). None for anything else.
    pub fn fleet_proof_key(&self, kid: &str, now: i64) -> Option<(String, String)> {
        let g = self.lock();
        g.data.tokens.iter().filter(|t| t.expires.is_none_or(|e| e > now)).find_map(|t| {
            let origin = t.origin.as_ref()?;
            crate::ct_eq(crate::fleet_kid(&t.hash).as_bytes(), kid.as_bytes()).then(|| (t.hash.clone(), origin.clone()))
        })
    }

    /// The rights of the live keys made for this page origin.
    pub fn origin_rights(&self, origin: &str, now: i64) -> Vec<String> {
        self.lock().data.tokens.iter().filter(|t| t.expires.is_none_or(|e| e > now) && t.origin.as_deref().is_some_and(|o| o.eq_ignore_ascii_case(origin))).map(|t| t.rights.clone().unwrap_or_else(|| RIGHTS_WATCH.to_string())).collect()
    }

    /// Empties the list of page origins (a reset by a code, which sets a new password at once).
    pub fn clear_allowed_origins(&self) -> std::io::Result<()> {
        self.set_allowed_origins(vec![])
    }

    // ------------------------------------------------------------------ tailnet identities (ADR 0069)

    /// The role a Tailscale login maps to, if the table has it (the compare ignores case).
    pub fn tailscale_role(&self, login: &str) -> Option<Role> {
        self.lock().data.tailscale_identities.get(&login.to_ascii_lowercase()).copied()
    }

    pub fn tailscale_identities(&self) -> std::collections::BTreeMap<String, Role> {
        self.lock().data.tailscale_identities.clone()
    }

    /// Replaces the whole table (logins are stored lower case).
    pub fn set_tailscale_identities(&self, table: std::collections::BTreeMap<String, Role>) -> std::io::Result<()> {
        let mut g = self.lock();
        let table = table.into_iter().map(|(k, v)| (k.to_ascii_lowercase(), v)).collect();
        let next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: table, fleet_peers: g.data.fleet_peers.clone() };
        self.save(&next)?;
        g.data = next;
        Ok(())
    }

    /// Empties the table (a reset by a code, which sets a new password at once; a removed password and the boot-file reset do it themselves).
    pub fn clear_tailscale_identities(&self) -> std::io::Result<()> {
        self.set_tailscale_identities(Default::default())
    }

    pub fn allowed_origins(&self) -> Vec<String> {
        self.lock().data.allowed_origins.clone()
    }

    pub fn set_allowed_origins(&self, list: Vec<String>) -> std::io::Result<()> {
        let mut g = self.lock();
        let next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: list, tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
        self.save(&next)?;
        g.data = next;
        Ok(())
    }

    // ------------------------------------------------------------------ sessions

    /// A new session. Returns its secret (for the cookie; kept only as a hash) and its record.
    pub fn create_session(&self, kind: SessionKind, label: &str, role: Role, remember: bool, address: &str, now: i64) -> std::io::Result<(String, SessionInfo)> {
        let secret = new_secret();
        let ttl = if remember || kind == SessionKind::Pair { TTL_REMEMBER } else { TTL_BROWSER };
        let rec = SessionRec { id: new_id("s_"), hash: sha_hex(&secret), kind, label: label.to_string(), role, created: now, last_seen: now, last_address: address.to_string(), expires: now + ttl, ttl, extended: now };
        let mut g = self.lock();
        let mut next = g.data.sessions.clone();
        next.retain(|s| s.expires > now);
        next.push(rec.clone());
        let saved = Data { version: 1, password: g.data.password.clone(), sessions: next.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
        self.save(&saved)?;
        g.data.sessions = next;
        Ok((secret, info_of(&rec, None)))
    }

    /// The identity of a session cookie's secret, or None (unknown, revoked, expired). Compares against every record, whatever the answer.
    pub fn session_by_secret(&self, secret: &str, address: &str, now: i64) -> Option<Identity> {
        let h = sha_hex(secret);
        let mut g = self.lock();
        let mut found = None;
        for (i, s) in g.data.sessions.iter().enumerate() {
            if ct_eq(s.hash.as_bytes(), h.as_bytes()) {
                found = Some(i);
            }
        }
        let i = found?;
        if g.data.sessions[i].expires <= now {
            return None;
        }
        let mut slid = false;
        {
            let s = &mut g.data.sessions[i];
            s.last_seen = now;
            if s.last_address != address {
                s.last_address = address.to_string();
            }
            if now - s.extended >= SLIDE_AFTER {
                s.expires = now + s.ttl;
                s.extended = now;
                slid = true;
            }
        }
        if slid {
            let d = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
            let _ = self.save(&d);
        }
        let s = &g.data.sessions[i];
        Some(Identity { kind: IdKind::Session, id: s.id.clone(), label: s.label.clone(), role: s.role })
    }

    /// Is this session still there (not revoked, not expired)? For what a session opened and still holds: a socket, a live view.
    pub fn session_alive(&self, id: &str, now: i64) -> bool {
        self.lock().data.sessions.iter().any(|s| s.id == id && s.expires > now)
    }

    pub fn token_alive(&self, id: &str, now: i64) -> bool {
        self.lock().data.tokens.iter().any(|t| t.id == id && t.expires.is_none_or(|e| e > now))
    }

    pub fn list_sessions(&self, current: Option<&str>, now: i64) -> Vec<SessionInfo> {
        self.lock().data.sessions.iter().filter(|s| s.expires > now).map(|s| info_of(s, current)).collect()
    }

    /// Ends one session. False when there is none by that id.
    pub fn revoke_session(&self, id: &str) -> std::io::Result<bool> {
        let mut g = self.lock();
        let n = g.data.sessions.len();
        let mut next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
        next.sessions.retain(|s| s.id != id);
        if next.sessions.len() == n {
            return Ok(false);
        }
        self.save(&next)?;
        g.data = next;
        Ok(true)
    }

    // ------------------------------------------------------------------ tokens

    /// A new token for a script. Returns the token (`sk_d_...`, shown once) and its id. The role is the device's; there is no admin token.
    pub fn create_token(&self, label: &str, expires_days: Option<u32>, now: i64) -> std::io::Result<(String, TokenInfo)> {
        self.create_token_for_origin(label, expires_days, None, None, now)
    }

    /// A token that belongs to a page on another box (ADR 0093): a new one for the same origin and label replaces the old one.
    pub fn create_token_for_origin(&self, label: &str, expires_days: Option<u32>, origin: Option<&str>, rights: Option<&str>, now: i64) -> std::io::Result<(String, TokenInfo)> {
        let role = Role::Device;
        let token = format!("sk_{}_{}", role.letter(), new_secret());
        let rec = TokenRec { id: new_id("t_"), hash: sha_hex(&token), label: label.to_string(), role, created: now, last_used: 0, expires: expires_days.map(|d| now + d as i64 * DAY), origin: origin.map(str::to_ascii_lowercase), rights: origin.map(|_| rights.unwrap_or(RIGHTS_WATCH).to_string()), slides: origin.and(expires_days).map(|d| d as i64 * DAY) };
        let mut g = self.lock();
        let mut next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
        next.tokens.retain(|t| t.expires.is_none_or(|e| e > now) && !(rec.origin.is_some() && t.origin == rec.origin && t.label == rec.label));
        next.tokens.push(rec.clone());
        self.save(&next)?;
        g.data = next;
        Ok((token, token_info(&rec)))
    }

    pub fn token_by_secret(&self, token: &str, now: i64) -> Option<Identity> {
        if !token.starts_with("sk_") {
            return None;
        }
        let h = sha_hex(token);
        let mut g = self.lock();
        let mut found = None;
        for (i, t) in g.data.tokens.iter().enumerate() {
            if ct_eq(t.hash.as_bytes(), h.as_bytes()) {
                found = Some(i);
            }
        }
        let i = found?;
        let t = &mut g.data.tokens[i];
        if t.expires.is_some_and(|e| e <= now) {
            return None;
        }
        t.last_used = now;
        let mut slid = false;
        if let (Some(life), Some(end)) = (t.slides, t.expires) {
            if now + life - end >= SLIDE_AFTER {
                t.expires = Some(now + life);
                slid = true;
            }
        }
        let found = Identity { kind: IdKind::Token, id: t.id.clone(), label: t.label.clone(), role: t.role };
        if slid {
            let _ = self.save(&Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() });
        }
        Some(found)
    }

    pub fn list_tokens(&self, now: i64) -> Vec<TokenInfo> {
        self.lock().data.tokens.iter().filter(|t| t.expires.is_none_or(|e| e > now)).map(token_info).collect()
    }

    pub fn revoke_token(&self, id: &str) -> std::io::Result<bool> {
        let mut g = self.lock();
        let n = g.data.tokens.len();
        let mut next = Data { version: 1, password: g.data.password.clone(), sessions: g.data.sessions.clone(), tokens: g.data.tokens.clone(), allowed_origins: g.data.allowed_origins.clone(), tailscale_identities: g.data.tailscale_identities.clone(), fleet_peers: g.data.fleet_peers.clone() };
        next.tokens.retain(|t| t.id != id);
        if next.tokens.len() == n {
            return Ok(false);
        }
        self.save(&next)?;
        g.data = next;
        Ok(true)
    }

    pub fn counts(&self) -> Revoked {
        let g = self.lock();
        Revoked { sessions: g.data.sessions.len(), tokens: g.data.tokens.len() }
    }
}

fn info_of(s: &SessionRec, current: Option<&str>) -> SessionInfo {
    SessionInfo { id: s.id.clone(), kind: s.kind, label: s.label.clone(), role: s.role, created: s.created, last_seen: s.last_seen, last_address: s.last_address.clone(), current: current == Some(s.id.as_str()) }
}

fn token_info(t: &TokenRec) -> TokenInfo {
    TokenInfo { id: t.id.clone(), label: t.label.clone(), role: t.role, created: t.created, last_used: t.last_used, expires: t.expires, origin: t.origin.clone(), rights: t.rights.clone() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_durable_replaces_the_file_and_leaves_no_temp() {
        let d = tmp("durable");
        let f = d.join("x.json");
        let t = d.join("x.json.tmp");
        write_durable(&f, &t, b"one").unwrap();
        write_durable(&f, &t, b"two").unwrap();
        assert_eq!(std::fs::read(&f).unwrap(), b"two");
        assert!(!t.exists());
    }

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-access-{name}-{}-{}", std::process::id(), crate::new_id("")));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_password_round_trips_and_a_wrong_one_does_not() {
        let phc = hash_password("correct horse").unwrap();
        assert!(phc.starts_with("$argon2id$v=19$m=19456,t=2,p=1$"), "{phc}");
        assert!(verify_hash(&phc, "correct horse"));
        assert!(!verify_hash(&phc, "correct horsf"));
        assert!(!verify_hash(&phc, ""));
        assert!(!verify_hash("not a hash", "correct horse"));
        // a fresh salt each time
        assert_ne!(phc, hash_password("correct horse").unwrap());
    }

    #[test]
    fn one_verification_takes_well_under_a_second() {
        let phc = hash_password("a password of ten").unwrap();
        let t = std::time::Instant::now();
        assert!(verify_hash(&phc, "a password of ten"));
        assert!(t.elapsed() < std::time::Duration::from_secs(1), "{:?}", t.elapsed());
    }

    #[test]
    fn the_policy_is_eight_characters_and_not_a_common_one() {
        assert_eq!(check_policy("short"), Err(Policy::TooShort));
        assert_eq!(check_policy("1234567"), Err(Policy::TooShort));
        assert_eq!(check_policy("Password123"), Err(Policy::Common));
        assert_eq!(check_policy("12345678"), Err(Policy::Common));
        assert_eq!(check_policy("éééééééé"), Ok(())); // eight characters, sixteen bytes
        assert_eq!(check_policy(&"x".repeat(2000)), Err(Policy::TooLong));
        assert_eq!(check_policy("sun and moon"), Ok(()));
    }

    #[test]
    fn the_file_is_private_holds_no_plaintext_and_survives_a_restart() {
        let d = tmp("file");
        let s = Store::open(&d);
        assert_eq!(s.state(), State::Open);
        s.set_password(hash_password("lunar eclipse").unwrap(), None, false).unwrap();
        let (secret, _) = s.create_session(SessionKind::Login, "laptop", Role::Admin, true, "10.0.0.2", 1000).unwrap();
        let (token, _) = s.create_token("script", None, 1000).unwrap();
        let text = std::fs::read_to_string(d.join(FILE)).unwrap();
        for plain in ["lunar eclipse", secret.as_str(), token.as_str()] {
            assert!(!text.contains(plain), "auth.json holds a plaintext secret");
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(d.join(FILE)).unwrap().permissions().mode() & 0o777, 0o600);
        }
        // no temporary file is left behind
        assert!(std::fs::read_dir(&d).unwrap().all(|e| e.unwrap().file_name() == FILE));
        let again = Store::open(&d);
        assert_eq!(again.state(), State::Password);
        assert!(again.verify_password("lunar eclipse"));
        assert!(again.session_by_secret(&secret, "10.0.0.2", 1001).is_some());
        assert!(again.token_by_secret(&token, 1001).is_some());
    }

    #[cfg(unix)]
    #[test]
    fn writing_replaces_a_link_at_the_name_and_never_writes_through_it() {
        let d = tmp("link");
        let victim = d.join("victim.txt");
        std::fs::write(&victim, "keep me").unwrap();
        std::os::unix::fs::symlink(&victim, d.join(FILE)).unwrap();
        let s = Store::open(&d); // (the link is a file with the wrong content: the box is locked, which is the safe reading)
        s.set_password(hash_password("a good password").unwrap(), None, true).unwrap();
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me", "the file the link pointed at is untouched");
        assert!(!std::fs::symlink_metadata(d.join(FILE)).unwrap().file_type().is_symlink(), "the link was replaced by a real file");
        // a link planted where the temporary file would go is an error too (and the names are random, so it cannot be planted ahead)
        let p = d.join("t.json");
        std::os::unix::fs::symlink(&victim, d.join("t.tmp-x")).unwrap();
        assert!(new_private_file(&d.join("t.tmp-x")).is_err());
        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "keep me");
        write_private(&p, b"{}").unwrap();
        assert!(std::fs::read_dir(&d).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().contains(".tmp-") || e.file_name() == "t.tmp-x"), "no temporary file is left");
    }

    #[test]
    fn a_corrupt_file_locks_the_box_and_never_opens_it() {
        let d = tmp("corrupt");
        std::fs::write(d.join(FILE), "{ this is not json").unwrap();
        let s = Store::open(&d);
        assert!(matches!(s.state(), State::Locked(_)));
        assert!(!s.is_open());
        assert!(!s.verify_password("anything at all"));
        // a reset by the file recovers it, and leaves the box open (that is what the boot-file reset means)
        Store::reset_dir(&d).unwrap();
        assert_eq!(Store::open(&d).state(), State::Open);
    }

    #[test]
    fn a_locked_box_takes_a_new_password_only_through_set_password() {
        let d = tmp("locked-set");
        std::fs::write(d.join(FILE), "garbage").unwrap();
        let s = Store::open(&d);
        assert_eq!(s.set_password_if_none("x".into()).unwrap(), false);
        s.set_password(hash_password("brand new one").unwrap(), None, true).unwrap();
        assert_eq!(s.state(), State::Password);
        assert!(s.verify_password("brand new one"));
    }

    #[test]
    fn sessions_expire_slide_and_are_revoked() {
        let d = tmp("sessions");
        let s = Store::open(&d);
        let (a, ia) = s.create_session(SessionKind::Login, "a", Role::Admin, false, "1.1.1.1", 0).unwrap();
        let (b, ib) = s.create_session(SessionKind::Pair, "phone", Role::Device, false, "1.1.1.2", 0).unwrap();
        assert!(s.session_by_secret(&a, "1.1.1.1", 10).is_some());
        assert!(s.session_by_secret("nope", "1.1.1.1", 10).is_none());
        // a browser session ends a day after its last slide; use slides it
        assert!(s.session_by_secret(&a, "1.1.1.1", TTL_BROWSER - 1).is_some());
        assert!(s.session_by_secret(&a, "1.1.1.1", TTL_BROWSER + 3000).is_some(), "using it moved the end");
        // the paired one was never used and ended at its own time
        assert!(s.session_by_secret(&b, "1.1.1.2", TTL_REMEMBER + 1).is_none());
        let listed = s.list_sessions(Some(&ia.id), 10);
        assert_eq!(listed.len(), 2);
        assert!(listed.iter().find(|x| x.id == ia.id).unwrap().current);
        assert!(!listed.iter().find(|x| x.id == ib.id).unwrap().current);
        assert!(s.revoke_session(&ia.id).unwrap());
        assert!(!s.revoke_session(&ia.id).unwrap());
        assert!(s.session_by_secret(&a, "1.1.1.1", 20).is_none());
        // a pairing's role is never above what it was made with
        assert_eq!(s.session_by_secret(&b, "x", 20).unwrap().role, Role::Device);
    }

    #[test]
    fn tokens_are_device_tokens_with_the_role_letter_and_can_expire() {
        let d = tmp("tokens");
        let s = Store::open(&d);
        let (t, info) = s.create_token("mcp", Some(1), 0).unwrap();
        assert!(t.starts_with("sk_d_") && t.len() == 5 + 43);
        assert_eq!(info.role, Role::Device);
        assert_eq!(s.token_by_secret(&t, 5).unwrap().role, Role::Device);
        assert!(s.token_by_secret(&t, DAY + 1).is_none());
        assert!(s.token_by_secret("sk_d_wrong", 5).is_none());
        assert!(s.token_by_secret(&t[3..], 5).is_none());
        assert!(s.revoke_token(&info.id).unwrap());
        assert!(s.token_by_secret(&t, 5).is_none());
    }

    #[test]
    fn changing_the_password_ends_the_other_sessions_and_removing_it_ends_all() {
        let d = tmp("change");
        let s = Store::open(&d);
        s.set_password(hash_password("first password").unwrap(), None, false).unwrap();
        let (a, ia) = s.create_session(SessionKind::Login, "me", Role::Admin, true, "x", 0).unwrap();
        let (b, _) = s.create_session(SessionKind::Pair, "phone", Role::Device, true, "x", 0).unwrap();
        let (t, _) = s.create_token("script", None, 0).unwrap();
        let r = s.set_password(hash_password("second password").unwrap(), Some(&ia.id), false).unwrap();
        assert_eq!(r, Revoked { sessions: 1, tokens: 0 });
        assert!(s.session_by_secret(&a, "x", 1).is_some());
        assert!(s.session_by_secret(&b, "x", 1).is_none());
        assert!(s.token_by_secret(&t, 1).is_some());
        assert!(!s.verify_password("first password"));
        assert!(s.verify_password("second password"));
        let r = s.remove_password().unwrap();
        assert_eq!(r, Revoked { sessions: 1, tokens: 1 });
        assert_eq!(s.state(), State::Open);
        assert!(s.session_by_secret(&a, "x", 2).is_none());
    }

    #[test]
    fn the_import_happens_once() {
        let d = tmp("import");
        let s = Store::open(&d);
        assert!(s.set_password_if_none(hash_password("from the env").unwrap()).unwrap());
        assert!(!s.set_password_if_none(hash_password("from the env again").unwrap()).unwrap());
        assert!(s.verify_password("from the env"));
    }

    #[test]
    fn the_tailnet_table_survives_every_other_write_and_a_reopen() {
        let d = tmp("ts-table");
        let s = Store::open(&d);
        s.set_password(hash_password("first password").unwrap(), None, false).unwrap();
        s.set_tailscale_identities([("Alice@Example.test".to_string(), Role::Admin)].into()).unwrap();
        let want: std::collections::BTreeMap<String, Role> = [("alice@example.test".to_string(), Role::Admin)].into();
        let still = |s: &Store, what: &str| {
            assert_eq!(s.tailscale_identities(), want, "lost after {what}");
            // and on disk, as the next start of the box reads it
            assert_eq!(Store::open(&d).tailscale_identities(), want, "lost on disk after {what}");
        };
        still(&s, "saving the table");
        let (a, ia) = s.create_session(SessionKind::Login, "me", Role::Admin, true, "x", 0).unwrap();
        still(&s, "a new session");
        let (_p, ip) = s.create_session(SessionKind::Pair, "phone", Role::Device, true, "x", 0).unwrap();
        still(&s, "a pairing (a session of the kind Pair)");
        assert!(s.session_by_secret(&a, "y", 5000).is_some());
        still(&s, "a session seen again (its address and slide are saved)");
        let (_t, it) = s.create_token("script", None, 0).unwrap();
        still(&s, "a new token");
        s.set_allowed_origins(vec!["https://box.example.test".into()]).unwrap();
        still(&s, "a listed origin");
        assert!(s.revoke_token(&it.id).unwrap());
        still(&s, "a token revoked");
        assert!(s.revoke_session(&ip.id).unwrap());
        still(&s, "a session ended (sign-out)");
        s.set_password(hash_password("second password").unwrap(), Some(&ia.id), true).unwrap();
        still(&s, "a password change");
        // only a removed password (the reset) ends the table
        s.remove_password().unwrap();
        assert!(s.tailscale_identities().is_empty());
    }
}
