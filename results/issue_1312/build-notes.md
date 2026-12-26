# Build notes: issue 1312, iteration 4

Base: `bd13ee0` (getwyrd/wyrd `main`). "base" line numbers are that commit; "patched" are the
worktree with `patch.diff` applied.

I built from `brief.md` and its carry-forward. I started from `iteration-v3/patch.diff` and read, in
the archived round, the one finding this iteration was sent back for.

## What is new in this iteration

The finding was right: the new architecture sentence was false. It said any write that had already
read the bucket answers a refused record as `404 NoSuchBucket`. Two reads break that, because they
take a new pin after an earlier read was let go:

- **Complete** reads the bucket before its fence (`crates/core/src/multipart/complete.rs:991`), drops
  that pin, and takes a new one behind the fence (`:1041`).
- **Create** drops what it read when its identity collides, and pins the bucket on the next read
  (`crates/core/src/multipart/create.rs:682`).

| Where (patched) | Change |
|---|---|
| `docs/design/architecture/06-runtime-view.md:104` | The sentence now turns on what the read is for. A read that takes the bytes for the commit answers the store's error, and it names Complete's read behind its fence. A read made after a commit that carried them lost answers as for a value that does not decode. |
| `create.rs:13`, `:229-230`, `:233`, `:359-361`, `:414-415`, `:657-658`, `:667-670` | "As first read" is now "as pinned". The finding named `:359` and `:665`; the others said the same thing. |
| `crates/core/src/metadata.rs:281-283` | Same correction in the doc of `read_again`. |
| `crates/core/tests/refused_value_outcomes.rs:871` | New guard, `a_read_that_takes_the_pin_of_a_refused_bucket_is_a_store_fault`. It runs both windows, for the bucket record and the creation identity. |

**No production logic changed since iteration 3**, only comments, the document and this one test.

The sentence says "a commit that carries them has lost", not "a write has lost". A Complete whose
*fence* commit lost goes round again and takes a new pin, so the shorter wording would be false too.
"Or could only lose" covers a PUT that stops before its commit because a lease lapsed.

## For the human

**1. Two reads still answer differently on the two kinds of store.** This is the held finding on
`complete.rs:1041`. I left it alone, as instructed. When the bucket is damaged in that window:

| | store refuses the value | plain redb |
|---|---|---|
| Complete, behind its fence | store's error, fence released | `Published` |
| Create, after an identity collision | `CreateError::Store` | `Created` |

I ran all four, for the record and for the creation identity. Making them equal means changing what an
undecodable value does today, which the brief rules out. Your rule that a first read stops, because
there are no bytes to require, already covers them. If you choose instead to compare with the earlier
pin and answer `NoSuchBucket`, the new guard and the architecture sentence both have to change.

**2. Object DELETE is also fixed**, though the carry-forward names only Create, Complete and PUT. It
is the same defect in `delete_pinned` (`crates/server/src/lib.rs:1142`, `:1163`). To leave it out,
revert those two lines, the DELETE case, and the mentions of DELETE in the architecture sentence.

**3. Staging's `SlotLost` for a damaged slot** is untouched, as instructed.

## The whole change

| What | base | patched |
|---|---|---|
| Part commit, first session read | `crates/core/src/multipart/commit.rs:1515` | `:1516` |
| Staging, slot | `crates/core/src/multipart/stage.rs:1708`, `:1728`, `:2366` | `:1718`, `:1738`, `:2380` |
| Staging, entry | `stage.rs:2377`, `:2398` | `:2387`, `:2410` |
| Create, ledger judged after the bucket | `create.rs:672` | `:680` |
| Create, later bucket reads | `create.rs:673`, `:411-417` | `:681-687`, `:416` |
| Complete, after a lost flip | `complete.rs:1766`, `:1773` | `:1763`, `:1770` |
| Helper `BucketPin::read_again`, `BucketNow` | none | `metadata.rs:284`, `:323` |
| Bucket delete, sorted session scan | `crates/server/src/container_delete.rs:224` | `:229-230` |
| `rows_under` checks the prefix | `crates/core/src/metadata/stored_value.rs:162-168` | `:166-181` |
| Object PUT, `container_lost` | `crates/server/src/lib.rs:559-566` | `:560-565` |
| Object DELETE | `lib.rs:1142`, `:1163` | same lines |
| `Unsettled::Ledger` doc | `create.rs:158` | `:158-159` |

**Why `read_again` returns a judgement and not a pin.** It hands back no bytes, so a refused value
cannot become a precondition by mistake. A pin holding a `StoredValue` would need no new type, but
`require_creation` (base `metadata.rs:209-218`) would then have to turn a refused value into a
precondition or fail, which the carry-forward forbids.

**Why the sessions are sorted.** The trait leaves a scan's order open, and `rows_under` sorts only a
refused scan. Without the sort, a store that scans in descending order answers differently for the two
kinds of damage (iteration 1's finding).

## Refute your own test

Each reversion below was made on this tree, run, and restored.

**(a) Genuine red? Yes.**

A. Core production files at base, new test kept: `13 passed; 9 failed`. The nine are the
refusing-store leg of every paired case. All plain-redb legs pass, and so do the four guards. Two of
the nine:

```
a_create_that_lost_its_bucket_to_damage_is_no_such_bucket::on_a_store_that_refuses_the_value
  None: expected a refusal, got Err(Store(ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("bucket:photos", 100001)), ...
an_oversized_ledger_stops_a_create_that_writes_nothing::on_a_store_that_refuses_the_value
  expected the ledger to stop the create, got Err(Store(ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("mpuctl", 100001)), ...
```

B. The server cases, which the verify gate cannot show red. `cargo test -p wyrd-server --lib` with one
production change removed at a time (105 pass with all of them in):

```
bucket delete, the old scan: 103 passed; 2 failed
  a_live_upload_before_an_oversized_session_keeps_the_bucket: assertion `left == right` failed: refusing
    left: Err("metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)")
   right: Ok(NotEmpty)
  an_oversized_session_no_live_upload_precedes_is_an_error_that_names_it:
    refusing: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)

outside-`mpu:` case, rows_under as on the base: 104 passed; 1 failed
  a_refusal_of_the_session_scan_that_names_another_row_is_the_stores_error: pending:1: NotEmpty

bucket delete, only the sort removed: 103 passed; 2 failed
  a_live_upload_before_an_oversized_session_keeps_the_bucket: assertion `left == right` failed: plain, descending
  an_oversized_session_no_live_upload_precedes_is_an_error_that_names_it: plain, descending: NotEmpty

PUT, container_lost as on the base: 104 passed; 1 failed
  a_put_whose_container_is_damaged_under_it_is_a_conflict:
    expected an answer of the gateway, got metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: bucket:b, 100001 bytes)

DELETE, absent key: 104 passed; 1 failed      DELETE, lost removal: 104 passed; 1 failed
  a_delete_whose_container_is_damaged_under_it_has_no_container:
    expected an answer of the gateway, got metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: bucket:b, 100001 bytes)
```

C. The new guard is green on the base by design, because it pins what must not change. It does bind:

- `read_name` taking a refused value for an absent one: it fails with
  `expected the store's error, got Ok(Refused(NoSuchBucket))`.
- Complete's validation doing the same: it fails with the same message.

**(b) Production path? Yes.** The core cases call `create_session`, `complete_upload`, `upload_part`,
`stage_part` and `renew`. The server cases call `delete_held`, `put_object_streaming`, and
`container_pin` followed by `delete_pinned`, which are the two steps of `delete_object`.

**(c) Fixture includes the fault? Yes.** Each case plants 100,001 bytes that do not decode, on a store
that refuses them and on plain redb, and the paired cases check that a read met them. In the new guard
the damage lands between the two reads: Complete's fence commit really lands first, and Create's first
identity really is taken.

## Gates

- `engine/xtask.sh ci`: `xtask ci: all checks passed`, on the tree `patch.diff` was cut from.
- `cargo fmt --check`, `typos` on the touched files, and `gitleaks` over the patch (the target's
  commit hook): clean.
- `patch.diff` applies cleanly to `bd13ee0`, reproduces the worktree exactly, and adds one file under
  `tests/`.
- I did not run `run-verify.sh`, because it writes to a worktree outside the roots I was given. Run A
  above is the same check by hand. Its "tests ran red" count is every test in the file, so read it as
  9 failed and 13 passed.

No new external dependency.
