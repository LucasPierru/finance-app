//! Auth cookies: `access_token` and `refresh_token`, both HttpOnly.

use axum::http::header::{COOKIE, SET_COOKIE};
use axum::http::{HeaderMap, HeaderValue};

use crate::config::Config;
use crate::error::AppResult;

pub const ACCESS_TOKEN_COOKIE: &str = "access_token";
pub const REFRESH_TOKEN_COOKIE: &str = "refresh_token";
const EXPIRED: &str = "Thu, 01 Jan 1970 00:00:00 GMT";

fn attributes(config: &Config) -> &'static str {
    if config.is_production {
        "Path=/; HttpOnly; Secure; SameSite=Lax"
    } else {
        "Path=/; HttpOnly; SameSite=Lax"
    }
}

/// `Set-Cookie` headers for a freshly issued session.
pub fn session_cookies(
    config: &Config,
    access_token: &str,
    refresh_token: &str,
) -> AppResult<HeaderMap> {
    let max_age = config.refresh_token_ttl.as_secs();
    let expires = chrono::Utc::now() + config.refresh_token_ttl;
    let attrs = attributes(config);

    let mut headers = HeaderMap::new();
    headers.append(
        SET_COOKIE,
        HeaderValue::from_str(&format!("{ACCESS_TOKEN_COOKIE}={access_token}; {attrs}"))?,
    );
    headers.append(
        SET_COOKIE,
        HeaderValue::from_str(&format!(
            "{REFRESH_TOKEN_COOKIE}={refresh_token}; Max-Age={max_age}; Expires={}; {attrs}",
            expires.format("%a, %d %b %Y %H:%M:%S GMT")
        ))?,
    );
    Ok(headers)
}

/// `Set-Cookie` headers that remove both auth cookies.
pub fn cleared_cookies(config: &Config) -> AppResult<HeaderMap> {
    let attrs = attributes(config);
    let mut headers = HeaderMap::new();
    for name in [ACCESS_TOKEN_COOKIE, REFRESH_TOKEN_COOKIE] {
        headers.append(
            SET_COOKIE,
            HeaderValue::from_str(&format!("{name}=; Expires={EXPIRED}; {attrs}"))?,
        );
    }
    Ok(headers)
}

/// Reads one cookie from the request's `Cookie` header(s).
pub fn read_cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    headers
        .get_all(COOKIE)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(key, _)| *key == name)
        .map(|(_, value)| value.to_string())
        .filter(|value| !value.is_empty())
}

/// Token from `Authorization: Bearer <token>`, if present.
pub fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let value = headers
        .get(axum::http::header::AUTHORIZATION)?
        .to_str()
        .ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then(|| token.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_cookies_and_bearer_tokens() {
        let mut headers = HeaderMap::new();
        headers.insert(
            COOKIE,
            HeaderValue::from_static("theme=dark; access_token=abc.def=; refresh_token=xyz"),
        );
        assert_eq!(
            read_cookie(&headers, ACCESS_TOKEN_COOKIE).as_deref(),
            Some("abc.def=")
        );
        assert_eq!(
            read_cookie(&headers, REFRESH_TOKEN_COOKIE).as_deref(),
            Some("xyz")
        );
        assert_eq!(read_cookie(&headers, "missing"), None);

        headers.insert(
            axum::http::header::AUTHORIZATION,
            HeaderValue::from_static("Bearer tok"),
        );
        assert_eq!(bearer_token(&headers).as_deref(), Some("tok"));
    }
}
