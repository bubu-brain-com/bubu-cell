//! Configuration for one vault and tenant.

use std::path::PathBuf;

pub struct Config {
    pub vault_path: PathBuf,
    pub kernel_url: String,
    pub kernel_token: Option<String>,
    pub tenant: String,
    pub tier_name: String,
    pub tier_chars: usize,
    pub min_chunk: usize,
    pub poll_ms: u64,
    pub gardener_min: u64,
    pub batch_notes: usize,
    /// `_bubu/` is not configurable — mandatory exclude (playbook contract).
    pub auto_zone: String,
}

fn env_or_die(key: &str) -> String {
    match std::env::var(key) {
        Ok(v) if !v.trim().is_empty() => v,
        _ => {
            eprintln!("[obsidian-bridge] FATAL: {} not set — required env (without a tenant, writes would silently land in a default tenant)", key);
            std::process::exit(1);
        }
    }
}

pub fn load() -> Config {
    let vault_path = PathBuf::from(env_or_die("BRIDGE_VAULT_PATH"));
    if !vault_path.is_dir() {
        eprintln!(
            "[obsidian-bridge] FATAL: BRIDGE_VAULT_PATH is not a directory: {}",
            vault_path.display()
        );
        std::process::exit(1);
    }
    let tenant = env_or_die("BRIDGE_TENANT");
    let tier_chars: usize = std::env::var("BRIDGE_CHUNK_CHARS")
        .ok()
        .and_then(|v| v.parse::<usize>().ok())
        .filter(|c| (80..=4000).contains(c))
        .unwrap_or(300);
    Config {
        vault_path,
        kernel_url: std::env::var("BRIDGE_KERNEL_URL")
            .unwrap_or_else(|_| "http://127.0.0.1:18791".into()),
        kernel_token: std::env::var("BRIDGE_KERNEL_TOKEN")
            .ok()
            .filter(|s| !s.is_empty()),
        tenant,
        tier_name: std::env::var("BRIDGE_TIER_NAME").unwrap_or_else(|_| "small".into()),
        tier_chars,
        min_chunk: std::env::var("BRIDGE_MIN_CHUNK")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|m: &usize| *m > 0)
            .unwrap_or(40),
        poll_ms: std::env::var("BRIDGE_POLL_MS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|m| *m > 100)
            .unwrap_or(2000),
        gardener_min: std::env::var("BRIDGE_GARDENER_MIN")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|m| *m > 0)
            .unwrap_or(360),
        batch_notes: std::env::var("BRIDGE_BATCH_NOTES")
            .ok()
            .and_then(|v| v.parse().ok())
            .filter(|m: &usize| *m > 0)
            .unwrap_or(500),
        auto_zone: "_bubu".into(),
    }
}
