//! Access and refresh tokens (HS256 JWTs), in the same format the earlier Node backend issued.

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

    /// A token with the exact claims the old Node backend issued, built independently of `Claims`
    /// (the server's real secrets are never used in tests).
    fn foreign_token(secret: &str) -> String {
        let claims = serde_json::json!({
            "sub": "user-1", "email": "a@b.co", "type": "access", "jti": "j1",
            "iat": chrono::Utc::now().timestamp(), "exp": chrono::Utc::now().timestamp() + 600,
        });
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    }

    #[test]
    fn accepts_tokens_in_the_node_format() {
        let token = foreign_token("test-secret");
        let identity = verify_token(&token, "test-secret", TokenType::Access).unwrap();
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
        let token = foreign_token("test-secret");
        assert!(verify_token(&token, "test-secret", TokenType::Refresh).is_err());
        assert!(verify_token(&token, "wrong", TokenType::Access).is_err());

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
