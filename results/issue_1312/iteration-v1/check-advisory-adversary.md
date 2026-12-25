# Adversary: issue 1312 (refused-value-answers-as-damaged)

Line numbers are the patched tree. `$PDCA_TARGET` is checked out at `00e8c93`, where the patch does
not apply, so I took its real base `bd13ee0` from the target's object store, applied `patch.diff` in
a scratch clone, and ran everything there.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/container_delete.rs:226`: on a store whose `scan` is not
  in key order, a refused session and a damaged one still get different answers. This is the T4
  batch-review blocker, and it is correct. The trait leaves `scan` order unspecified
  (`crates/traits/src/lib.rs:1442-1443`). `rows_under` keeps the store's order on `Ok`
  (`crates/core/src/metadata/stored_value.rs:168`) and merges by key only on a refusal (`:176`). I ran
  `delete_held` on a wrapper that returns `scan` in descending order. The answers come out swapped:

  | sessions, by key | refused value | damaged value |
  |---|---|---|
  | live, then oversized | `NotEmpty` | error naming `mpu:…02` |
  | oversized, then live | error naming `mpu:…01` | `NotEmpty` |

  So the new doc sentence "The sessions are judged in key order" (`:205`) and the test comment at
  `:419` state something the code does not enforce. The two other `mpu:`/`psum:` listings in this
  crate sort for this very reason (`crates/server/src/multipart.rs:742`, `:806`). Reach: redb, TiKV
  and FDB all scan in key order today, so this breaks the contract but is not live. Fix: sort the
  rows by key in `is_empty` before the loop, and add a case on an unordered store. With that sort in
  place, my probe gave the same answer for both values in both rows, and the module's other tests
  passed.

- NEEDS-HUMAN [human] — `crates/core/src/multipart/stage.rs:2374-2376` (also `:1712`, `:1816`): the
  brief's reason for dropping the doubt, "no batch that required those bytes can land", is false if
  the slot is repaired. Failing case, run on the refusing store: an intent answers
  `CommitUnknownResult { may_still_commit: true }` and the slot is oversized at the re-read. Staging
  answers `SlotLost` with nothing in doubt. The slot is then restored to its earlier bytes, the held
  batch answers `Committed`, and the `sidx:` entry appears. Before the patch, a refused slot kept the
  doubt here. `commit.rs` applies the opposite rule: "Damage settles nothing … a repair can let the
  round land" (`crates/core/src/multipart/commit.rs:909-910`, `:1085-1086`). An existing test pins
  that for this same slot key
  (`crates/core/tests/oversized_value_readers.rs:1531`, `a_batch_in_doubt_is_kept_in_doubt_by_an_oversized_slot`).
  The patch does what the brief asked, and it matches what staging already does for a damaged slot, so
  the builder should not change it alone. Decide whether to accept it (the late batch leaves only a
  slot lease and an owned entry, with no fragment written) or to open an issue to align staging with
  `commit.rs` for both kinds of value.

## Overstated evidence (no action needed)

- `check-gates.json`, row C4-verify, says "14 test(s) ran red". Only 7 of the 14 fail without the fix
  (`gate-logs/C4-verify.log`). The 7 plain-redb legs pass on the base, as the brief says they should.
  The red is real; the count is not.
- C4-verify cannot show the bucket-delete red, since those tests sit beside the code. I reproduced it
  (below).

## Tried to refute, could not

- **Red to green.** With `crates/core/src` back at `bd13ee0`, the 7 refusing-store legs of
  `crates/core/tests/refused_value_outcomes.rs` fail with the store's own error. With the patch all 14
  pass, and so do all 72 in `oversized_value_readers.rs`. The tests call the production entry points
  (`upload_part`, `stage_part`, `renew`, `create_session`), not a copy.
- **A staging read no test covers.** I put each of the five changed reads in `stage.rs` back to a
  plain `get`, one at a time. Every one fails at least one new case.
- **Bucket delete.** With the old `meta.scan` loop, two of the three new tests in `container_delete.rs`
  fail. With the old `rows_under`, the third fails with `NotEmpty`, as the brief predicted. Changing
  `any` to `all` in the new prefix check (`stored_value.rs:172`) fails the extended unit test.
- **A bucket deleted past an unreadable session.** Not possible: a refused row is either reached,
  which is an error, or preceded by a live upload, which is `NotEmpty`. It never gives `Deleted`.
- **Create.** The ledger is judged after the identity and the bucket, and the reads keep their order.
  An oversized ledger with the bucket present writes nothing.
- **Not run:** no `cargo mutants` sweep. C5-mutants is still pending in `check-gates.json`; the
  reverts above are not a substitute for it.

<!-- pdca:leaf-complete -->
