//! Hashing, one-time codes and encryption of Plaid access tokens at rest.
//!
//! The encrypted token format must stay byte-compatible with what the previous Node backend
//! stored, otherwise existing bank connections can't be decrypted. The tests at the bottom use
//! values produced by that Node code.

use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use anyhow::{anyhow, bail, Context};
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hkdf::Hkdf;
use rand::{Rng, RngCore};
use sha2::{Digest, Sha256};
use subtle::ConstantTimeEq;

const TOKEN_V1_PREFIX: &str = "enc:v1:";
const TOKEN_V2_PREFIX: &str = "enc:v2:";
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;

/// SHA-256 of `value`, hex-encoded. Used to store login codes and refresh tokens.
pub fn sha256_hex(value: &str) -> String {
    hex::encode(Sha256::digest(value.as_bytes()))
}

/// Compares two strings in constant time, so response timing doesn't leak how much matched.
pub fn constant_time_eq(a: &str, b: &str) -> bool {
    a.len() == b.len() && bool::from(a.as_bytes().ct_eq(b.as_bytes()))
}

/// A random 6-digit sign-in code, zero-padded.
pub fn generate_verification_code() -> String {
    format!("{:06}", rand::thread_rng().gen_range(0..1_000_000))
}

fn derive_key_v1(secret: &str) -> [u8; 32] {
    Sha256::digest(secret.as_bytes()).into()
}

fn derive_key_v2(secret: &str) -> anyhow::Result<[u8; 32]> {
    let hk = Hkdf::<Sha256>::new(Some(&[0u8; 32]), secret.as_bytes());
    let mut key = [0u8; 32];
    hk.expand(b"plaid-token-aes-key", &mut key)
        .map_err(|_| anyhow!("HKDF output length is invalid"))?;
    Ok(key)
}

/// Encrypts a Plaid access token as `enc:v2:<iv>.<tag>.<ciphertext>` (AES-256-GCM, base64url).
pub fn encrypt_plaid_token(token: &str, secret: &str) -> anyhow::Result<String> {
    let key = derive_key_v2(secret)?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("invalid AES key length"))?;

    let mut iv = [0u8; NONCE_LEN];
    rand::thread_rng().fill_bytes(&mut iv);

    // aes-gcm returns ciphertext followed by the 16-byte tag; Node stores them separately.
    let sealed = cipher
        .encrypt(Nonce::from_slice(&iv), token.as_bytes())
        .map_err(|_| anyhow!("failed to encrypt Plaid token"))?;
    let (ciphertext, tag) = sealed.split_at(sealed.len() - TAG_LEN);

    Ok(format!(
        "{TOKEN_V2_PREFIX}{}.{}.{}",
        URL_SAFE_NO_PAD.encode(iv),
        URL_SAFE_NO_PAD.encode(tag),
        URL_SAFE_NO_PAD.encode(ciphertext)
    ))
}

/// Decrypts a stored token. Values without a known prefix are legacy plaintext and returned as-is.
pub fn decrypt_plaid_token(stored: &str, secret: &str) -> anyhow::Result<String> {
    let (key, serialized) = if let Some(rest) = stored.strip_prefix(TOKEN_V2_PREFIX) {
        (derive_key_v2(secret)?, rest)
    } else if let Some(rest) = stored.strip_prefix(TOKEN_V1_PREFIX) {
        (derive_key_v1(secret), rest)
    } else {
        return Ok(stored.to_string());
    };

    let mut parts = serialized.split('.');
    let (Some(iv), Some(tag), Some(payload), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        bail!("Invalid encrypted Plaid token format");
    };

    let iv = URL_SAFE_NO_PAD.decode(iv).context("invalid token IV")?;
    let tag = URL_SAFE_NO_PAD.decode(tag).context("invalid token tag")?;
    let mut sealed = URL_SAFE_NO_PAD
        .decode(payload)
        .context("invalid token payload")?;
    if iv.len() != NONCE_LEN || tag.len() != TAG_LEN {
        bail!("Invalid encrypted Plaid token format");
    }
    sealed.extend_from_slice(&tag);

    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| anyhow!("invalid AES key length"))?;
    let plaintext = cipher
        .decrypt(Nonce::from_slice(&iv), sealed.as_ref())
        .map_err(|_| {
            anyhow!("Failed to decrypt Plaid token (wrong PLAID_TOKEN_ENCRYPTION_SECRET?)")
        })?;
    String::from_utf8(plaintext).context("decrypted Plaid token is not UTF-8")
}

#[cfg(test)]
mod tests {
    use super::*;

    // Produced by the previous Node implementation with secret "test-plaid-secret".
    const SECRET: &str = "test-plaid-secret";
    const NODE_V2: &str =
        "enc:v2:BjBe66Xv1UIre2mG.GVuUN8cXwwxoR9wqeU8SDg._7Ig5ltir_Rlb-kzhnKbtEWoTKqRyB5o";
    const NODE_V1: &str =
        "enc:v1:vGvJ-1zv8S6BSfaM.n2gdMvITEOvLfku2lad_Yg.1sbErZr63NYGD306ZEIju0uXd2TuvN_O";
    const PLAINTEXT: &str = "access-sandbox-1234-abcd";

    #[test]
    fn decrypts_tokens_written_by_node() {
        assert_eq!(decrypt_plaid_token(NODE_V2, SECRET).unwrap(), PLAINTEXT);
        assert_eq!(decrypt_plaid_token(NODE_V1, SECRET).unwrap(), PLAINTEXT);
    }

    #[test]
    fn round_trips() {
        let encrypted = encrypt_plaid_token(PLAINTEXT, SECRET).unwrap();
        assert!(encrypted.starts_with(TOKEN_V2_PREFIX));
        assert_eq!(decrypt_plaid_token(&encrypted, SECRET).unwrap(), PLAINTEXT);
    }

    #[test]
    fn rejects_wrong_secret_and_passes_through_plaintext() {
        assert!(decrypt_plaid_token(NODE_V2, "other-secret").is_err());
        assert_eq!(
            decrypt_plaid_token("legacy-plain", SECRET).unwrap(),
            "legacy-plain"
        );
    }

    #[test]
    fn hashes_like_node() {
        assert_eq!(
            sha256_hex("123456"),
            "8d969eef6ecad3c29a3a629280e686cf0c3f5d5a86aff3ca12020c923adc6c92"
        );
    }

    #[test]
    fn verification_codes_are_six_digits() {
        for _ in 0..100 {
            let code = generate_verification_code();
            assert_eq!(code.len(), 6);
            assert!(code.chars().all(|c| c.is_ascii_digit()));
        }
    }

    #[test]
    fn constant_time_eq_works() {
        assert!(constant_time_eq("abc", "abc"));
        assert!(!constant_time_eq("abc", "abd"));
        assert!(!constant_time_eq("abc", "abcd"));
    }
}
