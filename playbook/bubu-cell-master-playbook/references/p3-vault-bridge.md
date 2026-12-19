# P3 · Import a vault

Start with a synthetic folder containing one Markdown file and an excluded _bubu directory. Confirm a private tenant and a reachable HTTP kernel. Use the bridge README to set BRIDGE_VAULT_PATH, BRIDGE_TENANT and BRIDGE_KERNEL_URL. Run one bridge instance. Expect an acknowledged note, a relative state key and generated INDEX.md and HEALTH.md inside _bubu.

Edit the original and wait for the next poll. Verify both contents through the tenant timeline. Restart and confirm a stable count. Only then choose an authorized vault. Keep its original backup and a separate tenant. If a batch fails, inspect the receipt and state before a retry. The bridge advances state only for acknowledged batches.
