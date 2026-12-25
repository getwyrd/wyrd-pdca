# Build notes: issue 1312, iteration 2

Base: `bd13ee0` (getwyrd/wyrd `main`). "base" line numbers are that commit; "patched" are the
worktree with `patch.diff` applied.

I built from `brief.md` and its carry-forward block. I did not open `iteration-v1/` or
`deferred-findings.json`.

## What changed

| Reader | base | patched | Change |
|---|---|---|---|
| Part commit | `crates/core/src/multipart/commit.rs:1515` | `:1516` | The ignored first session read goes through `value_at`. |
| Staging, renewal | `crates/core/src/multipart/stage.rs:1708`, `:1728` | `:1718`, `:1738` | The slot reads go through `value_at`; `reconcile` (`:1805`) takes the `StoredValue`. |
| Staging, intent | `stage.rs:2366` (slot), `:2377`, `:2398` (entry re-reads) | `:2380`, `:2387`, `:2410` | Same. The comparisons share one helper, `holds` (`:1157`). |
| Create | `crates/core/src/multipart/create.rs:672`, judged at `:422` | `:673`, `:422-429` | The ledger is kept as a `StoredValue` and becomes bytes only where it is judged, after the bucket. The order of the reads is unchanged. |
| Bucket delete | `crates/server/src/container_delete.rs:224` | `:229-241` | `rows_under`, **sorted by key**, then `StoredValue::decoded`. |
| `rows_under` | `crates/core/src/metadata/stored_value.rs:162-168` | `:166-181` | A refusal naming any key outside the prefix comes back unchanged. `page_under` is untouched. |

The argument for why a refused slot settles the doubt (it is not the bytes this attempt last put, so
no batch requiring them can land) is in the `stage.rs` module doc, with short comments at the reads.

`crates/core/tests/oversized_value_readers.rs`: the module comment no longer lists the create ledger
as a case where the causes differ. The one assertion that allowed `Store | Ledger` there now requires
`Ledger`, which is stricter than before.

No architecture statement changed. The one nearest,
`docs/design/architecture/06-runtime-view.md` ("a session record the emptiness read cannot decode is
`500 InternalError` too, the fence released"), is still true.

## The carry-forward finding: scan order

The finding is correct. `MetadataStore::scan` leaves order unspecified, but a refused scan comes back
merged by key. So on a store that scans in another order, the same rows gave `NotEmpty` when refused
and an error when readable.

`is_empty` now sorts the sessions by key before judging them. The regression runs both bucket-delete
cases on four stores: refusing and plain, each scanning in key order and descending. Without the sort
only the plain, descending store fails, which is exactly the reported case (B3 below).

**Sorting in `rows_under` instead** would also be one line, so cost does not decide it. I kept it out
because it would change the row order for the custodian's readers, which the brief puts out of scope,
and I found no other core caller whose outcome depends on order (base lines): `stage.rs:1123` and `:1317`
build sets, `repair.rs:155` and `write.rs:955` treat each row alone, and `commit.rs:1191` stops with
`Stop::Record` whichever damaged row comes first. The `rows_under` doc now says that an
order-sensitive caller must sort.

**Letting a live upload win wherever it sorts** was ruled out: the brief requires an error when the
oversized session sorts first, and it would change what a damaged value does today.

## Refute your own test

**(a) Genuine red? Yes.** Each reversion below was made in the worktree, run, and restored.

A. All production files at base, new test kept: `8 passed; 7 failed`. The seven are the
refusing-store leg of every case; every plain-redb leg passes. Examples:

```
Err(Store(ValueCeilingExceeded { ceiling: 100000, oversized: 1, first: Some(("mpuctl", 100001)), ...
expected a stop with nothing in doubt, got Err(InDoubt(InDoubt { ... may_still_commit: true ... cause: Store(ValueCeilingExceeded { ... first: Some(("slot:00000000000000000000000000000001:000000", 100001)) ...
```

B1. Bucket delete with its production change removed: `6 passed; 2 failed`.

```
a_live_upload_before_an_oversized_session_keeps_the_bucket: assertion `left == right` failed: refusing
  left: Err("metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)")
 right: Ok(NotEmpty)
an_oversized_session_no_live_upload_precedes_is_an_error_that_names_it:
refusing: metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000002, 100001 bytes)
```

B2. The outside-`mpu:` case with `rows_under` as it is on the base: `7 passed; 1 failed`.

```
a_refusal_of_the_session_scan_that_names_another_row_is_the_stores_error:
pending:1: NotEmpty
```

The case uses a key on each side of `mpu:`. One that sorts before it fails differently (a malformed
session key), so on its own it would not show the wrong `NotEmpty`. The extended
`only_a_refusal_that_names_what_was_read_is_a_value` also fails here.

B3. Only the sort removed: `6 passed; 2 failed`, both on the plain, descending store.

```
assertion `left == right` failed: plain, descending
  left: Err("delete bucket photos: the session record at mpu:00000000000000000000000000000002 is invalid: malformed mpu: record value: expected value at line 1 column 1")
 right: Ok(NotEmpty)
plain, descending: NotEmpty
```

C. Each staging read put back to a plain `get` on its own. Every one is caught:

| Read reverted | Failing refusing-store case |
|---|---|
| renewal, first slot read | slot under a deleted session; slot under an unchanged session |
| renewal, second slot read | slot under a deleted session |
| intent, slot read | slot under a deleted session; slot under an unchanged session |
| intent, entry after the slot showed the landing | entry whose intent landed |
| intent, entry after the session moved | entry under a deleted session |

**(b) Production path? Yes.** The core cases call `upload_part`, `stage_part`, `StagedAttempt::renew`
and `create_session`. The bucket cases call `delete_held`, the whole delete, fence included.

**(c) Fixture includes the fault? Yes.** Each case plants 100,001 undecodable bytes. The core cases
also assert that a read met the value and that every scripted step happened.

`a_read_that_fails_otherwise_is_a_store_fault` is green on the base by design. It guards that a store
that is down, or a refusal of another row, still stops each of these reads as today.

## Gates

- `engine/xtask.sh ci`: `xtask ci: all checks passed`, on the tree `patch.diff` was cut from. An
  earlier run failed clippy (`result_large_err`) on the new test's helpers; I boxed those errors
  rather than suppress the lint.
- `gitleaks` (the target's commit hook tool) over the patch: no leaks. `cargo fmt --check`: clean.
- `patch.diff` applies cleanly to `bd13ee0` and adds one file under `tests/`.

## For the human

- **The bucket-delete red is not visible to the verify gate.** `container_delete` is a private
  module; B1 to B3 above are the evidence.
- **Left alone, as scoped:** the first read of an intent's owned entry (base `stage.rs:2354`) is
  still a plain `get`. Refused or damaged, it stops with the same doubt; only the cause differs.
- **#1282:** I made redb's `get` refuse oversized values temporarily and all 15 core cases still
  passed, so they should hold when it lands. That probe covered `get`, not `scan`, and is reverted.
- No new external dependency.
