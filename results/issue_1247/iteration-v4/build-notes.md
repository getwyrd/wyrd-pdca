# Build notes — issue 1247 (child 3 of #687), iteration 4: the allocator's give-up re-read is tested, and the doc no longer overclaims

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). It matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff HEAD` of the cycle worktree, with the two new files added
  intent-to-add. `git diff --check HEAD` is clean.
- Line numbers below are on the patched tree unless marked "base".
- Starting point: the iteration-3 patch (`iteration-v3/patch.diff`), applied clean to
  `c0912b2`, then changed as described in the next section. Nothing else from iteration 3
  changed; it is summarised further down.

## What iteration 4 changes, and why

The carry-forward named two findings, both from the adversary. The code was right in both. One
was a doc sentence that said more than the code does; the other was a branch no test could
fail on. So iteration 4 changes **no production logic**: one doc paragraph, one module-doc
paragraph, and one new test leg.

### 1. The architecture doc no longer says a lowered counter never causes a `Conflict`

`docs/design/architecture/m4-first-deployment-blueprint.md:239-244`. It said an absent, lowered
or unparsable counter "no longer turns a new-key write into a `Conflict`". The adversary showed
a case where it still does, through the production path: writer W1 is handed id 1 and is still
streaming; the counter is lowered to 1; W2 walks to 1, finds nothing keyed by it, claims it and
commits; W1's create then answers `Conflict`. The brief accepts this outcome ("two writers
handed the same id cannot both commit"), so the doc was the thing to fix.

The paragraph now says: a damaged counter no longer fails a new-key write over an id **already
committed**; it cannot see an id handed out but not yet created when the counter was lowered;
that id can be handed out again, and one of the two creates answers `Conflict` (the create's
`require_absent` keeps them from both committing).

I also added the same point to the module docs' "Resets" section
(`crates/core/src/inode_alloc.rs:43-50`), because that section listed what a reset re-examines
(ids freed by `unlink`) and was silent on in-flight ids. I reflowed the rest of that paragraph
to the 100-column width; the words after the insert are unchanged. I grepped the whole patch
for other "no longer … `Conflict`" claims (`git diff -U0 | grep Conflict`): the architecture
doc was the only one.

### 2. A test for the allocator's own give-up branch

The finding: when an allocation loses every compare-and-set over unparsable bytes and gives up
with budget left, it calls `witness.settle(meta)` (`crates/core/src/inode_alloc.rs:264`, body
at `:501-519`), which re-reads the counter and only then reports `left-in-place`. Leg (F) tests
that rule on the **seed's** path (`:394`) only. The adversary showed two mutants of the
allocator's branch that passed every test:

- replace the re-read with `abandon()`;
- report `left-in-place` with no re-read (the round-1 defect, moved to the allocator).

**New leg:** `an_allocation_that_gives_up_re_reads_before_reporting_bytes_left_in_place`
(`crates/server/tests/inode_allocator_safety.rs:838-901`). It runs the production
`cli::alloc_inode` over the existing `Faulty` wrapper (real redb on disk, every conditional
commit answers `Conflict`) with the counter set to `not-a-number`, and asserts:

1. more than one counter commit was made (the allocation really tried to claim over the bytes);
2. the allocation returns the budget error ("could not allocate an inode"), not a parse error;
3. it returned in less than the 2 s budget, so the re-read was a call it was still allowed to
   start (this is what makes `settle`, not `abandon`, the branch under test);
4. the counter bytes are unchanged;
5. the **last counter call is a `Get` that found the bytes**;
6. the audit says `left-in-place`, never `outcome-unknown`, and attributes the value **once**.

**Why paused time.** The give-up branch picks `settle` or `abandon` based on whether the budget
is spent at the moment it gives up (`inode_alloc.rs:261-265`). On real time that is a race: a
`wait(backoff)` can end within a millisecond of the deadline, and then a redb read crosses it
and the branch flips to `abandon`. I estimated a few percent flake rate on real time. On paused
tokio time the clock moves only while every task waits. The redb store does its work inline in
its async calls (no `spawn_blocking` in `crates/metadata-redb/src`), so store calls take zero
tokio time and the allocation decides only on its own backoffs. The give-up then always lands
on the backoff check (`inode_alloc.rs:253`) with budget left. I ran the leg 15 times in a row:
15 passes.

To get the audit capture and paused time together, `within` now delegates to a new
`captured(paused, job)` (`inode_allocator_safety.rs:476-508`), which builds the same
current-thread runtime with `.start_paused(paused)` (`:492`). `within` passes `false`, so every
existing leg runs exactly as before. `within_paused` (`:468-474`) passes `true`. `start_paused`
needs tokio's `test-util` feature, which `wyrd-server`'s dev-dependencies already enable
(`crates/server/Cargo.toml:127`).

### The two mutants against the new leg

Each applied to `crates/core/src/inode_alloc.rs:264` only, then
`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`, then the fixed file
copied back from a scratch copy and checked with `cmp`.

| Mutant | Result |
|---|---|
| 1. `witness.settle(meta).await?` → `witness.abandon()` | 12 pass, **new leg FAILS** at `:882`: the last counter call is a `Commit`, not a `Get` |
| 2. report `left-in-place` with no re-read (`if let Some((bytes, wrote)) = witness.pending.take() { witness.attribute(&bytes, wrote, COUNTER_LEFT_IN_PLACE); }`) | 12 pass, **new leg FAILS** at `:882`: same assertion |

Mutant 1 would also fail the audit assertion (`outcome-unknown` instead of `left-in-place`),
but the last-call assertion comes first.

## RED on base (production reverted, test kept)

Method: everything in the diff except `crates/server/tests/inode_allocator_safety.rs` was saved
to a scratch file and reverted with `git apply -R` (this deletes `crates/core/src/inode_alloc.rs`
and restores the base `crates/core/src/lib.rs`, so the test compiles against the old public
API). Then `timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`.

Result: **12 failed, 1 passed** out of 13, exit 101, 20.03 s. Then the production diff was
re-applied, `git diff HEAD` was byte-identical to `patch.diff` (`cmp`), and the test went back
to 13 passed.

| Leg | Test | Base result |
|---|---|---|
| A | `a_put_commits_after_the_counter_is_deleted` | FAIL `:194`: `b` answered `Conflict` |
| B | `a_put_commits_after_the_counter_is_lowered_to_a_live_id` | FAIL `:221`: `b` answered `Conflict` |
| C | `an_id_with_an_outstanding_retirement_is_not_handed_out` | FAIL `:149`: "handed out id 7, which durable state is keyed by" |
| D | `a_counter_with_no_successor_starts_again_from_one` | FAIL: `attempt to add with overflow` at base `crates/server/src/cli/store.rs:99:56` |
| D | `the_last_ids_never_overflow_the_counter_without_a_stray_record` | FAIL: `attempt to add with overflow` at base `store.rs:99:56` |
| E | `an_unparsable_counter_is_replaced_and_attributed` | FAIL `:147`: "invalid digit found in string" |
| E | `a_counter_replacement_with_an_unknown_result_is_still_attributed` | FAIL `:704`: no replacement attempted |
| F | `the_startup_seed_is_bounded_under_perpetual_conflict` | FAIL `:500`: "did not return within 20s" |
| F | `seed_next_inode_floor_is_bounded_under_perpetual_conflict` | FAIL `:500`: "did not return within 20s" |
| F | `an_allocation_that_gives_up_re_reads_before_reporting_bytes_left_in_place` (**new**) | FAIL `:863`: "got 0 commit(s)": the base fails on the parse before any claim |
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:1100`: "handed out occupied id 1" |
| G | `no_read_starts_after_the_budget` | FAIL `:1030`: `[(Counter, 0ns, 3s), (Commit, 3s, 6s)]`, a commit started 1 s after the budget |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why it stays.**
`no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` is green on base because
the base allocator checked its budget before each backoff (base `store.rs:109`; the brief cites
`:107`). It had no walk and no progress write, so with zero read delay it never started a
commit late. The brief expects this ("may be green on the base"). It stays because it guards
the moved allocator, whose walk and progress writes add commits that could start late.

## GREEN with the fix

`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`: **13 passed**, 0.09 s.

## Refutation questions

- **(a) Genuine red?** Yes.
  - With the production change reverted, 12 of 13 fail on the assertions in the table. The one
    that passes is explained above.
  - The new leg fails on base (no claim is ever made), and, more to the point for this
    iteration, it fails on each of the two mutants the adversary ran, with the fix otherwise in
    place. So it binds the re-read on the allocator's give-up path, not only the base's missing
    allocator.
- **(b) Production path?** Yes. The leg calls the production `cli::alloc_inode`, which delegates
  to `wyrd_core::inode_alloc::allocate` with the production `AllocClock` (tokio time,
  `crates/server/src/lib.rs:1408-1428`). The store is real redb on disk. `Faulty` forwards every
  read to it and only answers `Conflict` to conditional commits, which is the fault the branch
  needs. The audit is captured from the production `wyrd_server::logging::dispatch`.
- **(c) Fixture includes the fault?** Yes. The fault is "every claim loses over bytes nobody
  replaces", and the fixture has exactly that: unparsable bytes on disk and a commit that always
  conflicts. Paused time does not remove the fault; it removes the timing race that would let
  the test sometimes take the other branch (`abandon`) instead.

## The rest of the change (iterations 1-3, unchanged)

- **New core module** `crates/core/src/inode_alloc.rs`, the one owner of every write of
  `meta:next_inode`:
  - `allocate` (`:196`) reads the counter and walks to the first free id. It commits one batch
    with three parts: compare-and-set on the exact counter bytes read (`guarded`, `:339`),
    `require_absent(inode_key(id))` (`:227`), and the counter set to `id + 1` (`:228`).
  - `is_free` (`:314`): no `inode:` record and an empty `retire:bytes:g:<id>:` range, with
    `// … — deferred: #1249` at the range read (`:329-331`).
  - Resets: `start_of` (`NO_SUCCESSOR => FIRST_ID`, `:166`) and `after`
    (`next < NO_SUCCESSOR`, `:176`). Ids `0` and `u64::MAX` are never handed out, and the walk
    wraps back to 1 (decision 3).
  - The budget is checked before every store call, read or commit (`spent`, `:274`; used at
    `:204`, `:236`, `:261`, `:320`, `:326`), so an allocation returns no later than the budget
    plus one store call. A commit in flight runs to the backend's own deadline (decision 4).
  - Unparsable bytes are replaced under compare-and-set and attributed on
    `wyrd.metadata.recovery.audit` (`DamageWitness`). An error from the replacing commit is
    reported as `outcome-unknown`. `left-in-place` is reported only after a re-read (`settle`),
    on both the seed's and (now tested) the allocator's give-up path.
  - `seed_floor` (`:366`): at most `SEED_ATTEMPTS` = 8 compare-and-sets (`:107`). A floor of
    `u64::MAX` is read as 1 (`:367-371`).
  - `AllocRuntime` (`:116`), shaped like `CreateRuntime`.
  - Two core unit tests for `start_of` and `after` (`:557-591`).
- **Other core edits:** `pub mod inode_alloc` (`crates/core/src/lib.rs:12`);
  `retire_generation_range` (`crates/core/src/multipart/keys.rs`); the `ops.rs` paragraph
  rewritten per decision 3 (`crates/core/src/metadata/ops.rs:758-764`), which discharges
  `deferred: getwyrd/wyrd#687` there.
- **Server edits:** delegates with unchanged signatures (`crates/server/src/cli/store.rs`),
  discharging the base markers at `store.rs:170`, `:238`; `AllocClock` on tokio time
  (`crates/server/src/lib.rs:1408-1428`); `recover`, the gateway PUT (`lib.rs:404`) and
  multipart Complete (`crates/server/src/multipart.rs`) call core directly, discharging the
  base `lib.rs:228` marker.
- **Docs:** the allocator paragraph of
  `docs/design/architecture/m4-first-deployment-blueprint.md:236-255`.
- **STOP rule:** no new persisted key or record kind, no write phase reordered. Iteration 4 adds
  no store writes at all.

## DST leg: `crates/dst/tests/concurrency.rs` (appended, unchanged since iteration 2)

Three writers race allocate-then-create through core's allocator over `SimFdbMetadataStore`
with `CommitUnknownResult` fidelity; with a writer in flight, the counter is deleted, lowered to
that writer's id, or made unparsable. Every seed asserts: no id handed out while durable state
keyed by it existed; no call starts after its allocation's budget; every allocation returns
within the budget plus `IA_CALL_BOUND_MS`; acknowledged creates read back intact and lost
creates leave no dirent. Non-vacuity on every seed: the damage landed, a stale offer was seen, a
commit and a read straddled the budget.

**Demonstrated red (from iteration 2):** with retirement obligations ignored in `is_free`, both
allocator DST tests fail at `concurrency.rs:1143`, "id 2 was handed out while durable state
keyed by it existed", seed `MADSIM_TEST_SEED=1797767860649024142`. With iteration 1's allocator
(no budget check before reads), both fail at `:1121`, "a Read started 2.532000553s after its
allocation began, past the 2000 ms budget".

**Not re-run this iteration.** Iteration 4 changes only doc comments in
`crates/core/src/inode_alloc.rs` (no code the simulator compiles differently) and server test
code the DST crate does not build. Iteration 3's `cargo xtask dst` was EXIT 0 with both
allocator DST tests passing, and Check's C4-ci runs `cargo xtask dst` again.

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

## Checks run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy -p wyrd-server -p wyrd-core --all-targets -- -D warnings` | clean |
| `cargo test -p wyrd-server --test inode_allocator_safety` | **13 passed** |
| the new leg alone, 15 runs in a row | 15 passed |
| `cargo test -p wyrd-core --lib inode_alloc` | 2 passed |
| `gateway_recover_totality`, `backend_selection`, `gateway_multi_writer`, `gateway_lease_expiry`, `s3_http_wire` | all pass (19 + 4 + 2 + 1 + 3) |
| `typos` over the three files touched this iteration | clean |
| `docs/publishing/tools/lint_docs.py` | OK |
| `render_site.py --check --out $PDCA_SCRATCH/…` | 100 pages, link audit OK |
| `gitleaks stdin` over `patch.diff` (the target's pre-commit secret hook) | no leaks |

Not run this iteration: the full `cargo xtask ci` and `cargo xtask dst` (Check's C4-ci runs
both; this iteration changes no compiled production code). I did not run
`engine/scripts/run-verify.sh` itself, because it registers a worktree and a branch in the
shared wyrd repo, outside the roots I may write to. My red and green runs use the same split it
uses (revert everything but the added test, run that one test target) under a `timeout`.

## Review findings left for the human (deferred-findings.json)

Not build work, and I did not act on them. Two bear on this area, unchanged from iteration 3:

- **A slow but healthy store fails every new-key write** above about 667 ms per read. This
  follows from decision (4) and the walk making three reads before its first commit.
- **A stray `inode:<u64::MAX>` turns the startup seed off**, so after a restart the walk climbs
  from 1 past every live object.

The adversary's iteration-3 "not refutations" (a progress write answering
`CommitUnknownResult` fails the whole allocation; the seed's floor of 1 under a stray record)
are left as they are: the adversary did not file them, and both are covered by the brief's
decisions.

## Size

`patch.diff` is **149,368 bytes across 15 files** (iteration 3: 145,149). About 64 KB of that is
production code and docs; the rest is tests. The sizing record (`sizing.json`) counts its caps
(150 KB, 15 files) on the production part, which is well under. The brief's 90 KB aim counts
everything, and the patch is over it. Iteration 4 adds about 4.2 KB: about 3.6 KB for the new
leg and the `captured` helper, the rest for the two doc fixes.

## External dependencies

`typos` and the docs renderer's Python deps are installed, and both checks ran. No NEEDS-HUMAN.

## Rubric self-review (on the iteration-4 delta)

- **One clock per lifecycle:** no new clock read in production. The new leg measures with
  `tokio::time::Instant` (the test file's import), the same source `AllocClock` reads, so the
  `took < BUDGET` check and the allocator's deadline share one clock.
- **Docs currency:** no port, API, RPC, CLI flag or persisted field changes. The architecture
  doc's overclaim is corrected in the same patch, and the module docs say the same thing.
- **Absent or unsupported entries / test fidelity:** the leg asserts the exact last counter
  call, the exact outcome string, and exactly one attribution, so a wrong `outcome` or a
  missing re-read fails it (shown by both mutants). Its one count check (`commits > 1`) guards
  against a vacuous run, not the property.
- **Await discipline:** the leg runs under `within`'s 20 s harness deadline, like the other
  audit legs.
- **`#![forbid(unsafe_code)]`:** no new crate.

## Follow-ups (not in this patch)

- Stale pointers to the old `alloc_inode` location in `crates/metadata-fdb/src/lib.rs:199`,
  `crates/metadata-fdb/tests/timeout.rs:30` and
  `crates/metadata-fault-conformance/src/lib.rs:461`.
- #1249: the range precondition that would close the obligation window.
- The deferred slow-store and stray-record seed findings above.
