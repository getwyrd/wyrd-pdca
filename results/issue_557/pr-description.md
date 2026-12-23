## Summary
**User impact:** if you have turned on cleanup of expired uploads
(`--gc-expired-pending`), an upload that finishes while the cleanup is running can
be reported as successful although its data has just been deleted. The file is
listed, but cannot be read back in full. The default setup does not run this
cleanup and is not affected.

This change makes the cleanup cancel an expired upload's claim before it decides
what to delete. An upload now either finishes in time and keeps its data, or is
told it failed.

## What to look at
- The main change is the order of work in one cleanup pass, in
  `crates/custodian/src/gc.rs`: cancel the expired claims, then look at which
  files exist, then delete.
- **Behaviour change:** once a pass has seen a claim as expired, the writer can no
  longer use it, even if that pass ends up keeping the data. A slow writer that
  might have got lucky before now gets a conflict.
- **An existing test changed:** `crates/dst/tests/network.rs` required at least one
  run where cleanup deleted data before a late lease renewal was accepted, which
  is the bug. It now asserts that this never happens, and that some run refuses a
  renewal because cleanup got there first. Its other checks are unchanged.
- To try it:
  `cargo test -p wyrd-custodian --test gc_expired_lease_race`

## Root cause
A commit or lease renewal requires the `pending:` entry to still hold the exact
bytes the writer read, but GC read the reference set first and left that entry
untouched until after it had deleted the fragments. A commit landing in that
window succeeded, unseen by the pass that was deleting its bytes.

## Fix
Under `ExpiredPendingPolicy::Reclaim`, a pass now:

1. moves each expired `pending:` entry to `lease_expiry_millis = 0`, by
   compare-and-swap from the exact bytes read;
2. only then reads the staged class, the reference set, `retire:bytes:` and the
   orphan window;
3. deletes bytes only for chunks whose entry is revoked, and removes the entry
   after the last fragment, as before.

- Zero, because the CLI's clock is fixed at 0 and would read any other expiry as
  live.
- Swaps go in commits of at most `CONDITIONAL_BATCH`. On a conflict each is retried
  alone, so one winning writer costs only its own chunk.
- A commit error ends the pass before any delete.
- A pass that lost a swap and reclaimed nothing answers `Partial`.
- A `pending:` key no writer spells (such as `pending:07`) is reported and skipped.
- No wire-format change. `Defer`, the default, reads and writes nothing here.
- Comments and `docs/design/architecture/06-runtime-view.md` are updated to match.

Only the `pending:` read moves. Staged, referenced, `retire:bytes:` and window keep
their order. A chunk whose lease was released during the pass was published first,
so the later reference read sees it.

## Verification
Line numbers are in this branch.

- **Claim:** if a writer's commit or renewal succeeds, every fragment of the chunk
  survives the pass; if the bytes are gone, the writer got a conflict.
- **Order:** `crates/custodian/src/gc.rs:543` revokes before any read that decides
  what is protected.
- **Test:** `crates/custodian/tests/gc_expired_lease_race.rs` has 14 tests. All pass
  with the fix; 10 fail without it, including create and renewal at each point in
  the pass (`:694-:714`).
- **Guards:** interrupted deletion, one writer winning among several chunks, and
  `Defer` writing no lease entry are covered from `:782`.
- **Seeded races:** `crates/dst/tests/custodian.rs:8729` adds a property and a check
  that both the writer and GC win on some seeds. Both fail without the fix.
- **Over simulated networking:** `crates/dst/tests/network.rs:1866` asserts no
  renewal lands after GC deletes a fragment. Two tests there fail without the fix.
- **Gate:** `cargo xtask ci` passes.
- **Not run:** no live TiKV. That it refuses the same batches rests on reading the
  code. The TiKV feature builds compile.

## Known follow-ups, not in this PR
- On TiKV, a lease release that collides with GC's revocation may report a false
  error.
- Some comments in `crates/server` still say the armed cleanup lets a writer commit
  over missing bytes.
- `write::sweep_expired_leases` can delete a revoked entry before its chunk's
  fragments are gone. Only tests call it today.

Fixes #557
