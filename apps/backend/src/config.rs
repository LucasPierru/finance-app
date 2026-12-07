//! Configuration read from environment variables once at startup.

use std::time::Duration;

use anyhow::{bail, Context};

/// Shortest secret accepted in production.
const MIN_SECRET_LENGTH: usize = 32;

#[derive(Debug, Clone)]
pub struct SmtpConfig {
    pub host: String,
    pub port: u16,
    pub secure: bool,
    pub user: String,
    pub pass: String,
    pub from: String,
}

#[derive(Debug, Clone)]
pub struct PlaidConfig {
    pub client_id: String,
    pub secret: String,
    pub env: String,
}

#[derive(Debug, Clone)]
pub struct Config {
    pub port: u16,
    pub database_url: String,
    pub frontend_origin: String,
    /// Header holding the client's IP address, set by the reverse proxy in front of the backend
    /// (`do-connecting-ip` on DigitalOcean App Platform). Only set it when every request goes
    /// through that proxy, or clients could pick their own IP. Unset: the connection's address.
    pub client_ip_header: Option<String>,
    pub app_name: String,
    pub is_production: bool,
    pub jwt_access_secret: String,
    pub jwt_refresh_secret: String,
    pub access_token_ttl: Duration,
    pub refresh_token_ttl: Duration,
    pub auth_code_ttl: Duration,
    /// `None` when SMTP isn't fully configured: sign-in codes are printed to the console instead.
    pub smtp: Option<SmtpConfig>,
    /// `None` when Plaid credentials are missing: bank endpoints return an error.
    pub plaid: Option<PlaidConfig>,
    pub plaid_token_encryption_secret: String,
}

/// Loads `.env` from the current folder, or from `apps/backend` when started with `cargo run`
/// from elsewhere. Variables already set in the environment win. No file is fine (production);
/// a file that can't be parsed stops startup, because loading would stop at the bad line and
/// silently skip every variable after it.
pub fn load_dotenv() -> anyhow::Result<()> {
    let candidates = [
        std::path::PathBuf::from(".env"),
        std::path::PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/.env")),
    ];
    let Some(path) = candidates.iter().find(|p| p.is_file()) else {
        return Ok(());
    };
    dotenvy::from_path(path).map_err(|error| match error {
        // The parse error contains the line's text, which may be a secret: don't repeat it.
        dotenvy::Error::LineParse(_, position) => anyhow::anyhow!(
            "{}: a line could not be parsed (problem at character {position}). \
             Values containing spaces must be quoted, e.g. APP_NAME=\"Finance App\"",
            path.display()
        ),
        other => anyhow::anyhow!("{}: {other}", path.display()),
    })
}

fn var(name: &str) -> Option<String> {
    std::env::var(name)
        .ok()
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
}

fn parse_or<T: std::str::FromStr>(name: &str, fallback: T) -> T {
    var(name).and_then(|v| v.parse().ok()).unwrap_or(fallback)
}

/// Parses durations in the same format the old Node backend used: `15m`, `30d`, `12h`, `45s`,
/// or a bare number of seconds.
pub fn parse_duration(value: &str) -> Option<Duration> {
    let value = value.trim();
    let split = value
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(value.len());
    let (number, unit) = value.split_at(split);
    let number: u64 = number.parse().ok()?;
    let seconds = match unit.trim() {
        "" | "s" => number,
        "ms" => return Some(Duration::from_millis(number)),
        "m" => number * 60,
        "h" => number * 3_600,
        "d" => number * 86_400,
        "w" => number * 604_800,
        "y" => number * 31_557_600,
        _ => return None,
    };
    Some(Duration::from_secs(seconds))
}

impl Config {
    pub fn from_env() -> anyhow::Result<Self> {
        let app_env = var("APP_ENV")
            .or_else(|| var("NODE_ENV"))
            .unwrap_or_default();
        let is_production = app_env.eq_ignore_ascii_case("production");

        // A secret must be set explicitly in production, and be long enough that a placeholder
        // left in a deployment config stops startup; in development a fixed fallback is used.
        let secret = |name: &str, dev_fallback: &str| -> anyhow::Result<String> {
            match var(name) {
                Some(value) if is_production && value.len() < MIN_SECRET_LENGTH => bail!(
                    "{name} must be at least {MIN_SECRET_LENGTH} characters in production \
                     (generate one with `openssl rand -hex 32`)"
                ),
                Some(value) => Ok(value),
                None if is_production => bail!("Missing required secret in production: {name}"),
                None => Ok(dev_fallback.to_string()),
            }
        };

        let access_token_ttl = match var("ACCESS_TOKEN_TTL") {
            Some(v) => {
                parse_duration(&v).with_context(|| format!("Invalid ACCESS_TOKEN_TTL: {v}"))?
            }
            None => Duration::from_secs(15 * 60),
        };

        let smtp = match (
            var("SMTP_HOST"),
            var("SMTP_USER"),
            var("SMTP_PASS"),
            var("EMAIL_FROM"),
        ) {
            (Some(host), Some(user), Some(pass), Some(from)) => Some(SmtpConfig {
                host,
                port: parse_or("SMTP_PORT", 587),
                secure: var("SMTP_SECURE").is_some_and(|v| v.eq_ignore_ascii_case("true")),
                user,
                pass,
                from,
            }),
            _ => None,
        };

        let plaid = match (var("PLAID_CLIENT_ID"), var("PLAID_SECRET")) {
            (Some(client_id), Some(secret)) => Some(PlaidConfig {
                client_id,
                secret,
                env: var("PLAID_ENV")
                    .unwrap_or_else(|| "sandbox".into())
                    .to_lowercase(),
            }),
            _ => None,
        };

        // Existing bank tokens were encrypted with JWT_REFRESH_SECRET when this was unset,
        // so keep that fallback in development to stay able to decrypt them.
        let plaid_token_encryption_secret = secret(
            "PLAID_TOKEN_ENCRYPTION_SECRET",
            &var("JWT_REFRESH_SECRET").unwrap_or_else(|| "dev-plaid-token-secret-change-me".into()),
        )?;

        Ok(Self {
            port: parse_or("PORT", 4000),
            database_url: var("DATABASE_URL")
                .context("Missing required environment variable: DATABASE_URL")?,
            frontend_origin: var("FRONTEND_ORIGIN")
                .unwrap_or_else(|| "http://localhost:5173".into()),
            client_ip_header: var("CLIENT_IP_HEADER").map(|v| v.to_lowercase()),
            app_name: var("APP_NAME").unwrap_or_else(|| "Finance App".into()),
            is_production,
            jwt_access_secret: secret("JWT_ACCESS_SECRET", "dev-access-secret-change-me")?,
            jwt_refresh_secret: secret("JWT_REFRESH_SECRET", "dev-refresh-secret-change-me")?,
            access_token_ttl,
            refresh_token_ttl: Duration::from_secs(
                parse_or::<u64>("REFRESH_TOKEN_TTL_DAYS", 30) * 86_400,
            ),
            auth_code_ttl: Duration::from_secs(parse_or::<u64>("AUTH_CODE_TTL_MINUTES", 10) * 60),
            smtp,
            plaid,
            plaid_token_encryption_secret,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_durations() {
        assert_eq!(parse_duration("15m"), Some(Duration::from_secs(900)));
        assert_eq!(
            parse_duration("30d"),
            Some(Duration::from_secs(30 * 86_400))
        );
        assert_eq!(parse_duration("90"), Some(Duration::from_secs(90)));
        assert_eq!(parse_duration("500ms"), Some(Duration::from_millis(500)));
        assert_eq!(parse_duration("abc"), None);
        assert_eq!(parse_duration("5 parsecs"), None);
    }
}
