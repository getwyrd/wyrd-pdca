# Build notes — issue 1247 (child 3 of #687), iteration 5: a counter repair is attributed even when its writer is dropped, and the give-up re-read is pinned by a test

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). It matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff HEAD` of the cycle worktree, with the two new files added
  intent-to-add. `git diff --check HEAD` is clean, and `git apply --check -R patch.diff` passes
  on the worktree.
- Line numbers below are on the patched tree unless marked "base".
- Starting point: the iteration-4 patch (`iteration-v4/patch.diff`), applied clean to `c0912b2`,
  then changed as described next. Everything else from iteration 4 is unchanged and summarised
  further down.

## What iteration 5 changes, and why

The carry-forward named two findings. Both are about the audit event that names unparsable
counter bytes (`wyrd.metadata.recovery.audit`, action `unreadable-next-inode-counter`).

### 1. A replacement in flight when the writer is dropped is still attributed (the blocking one)

**The defect.** In iteration 4, `allocate` and `seed_floor` awaited the replacing commit and only
then told the witness about it (`witness.resolved(current, next, &outcome)`). `DamageWitness` had
no `Drop`. So if the future was dropped while that commit was in flight (a client hanging up on
a PUT drops the allocation), the replacement could land and the damaged bytes vanish with no
audit event. T4, the code review, the security review and the adversary all reported it; the
adversary and the T4 probe reproduced it for both the allocator and the seed.

**The fix** (`crates/core/src/inode_alloc.rs`):

- The witness now learns about a replacement **before** its commit starts:
  `witness.replacing(current, next)` (`:231` in `allocate`, `:374` in `seed_floor`, body at
  `:476-485`). From then on the unparsable bytes are held in `DamageWitness::unresolved`
  (`:453`).
- `resolved(&outcome)` (`:487-498`) takes the held value out and attributes it on `Committed`
  (`replaced-by-this-…`) or on an error (`outcome-unknown`). On `Conflict` it stays held, as the
  old `pending` did, for the next read (`observe`, `:464-474`) or the give-up re-read (`settle`,
  `:500-517`) to decide.
- **`impl Drop for DamageWitness`** (`:547-556`) attributes anything still held as
  `outcome-unknown`. Every normal report `take()`s the value first, so a writer that finishes
  never reports twice.
- `settle` keeps the value held **across** its re-read (it clones the bytes to compare, and only
  `take()`s after the read returns), so a writer dropped mid-re-read reports too.
- With `Drop` covering every way out, the old explicit `abandon()` calls on the error paths and
  the spent-budget give-up were removed. The error paths are now plain `?` (`:210`, `:215`,
  `:367`), and the give-up is `if !spent(..) { witness.settle(meta).await?; }` (`:254-256`).
  Same outcome strings on the same paths as before; the comments at `:201-203`, `:251-253`
  and `:363-364` say where the report now comes from.
- Doc updates: the `DamageWitness` doc gains a "Cancellation-safe" paragraph (`:444-448`), and
  `COUNTER_OUTCOME_UNKNOWN`'s doc lists the store-error and dropped cases (`:411-413`).

Size of the production change: `inode_alloc.rs` is +74/-73 lines against iteration 4. It is a
restructure of the witness, not new logic on the id path. Nothing that decides which id is
handed out, or when, changed.

**Alternative considered and not taken:** keep `abandon()` explicit and add `Drop` only as a
backstop. That keeps two mechanisms that must agree (an explicit call that must `take()`, plus a
`Drop` that must not double-report), for no behaviour difference. One mechanism is easier to
check. The cost of the chosen form is that the spent-budget path's `outcome-unknown` is no
longer spelled out at the call site; the comment at `:251-253` says so.

### 2. The give-up re-read's result is now pinned by a test (adversary finding)

**The gap.** `settle` re-reads the counter and picks `left-in-place` (bytes still there) or
`superseded-by-a-concurrent-writer` (gone). The adversary's mutant, which does the read but
ignores the result, passed every test: the existing legs only ever reached `settle` with the
bytes still there.

**New fault** `Fault::ConflictUnderAPeer` (`crates/server/tests/inode_allocator_safety.rs:537-541`,
handled at `:633-643`): every conditional commit that puts the counter answers `Conflict`, but
first a peer writes fresh unparsable bytes over the counter (`torn-0001`, `torn-0002`, …;
`torn()` at `:544-548`). The wrapper records the bytes each lost commit required
(`lost_under`). So every compare-and-set loses to a writer that replaced exactly the bytes it
required, **the last one included**. The earlier values are settled by the next attempt's read
(`observe`); the last one can only be settled by the give-up re-read.

Why every commit and not "the 8th": the adversary's probe made the peer write on the seed's 8th
(last) commit. That needs the test to know `SEED_ATTEMPTS` (private) and, for the allocator, how
many commits fit in the budget. Writing on every commit puts the last lost value through
`settle` whatever the count is.

**New legs:**

- `the_seed_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded` (`:1107-1126`), over
  `seed_next_inode_floor`.
- `an_allocation_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded`
  (`:1132-1159`), over `alloc_inode`, on paused tokio time like iteration 4's give-up leg, so it
  always gives up with budget left and takes the re-read branch. It also asserts the allocation
  gave up on the budget and in less than the budget.

Both share `assert_each_lost_value_is_superseded` (`:1043-1100`), which asserts:

1. more than one compare-and-set was made;
2. the last counter call is a `Get` that returned the bytes now stored (the re-read happened);
3. those bytes are not the ones the writer last tried to replace (the peer's write landed);
4. every value the writer tried to replace is named in the audit **exactly once**;
5. the peer's final bytes, which the writer never tried to replace, are not attributed;
6. the number of events equals the number of values tried, and every one is `superseded`;
7. there is no `left-in-place` and no `outcome-unknown`.

### 3. New legs for the dropped writer

**New fault** `Fault::LandThenHold(bytes)` (`:534-536`, handled at `:644-653`): a batch that
replaces these exact bytes is applied to redb, recorded, `held` is set, and then the reply never
comes (`std::future::pending`).

- `a_replacement_in_flight_when_the_allocation_is_dropped_is_still_attributed` (`:831-848`)
- `a_replacement_in_flight_when_the_seed_is_dropped_is_still_attributed` (`:854-871`)

Each runs on paused time and wraps the writer in `tokio::time::timeout(HANG_UP, …)` (200 ms,
`:55`), standing in for a client that hangs up. The timeout is the only timer, so paused time
jumps to it as soon as the writer is parked in the held commit, and the future is dropped there.
Shared assertions (`assert_dropped_mid_replacement`, `:787-823`): the timeout fired; the wrapper
was holding the commit when it did; the counter now parses (the replacement landed); exactly one
audit event; it names `not-a-number` and `outcome-unknown`; it does not claim
`replaced-by-this-…`.

### 4. One existing assertion tightened

`an_unparsable_counter_is_replaced_and_attributed` now also asserts exactly one audit event and
no `outcome-unknown` (`:725-729`). The finding asked for attribution on drop "without
duplicating normal completion events", and before this no test would fail if `Drop` reported a
replacement that `resolved` had already confirmed (mutant M6 below). Nothing was weakened.

## Mutants run against the fix

Each mutant was applied to `crates/core/src/inode_alloc.rs` only, then
`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`, then the fixed file
copied back from a scratch copy and checked with `cmp`. Failure lines are given on the final
test file (M1-M5 ran before the 5-line tightening at `:725-729` and reported 5 lines lower
numbers; same assertions).

| # | Mutant | Result |
|---|---|---|
| M1 | `Drop` does nothing | 15 pass, **both dropped-writer legs FAIL** at `:809` (0 events, expected 1) |
| M2 | `allocate` arms after the commit (iteration 4's order) | 16 pass, **allocator dropped-writer leg FAILS** at `:809` |
| M3 | `seed_floor` arms after the commit | 16 pass, **seed dropped-writer leg FAILS** at `:809` |
| M4 | the adversary's mutant: re-read result ignored (`… == Some(&held) \|\| true`) | 15 pass, **both peer legs FAIL** at `:1090` (one `superseded` short: the last value was reported `left-in-place`) |
| M5 | `settle` makes no re-read (the drop reports `outcome-unknown`) | 13 pass, **4 FAIL** on the last-call assertion (no re-read): both peer legs (`:1059`), iteration 4's allocator give-up leg (`:1022`) and the startup seed leg (`:919`) |
| M6 | `resolved` reports but keeps the value held, so `Drop` reports it again | 16 pass, **`an_unparsable_counter_is_replaced_and_attributed` FAILS** at `:725` (the tightened assertion) |

M4's first attempt (`Ok(_now) if true`) did not compile (`unused variable: held`, the workspace
denies warnings), so the run above uses `|| true`, which has the same effect. M6's first
attempt matched the same text in `settle` too; the table shows the rerun on `resolved` alone.

## RED on base (production reverted, test kept)

Method: everything in the diff except `crates/server/tests/inode_allocator_safety.rs` was saved
to a scratch file and reverted with `git apply -R` (this deletes `crates/core/src/inode_alloc.rs`
and restores the base `crates/core/src/lib.rs`, so the test compiles against the old public
API). Then `timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`.

Result: **16 failed, 1 passed** out of 17, exit 101, 20.03 s. Then the production diff was
re-applied, `git diff HEAD` was byte-identical to the saved full diff (`cmp`), and the test went
back to 17 passed.

| Leg | Test | Base result |
|---|---|---|
| A | `a_put_commits_after_the_counter_is_deleted` | FAIL `:199`: `b` answered `Conflict` |
| B | `a_put_commits_after_the_counter_is_lowered_to_a_live_id` | FAIL `:226`: `b` answered `Conflict` |
| C | `an_id_with_an_outstanding_retirement_is_not_handed_out` | FAIL `:154`: handed out an id durable state is keyed by |
| D | `a_counter_with_no_successor_starts_again_from_one` | FAIL: `attempt to add with overflow`, base `crates/server/src/cli/store.rs:99:56` |
| D | `the_last_ids_never_overflow_the_counter_without_a_stray_record` | FAIL: same overflow, base `store.rs:99:56` |
| E | `an_unparsable_counter_is_replaced_and_attributed` | FAIL `:152`: the allocation fails on the parse |
| E | `a_counter_replacement_with_an_unknown_result_is_still_attributed` | FAIL `:758`: no replacement attempted |
| E | `a_replacement_in_flight_when_the_allocation_is_dropped_is_still_attributed` (**new**) | FAIL `:797`: the allocation returned (a parse error) before any commit, so the timeout never fired |
| E | `a_replacement_in_flight_when_the_seed_is_dropped_is_still_attributed` (**new**) | FAIL `:809`: 0 audit events; the base seed attributed only after its commit answered |
| F | `the_startup_seed_is_bounded_under_perpetual_conflict` | FAIL `:505`: did not return within 20 s |
| F | `seed_next_inode_floor_is_bounded_under_perpetual_conflict` | FAIL `:505`: did not return within 20 s |
| F | `the_seed_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded` (**new**) | FAIL `:505`: did not return within 20 s (the base seed never gives up) |
| F | `an_allocation_that_gives_up_re_reads_before_reporting_bytes_left_in_place` | FAIL `:1003`: 0 commits |
| F | `an_allocation_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded` (**new**) | FAIL `:1054`: 0 compare-and-sets (fails on the parse) |
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:1358`: handed out an occupied id |
| G | `no_read_starts_after_the_budget` | FAIL `:1288`: a call started after the budget |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why it stays** (unchanged from iteration 4):
`no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` is green on base because the
base allocator checked its budget before each backoff (base `store.rs:109`; the brief cites
`:107`). It had no walk and no progress write, so with zero read delay it never started a commit
late. The brief expects this ("may be green on the base"). It stays because it guards the moved
allocator, whose walk and progress writes add commits that could start late.

## RED on iteration 4's production code (this iteration's own red)

The same test file over iteration 4's production code (`git apply --exclude=<test file>
iteration-v4/patch.diff` on the base): **2 failed, 15 passed**. The two failures are exactly the
dropped-writer legs, both at `:809` with 0 audit events, which reproduces the blocking finding.
The two peer legs pass on iteration 4's code. That is expected: iteration 4 did the re-read
correctly, and the finding was that no test would notice if it stopped. M4 and M5 above show
that the new legs now do.

## GREEN with the fix

`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`: **17 passed**, 0.09 s.
The five paused-time legs (the four new ones plus iteration 4's give-up leg) run 15 times in a
row: 15/15 passed.

## Refutation questions

- **(a) Genuine red?** Yes.
  - With all production code reverted to base, 16 of 17 fail on the assertions in the table.
    The one pass is explained above.
  - Against iteration 4's production code, the two dropped-writer legs fail with 0 events: the
    finding's own defect.
  - Each new leg also fails against a targeted mutant of the fix (M1-M6), so they pin the
    specific mechanisms (arming before the commit, `Drop`, the re-read's comparison, no double
    report), not only "some allocator exists".
- **(b) Production path?** Yes. The legs call the production `cli::alloc_inode` and
  `cli::seed_next_inode_floor`, which delegate to `wyrd_core::inode_alloc::{allocate,
  seed_floor}` (the allocator with the production `AllocClock` on tokio time,
  `crates/server/src/lib.rs`). The store is real redb on disk. `Faulty` forwards every read to
  it and injects only the commit fault each leg needs. The audit is captured from the
  production `wyrd_server::logging::dispatch`. The future is dropped by tokio's own `timeout`,
  the same drop a cancelled request causes.
- **(c) Fixture includes the fault?** Yes. For the dropped writer, the replacement really lands
  in redb (the leg asserts the counter parses afterwards) and the future is really dropped while
  the commit is parked (the leg asserts `held`). For the re-read, the peer's write really lands
  before every lost compare-and-set (the leg asserts the final stored bytes differ from the last
  value tried, and that every value tried was replaced). Paused time removes only the timing
  race, not the fault.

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

**Re-run this iteration:** iteration 5 changes code the simulator compiles (`DamageWitness`
and its `Drop`), so I ran `cargo xtask dst` (the `--cfg madsim` clippy leg and the 50-seed test
sweep) on the final tree: EXIT 0, both allocator DST tests pass (details in "Checks run on the
final tree").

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

## The rest of the change (iterations 1-4, unchanged)

- **New core module** `crates/core/src/inode_alloc.rs`, the one owner of every write of
  `meta:next_inode`:
  - `allocate` (`:196`) reads the counter and walks to the first free id. It commits one batch
    with three parts: compare-and-set on the exact counter bytes read (`guarded`), 
    `require_absent(inode_key(id))`, and the counter set to `id + 1`.
  - `is_free`: no `inode:` record and an empty `retire:bytes:g:<id>:` range, with
    `// … — deferred: #1249` at the range read.
  - Resets: `start_of` (`NO_SUCCESSOR => FIRST_ID`) and `after` (`next < NO_SUCCESSOR`). Ids
    `0` and `u64::MAX` are never handed out, and the walk wraps back to 1 (decision 3).
  - The budget is checked before every store call, read or commit (`spent`), so an allocation
    returns no later than the budget plus one store call. A commit in flight runs to the
    backend's own deadline (decision 4).
  - Unparsable bytes are replaced under compare-and-set and attributed on
    `wyrd.metadata.recovery.audit` (`DamageWitness`, now cancellation-safe).
  - `seed_floor`: at most `SEED_ATTEMPTS` = 8 compare-and-sets. A floor of `u64::MAX` is read
    as 1.
  - `AllocRuntime`, shaped like `CreateRuntime`.
  - Two core unit tests for `start_of` and `after`.
- **Other core edits:** `pub mod inode_alloc` (`crates/core/src/lib.rs`);
  `retire_generation_range` (`crates/core/src/multipart/keys.rs`); the `ops.rs` paragraph
  rewritten per decision 3, which discharges `deferred: getwyrd/wyrd#687` there.
- **Server edits:** delegates with unchanged signatures (`crates/server/src/cli/store.rs`),
  discharging the base markers at `store.rs:170`, `:238`; `AllocClock` on tokio time
  (`crates/server/src/lib.rs`); `recover`, the gateway PUT and multipart Complete
  (`crates/server/src/multipart.rs`) call core directly, discharging the base `lib.rs:228`
  marker.
- **Docs:** the allocator paragraph of
  `docs/design/architecture/m4-first-deployment-blueprint.md:236-255` (unchanged this
  iteration: it does not describe the audit event, and the change adds no port, API, RPC, CLI
  flag or persisted field).
- **STOP rule:** no new persisted key or record kind, no write phase reordered. Iteration 5 adds
  no store writes; it only moves when the witness learns about a write.

## Checks run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy -p wyrd-server -p wyrd-core --all-targets -- -D warnings` | clean |
| `cargo test -p wyrd-server --test inode_allocator_safety` | **17 passed** |
| the five paused-time legs, 15 runs in a row | 15/15 passed |
| `cargo test -p wyrd-core --lib inode_alloc` | 2 passed |
| `cargo test -p wyrd-server --lib` | 87 passed |
| `gateway_recover_totality`, `backend_selection`, `gateway_multi_writer`, `gateway_lease_expiry`, `s3_http_wire`, `s3_bucket_delete`, `s3_multipart_complete` | all pass (4 + 3 + 2 + 1 + 19 + 30 + 16) |
| `cargo xtask dst` (madsim clippy + 50-seed sweep) | **EXIT 0**: clippy clean; every DST target passed, including `concurrency.rs` 10/10 with both allocator legs (`the_allocator_race_reissues_ids_and_counts_unknown_creates`, `the_allocator_hands_out_only_free_ids_under_a_damaged_counter`) |
| `typos` over the touched files | clean |
| `gitleaks stdin` over `patch.diff` (the target's pre-commit secret hook) | no leaks |
| `git diff --check HEAD` | clean |

Not run: the full `cargo xtask ci` (Check's C4-ci runs it). I did not run
`engine/scripts/run-verify.sh` itself, because it registers a worktree and a branch in the
shared wyrd repo, outside the roots I may write to. My red and green runs use the same split it
uses (revert everything but the added test, run that one test target) under a `timeout`. The
docs linter and site renderer were not re-run: no doc file changed this iteration (the
architecture doc is byte-identical to iteration 4's, where both passed).

## Review findings left for the human (deferred-findings.json)

Not build work, and I did not act on them. Two bear on this area, unchanged from iteration 4:

- **A slow but healthy store fails every new-key write** above about 667 ms per read. This
  follows from decision (4) and the walk making three reads before its first commit.
- **A stray `inode:<u64::MAX>` turns the startup seed off**, so after a restart the walk climbs
  from 1 past every live object.

## Size

`patch.diff` is **162,340 bytes across 15 files** (iteration 4: 149,368). Production code and
docs are about 66 KB (iteration 4: 64.6 KB); the rest is tests. The sizing record's caps (150
KB, 15 files) count the production part, which is under. The brief's 90 KB aim counts
everything, and the patch is over it. Iteration 5 adds about 13 KB, nearly all of it the four
new legs, their two faults and two shared assertion helpers (+254 test lines); the production
change is +74/-73 lines.

## External dependencies

`typos` is installed and ran. The docs renderer was not needed this iteration (no doc change).
No NEEDS-HUMAN.

## Rubric self-review (on the iteration-5 delta)

- **One clock per lifecycle:** no new clock read in production. The new legs use tokio's paused
  clock for both the allocator's budget (`AllocClock`) and the hang-up timeout, one source.
- **Await discipline:** no new production await. The test's held commit (`std::future::pending`)
  is always under `tokio::time::timeout`, and the whole job under `within`'s 20 s deadline.
- **Absent or unsupported entries / test fidelity:** the attribution is now explicit on every way
  out, including cancellation, rather than silently skipped. The legs assert exact counts, exact
  outcome strings and the exact last store call, so a missing, wrong or doubled report fails
  them (M1-M6). Count checks guard against vacuous runs; each sits beside an assertion on the
  property itself.
- **Docs currency:** no port, API operation, RPC, CLI flag or persisted field changes. The audit
  event's fields are unchanged; only when it fires changed.
- **`#![forbid(unsafe_code)]`:** no new crate.

## Follow-ups (not in this patch)

- `crates/custodian/src/gc.rs:908-909` (and the test doc at
  `crates/custodian/tests/gc_mark_sweep.rs:1267`) says "a token is never reused". With this
  allocator a re-issued id starts again at version 1, so `g:<id>:1` can come back after the old
  obligation has drained. The adversary rated the effect safe (a delay only). I left it alone
  because it is in a crate outside the brief's expected gate file set (`crates/core`,
  `crates/server`, `crates/dst`); it fits #1249.
- Stale pointers to the old `alloc_inode` location in `crates/metadata-fdb/src/lib.rs:199`,
  `crates/metadata-fdb/tests/timeout.rs:30` and
  `crates/metadata-fault-conformance/src/lib.rs:461`.
- #1249: the range precondition that would close the obligation window.
- The deferred slow-store and stray-record seed findings above.
