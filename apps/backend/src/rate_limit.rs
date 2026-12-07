//! Fixed-window rate limiting, kept in memory.
//!
//! The client IP is resolved once per request by [`resolve_client_ip`]: from the proxy's header
//! when `CLIENT_IP_HEADER` is set (behind DigitalOcean's load balancer every connection comes from
//! the proxy), otherwise from the connection.
//!
//! The app-wide limit ([`rate_limit_per_client`]) counts signed-in requests per user, not per IP:
//! the requests the SvelteKit server makes while rendering pages all come from the frontend
//! server's IP, so per IP every user would share one budget, and running out of it signed people
//! out (the session check got a 429).

use std::collections::HashMap;
use std::hash::Hash;
use std::net::{IpAddr, Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::extract::{ConnectInfo, Request, State};
use axum::http::header::RETRY_AFTER;
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use crate::cookies::{bearer_token, read_cookie, ACCESS_TOKEN_COOKIE, REFRESH_TOKEN_COOKIE};
use crate::jwt::{verify_token, TokenType};
use crate::state::AppState;

/// Who a request is counted against.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ClientKey {
    /// A valid access token, or on a refresh, a valid refresh token.
    User(String),
    Ip(IpAddr),
}

#[derive(Clone)]
pub struct RateLimiter<K = IpAddr> {
    limit: u32,
    window: Duration,
    clients: Arc<Mutex<HashMap<K, (Instant, u32)>>>,
}

impl<K: Eq + Hash> RateLimiter<K> {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            clients: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Counts one request. Returns how long to wait if the client is over the limit.
    fn hit(&self, key: K) -> Result<(), Duration> {
        let now = Instant::now();
        // A poisoned lock only means another request panicked mid-update; the map is still usable.
        let mut clients = self
            .clients
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if clients.len() > 10_000 {
            clients.retain(|_, (started, _)| now.duration_since(*started) < self.window);
        }

        let entry = clients.entry(key).or_insert((now, 0));
        if now.duration_since(entry.0) >= self.window {
            *entry = (now, 0);
        }
        entry.1 += 1;

        if entry.1 > self.limit {
            Err(self.window.saturating_sub(now.duration_since(entry.0)))
        } else {
            Ok(())
        }
    }
}

/// The client's IP address, stored in the request's extensions by [`resolve_client_ip`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClientIp(pub IpAddr);

/// Middleware: `axum::middleware::from_fn_with_state(header, resolve_client_ip)`, outside every
/// rate limiter. `header` is the trusted proxy's client-IP header, if any.
pub async fn resolve_client_ip(
    State(header): State<Option<HeaderName>>,
    mut request: Request,
    next: Next,
) -> Response {
    let connection_ip = request
        .extensions()
        .get::<ConnectInfo<SocketAddr>>()
        .map(|info| info.0.ip());
    let ip = header
        .as_ref()
        .and_then(|name| ip_from_header(request.headers(), name))
        .or(connection_ip)
        .unwrap_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED));
    request.extensions_mut().insert(ClientIp(ip));
    next.run(request).await
}

/// The last address in the header: the one the nearest proxy added (earlier entries of an
/// `X-Forwarded-For`-style list may come from the client).
fn ip_from_header(headers: &HeaderMap, name: &HeaderName) -> Option<IpAddr> {
    let value = headers.get(name)?.to_str().ok()?;
    value.rsplit(',').next()?.trim().parse().ok()
}

fn client_ip(request: &Request) -> IpAddr {
    request
        .extensions()
        .get::<ClientIp>()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |client| client.0)
}

fn too_many_requests(retry_after: Duration) -> Response {
    let mut response = (
        StatusCode::TOO_MANY_REQUESTS,
        Json(json!({ "message": "Too many requests, please try again later." })),
    )
        .into_response();
    if let Ok(value) = HeaderValue::from_str(&retry_after.as_secs().max(1).to_string()) {
        response.headers_mut().insert(RETRY_AFTER, value);
    }
    response
}

/// Middleware: `axum::middleware::from_fn_with_state(limiter, rate_limit)`. Per client IP, for
/// the endpoints that send or check a login code.
pub async fn rate_limit(
    State(limiter): State<RateLimiter>,
    request: Request,
    next: Next,
) -> Response {
    match limiter.hit(client_ip(&request)) {
        Ok(()) => next.run(request).await,
        Err(retry_after) => too_many_requests(retry_after),
    }
}

/// The app-wide limits: per user for a request with a valid token, per IP otherwise.
#[derive(Clone)]
pub struct ClientLimits {
    pub users: RateLimiter<ClientKey>,
    pub anonymous: RateLimiter<ClientKey>,
}

/// Who `headers` belong to: the access token's user, else the refresh token's (a refresh comes
/// with an expired access token). Only the signature and expiry are checked, which is enough to
/// count requests: a forged token falls back to the IP.
pub fn token_user(headers: &HeaderMap, state: &AppState) -> Option<String> {
    let access = bearer_token(headers).or_else(|| read_cookie(headers, ACCESS_TOKEN_COOKIE));
    if let Some(identity) = access.and_then(|token| {
        verify_token(&token, &state.config.jwt_access_secret, TokenType::Access).ok()
    }) {
        return Some(identity.user_id);
    }
    read_cookie(headers, REFRESH_TOKEN_COOKIE)
        .and_then(|token| {
            verify_token(&token, &state.config.jwt_refresh_secret, TokenType::Refresh).ok()
        })
        .map(|identity| identity.user_id)
}

/// Middleware: `axum::middleware::from_fn_with_state((limits, state), rate_limit_per_client)`.
pub async fn rate_limit_per_client(
    State((limits, state)): State<(ClientLimits, AppState)>,
    request: Request,
    next: Next,
) -> Response {
    let result = match token_user(request.headers(), &state) {
        Some(user) => limits.users.hit(ClientKey::User(user)),
        None => limits.anonymous.hit(ClientKey::Ip(client_ip(&request))),
    };
    match result {
        Ok(()) => next.run(request).await,
        Err(retry_after) => too_many_requests(retry_after),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_the_limit_and_resets_after_the_window() {
        let limiter = RateLimiter::new(2, Duration::from_millis(50));
        let ip = IpAddr::V4(Ipv4Addr::LOCALHOST);
        assert!(limiter.hit(ip).is_ok());
        assert!(limiter.hit(ip).is_ok());
        assert!(limiter.hit(ip).is_err());
        assert!(limiter.hit(IpAddr::V4(Ipv4Addr::BROADCAST)).is_ok());
        std::thread::sleep(Duration::from_millis(60));
        assert!(limiter.hit(ip).is_ok());
    }

    #[test]
    fn counts_users_apart_from_each_other_and_from_ips() {
        let limiter = RateLimiter::new(1, Duration::from_secs(60));
        let ip = ClientKey::Ip(IpAddr::V4(Ipv4Addr::LOCALHOST));
        assert!(limiter.hit(ip.clone()).is_ok());
        assert!(limiter.hit(ip).is_err());
        assert!(limiter.hit(ClientKey::User("a".into())).is_ok());
        assert!(limiter.hit(ClientKey::User("b".into())).is_ok());
        assert!(limiter.hit(ClientKey::User("a".into())).is_err());
    }

    #[test]
    fn reads_the_ip_the_proxy_added() {
        let name = HeaderName::from_static("x-forwarded-for");
        let mut headers = HeaderMap::new();
        assert_eq!(ip_from_header(&headers, &name), None);
        headers.insert(&name, HeaderValue::from_static("6.6.6.6, 203.0.113.7"));
        assert_eq!(
            ip_from_header(&headers, &name),
            Some(IpAddr::V4(Ipv4Addr::new(203, 0, 113, 7)))
        );
        headers.insert(&name, HeaderValue::from_static("not an ip"));
        assert_eq!(ip_from_header(&headers, &name), None);
    }
}
