## Summary
**User impact:** Very large objects stored in segments cannot be deleted or overwritten at all: the request fails every time, and their disk space is never freed. Deleting or overwriting other large objects asks the metadata store for one oversized transaction, past the limit the system is designed to stay within.

This PR lets those deletes and overwrites go through. The request records a single "these bytes are now unused" entry, and the background maintenance process (the custodian) frees the space afterwards in small steps. It also stops two ways of losing track of data, or deleting it too early, described below.

**Merge order:** this builds on #1177 and #1178, which are still open. It does not apply to `main` until both are merged.

## What to look at
- **Small objects behave as before.** The new path is used only when the old one would not fit in a single transaction, and always for segmented objects.
- **It switches on only when it is safe.** Until the custodian has finished its one-time cleanup of old deletion records (added in #1178), deletes and overwrites behave exactly as they do today.
- **Damaged objects are now refused.** If part of an object's record is missing or malformed, delete, overwrite and multipart upload completion return an error and change nothing. Going ahead would leave data on disk that nothing could ever find.
- **One trade-off, only with `--gc-expired-pending` (off by default).** While any such cleanup entry is waiting, the custodian also holds off on freeing leftovers from interrupted writes. Otherwise it could delete a just-removed object's data while someone is still reading it. If an entry is stuck, those leftovers wait until an operator clears it.

To try it:

```
cargo test -p wyrd-custodian --test retirement_routing
```

## Root cause
`unlink` and both superseding commits wrote one `orphan:` mark per fragment inline, so the batch grew with the object (a 100-chunk RS(6,3) delete is 904 operations against `MAX_BATCH_OPS` = 500), and they rejected segmented maps with `SegmentedMapUnsupported`. Multipart Complete already installed a `retire:bytes:g:<inode>:<version>` obligation for the prior it superseded, but without checking that the obligation named everything the prior did, and GC's expired-lease arm could reclaim those not-yet-marked fragments with no grace.

## Fix
This follows proposal 0016, decision 4.

- **Routing** (`crates/core/src/metadata/retirement.rs`): a flat map stays inline while the whole batch, including preconditions, deletes and lease guards, fits both the operation and byte budgets. Otherwise, and for every segmented map, the batch installs one obligation.
- **Gate:** routing requires a valid orphan-identity marker, and the commit pins both the marker and the restore-fence record, so a restore in between makes it return `Conflict`. The marker codec moves from `wyrd-custodian` to `wyrd-core` so that core can read it.
- **Proof before removal:** every expected `seg:` row must be present and every placement must be one the drain accepts, else a typed `UnretirableGeneration` error. Complete runs the same check on the prior it supersedes.
- **Final budget check:** a routed batch that is still over budget (a leased overwrite with 495 or more new chunks) is refused, not sent.
- **GC** (`crates/custodian/src/gc.rs`): the expired-lease arm reclaims nothing while any `retire:bytes:` obligation is present. This is read once per pass, after the reference set and before the orphan-ledger window; the order matters.
- **Docs:** `docs/design/architecture/06-runtime-view.md` describes the new behaviour.

### Known limits
- A sound flat map whose obligation would exceed `RETIRE_VALUE_CEILING` is refused while the marker is valid, and the error wrongly says the object needs repair. The gateway caps a single PUT at 158 chunks, well below this, so it would take an older or non-gateway-written map (the case found in review had 757 chunks).
- The pre-removal check does not look for an unreadable grace record on a position the object owns. One would hold the obligation until repaired and, under `--gc-expired-pending`, hold expired-lease reclaim with it.
- Seeded simulation testing of the new races is left to #660. They are driven deterministically in the tests here.

## Verification
Line numbers are for this branch.

- **Claim:** delete and both overwrites share one routing decision.
  **Checked:** `crates/core/src/metadata/ops.rs:181`, `:287`, `:495`; `crates/core/src/metadata/retirement.rs:255-350`.
- **Claim:** large and segmented objects are fully reclaimed, and nothing is reclaimed before marking and grace.
  **Checked:** `crates/custodian/tests/retirement_routing.rs:1409-1533`, run through `reconcile_step`.
- **Claim:** every batch stays within budget, lease guards included, on both sides of each boundary.
  **Checked:** `crates/core/src/metadata/retirement.rs:468-535`; tests at `retirement_routing.rs:1615-1788`.
- **Claim:** a missing or invalid marker, or a restore racing the commit, never lets a routed removal through.
  **Checked:** `retirement.rs:203-231`; tests at `retirement_routing.rs:1187-1308`.
- **Claim:** damaged objects are refused with nothing written, including by multipart Complete.
  **Checked:** `retirement.rs:352-405`, `crates/core/src/multipart/complete.rs:1979`; tests at `retirement_routing.rs:1892-2010`.
- **Claim:** expired-lease reclaim waits only while an obligation is pending, then resumes.
  **Checked:** `crates/custodian/src/gc.rs:527`, `:799`, `:1988`; tests at `retirement_routing.rs:2011-2265`, including both read-order races.
- **Test:** `crates/custodian/tests/retirement_routing.rs` has 25 tests. All pass with the change. Without it 20 fail; the other 5 are controls for behaviour that should not change. `cargo xtask ci` passes. New unit tests in `crates/core` cover the routing module and the marker codec.

Fixes #1085
