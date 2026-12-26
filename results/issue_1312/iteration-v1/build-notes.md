# Build notes: issue 1312

All four readers now give a refused value the same outcome as a damaged one. The new test is red on
the base and green with the change, and `cargo xtask ci` passes in full.

## What changed (lines on the base, `main` @ `bd13ee0`)

| Reader | Base | Change |
|---|---|---|
| part commit | `crates/core/src/multipart/commit.rs:1515` | the first session read goes through `value_at`; what it finds is still ignored |
| staging, slot | `crates/core/src/multipart/stage.rs:1708`, `:1728`, `:2366` | read through `value_at`; compared by the new `holds` (over `StoredValue::is`); `reconcile` (`:1791-1815`) takes `Option<&StoredValue>` |
| staging, entry | `stage.rs:2377`, `:2398` | the same |
| create | `crates/core/src/multipart/create.rs:672`, judged at `:422-428` | `View::ledger` is a `StoredValue`; a refused one becomes `CreateError::Ledger` through `into_bytes` |
| bucket delete | `crates/server/src/container_delete.rs:224`, `:233` | the scan goes through `rows_under`; the value through `StoredValue::decoded` |
| `rows_under` | `crates/core/src/metadata/stored_value.rs:162-170` | a refusal that names any key outside the prefix comes back unchanged |

- The order of every read is unchanged.
- `page_under` is unchanged, and so are the reads the brief puts out of scope.
- `crates/core/tests/oversized_value_readers.rs`: the module comment no longer lists the create
  ledger as a case where the causes differ. I also **tightened** one assertion there: it accepted
  `Store | Ledger` and now requires `Ledger`, malformed `mpuctl`.
- I found no statement in the architecture document that this changes.

## Why a refused slot or entry settles the doubt

It is not the bytes this attempt last put, so no batch that required those bytes can land. The code
already made that argument for a damaged value. It is now stated at both staging reads.

## Ruled out

- **Checking the prefix inside `with_refused`.** `page_under` shares that function, and
  `checked_page` must keep naming the stray row itself. An existing test pins that.
- **Catching the refusal at each call site.** It would repeat `value_at` seven times.

## Refuting the tests

**(a) Genuine red? Yes.** With the four core files reverted, `refused_value_outcomes` gives 7 passed,
7 failed: every refusing-store leg fails and every plain-redb leg passes. Samples:

```
a_create_without_a_bucket...: Err(Store(ValueCeilingExceeded { ... first: Some(("mpuctl", 100001)) ... }))
an_oversized_slot_under_a_deleted_session...: nothing should be in doubt: InDoubt { ... may_still_commit: true ... }
```

Each of the five staging reads was also reverted alone, and each turned at least one case red. So the
renewal and the intent halves are bound separately.

Bucket delete, with the scan put back to `meta.scan` (C4-verify cannot show this one):

```
a_live_upload_before_a_session_the_store_refuses_keeps_the_bucket ... FAILED
  called `Result::unwrap()` on an `Err` value: ValueCeilingExceeded { ... first: Some(("mpu:00000000000000000000000000000002", 100001)), admissible: 1, next: None }
a_session_the_store_refuses_is_named_as_one_that_does_not_decode_is ... FAILED
  metadata read met 1 value(s) over the 100000-byte value ceiling and returned none of them (first: mpu:00000000000000000000000000000001, 100001 bytes)
test result: FAILED. 6 passed; 2 failed
```

The outside-`mpu:` case, with `rows_under` as it is on the base:

```
a_refusal_of_a_row_that_is_no_session_is_the_stores_own_error ... FAILED
  called `Result::unwrap_err()` on an `Ok` value: NotEmpty
test result: FAILED. 7 passed; 1 failed
```

That case tries a stray key after `mpu:` and one before it. The first is the one that wrongly answers
`NotEmpty`. The extended `only_a_refusal_that_names_what_was_read_is_a_value` fails there too.

**(b) Production path? Yes.** The cases call `upload_part`, `stage_part`, `StagedAttempt::renew`,
`create_session` and `delete_held`. Only the store wrapper, D servers, clock and minting are test code.

**(c) Fixture includes the fault? Yes.** A real 100,001-byte value is in redb. Each refusing-store leg
first checks that its wrapper refuses one, and `assert_spent` checks that the scripted window was used.

## Checks run

- `engine/xtask.sh ci` in the worktree: `xtask ci: all checks passed`, exit 0.
- An earlier run failed on `clippy::result_large_err` in the new test. Its errors are now boxed.
- That run also could not reach `cdn.jsdelivr.net` (mermaid) and `github.com` (RustSec database) from
  the sandbox. The passing run was allowed both hosts.
