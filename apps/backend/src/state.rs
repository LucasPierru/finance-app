//! Shared application state, cloned cheaply into every request handler.

use std::sync::Arc;

use sqlx::PgPool;

use crate::config::Config;
use crate::mailer::Mailer;
use crate::plaid::PlaidClient;

#[derive(Clone)]
pub struct AppState {
    pub db: PgPool,
    pub config: Arc<Config>,
    pub mailer: Arc<Mailer>,
    /// `None` when Plaid credentials aren't configured.
    pub plaid: Option<PlaidClient>,
}

impl AppState {
    pub fn new(config: Config, db: PgPool) -> anyhow::Result<Self> {
        let mailer = Mailer::from_config(&config)?;
        let plaid = config.plaid.as_ref().map(PlaidClient::new).transpose()?;
        Ok(Self {
            db,
            config: Arc::new(config),
            mailer: Arc::new(mailer),
            plaid,
        })
    }
}
