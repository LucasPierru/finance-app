//! HTTP handlers. Each one only extracts input, calls a service and shapes the response.

pub mod auth;
pub mod budgets;
pub mod goals;
pub mod net_worth;
pub mod plaid;
pub mod settings;
pub mod transactions;
pub mod user;
