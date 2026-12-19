# BUBU Cell

**Write in Markdown. Find the passage you need later.**

Cell watches a folder of UTF-8 Markdown notes and sends changed text to an append-only HTTP memory kernel. Your editor can be closed. An agent searches the kernel using a separate authorized client. No editor extension or direct agent access to the vault is required.

## Try it on a copy

Use a fresh tenant and a disposable folder first. Install stable Rust and Cargo, start a compatible kernel and initialize the tenant. Export BRIDGE_KERNEL_TOKEN privately if required. Run from the repository root.

```sh
cd bridge
cargo build --release --locked
mkdir ./example-vault || exit 1
printf '%s\n' 'The cobalt launch is on Tuesday.' > ./example-vault/Launch.md
BRIDGE_VAULT_PATH="$PWD/example-vault" BRIDGE_TENANT=demo \
  BRIDGE_KERNEL_URL=http://127.0.0.1:18791 ./target/release/obsidian-bridge
```

Open another terminal and inspect `bridge/example-vault/_bubu/INDEX.md`. Look up `cobalt` through your authorized client. Change Tuesday to Friday in the note, wait for the next scan and inspect the two recorded versions. Stop the bridge with Ctrl+C.

## What stays where

- The bridge polls files with a case-insensitive `.md` extension. It skips linked entries, blank files, `_bubu`, `.obsidian`, `.trash`, `.git`, `.smart-env` and `.space`.
- One note path maps to one session. Source identifiers contain the relative path, content digest and chunk number. Retries reuse their keys. Returning to identical content can reuse an earlier record.
- Each scan sees the current text. Short-lived intermediate edits may be missed. Chunks normalize boundary whitespace and are unsuitable as a byte-exact backup.
- Cell maintains `INDEX.md`, `HEALTH.md` and `.bridge-state.json` inside `_bubu/`. The index tracks acknowledged paths, including previously seen paths after a deletion. Deleting a note does not erase kernel history.
- Use one writer per trusted vault. Keep the tenant and chunk configuration stable. Keep a separate backup. See [architecture](docs/architecture.md) and the [operating playbook](playbook/bubu-cell-master-playbook/SKILL.md).

## Kernel contract

HTTP JSON with `X-Tenant-ID` and optional `X-UMEM-Internal-Token`. The bridge calls `GET /health`, `POST /session/start` and `POST /message/batch`. A successful batch reports an exact processed count and zero failures. A partial response leaves that batch eligible for retry.

## Configuration

| Variable | Default | Meaning |
|---|---|---|
| `BRIDGE_VAULT_PATH` | `required` | Existing trusted vault |
| `BRIDGE_TENANT` | `required` | Dedicated tenant |
| `BRIDGE_KERNEL_URL` | `http://127.0.0.1:18791` | Kernel URL |
| `BRIDGE_KERNEL_TOKEN` | `optional` | Internal HTTP token |
| `BRIDGE_TIER_NAME` | `small` | Display label |
| `BRIDGE_CHUNK_CHARS` | `300` | Target, 80–4000 |
| `BRIDGE_MIN_CHUNK` | `40` | Tail merge threshold |
| `BRIDGE_POLL_MS` | `2000` | Scan interval above 100 ms |
| `BRIDGE_GARDENER_MIN` | `360` | Minutes after initial overview |
| `BRIDGE_BATCH_NOTES` | `500` | Notes per batch |

## Linux user service

Use a trusted single-user host. Keep HTTP listeners private. From the crate directory, place the release executable in `~/.local/bin/` and the [unit](bridge/systemd/obsidian-bridge@.service) in `~/.config/systemd/user/`. Copy the [environment template](bridge/systemd/.env.example) to `~/.config/obsidian-bridge-notes.env`, set permissions to 0600 and supply the required values. Then run `systemctl --user daemon-reload` and `systemctl --user enable --now obsidian-bridge@notes.service`.

## Tests

Run these commands in the crate directory. The last line requires a compatible disposable kernel executable with initialization, timeline, stats and full verification support. The test starts its own processes on loopback with temporary storage.

```sh
cargo test --locked
cargo build --release --locked
KERNEL_BIN=/path/to/test-kernel python3 scripts/e2e.py
```

See [contributing](CONTRIBUTING.md), [security](SECURITY.md) and [release notes](CHANGELOG.md).

## License

[MIT](LICENSE). See [dependency notices](THIRD_PARTY_NOTICES.md) for the locked dependencies. The external memory kernel is distributed separately.
