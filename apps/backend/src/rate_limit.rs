//! Fixed-window rate limiting per client IP, kept in memory.
//!
//! The client IP is resolved once per request by [`resolve_client_ip`]: from the proxy's header
//! when `CLIENT_IP_HEADER` is set (behind DigitalOcean's load balancer every connection comes from
//! the proxy), otherwise from the connection.
//!
//! Note: requests the SvelteKit server makes during page rendering all come from the frontend
//! server's IP, so they share one budget.

use std::collections::HashMap;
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

#[derive(Clone)]
pub struct RateLimiter {
    limit: u32,
    window: Duration,
    clients: Arc<Mutex<HashMap<IpAddr, (Instant, u32)>>>,
}

impl RateLimiter {
    pub fn new(limit: u32, window: Duration) -> Self {
        Self {
            limit,
            window,
            clients: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Counts one request. Returns how long to wait if the client is over the limit.
    fn hit(&self, ip: IpAddr) -> Result<(), Duration> {
        let now = Instant::now();
        // A poisoned lock only means another request panicked mid-update; the map is still usable.
        let mut clients = self
            .clients
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if clients.len() > 10_000 {
            clients.retain(|_, (started, _)| now.duration_since(*started) < self.window);
        }

        let entry = clients.entry(ip).or_insert((now, 0));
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

/// Middleware: `axum::middleware::from_fn_with_state(limiter, rate_limit)`.
pub async fn rate_limit(
    State(limiter): State<RateLimiter>,
    request: Request,
    next: Next,
) -> Response {
    let ip = request
        .extensions()
        .get::<ClientIp>()
        .map_or(IpAddr::V4(Ipv4Addr::UNSPECIFIED), |client| client.0);

    match limiter.hit(ip) {
        Ok(()) => next.run(request).await,
        Err(retry_after) => {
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
