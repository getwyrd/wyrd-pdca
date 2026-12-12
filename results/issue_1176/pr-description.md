## Summary
**User impact:** after an object is replaced by a multipart upload, the cluster can delete parts of the old version while someone is still downloading it. The download then fails, because data that should have been kept for a safety period is already gone. This can happen where leftover deletion notes exist, for example after restoring from a backup or after running an older version of the background maintenance service.

This PR makes the maintenance service clear out those outdated notes once, and delete nothing that relies on a note until that cleanup has finished.

**Operators will notice a pause:** after upgrading, and again after a restore, space held by deleted or replaced data is not freed until the cleanup completes and one further safety period has passed.

> **Merge order:** this builds on #1177 (issue #1175), which must merge first. Without it, an interrupted repair can create a new outdated note after the cleanup has already finished.

## What to look at
- **The trade-off.** Freeing space stops completely until the cleanup has succeeded. It does not merely slow down.
- **What can keep it stopped.** A record the cleanup cannot read, or a note it cannot safely judge, is named in the audit log and needs a person to fix it. Very heavy delete or overwrite traffic (65,536 or more new notes per cleanup pass) also keeps it from finishing until the rate drops.
- **The problem, step by step.** Store an object; plant an old deletion note on one of its pieces, as a restore would; replace the object with a multipart upload; run garbage collection. Before this change the piece is deleted immediately. After it, the piece is kept for the full safety period.

To run the tests: `cargo test -p wyrd-custodian --test orphan_identity_cleanup`

## Root cause
GC judges a marked fragment by its `orphan:` mark's stamp and only checks whether *that mark's* retirement obligation is still pending. A multipart Complete supersedes a generation by installing a `retire:bytes:g:` obligation without writing marks, so a stale mark on one of those fragments passes both checks before the drain has written the fresh mark.

Proposal 0016 (decision 4) allows that keyed lookup only after a one-time cleanup of stale marks has durably completed. Neither the cleanup, the completion marker nor the gate existed.

## Fix
- **Cleanup** (new, `crates/custodian/src/orphan_identity.rs`). It walks the `orphan:` ledger in bounded windows. Each pass reads staged records, then committed maps, then pending obligations. For each mark it drops it, leaves it, or blocks. Every drop is conditional on the exact bytes it was judged by.
- **Marker.** It is written only after a lap covers the whole ledger with nothing blocked or unreadable. It records the restore-fence generation and the time of certification, so a restore invalidates it.
- **Gate** (`gc.rs`). Stamped and `reclaiming` marks are held until a valid marker exists and one grace window has passed since certification. A GC pass that holds a mark for this reason answers `Partial`.
- **Dispatch** (`reconciliation.rs`, `retirement.rs`). On a step with a fleet, the cleanup and the `retire:records:` drain run even when the reaper refuses. The session leg and the `retire:bytes:` drain stay paused, and the no-fleet path is unchanged.
- **Docs.** §6.7 of the runtime view describes the pause, its limits, and the rule every mark writer must keep: never leave a mark on a position that is still referenced.
- `async-trait` and `bytes` move from dev-dependencies to dependencies of `wyrd-custodian`.

The expired-lease reclaim path (opt-in, `--gc-expired-pending`) is not behind the gate; that is left to #1085. Seeded simulation of the new races is left to #660.

## Known limits and follow-ups
- **Rollback or mixed versions.** The cleanup runs once and is not repeated except after a restore. If an older custodian takes leadership *after* the marker is written, its GC ignores the gate, and it can leave new stale marks that nothing re-checks. This is worst with a binary that also lacks #1177. Options are to ship #1177 a release ahead of this, or to delete the `custodian:orphan-identity-marker` key after any custodian rollback. The docs in this PR do not yet name this limit.
- **Rate-bound test.** The unit test for the completion bound intends to add 6 marks ahead of the walk on every pass, but the measured number falls (6, 4, 2, 0). It does not exercise a steady load.
- **Doc comments.** The list of mark writers cites `commit_chunk_map_superseding`, while production overwrites call `commit_chunk_map_superseding_leased` (which follows the same rule). The list also omits the public `mark_orphaned`, which has no production caller. The outcome docs on `gc::reconcile` and `Reconciled::Partial` do not yet mention the new held-by-gate cause.

## Verification
Line numbers are for this branch (on top of #1177). Tests named below are in `crates/custodian/tests/orphan_identity_cleanup.rs` unless noted.

- **Claim:** no marked fragment is reclaimed without a valid, current marker that is at least one grace window old.
  **Checked:** `crates/custodian/src/orphan_identity.rs:558-575`, `crates/custodian/src/gc.rs:702-745`.
  **Test:** G1 (`:1516`), G3 (`:1600`).
- **Claim:** replacing an object that carries a stale mark no longer loses data early, for flat and segmented objects.
  **Test:** G2 (`:1582`, `:1590`).
- **Claim:** the marker is only written by a clean, complete lap, timed after its last read, and only if no restore or other pass intervened.
  **Checked:** `crates/custodian/src/orphan_identity.rs:716-797`.
  **Test:** T1 (`:5287`), T2 (`:5339`, `:5400`, `:5505`).
- **Claim:** a drop loses to a concurrent unlink, overwrite or Complete.
  **Checked:** `crates/custodian/src/orphan_identity.rs:1882` onward.
  **Test:** R1/R3 (`:4028`, `:4054`, `:4098`).
- **Claim:** a reaper refusal does not stop the cleanup or keep it blocked on leftover records, and the no-fleet path behaves as before.
  **Checked:** `crates/custodian/src/reconciliation.rs:209-261`, `crates/custodian/src/retirement.rs:745`.
  **Test:** D1 (`:1997`), D2 (`:2037`, `:2065`), D4 (`:2334`, `:2340`, `:2643`, `:2650`).
- **Claim:** an interrupted in-place repair leaves nothing that GC can later misjudge, and does not hold up the cleanup.
  **Test:** `:1899`, `:1906`, `:1925`. With only the #1177 production change reverted, all three fail.
- **Red then green:** all 76 new integration tests pass with the change. With the production change removed, 74 fail; the other 2 assert that the no-fleet path is unchanged.
- **Full gate:** `cargo xtask ci` passes, and so does the build with the TiKV feature.

Existing GC-related tests now seed a completion marker in their test stores, so they keep testing reclamation with the gate open.

Fixes #1176
