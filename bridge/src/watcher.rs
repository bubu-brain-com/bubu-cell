// watcher.rs — vault scan (polling instead of fs events: fewer dependencies,
// platform-agnostic, identical behavior on all build targets).
// `_bubu/`, editor config dirs and non-markdown files are hard-coded excludes.

use crate::config::Config;
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// A detected change: path + content hash (immune to mtime jitter from sync services).
#[derive(Clone, Debug)]
pub struct Change {
    pub path: PathBuf,
    pub content_sha: String,
}

const STATE: &str = ".bridge-state.json";
type State = HashMap<String, String>;

fn excluded(name: &std::ffi::OsStr, cfg: &Config) -> bool {
    [
        cfg.auto_zone.as_str(),
        ".obsidian",
        ".trash",
        ".git",
        ".smart-env",
        ".space",
    ]
    .iter()
    .any(|e| name.eq_ignore_ascii_case(e))
}

fn is_ingestible(path: &Path, cfg: &Config) -> bool {
    path.strip_prefix(&cfg.vault_path).is_ok_and(|rel| {
        !rel.components().any(|x| excluded(x.as_os_str(), cfg))
            && rel
                .extension()
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    })
}

fn linked(m: &std::fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        m.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        m.is_symlink()
    }
}

pub fn scan(cfg: &Config) -> Result<Vec<Change>, String> {
    let state = load_state(cfg)?;
    let mut changes = Vec::new();
    let mut stack = vec![cfg.vault_path.clone()];
    while let Some(dir) = stack.pop() {
        for e in std::fs::read_dir(dir).map_err(|e| e.to_string())? {
            let item = e.map_err(|e| e.to_string())?;
            if excluded(&item.file_name(), cfg) {
                continue;
            }
            let path = item.path();
            let m = std::fs::symlink_metadata(&path).map_err(|e| e.to_string())?;
            if linked(&m) {
                continue;
            }
            if m.is_dir() {
                stack.push(path);
                continue;
            }
            if !m.is_file() || !is_ingestible(&path, cfg) {
                continue;
            }
            let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
            if bytes.iter().all(u8::is_ascii_whitespace) {
                continue;
            }
            let content_sha = sha256_hex(&bytes);
            if state.get(&path_key(cfg, &path)?) != Some(&content_sha) {
                changes.push(Change { path, content_sha })
            }
        }
    }
    changes.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(changes)
}

pub fn zone(cfg: &Config) -> Result<PathBuf, String> {
    let p = cfg.vault_path.join(&cfg.auto_zone);
    match std::fs::create_dir(&p) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(e) => return Err(e.to_string()),
    }
    let m = std::fs::symlink_metadata(&p).map_err(|e| e.to_string())?;
    if linked(&m) || !m.is_dir() {
        return Err("Expected a regular _bubu directory".into());
    }
    Ok(p)
}

pub fn regular_or_absent(p: &Path) -> Result<bool, String> {
    match std::fs::symlink_metadata(p) {
        Ok(m) if m.is_file() && !linked(&m) => Ok(true),
        Ok(_) => Err(format!("Refusing linked or non-file path {}", p.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.to_string()),
    }
}

pub fn replace_file(p: &Path, content: &[u8]) -> Result<(), String> {
    use std::io::Write;
    regular_or_absent(p)?;
    let tmp = p.with_extension(format!("tmp-{}", std::process::id()));
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp)
        .map_err(|e| e.to_string())?;
    let result = f.write_all(content).and_then(|_| f.sync_all());
    drop(f);
    result.and_then(|_| std::fs::rename(&tmp, p)).map_err(|e| {
        let _ = std::fs::remove_file(tmp);
        e.to_string()
    })
}

pub fn load_state(cfg: &Config) -> Result<State, String> {
    #[derive(serde::Deserialize)]
    struct Saved {
        files: State,
        tenant: Option<String>,
    }
    let path = zone(cfg)?.join(STATE);
    if !regular_or_absent(&path)? {
        return Ok(State::new());
    }
    let raw = std::fs::read(&path).map_err(|e| e.to_string())?;
    serde_json::from_slice::<Saved>(&raw)
        .map_err(|e| format!("Invalid bridge state: {e}"))
        .and_then(|saved| {
            if saved.tenant.as_ref().is_some_and(|t| t != &cfg.tenant) {
                return Err("State belongs to a different tenant".into());
            }
            saved
                .files
                .into_iter()
                .map(|(name, hash)| {
                    let path = Path::new(&name);
                    let key = if path.is_absolute() {
                        path_key(cfg, path)?
                    } else {
                        name
                    };
                    if Path::new(&key)
                        .components()
                        .any(|c| !matches!(c, std::path::Component::Normal(_)))
                    {
                        return Err("Invalid state path".into());
                    }
                    Ok((key, hash))
                })
                .collect()
        })
}

pub fn save_state(cfg: &Config, acknowledged: &[(PathBuf, String)]) -> Result<(), String> {
    let mut files = load_state(cfg)?;
    for (p, sha) in acknowledged {
        files.insert(path_key(cfg, p)?, sha.clone());
    }
    let data = serde_json::to_vec_pretty(&serde_json::json!({"files":files,"tenant":cfg.tenant}))
        .map_err(|e| e.to_string())?;
    replace_file(&zone(cfg)?.join(STATE), &data)
}

pub fn path_key(cfg: &Config, path: &Path) -> Result<String, String> {
    let relative = path
        .strip_prefix(&cfg.vault_path)
        .map_err(|_| "Path outside the configured vault")?;
    let text = relative.to_str().ok_or("Non-UTF-8 vault path")?;
    Ok(text.replace(std::path::MAIN_SEPARATOR, "/"))
}

pub fn sha256_hex(data: &[u8]) -> String {
    // Minimal SHA-256 (FIPS 180-4) — no external crate needed.
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let k: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let bitlen = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bitlen.to_be_bytes());

    for block in msg.chunks(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                block[i * 4],
                block[i * 4 + 1],
                block[i * 4 + 2],
                block[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(k[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    h.iter().map(|x| format!("{:08x}", x)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_known_vector() {
        // FIPS standard vector: sha256("abc")
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
    }

    #[test]
    fn excludes_autozone_and_config() {
        let cfg = crate::config::Config {
            vault_path: PathBuf::from("/tmp/vault"),
            kernel_url: "http://x".into(),
            kernel_token: None,
            tenant: "t".into(),
            tier_name: "small".into(),
            tier_chars: 300,
            min_chunk: 40,
            poll_ms: 1000,
            gardener_min: 1,
            batch_notes: 10,
            auto_zone: "_bubu".into(),
        };
        assert!(!is_ingestible(Path::new("/tmp/vault/_bubu/INDEX.md"), &cfg));
        assert!(!is_ingestible(
            Path::new("/tmp/vault/.obsidian/app.json"),
            &cfg
        ));
        assert!(!is_ingestible(Path::new("/tmp/vault/bild.png"), &cfg));
        assert!(is_ingestible(Path::new("/tmp/vault/Notes/Idea.MD"), &cfg));
        assert!(!is_ingestible(
            Path::new("/tmp/vault/private/.git/hidden.md"),
            &cfg
        ));
    }
}
