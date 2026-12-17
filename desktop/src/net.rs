//! The one module that makes HTTP calls.
//!
//! Every network request in the app goes through `Http::get_json`.
//! To swap the data source later, change this module (or the URLs in
//! `chains.rs` and `storage.rs`) and keep the same small interface.

use std::fmt;
use std::time::Duration;

#[derive(Debug, Clone)]
pub enum NetError {
    Status(u16),
    Transport(String),
    Decode(String),
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NetError::Status(code) => write!(
                f,
                "The API returned HTTP {}. Wait a moment and try again.",
                code
            ),
            NetError::Transport(msg) => write!(f, "Network error: {}", msg),
            NetError::Decode(msg) => write!(f, "The API returned data that could not be read: {}", msg),
        }
    }
}

impl std::error::Error for NetError {}

/// Small blocking HTTP client. One agent is reused for connection pooling.
#[derive(Clone)]
pub struct Http {
    agent: ureq::Agent,
}

impl Default for Http {
    fn default() -> Self {
        Self::new()
    }
}

impl Http {
    pub fn new() -> Self {
        let agent = ureq::AgentBuilder::new()
            .timeout_connect(Duration::from_secs(15))
            .timeout_read(Duration::from_secs(30))
            .timeout_write(Duration::from_secs(15))
            .user_agent("QuietLedger/0.1 (desktop)")
            .build();
        Http { agent }
    }

    /// GET a URL and parse the body as JSON. `bearer` is optional.
    pub fn get_json(&self, url: &str, bearer: Option<&str>) -> Result<serde_json::Value, NetError> {
        let mut req = self.agent.get(url);
        if let Some(token) = bearer {
            let token = token.trim();
            if !token.is_empty() {
                req = req.set("Authorization", &format!("Bearer {}", token));
            }
        }
        match req.call() {
            Ok(resp) => resp
                .into_json::<serde_json::Value>()
                .map_err(|e| NetError::Decode(e.to_string())),
            Err(ureq::Error::Status(code, _)) => Err(NetError::Status(code)),
            Err(ureq::Error::Transport(t)) => Err(NetError::Transport(t.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn error_messages_are_plain() {
        assert!(NetError::Status(429).to_string().contains("HTTP 429"));
        assert!(NetError::Transport("timeout".into()).to_string().contains("Network error"));
        assert!(NetError::Decode("bad".into()).to_string().contains("could not be read"));
    }
}
