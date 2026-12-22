//! The wait for the relay's DNS write to be visible (ADR 0085): the relay answers `PUT /v1/challenge` before the record reaches the public resolvers that
//! Let's Encrypt asks, and an order marked ready too early is rejected as `unauthorized` (found against Let's Encrypt staging, 2026-12-21: both values were
//! visible about 8 s after the call). The box looks the values up itself, through two public resolvers over DNS-over-HTTPS (it has the internet for ACME anyway),
//! and marks the challenge ready only when every value is there, plus a short settle (resolvers differ).
//!
//! The lookup is a trait so the tests use a fake resolver and a few milliseconds; the real one is [`DohProbe`].

use bytes::Bytes;
use http_body_util::{BodyExt, Empty, Limited};
use hyper_util::client::legacy::Client;
use hyper_util::rt::TokioExecutor;
use serde_json::Value;
use std::future::Future;
use std::pin::Pin;
use std::time::Duration;

/// Asks public DNS whether a TXT name shows all the wanted values.
pub trait DnsProbe: Send + Sync {
    /// `true` when every value of `want` is in the TXT answer for `name` (as seen by the resolvers that answered; at least one must have).
    fn all_visible<'a>(
        &'a self,
        name: &'a str,
        want: &'a [String],
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>>;
}

/// How long to wait. The relay keeps a value for 10 minutes, so the whole wait stays far below that.
#[derive(Clone, Copy, Debug)]
pub struct Waits {
    /// The first look, and the time between looks.
    pub interval: Duration,
    /// Give up after this long.
    pub cap: Duration,
    /// Extra wait after every value was seen.
    pub settle: Duration,
}

impl Default for Waits {
    fn default() -> Self {
        Waits {
            interval: Duration::from_secs(3),
            cap: Duration::from_secs(90),
            settle: Duration::from_secs(5),
        }
    }
}

/// Waits until the values are visible: `true` after the settle, `false` at the cap. Never loops without an end.
pub async fn wait_visible(probe: &dyn DnsProbe, name: &str, want: &[String], w: Waits) -> bool {
    let start = tokio::time::Instant::now();
    loop {
        tokio::time::sleep(w.interval).await;
        if probe.all_visible(name, want).await {
            tokio::time::sleep(w.settle).await;
            return true;
        }
        if start.elapsed() >= w.cap {
            return false;
        }
    }
}

const ENDPOINTS: [&str; 2] = [
    "https://cloudflare-dns.com/dns-query",
    "https://dns.google/resolve",
];
const LOOKUP_TIMEOUT: Duration = Duration::from_secs(5);

/// The real resolvers: Cloudflare's and Google's JSON DNS-over-HTTPS.
pub struct DohProbe;

impl DohProbe {
    async fn txt(url: &str, name: &str) -> Option<Vec<String>> {
        #[allow(deprecated)]
        let provider = rustls::crypto::ring::default_provider();
        let connector = hyper_rustls::HttpsConnectorBuilder::new()
            .with_provider_and_platform_verifier(provider)
            .ok()?
            .https_only()
            .enable_http1()
            .build();
        let client: Client<_, Empty<Bytes>> =
            Client::builder(TokioExecutor::new()).build(connector);
        let req = hyper::Request::builder()
            .uri(format!("{url}?name={name}&type=TXT"))
            .header("accept", "application/dns-json")
            .header("user-agent", "skyctl-box")
            .body(Empty::new())
            .ok()?;
        let fut = async {
            let rsp = client.request(req).await.ok()?;
            if !rsp.status().is_success() {
                return None;
            }
            Some(
                Limited::new(rsp.into_body(), 64 * 1024)
                    .collect()
                    .await
                    .ok()?
                    .to_bytes(),
            )
        };
        let bytes = tokio::time::timeout(LOOKUP_TIMEOUT, fut).await.ok()??;
        let v: Value = serde_json::from_slice(&bytes).ok()?;
        let answers = v
            .get("Answer")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        Some(
            answers
                .iter()
                .filter(|a| a.get("type").and_then(Value::as_u64) == Some(16))
                .filter_map(|a| a.get("data").and_then(Value::as_str))
                .map(|d| d.trim_matches('"').replace("\" \"", ""))
                .collect(),
        )
    }
}

impl DnsProbe for DohProbe {
    fn all_visible<'a>(
        &'a self,
        name: &'a str,
        want: &'a [String],
    ) -> Pin<Box<dyn Future<Output = bool> + Send + 'a>> {
        Box::pin(async move {
            let (a, b) = tokio::join!(Self::txt(ENDPOINTS[0], name), Self::txt(ENDPOINTS[1], name));
            let seen: Vec<Vec<String>> = [a, b].into_iter().flatten().collect();
            !seen.is_empty() && seen.iter().all(|got| want.iter().all(|w| got.contains(w)))
        })
    }
}
