//! Hardened, pooled, mockable HTTP client abstraction for public registry & Cap'n Proto fetches.
//!
//! Security & performance properties:
//! - Single persistent `ureq::Agent` with connection pooling & TLS session reuse.
//! - HTTPS-only URL validation (blocks `file://`, `http://` to non-loopback, control chars).
//! - Same-host redirect auth policy (never leaks `GITHUB_TOKEN` across origins).
//! - Hard 16 MiB response body cap (`MAX_RESPONSE_BYTES`) against memory exhaustion.
//! - Bounded retry with exponential backoff on transient `429`/`502`/`503`/`504` responses.
//! - Lock-light in-memory URL deduplication cache so shared URLs are fetched at most once per run.

use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;

pub const USER_AGENT: &str = concat!(
    "TurtleTech-meerkat/",
    env!("CARGO_PKG_VERSION"),
    " (+https://meerkat.turtletech.us; zero-telemetry)"
);

/// Hard cap on any single HTTP response body (16 MiB) to prevent memory exhaustion.
pub const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// Maximum number of retries for transient 429 / 5xx responses.
const MAX_RETRIES: u32 = 2;

/// Reject unsafe URLs (non-HTTPS remote schemes, control characters, empty hosts).
/// Allows `http://` exclusively for loopback (`127.0.0.1`, `localhost`, `[::1]`) in tests.
pub fn validate_remote_url(url: &str) -> Result<(), &'static str> {
    if url.is_empty() || url.len() > 4096 {
        return Err("url empty or exceeds 4096 bytes");
    }
    if url.bytes().any(|b| b < 0x20 || b == 0x7f || b == b' ') {
        return Err("url contains control characters or unescaped whitespace");
    }
    if let Some(rest) = url.strip_prefix("https://") {
        let host = rest.split(['/', '?', '#']).next().unwrap_or("");
        if host.is_empty() || host.starts_with('.') {
            return Err("https url missing valid host");
        }
        return Ok(());
    }
    if let Some(rest) = url.strip_prefix("http://") {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let is_loopback = authority.starts_with("127.0.0.1:")
            || authority == "127.0.0.1"
            || authority.starts_with("localhost:")
            || authority == "localhost"
            || authority.starts_with("[::1]:")
            || authority == "[::1]";
        if is_loopback {
            return Ok(());
        }
        return Err("plaintext http:// is only allowed for loopback addresses");
    }
    Err("only https:// URLs are permitted")
}

pub trait HttpFetcher: Sync {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value>;
    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>>;
    fn post_json(&self, _url: &str, _body: &Value, _auth_bearer: Option<&str>) -> Option<Value> {
        None
    }
}

type ResponseCache = Arc<RwLock<HashMap<(String, bool), Option<Vec<u8>>>>>;

#[derive(Clone)]
pub struct UreqFetcher {
    agent: ureq::Agent,
    cache: ResponseCache,
}

impl std::fmt::Debug for UreqFetcher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UreqFetcher").finish_non_exhaustive()
    }
}

impl Default for UreqFetcher {
    fn default() -> Self {
        Self::with_timeout(20)
    }
}

impl UreqFetcher {
    pub fn with_timeout(secs: u64) -> Self {
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(secs)))
            .timeout_connect(Some(Duration::from_secs(secs.min(10))))
            .max_redirects(5)
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::SameHost)
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(cfg),
            cache: Arc::new(RwLock::new(HashMap::new())),
        }
    }

    /// Number of entries currently memoized in the per-run response cache.
    pub fn cache_len(&self) -> usize {
        self.cache.read().map(|c| c.len()).unwrap_or(0)
    }

    fn fetch_once(&self, url: &str, auth_bearer: Option<&str>) -> FetchOutcome {
        let mut req = self
            .agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/octet-stream, application/json");
        if let Some(tok) = auth_bearer {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        let Ok(mut resp) = req.call() else {
            return FetchOutcome::Transient;
        };
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            match resp
                .body_mut()
                .with_config()
                .limit(MAX_RESPONSE_BYTES)
                .read_to_vec()
            {
                Ok(bytes) => FetchOutcome::Ok(bytes),
                Err(_) => FetchOutcome::PermanentMiss,
            }
        } else if matches!(status, 429 | 502 | 503 | 504) {
            let retry_after_secs = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(|s| s.min(5));
            FetchOutcome::RateLimited(retry_after_secs)
        } else {
            FetchOutcome::PermanentMiss
        }
    }
    fn post_once(&self, url: &str, payload: &[u8], auth_bearer: Option<&str>) -> FetchOutcome {
        let mut req = self
            .agent
            .post(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/json")
            .header("Content-Type", "application/json");
        if let Some(tok) = auth_bearer {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        let Ok(mut resp) = req.send(payload) else {
            return FetchOutcome::Transient;
        };
        let status = resp.status().as_u16();
        if (200..300).contains(&status) {
            match resp
                .body_mut()
                .with_config()
                .limit(MAX_RESPONSE_BYTES)
                .read_to_vec()
            {
                Ok(bytes) => FetchOutcome::Ok(bytes),
                Err(_) => FetchOutcome::PermanentMiss,
            }
        } else if matches!(status, 429 | 502 | 503 | 504) {
            let retry_after_secs = resp
                .headers()
                .get("retry-after")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.trim().parse::<u64>().ok())
                .map(|s| s.min(10));
            FetchOutcome::RateLimited(retry_after_secs)
        } else {
            FetchOutcome::PermanentMiss
        }
    }
}

enum FetchOutcome {
    Ok(Vec<u8>),
    RateLimited(Option<u64>),
    Transient,
    PermanentMiss,
}

impl HttpFetcher for UreqFetcher {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value> {
        let bytes = self.get_bytes(url, auth_bearer)?;
        serde_json::from_slice(&bytes).ok()
    }

    fn post_json(&self, url: &str, body: &Value, auth_bearer: Option<&str>) -> Option<Value> {
        if validate_remote_url(url).is_err() {
            return None;
        }
        let payload = serde_json::to_vec(body).ok()?;
        for attempt in 0..=MAX_RETRIES {
            match self.post_once(url, &payload, auth_bearer) {
                FetchOutcome::Ok(bytes) => return serde_json::from_slice(&bytes).ok(),
                FetchOutcome::PermanentMiss => return None,
                FetchOutcome::RateLimited(retry_after) => {
                    if attempt < MAX_RETRIES {
                        let wait = retry_after
                            .map(Duration::from_secs)
                            .unwrap_or_else(|| Duration::from_millis(400 * (1u64 << attempt)));
                        thread::sleep(wait);
                    }
                }
                FetchOutcome::Transient => {
                    if attempt < MAX_RETRIES {
                        thread::sleep(Duration::from_millis(250 * (1u64 << attempt)));
                    }
                }
            }
        }
        None
    }

    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>> {
        if validate_remote_url(url).is_err() {
            return None;
        }
        let cache_key = (url.to_string(), auth_bearer.is_some());
        if let Ok(guard) = self.cache.read()
            && let Some(hit) = guard.get(&cache_key) {
                return hit.clone();
            }

        let mut result: Option<Vec<u8>> = None;
        let mut cacheable = false;

        for attempt in 0..=MAX_RETRIES {
            match self.fetch_once(url, auth_bearer) {
                FetchOutcome::Ok(bytes) => {
                    result = Some(bytes);
                    cacheable = true;
                    break;
                }
                FetchOutcome::PermanentMiss => {
                    cacheable = true;
                    break;
                }
                FetchOutcome::RateLimited(retry_after) => {
                    if attempt < MAX_RETRIES {
                        let wait = retry_after
                            .map(Duration::from_secs)
                            .unwrap_or_else(|| Duration::from_millis(250 * (1u64 << attempt)));
                        thread::sleep(wait);
                    }
                }
                FetchOutcome::Transient => {
                    if attempt < MAX_RETRIES {
                        thread::sleep(Duration::from_millis(200 * (1u64 << attempt)));
                    }
                }
            }
        }

        if cacheable
            && let Ok(mut guard) = self.cache.write() {
                guard.insert(cache_key, result.clone());
            }
        result
    }
}
