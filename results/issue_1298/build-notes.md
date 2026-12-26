# Build notes: issue 1298, lease-sweep-keeps-revoked-entries (attempt 6)

I started from attempt 5's patch (`iteration-v5/patch.diff`, which the brief points to), because its
last review found the code correct and one test missing. I read that patch and its build notes, not
attempts 1 to 4 or any review file. I re-ran every result below on this attempt's files.

Line numbers are on the base (`00e8c93`) unless marked "patched".

## New in this attempt

- **The missing test (round 5's finding):**
  `a_store_fault_on_any_call_of_a_sweep_that_lost_a_commit_ends_it`. Three expired leases, one
  released between the sweep's read and its commit. The test fails each of the sweep's five store
  calls in turn: the read, the commit of all three, and each one-lease retry. Each time the sweep must
  answer that error, send nothing more, and keep what it had already deleted. The store also holds an
  unreadable row, so reporting that row instead of the fault fails the test too.
- **Doc comment of the sweep:** it said the call always names the rows it skipped. On a store error it
  cannot, so the comment now says so. The sweep's code is the same as in attempt 5.

## The whole change

- **`crates/core/src/metadata/pending.rs:1`**: `REVOKED_EXPIRY_MILLIS` (value 0) is now public here,
  beside the entry it describes, and is the only definition. The doc of `lease_expiry_millis`
  (`:44-46`) points to it.
- **`crates/custodian/src/gc.rs:393-402`**: the private constant is gone; GC imports core's
  (`:131-134`). The module doc (`:57`) now says the sweep leaves revoked entries to GC. GC's code is
  otherwise unchanged.
- **`crates/core/src/write.rs:902-948`**, `sweep_expired_leases`:
  - it leaves every revoked entry alone;
  - each delete requires the exact bytes the sweep read;
  - a commit holds at most `MAX_BATCH_OPS / 2` leases, two operations each;
  - a batch that answers `Conflict` is sent again one lease at a time, and a lease that loses alone is
    left out of the result. GC's own revocation works the same way (`gc.rs:2117-2133`).
- **Docs** the brief listed: `write.rs:22-25`, `:902-917`, `:972-975`. `// deferred: #1302` is where
  the entry is deleted.
- **`crates/custodian/tests/gc_revoked_lease_sweep.rs`** (new, 7 tests): legs (a) to (e), and the
  cases earlier rounds asked for.
- **`crates/dst/tests/custodian.rs:8768`**: property 23, a seeded race of the sweep against a held GC
  pass, plus a test that every order of the two is reached. It is also in the regression-seed replay
  (`:13214`).

## Earlier rounds

| Round | Finding | Where it is handled |
|---|---|---|
| 5 | No store fault on the one-at-a-time retry | The new test above |
| 4 | No lost commit in a sweep of several commits | `e_a_changed_entry_costs_a_large_sweep_only_itself` |
| 4 | "Raw bytes, never a re-encoding" untested | A lease with an unknown extra field, in leg (c) and in the test above |
| 2 | The doc promised key order | It says "in no particular order"; the tests compare sets |
| 2 | Misspelled keys tested only when expired | `an_entry_under_a_key_no_writer_spells_is_reported_and_kept`: expired, live and revoked |
| 1 | An expired entry whose key names no chunk was silently deleted | Skipped and reported; same test |

Round 3's finding (prior-art evidence) and the deferred finding are not build work. I did not touch them.

## Refuting my own tests

**(a) Genuine red? Yes.** With the base versions of the three source files put back:

- all 7 custodian tests fail, and both DST tests fail;
- the brief's repro, run to the end on a temporary copy of leg (a): the sweep returns `{1298}`, the
  entry is gone, and all 3 fragments are still on disk after three unheld GC passes. With the fix the
  entry stays and 0 fragments are left.

I also broke the fixed code one way at a time. Every version makes the custodian tests fail:

| Change to the fixed code | Tests that fail (of 7) |
|---|---|
| **Count a fault on a one-lease retry as "not deleted" (round 5)** | the new test only |
| Stop at that fault and answer without it | the new test only |
| Go on after that fault and report it at the end | the new test only |
| Report the skipped rows instead of that fault | the new test only |
| Treat a failed read as an empty ledger | the new test only |
| Treat a fault on a whole batch as a conflict | both fault tests |
| **Skip revoked entries but delete by key alone (the brief's partial fix)** | (d), large sweep, new test |
| No revoked check, only the condition | (a)-(c), misspelled keys |
| Report a lease that lost its retry | (d), large sweep |
| Stop after the first batch that loses (round 4) | large sweep |
| Require a re-encoding of the entry (round 4) | (c), large sweep |
| Stop a lost batch at its first changed lease | (d), large sweep, new test |
| No one-at-a-time retry | (d), large sweep, new test |
| `MAX_BATCH_OPS` leases per commit | (e), large sweep, first fault test |
| `<` instead of `<=` on the expiry | all 7 |
| Drop a misspelled key without reporting it | misspelled keys |
| Check the key only on expired entries (round 2) | misspelled keys |

**The seeded leg against the partial fix is red.** Over seeds 1 to 50, one at a time: 18 fail because
a revoked entry is gone (the defect; seed 2 is the first), 4 fail because the simulated TiKV refuses
the unconditional delete, and 28 pass because their timing does not hit the race. The leg is also red
with no revoked check, and when a lost lease is reported.

**(b) Production path? Yes.** The tests call the real `reconcile_step`, `write::sweep_expired_leases`,
`metadata::renew_pending` and `metadata::sweep_pending`. Only the stores are doubles.

**(c) Fixture includes the fault? Yes.** A real GC pass makes the revocation, and each leg first checks
that the entry changed and that all fragments are still on disk. In (d) that pass runs between the
sweep's read and its commit, and the test fails if nobody was let in there. In the new test the retry
that fails follows a real conflict, caused by a real release.

## Checks run

- `engine/xtask.sh ci`: **all checks passed**, on the final files.
- `cargo fmt --check` and `typos` are clean, and `gitleaks` found nothing in the five files. I did not
  run `pre-commit` itself.
- `patch.diff` applies to the base and gives exactly the files I tested.
- Not run: the harness's `C4-verify` script, which needs a worktree I cannot write to.

Single-test runs used `cargo test` under `timeout`, with the flags `xtask` uses.

## For sign-off

- **One behaviour change beyond revoked entries.** A `pending:` entry under a key no writer spells,
  such as `pending:07`, is now always skipped and reported. On the base an expired one was deleted if
  anything else was swept, and a live one was ignored. So a store holding only a *live* misspelled
  entry now makes the sweep return `UnreadablePendingEntries` instead of `Ok`. GC reports such keys
  whatever their expiry (`revoke_expired_leases`), and round 2's review accepted this.
- **The commit bound counts operations, not bytes**, as GC's does. A batch could pass the byte limit
  only if entries carried very large unknown fields.
- **Error text:** the sweep's message now says "row(s)" instead of "value(s)", since a key can be the
  fault. No test in the repo matches the old wording.

## Ruled out

- **Only skipping entries read as revoked.** That is the partial fix above.
- **Re-reading each entry just before deleting it.** It narrows the gap but does not close it; only a
  condition in the same commit does.
- **Sorting the leases to promise key order.** Nothing needs an order, so the doc promises none.
