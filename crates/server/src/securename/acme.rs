//! The ACME side (RFC 8555, DNS-01) with the `instant-acme` crate: an account (made once per environment, its key kept 0600), an order for the box's name and
//! its wildcard, the challenge values published by the relay, the order finalised with a key made here, the chain and the key returned.
//!
//! The private key of the certificate is made inside this call (ECDSA P-384, by `instant-acme` through `rcgen` and `ring`) and goes nowhere but the file the
//! caller writes. Let's Encrypt staging is the default everywhere; production is a setting that is off until the person turns it on. A directory address
//! other than the two Let's Encrypt ones can only be given by the environment (`SKYCTL_SECURE_ACME_URL`: Pebble, a test) and an `http://` one only on loopback.

use super::dns::{self, DnsProbe, Waits};
use super::relay::{Relay, RelayError};
use super::store::Store;
use bytes::Bytes;
use instant_acme::{Account, AccountCredentials, AuthorizationStatus, BodyWrapper, ChallengeType, Identifier, LetsEncrypt, NewAccount, NewOrder, OrderStatus, RetryPolicy};
use ring::signature::Ed25519KeyPair;
use std::time::Duration;

/// The whole order may take this long (the relay's record is there at once; Let's Encrypt checks within seconds).
const ORDER_TIMEOUT: Duration = Duration::from_secs(240);

#[derive(Debug)]
pub struct Issued {
    pub chain_pem: String,
    pub key_pem: String,
    pub names: Vec<String>,
}

#[derive(Debug, PartialEq)]
pub enum AcmeFail {
    /// The relay could not publish the challenge.
    Relay(RelayError),
    /// Let's Encrypt said no, or something went wrong talking to it (the detail is the library's own text, for the log, never for the screen).
    Acme(String),
    /// Let's Encrypt's rate limit (problem type `rateLimited`, HTTP 429): not a fault of the box, and not a propagation problem. `retry_at` is the Unix time the
    /// authority names ("retry after 2026-12-28 12:00:00 UTC" in its detail; the library does not hand over a `Retry-After` header on an error), when it names one.
    RateLimited { retry_at: Option<i64> },
    /// The state folder could not be written.
    Store(String),
    /// The published values did not show in public DNS within the cap: not a refusal by the authority, so the box tries again soon, not on the back-off ladder.
    Propagation,
}

impl AcmeFail {
    pub fn key(&self) -> &'static str {
        match self {
            AcmeFail::Relay(e) => e.key(),
            AcmeFail::RateLimited { .. } => "error.secure_address.acme_rate_limited",
            AcmeFail::Acme(_) => "error.secure_address.acme_failed",
            AcmeFail::Store(_) => "error.secure_address.store_failed",
            AcmeFail::Propagation => "error.secure_address.dns_propagation",
        }
    }
}

/// "retry after 2026-12-28 12:00:00 UTC" in a problem's detail, as Unix seconds.
pub fn retry_after_in(detail: &str) -> Option<i64> {
    let rest = &detail[detail.find("retry after ")? + "retry after ".len()..];
    let stamp: String = rest.chars().take(19).collect();
    chrono::NaiveDateTime::parse_from_str(&stamp, "%Y-%m-%d %H:%M:%S").ok().map(|d| d.and_utc().timestamp())
}

/// What the library's error means: a rate limit (type `...:error:rateLimited`, or HTTP 429) is told apart from everything else.
pub fn classify(e: instant_acme::Error) -> AcmeFail {
    if let instant_acme::Error::Api(p) = &e {
        let by_type = p.r#type.as_deref().is_some_and(|t| t.ends_with(":rateLimited") || t.ends_with("rateLimited"));
        if by_type || p.status == Some(429) {
            return AcmeFail::RateLimited { retry_at: p.detail.as_deref().and_then(retry_after_in) };
        }
    }
    AcmeFail::Acme(e.to_string())
}

/// Where Let's Encrypt is: staging unless production was chosen; `SKYCTL_SECURE_ACME_URL` (tests, Pebble) overrides both.
pub fn directory_url(production: bool, override_url: Option<&str>) -> String {
    match override_url {
        Some(u) if super::relay::url_allowed(u) => u.to_string(),
        _ if production => LetsEncrypt::Production.url().to_string(),
        _ => LetsEncrypt::Staging.url().to_string(),
    }
}

/// The ACME account builder: the system's trust store over https; a plain connection for a loopback `http://` directory (the fake of the tests, Pebble).
fn builder(url: &str) -> Result<instant_acme::AccountBuilder, instant_acme::Error> {
    if url.starts_with("http://") {
        let c = hyper_util::client::legacy::Client::builder(hyper_util::rt::TokioExecutor::new()).build_http::<BodyWrapper<Bytes>>();
        Ok(Account::builder_with_http(Box::new(c)))
    } else if let Some(root) = std::env::var_os("SKYCTL_SECURE_ACME_ROOT").filter(|_| !url.starts_with("https://acme-")) {
        // a test authority's own root certificate (Pebble: scripts/sim/secure-address-pebble.sh); never read for Let's Encrypt's addresses
        Account::builder_with_root(std::path::PathBuf::from(root))
    } else {
        Account::builder()
    }
}

async fn account(store: &Store, production: bool, url: &str) -> Result<Account, AcmeFail> {
    let fail = classify;
    if let Some(text) = store.acme_credentials(production) {
        if let Ok(cred) = serde_json::from_str::<AccountCredentials>(&text) {
            return builder(url).map_err(fail)?.from_credentials(cred).await.map_err(fail);
        }
        log::warn!("secure address: the saved ACME account could not be read; a new one is made");
    }
    let (acct, cred) = builder(url)
        .map_err(fail)?
        .create(&NewAccount { contact: &[], terms_of_service_agreed: true, only_return_existing: false }, url.to_string(), None)
        .await
        .map_err(fail)?;
    let json = serde_json::to_string(&cred).map_err(|e| AcmeFail::Store(e.to_string()))?;
    store.set_acme_credentials(production, &json).map_err(|e| AcmeFail::Store(e.to_string()))?;
    Ok(acct)
}

/// One order for `name` and `*.name`. The challenge values are published through the relay and are removed again whatever happened (the caller also records
/// that one was published, so a restart that cut this short removes it).
pub async fn issue(store: &Store, production: bool, directory: &str, name: &str, relay: &Relay, key: &Ed25519KeyPair, id: &str, now: &(dyn Fn() -> i64 + Send + Sync), on_published: &(dyn Fn(bool) + Send + Sync), probe: &dyn DnsProbe, waits: Waits) -> Result<Issued, AcmeFail> {
    let acct = account(store, production, directory).await?;
    let published = std::sync::atomic::AtomicBool::new(false);
    let result = tokio::time::timeout(ORDER_TIMEOUT, order(&acct, name, relay, key, id, now, on_published, &published, probe, waits)).await.unwrap_or_else(|_| Err(AcmeFail::Acme("the order timed out".into())));
    if published.load(std::sync::atomic::Ordering::SeqCst) {
        match relay.clear_challenge(key, id, now()).await {
            Ok(()) => on_published(false),
            Err(e) => log::warn!("secure address: the challenge value could not be removed now ({}); it is tried again at the next start", e.code()),
        }
    }
    result
}

async fn order(acct: &Account, name: &str, relay: &Relay, key: &Ed25519KeyPair, id: &str, now: &(dyn Fn() -> i64 + Send + Sync), on_published: &(dyn Fn(bool) + Send + Sync), published: &std::sync::atomic::AtomicBool, probe: &dyn DnsProbe, waits: Waits) -> Result<Issued, AcmeFail> {
    let fail = classify;
    let wildcard = format!("*.{name}");
    let ids = [Identifier::Dns(name.to_string()), Identifier::Dns(wildcard.clone())];
    let mut order = acct.new_order(&NewOrder::new(&ids)).await.map_err(fail)?;
    let mut values: Vec<String> = Vec::new();
    {
        let mut authzs = order.authorizations();
        while let Some(r) = authzs.next().await {
            let mut a = r.map_err(fail)?;
            match a.status {
                AuthorizationStatus::Pending => {}
                AuthorizationStatus::Valid => continue,
                _ => return Err(AcmeFail::Acme("an authorization is not usable".into())),
            }
            let c = a.challenge(ChallengeType::Dns01).ok_or_else(|| AcmeFail::Acme("no DNS-01 challenge offered".into()))?;
            values.push(c.key_authorization().dns_value());
        }
        if !values.is_empty() {
            // the record is marked first: a crash between the relay's answer and the mark must still be cleaned
            on_published(true);
            published.store(true, std::sync::atomic::Ordering::SeqCst);
            values.sort();
            values.dedup();
            // the relay keeps two values for the label (the name and its wildcard share it)
            for v in &values {
                relay.set_challenge(key, id, now(), v).await.map_err(AcmeFail::Relay)?;
            }
            // the relay's write is not at once visible to Let's Encrypt: wait until both values are in public DNS (the label is shared by the name and its wildcard)
            if !dns::wait_visible(probe, &format!("_acme-challenge.{name}"), &values, waits).await {
                return Err(AcmeFail::Propagation);
            }
        }
    }
    let mut authzs = order.authorizations();
    while let Some(r) = authzs.next().await {
        let mut a = r.map_err(fail)?;
        if a.status == AuthorizationStatus::Pending {
            let mut c = a.challenge(ChallengeType::Dns01).ok_or_else(|| AcmeFail::Acme("no DNS-01 challenge offered".into()))?;
            c.set_ready().await.map_err(fail)?;
        }
    }
    let retry = RetryPolicy::new().initial_delay(Duration::from_millis(500)).backoff(1.5).timeout(Duration::from_secs(90));
    let status = order.poll_ready(&retry).await.map_err(fail)?;
    if status != OrderStatus::Ready {
        return Err(AcmeFail::Acme(format!("the order ended as {status:?}")));
    }
    let key_pem = order.finalize().await.map_err(fail)?;
    let chain_pem = order.poll_certificate(&retry).await.map_err(fail)?;
    Ok(Issued { chain_pem, key_pem, names: vec![name.to_string(), wildcard] })
}
