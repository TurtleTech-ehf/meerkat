//! Minimal, mockable HTTP client abstraction for public registry & Cap'n Proto fetches.

use serde_json::Value;
use std::time::Duration;

pub const USER_AGENT: &str =
    "TurtleTech-meerkat/0.3.0 (+https://meerkat.turtletech.us; zero-telemetry)";

pub trait HttpFetcher: Sync {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value>;
    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>>;
}

#[derive(Clone, Debug)]
pub struct UreqFetcher {
    timeout: Duration,
}

impl Default for UreqFetcher {
    fn default() -> Self {
        Self {
            timeout: Duration::from_secs(20),
        }
    }
}

impl UreqFetcher {
    pub fn with_timeout(secs: u64) -> Self {
        Self {
            timeout: Duration::from_secs(secs),
        }
    }

    fn build_agent(&self) -> ureq::Agent {
        let cfg = ureq::Agent::config_builder()
            .timeout_global(Some(self.timeout))
            .http_status_as_error(true)
            .build();
        ureq::Agent::new_with_config(cfg)
    }
}

impl HttpFetcher for UreqFetcher {
    fn get_json(&self, url: &str, auth_bearer: Option<&str>) -> Option<Value> {
        let bytes = self.get_bytes(url, auth_bearer)?;
        serde_json::from_slice(&bytes).ok()
    }

    fn get_bytes(&self, url: &str, auth_bearer: Option<&str>) -> Option<Vec<u8>> {
        let agent = self.build_agent();
        let mut req = agent
            .get(url)
            .header("User-Agent", USER_AGENT)
            .header("Accept", "application/octet-stream, application/json");
        if let Some(tok) = auth_bearer {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        let mut resp = req.call().ok()?;
        resp.body_mut().read_to_vec().ok()
    }
}
