// ingest.rs — note → chunks → kernel batch. Chunk key discipline:
//   - idempotency key = path|content-hash:cN — unique per chunk
//   - timestamp = file mtime for every chunk; ordering = append position
//   - sourceId = vault-relative path@version:cN
// Editing a note creates a new version (new content hash → new keys) —
// old chunks stay in the append-only kernel, nothing is overwritten.

use crate::chunk::{chunk_idempotency_key, chunk_text};
use crate::config::Config;
use crate::kernel;
use crate::watcher::{save_state, Change};
use serde_json::json;

pub struct IngestStats {
    pub notes: usize,
    pub chunks: usize,
    pub batches: usize,
    pub duplicates: usize,
}

/// Reads a note and builds the kernel messages per write contract.
pub fn build_note_messages(
    cfg: &Config,
    change: &Change,
) -> Result<Vec<serde_json::Value>, String> {
    let content = std::fs::read_to_string(&change.path)
        .map_err(|e| format!("read {}: {}", change.path.display(), e))?;
    if crate::watcher::sha256_hex(content.as_bytes()) != change.content_sha {
        return Err("File changed during scan. Retry on the next poll.".into());
    }
    let rel = crate::watcher::path_key(cfg, &change.path)?;
    let session_id = format!(
        "obsidian:{}",
        rel.replace('%', "%25")
            .replace(':', "%3A")
            .replace('/', ":")
    );
    let mtime = std::fs::metadata(&change.path)
        .and_then(|m| m.modified())
        .map(timestamp_of)
        .unwrap_or_else(|_| timestamp_now());

    // one unique file key per file version (path + content hash)
    let file_key = format!("{}|{}", rel, change.content_sha);

    let pieces = chunk_text(&content, cfg.tier_chars, cfg.min_chunk);
    let msgs: Vec<serde_json::Value> = pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            json!({
                "sessionId": session_id,
                "type": "user",
                "content": p,
                "timestamp": mtime,
                // the sourceId IS the turn id — the version (content hash) must be part of it,
                // otherwise the kernel rejects note edits with TURN_ID_CONFLICT. An edit is a new version = a new event.
                "sourceId": format!("{}@{}:c{}", rel, change.content_sha, i),
                "idempotencyKey": chunk_idempotency_key(&file_key, i),
            })
        })
        .collect();
    Ok(msgs)
}

/// Submit a bounded number of notes per batch.
/// Acknowledged batches are persisted to state before the next batch (resume contract, runbook p3/first-import).
pub fn ingest_notes(cfg: &Config, changes: &[Change]) -> Result<IngestStats, String> {
    let mut stats = IngestStats {
        notes: 0,
        chunks: 0,
        batches: 0,
        duplicates: 0,
    };
    for batch in changes.chunks(cfg.batch_notes) {
        let mut all_msgs = Vec::new();
        let mut batch_sessions = std::collections::BTreeSet::new();
        for ch in batch {
            let msgs = build_note_messages(cfg, ch)?;
            if let Some(first) = msgs.first() {
                if let Some(s) = first.get("sessionId").and_then(|v| v.as_str()) {
                    batch_sessions.insert(s.to_string());
                }
            }
            all_msgs.extend(msgs);
        }
        if all_msgs.is_empty() {
            continue;
        }
        for s in &batch_sessions {
            kernel::session_start(cfg, s)?;
        }
        let ack = kernel::message_batch(cfg, &all_msgs)?;

        // dedup accounting: kernel reports duplicates in the batch ack (contract field, else 0)
        let dups = ack.get("duplicates").and_then(|v| v.as_u64()).unwrap_or(0) as usize;
        stats.duplicates += dups;

        // persist only after a full ack (resume rule)
        let acked: Vec<(std::path::PathBuf, String)> = batch
            .iter()
            .map(|c| (c.path.clone(), c.content_sha.clone()))
            .collect();
        save_state(cfg, &acked)?;

        stats.notes += batch.len();
        stats.chunks += all_msgs.len();
        stats.batches += 1;
    }
    Ok(stats)
}

fn timestamp_of(t: std::time::SystemTime) -> String {
    // second-resolution RFC 3339 (kernel timestamp contract)
    let secs = t
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    let days = secs / 86400;
    let rem = secs % 86400;
    let (h, m, s) = (rem / 3600, (rem % 3600) / 60, rem % 60);
    let (y, mo, d) = civil_from_days(days as i64);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", y, mo, d, h, m, s)
}

fn timestamp_now() -> String {
    timestamp_of(std::time::SystemTime::now())
}

/// Days → civil date (Howard Hinnant's algorithm, no external crate).
fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_cfg() -> Config {
        Config {
            vault_path: std::env::temp_dir()
                .join(format!("bubu-ingest-test-{}", std::process::id())),
            kernel_url: "http://127.0.0.1:18999".into(),
            kernel_token: None,
            tenant: "test".into(),
            tier_name: "small".into(),
            tier_chars: 300,
            min_chunk: 40,
            poll_ms: 1000,
            gardener_min: 1,
            batch_notes: 500,
            auto_zone: "_bubu".into(),
        }
    }

    #[test]
    fn civil_date_known() {
        assert_eq!(civil_from_days(0), (1970, 1, 1)); // Unix epoch
        assert_eq!(civil_from_days(20477), (2026, 1, 24));
        assert_eq!(civil_from_days(19723), (2024, 1, 1));
    }

    #[test]
    fn timestamp_format_is_rfc3339_19() {
        let t = std::time::SystemTime::UNIX_EPOCH;
        let ts = timestamp_of(t);
        assert_eq!(ts, "1970-01-01T00:00:00Z");
        assert_eq!(ts.len(), 20);
    }

    #[test]
    fn chunk_keys_unique_per_version() {
        let cfg = test_cfg();
        let dir = std::env::temp_dir().join(format!("bubu-ingest-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(dir.join("Notes"));
        let base = dir.join("Notes/Idea.md");
        std::fs::write(&base, "A long synthetic note. ".repeat(25)).unwrap();
        let c1 = crate::watcher::scan(&cfg).unwrap().remove(0);
        let m1 = build_note_messages(&cfg, &c1).unwrap();
        std::fs::write(&base, "revision two").unwrap();
        assert!(build_note_messages(&cfg, &c1).is_err());
        let c2 = crate::watcher::scan(&cfg).unwrap().remove(0);
        let m2 = build_note_messages(&cfg, &c2).unwrap();
        let k1: Vec<&str> = m1
            .iter()
            .map(|m| m["idempotencyKey"].as_str().unwrap())
            .collect();
        let k2: Vec<&str> = m2
            .iter()
            .map(|m| m["idempotencyKey"].as_str().unwrap())
            .collect();
        assert_eq!(m2[0]["content"], "revision two");
        save_state(&cfg, &[(base.clone(), c2.content_sha)]).unwrap();
        assert!(crate::watcher::scan(&cfg).unwrap().is_empty());
        assert!(!k1.iter().any(|k| k2.contains(k)));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn damaged_state_is_not_silently_reset() {
        let mut cfg = test_cfg();
        cfg.vault_path.set_extension("bad-state");
        std::fs::create_dir_all(&cfg.vault_path).unwrap();
        let p = crate::watcher::zone(&cfg)
            .unwrap()
            .join(".bridge-state.json");
        std::fs::write(&p, "{").unwrap();
        assert!(crate::watcher::scan(&cfg).is_err());
        assert_eq!(std::fs::read_to_string(p).unwrap(), "{");
        std::fs::remove_dir_all(cfg.vault_path).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn skip_links_and_reject_linked_auto_zone() {
        use std::os::unix::fs::symlink;
        let mut cfg = test_cfg();
        cfg.vault_path.set_extension("links");
        let dir = &cfg.vault_path;
        std::fs::create_dir_all(dir).unwrap();
        symlink(dir, dir.join("loop")).unwrap();
        assert!(crate::watcher::scan(&cfg).unwrap().is_empty());
        let zone = dir.join("_bubu");
        symlink(dir.join("outside"), zone.join("INDEX.md")).unwrap();
        assert!(crate::gardener::run(&cfg).is_err());
        assert!(!dir.join("outside").exists());
        std::fs::remove_dir_all(&zone).unwrap();
        symlink(dir, &zone).unwrap();
        assert!(crate::watcher::scan(&cfg).is_err());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
