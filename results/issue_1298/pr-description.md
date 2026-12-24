## Summary
**User impact:** If the expired-lease cleanup runs while garbage collection is partway through removing an abandoned upload, the leftover data can stay on disk for good, taking up space that nothing will ever free. No running deployment does this today, because only tests call that cleanup; this closes the hole before something else starts to.

This change makes the cleanup leave alone any entry that garbage collection has taken over, and any entry that changed while the cleanup was working.

Reported in [#1298](https://github.com/getwyrd/wyrd/issues/1298).

## What to look at
The main change is the expired-lease sweep in `crates/core/src/write.rs` (`sweep_expired_leases`). It now deletes an entry only if it is expired, not revoked, and unchanged since it was read.

To see the old behaviour: write a chunk with a lease, let garbage collection revoke the lease while it is held back from deleting the data, then run the sweep. Before this change the record disappears and the data is never collected.

Behaviour changes to be aware of:
- An entry under a key no writer spells (such as `pending:07`) is now always kept and reported. Before, an expired one could be deleted and a live one was ignored. A store holding only a live one now gets an error from the sweep instead of success.
- Deletes are split into several commits. After a store error, leases removed by earlier commits stay removed.
- The error text now says "row(s)" instead of "value(s)".

## Root cause
GC revokes a lease by setting its expiry to 0 and keeps the entry until the chunk's last fragment is gone. The sweep treated 0 as an ordinary past expiry, and deleted by key with no condition on the value it had read, so it could also delete an entry revoked or renewed after the read.

## Fix
- `REVOKED_EXPIRY_MILLIS` (still 0, stored bytes unchanged) moves from the custodian to `wyrd-core`, so GC and the sweep share one definition.
- The sweep skips revoked entries.
- Each delete requires the exact bytes read, not a re-encoding of them.
- A commit carries at most `MAX_BATCH_OPS` operations. A batch that conflicts is retried one lease at a time, so only the changed leases are left out.
- A key that does not match the canonical spelling for its chunk is reported through `UnreadablePendingEntries`.

Not covered here: the fragments of an ordinary expired lease that the sweep deletes (#1302), and revoked entries for which GC has no fragment to reclaim (#1301).

## Verification
- **Claim:** a revoked entry survives the sweep, and the next unheld GC pass removes its fragments and then the entry.
  **Checked:** `crates/core/src/write.rs:1012-1013`; test at `crates/custodian/tests/gc_revoked_lease_sweep.rs:427`.
- **Claim:** an entry revoked or renewed between the sweep's read and its commit is left as it is, and other expired leases are still removed.
  **Checked:** `crates/core/src/write.rs:967-973`, `:1022`; tests at `gc_revoked_lease_sweep.rs:469` and `:533`.
- **Claim:** commits stay within the operation limit, and a store error on any call ends the sweep.
  **Checked:** `crates/core/src/write.rs:908`; tests at `gc_revoked_lease_sweep.rs:522`, `:594` and `:616`.
- **Claim:** misspelled keys are reported and kept.
  **Checked:** `crates/core/src/write.rs:995-1008`; test at `gc_revoked_lease_sweep.rs:655`.
- **Claim:** the guarantee holds whichever of GC and the sweep commits first.
  **Checked:** seeded simulation tests at `crates/dst/tests/custodian.rs:8991` and `:9001`.
- **Tests:** all 7 tests in `crates/custodian/tests/gc_revoked_lease_sweep.rs` fail without the fix and pass with it. `cargo xtask ci` passes. No run against a live TiKV or FoundationDB cluster.

Fixes #1298
