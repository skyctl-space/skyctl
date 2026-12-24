//! Pairing grants and one-use tickets, in memory only (ADR 0065, decision 5).
//!
//! A grant is made by an admin: a 128-bit secret (for the QR code, in a URL fragment) and a 6-digit code (for typing). They are ONE grant:
//! 5 minutes, used once, burned after 5 wrong tries from any address. A grant gives the role `device`, never more. Nothing here is written to a
//! disk, a log or the journal; a restart of the server forgets every grant (a person makes a new one).

use crate::{ct_eq, new_id, random_bytes, sha_hex};
use std::sync::Mutex;
use std::time::{Duration, Instant};

pub const LIFETIME: Duration = Duration::from_secs(300);
pub const MAX_WRONG_TRIES: u8 = 5;
/// Grants waiting at once (an admin makes one at a time; a flood is refused).
pub const MAX_WAITING: usize = 8;
/// How long a finished grant is remembered, so the page that made it can still read how it ended.
const KEEP_AFTER: Duration = Duration::from_secs(3600);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GrantState {
    Waiting,
    Used,
    Expired,
    Burned,
}

impl GrantState {
    pub fn as_str(self) -> &'static str {
        match self {
            GrantState::Waiting => "waiting",
            GrantState::Used => "used",
            GrantState::Expired => "expired",
            GrantState::Burned => "burned",
        }
    }
}

struct Grant {
    id: String,
    code: String,
    secret_hash: String,
    label: String,
    /// What a key for another box's page gets (ADR 0093). Set: the grant is for such a page and nothing else.
    page_rights: Option<String>,
    expires: Instant,
    /// Wrong 6-digit codes seen while this grant waited (any address) and wrong QR secrets for it. The two forms are counted APART: anyone on the
    /// network can type five wrong codes, and that must not also kill the 128-bit secret that only the owner's phone has (review of #507, M1).
    code_wrong: u8,
    secret_wrong: u8,
    used: bool,
    cancelled: bool,
    device: Option<String>,
}

impl Grant {
    fn code_dead(&self) -> bool {
        self.code_wrong >= MAX_WRONG_TRIES
    }
    fn secret_dead(&self) -> bool {
        self.secret_wrong >= MAX_WRONG_TRIES
    }
    fn state(&self, now: Instant) -> GrantState {
        if self.used {
            GrantState::Used
        } else if self.cancelled || (self.code_dead() && self.secret_dead()) {
            GrantState::Burned
        } else if now >= self.expires {
            GrantState::Expired
        } else {
            GrantState::Waiting
        }
    }
}

/// What an admin gets when a grant is made.
#[derive(Debug, Clone)]
pub struct Made {
    pub id: String,
    pub code: String,
    /// The QR secret: shown once, as `<id>.<secret>` in the fragment of a URL.
    pub secret: String,
    pub expires_in: Duration,
}

#[derive(Default)]
pub struct Pairing {
    grants: Mutex<Vec<Grant>>,
}

#[derive(Debug, PartialEq, Eq)]
pub enum MakeError {
    TooMany,
}

/// A grant that was redeemed: what the new device is called.
#[derive(Debug, PartialEq, Eq)]
pub struct Claimed {
    pub id: String,
    pub label: String,
    /// See [`Pairing::make_for_page`].
    pub page_rights: Option<String>,
}

impl Pairing {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Grant>> {
        self.grants.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A new grant. `label` is what the admin called it (the claiming device names itself when it claims).
    pub fn make(&self, label: &str, now: Instant) -> Result<Made, MakeError> {
        self.make_for_page(label, None, now)
    }

    /// Like [`Pairing::make`]; with `page_rights`, a grant for another box's page, whose key gets those rights (ADR 0093).
    pub fn make_for_page(&self, label: &str, page_rights: Option<&str>, now: Instant) -> Result<Made, MakeError> {
        let mut g = self.lock();
        g.retain(|x| now < x.expires + KEEP_AFTER);
        if g.iter().filter(|x| x.state(now) == GrantState::Waiting).count() >= MAX_WAITING {
            return Err(MakeError::TooMany);
        }
        // a code no waiting grant has
        let code = loop {
            let n = u32::from_le_bytes(random_bytes::<4>()) % 1_000_000;
            let c = format!("{n:06}");
            if !g.iter().any(|x| x.state(now) == GrantState::Waiting && x.code == c) {
                break c;
            }
        };
        let secret = crate::new_secret()[..22].to_string(); // 22 base64 characters carry 132 bits: a 128-bit secret
        let id = new_id("p_");
        g.push(Grant { id: id.clone(), code: code.clone(), secret_hash: sha_hex(&secret), label: label.to_string(), page_rights: page_rights.map(str::to_string), expires: now + LIFETIME, code_wrong: 0, secret_wrong: 0, used: false, cancelled: false, device: None });
        Ok(Made { id, code, secret, expires_in: LIFETIME })
    }

    /// Redeems a typed code. A wrong code counts against the CODE of every waiting grant (nobody says which grant they meant), so five wrong tries
    /// from any addresses kill the codes (not the QR secrets). One generic failure: the caller cannot tell wrong from expired from burned.
    pub fn claim_code(&self, code: &str, now: Instant) -> Result<Claimed, ()> {
        let mut g = self.lock();
        let mut hit = None;
        for (i, x) in g.iter().enumerate() {
            // every waiting grant is compared, whatever the answer
            if ct_eq(x.code.as_bytes(), code.as_bytes()) && x.state(now) == GrantState::Waiting && !x.code_dead() {
                hit = Some(i);
            }
        }
        match hit {
            Some(i) => {
                g[i].used = true;
                Ok(Claimed { id: g[i].id.clone(), label: g[i].label.clone(), page_rights: g[i].page_rights.clone() })
            }
            None => {
                for x in g.iter_mut().filter(|x| x.state(now) == GrantState::Waiting) {
                    x.code_wrong = x.code_wrong.saturating_add(1);
                }
                Err(())
            }
        }
    }

    /// Redeems the QR secret of grant `id`. A wrong secret counts against that grant only.
    pub fn claim_secret(&self, id: &str, secret: &str, now: Instant) -> Result<Claimed, ()> {
        let mut g = self.lock();
        let h = sha_hex(secret);
        let Some(x) = g.iter_mut().find(|x| x.id == id) else { return Err(()) };
        if x.state(now) != GrantState::Waiting || x.secret_dead() {
            return Err(());
        }
        if ct_eq(x.secret_hash.as_bytes(), h.as_bytes()) {
            x.used = true;
            Ok(Claimed { id: x.id.clone(), label: x.label.clone(), page_rights: x.page_rights.clone() })
        } else {
            x.secret_wrong = x.secret_wrong.saturating_add(1);
            Err(())
        }
    }

    /// Records which device a used grant made (its session's id).
    pub fn set_device(&self, id: &str, device: &str) {
        if let Some(x) = self.lock().iter_mut().find(|x| x.id == id) {
            x.device = Some(device.to_string());
        }
    }

    pub fn state(&self, id: &str, now: Instant) -> Option<(GrantState, Option<String>)> {
        self.lock().iter().find(|x| x.id == id).map(|x| (x.state(now), x.device.clone()))
    }

    /// Cancels a waiting grant. False when there is none waiting by that id.
    pub fn cancel(&self, id: &str, now: Instant) -> bool {
        let mut g = self.lock();
        match g.iter_mut().find(|x| x.id == id && x.state(now) == GrantState::Waiting) {
            Some(x) => {
                x.cancelled = true;
                true
            }
            None => false,
        }
    }

    /// The newest grant that is still waiting or was ended in the last minute: what `status.pairing` shows.
    pub fn latest(&self, now: Instant) -> Option<(String, GrantState)> {
        let g = self.lock();
        g.iter().rev().find(|x| x.state(now) == GrantState::Waiting || now < x.expires + Duration::from_secs(60)).map(|x| (x.id.clone(), x.state(now)))
    }

    pub fn waiting(&self, now: Instant) -> usize {
        self.lock().iter().filter(|x| x.state(now) == GrantState::Waiting).count()
    }
}

// ---------------------------------------------------------------------------------------------------------------------------------- tickets

/// How long a WebSocket ticket lives.
pub const TICKET_LIFETIME: Duration = Duration::from_secs(30);
const MAX_TICKETS: usize = 256;

/// One-use tickets (`/api/ws?ticket=`). Kept as hashes, so a memory dump holds no usable ticket.
pub struct Tickets<T: Clone> {
    map: Mutex<Vec<(String, Instant, String, T)>>,
}

impl<T: Clone> Default for Tickets<T> {
    fn default() -> Self {
        Tickets { map: Mutex::new(Vec::new()) }
    }
}

impl<T: Clone> Tickets<T> {
    /// A ticket for ONE path (`/api/ws`, `/stream.mjpg`): it is refused anywhere else.
    pub fn issue(&self, who: T, path: &str, now: Instant) -> String {
        let ticket = crate::new_secret()[..32].to_string();
        let mut m = self.map.lock().unwrap_or_else(|p| p.into_inner());
        m.retain(|(_, exp, _, _)| *exp > now);
        while m.len() >= MAX_TICKETS {
            m.remove(0);
        }
        m.push((sha_hex(&ticket), now + TICKET_LIFETIME, path.to_string(), who));
        ticket
    }

    /// Redeems a ticket: it works once, for 30 s, for the path it was made for. A ticket shown at another path is used up and refused.
    pub fn redeem(&self, ticket: &str, path: &str, now: Instant) -> Option<T> {
        let h = sha_hex(ticket);
        let mut m = self.map.lock().unwrap_or_else(|p| p.into_inner());
        m.retain(|(_, exp, _, _)| *exp > now);
        let mut at = None;
        for (i, (th, _, _, _)) in m.iter().enumerate() {
            if ct_eq(th.as_bytes(), h.as_bytes()) {
                at = Some(i);
            }
        }
        at.map(|i| m.remove(i)).filter(|(_, _, p, _)| p == path).map(|(_, _, _, who)| who)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn secs(n: u64) -> Duration {
        Duration::from_secs(n)
    }

    #[test]
    fn a_code_works_once() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        assert_eq!(m.code.len(), 6);
        assert!(m.code.chars().all(|c| c.is_ascii_digit()));
        assert!(p.claim_code(&m.code, t0 + secs(5)).is_ok());
        assert!(p.claim_code(&m.code, t0 + secs(6)).is_err(), "a used code cannot be replayed");
        assert_eq!(p.state(&m.id, t0 + secs(7)).unwrap().0, GrantState::Used);
    }

    #[test]
    fn the_secret_and_the_code_are_one_grant() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        assert_eq!(m.secret.len(), 22);
        assert!(p.claim_secret(&m.id, &m.secret, t0).is_ok());
        // the code of a grant that was used by its secret is dead too
        assert!(p.claim_code(&m.code, t0).is_err());
        let m2 = p.make("tablet", t0).unwrap();
        assert!(p.claim_code(&m2.code, t0).is_ok());
        assert!(p.claim_secret(&m2.id, &m2.secret, t0).is_err());
    }

    #[test]
    fn a_grant_lives_five_minutes() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        assert!(p.claim_code(&m.code, t0 + secs(299)).is_ok());
        let m = p.make("phone", t0).unwrap();
        assert!(p.claim_code(&m.code, t0 + secs(300)).is_err());
        assert_eq!(p.state(&m.id, t0 + secs(301)).unwrap().0, GrantState::Expired);
        let m = p.make("phone", t0).unwrap();
        assert!(p.claim_secret(&m.id, &m.secret, t0 + secs(300)).is_err());
    }

    #[test]
    fn five_wrong_codes_from_anywhere_kill_the_code_and_never_the_qr_secret() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        let wrong = if m.code == "000000" { "000001" } else { "000000" };
        for _ in 0..4 {
            assert!(p.claim_code(wrong, t0).is_err());
        }
        assert_eq!(p.state(&m.id, t0).unwrap().0, GrantState::Waiting);
        assert!(p.claim_code(wrong, t0).is_err());
        assert!(p.claim_code(&m.code, t0).is_err(), "the right code after the fifth wrong try");
        assert_eq!(p.state(&m.id, t0).unwrap().0, GrantState::Waiting, "the grant is not burned: its QR secret is alive");
        assert!(p.claim_secret(&m.id, &m.secret, t0).is_ok(), "five wrong codes from anyone must not kill the owner's QR code");
    }

    #[test]
    fn a_grant_whose_code_and_secret_are_both_spent_is_burned() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        for _ in 0..5 {
            let _ = p.claim_code("999999x", t0);
            let _ = p.claim_secret(&m.id, "wrong-secret-wrong-secret", t0);
        }
        assert_eq!(p.state(&m.id, t0).unwrap().0, GrantState::Burned);
        assert!(p.claim_code(&m.code, t0).is_err() && p.claim_secret(&m.id, &m.secret, t0).is_err());
    }

    #[test]
    fn four_wrong_tries_then_the_right_code_still_works() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let m = p.make("phone", t0).unwrap();
        let wrong = if m.code == "123456" { "123457" } else { "123456" };
        for _ in 0..4 {
            let _ = p.claim_code(wrong, t0);
        }
        assert!(p.claim_code(&m.code, t0).is_ok());
    }

    #[test]
    fn a_wrong_secret_counts_against_its_grant_only() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let a = p.make("a", t0).unwrap();
        let b = p.make("b", t0).unwrap();
        for _ in 0..5 {
            assert!(p.claim_secret(&a.id, "wrong-secret-wrong-secret", t0).is_err());
        }
        assert!(p.claim_secret(&a.id, &a.secret, t0).is_err(), "five wrong secrets end that secret");
        assert!(p.claim_code(&a.code, t0).is_ok(), "the code of the same grant was never guessed at");
        assert!(p.claim_secret(&b.id, &b.secret, t0).is_ok());
        assert!(p.claim_secret("p_nothing", &b.secret, t0).is_err());
    }

    #[test]
    fn two_waiting_grants_never_share_a_code_and_the_number_is_capped() {
        let p = Pairing::default();
        let t0 = Instant::now();
        let mut codes = std::collections::HashSet::new();
        for _ in 0..MAX_WAITING {
            assert!(codes.insert(p.make("x", t0).unwrap().code));
        }
        assert_eq!(p.make("x", t0).unwrap_err(), MakeError::TooMany);
        // an ended one makes room
        assert!(p.make("x", t0 + secs(301)).is_ok());
    }

    #[test]
    fn a_grant_can_be_cancelled_and_the_latest_is_reported() {
        let p = Pairing::default();
        let t0 = Instant::now();
        assert!(p.latest(t0).is_none());
        let m = p.make("x", t0).unwrap();
        assert_eq!(p.latest(t0).unwrap(), (m.id.clone(), GrantState::Waiting));
        assert!(p.cancel(&m.id, t0));
        assert!(!p.cancel(&m.id, t0));
        assert!(p.claim_code(&m.code, t0).is_err());
        assert_eq!(p.latest(t0).unwrap().1, GrantState::Burned);
        assert!(p.latest(t0 + secs(2000)).is_none());
    }

    #[test]
    fn a_ticket_works_once_for_thirty_seconds() {
        let t = Tickets::<String>::default();
        let t0 = Instant::now();
        let a = t.issue("me".to_string(), "/api/ws", t0);
        assert_eq!(t.redeem(&a, "/api/ws", t0 + secs(1)), Some("me".to_string()));
        assert_eq!(t.redeem(&a, "/api/ws", t0 + secs(2)), None, "used");
        let b = t.issue("me".to_string(), "/api/ws", t0);
        assert_eq!(t.redeem(&b, "/api/ws", t0 + secs(30)), None, "expired");
        assert_eq!(t.redeem("not a ticket", "/api/ws", t0), None);
        let c = t.issue("me".to_string(), "/api/ws", t0);
        assert_eq!(t.redeem(&c, "/api/status", t0), None, "another path: refused, and used up");
        assert_eq!(t.redeem(&c, "/api/ws", t0), None);
    }

    #[test]
    fn the_ticket_table_is_capped() {
        let t = Tickets::<u8>::default();
        let t0 = Instant::now();
        let first = t.issue(0, "/p", t0);
        for _ in 0..MAX_TICKETS + 10 {
            t.issue(1, "/p", t0);
        }
        assert_eq!(t.redeem(&first, "/p", t0), None);
    }
}
