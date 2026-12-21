# Build notes — issue 1247 (child 3 of #687), iteration 3: both `u64::MAX` guards are now tested

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). It matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff HEAD` of the cycle worktree, with the two new files added
  intent-to-add. Checked with `git apply --cached --check` against a fresh index of `c0912b2`:
  applies clean. `git diff --check` is clean.
- Line numbers below are on the patched tree unless marked "base".
- Starting point: the iteration-2 patch (`iteration-v2/patch.diff`), applied as is, then
  changed as described in the next section. Everything iteration 2 did is unchanged and is
  summarised further down.

## What iteration 3 changes, and why

The carry-forward named one defect, in the evidence rather than the code: neither guard that
keeps `id + 1` (`crates/core/src/inode_alloc.rs:226`) from overflowing was tested. Leg (D)
always planted records at **both** `u64::MAX` and `u64::MAX - 1`, so the walk always found
`u64::MAX` occupied and stepped past it. The two guards are:

- the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`): a counter at
  `u64::MAX` starts the walk at 1;
- the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`): the walk past
  `u64::MAX - 1` goes to 1, never to `u64::MAX`.

The reviewer showed that deleting either one left all 11 tests green. The production code was
right; the tests could not tell. So iteration 3 changes **no production logic**. It adds tests
and corrects one comment.

**1. A new leg (D) test with no stray record**
(`crates/server/tests/inode_allocator_safety.rs:350-420`,
`the_last_ids_never_overflow_the_counter_without_a_stray_record`).

It drives the production `cli::alloc_inode` and `Gateway::{recover, put_object, get_object}`
over redb on disk, with nothing ever written at `inode:<u64::MAX>`:

1. Put `a` (id 1). Set the counter to `u64::MAX - 1`, which is free. The allocation hands out
   `u64::MAX - 1` and the counter becomes `u64::MAX`. This is the ordinary way the counter
   reaches the top, as the reviewer pointed out.
2. Allocate again with the counter at `u64::MAX` and nothing keyed by it. It must return 2.
   This step decides the `start_of` guard: without it, the walk starts at `u64::MAX`, finds it
   free, and computes `u64::MAX + 1`.
3. Copy `a`'s record to `inode:<u64::MAX - 1>`, set the counter back to `u64::MAX - 1`, and
   allocate. It must return 2 and leave the counter at 3. This step decides the `after` guard:
   without it, the walk steps onto `u64::MAX`, finds it free, and overflows.
4. `Gateway::recover` over this store (records at 1 and `u64::MAX - 1`, counter 3) returns
   `Ok`, a new-key PUT commits and reads back, and it lands at id 3. The floor here is
   `(u64::MAX - 1) + 1 = u64::MAX`, which the seed reads as naming no id
   (`inode_alloc.rs:365-369`). So this step also pins that guard: without it, the seed would set
   the counter to `u64::MAX` and send every restart back to id 1.

**2. Core unit tests for `start_of` and `after`** (`crates/core/src/inode_alloc.rs:554-589`).

Two plain `#[test]`s on the pure functions: the two top-of-range guards, and the other resets
(absent, `0`, `+7`, empty, non-numeric, and one past `u64::MAX`). They cost about 1.5 KB. I
added them because the binding test lives in `wyrd-server`. A mutation run scoped to
`wyrd-core` would not run it, and these two catch both overflow mutants on their own.

They are not a second test file. `run-verify.sh` counts only `*/tests/*.rs` as added tests
(`_is_test_file`), so the verify gate's file set is unchanged:
`ADDED_TEST crates/server/tests/inode_allocator_safety.rs`.

**3. A comment correction** (`crates/server/src/lib.rs:225-228`).

The comment over the seed call said the floor reaches `u64::MAX` only through a stray record.
A record at `u64::MAX - 1`, the last id handed out the normal way, gives the same floor. The
comment now names both. Step 4 of the new test covers the second case.

### Each mutant against the final tests

I applied each mutant to `crates/core/src/inode_alloc.rs` only, ran
`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety` and
`cargo test -p wyrd-core --lib inode_alloc`, then copied the fixed file back. `cmp` confirmed
the restore each time.

| Mutant | Binding test (12) | Core unit tests (2) |
|---|---|---|
| 1. Delete the `NO_SUCCESSOR => FIRST_ID` arm (`:164`) | 11 pass, **1 FAIL**: the new test panics `attempt to add with overflow` at `inode_alloc.rs:225` (the `id + 1` line, shifted by the deletion) | **1 FAIL** (`the_walk_never_starts_…`) |
| 2. `next < NO_SUCCESSOR` → `<=` (`:174`) | 11 pass, **1 FAIL**: `attempt to add with overflow` at `inode_alloc.rs:226` | **1 FAIL** (`the_walk_never_starts_…`) |
| 3. Disable the seed's `floor == NO_SUCCESSOR` guard (`:365`) | 11 pass, **1 FAIL**: `left: 2, right: 3`, "recovery leaves a readable counter where it was" (`inode_allocator_safety.rs:415-419`) | 2 pass (the seed is async and not unit-tested in core) |

Mutant 3 was not in the carry-forward. I added it because the new store sets up the same
condition, and the guard was also untested: the old leg (D) put the counter at `u64::MAX`,
where writing `u64::MAX` again changes nothing.

## RED on base (production reverted, test kept)

Method: everything in the diff except `crates/server/tests/inode_allocator_safety.rs` was
reverted with `git apply -R` (this deletes `crates/core/src/inode_alloc.rs` and restores base
`crates/core/src/lib.rs`, so the test compiles against the old public API). Then
`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`. Result: **11 failed,
1 passed**, exit 101, 20.02 s. The production diff was re-applied, `git diff HEAD` was
byte-identical to `patch.diff`, and the test went back to 12 passed.

| Leg | Test | Base result |
|---|---|---|
| A | `a_put_commits_after_the_counter_is_deleted` | FAIL `:194`: `b` did not commit |
| B | `a_put_commits_after_the_counter_is_lowered_to_a_live_id` | FAIL `:221`: `b` did not commit |
| C | `an_id_with_an_outstanding_retirement_is_not_handed_out` | FAIL `:149`: "handed out id 7, which durable state is keyed by" |
| D | `a_counter_with_no_successor_starts_again_from_one` | FAIL: `attempt to add with overflow` at base `crates/server/src/cli/store.rs:99:56` |
| D | `the_last_ids_never_overflow_the_counter_without_a_stray_record` (**new**) | FAIL: `attempt to add with overflow` at base `store.rs:99:56` (step 2) |
| E | `an_unparsable_counter_is_replaced_and_attributed` | FAIL `:147`: "invalid digit found in string" |
| E | `a_counter_replacement_with_an_unknown_result_is_still_attributed` | FAIL `:684`: no replacement attempted |
| F | `the_startup_seed_is_bounded_under_perpetual_conflict` | FAIL: "did not return within 20s" |
| F | `seed_next_inode_floor_is_bounded_under_perpetual_conflict` | FAIL: "did not return within 20s" |
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:1015`: "handed out occupied id 1" |
| G | `no_read_starts_after_the_budget` | FAIL `:945`: `[(Counter, 0ns, 3s), (Commit, 3s, 6s)]`, a commit started 1 s after the budget |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why it stays.**
`no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` is green on base because
the base allocator checked its budget before each backoff (base `store.rs:109`; the brief cites
`:107`). It had no walk and no progress write, so with zero read delay it never started a
commit late. The brief expects this ("may be green on the base"). It stays because it guards
the moved allocator, whose walk and progress writes add commits that could start late.

The gate summary for iteration 2 said "11 test(s) ran red" when the log showed 10 red and 1
green. That was the harness's count, not the test. This iteration's honest count is
**11 red, 1 green** out of 12.

## GREEN with the fix

`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`: **12 passed**.

## Refutation questions

- **(a) Genuine red?** Yes.
  - With the production change reverted, 11 of 12 fail on the assertions above. The one that
    passes is explained above.
  - The new test specifically fails on base at step 2 with the overflow, and each of the three
    mutants turns it red on its own (table above). So it binds the two guards the carry-forward
    named, not only the base's missing allocator.
- **(b) Production path?** Yes.
  - The new test calls the production `cli::alloc_inode` (a delegate to
    `wyrd_core::inode_alloc::allocate` with the production `AllocClock`), `cluster_store_put`,
    and `Gateway::{new, recover, put_object, get_object}`, over a real redb store on disk and a
    real `FsChunkStore`. No wrapper, no stand-in.
  - The core unit tests call the real private `start_of` and `after` from inside the module.
- **(c) Fixture includes the fault?** Yes. The fault is a top-of-range id that is **free**, and
  the fixture makes sure it is: nothing is ever written at `inode:<u64::MAX>`, and in step 3
  the record sits at `u64::MAX - 1` only. That is exactly what the old leg curated out by
  planting a record at `u64::MAX` too.

## The rest of the change (iterations 1 and 2, unchanged)

- **New core module** `crates/core/src/inode_alloc.rs`, the one owner of every write of
  `meta:next_inode`:
  - `allocate` (`:194`) reads the counter and walks to the first free id. It commits one batch
    with three parts: compare-and-set on the exact counter bytes read (`guarded`, `:337`),
    `require_absent(inode_key(id))` (`:225`), and the counter set to `id + 1`.
  - `is_free` (`:312`): no `inode:` record and an empty `retire:bytes:g:<id>:` range, with
    `// … — deferred: #1249` at the range read (`:327-329`).
  - Resets: `start_of` (`:160`) and `after` (`:172`). Ids `0` and `u64::MAX` are never handed
    out, and the walk wraps back to 1 (decision 3).
  - The budget is checked before every store call, read or commit (`spent`, `:272`; used at
    `:202`, `:234`, `:259`, `:318`, `:324`), so an allocation returns no later than the budget
    plus one store call. A commit in flight runs to the backend's own deadline (decision 4).
  - Unparsable bytes are replaced under compare-and-set and attributed on
    `wyrd.metadata.recovery.audit` (`DamageWitness`). An error from the replacing commit is
    reported as `outcome-unknown`. "left-in-place" is reported only after a re-read (`settle`).
  - `seed_floor` (`:364`): at most `SEED_ATTEMPTS` = 8 compare-and-sets (`:105`). A floor of
    `u64::MAX` is read as 1 (`:365-369`).
  - `AllocRuntime` (`:114`), shaped like `CreateRuntime`.
- **Other core edits:** `pub mod inode_alloc` (`crates/core/src/lib.rs`);
  `retire_generation_range` (`crates/core/src/multipart/keys.rs`); the `ops.rs` paragraph
  rewritten per decision 3 (`crates/core/src/metadata/ops.rs`), which discharges
  `deferred: getwyrd/wyrd#687` there.
- **Server edits:** delegates with unchanged signatures (`crates/server/src/cli/store.rs`),
  discharging the base markers at `store.rs:170`, `:238`; `AllocClock` on tokio time
  (`crates/server/src/lib.rs`); `recover` (`lib.rs:229`), the gateway PUT and multipart
  Complete (`crates/server/src/multipart.rs`) call core directly, discharging the base
  `lib.rs:228` marker.
- **Docs:** the allocator paragraph of
  `docs/design/architecture/m4-first-deployment-blueprint.md`, including that a run of occupied
  ids longer than one budget can walk fails the writes that meet it until progress writes carry
  the counter past it.
- **STOP rule:** no new persisted key or record kind, no write phase reordered. Iteration 3 adds
  no store writes at all.

## DST leg: `crates/dst/tests/concurrency.rs` (appended, unchanged since iteration 2)

Three writers race allocate-then-create through core's allocator over `SimFdbMetadataStore`
with `CommitUnknownResult` fidelity; with a writer in flight, the counter is deleted, lowered to
that writer's id, or made unparsable. Every seed asserts: no id handed out while durable state
keyed by it existed; no call starts after its allocation's budget; every allocation returns
within the budget plus `IA_CALL_BOUND_MS`; acknowledged creates read back intact and lost
creates leave no dirent. Non-vacuity on every seed: the damage landed, a stale offer was seen, a
commit and a read straddled the budget.

The DST leg never reaches the top of the id space. The overflow guards are covered by the
binding test and the core unit tests instead, as above.

**Demonstrated red (from iteration 2, not re-run, since neither the DST leg nor any non-test
allocator code changed):** with retirement obligations ignored in `is_free`, both allocator DST
tests fail at `concurrency.rs:1143`, "id 2 was handed out while durable state keyed by it
existed", seed `MADSIM_TEST_SEED=1797767860649024142`. With iteration 1's allocator (no budget
check before reads), both fail at `:1121`, "a Read started 2.532000553s after its allocation
began, past the 2000 ms budget".

**GREEN this iteration:** `CARGO_TARGET_DIR=$PDCA_SCRATCH/pdca-builder-1247-madsim-target
timeout 3000 cargo xtask dst`. Result: **EXIT 0**. The madsim clippy step was clean, no test failed anywhere in the run, and in `concurrency.rs` all 10 passed, including `the_allocator_hands_out_only_free_ids_under_a_damaged_counter` and `the_allocator_race_reissues_ids_and_counts_unknown_creates`.

## Existing tests reworked (unchanged since iteration 1)

- **`crates/server/tests/gateway_lease_expiry.rs`** (`losing_put_leaves_a_future_dated_lease`).
  On base it forced a losing PUT by occupying `inode:1` first. The new allocator walks past an
  occupied id, so that no longer loses. The test now makes its in-memory store refuse the commit
  that binds the dirent `obj`. Its lease assertions are unchanged.
- **`crates/server/tests/s3_http_wire.rs`**
  (`recover_seeds_the_allocator_over_a_legacy_store_without_meta_next_inode`). On base, leg (1)
  asserted the defect itself (the PUT collided). Now that PUT commits and both objects read
  back. Leg (2) also checks, after a redb reopen, that the counter parses and is above the
  legacy inode, so it cannot pass without the seed running.

The other tests the brief lists pass unchanged.

## Checks run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --exclude wyrd-dst --all-targets -- -D warnings` | clean |
| `cargo test --no-fail-fast -p wyrd-server -p wyrd-core` | **1376 passed**, 0 failed, 1 ignored (iteration 2: 1373; +1 binding test, +2 core unit tests) |
| `cargo xtask dst` (madsim clippy + 50 seeds per test) | EXIT 0 |
| `typos` over every file touched this iteration | clean |
| `docs/publishing/tools/lint_docs.py` | OK |
| `render_site.py --check --out $PDCA_SCRATCH/…` | 100 pages, link audit OK |
| `cargo xtask statics` | no shared mutable global state |
| `gitleaks stdin` over `patch.diff` (the target's pre-commit secret hook) | no leaks |

I did not run the full `cargo xtask ci` (cargo-deny, machete, conformance vectors, container
tiers); this iteration touches none of them, and Check's C4-ci runs it. I did not run
`engine/scripts/run-verify.sh` itself, because it registers a worktree and branch in the shared
wyrd repo, outside the roots I may write to. My red and green runs use the same split it uses.

## Review findings left for the human (deferred-findings.json)

Not build work, and I did not act on them. Two bear on this area:

- **A slow but healthy store fails every new-key write** above about 667 ms per read. Unchanged
  this iteration: it follows from decision (4) and the walk making three reads before its first
  commit.
- **A stray `inode:<u64::MAX>` turns the startup seed off**, so after a restart the walk climbs
  from 1 past every live object. Unchanged this iteration. The new test's step 4 pins today's
  behaviour for the related `u64::MAX - 1` case (the seed leaves a readable counter alone),
  which is the behaviour the seed's doc promises. If the human decides the seed should skip a
  stray record instead, that assertion still holds for a record at `u64::MAX - 1`.

The adversary's stale-comment note (`crates/metadata-fault-conformance/src/lib.rs:461` still
points at the old allocator in `cli.rs`) is left as a follow-up. The patch is at 15 files, the
sizing cap, and the adversary marked it "no action needed for this PR".

## Size

`patch.diff` is **145,149 bytes across 15 files** (iteration 2: 140,591). The brief aims for
under 90 KB; the sizing hard cap is 150 KB / 15 files. The patch is inside the cap and over the
aim. Iteration 3 adds about 4.6 KB: about 3 KB for the new binding test, about 1.5 KB for the
core unit tests, and a few lines for the comment.

## External dependencies

`typos` and the docs renderer's Python deps are installed, and both checks ran. No NEEDS-HUMAN.

## Rubric self-review (on the iteration-3 delta)

- **One clock per lifecycle:** no new clock read.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changes. The one comment
  that understated when the seed floor reaches `u64::MAX` is corrected.
- **Absent or unsupported entries / test fidelity:** the new test asserts the exact id handed
  out and the exact counter after it, not a count, so it fails when the property fails (shown
  by the three mutants). I removed one assertion I had drafted (`inode:<u64::MAX>` still
  absent at the end) because allocation never writes `inode:` records, so it could not fail.
- **`#![forbid(unsafe_code)]`:** no new crate.

## Follow-ups (not in this patch)

- Stale pointers to the old `alloc_inode` location in `crates/metadata-fdb/src/lib.rs:199`,
  `crates/metadata-fdb/tests/timeout.rs:30` and
  `crates/metadata-fault-conformance/src/lib.rs:461`.
- #1249: the range precondition that would close the obligation window.
- The deferred slow-store and stray-record seed findings above.
