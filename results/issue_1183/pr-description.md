## Summary
**User impact:** nothing changes for anyone running Wyrd today. The gap is in the safety net: a test says it checks that the cleanup of leftover data still finishes on time while new deletes and overwrites keep arriving, but it did not check that. A change that slowed the cleanup down under steady traffic could have gone unnoticed.

This PR changes only that test, so the new work really does keep arriving in front of the cleanup on every round. The documented time limit holds, with no rounds to spare.

Reported in [#1183](https://github.com/getwyrd/wyrd/issues/1183).

## What to look at
The cleanup works through a sorted to-do list, a fixed amount per pass. New entries only add to the remaining work if they sort after the point it has reached. In the old test, more and more of them sorted before that point and were not met again in the same round.

The test now puts each pass's new entries on storage servers that sort later than any before, and checks their position before every pass.

To run it: `cargo test -p wyrd-custodian k3_the_lap_ends`.

## Root cause
The walk follows the text order of `orphan:<server>:<chunk>:<index>` (`crates/core/src/metadata.rs:464`). K3 added its marks on servers 0 to 2, the same as the stale ones, so once the walk passed a server, later marks on it landed behind: 6, 4, 2, 0 ahead on passes 1 to 4, while the bound assumes 6 on every pass.

## Fix
All changes are in `crates/custodian/src/orphan_identity/tests.rs`.

- `create_on` lets a test object choose its servers; `create` still uses 0, 1, 2.
- Round `n` uses its own three servers, from 30–32 up to 70–72. Two-digit numbers keep text order equal to numeric order. The marks still come from the production delete and overwrite.
- Before each pass, the test counts the new ledger keys that sort after the lap's stored position and requires all six.
- Both namespace sizes must now take more than 4 passes (the bound if new marks cost nothing) and at most 5 (the documented bound).

A side effect to know about: the "more than 4" check relies on the fourth pass reading exactly to the end of a full window (64 entries), which does not end the lap. If the cleanup later learns to finish in that case, this assertion will need updating.

## Verification
- **Claim:** six new marks are ahead of the walk before every pass, including the last one.
- **Checked:** `crates/custodian/src/orphan_identity/tests.rs:669-697` — compares the keys actually added to the store with the position in the lap record.
- **Claim:** the documented bound holds and the added marks cost a pass.
- **Checked:** `crates/custodian/src/orphan_identity/tests.rs:706-718` — both sizes take 5 passes.
- **Test:** `k3_the_lap_ends_in_bounded_passes_whatever_the_namespace`. There is no production fix to revert, so the failing cases were produced by altering the test:
  - with the old servers and the new check, it fails before pass 2 (4 marks ahead, not 6);
  - with the bound set to 4, it fails with `no marker within 4 passes over 12 objects`;
  - as submitted, it passes.
- **Sensitivity:** with the production window read temporarily cut by two entries per pass, the new test fails and the old one still passed.
- **Full gate:** `cargo xtask ci` passes. Changed-line coverage could not be measured for this test-only file.

Fixes #1183
