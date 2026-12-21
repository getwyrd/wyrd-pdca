# Build notes — issue 1247 (child 3 of #687), iteration 6: the DST leg now runs progress writes on every seed

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). It matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff HEAD` of the cycle worktree, with the two new files added
  intent-to-add. `git diff --check HEAD` is clean, and `git apply --check -R patch.diff` passes
  on the worktree.
- Starting point: the iteration-5 patch (`iteration-v5/patch.diff`), applied clean to
  `c0912b2`. **Only one file changed this iteration: `crates/dst/tests/concurrency.rs`.** I
  checked this file by file against iteration 5's diff (ignoring `index` lines). Every
  production file, the docs and the binding test file are byte-identical to iteration 5.
- Line numbers below are on the patched tree.

## The finding this iteration answers

Round 5's adversary: **the DST leg never started a progress write**, so the progress write had
no seeded Tier-0 coverage. The progress write is new in this patch, contended (a
compare-and-set on the shared counter) and destructive (it can replace unparsable bytes). Their
probe put `panic!` before the progress commit (`crates/core/src/inode_alloc.rs:227-232`, the
`claim == None` path), and both allocator DST legs still passed. The cause: DST walks covered a
handful of ids at ≤ 8 ms per call. So no walk reached `walk_until` (half the remaining budget,
`inode_alloc.rs:214`), and the only call long enough was the 2.5 s stall, which also spends the
budget. The adversary found the behaviour itself correct, so this was a gap in coverage, not a
bug. The fix they asked for: a seed-chosen phase in which a walk passes `walk_until` with budget
left, and an assertion of at least one progress commit per sweep, ideally one that the ambiguity
nemesis strikes.

The other carry-forward item, **T2 Shape** ("Accept the 162,340-byte, 15-file patch against
the brief's under-90 KB aim"), asks the human to accept the size. I did not act on it. This
iteration adds about 7 KB, all of it test code in the DST leg (see Size).

## What changed (all in `crates/dst/tests/concurrency.rs`)

### 1. A long run of obligated ids where the race begins

- **Fixture** (`:1398-1405`): ids `IA_RUN_FROM` (5) up to `run_end` each get an outstanding
  `retire:bytes:g:<id>:1` and no record. One batch, written before the fixture allocations. The
  run's length is seed-chosen: `IA_RUN_MIN` (512) plus `(seed >> 8) % (IA_RUN_SPREAD + 1)`, so
  512–576 ids (`:833-841`). The fixture's two allocations still take ids 1 and 3 (ids 2 and 4
  were already obligated), so they leave the counter at `4`. Every writer's first walk crosses
  id 4 and then the whole run.
- **Why 512 makes every first walk write its progress (a structural argument, not a statistical
  one).** A walk's time window is half the remaining budget, so it is under 1000 ms
  (`inode_alloc.rs:214`). Each obligated id costs two reads: the `inode:` get, then the
  obligation scan (`inode_alloc.rs:314`, `:323-325`). Each read takes at least the model's 1 ms
  network hop (`crates/dst/tests/support/mod.rs:190-192`) plus 0–8 ms of jitter. So a walk
  passes at most 500 ids before `walk_until`, and a walk that starts at or below the run always
  stops inside it. It then returns `Walk::Passed` with about half the budget left, so the
  progress commit starts (`inode_alloc.rs:222`, `:227-232`). No other commit can come first:
  the damage task waits for an allocation to return, and creates need an allocation too. So the
  **first commit of every seed's race is a progress write**, and the nemesis armed for the first
  `IA_AMBIGUOUS` commits strikes it. That makes the per-seed assertion below safe under CI's
  clock-derived seeds (madsim picks the seed from `SystemTime` when `MADSIM_TEST_SEED` is
  unset, `madsim-0.2.34/src/sim/runtime/builder.rs:65-73`).
- **After the damage**: a Delete or Unparsable damage resets the walk to 1 (`start_of`,
  `inode_alloc.rs:162-170`), so writers cross the run again. This time the progress writes race
  on a damaged counter. With Unparsable damage, the first progress write replaces the torn bytes
  (the destructive path, with `DamageWitness` on the `claim == None` branch).

### 2. The view classifies and judges progress writes

- `AllocView::commit` (`:1182`, `:1192-1194`): an allocator commit that claims no id
  (`claimed.is_empty()`) is a progress write. `ia_progress_write` (`:1126-1141`) takes the
  counter bytes its compare-and-set pins and the value it writes. It **fails the run** if a
  progress write carries no compare-and-set on the counter (`:1131`) or puts a value that is
  not a number.
- `progressed` (`:1079-1115`) runs in the same poll the commit returns in. For a committed
  progress write it asserts:
  - the counter moved **forward** from where the walk started (`:1088-1091`). The start is
    worked out from the pinned bytes with the allocator's resets: absent, unparsable, 0 and
    `u64::MAX` start at 1;
  - **every id it moved past is occupied** in the store as that commit left it (`:1092-1097`).
    Nothing in this leg frees an id (there are no unlinks and no custodian), so an id the walk
    saw occupied is still occupied there.
- It also tallies by outcome (`Progress`, `:919-929`): `lost` (Conflict), `struck`
  (`CommitUnknownResult`), `committed_after_damage`, and `replaced_unparsable` (committed over
  bytes that do not parse). Any other error is left to `ia_allocate`, which panics on it
  (`:1109-1110`).
- `occupied` (`:1066-1072`) also replaces the inline check `ia_allocate` used for hand-outs
  (`:1224`). Same logic, one copy.

### 3. Assertions

- **Per seed** (`ia_race`, `:1497-1502`): `progress.struck > 0`. At least one progress write met
  the ambiguity nemesis. This follows from the argument above, and it also implies that a
  progress write started.
- **Per sweep** (24 fixed seeds, `the_allocator_race_reissues_ids_and_counts_unknown_creates`,
  `:1542-1553`): a progress write lost its compare-and-set to a concurrent writer; one committed
  after the damage; one replaced unparsable bytes. These are per sweep, not per seed, because
  they depend on the schedule. A Lower damage, for example, does not reset below the run, so
  its seeds commit no progress write after the damage.
- Doc updates: the module doc (`:46-49`), `IA_RUN_FROM`/`IA_RUN_MIN` (`:829-841`), and
  `IA_AMBIGUOUS` (`:860-865`, "the first of them on a progress write").

### What the sweep now sees (seeds 0–23, from a temporary `eprintln!` of the ledger, since removed)

| | every seed | Delete seeds (8) | Unparsable seeds (8) | Lower seeds (8) |
|---|---|---|---|---|
| progress writes struck by the nemesis | 6 | 6 | 6 | 6 |
| progress writes that lost the compare-and-set | 10–32 (sum 506) | | | |
| progress writes committed after the damage | | 21–32 | 17–32 | 0 |
| progress writes that replaced unparsable bytes | | 0 | 1 each | 0 |

All six initial strikes landed on progress writes in every seed. Every earlier per-seed
property still holds: stale offers, straddling commits and reads, re-issues and landed unknown
creates.

### Alternatives considered

- **Slow reads instead of a long run** (the adversary's other suggestion). Rejected, for two
  reasons. First, a walk only passes `walk_until` if the ids at its start are occupied. Without a
  reset, a walk starts on a free id, and a Lower damage resets only to the in-flight id, with
  0–2 occupied ids above it. So slow reads would give progress writes only after a
  Delete/Unparsable reset. Second, whether a walk stops inside its window depends on the
  latency. With uniform reads of R ms the counter read ends at R and `walk_until` is
  1000 + R/2. With R = 700 a walk from 1 stops at 1400 ms and commits progress. With R = 700
  over a walk from 2 (an obligated id, two reads), the second read ends at 2100, past the
  deadline, so there is no progress write. The window would need tuning per damage kind, and the
  per-seed guarantee would be lost. The long run gives a progress write on every seed with no
  tuning, and a reset walks it again.
- **A run of live objects (records) instead of obligations.** That needs the run to be created
  through the write path: about 500 creates per seed, each an intent, fragments written to the
  on-disk `FsChunkStore`, and a commit. That is ~12,000 creates over the 24-seed sweep, versus
  one 512–576-put batch per seed here. Obligations are also what the leg already uses for ids 2
  and 4, and they cost a walk two reads per id, so the run can be shorter.
- **A per-sweep assertion only.** Rejected for the struck progress write, because that one is
  structural (above). Asserting it per seed catches a regression on any CI seed, not only the
  fixed 24.

## Demonstrated red for the DST leg (mutants of the core allocator)

The brief's Verification posture: the DST leg calls the core API this child adds, so it has no
pre-fix red. Its red is shown with temporary mutants. Each mutant edited
`crates/core/src/inode_alloc.rs` only. I then ran
`timeout 900 env RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test concurrency -- the_allocator`
(the same flag and seed count `cargo xtask dst` sets, `xtask/src/main.rs:1780-1816`, limited to
the two allocator legs) and copied the file back from a saved copy, checked with `cmp`. Failure
lines below are on the final file (the mutants ran before two comment-only edits, which moved
them by 1–2 lines).

| # | Mutant (in `inode_alloc.rs`) | Result |
|---|---|---|
| Ma | The adversary's probe: `panic!` before the commit when `claim.is_none()` (`:230`) | **both legs FAIL** at the mutant's panic, every seed. Before this iteration, both passed. |
| Mb | The walk gets the whole budget, not half (`:214`), so no progress write ever has budget left | **both FAIL** at `concurrency.rs:1267`: "no id was handed out in 64 allocations". Only progress writes can carry the counter across a 512-id run. |
| Mc | No `spent` check before a progress commit (`:227` only for claims) | **both FAIL** at `:1231`: "a Commit started 2.0000395s after its allocation began, past the 2000 ms budget". The stalled read lands inside a walk, and the progress commit then starts late. |
| Md | Progress write with no compare-and-set (`:222`, `guarded(&current)` → `WriteBatch::new()`) | **both FAIL** at `:1131`: "a progress write pins the counter bytes its walk started from" |
| Me | The brief's negation: the retirement-key refusal dropped (`:326`, `… \|\| true`) | **both FAIL** at `:1253`: "id 2 was handed out while durable state keyed by it existed" |
| Mf | The progress write skips one id (`:222`, `next` → `next + 1`) | **sweep FAILS** at `:1093`: "a progress write moved the counter from 516 to 518, past id 517, which no durable state is keyed by". The per-seed leg passed its 50 random seeds: the skip shows only when a progress write stops on the run's last id. |

Ma, Mb, Mc and Mf are only reachable because progress writes now run in DST. Mf is a bonus: it
wastes ids rather than breaking safety, and the forward-only/occupied-only assertion is what
catches it.

**Stress run of the per-seed assertion:** `MADSIM_TEST_NUM=2000` over
`the_allocator_hands_out_only_free_ids_under_a_damaged_counter`, with clock-derived seeds:
**passed**, 74.5 s.

## The binding test (`crates/server/tests/inode_allocator_safety.rs`), rerun on this tree

The file is unchanged from iteration 5, and so is the production code. I reran both legs anyway.

- **GREEN with the fix:** `timeout 1500 cargo test -p wyrd-server --test inode_allocator_safety`:
  **17 passed**, 0.09 s.
- **RED on base:** I saved the full diff, reverted everything except the test file with
  `git apply -R` (this deletes `crates/core/src/inode_alloc.rs` and restores base
  `crates/core/src/lib.rs`), and ran the same command: **16 failed, 1 passed**, exit 101,
  20.03 s. I then re-applied the change, and `git diff HEAD` was byte-identical to the saved diff
  (`cmp`).

| Leg | Test | Base result |
|---|---|---|
| A | `a_put_commits_after_the_counter_is_deleted` | FAIL `:199`: `b` answered `Conflict` |
| B | `a_put_commits_after_the_counter_is_lowered_to_a_live_id` | FAIL `:226`: `b` answered `Conflict` |
| C | `an_id_with_an_outstanding_retirement_is_not_handed_out` | FAIL `:154`: handed out id 7, which durable state is keyed by |
| D | `a_counter_with_no_successor_starts_again_from_one` | FAIL: `attempt to add with overflow`, base `crates/server/src/cli/store.rs:99:56` |
| D | `the_last_ids_never_overflow_the_counter_without_a_stray_record` | FAIL: same overflow |
| E | `an_unparsable_counter_is_replaced_and_attributed` | FAIL `:152`: the allocation fails on the parse |
| E | `a_counter_replacement_with_an_unknown_result_is_still_attributed` | FAIL `:758`: no replacement attempted |
| E | `a_replacement_in_flight_when_the_allocation_is_dropped_is_still_attributed` | FAIL `:797`: returned before any commit |
| E | `a_replacement_in_flight_when_the_seed_is_dropped_is_still_attributed` | FAIL `:809`: 0 audit events |
| F | `the_startup_seed_is_bounded_under_perpetual_conflict` | FAIL `:505`: did not return within 20 s |
| F | `seed_next_inode_floor_is_bounded_under_perpetual_conflict` | FAIL `:505`: same |
| F | `the_seed_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded` | FAIL `:505`: same |
| F | `an_allocation_that_gives_up_re_reads_before_reporting_bytes_left_in_place` | FAIL `:1003`: 0 commits |
| F | `an_allocation_reports_bytes_a_peer_replaced_before_its_re_read_as_superseded` | FAIL `:1054`: 0 compare-and-sets |
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:1358`: handed out occupied id 1 |
| G | `no_read_starts_after_the_budget` | FAIL `:1288`: a call started after the budget |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why it stays:** the base allocator checked its budget before
each backoff (base `store.rs:109`; the brief cites `:107`). It had no walk and no progress
write, so with zero read delay it never started a commit late. The brief expects this ("may be
green on the base"). The leg stays because it guards the moved allocator, whose walk and
progress writes add commits that could start late. This iteration's DST mutant Mc shows that
risk is real.

## Refutation questions

- **(a) Genuine red?** Yes.
  - Binding test: with all production code reverted, 16 of 17 fail on the assertions in the
    table above. The one pass is explained there.
  - DST leg: the adversary's own probe (Ma) now fails both legs on every seed, where before it
    passed. Mb–Mf are semantic mutants of the progress path and the retirement refusal, and each
    fails on a named assertion.
- **(b) Production path?** Yes. The binding test drives `cli::alloc_inode` and
  `cli::seed_next_inode_floor`, which delegate to `wyrd_core::inode_alloc::{allocate, seed_floor}`,
  over real redb on disk. The DST leg calls `wyrd_core::inode_alloc::allocate` itself, the same
  function the gateway calls. `AllocView` adds latency, stalls and observation, and forwards
  every call to the simulated FoundationDB store unchanged.
- **(c) Fixture includes the fault?** Yes. The run is real store state that the allocator must
  walk: 512–576 obligation keys the allocator reads through `scan_page`. Every seed's first
  progress write is actually struck by the nemesis (`struck` = 6 on all 24 sweep seeds, asserted
  > 0 per seed). The damage really lands, and with Delete/Unparsable the post-damage progress
  writes really race on the damaged counter (17–32 committed per seed). With Unparsable, one per
  seed really replaces the torn bytes.

## The rest of the change (iterations 1-5, unchanged this iteration)

- **New core module** `crates/core/src/inode_alloc.rs`, the one owner of every write of
  `meta:next_inode`:
  - `allocate` (`:196-261`) reads the counter and walks to the first free id. It commits one
    batch with three parts: compare-and-set on the exact counter bytes read (`guarded`,
    `:330-335`), `require_absent(inode_key(id))`, and the counter set to `id + 1`. A walk that
    reaches `walk_until` (`:214`) commits a progress write instead (`:222`, `:237`).
  - `is_free` (`:305-327`): no `inode:` record and an empty `retire:bytes:g:<id>:` range, with
    `// … — deferred: #1249` at the range read (`:320-322`).
  - Resets: `start_of` (`:162-170`, `NO_SUCCESSOR => FIRST_ID`) and `after` (`:174-179`,
    `next < NO_SUCCESSOR`). Ids `0` and `u64::MAX` are never handed out, and the walk wraps back
    to 1 (decision 3).
  - The budget is checked before every store call, read or commit (`spent`, `:265-267`). A
    commit in flight runs to the backend's own deadline (decision 4).
  - Unparsable bytes are replaced under compare-and-set and attributed on
    `wyrd.metadata.recovery.audit` (`DamageWitness`, `:449-556`). This is cancellation-safe
    through `Drop` (iteration 5).
  - `seed_floor` (`:357-393`): at most `SEED_ATTEMPTS` = 8 compare-and-sets. A floor of
    `u64::MAX` is read as 1.
  - `AllocRuntime` (`:116-122`), shaped like `CreateRuntime`. Two core unit tests (`:569-592`).
- **Other core edits:** `pub mod inode_alloc` (`crates/core/src/lib.rs`);
  `retire_generation_range` (`crates/core/src/multipart/keys.rs:710-718`); the `ops.rs`
  paragraph rewritten per decision 3, which discharges `deferred: getwyrd/wyrd#687` there.
- **Server edits:** delegates with unchanged signatures (`crates/server/src/cli/store.rs`),
  discharging the base markers at `store.rs:170` and `:238`; `AllocClock` on tokio time
  (`crates/server/src/lib.rs`); `recover`, the gateway PUT and multipart Complete
  (`crates/server/src/multipart.rs`) call core directly, discharging the base `lib.rs:228`
  marker.
- **Existing tests reworked (iteration 1):** `gateway_lease_expiry.rs`
  (`losing_put_leaves_a_future_dated_lease`) used to force a losing PUT by occupying `inode:1`.
  The new allocator walks past that id, so the test now makes its in-memory store refuse the
  commit that binds the dirent; its lease assertions are unchanged. `s3_http_wire.rs`
  (`recover_seeds_the_allocator_over_a_legacy_store_without_meta_next_inode`): its leg (1) used
  to assert the defect itself (the PUT collided). Now that PUT commits and both objects read
  back, and leg (2) checks after a reopen that the counter parses and is above the legacy inode.
  No assertion was weakened.
- **Docs:** the allocator paragraph of
  `docs/design/architecture/m4-first-deployment-blueprint.md:236-255`. It is unchanged this
  iteration, which adds no port, API, RPC, CLI flag or persisted field.
- **STOP rule:** no new persisted key or record kind, no write phase reordered. This iteration
  changes test code only.

## Checks run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo xtask dst` (madsim clippy on `wyrd-dst --all-targets` + every DST test at 50 seeds), under `timeout 3000` | **EXIT 0**: clippy clean; `concurrency.rs` 10/10, including both allocator legs; every other DST target passes |
| allocator DST leg, `MADSIM_TEST_NUM=2000` | passed |
| `cargo test -p wyrd-server --test inode_allocator_safety` | **17 passed** |
| same, production reverted | **16 failed, 1 passed** (the table above) |
| `typos crates/dst/tests/concurrency.rs` | clean |
| `gitleaks stdin` over `patch.diff` (the target's pre-commit secret hook) | no leaks |
| `git diff --check HEAD` | clean |

Not rerun this iteration: workspace clippy over `wyrd-server`/`wyrd-core` and the other server
test targets. No file they compile changed (the DST file builds only under `--cfg madsim`, and
`cargo xtask dst`'s clippy leg covers it). They were clean in iteration 5 on byte-identical
sources. I did not run the full `cargo xtask ci`; Check's C4-ci runs it. I did not run
`engine/scripts/run-verify.sh`, because it registers a worktree and a branch in the shared wyrd
repo, outside the roots I may write to. My red and green runs use the same split it uses (revert
everything except the added test, then run that one target) under a `timeout`.

## Size

`patch.diff` is **169,421 bytes across 15 files** (iteration 5: 162,340). The +7,081 bytes are
all in `crates/dst/tests/concurrency.rs`: the run fixture, the progress classification and its
assertions, and their doc comments. The production code and docs part is unchanged at about
66 KB. The brief's 90 KB aim counts everything, and the patch is over it. The T2 Shape finding
puts that to the human.

## External dependencies

`typos` is installed and ran. The docs renderer was not needed, because no doc file changed.
There is no NEEDS-HUMAN.

## Rubric self-review (on the iteration-6 delta)

- **One clock per lifecycle:** no new clock read. The leg's allocator budget and its call
  records both use madsim's virtual clock (`SimClock`, `AllocView::latency`).
- **No DST-reachable shared mutable global state:** the new tallies live in the per-run
  `AllocLedger` behind the run's `Arc<Mutex<…>>`, never a `static`.
- **Test fidelity / new concurrent path with seeded Tier-0 DST coverage:** this is the finding
  itself. The progress write now runs, races and meets the nemesis on every seed. The store
  model is untouched, and so are its error and seam semantics.
- **Absent or unsupported entries / count-based assertions:** each count assertion sits beside a
  property assertion on the same path. Committed progress writes are judged as forward-only and
  occupied-only on every occurrence, and hand-outs are judged as free on every occurrence. The
  counts only guard against a vacuous run. A progress write with no counter compare-and-set
  fails the run rather than being skipped.
- **Docs currency:** nothing in the docs' scope changed (test-only delta).
- **`#![forbid(unsafe_code)]`:** no new crate.

## Review findings left for the human (deferred-findings.json)

These are not build work, and I did not act on them. Two bear on this area and are unchanged:

- **A slow but healthy store fails every new-key write** above about 667 ms per read. This
  follows from decision (4) and from the walk making three reads before its first commit.
- **A stray `inode:<u64::MAX>` turns the startup seed off**, so after a restart the walk climbs
  from 1 past every live object.

## Follow-ups (not in this patch)

- `crates/custodian/src/gc.rs:908-909` (and the test doc at
  `crates/custodian/tests/gc_mark_sweep.rs:1267`) says "a token is never reused". With this
  allocator, a re-issued id starts again at version 1, so `g:<id>:1` can come back after the
  old obligation has drained. This belongs with #1249, and it is outside the brief's crate set.
- Stale pointers to the old `alloc_inode` location in `crates/metadata-fdb/src/lib.rs:199`,
  `crates/metadata-fdb/tests/timeout.rs:30` and
  `crates/metadata-fault-conformance/src/lib.rs:461`.
- #1249: the range precondition that would close the obligation window.
