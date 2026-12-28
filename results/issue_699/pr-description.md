## Summary
**User impact:** nothing changes for users today. The risk this covers is that background
maintenance, which rebuilds lost data and moves data off servers being emptied, could lose that
work when an object is overwritten while it is running. The code already handles this, but no
randomized simulation test would have caught a change that broke it.

This PR adds that test and writes down the rule the code follows: a maintenance task that updates
an object must base the update on the same version of the object that it planned its work from.
It changes tests and comments only.

Reported in issue 699.

## What to look at
- The new test, "property 27", in `crates/dst/tests/custodian.rs`. It runs the real repair and
  drain passes while a second task replaces the object at a time picked by the test seed.
- The rule itself. Merging this closes the issue, so it accepts the rule as the answer for every
  maintenance pass:
  - a pass that writes a chunk map (the list of where an object's data lives) conditions the
    write on the version its chunks came from;
  - a pass that only reads (garbage collection, restore) records nothing about the change, and
    the next pass reads again.
- To run it: `cargo xtask dst` (50 seeds).

Two things this PR does not settle:

- In the test, if the move lands first and the writer then publishes the old placement, a repair
  can leave the new version short a fragment with nothing queued to fix it. This follows from how
  the test builds the new version. Whether a real writer can do this has not been checked.
- Comments at `crates/custodian/src/reconstruction.rs` (near line 1379) and
  `crates/custodian/src/rebalance.rs` (near line 725) still defer a seeded test to #682. The new
  property partly supplies it. Updating them is left as a follow-up.

## Root cause
When an object is replaced while a pass is reading its segmented chunk map, the read restarts and
answers from the newer version. Seeded tests restarted only a reader, or raced only the move's
commit, so none had repair or drain write after such a restart.

## Fix
- Add a seeded property with two legs: one draws a schedule from the seed, the other walks the
  writer's timing across the whole pass and fails unless each outcome is reached.
- Register both with `dst_campaign_test!` and add the property to
  `committed_regression_seeds_stay_green`, last, so earlier properties draw the same values.
- Replace the four `deferred: #699` comments with the rule, and update the test-file header that
  deferred a seeded property to #682.

No production code line changes.

## Verification
- **Claim:** each move requires exactly the version its chunks were read from, and rewrites only
  that version's record.
  **Checked:** `crates/custodian/src/reconstruction.rs:849` and
  `crates/custodian/src/rebalance.rs:491` take the snapshot from the resolved record. The test
  asserts this on every placement commit (`crates/dst/tests/custodian.rs:8233`).
- **Claim:** a move lands on the new version when the read answered from it. A move that loses
  the race changes nothing, the pass reports it is not done, and one more pass completes it.
  **Checked:** `a_move_races_a_replacement`, `crates/dst/tests/custodian.rs:8271`.
- **Claim:** the restart is really reached, for both repair and drain.
  **Checked:** `crates/dst/tests/custodian.rs:8533` fails unless every combination sees a
  restarted read whose move lands, and a lost move.
- **Claim:** backfill cannot write after a restart.
  **Checked:** `crates/custodian/src/backfill.rs:105-115`: it writes only from a flat scanned
  record, which never restarts.
- **Test:** `crates/dst/tests/custodian.rs`. This is new coverage of existing behaviour, so it
  passes without any code change. To show it can fail, repair and drain were each changed, one at
  a time, to use the originally scanned record instead of the resolved one. The new test failed
  both times, and passed once the change was undone.
- `cargo xtask ci` passes.

Fixes #699
