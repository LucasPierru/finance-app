//! Access and refresh tokens (HS256 JWTs), compatible with tokens issued by the Node backend.

use std::time::Duration;

use jsonwebtoken::{decode, encode, Algorithm, DecodingKey, EncodingKey, Header, Validation};
use serde::{Deserialize, Serialize};

use crate::error::{AppError, AppResult};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TokenType {
    Access,
    Refresh,
}

#[derive(Debug, Serialize, Deserialize)]
struct Claims {
    sub: String,
    email: String,
    #[serde(rename = "type")]
    token_type: TokenType,
    jti: String,
    iat: i64,
    exp: i64,
}

/// Who a valid token belongs to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Identity {
    pub user_id: String,
    pub email: String,
}

pub fn create_token(
    user_id: &str,
    email: &str,
    token_type: TokenType,
    secret: &str,
    ttl: Duration,
) -> AppResult<String> {
    let now = chrono::Utc::now().timestamp();
    let ttl_secs = i64::try_from(ttl.as_secs()).unwrap_or(i64::MAX / 2);
    let claims = Claims {
        sub: user_id.to_string(),
        email: email.to_string(),
        token_type,
        jti: uuid::Uuid::new_v4().to_string(),
        iat: now,
        exp: now.saturating_add(ttl_secs),
    };
    Ok(encode(
        &Header::new(Algorithm::HS256),
        &claims,
        &EncodingKey::from_secret(secret.as_bytes()),
    )?)
}

pub fn verify_token(token: &str, secret: &str, expected: TokenType) -> AppResult<Identity> {
    let mut validation = Validation::new(Algorithm::HS256);
    validation.leeway = 0;

    let invalid = || AppError::unauthorized("Invalid or expired token");
    let data = decode::<Claims>(
        token,
        &DecodingKey::from_secret(secret.as_bytes()),
        &validation,
    )
    .map_err(|_| invalid())?;

    if data.claims.token_type != expected {
        return Err(invalid());
    }
    Ok(Identity {
        user_id: data.claims.sub,
        email: data.claims.email,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Signed by the Node backend with secret "test-jwt-secret", valid for 10 years.
    const NODE_TOKEN: &str = "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9.eyJzdWIiOiJ1c2VyLTEiLCJlbWFpbCI6ImFAYi5jbyIsInR5cGUiOiJhY2Nlc3MiLCJqdGkiOiJqMSIsImlhdCI6MTc5NjU4NDAwOSwiZXhwIjoyMTExOTQ0MDA5fQ.A-0E2pGTnSU0QKoIU6B1wj7tytnF2EZJ1ffY12royf0";

    #[test]
    fn accepts_tokens_issued_by_node() {
        let identity = verify_token(NODE_TOKEN, "test-jwt-secret", TokenType::Access).unwrap();
        assert_eq!(
            identity,
            Identity {
                user_id: "user-1".into(),
                email: "a@b.co".into()
            }
        );
    }

    #[test]
    fn rejects_wrong_type_secret_and_expiry() {
        assert!(verify_token(NODE_TOKEN, "test-jwt-secret", TokenType::Refresh).is_err());
        assert!(verify_token(NODE_TOKEN, "wrong", TokenType::Access).is_err());

        let expired = create_token("u", "e@x.io", TokenType::Access, "s", Duration::ZERO).unwrap();
        std::thread::sleep(Duration::from_millis(1100));
        assert!(verify_token(&expired, "s", TokenType::Access).is_err());
    }

    #[test]
    fn round_trips() {
        let token = create_token(
            "u1",
            "e@x.io",
            TokenType::Refresh,
            "s",
            Duration::from_secs(60),
        )
        .unwrap();
        let identity = verify_token(&token, "s", TokenType::Refresh).unwrap();
        assert_eq!(identity.user_id, "u1");
    }
}
