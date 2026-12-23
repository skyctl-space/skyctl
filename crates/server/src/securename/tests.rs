//! The tests of the Secure address, the box's side: the real state machine, store, relay client and ACME client against an in-process relay and an
//! in-process ACME server (`fakes.rs`). No real internet, no real certificate authority. What only the real relay and Let's Encrypt can show is listed in
//! the pull request; `scripts/sim/secure-address-pebble.sh` runs the same client against Pebble (opt-in, `#[ignore]`).

use super::fakes::*;
use super::store::Store;
use super::*;
use std::path::PathBuf;

fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("skyctl-secure-{name}-{}-{}", std::process::id(), skyctl_access::new_id("")));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn id_of(w: &World) -> String {
    Store::open(&w.dir).unwrap().persisted().id.expect("registered")
}

struct World {
    dir: PathBuf,
    host: Arc<TestHost>,
    relay: FakeRelay,
    acme: FakeAcme,
    dns: Arc<FakeDns>,
    journal: Arc<Journal>,
}

impl World {
    async fn new(name: &str) -> World {
        let host = TestHost::new();
        let relay = fake_relay(host.clone()).await;
        let acme = fake_acme(&relay).await;
        let dns = FakeDns::new(&relay);
        World { dir: tmp(name), host, relay, acme, dns, journal: Arc::new(Journal::default()) }
    }

    fn cfg(&self) -> Config {
        Config { relay_url: self.relay.url.clone(), acme_url: Some(self.acme.url.clone()), poll: Duration::from_millis(50), clock_wait: Duration::from_millis(50), backoff_base: 300, resend_after: 12 * 3600, dns: self.dns.clone(), dns_waits: dns::Waits { interval: Duration::from_millis(5), cap: Duration::from_millis(60), settle: Duration::from_millis(5) }, propagation_retry: 120 }
    }

    /// A box started on this folder (a second call is a restart).
    fn start(&self) -> SecureName {
        SecureName::open(&self.dir, self.host.clone(), Some(self.journal.clone()), self.cfg())
    }

    fn relay_calls(&self) -> Vec<String> {
        self.relay.state.lock().unwrap().calls.clone()
    }

    fn txt(&self) -> Vec<String> {
        self.relay.state.lock().unwrap().boxes.values().flat_map(|b| b.txt.clone()).collect()
    }

    /// Everything a person, a page or a log could be shown: the status, the answer of the GET, the journal.
    fn shown(&self, n: &SecureName) -> String {
        format!("{}\n{}\n{}", serde_json::to_string(&n.status()).unwrap(), n.view(), self.journal.since(0, 2000).events.iter().map(|e| e.to_string()).collect::<Vec<_>>().join("\n"))
    }
}

async fn issued(w: &World) -> SecureName {
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued, "{:?}", n.status());
    n
}

#[tokio::test]
async fn nothing_is_sent_anywhere_until_it_is_turned_on() {
    let w = World::new("off").await;
    let n = w.start();
    assert!(n.status().is_none(), "absent while off and never turned on");
    n.step().await;
    n.step().await;
    assert!(w.relay_calls().is_empty() && w.acme.state.lock().unwrap().calls.is_empty());
    assert!(n.certificate().is_none());
    assert!(!w.dir.join(store::DIR).join("relay-ed25519.pk8").exists(), "not even a key is made");
    // the default handle (no folder at all) does nothing and says why
    let d = SecureName::default();
    assert!(!d.available());
    assert_eq!(d.set(Some(true), None), Err(Refuse(503, "error.secure_address.not_here")));
    d.step().await;
}

#[tokio::test]
async fn enabling_registers_publishes_the_address_orders_and_cleans_up_its_challenge() {
    let w = World::new("issue").await;
    let n = issued(&w).await;
    let st = n.status().unwrap();
    let id = id_of(&w);
    assert_eq!(st.name.as_deref(), Some(format!("{id}.{ZONE}").as_str()));
    assert!(!id.is_empty());
    assert!(!st.production, "staging unless production was chosen");
    assert!(st.expires.is_some() && st.last_error.is_none());
    let rs = w.relay.state.lock().unwrap();
    assert_eq!(rs.boxes[&id].address.as_deref(), Some("192.168.1.20"));
    assert!(rs.boxes[&id].txt.is_empty(), "the challenge value is removed once the order is done");
    let calls = rs.calls.clone();
    drop(rs);
    let pos = |what: &str| calls.iter().position(|c| c == what).unwrap_or_else(|| panic!("{what} is not in {calls:?}"));
    assert!(pos("POST /v1/register") < pos("PUT /v1/address"));
    assert!(pos("PUT /v1/address") < pos("PUT /v1/challenge"));
    assert!(pos("PUT /v1/challenge") < pos("DELETE /v1/challenge"));
    assert_eq!(calls.iter().filter(|c| *c == "PUT /v1/challenge").count(), 2, "the name and its wildcard: two values for one label");
    assert!(proto::id_ok(&id));
    // the certificate: a chain and the key made here, for the name and its wildcard
    let c = n.certificate().expect("the certificate for the listener");
    assert_eq!(c.names, vec![format!("{id}.{ZONE}"), format!("*.{id}.{ZONE}")]);
    let chain = std::fs::read_to_string(&c.fullchain).unwrap();
    assert_eq!(chain.matches("BEGIN CERTIFICATE").count(), 2);
    assert!(std::fs::read_to_string(&c.private_key).unwrap().contains("PRIVATE KEY"));
    assert_eq!(parse_validity(&chain).map(|v| v.1), Some(c.not_after));
    // the answer of one DNS-01 check was the real one: the fake authority only validates a value it finds at the relay
    assert_eq!(w.acme.state.lock().unwrap().accounts_created, 1);
    // a certificate in use is announced to the listener
    assert!(*n.subscribe().borrow() > 0);
}

#[cfg(unix)]
#[tokio::test]
async fn every_secret_file_is_0600_in_a_0700_folder() {
    use std::os::unix::fs::PermissionsExt;
    let w = World::new("perm").await;
    let _n = issued(&w).await;
    let root = w.dir.join(store::DIR);
    let mut checked = 0;
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        let m = std::fs::metadata(&d).unwrap().permissions().mode() & 0o777;
        assert_eq!(m, 0o700, "{}", d.display());
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else {
                assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600, "{}", p.display());
                checked += 1;
            }
        }
    }
    assert!(checked >= 6, "{checked} files: settings, state, relay key, account, current.json, the key and the chain");
}

#[tokio::test]
async fn no_key_token_or_challenge_value_is_in_a_status_an_answer_or_the_journal() {
    let w = World::new("secrets").await;
    let n = issued(&w).await;
    let store = Store::open(&w.dir).unwrap();
    let c = n.certificate().unwrap();
    let key_pem = std::fs::read_to_string(&c.private_key).unwrap();
    let body_line = key_pem.lines().nth(1).unwrap().to_string();
    let pk8 = proto::b64_encode(&std::fs::read(w.dir.join(store::DIR).join("relay-ed25519.pk8")).unwrap());
    let acct = store.acme_credentials(false).unwrap();
    let acct_key = serde_json::from_str::<Value>(&acct).unwrap()["key_pkcs8"].as_str().unwrap().to_string();
    let shown = w.shown(&n);
    for secret in [body_line.as_str(), pk8.as_str(), acct_key.as_str(), "PRIVATE KEY", "BEGIN"] {
        assert!(!shown.contains(secret), "{secret} is shown:\n{shown}");
    }
    // nor the box's address, the relay's public key or a challenge value (the public key is not secret, but there is no reason to show it)
    assert!(!shown.contains("192.168.1.20") && !shown.contains(&proto::b64_encode(&store.public_key().unwrap())), "{shown}");
    // a failure is shown by its key only, never by the library's text
    w.acme.state.lock().unwrap().break_validation = true;
    w.host.advance_days(70);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Error);
    let shown = w.shown(&n);
    assert!(shown.contains("error.secure_address.acme_failed") && !shown.contains("urn:ietf") && !shown.contains("invalid order"), "{shown}");
}

#[tokio::test]
async fn a_certificate_is_renewed_when_less_than_a_third_of_its_life_is_left_and_the_account_is_reused() {
    let w = World::new("renew").await;
    let n = issued(&w).await;
    let first = n.certificate().unwrap();
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1, "a healthy certificate is left alone");
    w.host.advance_days(59);
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1, "59 days into 90: 31 left, not yet");
    w.host.advance_days(2);
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 2, "61 days into 90: renewed");
    let second = n.certificate().unwrap();
    assert!(second.not_after > first.not_after && second.fullchain != first.fullchain);
    assert_eq!(n.status().unwrap().state, State::Issued);
    assert_eq!(w.acme.state.lock().unwrap().accounts_created, 1, "one ACME account, kept");
    assert!(w.txt().is_empty());
    assert!(w.journal.since(0, 2000).events.iter().any(|e| e["event"] == "secure_address_issued" && e["detail"]["renewal"] == true));
}

#[tokio::test]
async fn a_47_day_certificate_is_renewed_with_14_days_in_hand() {
    let w = World::new("short").await;
    w.acme.state.lock().unwrap().lifetime_days = 47;
    let n = issued(&w).await;
    w.host.advance_days(30);
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1, "30 days into 47: 17 left, more than a third (15.7)");
    w.host.advance_days(2);
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 2, "32 days into 47: 15 left, a third is 15.7");
}

#[tokio::test]
async fn an_untrusted_clock_orders_nothing_and_calls_nobody() {
    let w = World::new("clock").await;
    w.host.trusted.store(false, Ordering::SeqCst);
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::WaitingForClock);
    assert_eq!(st.last_error.unwrap().key, "error.secure_address.clock");
    assert!(w.relay_calls().is_empty() && w.acme.state.lock().unwrap().calls.is_empty());
    // also a renewal that has come due waits for the clock
    w.host.trusted.store(true, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued);
    w.host.advance_days(80);
    w.host.trusted.store(false, Ordering::SeqCst);
    let orders = w.acme.state.lock().unwrap().orders.len();
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::WaitingForClock);
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), orders);
}

#[tokio::test]
async fn with_no_relay_it_reports_the_reason_backs_off_and_does_not_storm() {
    let w = World::new("down").await;
    w.relay.state.lock().unwrap().down = true;
    let n = w.start();
    n.set(Some(true), None).unwrap();
    let wait = n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::Error);
    assert_eq!(st.last_error.as_ref().unwrap().key, "error.secure_address.relay_unreachable");
    assert!(!st.last_error.unwrap().text.is_empty());
    assert_eq!(wait, Duration::from_secs(300), "the first back-off is five minutes");
    let calls = w.relay_calls().len();
    // asked again at once (a wake-up): nothing is sent while the back-off holds
    n.step().await;
    n.step().await;
    assert_eq!(w.relay_calls().len(), calls);
    // a restart does not forget the back-off either
    let n2 = w.start();
    assert_eq!(n2.status().unwrap().state, State::Error, "the last error is still shown after a restart");
    n2.step().await;
    assert_eq!(w.relay_calls().len(), calls);
    // the second failure waits three times longer
    w.host.advance_days(1);
    assert_eq!(n2.step().await, Duration::from_secs(900));
    // the relay comes back: the next try after the wait succeeds
    w.relay.state.lock().unwrap().down = false;
    w.host.now.fetch_add(901, Ordering::SeqCst);
    n2.step().await;
    assert_eq!(n2.status().unwrap().state, State::Issued, "{:?}", n2.status());
    assert!(n2.status().unwrap().last_error.is_none());
}

#[tokio::test]
async fn a_refusal_of_the_relay_has_its_own_message_and_a_rate_limit_too() {
    let w = World::new("refuse").await;
    w.relay.state.lock().unwrap().refuse = Some((429, "rate_limited".into()));
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    assert_eq!(n.status().unwrap().last_error.unwrap().key, "error.secure_address.relay_rate_limited");
    // PROTOCOL.md: a 4xx other than rate_limited and clock_skew is not retried: the longest wait there is
    w.relay.state.lock().unwrap().refuse = Some((403, "banned".into()));
    n.set(Some(true), None).unwrap();
    let wait = n.step().await;
    assert_eq!(n.status().unwrap().last_error.unwrap().key, "error.secure_address.relay_refused");
    assert_eq!(wait, Duration::from_secs(6 * 3600));
}

#[tokio::test]
async fn the_relays_clock_skew_and_retry_after_are_understood() {
    let w = World::new("skew").await;
    let n = w.start();
    n.set(Some(true), None).unwrap();
    // the box's time is far from the relay's: the relay says so, and the box says its clock is the reason
    w.relay.state.lock().unwrap().skew = 1000;
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!((st.state, st.last_error.unwrap().key.as_str()), (State::Error, "error.secure_address.clock"));
    // a rate limit carries its own wait: at least an hour
    w.relay.state.lock().unwrap().skew = 0;
    w.relay.state.lock().unwrap().refuse = Some((429, "rate_limited".into()));
    n.set(Some(true), None).unwrap();
    assert_eq!(n.step().await, Duration::from_secs(3600));
}

#[tokio::test]
async fn a_private_address_is_required_and_a_missing_one_is_said() {
    let w = World::new("noaddr").await;
    *w.host.ip.lock().unwrap() = None;
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    assert_eq!(n.status().unwrap().last_error.unwrap().key, "error.secure_address.no_private_address");
    assert!(w.acme.state.lock().unwrap().calls.is_empty(), "no order without an address to point at");
    // a public address would be refused by the relay (the box never sends one, the check is the relay's too)
    *w.host.ip.lock().unwrap() = Some("8.8.8.8".parse().unwrap());
    n.set(Some(true), None).unwrap();
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Error);
}

#[tokio::test]
async fn in_the_field_with_no_home_address_and_no_time_server_a_good_certificate_stays_issued_and_nothing_is_sent() {
    let w = World::new("field").await;
    let n = issued(&w).await;
    let (relay_before, acme_before) = (w.relay_calls().len(), w.acme.state.lock().unwrap().calls.len());
    // only the hotspot is up: no private address to publish
    *w.host.ip.lock().unwrap() = None;
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::Issued, "{st:?}");
    assert!(st.last_error.is_none());
    // and no time server either
    w.host.trusted.store(false, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued);
    assert!(n.certificate().is_some(), "the listener keeps its certificate");
    assert_eq!(w.relay_calls().len(), relay_before, "nothing is sent to the relay");
    assert_eq!(w.acme.state.lock().unwrap().calls.len(), acme_before, "nothing is asked of the authority");
    // a renewal that has come due still needs the clock and the address: it is said, not hidden
    w.host.advance_days(80);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::WaitingForClock);
    w.host.trusted.store(true, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().last_error.unwrap().key, "error.secure_address.no_private_address");
}

#[tokio::test]
async fn a_new_address_is_published_and_the_same_one_is_not_sent_again() {
    let w = World::new("addr").await;
    let n = issued(&w).await;
    let puts = |w: &World| w.relay_calls().iter().filter(|c| *c == "PUT /v1/address").count();
    assert_eq!(puts(&w), 1);
    n.step().await;
    assert_eq!(puts(&w), 1);
    *w.host.ip.lock().unwrap() = Some("10.0.0.7".parse().unwrap());
    n.step().await;
    assert_eq!(puts(&w), 2);
    let id = id_of(&w);
    assert_eq!(w.relay.state.lock().unwrap().boxes[&id].address.as_deref(), Some("10.0.0.7"));
}

#[tokio::test]
async fn the_running_task_notices_a_new_address_by_itself_within_one_poll_and_the_poll_is_a_minute() {
    assert_eq!(Config::default().poll, Duration::from_secs(60), "the documented interval (docs/project/secure-address.md, When the address changes)");
    let w = World::new("addr-task").await;
    let n = issued(&w).await;
    let task = n.spawn();
    let puts = |w: &World| w.relay_calls().iter().filter(|c| *c == "PUT /v1/address").count();
    let before = puts(&w);
    *w.host.ip.lock().unwrap() = Some("172.16.4.9".parse().unwrap());
    let end = std::time::Instant::now() + Duration::from_secs(10);
    while puts(&w) == before {
        assert!(std::time::Instant::now() < end, "the new address was never published");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    assert_eq!(w.relay.state.lock().unwrap().boxes[&id_of(&w)].address.as_deref(), Some("172.16.4.9"));
    task.abort();
}

#[tokio::test]
async fn a_failed_order_removes_the_challenge_and_keeps_the_old_certificate() {
    let w = World::new("failorder").await;
    let n = issued(&w).await;
    let before = n.certificate().unwrap();
    w.acme.state.lock().unwrap().break_validation = true;
    w.host.advance_days(70);
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::Error);
    assert_eq!(st.last_error.unwrap().key, "error.secure_address.acme_failed");
    assert!(w.txt().is_empty(), "the value that was published is removed after a failed order");
    assert!(!Store::open(&w.dir).unwrap().persisted().challenge_pending);
    assert_eq!(Store::open(&w.dir).unwrap().current(false).unwrap().fullchain, before.fullchain, "the certificate in use is not touched");
    assert!(st_expires_kept(&n), "and its end is still shown");
}

fn st_expires_kept(n: &SecureName) -> bool {
    n.status().unwrap().expires.is_some()
}

#[tokio::test]
async fn an_authority_that_says_too_many_is_told_apart_and_backed_off() {
    let w = World::new("limit").await;
    w.acme.state.lock().unwrap().reject_orders = Some((429, "rateLimited".into()));
    let n = w.start();
    n.set(Some(true), None).unwrap();
    let wait = n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.last_error.unwrap().key, "error.secure_address.acme_rate_limited");
    assert_eq!(st.state, State::RateLimited, "a rate limit has its own state");
    assert_eq!(wait, Duration::from_secs(300), "no time named: the first rung of the ladder");
    assert!(st.retry_at.is_some());
    assert_eq!(Store::open(&w.dir).unwrap().persisted().propagation_failures, 0, "it does not count as a propagation failure");
}

fn utc_text(t: i64) -> String {
    chrono::DateTime::from_timestamp(t, 0).unwrap().format("%Y-%m-%d %H:%M:%S UTC").to_string()
}

#[tokio::test]
async fn a_rate_limit_that_names_a_time_is_waited_out_and_not_asked_again_before_it() {
    let w = World::new("limit-time").await;
    let at = w.host.now.load(Ordering::SeqCst) + 2 * 86400;
    {
        let mut a = w.acme.state.lock().unwrap();
        a.reject_orders = Some((429, "rateLimited".into()));
        a.reject_retry = Some((utc_text(at), 172_800));
    }
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::RateLimited);
    assert_eq!(chrono::DateTime::parse_from_rfc3339(&st.retry_at.unwrap()).unwrap().timestamp(), at, "the authority's own time is shown");
    assert_eq!(Store::open(&w.dir).unwrap().persisted().next_attempt, Some(at), "and kept over a restart");
    assert_eq!(Store::open(&w.dir).unwrap().persisted().failures, 0, "a named time does not climb the ladder");
    // "Try again now" is refused until then, and a step before it makes no order
    let orders = w.acme.state.lock().unwrap().calls.len();
    assert_eq!(n.issue_now(), Err(Refuse(409, "error.secure_address.rate_limit_wait")));
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().calls.len(), orders, "nothing is asked of the authority before the time");
    // a restart still knows
    let again = w.start();
    assert_eq!(again.status().unwrap().state, State::RateLimited);
    assert!(again.status().unwrap().retry_at.is_some());
    // once the time has come the box asks again by itself, and the limit is gone
    w.acme.state.lock().unwrap().reject_orders = None;
    w.host.advance_days(3);
    again.step().await;
    assert_eq!(again.status().unwrap().state, State::Issued);
    assert!(again.status().unwrap().retry_at.is_none());
}

#[tokio::test]
async fn a_rate_limit_time_far_away_is_capped_at_a_week() {
    let w = World::new("limit-cap").await;
    let at = w.host.now.load(Ordering::SeqCst) + 40 * 86400;
    {
        let mut a = w.acme.state.lock().unwrap();
        a.reject_orders = Some((429, "rateLimited".into()));
        a.reject_retry = Some((utc_text(at), 0));
    }
    let n = w.start();
    n.set(Some(true), None).unwrap();
    n.step().await;
    let now = w.host.now.load(Ordering::SeqCst);
    assert_eq!(Store::open(&w.dir).unwrap().persisted().next_attempt, Some(now + 7 * 86400));
}

#[test]
fn the_time_in_a_rate_limit_detail_is_read() {
    assert_eq!(acme::retry_after_in("too many new orders (300) recently, retry after 2026-12-28 12:00:00 UTC: see https://x"), Some(1_798_459_200));
    assert_eq!(acme::retry_after_in("too many certificates"), None);
}

#[tokio::test]
async fn a_restart_in_the_middle_of_an_order_removes_the_challenge_that_was_left() {
    let w = World::new("restart").await;
    let n = issued(&w).await;
    drop(n);
    let store = Store::open(&w.dir).unwrap();
    let id = id_of(&w);
    // what a cut order leaves: a value at the relay and the mark in the state file
    w.relay.state.lock().unwrap().boxes.get_mut(&id).unwrap().txt = vec!["left-over".into()];
    let mut p = store.persisted();
    p.challenge_pending = true;
    store.set_persisted(&p).unwrap();
    let n = w.start();
    assert_eq!(n.status().unwrap().state, State::Issued, "the certificate in use is read from the disk before any network");
    assert!(n.certificate().is_some());
    n.step().await;
    assert!(w.txt().is_empty());
    assert!(!store.persisted().challenge_pending);
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1, "and no new certificate is ordered for it");
}

#[tokio::test]
async fn a_restart_keeps_the_name_the_key_and_the_certificate() {
    let w = World::new("keep").await;
    let n = issued(&w).await;
    let (name, cert) = (n.status().unwrap().name, n.certificate().unwrap());
    let key_before = Store::open(&w.dir).unwrap().public_key().unwrap();
    let registers = w.relay_calls().iter().filter(|c| *c == "POST /v1/register").count();
    drop(n);
    let n = w.start();
    n.step().await;
    assert_eq!(n.status().unwrap().name, name);
    assert_eq!(n.certificate().unwrap().fullchain, cert.fullchain);
    assert_eq!(Store::open(&w.dir).unwrap().public_key().unwrap(), key_before);
    assert_eq!(w.relay_calls().iter().filter(|c| *c == "POST /v1/register").count(), registers, "registered once");
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1);
}

#[tokio::test]
async fn an_expired_certificate_is_not_offered_to_the_listener() {
    let w = World::new("expired").await;
    let n = issued(&w).await;
    assert!(n.certificate().is_some());
    w.host.advance_days(200);
    assert!(n.certificate().is_none());
}

#[tokio::test]
async fn issue_now_orders_at_once_but_not_twice_in_ten_minutes_and_not_while_off() {
    let w = World::new("now").await;
    let n = w.start();
    assert_eq!(n.issue_now(), Err(Refuse(409, "error.secure_address.off")));
    let n = issued(&w).await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 1);
    n.issue_now().unwrap();
    n.step().await;
    assert_eq!(w.acme.state.lock().unwrap().orders.len(), 2, "a healthy certificate is replaced when asked");
    assert_eq!(n.issue_now(), Err(Refuse(409, "error.secure_address.too_soon")));
    w.host.now.fetch_add(601, Ordering::SeqCst);
    n.issue_now().unwrap();
}

#[tokio::test]
async fn forget_tells_the_relay_and_removes_every_key_and_certificate() {
    let w = World::new("forget").await;
    let n = issued(&w).await;
    let id = id_of(&w);
    assert!(w.relay.state.lock().unwrap().boxes.contains_key(&id));
    assert_eq!(n.forget().await, Ok(true));
    assert!(!w.relay.state.lock().unwrap().boxes.contains_key(&id));
    let root = w.dir.join(store::DIR);
    let left: Vec<String> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.file_name().to_string_lossy().to_string()).collect();
    assert_eq!(left, vec!["settings.json".to_string()], "{left:?}");
    assert!(n.status().is_none() && n.certificate().is_none());
    // a second one is a new box: new key, new registration
    n.set(Some(true), None).unwrap();
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued);
    assert_ne!(id_of(&w), id);
    // with no relay to tell, it still forgets locally and says so
    w.relay.state.lock().unwrap().down = true;
    assert_eq!(n.forget().await, Ok(false));
}

#[tokio::test]
async fn the_hotspots_dns_is_told_the_box_name_while_it_is_on_and_nothing_after_forget() {
    use std::sync::atomic::Ordering::SeqCst;
    let w = World::new("hotspot-dns").await;
    let n = w.start();
    n.sync_own_names().await;
    assert_eq!(w.host.own_names_calls.load(SeqCst), 0, "a box that never had it sends nothing");
    let n = issued(&w).await;
    n.sync_own_names().await;
    let name = n.name().unwrap();
    assert_eq!(*w.host.own_names.lock().unwrap(), vec![name.clone()]);
    n.sync_own_names().await;
    assert_eq!(w.host.own_names_calls.load(SeqCst), 1, "an unchanged name is not sent again");
    // turned off: the name goes
    n.set(Some(false), None).unwrap();
    n.sync_own_names().await;
    assert!(w.host.own_names.lock().unwrap().is_empty());
    // a failure is tried again on the next pass
    n.set(Some(true), None).unwrap();
    w.host.fail_names.store(true, SeqCst);
    n.sync_own_names().await;
    assert!(w.host.own_names.lock().unwrap().is_empty());
    w.host.fail_names.store(false, SeqCst);
    n.sync_own_names().await;
    assert_eq!(*w.host.own_names.lock().unwrap(), vec![name]);
    // forget: none
    n.forget().await.unwrap();
    assert!(w.host.own_names.lock().unwrap().is_empty());
}

#[tokio::test]
async fn production_is_a_separate_choice_with_its_own_account_and_certificate() {
    let w = World::new("prod").await;
    let n = issued(&w).await;
    let staging = n.certificate().unwrap();
    n.set(None, Some(true)).unwrap();
    assert!(n.status().unwrap().production);
    assert!(n.certificate().is_none(), "the staging certificate is not the production one");
    n.step().await;
    let prod = n.certificate().unwrap();
    assert!(prod.production && prod.fullchain != staging.fullchain);
    assert_eq!(w.acme.state.lock().unwrap().accounts_created, 2, "one account per environment");
    n.set(None, Some(false)).unwrap();
    assert_eq!(n.certificate().unwrap().fullchain, staging.fullchain, "and the staging one is still there");
}

#[test]
fn production_is_off_by_default_and_the_relay_must_be_https() {
    assert!(!store::Settings::default().production && !store::Settings::default().enabled);
    assert!(DEFAULT_RELAY_URL.starts_with("https://"));
    assert_eq!(acme::directory_url(false, None), "https://acme-staging-v02.api.letsencrypt.org/directory");
    assert_eq!(acme::directory_url(true, None), "https://acme-v02.api.letsencrypt.org/directory");
    assert_eq!(acme::directory_url(true, Some("http://evil.example/dir")), "https://acme-v02.api.letsencrypt.org/directory", "only loopback may be plain http");
    assert_eq!(acme::directory_url(true, Some("https://ca.test/dir")), "https://ca.test/dir");
}

/// Opt-in (`scripts/sim/secure-address-pebble.sh`): the real ACME client against Pebble, Let's Encrypt's own test server, which is told to accept any DNS-01
/// value (`PEBBLE_VA_ALWAYS_VALID=1`). Shows that the order, the wildcard, the finalise and the chain work against an independent implementation of RFC 8555.
#[tokio::test]
#[ignore = "needs Pebble: run scripts/sim/secure-address-pebble.sh"]
async fn pebble_issues_a_wildcard_certificate() {
    let url = std::env::var("SKYCTL_PEBBLE_URL").expect("SKYCTL_PEBBLE_URL (the script sets it)");
    let w = World::new("pebble").await;
    let mut cfg = w.cfg();
    cfg.acme_url = Some(url);
    let n = SecureName::open(&w.dir, w.host.clone(), Some(w.journal.clone()), cfg);
    n.set(Some(true), None).unwrap();
    n.step().await;
    let st = n.status().unwrap();
    assert_eq!(st.state, State::Issued, "{st:?}");
    let c = n.certificate().unwrap();
    assert_eq!(c.names.len(), 2);
    assert!(w.txt().is_empty());
}

// ------------------------------------------------------------------------------------------------------------------------ the routes

mod api {
    use super::*;
    use crate::access_http::Access;
    use crate::api::{router, AppState, Options};
    use axum::body::Body;
    use axum::extract::ConnectInfo;
    use axum::http::StatusCode;
    use axum::Router;
    use std::net::SocketAddr;
    use tower::ServiceExt;

    const HOST: &str = "localhost:8080";
    const ORIGIN: &str = "http://localhost:8080";
    const PW: &str = "correct horse battery";

    struct T {
        app: Router,
        acc: Arc<Access>,
        w: Option<World>,
    }

    struct R {
        status: StatusCode,
        json: Value,
        text: String,
        no_store: bool,
    }

    async fn boxed(name: &str, with_store: bool) -> T {
        let dir = tmp(name);
        let storage = Arc::new(crate::storage::Storage::load(dir.join("cfg.json"), dir.join("data")));
        let (h, _t) = crate::engine::spawn(storage.clone(), Default::default(), Default::default());
        storage.protect(&dir.join("state"));
        let acc = Access::new(&dir.join("state"), h.journal.clone());
        let (w, secure) = if with_store {
            let w = World::new(name).await;
            let s = w.start();
            (Some(w), s)
        } else {
            (None, SecureName::default())
        };
        let opts = Options { secure, ..Default::default() };
        let app = router(AppState { engine: h, storage, stretch: Default::default(), demand: Default::default(), opts, access: acc.clone() }, dir);
        T { app, acc, w }
    }

    impl T {
        async fn send(&self, method: &str, path: &str, cookie: Option<&str>, body: Option<Value>) -> R {
            let mut rq = axum::http::Request::builder().method(method).uri(path).header("host", HOST).header("origin", ORIGIN);
            if let Some(c) = cookie {
                rq = rq.header("cookie", c);
            }
            let b = match body {
                Some(b) => {
                    rq = rq.header("content-type", "application/json");
                    Body::from(b.to_string())
                }
                None => Body::empty(),
            };
            let mut rq = rq.body(b).unwrap();
            rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.2".parse().unwrap(), 50000)));
            let r = self.app.clone().oneshot(rq).await.unwrap();
            let status = r.status();
            let no_store = r.headers().get("cache-control").is_some_and(|v| v == "no-store");
            let text = String::from_utf8_lossy(&axum::body::to_bytes(r.into_body(), 10_000_000).await.unwrap()).to_string();
            R { status, no_store, json: serde_json::from_str(&text).unwrap_or(Value::Null), text }
        }
        async fn admin(&self) -> String {
            let r = self.app.clone().oneshot({
                let mut rq = axum::http::Request::builder()
                    .method("PUT")
                    .uri("/api/auth/password")
                    .header("host", HOST)
                    .header("origin", ORIGIN)
                    .header("content-type", "application/json")
                    .body(Body::from(json!({ "new": PW, "remember": true }).to_string()))
                    .unwrap();
                rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.2".parse().unwrap(), 50000)));
                rq
            }).await.unwrap();
            r.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=") && !c.starts_with("skyctl_session=;")).map(|c| c.split(';').next().unwrap().to_string()).unwrap()
        }
        async fn phone(&self, admin: &str) -> String {
            let r = self.send("POST", "/api/auth/pairing", Some(admin), Some(json!({ "label": "phone" }))).await;
            let code = r.json["code"].as_str().unwrap().to_string();
            let rq = {
                let mut rq = axum::http::Request::builder().method("POST").uri("/api/auth/pair").header("host", HOST).header("origin", ORIGIN).header("content-type", "application/json")
                    .body(Body::from(json!({ "code": code, "label": "phone" }).to_string())).unwrap();
                rq.extensions_mut().insert(ConnectInfo(SocketAddr::new("10.0.0.3".parse().unwrap(), 50001)));
                rq
            };
            let c = self.app.clone().oneshot(rq).await.unwrap();
            c.headers().get_all("set-cookie").iter().filter_map(|v| v.to_str().ok()).find(|c| c.starts_with("skyctl_session=") && !c.starts_with("skyctl_session=;")).map(|c| c.split(';').next().unwrap().to_string()).unwrap()
        }
    }

    #[tokio::test]
    async fn a_box_without_a_folder_says_it_is_not_available_and_changes_nothing() {
        let t = boxed("api-none", false).await;
        let g = t.send("GET", "/api/secure-address", None, None).await;
        assert_eq!((g.status, g.json["available"].clone(), g.json["state"].clone()), (StatusCode::OK, json!(false), json!("off")), "{}", g.text);
        assert!(g.no_store);
        for (m, p) in [("PUT", "/api/secure-address"), ("POST", "/api/secure-address/issue"), ("POST", "/api/secure-address/forget")] {
            let r = t.send(m, p, None, Some(json!({ "enabled": true }))).await;
            assert!(matches!(r.status, StatusCode::SERVICE_UNAVAILABLE | StatusCode::CONFLICT), "{m} {p}: {} {}", r.status, r.text);
        }
        assert!(t.send("GET", "/api/status", None, None).await.json.get("secure_address").is_none());
    }

    #[tokio::test]
    async fn only_an_admin_changes_it_and_a_change_is_audited_without_a_name_or_an_address() {
        let t = boxed("api-roles", true).await;
        let admin = t.admin().await;
        let phone = t.phone(&admin).await;
        // a phone sees nothing of it and changes nothing; nobody signed in either
        for (m, p) in [("GET", "/api/secure-address"), ("PUT", "/api/secure-address"), ("POST", "/api/secure-address/issue"), ("POST", "/api/secure-address/forget")] {
            let r = t.send(m, p, Some(&phone), Some(json!({}))).await;
            assert_eq!(r.status, StatusCode::FORBIDDEN, "{m} {p}: {}", r.text);
            let r = t.send(m, p, None, Some(json!({}))).await;
            assert_eq!(r.status, StatusCode::UNAUTHORIZED, "{m} {p}: {}", r.text);
        }
        let g = t.send("GET", "/api/secure-address", Some(&admin), None).await;
        assert_eq!((g.status, g.json["available"].clone(), g.json["enabled"].clone()), (StatusCode::OK, json!(true), json!(false)), "{}", g.text);
        // unknown or mistyped fields are refused
        for body in [json!({ "relay": "https://x.example" }), json!({ "enabled": "yes" }), json!({ "production": 1 })] {
            let r = t.send("PUT", "/api/secure-address", Some(&admin), Some(body)).await;
            assert_eq!((r.status, r.json["key"].as_str()), (StatusCode::BAD_REQUEST, Some("error.secure_address.invalid")), "{}", r.text);
        }
        let on = t.send("PUT", "/api/secure-address", Some(&admin), Some(json!({ "enabled": true }))).await;
        assert_eq!((on.status, on.json["enabled"].clone()), (StatusCode::OK, json!(true)), "{}", on.text);
        let prod = t.send("PUT", "/api/secure-address", Some(&admin), Some(json!({ "production": true }))).await;
        assert_eq!(prod.json["production"], true);
        let same = t.send("PUT", "/api/secure-address", Some(&admin), Some(json!({ "production": true }))).await;
        assert_eq!(same.status, StatusCode::OK);
        // the status carries it for everyone: the state and nothing else
        let s = t.send("GET", "/api/status", Some(&phone), None).await;
        assert_eq!(s.json["secure_address"]["enabled"], true);
        assert!(s.json["secure_address"].get("address").is_none() && s.json["secure_address"].get("key").is_none());
        let off = t.send("PUT", "/api/secure-address", Some(&admin), Some(json!({ "enabled": false }))).await;
        assert_eq!(off.json["state"], "off");
        let issue = t.send("POST", "/api/secure-address/issue", Some(&admin), None).await;
        assert_eq!((issue.status, issue.json["key"].as_str()), (StatusCode::CONFLICT, Some("error.secure_address.off")));
        let audit = t.send("GET", "/api/audit?limit=200", Some(&admin), None).await;
        for kind in ["security.secure_address_enabled", "security.secure_address_production_set", "security.secure_address_disabled"] {
            assert!(audit.text.contains(kind), "{kind}: {}", audit.text);
        }
        assert_eq!(audit.text.matches("secure_address_production_set").count(), 1, "a change that changes nothing is not audited");
        assert!(!audit.text.contains(ZONE) && !audit.text.contains("192.168"), "{}", audit.text);
        let _ = &t.acc;
        let _ = &t.w;
    }

    #[tokio::test]
    async fn issue_and_forget_through_the_routes_with_the_fakes() {
        let t = boxed("api-issue", true).await;
        let admin = t.admin().await;
        // the box under test runs its machine here: the routes only ask it
        let n = t.w.as_ref().unwrap().start();
        let _ = n;
        t.send("PUT", "/api/secure-address", Some(&admin), Some(json!({ "enabled": true }))).await;
        let r = t.send("POST", "/api/secure-address/issue", Some(&admin), None).await;
        assert_eq!(r.status, StatusCode::ACCEPTED, "{}", r.text);
        assert!(r.no_store);
        let again = t.send("POST", "/api/secure-address/issue", Some(&admin), None).await;
        assert_eq!((again.status, again.json["key"].as_str()), (StatusCode::CONFLICT, Some("error.secure_address.too_soon")));
        let f = t.send("POST", "/api/secure-address/forget", Some(&admin), None).await;
        assert_eq!(f.status, StatusCode::OK, "{}", f.text);
        assert_eq!(f.json["enabled"], false);
        assert!(f.no_store);
        let audit = t.send("GET", "/api/audit?limit=200", Some(&admin), None).await;
        assert!(audit.text.contains("security.secure_address_issue_requested") && audit.text.contains("security.secure_address_forgotten"), "{}", audit.text);
    }
}

#[tokio::test]
async fn the_order_is_marked_ready_only_after_both_values_are_visible_in_public_dns() {
    let w = World::new("dnswait").await;
    w.dns.after.store(3, Ordering::SeqCst);
    let n = issued(&w).await;
    assert_eq!(n.status().unwrap().state, State::Issued);
    assert_eq!(w.dns.polls.load(Ordering::SeqCst), 4, "it looked until the values showed, then stopped");
}

#[tokio::test]
async fn a_propagation_timeout_gives_up_at_the_cap_retries_soon_and_leaves_nothing_behind() {
    let w = World::new("dnscap").await;
    w.dns.after.store(u32::MAX, Ordering::SeqCst);
    let n = w.start();
    n.set(Some(true), None).unwrap();
    let wait = n.step().await;
    let st = n.status().unwrap();
    assert_eq!((st.state, st.last_error.unwrap().key.as_str()), (State::Error, "error.secure_address.dns_propagation"));
    assert_eq!(wait, Duration::from_secs(120), "a short fixed retry, not the 300/900/2700 ladder");
    let polls = w.dns.polls.load(Ordering::SeqCst);
    assert!((2..=40).contains(&polls), "it stopped at the cap: {polls} looks");
    assert!(!w.acme.state.lock().unwrap().calls.iter().any(|c| c.contains("/chall/")), "the authority was never asked to validate");
    assert!(w.txt().is_empty(), "the published values are removed");
    let p = Store::open(&w.dir).unwrap().persisted();
    assert_eq!(p.failures, 0, "the back-off ladder was not climbed");
    assert!(!p.challenge_pending);
    // the next try after the short wait works once the record shows
    w.dns.after.store(0, Ordering::SeqCst);
    w.host.now.fetch_add(121, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued, "{:?}", n.status());
}

#[tokio::test]
async fn after_three_propagation_timeouts_in_a_row_the_wait_climbs_the_back_off_ladder() {
    let w = World::new("dnsladder").await;
    w.dns.after.store(u32::MAX, Ordering::SeqCst);
    let n = w.start();
    n.set(Some(true), None).unwrap();
    for i in 1..=3 {
        assert_eq!(n.step().await, Duration::from_secs(120), "timeout {i}: the short retry");
        w.host.now.fetch_add(121, Ordering::SeqCst);
    }
    let fourth = n.step().await;
    assert!(fourth > Duration::from_secs(120), "the fourth waits longer: {fourth:?}");
    assert_eq!(fourth, Duration::from_secs(300), "the first rung of the ladder");
    w.host.now.fetch_add(301, Ordering::SeqCst);
    assert_eq!(n.step().await, Duration::from_secs(900), "and it keeps climbing");
    let p = Store::open(&w.dir).unwrap().persisted();
    assert_eq!((p.failures, p.propagation_failures), (2, 5));
    // a success starts over
    w.dns.after.store(0, Ordering::SeqCst);
    w.host.now.fetch_add(901, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued, "{:?}", n.status());
    let p = Store::open(&w.dir).unwrap().persisted();
    assert_eq!((p.failures, p.propagation_failures), (0, 0));
}

#[tokio::test]
async fn a_relay_that_forgot_the_box_is_registered_with_again_and_the_certificate_is_ordered_for_the_new_name() {
    let w = World::new("forgot").await;
    let n = issued(&w).await;
    let old = id_of(&w);
    // the relay loses the box (a removed record, a clean-up); the next signed call is refused with 401
    w.relay.state.lock().unwrap().boxes.clear();
    w.host.now.fetch_add(13 * 3600, Ordering::SeqCst); // the address is told again every 12 hours
    let wait = n.step().await;
    let st = n.status().unwrap();
    assert_eq!((st.state, st.last_error.unwrap().key.as_str()), (State::Error, "error.secure_address.relay_refused"));
    assert_eq!(wait, Duration::from_secs(300), "the ordinary first rung, not the six hours of a refusal that cannot change");
    let p = Store::open(&w.dir).unwrap().persisted();
    assert!(p.id.is_none() && p.name.is_none() && p.address.is_none(), "the identity is forgotten, the key is kept");
    assert!(n.status().unwrap().name.is_none());
    // the next step registers again with the same key and orders again
    w.host.now.fetch_add(301, Ordering::SeqCst);
    n.step().await;
    assert_eq!(n.status().unwrap().state, State::Issued, "{:?}", n.status());
    let new = id_of(&w);
    assert_ne!(new, old, "the relay chose a new id");
    let c = n.certificate().expect("a certificate");
    assert_eq!(c.names, vec![format!("{new}.{ZONE}"), format!("*.{new}.{ZONE}")]);
    assert_eq!(w.relay.state.lock().unwrap().boxes[&new].address.as_deref(), Some("192.168.1.20"));
    assert!(w.journal.since(0, 2000).events.iter().any(|e| e.to_string().contains("secure_address_reregistering")));
    assert_eq!(Store::open(&w.dir).unwrap().persisted().failures, 0);
}

#[tokio::test]
async fn a_rejection_by_the_authority_still_climbs_the_back_off_ladder_and_removes_the_values() {
    let w = World::new("dnsreject").await;
    w.acme.state.lock().unwrap().break_validation = true;
    let n = w.start();
    n.set(Some(true), None).unwrap();
    assert_eq!(n.step().await, Duration::from_secs(300));
    assert_eq!(n.status().unwrap().last_error.unwrap().key, "error.secure_address.acme_failed");
    assert!(w.txt().is_empty());
}
