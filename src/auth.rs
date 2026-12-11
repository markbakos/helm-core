//! Access control for the local daemon. It starts processes on the user's behalf, so a random
//! browser page or another local program must not be able to drive it:
//! * `check_request` rejects unexpected `Host` headers (DNS rebinding) and foreign `Origin`s;
//! * `require_token` demands the per-install token on `/api` routes.

use std::{fs, io::Write, path::Path, sync::Arc};

use anyhow::Context;
use axum::{
    extract::{Request, State},
    http::{HeaderMap, StatusCode, header},
    middleware::Next,
    response::{IntoResponse, Response},
};

pub const COOKIE: &str = "helm_core";
const TOKEN_FILE: &str = "token";

#[derive(Clone)]
pub struct Guard {
    token: Arc<str>,
    hosts: Arc<[String]>,
}

impl Guard {
    pub fn new(token: String, port: u16) -> Self {
        let hosts = vec![format!("127.0.0.1:{port}"), format!("localhost:{port}")];
        Self {
            token: token.into(),
            hosts: hosts.into(),
        }
    }

    pub fn token_matches(&self, candidate: &str) -> bool {
        constant_time_eq(self.token.as_bytes(), candidate.as_bytes())
    }

    fn host_allowed(&self, host: &str) -> bool {
        self.hosts.iter().any(|allowed| allowed == host)
    }

    fn origin_allowed(&self, origin: &str) -> bool {
        origin
            .strip_prefix("http://")
            .is_some_and(|host| self.host_allowed(host))
    }

    fn request_token(&self, headers: &HeaderMap) -> bool {
        let bearer = headers
            .get(header::AUTHORIZATION)
            .and_then(|value| value.to_str().ok())
            .and_then(|value| value.strip_prefix("Bearer "));
        let cookie = headers
            .get_all(header::COOKIE)
            .iter()
            .filter_map(|value| value.to_str().ok())
            .flat_map(|value| value.split(';'))
            .filter_map(|pair| pair.trim().strip_prefix(COOKIE)?.strip_prefix('='))
            .next();
        bearer
            .or(cookie)
            .is_some_and(|candidate| self.token_matches(candidate))
    }
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |diff, (x, y)| diff | (x ^ y)) == 0
}

/// `bytes` random bytes as lowercase hex. Randomness failing is not recoverable for a security token.
pub fn random_hex(bytes: usize) -> String {
    let mut buf = vec![0u8; bytes];
    getrandom::fill(&mut buf).expect("operating system randomness is unavailable");
    buf.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Reads the install token, creating it (owner-only permissions) on first start.
pub fn load_or_create_token(data_dir: &Path) -> anyhow::Result<String> {
    let path = data_dir.join(TOKEN_FILE);
    match fs::read_to_string(&path) {
        Ok(token) if token.trim().len() == 64 => return Ok(token.trim().to_string()),
        Ok(_) => {} // damaged file: replace it
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error).with_context(|| format!("cannot read {}", path.display())),
    }
    let mut bytes = [0u8; 32];
    getrandom::fill(&mut bytes)
        .map_err(|error| anyhow::anyhow!("no secure randomness available: {error}"))?;
    let token: String = bytes.iter().map(|byte| format!("{byte:02x}")).collect();
    let mut options = fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(&path)
        .and_then(|mut file| file.write_all(token.as_bytes()))
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(token)
}

pub async fn check_request(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    let host_ok = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|host| guard.host_allowed(host));
    let origin_ok = request.headers().get(header::ORIGIN).is_none_or(|value| {
        value
            .to_str()
            .is_ok_and(|origin| guard.origin_allowed(origin))
    });
    if host_ok && origin_ok {
        next.run(request).await
    } else {
        StatusCode::FORBIDDEN.into_response()
    }
}

pub async fn require_token(State(guard): State<Guard>, request: Request, next: Next) -> Response {
    if guard.request_token(request.headers()) {
        next.run(request).await
    } else {
        StatusCode::UNAUTHORIZED.into_response()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn token_is_created_once_and_reused() {
        let dir = std::env::temp_dir().join(format!("helm-core-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let first = load_or_create_token(&dir).unwrap();
        assert_eq!(first.len(), 64);
        assert_eq!(first, load_or_create_token(&dir).unwrap());
        fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn only_loopback_hosts_and_origins_pass() {
        let guard = Guard::new("t".into(), 7777);
        assert!(guard.host_allowed("localhost:7777") && guard.host_allowed("127.0.0.1:7777"));
        assert!(!guard.host_allowed("evil.example:7777") && !guard.host_allowed("127.0.0.1:1"));
        assert!(guard.origin_allowed("http://localhost:7777"));
        assert!(
            !guard.origin_allowed("https://localhost:7777")
                && !guard.origin_allowed("http://evil.example")
        );
    }

    #[test]
    fn token_comparison_rejects_wrong_or_different_length() {
        let guard = Guard::new("secret".into(), 1);
        assert!(guard.token_matches("secret"));
        assert!(
            !guard.token_matches("secreT")
                && !guard.token_matches("secre")
                && !guard.token_matches("")
        );
    }
}
