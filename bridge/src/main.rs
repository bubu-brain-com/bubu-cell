//! Poll a Markdown vault, write confirmed chunks and maintain the generated index.
mod chunk;
mod config;
mod gardener;
mod ingest;
mod kernel;
mod watcher;

fn main() {
    let cfg = config::load();
    println!("[obsidian-bridge] v0.1.0 start: vault={}, kernel={}, tenant={}, tier={} ({}), poll={}ms, gardener={}min",
        cfg.vault_path.display(), cfg.kernel_url, cfg.tenant,
        cfg.tier_name, cfg.tier_chars, cfg.poll_ms, cfg.gardener_min);

    // Kernel reachability at startup: WARN, never exit (the bridge may start before the kernel)
    match kernel::health(&cfg) {
        Ok(h) => println!(
            "[obsidian-bridge] kernel health: version={}",
            h.get("version").and_then(|v| v.as_str()).unwrap_or("?")
        ),
        Err(e) => eprintln!("[obsidian-bridge] WARN kernel unavailable: {}", e),
    }

    let mut last_gardener: Option<std::time::Instant> = None;
    loop {
        // Jobs 1+2: collect changes and ingest them
        let changed = watcher::scan(&cfg).unwrap_or_else(|e| {
            eprintln!("Scan failed: {e}");
            Vec::new()
        });
        if !changed.is_empty() {
            match ingest::ingest_notes(&cfg, &changed) {
                Ok(stats) if stats.notes > 0 => println!(
                    "[obsidian-bridge] ingest: {} notes → {} Chunks, {} Batches ok (dupes: {})",
                    stats.notes, stats.chunks, stats.batches, stats.duplicates
                ),
                Ok(_) => {}
                Err(e) => eprintln!("[obsidian-bridge] ingest failed: {}", e),
            }
        }

        // Job 3: gardener interval
        if last_gardener
            .is_none_or(|t| t.elapsed().as_secs() >= cfg.gardener_min.saturating_mul(60))
        {
            match gardener::run(&cfg) {
                Ok(files) => println!("[obsidian-bridge] gardener: {} _bubu/-files updated", files),
                Err(e) => eprintln!("[obsidian-bridge] gardener failure: {}", e),
            }
            last_gardener = Some(std::time::Instant::now());
        }

        std::thread::sleep(std::time::Duration::from_millis(cfg.poll_ms));
    }
}
