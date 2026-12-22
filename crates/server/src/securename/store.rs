//! What the Secure address keeps on the box: `<state dir>/secure-address/` (mode 0700), every file 0600 and written atomically
//! (`skyctl_access::store::write_private`: a temporary file next to it, mode 0600 from the first byte, flushed, renamed).
//!
//! * `relay-ed25519.pk8`: the key that signs the requests to the relay. Made here, never sent anywhere, never in a status, a log or an answer.
//! * `acme-account-<env>.json`: the ACME account (its key) at Let's Encrypt, one per environment (`staging`, `production`).
//! * `cert-<env>/current.json` and `cert-<env>/<generation>/{fullchain.pem,privkey.pem}`: the certificate in use and the one before it. A new one is
//!   written in full first and `current.json` is switched last, so a cut at any moment leaves the old one in use.
//! * `settings.json` (what the person chose) and `state.json` (what the machine remembers: the name, the last address sent, a challenge still published,
//!   the failures and the next attempt).
//!
//! These files are secrets like `auth.json` (ADR 0064): the diagnostic bundle never reads them, a backup of the state folder carries them, and a copy of the
//! folder on a second box would be two boxes with one key (the relay refuses the second registration of a name: the owner forgets and registers again).

use ring::signature::{Ed25519KeyPair, KeyPair};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

pub const DIR: &str = "secure-address";

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Settings {
    pub version: u32,
    /// Nothing is asked of anybody until the person turns this on.
    pub enabled: bool,
    /// Let's Encrypt production (a certificate browsers trust). Off by default: the staging one is not trusted by any browser.
    pub production: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { version: 1, enabled: false, production: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Persisted {
    /// The id the relay chose (12 characters).
    pub id: Option<String>,
    /// The name the relay gave the box (`<id>.<zone>`), once registered.
    pub name: Option<String>,
    /// The last private address the relay was told.
    pub address: Option<String>,
    /// When it was told (Unix seconds), to tell it again now and then.
    pub address_sent_at: Option<i64>,
    /// A DNS-01 value was published and not yet removed: removed first thing after a restart.
    pub challenge_pending: bool,
    /// Failed attempts in a row, and when the next one may start (Unix seconds).
    pub failures: u32,
    pub next_attempt: Option<i64>,
    /// Propagation timeouts in a row (the values were not yet in public DNS): the first few retry soon, then the back-off ladder applies.
    #[serde(default)]
    pub propagation_failures: u32,
    /// The key of the last error (never its detail), kept over a restart so the screen is not blank until the next try.
    pub last_error_key: Option<String>,
}

/// The certificate in use: what `current.json` says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CertMeta {
    pub generation: String,
    pub names: Vec<String>,
    pub not_before: i64,
    pub not_after: i64,
}

/// The files of a certificate in use: the interface the TLS listener (slice H3) reads. Paths only, never the key's bytes.
#[derive(Clone, Debug, PartialEq)]
pub struct CertFiles {
    pub fullchain: PathBuf,
    pub private_key: PathBuf,
    pub names: Vec<String>,
    pub not_before: i64,
    pub not_after: i64,
    pub production: bool,
}

pub struct Store {
    dir: PathBuf,
}

fn env_word(production: bool) -> &'static str {
    if production { "production" } else { "staging" }
}

impl Store {
    pub fn open(state_dir: &Path) -> std::io::Result<Store> {
        let dir = state_dir.join(DIR);
        make_private_dir(&dir)?;
        Ok(Store { dir })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    fn read<T: for<'de> Deserialize<'de>>(&self, name: &str) -> Option<T> {
        serde_json::from_slice(&std::fs::read(self.dir.join(name)).ok()?).ok()
    }

    fn write<T: Serialize>(&self, name: &str, v: &T) -> std::io::Result<()> {
        let bytes = serde_json::to_vec_pretty(v).map_err(std::io::Error::other)?;
        skyctl_access::store::write_private(&self.dir.join(name), &bytes)
    }

    pub fn settings(&self) -> Settings {
        self.read("settings.json").unwrap_or_default()
    }

    pub fn set_settings(&self, s: &Settings) -> std::io::Result<()> {
        self.write("settings.json", s)
    }

    pub fn persisted(&self) -> Persisted {
        self.read("state.json").unwrap_or_default()
    }

    pub fn set_persisted(&self, p: &Persisted) -> std::io::Result<()> {
        self.write("state.json", p)
    }

    /// The relay-signing key: read, or made now. A file the group or others can read is a file that was copied or changed by hand: its mode is put back
    /// to 0600 and the fact is logged (the key itself is not judged unsafe: the folder is 0700 and the machine is the box).
    pub fn relay_key(&self) -> Result<Ed25519KeyPair, String> {
        let p = self.dir.join("relay-ed25519.pk8");
        match std::fs::read(&p) {
            Ok(bytes) => {
                tighten(&p);
                Ed25519KeyPair::from_pkcs8(&bytes).map_err(|_| "the relay key file is damaged".to_string())
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                let doc = Ed25519KeyPair::generate_pkcs8(&ring::rand::SystemRandom::new()).map_err(|_| "no random numbers".to_string())?;
                skyctl_access::store::write_private(&p, doc.as_ref()).map_err(|e| format!("the relay key could not be saved: {e}"))?;
                Ed25519KeyPair::from_pkcs8(doc.as_ref()).map_err(|_| "the new relay key is not usable".to_string())
            }
            Err(e) => Err(format!("the relay key could not be read: {e}")),
        }
    }

    pub fn public_key(&self) -> Result<Vec<u8>, String> {
        Ok(self.relay_key()?.public_key().as_ref().to_vec())
    }

    pub fn acme_credentials(&self, production: bool) -> Option<String> {
        let p = self.dir.join(format!("acme-account-{}.json", env_word(production)));
        let t = std::fs::read_to_string(&p).ok()?;
        tighten(&p);
        Some(t)
    }

    pub fn set_acme_credentials(&self, production: bool, json: &str) -> std::io::Result<()> {
        skyctl_access::store::write_private(&self.dir.join(format!("acme-account-{}.json", env_word(production))), json.as_bytes())
    }

    fn cert_dir(&self, production: bool) -> PathBuf {
        self.dir.join(format!("cert-{}", env_word(production)))
    }

    /// The certificate in use for an environment, if its files are all there.
    pub fn current(&self, production: bool) -> Option<CertFiles> {
        let d = self.cert_dir(production);
        let m: CertMeta = serde_json::from_slice(&std::fs::read(d.join("current.json")).ok()?).ok()?;
        let g = d.join(&m.generation);
        let (fullchain, private_key) = (g.join("fullchain.pem"), g.join("privkey.pem"));
        if !fullchain.is_file() || !private_key.is_file() || m.generation.contains(['/', '.']) {
            return None;
        }
        tighten(&private_key);
        Some(CertFiles { fullchain, private_key, names: m.names, not_before: m.not_before, not_after: m.not_after, production })
    }

    /// Saves a new certificate and switches to it last; the generation before the previous one is deleted.
    pub fn install(&self, production: bool, chain_pem: &str, key_pem: &str, names: Vec<String>, not_before: i64, not_after: i64, now: i64) -> std::io::Result<CertFiles> {
        let d = self.cert_dir(production);
        make_private_dir(&d)?;
        let generation = format!("g{now}-{}", &skyctl_access::new_secret()[..6].replace(['-', '_'], "x"));
        let g = d.join(&generation);
        make_private_dir(&g)?;
        skyctl_access::store::write_private(&g.join("privkey.pem"), key_pem.as_bytes())?;
        skyctl_access::store::write_private(&g.join("fullchain.pem"), chain_pem.as_bytes())?;
        let before: Option<CertMeta> = std::fs::read(d.join("current.json")).ok().and_then(|b| serde_json::from_slice(&b).ok());
        let meta = CertMeta { generation: generation.clone(), names, not_before, not_after };
        skyctl_access::store::write_private(&d.join("current.json"), &serde_json::to_vec_pretty(&meta).map_err(std::io::Error::other)?)?;
        // keep the one that was in use until now (a listener may still hold it open); remove every other folder
        for e in std::fs::read_dir(&d)?.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if e.path().is_dir() && n != generation && Some(&n) != before.as_ref().map(|b| &b.generation) {
                let _ = std::fs::remove_dir_all(e.path());
            }
        }
        self.current(production).ok_or_else(|| std::io::Error::other("the certificate just saved cannot be read back"))
    }

    /// Removes everything: the key, the accounts, the certificates, the state (Forget). The settings stay.
    pub fn forget(&self) -> std::io::Result<()> {
        for e in std::fs::read_dir(&self.dir)?.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n == "settings.json" {
                continue;
            }
            if e.path().is_dir() {
                std::fs::remove_dir_all(e.path())?;
            } else {
                std::fs::remove_file(e.path())?;
            }
        }
        Ok(())
    }
}

fn make_private_dir(p: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(p)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o700))?;
    }
    Ok(())
}

/// Puts a secret file back to 0600 if anything else can read it.
fn tighten(p: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(m) = std::fs::metadata(p) {
            if m.permissions().mode() & 0o077 != 0 {
                log::warn!("secure address: {} could be read by others; its mode is set back to 0600", p.display());
                let _ = std::fs::set_permissions(p, std::fs::Permissions::from_mode(0o600));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("skyctl-securename-{name}-{}", skyctl_access::new_secret()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[cfg(unix)]
    fn mode(p: &Path) -> u32 {
        use std::os::unix::fs::PermissionsExt;
        std::fs::metadata(p).unwrap().permissions().mode() & 0o777
    }

    #[cfg(unix)]
    #[test]
    fn every_secret_is_0600_in_a_0700_folder_and_a_loose_mode_is_tightened() {
        let root = tmp("perm");
        let s = Store::open(&root).unwrap();
        assert_eq!(mode(s.dir()), 0o700);
        let k1 = s.public_key().unwrap();
        assert_eq!(mode(&s.dir().join("relay-ed25519.pk8")), 0o600);
        assert_eq!(k1, s.public_key().unwrap(), "the key is made once");
        s.set_acme_credentials(false, "{}").unwrap();
        assert_eq!(mode(&s.dir().join("acme-account-staging.json")), 0o600);
        let c = s.install(false, "chain", "key", vec!["a.example".into()], 10, 100, 50).unwrap();
        assert_eq!(mode(&c.private_key), 0o600);
        assert_eq!(mode(&c.fullchain), 0o600);
        assert_eq!(mode(c.private_key.parent().unwrap()), 0o700);
        // a copy made by hand with a loose mode
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(s.dir().join("relay-ed25519.pk8"), std::fs::Permissions::from_mode(0o644)).unwrap();
        assert_eq!(k1, s.public_key().unwrap());
        assert_eq!(mode(&s.dir().join("relay-ed25519.pk8")), 0o600);
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn a_new_certificate_replaces_the_old_one_and_keeps_one_generation_back() {
        let root = tmp("gen");
        let s = Store::open(&root).unwrap();
        let a = s.install(false, "c1", "k1", vec![], 1, 2, 100).unwrap();
        let b = s.install(false, "c2", "k2", vec![], 1, 2, 200).unwrap();
        let c = s.install(false, "c3", "k3", vec![], 1, 2, 300).unwrap();
        assert_eq!(std::fs::read_to_string(&c.fullchain).unwrap(), "c3");
        assert!(b.fullchain.is_file(), "the one before stays for a listener that still holds it");
        assert!(!a.fullchain.exists());
        assert_eq!(s.current(false).unwrap().fullchain, c.fullchain);
        assert!(s.current(true).is_none(), "the production folder is separate");
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn forget_removes_every_secret_and_keeps_the_settings() {
        let root = tmp("forget");
        let s = Store::open(&root).unwrap();
        s.set_settings(&Settings { version: 1, enabled: true, production: false }).unwrap();
        let _ = s.public_key().unwrap();
        s.install(false, "c", "k", vec![], 1, 2, 1).unwrap();
        s.forget().unwrap();
        assert!(s.current(false).is_none());
        assert!(!s.dir().join("relay-ed25519.pk8").exists());
        assert!(s.settings().enabled);
        let _ = std::fs::remove_dir_all(root);
    }
}
