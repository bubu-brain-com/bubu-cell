# P1 · Verify stored history

Stop test writers before taking a final reading. Compare the expected sessions and source identifiers with the tenant timeline. For a compatible kernel, require a successful /verify response with verified true, verifyScope full and zero hashMismatches. Record the kernel version and scope. Missing scope is inconclusive.

A mismatch requires preserving the original store, stopping writes and investigating the first reported difference. Never assume a retry repairs stored evidence. A valid kernel cannot prove that the watcher observed every intermediate edit. Compare the source inventory independently.
