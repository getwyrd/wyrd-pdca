# Build notes: issue 1183, K3's added marks stay ahead of the lap

Test-only. One file: `crates/custodian/src/orphan_identity/tests.rs`. No production change.
Line numbers are on the base (`main`, 40298bb) unless marked "new".

## Result

- Six marks land ahead of the stored lap position before every pass, asserted per pass.
- The marker is written on pass **5** at both namespace sizes: more than 4 (`⌈40/16⌉+1`), at most 5
  (`⌈40/10⌉+1`). The documented bound holds; it is reached exactly. No new defect.
- `cargo xtask ci` through `engine/xtask.sh ci`: exit 0, "all checks passed" (docs render, `cargo deny`
  and DST included).

## Changes

- `:83-92` `create` now calls a new `create_on`, which sets the planned chunk's placement (the public
  field `WritePlan::place` sets) before the same intent/commit/release. `create` still uses `0, 1, 2`,
  so the other tests are unaffected.
- `:588-590` `K3_LEDGER` is `usize`, so both bounds are constants computed from it: `K3_BOUND` (5) and
  `K3_BOUND_WITHOUT_ADDED` (4).
- new `k3_servers`: round `n` (1 to 5) uses servers `10(n+2)` to `+2`, so 30-32 up to 70-72.
- new `ledger_keys`: pages the ledger, since the backend's `scan` refuses more than `K3_CAP` rows.
- `:594-634` `passes_to_the_marker`: reads the ledger before and after the two production writes, and
  counts the new keys that sort after the stored position (the ledger's start when there is no lap).
  It counts keys really in the store, not keys the test predicts.
- `:636-651` K3 asserts `<= 5` and `> 4` for each size, and that the two are equal.

## Why servers that rise each round

Keys sort as text by server first (`crates/core/src/metadata.rs:464`). All six positions must stay
ahead, and a chunk covers three servers.

- Higher chunk ids on servers 0-2: ruled out. Once the walk leaves server 0, that server's marks land
  behind whatever the chunk id is.
- One fixed set of high servers for all rounds: ruled out. Three passes read 48 entries, 40 stale
  plus 8 added, so before pass 4 the walk is already inside the added marks and has passed the first
  of those servers.
- Two-digit servers starting at 30 keep text order and numeric order the same. 10-12 would sort
  *before* the stale marks on server 1.

The added marks still come from `metadata::unlink` and `commit_overwrite`; only the placement of the
objects they remove changed.

## The reds (each a full `engine/xtask.sh ci` run)

1. Per-pass assertion with today's keys (`k3_servers` returning `[0, 1, 2]` for every round):

   ```
   panicked at crates/custodian/src/orphan_identity/tests.rs:688:9:
   assertion `left == right` failed: marks added ahead of the lap before pass 2 over 12 objects
     left: 4
    right: 6
   test result: FAILED. 140 passed; 1 failed
   ```

   Second pass, 4 not 6: what the brief predicted.

2. The bound that ignores the marks (`K3_BOUND` computed as `⌈L / W⌉ + 1`), with the new keys:

   ```
   panicked at crates/custodian/src/orphan_identity/tests.rs:698:5:
   no marker within 4 passes over 12 objects
   test result: FAILED. 140 passed; 1 failed
   ```

   This matches the brief's reasoning: the fourth window is exactly full (64 entries) and does not
   end the lap.

With the shipped file the same test passes, in the exit-0 run above.

In the two red runs other `ci` steps also failed, only because my sandbox blocked the network: the
docs render (`cdn.jsdelivr.net`) in both, and the advisory database fetch (`github.com`) in the
first. With those hosts allowed, the final run passed every step.

## Refuting the test

- **(a) Genuine red?** Yes. There is no production fix to revert; putting the old keys back turns it red
  (red 1), and so does the wrong bound (red 2).
- **(b) Production path?** Yes. It drives `run`, the production pass function, over the real redb
  store, with marks written by the production delete and overwrite. The position is read from the
  stored lap record.
- **(c) Fixture includes the fault?** Yes. The fault here is steady marks ahead of the walk, and the
  test asserts they are there before every pass, including the one that writes the marker.

## For sign-off

- `C4-verify` will be green-only on this file set, as the brief says. The evidence for red is above.
- The two sizes are 12 and 48 kept objects. Each also has 20 "doomed" ones, unchanged from before, so
  the "four times" in K3's doc comment is about the kept objects, not every object (32 against 68).
