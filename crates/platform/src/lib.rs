//! What every service in this platform shares: the slip that carries the plan,
//! the stream it travels on, the database handle, the log line shape and the
//! two health probes.
//!
//! There is deliberately very little here. A shared library between services is
//! a coupling, and the moment it holds business rules those rules are owned by
//! nobody. Everything in this crate is transport, logging or configuration.

pub mod db;
pub mod health;
pub mod log;
pub mod slip;
pub mod stream;
pub mod worker;

use std::env;

/// Reads a variable, or fails at start-up rather than at the first request.
/// A service that cannot be configured should not start and claim to be ready.
pub fn env_var(key: &str) -> anyhow::Result<String> {
    env::var(key).map_err(|_| anyhow::anyhow!("{key} is not set"))
}

pub fn env_or(key: &str, fallback: &str) -> String {
    env::var(key).unwrap_or_else(|_| fallback.to_string())
}

pub fn now() -> chrono::DateTime<chrono::Utc> {
    chrono::Utc::now()
}

/// A short, human-quotable reference. Customers read these out over the phone,
/// so the alphabet excludes the characters people confuse.
pub fn reference() -> String {
    const ALPHABET: &[u8] = b"ACDEFGHJKLMNPQRTUVWXY349";
    let raw = uuid::Uuid::new_v4().as_u128();
    let mut out = String::from("MT-");
    for i in 0..6 {
        let index = ((raw >> (i * 8)) & 0xff) as usize % ALPHABET.len();
        out.push(ALPHABET[index] as char);
    }
    out
}
