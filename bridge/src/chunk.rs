/// Whitespace-respecting split with small-remainder merge.
pub fn chunk_text(text: &str, chunk_chars: usize, min_chunk: usize) -> Vec<String> {
    let t = text.trim();
    if t.chars().count() <= chunk_chars {
        return vec![t.to_string()];
    }
    let mut pieces: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut cur_len = 0usize;
    for word in t.split_inclusive(char::is_whitespace) {
        let wl = word.chars().count();
        if cur_len + wl > chunk_chars && !cur.trim().is_empty() {
            pieces.push(cur.trim().to_string());
            cur = String::new();
            cur_len = 0;
        }
        cur.push_str(word);
        cur_len += wl;
    }
    if !cur.trim().is_empty() {
        pieces.push(cur.trim().to_string());
    }
    let mut merged: Vec<String> = Vec::new();
    for p in pieces {
        match merged.last() {
            Some(_prev) if p.chars().count() < min_chunk && !merged.is_empty() => {
                let prev = merged.pop().unwrap();
                merged.push(format!("{} {}", prev, p));
            }
            _ => merged.push(p),
        }
    }
    merged
}

/// Contract: one unique idempotency key per chunk — path|content-hash:cN.
pub fn chunk_idempotency_key(file_key: &str, chunk_index: usize) -> String {
    format!("{}:c{}", file_key, chunk_index)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn short_text_stays_single() {
        let out = chunk_text("short note", 300, 40);
        assert_eq!(out, vec!["short note".to_string()]);
    }

    #[test]
    fn long_text_chunks_at_word_boundaries() {
        let long = "word ".repeat(200); // 1000 characters
        let out = chunk_text(&long, 300, 40);
        assert!(out.len() >= 3);
        assert!(out.iter().all(|p| p.chars().count() <= 300 + 40));

        let joined = out.join(" ");
        let orig = long.trim().replace("  ", " ");
        assert!(joined.chars().count() >= orig.chars().count() - 4);
    }

    #[test]
    fn merge_contract_small_rest() {
        let text = format!("{}{}", "a".repeat(300), " tiny");
        let out = chunk_text(&text, 300, 40);

        assert_eq!(out.len(), 1);
    }

    #[test]
    fn idempotency_keys_are_chunk_unique() {
        let a = chunk_idempotency_key("file123|abc", 0);
        let b = chunk_idempotency_key("file123|abc", 1);
        assert_ne!(a, b);
        assert!(a.ends_with(":c0") && b.ends_with(":c1"));
    }
}
