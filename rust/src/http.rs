//! Hardened, pooled, mockable HTTP client abstraction for public registry & Cap'n Proto fetches.
//!
//! Security & performance properties:
//! - Single persistent `ureq::Agent` with connection pooling & TLS session reuse.
//! - One URL policy for the first request and for every redirect hop: HTTPS only, plaintext
//!   `http://` for loopback, no userinfo, no control characters.
//! - A redirect never moves a request from a public host onto a loopback service.
//! - A redirect is followed within one site, or to a host that the manifest names.
//! - Bearer tokens stay on the origin they were given for (never leaks `GITHUB_TOKEN`).
//! - Hard 16 MiB response body cap (`MAX_RESPONSE_BYTES`) against memory exhaustion. A document
//!   that is longer is read while it arrives and never held as a whole (`read_json`).
//! - Bounded retry with exponential backoff on transient `429`/`502`/`503`/`504` responses.
//! - Lock-light in-memory response cache keyed by URL and bearer token, so shared URLs are fetched
//!   at most once per run and one token never sees what another token was served.

use crate::standards::sha256_hex;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::io::{BufReader, Read};
use std::sync::{Arc, RwLock};
use std::thread;
use std::time::Duration;
use ureq::http::{Response, Uri};

pub const USER_AGENT: &str = concat!(
    "TurtleTech-meerkat/",
    env!("CARGO_PKG_VERSION"),
    " (+https://meerkat.turtletech.us; zero-telemetry)"
);

/// Hard cap on any single HTTP response body (16 MiB) to prevent memory exhaustion.
pub const MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// Cap on a response body that is read while it arrives.
const MAX_STREAM_BYTES: u64 = 256 * 1024 * 1024;

/// Time for a response body that is read while it arrives.
const STREAM_TIMEOUT: Duration = Duration::from_secs(120);

/// Maximum number of retries for transient 429 / 5xx responses.
const MAX_RETRIES: u32 = 2;

/// Maximum number of redirects followed for one request.
const MAX_REDIRECTS: u32 = 5;

/// Reject unsafe URLs (non-HTTPS remote schemes, userinfo, control characters, empty hosts).
/// Allows `http://` exclusively for loopback (`127.0.0.1`, `localhost`, `[::1]`) in tests.
pub fn validate_remote_url(url: &str) -> Result<(), &'static str> {
    parse_remote_url(url).map(|_| ())
}

/// Validate `url` with the parser the client connects with, so both agree on the host.
fn parse_remote_url(url: &str) -> Result<Uri, &'static str> {
    if url.is_empty() || url.len() > 4096 {
        return Err("url empty or exceeds 4096 bytes");
    }
    if url.bytes().any(|b| b <= b' ' || b == 0x7f) {
        return Err("url contains control characters or unescaped whitespace");
    }
    let uri: Uri = url.parse().map_err(|_| "url is not a valid URI")?;
    match uri.scheme_str() {
        Some("https") => {}
        Some("http") if is_loopback(&uri) => {}
        Some("http") => return Err("plaintext http:// is only allowed for loopback addresses"),
        _ => return Err("only https:// URLs are permitted"),
    }
    let authority = uri.authority().ok_or("url missing valid host")?;
    if authority.as_str().contains('@') {
        return Err("url userinfo is not allowed");
    }
    let host = authority.host();
    if host.is_empty() || host.starts_with('.') {
        return Err("url missing valid host");
    }
    if authority.as_str().len() != host.len() && authority.port().is_none() {
        return Err("url port is not valid");
    }
    Ok(uri)
}

/// Whether `value` is one plain path segment, so that no server reads it as another route.
pub fn is_path_segment(value: &str) -> bool {
    !matches!(value, "" | "." | "..")
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-._".contains(&b))
}

/// Percent-encode everything but unreserved characters (RFC 3986, section 2.3), so that
/// `value` stays one path segment or one query value.
pub fn encode_component(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for byte in value.bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// Percent-encode a path, such as a DOI, and keep its slashes.
pub fn encode_path(value: &str) -> String {
    let segments: Vec<String> = value.split('/').map(encode_component).collect();
    segments.join("/")
}

fn is_loopback(uri: &Uri) -> bool {
    uri.host().is_some_and(|host| {
        ["127.0.0.1", "[::1]", "localhost"]
            .iter()
            .any(|name| host.eq_ignore_ascii_case(name))
    })
}

fn same_origin(a: &Uri, b: &Uri) -> bool {
    let port = |uri: &Uri| {
        let default = if uri.scheme_str() == Some("https") {
            443
        } else {
            80
        };
        uri.port_u16().unwrap_or(default)
    };
    a.scheme_str() == b.scheme_str()
        && port(a) == port(b)
        && a.host()
            .zip(b.host())
            .is_some_and(|(a, b)| a.eq_ignore_ascii_case(b))
}

/// Resolve a `Location` value against the URL that sent it (RFC 3986, section 5.2).
fn resolve_location(base: &Uri, location: &str) -> Option<String> {
    let location = location.split('#').next().filter(|rest| !rest.is_empty())?;
    let delimiter = location.find([':', '/', '?']);
    if delimiter.is_some_and(|at| location[at..].starts_with(':')) {
        return Some(location.to_string());
    }
    let scheme = base.scheme_str()?;
    if location.starts_with("//") {
        return Some(format!("{scheme}:{location}"));
    }
    let (path, query) = location.split_at(location.find('?').unwrap_or(location.len()));
    let joined = if path.is_empty() {
        base.path().to_string()
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        let directory = base.path().rsplit_once('/').map_or("", |(head, _)| head);
        format!("{directory}/{path}")
    };
    let mut segments: Vec<&str> = Vec::new();
    let mut rest = joined.split('/').skip(1).peekable();
    while let Some(segment) = rest.next() {
        if !matches!(segment, "." | "..") {
            segments.push(segment);
            continue;
        }
        if segment == ".." {
            segments.pop();
        }
        if rest.peek().is_none() {
            segments.push("");
        }
    }
    let authority = base.authority()?;
    Some(format!(
        "{scheme}://{authority}/{}{query}",
        segments.join("/")
    ))
}

/// The URL a redirect leads to, or `None` when the policy does not allow following it.
fn next_hop(current: &Uri, location: &str) -> Option<Uri> {
    let next = parse_remote_url(&resolve_location(current, location)?).ok()?;
    (is_loopback(current) || !is_loopback(&next)).then_some(next)
}

/// Whether two hosts are the same, or one lies below the other, as `www.example.org` below
/// `example.org`.
fn same_site(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_ascii_lowercase(), b.to_ascii_lowercase());
    let below = |host: &str, site: &str| {
        host.strip_suffix(site)
            .is_some_and(|head| head.ends_with('.'))
    };
    a == b || below(&a, &b) || below(&b, &a)
}

pub trait HttpFetcher: Sync {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value>;
    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>>;
    fn post_json(&self, _url: &str, _body: &Value, _auth_bearer: Option<&str>) -> Option<Value> {
        None
    }

    /// Hand a JSON document to `read` while it arrives, for one that is too long to hold. `true`
    /// when it was read to its end. A repeated request calls `read` again from the start.
    fn read_json(&self, url: &str, auth_bearer: Option<&str>, read: ReadJson<'_>) -> bool {
        self.get_json(url, auth_bearer)
            .and_then(|value| serde_json::to_vec(&value).ok())
            .is_some_and(|bytes| read(&mut bytes.as_slice()).is_ok())
    }
}

/// Takes what it needs from a JSON document.
pub type ReadJson<'a> = &'a mut dyn FnMut(&mut dyn Read) -> serde_json::Result<()>;

/// URL of a request and SHA-256 of the bearer token it was sent with.
type CacheKey = (String, Option<String>);

type ResponseCache = Arc<RwLock<HashMap<CacheKey, Option<Vec<u8>>>>>;

#[derive(Clone)]
pub struct UreqFetcher {
    agent: ureq::Agent,
    cache: ResponseCache,
    /// Hosts that a redirect may lead to from everywhere.
    redirect_hosts: HashSet<String>,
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
            .max_redirects(0)
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
            .http_status_as_error(false)
            .build();
        Self {
            agent: ureq::Agent::new_with_config(cfg),
            cache: Arc::new(RwLock::new(HashMap::new())),
            redirect_hosts: HashSet::new(),
        }
    }

    /// Also follow redirects to the hosts of `urls`, such as those a manifest names.
    pub fn allow_redirects_to<'a>(mut self, urls: impl IntoIterator<Item = &'a str>) -> Self {
        let hosts = urls.into_iter().filter_map(|url| {
            let uri = parse_remote_url(url).ok()?;
            uri.host().map(str::to_ascii_lowercase)
        });
        self.redirect_hosts.extend(hosts);
        self
    }

    /// The URL a redirect leads to, or `None` when it is not followed.
    fn follow(&self, current: &Uri, location: &str) -> Option<Uri> {
        let next = next_hop(current, location)?;
        let (from, to) = (current.host()?, next.host()?);
        let allowed = same_site(from, to)
            || (is_loopback(current) && is_loopback(&next))
            || self.redirect_hosts.contains(&to.to_ascii_lowercase());
        if !allowed {
            eprintln!(
                "[warn] a redirect from {from} to {to} is not followed: name the final address in the manifest"
            );
        }
        allowed.then_some(next)
    }

    /// Number of entries currently memoized in the per-run response cache.
    pub fn cache_len(&self) -> usize {
        self.cache.read().map(|c| c.len()).unwrap_or(0)
    }

    /// Remember a response. A miss does not replace the body a parallel request got for its key.
    fn memoize(&self, key: CacheKey, response: Option<Vec<u8>>) {
        if let Ok(mut cache) = self.cache.write() {
            let entry = cache.entry(key).or_default();
            if response.is_some() {
                *entry = response;
            }
        }
    }

    fn dispatch(
        &self,
        url: &Uri,
        payload: Option<&[u8]>,
        bearer: Option<&str>,
        timeout: Option<Duration>,
    ) -> Result<Response<ureq::Body>, ureq::Error> {
        let authorization = bearer.map(|token| format!("Bearer {token}"));
        if let Some(body) = payload {
            let mut req = self
                .agent
                .post(url)
                .header("User-Agent", USER_AGENT)
                .header("Accept", "application/json")
                .header("Content-Type", "application/json");
            if let Some(value) = &authorization {
                req = req.header("Authorization", value);
            }
            req.send(body)
        } else {
            let mut req = self.agent.get(url);
            if timeout.is_some() {
                req = req.config().timeout_global(timeout).build();
            }
            let mut req = req
                .header("User-Agent", USER_AGENT)
                .header("Accept", "application/octet-stream, application/json");
            if let Some(value) = &authorization {
                req = req.header("Authorization", value);
            }
            req.call()
        }
    }

    /// Send one request (a `POST` when there is a payload), follow its redirects and hold the body.
    fn exchange(
        &self,
        url: &Uri,
        payload: Option<&[u8]>,
        auth_bearer: Option<&str>,
        max_retry_after: u64,
    ) -> FetchOutcome<Vec<u8>> {
        self.exchange_with(
            url,
            payload,
            auth_bearer,
            max_retry_after,
            None,
            &mut |body| match body.with_config().limit(MAX_RESPONSE_BYTES).read_to_vec() {
                Ok(bytes) => FetchOutcome::Ok(bytes),
                Err(ureq::Error::BodyExceedsLimit(_)) => FetchOutcome::PermanentMiss,
                Err(_) => FetchOutcome::Transient,
            },
        )
    }

    /// Send one request, follow its redirects and let `accept` read the body.
    fn exchange_with<T>(
        &self,
        url: &Uri,
        payload: Option<&[u8]>,
        auth_bearer: Option<&str>,
        max_retry_after: u64,
        timeout: Option<Duration>,
        accept: &mut dyn FnMut(&mut ureq::Body) -> FetchOutcome<T>,
    ) -> FetchOutcome<T> {
        let mut url = url.clone();
        let mut payload = payload;
        let mut bearer = auth_bearer;
        for _ in 0..=MAX_REDIRECTS {
            let Ok(mut resp) = self.dispatch(&url, payload, bearer, timeout) else {
                return FetchOutcome::Transient;
            };
            let header = |name: &str| resp.headers().get(name).and_then(|v| v.to_str().ok());
            match resp.status().as_u16() {
                200..=299 => return accept(resp.body_mut()),
                // Replaying a payload would hand it to a host the caller never named.
                307 | 308 if payload.is_some() => return FetchOutcome::PermanentMiss,
                301..=303 | 307 | 308 => {
                    let Some(next) = header("location").and_then(|loc| self.follow(&url, loc))
                    else {
                        return FetchOutcome::PermanentMiss;
                    };
                    if !same_origin(&url, &next) {
                        bearer = None;
                    }
                    payload = None;
                    url = next;
                }
                429 | 502 | 503 | 504 => {
                    let retry_after = header("retry-after")
                        .and_then(|value| value.trim().parse::<u64>().ok())
                        .map(|secs| secs.min(max_retry_after));
                    return FetchOutcome::RateLimited(retry_after);
                }
                401 | 403 if auth_bearer.is_some() => return FetchOutcome::Denied,
                _ => return FetchOutcome::PermanentMiss,
            }
        }
        FetchOutcome::PermanentMiss
    }
}

enum FetchOutcome<T> {
    Ok(T),
    RateLimited(Option<u64>),
    Transient,
    PermanentMiss,
    /// The server refused the supplied token. Hosts also answer this way while a token is
    /// throttled, so the refusal is not memoized.
    Denied,
}

impl HttpFetcher for UreqFetcher {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value> {
        let bytes = self.get_bytes(url, auth_bearer)?;
        serde_json::from_slice(&bytes).ok()
    }

    fn post_json(&self, url: &str, body: &Value, auth_bearer: Option<&str>) -> Option<Value> {
        let uri = parse_remote_url(url).ok()?;
        let payload = serde_json::to_vec(body).ok()?;
        for attempt in 0..=MAX_RETRIES {
            match self.exchange(&uri, Some(&payload), auth_bearer, 10) {
                FetchOutcome::Ok(bytes) => return serde_json::from_slice(&bytes).ok(),
                FetchOutcome::PermanentMiss | FetchOutcome::Denied => return None,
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

    fn read_json(&self, url: &str, auth_bearer: Option<&str>, read: ReadJson<'_>) -> bool {
        let Ok(uri) = parse_remote_url(url) else {
            return false;
        };
        let timeout = Some(STREAM_TIMEOUT);
        for attempt in 0..=MAX_RETRIES {
            let outcome =
                self.exchange_with(&uri, None, auth_bearer, 5, timeout, &mut |body: &mut _| {
                    let body: &mut ureq::Body = body;
                    let reader = body.with_config().limit(MAX_STREAM_BYTES).reader();
                    match read(&mut BufReader::with_capacity(1 << 16, reader)) {
                        Ok(()) => FetchOutcome::Ok(()),
                        Err(e) if e.is_io() || e.is_eof() => FetchOutcome::Transient,
                        Err(_) => FetchOutcome::PermanentMiss,
                    }
                });
            let retry_after = match outcome {
                FetchOutcome::Ok(()) => return true,
                FetchOutcome::PermanentMiss | FetchOutcome::Denied => return false,
                FetchOutcome::RateLimited(retry_after) => retry_after,
                FetchOutcome::Transient => None,
            };
            if attempt < MAX_RETRIES {
                let wait = retry_after
                    .map(Duration::from_secs)
                    .unwrap_or_else(|| Duration::from_millis(250 * (1u64 << attempt)));
                thread::sleep(wait);
            }
        }
        false
    }

    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>> {
        let uri = parse_remote_url(url).ok()?;
        let cache_key = (
            uri.to_string(),
            auth_bearer.map(|token| sha256_hex(token.as_bytes())),
        );
        if let Ok(guard) = self.cache.read()
            && let Some(hit) = guard.get(&cache_key)
        {
            return hit.clone();
        }

        let mut result: Option<Vec<u8>> = None;
        let mut cacheable = false;

        for attempt in 0..=MAX_RETRIES {
            match self.exchange(&uri, None, auth_bearer, 5) {
                FetchOutcome::Ok(bytes) => {
                    result = Some(bytes);
                    cacheable = true;
                    break;
                }
                FetchOutcome::PermanentMiss => {
                    cacheable = true;
                    break;
                }
                FetchOutcome::Denied => break,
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

        if cacheable {
            self.memoize(cache_key, result.clone());
        }
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::{BufRead, BufReader, Read, Write};
    use std::net::{SocketAddr, TcpListener, TcpStream};
    use std::sync::Mutex;

    /// Loopback server that answers with `respond` and records every request it receives.
    struct Probe {
        addr: SocketAddr,
        log: Arc<Mutex<Vec<String>>>,
    }

    impl Probe {
        fn spawn(respond: impl Fn(&str) -> String + Send + 'static) -> Self {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            let log = Arc::new(Mutex::new(Vec::new()));
            let seen = Arc::clone(&log);
            thread::spawn(move || {
                for mut stream in listener.incoming().flatten() {
                    let request = read_request(&mut stream);
                    seen.lock().unwrap().push(request.clone());
                    // A client that has read enough hangs up. The next one still gets an answer.
                    let _ = stream.write_all(respond(&request).as_bytes());
                }
            });
            Self { addr, log }
        }

        fn url(&self, path: &str) -> String {
            format!("http://{}{path}", self.addr)
        }

        fn requests(&self, path: &str) -> Vec<String> {
            let log = self.log.lock().unwrap();
            log.iter()
                .filter(|request| request_path(request) == path)
                .cloned()
                .collect()
        }

        fn hits(&self) -> usize {
            self.log.lock().unwrap().len()
        }
    }

    fn read_request(stream: &mut TcpStream) -> String {
        let mut reader = BufReader::new(stream);
        let mut request = String::new();
        let mut body_len = 0;
        loop {
            let mut line = String::new();
            reader.read_line(&mut line).unwrap();
            request.push_str(&line);
            if let Some(len) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                body_len = len.trim().parse().unwrap();
            }
            if line.trim().is_empty() {
                break;
            }
        }
        let mut body = vec![0u8; body_len];
        reader.read_exact(&mut body).unwrap();
        request + &String::from_utf8(body).unwrap()
    }

    fn reply(status: &str, headers: &str, body: &str) -> String {
        format!(
            "HTTP/1.1 {status}\r\nContent-Length: {}\r\nConnection: close\r\n{headers}\r\n{body}",
            body.len()
        )
    }

    fn redirect(status: &str, location: &str) -> String {
        reply(status, &format!("Location: {location}\r\n"), "")
    }

    fn request_path(request: &str) -> &str {
        request.split_whitespace().nth(1).unwrap_or("")
    }

    fn has_bearer(request: &str, token: &str) -> bool {
        request
            .to_ascii_lowercase()
            .contains(&format!("authorization: bearer {token}\r\n"))
    }

    #[test]
    fn userinfo_and_lookalike_hosts_cannot_smuggle_the_request_host() {
        for bad in [
            "http://127.0.0.1:x@169.254.169.254/latest/meta-data/",
            "http://localhost:9@attacker.example/",
            "http://[::1]:x@169.254.169.254/",
            "https://user:secret@example.org/private",
            "http://user@127.0.0.1/",
            "http://0.0.0.0/",
            "http://2130706433/",
            "http://127.0.0.1.evil.example/",
            "http://[::ffff:127.0.0.1]/",
            "ftp://127.0.0.1/file",
            "http://10.0.0.1/",
            "https://example.org:port/",
            "https://example.org:65536/",
        ] {
            assert!(validate_remote_url(bad).is_err(), "{bad}");
        }
        for good in [
            "http://127.0.0.1:8080/stats.json",
            "http://127.0.0.1/stats.json",
            "http://LOCALHOST:3000/test",
            "http://[::1]:9000/test",
            "http://[::1]/test",
            "HTTPS://example.org/path?q=@ok",
            "https://example.org:8443/a@b",
            "https://example.org/a#b",
            "https://example.org",
        ] {
            assert_eq!(validate_remote_url(good), Ok(()), "{good}");
        }

        let probe = Probe::spawn(|request| reply("200 OK", "", request_path(request)));
        let fetcher = UreqFetcher::with_timeout(2);
        let smuggled = format!("http://127.0.0.1:x@{}/secret", probe.addr);
        assert!(fetcher.get_bytes(&smuggled, Some("alpha")).is_none());
        assert_eq!(probe.hits(), 0);
        assert_eq!(fetcher.get_bytes(&probe.url("/ok"), None).unwrap(), b"/ok");
        assert_eq!(probe.hits(), 1);
    }

    #[test]
    fn values_stay_inside_the_url_part_they_are_encoded_for() {
        assert_eq!(
            encode_component("30d&a=b/../c d#é"),
            "30d%26a%3Db%2F..%2Fc%20d%23%C3%A9"
        );
        assert_eq!(
            encode_path("10.1000/182_a-b.c~d/(x)<y>#z"),
            "10.1000/182_a-b.c~d/%28x%29%3Cy%3E%23z"
        );
        for segment in ["widgets", "a.b-c_D9", "...", ".git"] {
            assert!(is_path_segment(segment), "{segment}");
        }
        for not_one in [
            "", ".", "..", "a/b", "a%2Fb", "a b", "a?b", "a#b", "a\\b", "é",
        ] {
            assert!(!is_path_segment(not_one), "{not_one}");
        }
    }

    #[test]
    fn redirect_targets_are_resolved_before_the_policy_check() {
        let public = parse_remote_url("https://example.org/dir/start?q=1").unwrap();
        for (location, expected) in [
            ("/stats.json", "https://example.org/stats.json"),
            ("stats.json", "https://example.org/dir/stats.json"),
            ("?page=2", "https://example.org/dir/start?page=2"),
            ("../a/./b?c=../d", "https://example.org/a/b?c=../d"),
            ("../../..", "https://example.org/"),
            ("//cdn.example.org/x", "https://cdn.example.org/x"),
            ("https://cdn.example.org/y#top", "https://cdn.example.org/y"),
        ] {
            let next = next_hop(&public, location).map(|uri| uri.to_string());
            assert_eq!(next.as_deref(), Some(expected), "{location}");
        }
        for location in [
            "",
            "#top",
            "https://example.org/a b",
            "https://user@example.org/",
            "ftp://example.org/file",
            "javascript:alert(1)",
            "http://example.org/",
            "http://127.0.0.1:9000/",
            "https://localhost/",
            "https://[::1]:9000/",
        ] {
            assert_eq!(next_hop(&public, location), None, "{location}");
        }

        let local = parse_remote_url("http://127.0.0.1:8080/start").unwrap();
        assert!(next_hop(&local, "http://localhost:9000/").is_some());
        assert!(next_hop(&local, "http://169.254.169.254/latest/meta-data/").is_none());
        assert!(next_hop(&local, "//169.254.169.254/latest/meta-data/").is_none());
    }

    #[test]
    fn a_redirect_stays_on_its_site_or_goes_where_the_manifest_points() {
        let fetcher = UreqFetcher::with_timeout(2);
        let follows = |fetcher: &UreqFetcher, from: &str, to: &str| {
            fetcher
                .follow(&parse_remote_url(from).unwrap(), to)
                .is_some()
        };
        let docs = "https://acme.github.io/widgets/stats.json";
        for (from, to) in [
            (docs, "/widgets/latest/stats.json"),
            ("https://example.org/a", "https://www.example.org/a"),
            ("https://www.Example.org/a", "https://example.org/a"),
        ] {
            assert!(follows(&fetcher, from, to), "{from} {to}");
        }
        for (from, to) in [
            (docs, "https://widgets.example/stats.json"),
            ("https://example.org/a", "https://badexample.org/a"),
            ("https://example.org/a", "https://169.254.169.254/latest"),
            ("https://api.example.org/a", "https://cdn.example.org/a"),
            ("http://127.0.0.1:8080/a", "https://example.org/a"),
        ] {
            assert!(!follows(&fetcher, from, to), "{from} {to}");
        }

        let named = fetcher.allow_redirects_to(["https://Widgets.example/docs", "", "not a url"]);
        assert!(follows(&named, docs, "https://widgets.example/stats.json"));
        assert!(!follows(&named, docs, "https://other.example/stats.json"));
        assert!(!follows(&named, docs, "http://widgets.example/stats.json"));
    }

    #[test]
    fn origins_compare_scheme_host_and_effective_port() {
        let origin = |url: &str| parse_remote_url(url).unwrap();
        let base = origin("https://Example.org/a");
        assert!(same_origin(&base, &origin("https://example.org:443/b")));
        assert!(!same_origin(&base, &origin("https://example.org:8443/a")));
        assert!(!same_origin(&base, &origin("https://api.example.org/a")));
        assert!(!same_origin(
            &origin("https://localhost/a"),
            &origin("http://localhost:443/a")
        ));
    }

    #[test]
    fn redirects_are_revalidated_and_the_bearer_stays_on_its_origin() {
        let land = Probe::spawn(|_| reply("200 OK", "", "{\"land\":true}"));
        let land_url = land.url("/land");
        let gate = Probe::spawn(move |request| match request_path(request) {
            "/same" => redirect("302 Found", "/secret"),
            "/secret" => reply("200 OK", "", "{\"secret\":true}"),
            "/cross" => redirect("302 Found", &land_url),
            "/cross-permanent" => redirect("308 Permanent Redirect", &land_url),
            "/meta" => redirect("302 Found", "http://169.254.169.254/latest/meta-data/"),
            "/userinfo" => redirect("302 Found", "http://127.0.0.1:x@169.254.169.254/"),
            "/ftp" => redirect("302 Found", "ftp://127.0.0.1/file"),
            "/loop" => redirect("302 Found", "/loop"),
            _ => reply("404 Not Found", "", ""),
        });
        let fetcher = UreqFetcher::with_timeout(2);

        let same = fetcher.get_json(&gate.url("/same"), Some("alpha"));
        assert_eq!(same, Some(json!({"secret": true})));
        assert!(has_bearer(&gate.requests("/same")[0], "alpha"));
        assert!(has_bearer(&gate.requests("/secret")[0], "alpha"));

        let crossed = fetcher.get_json(&gate.url("/cross"), Some("alpha"));
        assert_eq!(crossed, Some(json!({"land": true})));
        assert!(has_bearer(&gate.requests("/cross")[0], "alpha"));
        assert!(!has_bearer(&land.requests("/land")[0], "alpha"));

        for refused in ["/meta", "/userinfo", "/ftp"] {
            let body = fetcher.get_bytes(&gate.url(refused), Some("alpha"));
            assert_eq!(body, None, "{refused}");
            assert_eq!(gate.requests(refused).len(), 1, "{refused}");
        }
        assert_eq!(fetcher.get_bytes(&gate.url("/loop"), None), None);
        assert_eq!(gate.requests("/loop").len(), 6);

        // A redirected POST continues as a bodyless GET or not at all.
        let body = json!({"q": "payload"});
        let posted = fetcher.post_json(&gate.url("/cross"), &body, Some("beta"));
        assert_eq!(posted, Some(json!({"land": true})));
        assert!(gate.requests("/cross")[1].ends_with("{\"q\":\"payload\"}"));
        let landed = land.requests("/land");
        assert!(landed[1].starts_with("GET /land ") && !landed[1].contains("payload"));
        assert!(!has_bearer(&landed[1], "beta"));
        let replayed = fetcher.post_json(&gate.url("/cross-permanent"), &body, None);
        assert_eq!(replayed, None);
        assert_eq!(land.hits(), 2);
    }

    #[test]
    fn response_cache_is_isolated_by_bearer_and_skips_denials() {
        let denials = Mutex::new(1u32);
        let probe = Probe::spawn(move |request| {
            if request_path(request) == "/throttled" {
                let mut left = denials.lock().unwrap();
                if *left > 0 {
                    *left -= 1;
                    return reply("403 Forbidden", "", "");
                }
                return reply("200 OK", "", "allowed");
            }
            let body = ["alpha", "beta"]
                .into_iter()
                .find(|token| has_bearer(request, token))
                .unwrap_or("public");
            reply("200 OK", "", body)
        });
        let fetcher = UreqFetcher::with_timeout(2);
        let who = probe.url("/who");
        for _ in 0..2 {
            assert_eq!(fetcher.get_bytes(&who, Some("alpha")).unwrap(), b"alpha");
            assert_eq!(fetcher.get_bytes(&who, Some("beta")).unwrap(), b"beta");
            assert_eq!(fetcher.get_bytes(&who, None).unwrap(), b"public");
        }
        assert_eq!(probe.requests("/who").len(), 3);
        assert_eq!(fetcher.cache_len(), 3);

        let throttled = probe.url("/throttled");
        assert_eq!(fetcher.get_bytes(&throttled, Some("alpha")), None);
        let retried = fetcher.get_bytes(&throttled, Some("alpha"));
        assert_eq!(retried.unwrap(), b"allowed");
    }

    #[test]
    fn a_long_document_is_read_without_holding_it() {
        // More than the cap of a held body, in items that are small.
        let item = json!({ "ndownloads": 2, "description": "x".repeat(1 << 20) }).to_string();
        let count = MAX_RESPONSE_BYTES as usize / (1 << 20) + 1;
        let body = format!("[{}]", vec![item; count].join(","));
        let cuts = Mutex::new(1u32);
        let probe = Probe::spawn(move |request| {
            let mut left = cuts.lock().unwrap();
            if request_path(request) == "/cut" && *left > 0 {
                *left -= 1;
                return "HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n[{"
                    .to_string();
            }
            reply(
                "200 OK",
                "",
                if request_path(request) == "/bad" {
                    "[}"
                } else {
                    &body
                },
            )
        });
        let fetcher = UreqFetcher::with_timeout(5);
        let long = probe.url("/files");
        assert_eq!(fetcher.get_json(&long, None), None);

        let count_items = |url: &str| {
            let mut items = 0;
            let read = fetcher.read_json(url, None, &mut |body| {
                items = serde_json::from_reader::<_, Vec<serde::de::IgnoredAny>>(body)?.len();
                Ok(())
            });
            (read, items)
        };
        assert_eq!(count_items(&long), (true, count));
        assert_eq!(count_items(&probe.url("/cut")), (true, count));
        assert_eq!(count_items(&probe.url("/bad")), (false, 0));
        assert_eq!(probe.requests("/bad").len(), 1);
    }

    #[test]
    fn a_late_miss_does_not_replace_a_memoized_body() {
        let fetcher = UreqFetcher::with_timeout(2);
        let url = "https://example.org/stats.json";
        let key = || (url.to_string(), None);
        fetcher.memoize(key(), None);
        assert_eq!(fetcher.get_bytes(url, None), None);
        fetcher.memoize(key(), Some(b"{}".to_vec()));
        fetcher.memoize(key(), None);
        assert_eq!(fetcher.get_bytes(url, None).unwrap(), b"{}");
    }

    #[test]
    fn truncated_bodies_are_retried_and_not_memoized_as_missing() {
        let cuts = Mutex::new(1u32);
        let probe = Probe::spawn(move |_| {
            let mut left = cuts.lock().unwrap();
            if *left > 0 {
                *left -= 1;
                return "HTTP/1.1 200 OK\r\nContent-Length: 64\r\nConnection: close\r\n\r\n{"
                    .to_string();
            }
            reply("200 OK", "", "{\"ok\":1}")
        });
        let fetcher = UreqFetcher::with_timeout(2);
        let url = probe.url("/stats.json");
        assert_eq!(fetcher.get_json(&url, None), Some(json!({"ok": 1})));
        assert_eq!(probe.hits(), 2);
    }
}
