# Build notes — issue 1247 (child 3 of #687), iteration 2: the allocator checks its budget before every store call

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). It matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff c0912b2` of the cycle worktree, new files included. Checked with
  `git apply --cached --check` against a fresh index of `c0912b2`: applies clean.
- Line numbers below are on the patched tree unless marked "base".
- Starting point: the iteration-1 patch (`iteration-v1/patch.diff`), applied as is, then
  changed as described in the next section.

## What iteration 2 changes, and why

The carry-forward named one defect, reported by the T4 batch review three times and by the
adversary and security reviewers: after the counter read, the allocation entered the walk
without checking its budget, and `is_free` made two more reads (the `inode:` get and the
obligation scan) with no check between them. So "returns no later than the budget plus one
store call" was false. With 3 s reads on an empty store the iteration-1 allocator took 9 s.
I reproduced that exactly with the new test leg (see "Red against the iteration-1
allocator"). It also named two problems with the evidence and one with the docs.

**1. The budget is checked before every store call** (`crates/core/src/inode_alloc.rs`).

- New `spent(runtime, deadline)` (`:272`), the one check, used before every call the
  allocation starts:
  - the counter read, at the top of each attempt (`:202`);
  - the walk's `inode:` read and the obligation scan, inside `is_free` (`:318`, `:324`);
  - the commit (`:234`), as before;
  - the give-up re-read in `settle` (`:259`), as before.
- `is_free` now takes the runtime and the deadline and returns `Option<bool>`: `None`
  means the budget ran out before one of its reads could start (`:312-334`).
- `walk` returns a new `Walk::Spent` for that case (`:298`), and `allocate` gives up on it
  (`:230`) without a commit.
- The backoff check was already there (`:248`): a backoff never runs past the deadline.

With this, the only store call that can run past the deadline is the one already in
flight when it passes. That makes the documented bound true: an allocation returns no later
than the budget plus one store call. A commit in flight still runs to the backend's own
deadline (maintainer decision 4); reads now follow the same rule.

What it costs: a walk whose budget runs out partway through cannot write its progress,
because that would be a commit started after the budget. The walk still gets only half the
remaining budget (`:215`), so it normally stops in time to write its progress. Progress is
lost only when a single read runs past the rest of the budget. The module docs already said
"leaves the counter past every occupied id it examined while it still had budget to commit",
which stays true.

I ruled out a strict deadline, i.e. cancelling the in-flight call with a timeout. Decision 4
says a commit in flight runs to the backend's own deadline. A cancelled commit is also an
unknown result the caller would have to handle, and that is worse than waiting one call.

**2. The test leg now delays every read, and a new leg tests the bound it names**
(`crates/server/tests/inode_allocator_safety.rs`).

- The `Slow` wrapper (`:763-869`) used to delay only `inode:` reads and record only commit
  starts. Now every read (the counter `get`, `inode:` gets, `scan`, `scan_page`) takes
  `read_delay`, and every call, read or commit, is recorded with its kind, start and end
  (`timed`, `:812`). It panics on a read of any other key, so a new read the allocator
  starts making cannot go unnoticed.
- `assert_none_start_after_the_budget` (`:872`) checks that no call of any kind starts at or
  after the budget. Both existing (G) legs use it now (`:908`, `:948`).
- New leg `no_read_starts_after_the_budget` (`:984`): an empty store, every call taking
  `delay`, three cases, one per read that can be in flight when the budget runs out:

  | `delay` | In flight at 2 s |
  |---|---|
  | 3000 ms | the counter read |
  | 1500 ms | the `inode:` read |
  | 800 ms | the obligation scan |

  Each case asserts no call starts after the budget, that the named read was the one in
  flight, and `took <= BUDGET + delay`. If an id comes back, it must not be occupied.
- The walk leg (`a_walk_longer_than_the_budget_keeps_its_progress`, `:928`) now has its
  counter read slowed too, and asserts that no call of any kind starts after the budget.

**3. The DST leg now records and stalls reads** (`crates/dst/tests/concurrency.rs`).

The reviewer was right that `IA_CALL_BOUND_MS` (2510 ms, because it includes the stall)
could not catch reads that run a little past the deadline. No allocator read in that leg
was ever slow, either. So:

- `AllocView` records every call with its kind (`Call`, `:933`; `latency` and `recorded`,
  `:1015`, `:1025`).
- `ia_allocate` asserts that no call, read or commit, starts after the allocation's budget
  (`:1121-1126`).
- The damage now arms two stalls: one allocator commit, as before, and one allocator read,
  the first to fourth read after the damage, chosen by seed (`Stalls`, `:944`; armed at `:1258-1261`;
  `IA_READ_STALL_SPREAD`, `:838`). Depending on the seed, the stalled read is a counter read,
  an `inode:` read or an obligation scan, and it is still in flight when its allocation's
  budget runs out.
- Each seed must see at least one read cross the deadline (`read_straddles > 0`, `:1372`),
  so the new assertion is never vacuous.
- `IA_CALL_BOUND_MS` stays, because the brief asks for a fixed per-call bound. Its doc now
  says it is the wide check and the call-start rule is the sharp one (`:839-842`).

**4. The docs no longer promise "never a failed write".**

- The blueprint paragraph (`docs/design/architecture/m4-first-deployment-blueprint.md:236-252`)
  used to say a damaged counter "costs a walk past occupied ids, never a failed write". Now
  it says:
  - a damaged counter no longer turns a new-key write into a `Conflict`;
  - the walk costs one read per occupied id;
  - a run longer than one budget can walk fails the writes that meet it, until their
    progress writes carry the counter past it (`:242-244`);
  - the budget rule covers reads too (`:245-248`).
- The module docs say the same: `inode_alloc.rs:33-39` (the budget, and why it is checked
  before every call) and `:50-53` (a long occupied run fails allocations).
- `ALLOC_BUDGET_MILLIS` docs (`:92-93`), `allocate` docs (`:186-187`), `AllocBudgetSpent`
  docs, and the `alloc_inode` delegate docs (`crates/server/src/cli/store.rs:75-76`) are
  updated to match.

## The rest of the change (carried from iteration 1, unchanged)

- **New core module** `crates/core/src/inode_alloc.rs`, the one owner of every write of
  `meta:next_inode`:
  - `allocate` (`:194`) reads the counter and walks to the first free id. It commits one
    batch with three parts: compare-and-set on the exact counter bytes read (`guarded`,
    `:337`), `require_absent(inode_key(id))` (`:225`), and the counter set to `id + 1`.
  - `is_free`: no `inode:` record and an empty `retire:bytes:g:<id>:` range, with
    `// … — deferred: #1249` at the range read (`:327-329`).
  - Resets: `start_of` (`:160`) and `after` (`:172`). Ids `0` and `u64::MAX` are never
    handed out, and the walk wraps back to 1 (decision 3).
  - Unparsable bytes are replaced under compare-and-set and attributed on
    `wyrd.metadata.recovery.audit` (`DamageWitness`, `:452`). An error from the replacing
    commit is reported as `outcome-unknown` (`:493`). "left-in-place" is reported only after
    a re-read (`settle`, `:499`).
  - `seed_floor` (`:364`): at most `SEED_ATTEMPTS` = 8 compare-and-sets (`:105`). A floor of
    `u64::MAX` is read as 1 (`:365`).
  - `AllocRuntime` (`:114`), shaped like `CreateRuntime`.
- **Other core edits:**
  - `pub mod inode_alloc` in `crates/core/src/lib.rs:12`.
  - `retire_generation_range` (`crates/core/src/multipart/keys.rs:714`).
  - The `ops.rs` paragraph rewritten per decision 3 (`crates/core/src/metadata/ops.rs:758-764`),
    which discharges `deferred: getwyrd/wyrd#687` at base `ops.rs:767`.
- **Server edits:**
  - Delegates with unchanged signatures (`crates/server/src/cli/store.rs:80`, `:91`). This
    discharges the base markers at `store.rs:170`, `:238`.
  - `AllocClock` on tokio time (`crates/server/src/lib.rs:1407`).
  - `recover` calls core directly (`lib.rs:228`), which discharges the base `lib.rs:228`
    marker. So do the gateway PUT (`lib.rs:403`) and multipart Complete
    (`crates/server/src/multipart.rs:509`).
- **STOP rule:** no new persisted key or record kind, and no write phase reordered.
  Iteration 2 adds no store writes at all.

## The test: `crates/server/tests/inode_allocator_safety.rs` (new, now 11 tests)

It uses only API that is public on the base:

- `wyrd_server::cli::{alloc_inode, cluster_store_put, cluster_store_get, seed_next_inode_floor}`;
- `Gateway::{new, recover, put_object, get_object}` and `wyrd_server::logging::dispatch`;
- `wyrd_core::read::resolve` and `wyrd_core::metadata::inode_key`.

It does not call the new core API, so on the base it compiles and its failures are
assertion failures, not a build error.

### RED on base (production reverted, tests kept)

Method: the production part of the diff (`crates/core/src`, `crates/server/src`, `docs`) was
reverted with `git apply -R`, then I ran `timeout 900 cargo test -p wyrd-server --test
inode_allocator_safety`. Result: **10 failed, 1 passed**, exit 101, 20.01 s. The production
diff was then re-applied, and `git diff HEAD` was byte-identical to the diff saved before the
revert.

| Leg | Test | Base result |
|---|---|---|
| A | `a_put_commits_after_the_counter_is_deleted` | FAIL `:194`: `b` got `Conflict` |
| B | `a_put_commits_after_the_counter_is_lowered_to_a_live_id` | FAIL `:221`: `Conflict` |
| C | `an_id_with_an_outstanding_retirement_is_not_handed_out` | FAIL `:149`: "handed out id 7, which durable state is keyed by" |
| D | `a_counter_with_no_successor_starts_again_from_one` | FAIL: `attempt to add with overflow` at base `crates/server/src/cli/store.rs:99:56` |
| E | `an_unparsable_counter_is_replaced_and_attributed` | FAIL `:147`: "invalid digit found in string" |
| E | `a_counter_replacement_with_an_unknown_result_is_still_attributed` | FAIL `:612`: no replacement attempted |
| F | `the_startup_seed_is_bounded_under_perpetual_conflict` | FAIL: "did not return within 20s" |
| F | `seed_next_inode_floor_is_bounded_under_perpetual_conflict` | FAIL: "did not return within 20s" |
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:943`: "handed out occupied id 1" |
| G | `no_read_starts_after_the_budget` (new) | FAIL `:873`: `[(Counter, 0ns, 3s), (Commit, 3s, 6s)]`. The base starts its commit 1 s after the budget |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why.** `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end`
is green on base because the base allocator checked its budget before each backoff (base
`store.rs:109`; the brief cites `:107`). It had no walk and no progress write, so with zero
read delay it never started a commit late. The brief expects this ("may be green on the
base"). It stays because it guards the moved allocator, whose walk and progress writes add
commits that could start late.

### Red against the iteration-1 allocator

This shows the new leg catches the defect the carry-forward names. I swapped in iteration
1's `crates/core/src/inode_alloc.rs` (taken from `iteration-v1/patch.diff`) and ran the same
command. Result: 10 passed, **1 failed**:

```
no_read_starts_after_the_budget panicked at crates/server/tests/inode_allocator_safety.rs:873:5:
no store call, read or commit, starts once the budget is spent: [(Counter, 0ns, 3s), (Inode, 3s, 6s), (Scan, 6s, 9s)]
```

That is the reviewer's 9-second case. The file was restored afterwards and `cmp` confirmed
it.

### GREEN with the fix

`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety`: **11 passed**. The
file also ran inside the full suite run below.

### Refutation questions

- **(a) Genuine red?** Yes.
  - With the production change reverted, 10 of 11 fail on the assertions above, and the one
    that passes is explained above.
  - With only iteration 1's allocator in place, the new leg fails on exactly the defect it
    names.
- **(b) Production path?** Yes.
  - Every leg calls the production `cli::alloc_inode`, `cluster_store_put`,
    `Gateway::recover` or `Gateway::put_object`. These delegate to `wyrd_core::inode_alloc`
    over a real redb store on disk and a real `FsChunkStore`.
  - The wrappers `Faulty` (`:443`) and `Slow` (`:763`) forward every call to redb. Each adds
    only the one fault its leg needs: perpetual `Conflict`, a commit that lands and then
    answers `CommitUnknownResult`, or a delay on paused tokio time.
- **(c) Fixture includes the fault?** Yes. Each leg puts the damage in the real store before
  it allocates:
  - (A) the counter deleted; (B) the counter lowered to a live id;
  - (C) an outstanding `retire:bytes:g:7:1`, plus a neighbour's `g:70:1` to show the range
    does not over-match;
  - (D) real `inode:` records copied to `u64::MAX` and `u64::MAX - 1`, with the counter at
    `u64::MAX`;
  - (E), (F) unparsable bytes;
  - (G) 60 occupied ids behind 50 ms calls. In the new leg, every read is slow enough to be
    in flight at the deadline.

## DST leg: `crates/dst/tests/concurrency.rs:812-1410` (appended)

As in iteration 1, plus what iteration 2 adds above:

- Three writers race allocate-then-create through core's allocator over
  `SimFdbMetadataStore` with `CommitUnknownResult` fidelity.
- With a writer in flight, the counter is deleted, lowered to that writer's id, or made
  unparsable (chosen by seed). The ambiguity nemesis strikes the first allocations and half
  of the creates (`:1175`). `defer_in_flight_landings()` (`:1275`) stops a stale 1031 from
  quietly undoing the damage.
- Checked on every seed:
  - every handed-out id is free when its claim returns (`:1146`);
  - no call, read or commit, starts after its allocation's budget (`:1121`);
  - every allocation returns within the budget plus `IA_CALL_BOUND_MS`;
  - acknowledged creates read back intact, lost creates leave no dirent, and no two names
    share an id.
- Non-vacuity on every seed: the damage landed, `stale_offers > 0` (`:1360`), a commit
  straddled the budget (`:1366`), and a read straddled it (`:1372`). The 24-seed sweep
  (`:1394`) must also re-issue an id at least once and land at least one unknown create.
- Two observer helpers in `crates/dst/tests/support/mod.rs:764-777` (`peek`, `peek_prefix`)
  are unchanged from iteration 1.

### GREEN

`CARGO_TARGET_DIR=$PDCA_SCRATCH/pdca-builder-1247-madsim-target timeout 3000 cargo xtask dst`:
EXIT 0. That covers madsim clippy plus 50 seeds per test, and concurrency has 10 passed.
Every seed met the new `read_straddles > 0` check.

### Demonstrated red (temporary negations, `cargo xtask dst`, then restored)

Each negation was applied to `crates/core/src/inode_alloc.rs` only, and the file was copied
back afterwards. `cmp` confirmed it was identical to the fixed version.

1. **The iteration-1 allocator** (no budget check before reads). Both allocator tests FAIL
   at `concurrency.rs:1121`:
   - "a Read started 2.532000553s after its allocation began, past the 2000 ms budget: no
     store call starts once it is spent" (the sweep);
   - "a Read started 2.6160021s …" (the madsim test, `MADSIM_TEST_SEED=1797767562043122707`).
2. **Ignore retirement obligations** (`is_free` answers free after the range read). Both
   FAIL at `:1143`: "id 2 was handed out while durable state keyed by it existed" (id 2 has
   a planted obligation). Seed `MADSIM_TEST_SEED=1797767860649024142`. The sweep fails at
   seed 0.

Every other DST test stayed green under both. Iteration 1 also demonstrated a red for the
`inode:`-record negation, on the old DST leg. I did not re-run that one, because iteration 2
does not change that path.

## Existing tests reworked (unchanged from iteration 1)

- **`crates/server/tests/gateway_lease_expiry.rs`** (`losing_put_leaves_a_future_dated_lease`).
  - On base it forced a losing PUT by occupying `inode:1` first. The new allocator walks
    past an occupied id, so the PUT no longer loses that way.
  - The test now makes its in-memory store refuse the commit that binds the dirent `obj`.
  - The test is about the lease a losing PUT leaves behind, so its assertions are unchanged.
- **`crates/server/tests/s3_http_wire.rs`**
  (`recover_seeds_the_allocator_over_a_legacy_store_without_meta_next_inode`).
  - On base, leg (1) asserted the defect itself: the PUT collided. Now that PUT commits and
    both objects read back.
  - Leg (2) now checks, after a redb reopen, that the counter parses and is above the legacy
    inode. Without that, leg (2) would pass whether or not the seed ran.

The other tests the brief lists (`gateway_recover_totality.rs`, `backend_selection.rs`,
`gateway_multi_writer.rs`, `s3_bucket_delete.rs`, `s3_multipart_complete.rs`, and the rest of
`s3_http_wire.rs`) pass unchanged.

## Checks run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --exclude wyrd-dst --all-targets -- -D warnings` | clean |
| `cargo xtask dst` (madsim clippy + 50 seeds per test) | EXIT 0 |
| `cargo test --no-fail-fast -p wyrd-server -p wyrd-core` | 1373 passed, 0 failed, 1 ignored |
| `typos` over every touched file | clean |
| `docs/publishing/tools/lint_docs.py` | OK |
| `render_site.py --check -o $PDCA_SCRATCH/…` | link audit OK |
| `cargo xtask statics` | no shared mutable global state |
| `gitleaks stdin` over the diff (the target's pre-commit secret hook) | no leaks |

I did not run the full `cargo xtask ci`, which adds cargo-deny, machete, the conformance
vectors and the container tiers. This patch touches none of them, and Check's C4-ci runs it.
I did not run `engine/scripts/run-verify.sh` itself either, because it registers a worktree
and a branch in the shared wyrd repo, outside the roots I may write to. My red and green
runs use the same split it uses: production reverted, added test kept, each under `timeout`.

## Review findings left for the human (deferred-findings.json)

These were deferred by the harness as needing human judgment. I did not act on them, but
one bears on this change:

- **"A slow but healthy store fails every new-key write"** (each allocation makes three
  reads before its first commit, so above about 667 ms per read none commits). Iteration 2
  does not move that threshold: the reads were already sequential and the commit was already
  refused after the budget. What changes is how long a failing allocation takes. With 1500 ms
  reads, iteration 1 failed after 4.5 s; iteration 2 fails after 3.0 s, which is the budget
  plus one call. Lowering the threshold would mean fewer reads per attempt (for example,
  running the `inode:` get and the scan at once). That changes the walk's design, not the
  budget, so I left it for the human.

## Size

`patch.diff` is **140,591 bytes across 15 files** (iteration 1: 133,425). The brief aims for
under 90 KB, and the sizing hard cap is 150 KB / 15 files, so the patch is inside the cap and
over the aim.

| File | Diff bytes |
|---|---|
| `crates/server/tests/inode_allocator_safety.rs` (new test) | 40,132 |
| `crates/dst/tests/concurrency.rs` (DST leg) | 26,369 |
| `crates/core/src/inode_alloc.rs` (new module) | 26,248 |
| `crates/server/src/cli/store.rs` (mostly deletions: the move) | 15,184 |
| everything else (11 files) | 32,658 |

Iteration 2 adds about 7 KB:

- about 3.2 KB in the test (the `Slow` rewrite and the new leg);
- about 2 KB in the DST leg (the read stall and call recording);
- about 1.6 KB in core (the checks and docs);
- the rest is the blueprint wording.

## External dependencies

`typos` and the docs renderer's Python deps are installed, and both checks ran. No
NEEDS-HUMAN.

## Rubric self-review (on the iteration-2 delta)

- **One clock per lifecycle:** every new budget check reads the same `AllocRuntime` clock
  the deadline was set on (tokio in the server, madsim in the DST). Nothing persisted is
  stamped.
- **Await discipline:** every store call the allocation starts now has the budget checked
  first. The one call in flight is bounded by the backend's own deadline. Backoffs never
  run past the budget.
- **Absent or unsupported entries:** a walk cut short by the budget returns an explicit
  `AllocBudgetSpent`, never a silent success or an unchecked id.
- **Test fidelity:** the server wrapper and the DST view both delay and record reads now,
  so the bound is tested on the calls it is about, not only on commits.
- **Docs currency:** the blueprint, the module docs, the constant's docs and the
  delegate's docs all state the same rule. The "never a failed write" claim is gone.
- **Serialization identity:** no change to what is written.

## Follow-ups (not in this patch)

- Stale pointers to `crates/server/src/cli.rs:1027-1049` for `alloc_inode` were already
  stale on base. They are in `crates/metadata-fdb/src/lib.rs:199`,
  `crates/metadata-fdb/tests/timeout.rs:30` and
  `crates/metadata-fault-conformance/src/lib.rs:461`, and should point at
  `wyrd_core::inode_alloc`. I left them alone to stay within the 15-file cap.
- #1249: the range precondition that would close the obligation window.
- The deferred slow-store finding above.
