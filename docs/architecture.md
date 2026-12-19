# Data flow

A poll walks eligible Markdown files and compares their SHA-256 values with acknowledged state. The ingest step checks the digest again before splitting text. A concurrent change defers the write. The next poll starts from the last successful batch.

```mermaid
flowchart TD
    A["Markdown vault"] --> B["Scan and check digest"]
    B --> C["Split and submit batch"]
    C --> D["Tenant memory kernel"]
    D -->|Full receipt| E["State in _bubu"]
    E --> F["INDEX.md and HEALTH.md"]
    D --> G["Authorized recall client"]
```

The bridge keeps its own chunking logic. A separate chunking service is useful for whole messages sent by other writers. An optional fuzzy service can read a compatible tenant timeline. Neither service is required for importing notes.

Generated state is local to the vault and tenant. Exclude it from sync and source control. Use a private, trusted directory with one writer. Back up the Markdown source before large imports. The overview lists acknowledged paths and the first eight characters of each content digest. Use the complete kernel receipt for verification.

## Test a small import

Initialize a disposable tenant. Run the bridge against a copied vault, compare eligible files with the generated overview and edit one note. Check the original and new entries by source ID and hash. Restart and confirm that unchanged files create no new entries. With writers stopped, check full verification scope and zero mismatches. Stop and preserve evidence if those checks fail.
