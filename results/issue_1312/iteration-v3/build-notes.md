# Build notes: issue 1312, iteration 3

Base: `bd13ee0` (getwyrd/wyrd `main`). "base" line numbers are that commit; "patched" are the
worktree with `patch.diff` applied.

I built from `brief.md` and its carry-forward. Iteration 2 said to keep that attempt's work, so I
started from `iteration-v2/patch.diff`. Its changes to `stored_value.rs`, `commit.rs`, `stage.rs`,
`container_delete.rs` and `oversized_value_readers.rs` are byte-identical here.

## For the human: I fixed a fourth caller

The carry-forward names three callers that read the bucket again. There is a fourth, with the same
defect: **object DELETE**, `delete_pinned`, in two places (`crates/server/src/lib.rs`, base `:1142`
after an absent key and `:1163` after a lost removal). On the base an undecodable record there answers
`NoSuchContainer`, and a refused one is the store's error.

I fixed it here because your heading is general ("a second read of the bucket gives one outcome"),
because you want nothing left for a follow-up before #1282, and because it is two one-line changes to
the same helper. If you want it out, revert those two lines, the DELETE case, and the mention of
DELETE in the architecture sentence.

## What is new in this iteration

| What | base | patched | Change |
|---|---|---|---|
| Helper | `crates/core/src/metadata.rs:248` (`read_name`) | `:284`, `:323` | `BucketPin::read_again` answers `BucketNow`: `Unchanged`, `Removed`, `Held` or `Changed`. |
| Create | `crates/core/src/multipart/create.rs:673`, judged at `:411-417` | `:680`, `:414` | Once the create has a pin, later reads ask `read_again`. |
| Complete | `crates/core/src/multipart/complete.rs:1766`, `:1773` | `:1763`, `:1770` | Same. `publish_held` no longer needs the bucket's name, so that parameter is gone. |
| Object PUT | `crates/server/src/lib.rs:559-566` | `:560-565` | `container_lost` is true for `Removed` and `Held` only. |
| Object DELETE | `crates/server/src/lib.rs:1142`, `:1163` | same lines | See above. |
| `Unsettled::Ledger` doc | `create.rs:158` | `:158` | Says it covers a ledger the store refuses. |
| Architecture | `docs/design/architecture/06-runtime-view.md:104` | same line | See below. |

The approved four readers are at: `commit.rs:1516`; `stage.rs:1718`, `:1738`, `:2380`, `:2387`,
`:2410`; `create.rs` (ledger, judged after the bucket); `container_delete.rs:229-230`; and
`stored_value.rs:166` (`rows_under`).

**Why a judgement and not a pin.** `read_again` returns no bytes, so a refused value cannot reach a
precondition by mistake. A refused value is never equal to the pinned one, and it still counts as
present. `read`, `read_name` and `read_held` are untouched, so a first read stops as before. In Create,
"first" means "no pin yet", so a collision on the first identity does not change it.

**Alternatives.** Making `BucketPin` hold a `StoredValue` would need no new type, but it is the design
the carry-forward warns against: `require_creation` (base `metadata.rs:209-218`) would have to turn a
refused value into a precondition or fail. Catching the refusal at each caller with `refused_rows`
would repeat the check at five places.

**One architecture sentence did change.** The brief expected none. Line 104 said a write that meets a
refused record "answers the store's error". That is now true only of its first read, so the sentence
says what a later read answers.

**Left alone:** what staging does with a damaged slot, as instructed. Complete's two validation reads
also stay as they are: each takes a pin, so each is a first read.

## Refute your own test

**(a) Genuine red? Yes.** Each reversion was made in the worktree, run, and restored.

A. All production files at base, new core test kept: `12 passed; 9 failed`. The nine are exactly the
refusing-store legs; every plain-redb leg passes, and so do the three guards. The two new ones:

```
a_create_that_lost_its_bucket_to_damage_is_no_such_bucket::on_a_store_that_refuses_the_value
  None: expected a refusal, got Err(Store(ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("bucket:photos", 100001)), ...
a_complete_that_lost_its_bucket_to_damage_is_no_such_bucket::on_a_store_that_refuses_the_value
  None: Err(Stopped(Stopped { ..., fence: Released { epoch: 1 }, cause: Store(ValueCeilingExceeded { ... first: Some(("bucket:photos", 100001)) ...
```

B. Each new call site put back on its own. Every one is caught by its own case and nothing else fails.
The server cases, which the verify gate cannot show red:

```
PUT (container_lost as on the base): 3 passed; 1 failed
  a_put_whose_container_is_damaged_under_it_is_a_conflict:
  expected an answer of the gateway, got metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: bucket:b, 100001 bytes)
DELETE, absent key: 3 passed; 1 failed    DELETE, lost removal: 3 passed; 1 failed
  a_delete_whose_container_is_damaged_under_it_has_no_container:
  expected an answer of the gateway, got metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: bucket:b, 100001 bytes)
```

With all three server sites at base and only plain redb used, both cases pass. So `Conflict` and
`NoSuchContainer` are what an undecodable value gives today, not answers this patch introduced.

C. The two shortcuts the carry-forward forbids:

| Wrong fix | Caught by |
|---|---|
| A later read takes a refused value for an absent one | Create (`AdmissionContention` instead of `NoSuchBucket`), Complete (`OperationAborted`), PUT (`NoSuchContainer` instead of `Conflict`) |
| A first read takes a refused value for an absent one | `a_first_read_of_a_refused_bucket_is_a_store_fault`, `a_first_read_of_a_refused_container_is_the_stores_error` |

D. The bucket-delete cases, run again on this tree.

Production change removed: `6 passed; 2 failed`.

```
a_live_upload_before_an_oversized_session_keeps_the_bucket: assertion `left == right` failed: refusing
  left: Err("metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)")
 right: Ok(NotEmpty)
an_oversized_session_no_live_upload_precedes_is_an_error_that_names_it:
  refusing: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)
```

The outside-`mpu:` case with `rows_under` as it is on the base: `7 passed; 1 failed`.

```
a_refusal_of_the_session_scan_that_names_another_row_is_the_stores_error:
  pending:1: NotEmpty
```

Only the sort removed (iteration 1's finding): `6 passed; 2 failed`, both on the plain, descending store.

**(b) Production path? Yes.** The core cases call `create_session` and `complete_upload`. The PUT case
calls `put_object_streaming` and damages the bucket while the body streams. The DELETE case calls
`container_pin` and then `delete_pinned`, which are the two steps of `delete_object`, with the damage
between them.

**(c) Fixture includes the fault? Yes.** 100,001 undecodable bytes land under the bucket record or the
creation identity, on a refusing store and on plain redb. In every lost-commit case the batch really is
sent to redb and loses with `Conflict` for that reason; the script asserts it. Create and Complete also
cover an identity that was absent when first read, a damaged fence, and all three outcomes: `Conflict`,
unknown with `may_still_commit: false` (settled), and with `true` (stays in doubt).

`a_later_read_of_the_bucket_that_fails_otherwise_is_a_store_fault` and
`a_lost_put_answers_a_failed_read_of_its_container_with_the_stores_error` are green on the base by
design: a store that is down, or a refusal naming another key, still stops the call.

## Gates

- `engine/xtask.sh ci`: `xtask ci: all checks passed`, on the tree `patch.diff` was cut from.
- `cargo fmt --check`, `typos` on the touched files, `gitleaks` over the patch (the target's commit
  hook), the docs lint and the site link audit: clean.
- `patch.diff` applies cleanly to `bd13ee0` and adds one file under `tests/`.
- I did not run `run-verify.sh`: it writes to a worktree outside the roots I was given. Run A above is
  the same check by hand.
- **#1282 probe:** with redb's `get` temporarily refusing oversized values, all 21 core cases and the 12
  server cases I ran still pass. It covered `get`, not `scan`, and is reverted.

No new external dependency.
