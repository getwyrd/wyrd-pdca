# Build notes — issue 1247 (child 3 of #687): the inode allocator stops trusting its counter

## Base

- Target: getwyrd/wyrd, stacked on `pdca-integration/main-racccbbf1a3ff`.
- Base commit: `c0912b2b8479672800589ac441708df587109735` ("pdca-integrate: issue_1246"),
  which is `41ef9cf` (main) + child 1 (`3333bee`) + child 2 (`c792bc6`). This matches the
  bundle's `stack-base-tip`.
- `patch.diff` = `git diff c0912b2` of the cycle worktree, new files included. Checked with
  `git apply --cached --check` against a fresh index of `c0912b2`: applies clean.
- Line numbers below are on the patched tree unless marked "base".

## What changed, and where

**New core module `crates/core/src/inode_alloc.rs`** (the allocator and the seed now live in
one place, as the brief asks). The round-1 patch
(`results/issue_687/iteration-v1/patch.diff`, named by the brief) was the starting point.

- `allocate` (`inode_alloc.rs:185-258`): read the counter, walk from where it points to the
  first free id, then commit one batch: compare-and-set on the exact counter bytes read
  (`guarded`, `:307-312`), `require_absent(inode_key(id))` (`:221`), and the counter set to
  `id + 1` (`:227`).
- `is_free` (`:293-304`): no `inode:` record, and an empty `retire:bytes:g:<id>:` range. The
  range read carries `// … — deferred: #1249` (`:297-299`), because a store precondition
  cannot pin a range.
- The walk (`:270-288`) gets half of the remaining budget (`:206`). If it runs out, the
  attempt commits the counter past the ids it passed (the progress write, `:225`, `:233`)
  and the next attempt goes on from there.
- Resets: `start_of` (`:152-160`) maps absent → 1, `u64::MAX` → 1, below 1 → 1, and
  unparsable → `None` (walk from 1, and the counter gets replaced). `after` (`:164-169`)
  wraps from `u64::MAX - 1` back to 1, so `0` and `u64::MAX` are never handed out
  (decision 3).
- Retry budget (decision 4): the budget is checked before every attempt (`:193`), again
  after the walk and before the commit (`:216`), and before every backoff (`:241`). A
  commit that has started is never cancelled.
- Unparsable bytes are replaced under a compare-and-set on those exact bytes and attributed
  on `wyrd.metadata.recovery.audit` by `DamageWitness` (`:422-522`). A commit that answers
  an error is attributed `outcome-unknown` (`:463`). "left-in-place" is reported only after
  a re-read finds the same bytes (`settle`, `:469-487`).
- `seed_floor` (`:334-373`): at most `SEED_ATTEMPTS` = 8 compare-and-sets with no wait
  between them, then a re-read for the attribution, a `next-inode-seed-gave-up` warning,
  and `Ok(())`. A floor of `u64::MAX` (a stray `inode:<u64::MAX>`) is read as 1 (`:335`),
  so the seed never sends a readable counter back to the start.
- `AllocRuntime` (`:107-113`) is the caller-supplied clock and wait, shaped like multipart
  Create's `CreateRuntime`. Core has no async runtime (ADR-0009).

**Other core edits**
- `crates/core/src/lib.rs:12`: `pub mod inode_alloc;`.
- `crates/core/src/multipart/keys.rs:714`: `retire_generation_range(mode, inode)`, which is
  the `retire:<mode>:g:<inode>:` prefix. The trailing colon matters: id 7's range must not
  match id 70's keys.
- `crates/core/src/metadata/ops.rs:720-765`: the `high_water_marks` docs now point at
  `crate::inode_alloc`. The fail-closed paragraph that carried
  `deferred: getwyrd/wyrd#687` (base `ops.rs:767`) is replaced by decision (3)'s text
  (`:758-764`).

**Server edits**
- `crates/server/src/cli/store.rs:71-93`: `alloc_inode` and `seed_next_inode_floor` are now
  two-line delegates to core, with the same signatures as on base (base `store.rs:86`,
  `:176`). The old bodies, the audit helper and the outcome constants moved to core. That
  discharges the markers at base `store.rs:170` and `:238`.
- `crates/server/src/lib.rs:1400-1427`: `AllocClock`, the server's `AllocRuntime`, built on
  `tokio::time::Instant` and `tokio::time::sleep`. Tokio time (not `std`) means paused-time
  tests and madsim both control it. One allocation is one lifecycle, measured on one clock.
- `crates/server/src/lib.rs:228`: `recover` calls `wyrd_core::inode_alloc::seed_floor`
  directly. That discharges the marker at base `lib.rs:228`. Docs updated at `:218`.
- `crates/server/src/lib.rs:403`: gateway PUT calls `wyrd_core::inode_alloc::allocate`.
- `crates/server/src/multipart.rs:509`: multipart Complete calls core directly.
  Module docs updated at `:161`.
- `crates/server/src/cli.rs`: the private `NEXT_INODE_KEY` (base `cli.rs:97`) and
  `ALLOC_INODE_*` constants (base `cli.rs:148`) moved to core. The `WriteBatch` import went
  with them, so `crates/server/src/cli/tests.rs` now imports `WriteBatch` itself.

**Docs**: `docs/design/architecture/m4-first-deployment-blueprint.md:226` now names
`wyrd_core::inode_alloc`, and a new paragraph, "The counter is a hint, not a fact (#1247)"
(`:236`), states the free-id rule, the progress write, the restart from 1, the retry budget,
and the interleaving left open (#1249).

**STOP rule**: no new persisted key or record kind. The allocator writes only
`meta:next_inode` as before and only reads `inode:` and `retire:bytes:g:` keys, which
already exist. No write phase is reordered: allocation still comes before intent on the
PUT path and in Complete.

## Design choices and what I ruled out

- **The walk gets half of the remaining budget.** I ruled out walking until the deadline:
  that leaves no budget for the progress write, so a long run of occupied ids would be
  walked again from scratch on every allocation. I also ruled out walking a fixed number of
  ids, because that does not bound time when each read is slow (leg G-walk uses 50 ms
  reads). With half the budget, progress is lost only when a single read runs past the
  whole budget.
- **No store call after the budget is spent, including the give-up re-read**
  (`inode_alloc.rs:249-253`). Decision (4) forbids starting a commit; I also skip the read.
  That keeps "returns no later than budget + one store call" true. The cost: an allocation
  that gives up with no budget left reports a pending unparsable value as
  `outcome-unknown` instead of `left-in-place`. The seed has no time budget, so it always
  re-reads.
- **`CommitUnknownResult` from the claim commit is returned, not retried.** If the commit
  landed, the id is simply never used, which costs nothing. Retrying would mean treating an
  unknown result like a conflict, which the rubric forbids.
- **Strict digit grammar** (`parse_counter`, `:143-148`). Base used `str::parse::<u64>`,
  which also accepts a leading `+`. No writer emits `+`, so such bytes now count as damage
  and are replaced and attributed. The allocator and the seed share one grammar, so they
  never disagree about the same bytes.
- **Seed floor of `u64::MAX` → 1** instead of "leave as is". `floor.max(1)` alone would make
  the seed write `u64::MAX` back on every restart, which sends the allocator back to 1 every
  time and throws away its progress.
- **The `require_absent` on the inode key and the range read are both needed.** The range
  check cannot be a precondition (preconditions pin one key), so it holds at the read only;
  the window that leaves open is #1249.

## The test: `crates/server/tests/inode_allocator_safety.rs` (new, 10 tests)

It uses only API that is public on the base: `wyrd_server::cli::{alloc_inode,
cluster_store_put, cluster_store_get, seed_next_inode_floor}`, `Gateway::{new, recover,
put_object, get_object}`, `wyrd_server::logging::dispatch`, `wyrd_core::read::resolve`, and
`wyrd_core::metadata::inode_key`. It does not call the new core API, so it compiles on the
base and the red leg is a real red, not a build failure.

### RED on base (production reverted, tests kept), final file

`timeout 900 cargo test -p wyrd-server --test inode_allocator_safety` with `git apply -R`
of the production part of the diff (`crates/core/src`, `crates/server/src`, `docs`).
Result: **9 failed, 1 passed**, exit 101, 20.01 s. Afterwards the production diff was
re-applied, and `git diff HEAD | cmp - patch.diff` matched.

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
| G | `a_walk_longer_than_the_budget_keeps_its_progress` | FAIL `:897`: "handed out occupied id 1" |
| G | `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` | **pass** |

**The one leg green on base, and why.** The first (G) test is green on base because the
base allocator already checked its budget before each backoff (base `store.rs:109`; the brief cites it as `:107`) and had
no walk or progress write, so it could not start a commit late. The brief expects this
("may be green on the base", brief line 77). The test guards the new allocator, whose walk
and progress writes add commits that could start after the budget. Its sibling,
`a_walk_longer_than_the_budget_keeps_its_progress`, is the (G) leg that goes red.

GREEN with the fix: 10 passed (also part of the full suite run below).

### Refutation questions

- **(a) Genuine red?** Yes. With the production change reverted, 9 of 10 fail on the
  assertions listed above (seven are assertion failures, D is the overflow panic, both F
  tests hit the 20 s hang guard). The one that passes is explained above.
- **(b) Production path?** Yes. Every leg calls the production `cli::alloc_inode` /
  `cluster_store_put` / `Gateway::recover` / `Gateway::put_object`, which delegate to
  `wyrd_core::inode_alloc` over a real redb store on disk and a real `FsChunkStore`. The
  wrappers `Faulty` (`:443`) and `Slow` (`:750`) forward every call to the real redb store
  and add only the one fault the leg needs: perpetual `Conflict`, a commit that lands and
  then answers `CommitUnknownResult`, or a delay on paused tokio time. They never stand in
  for the allocator.
- **(c) Fixture includes the fault?** Yes. Each leg puts the damage in the real store
  before the allocation: the counter deleted (A), lowered to a live id (B), an
  outstanding `retire:bytes:g:7:1` (C), real `inode:` records copied to `u64::MAX` and
  `u64::MAX - 1` with the counter at `u64::MAX` (D), unparsable bytes (E, F), and 60
  occupied ids behind 50 ms reads (G). Nothing is curated out. C also plants a neighbour
  obligation (`g:70:1`) to prove the range does not over-match.

## Existing tests reworked

- **`crates/server/tests/gateway_lease_expiry.rs`** (`losing_put_leaves_a_future_dated_lease`,
  `:139`). On base it forced a losing PUT by pre-occupying `inode:1` (base `:133-138`). The
  new allocator walks past an occupied id, so that no longer makes the PUT lose. The test
  now makes its in-memory store refuse the commit that binds the dirent `obj`
  (`refuse`, `:41`, `:71-74`, `:145`). The test is about the lease a losing PUT leaves
  behind, not about why the PUT lost, so its assertions are unchanged and no weaker.
- **`crates/server/tests/s3_http_wire.rs`**
  (`recover_seeds_the_allocator_over_a_legacy_store_without_meta_next_inode`, `:701`). On
  base, leg (1) asserted the defect itself: a PUT without `recover` over a legacy store
  must fail (`collided.is_err()`, base `:747-749`). Now that PUT commits and both objects
  read back. Leg (2) still proves the seed does its job: after `recover`, the gateway is
  dropped, redb is reopened, and the counter must parse and be above the legacy inode
  (`:791`). Without that check, leg (2) would pass with or without the seed now that the
  allocator walks.

The other existing tests the brief lists (`gateway_recover_totality.rs`,
`backend_selection.rs`, `gateway_multi_writer.rs`, `s3_bucket_delete.rs`,
`s3_multipart_complete.rs`, and the rest of `s3_http_wire.rs`) pass unchanged.

## DST leg: `crates/dst/tests/concurrency.rs:812-1357` (appended)

Three writers race allocate-then-create through core's allocator over
`SimFdbMetadataStore` with the `CommitUnknownResult` fidelity. Partway through, with one
writer holding an id it has not yet created, the counter is deleted, lowered to that
in-flight id, or made unparsable (chosen by seed). The mixed 1021/1031 ambiguity nemesis
strikes the first 6 accepted commits, and each writer arms one more strike just before a
seed-chosen half of its create commits (`:1131-1133`). One allocator commit after the
damage is stalled for budget + 500 ms so it straddles the budget.

Checked per seed: every handed-out id has no `inode:` record and no obligation at the
moment the claim commit returns (`:1068-1074`, asserted at `:1100`); no commit starts after the
budget (`:1081-1086`); every allocation returns within budget + the store's per-call bound
(`:1091-1096`); every acknowledged create reads back intact; no lost create leaves a dirent;
no two names end up on one id (`:1274-1306`). Non-vacuity per seed: the damage landed, a
damaged counter offered an id already handed out (`stale_offers > 0`), and at least one
commit straddled the budget. Across a 24-seed sweep (`:1340-1357`): at least one id was
handed out twice, and at least one create that answered `CommitUnknownResult` landed.

Totals from the final tuning run over seeds 0..24 (same logic as shipped; since then only
comments, formatting and one variant's spelling changed): 57 ids handed out again, 160
unknown creates landed, every seed with 1-82 stale offers and 1 straddling commit.

Two support additions, both observers: `SimFdbMetadataStore::peek` and `peek_prefix`
(`crates/dst/tests/support/mod.rs:764-777`). They read the model's committed state with no
network hop and no settling, so the check runs in the same poll as the store call it
judges.

`defer_in_flight_landings()` (`:1228`) is on for this leg. Without it, an allocator's
in-flight 1031 compare-and-set on the counter's old value could land later, match again
once the counter was lowered to that value, and silently undo the damage. The seed would
then never reach the state it is meant to test.

### Demonstrated red (temporary negations, `cargo xtask dst`, then restored)

All three runs used `CARGO_TARGET_DIR=$PDCA_SCRATCH/pdca-builder-1247-madsim-target timeout
3000 cargo xtask dst`. The file was restored from a copy afterwards and `cmp` confirmed it
was identical.

1. **Ignore retirement obligations** (`is_free` returns `Ok(true)` after the range read):
   both allocator tests FAIL at `concurrency.rs:1100`, "id 2 was handed out while durable
   state keyed by it existed" (id 2 holds a planted obligation). Seed
   `MADSIM_TEST_SEED=1797765112471213018`. The sweep fails at seed 0.
2. **Skip the `inode:` record check in the walk** (`&& id == 0` added at `:294`): both FAIL
   at `:1114`, "no id was handed out in 64 allocations". The claim's `require_absent`
   still refuses the occupied id, so the writer never gets one. That is a liveness red.
   Seed `1797765131838836765`.
3. **Trust the counter, i.e. the base behaviour** (negation 2 plus dropping the claim's
   `require_absent` at `:221`): both FAIL at `:1100`, "id 19 was handed out while durable
   state keyed by it existed" (madsim test, seed `1797765154346429743`) and "id 1 …" (sweep,
   seed 0, counter deleted).

Every other DST test stays green under all three negations.

## Gates run on the final tree

| Check | Result |
|---|---|
| `cargo fmt --all -- --check` | clean |
| `cargo clippy --workspace --exclude wyrd-dst --all-targets` | clean |
| `cargo xtask dst` (madsim clippy + 50 seeds per test) | EXIT 0; concurrency 10 passed |
| `cargo test --no-fail-fast -p wyrd-server -p wyrd-core` | 1372 passed, 0 failed, 1 ignored |
| `typos` | clean (fixed four "unparseable" → "unparsable" it flagged) |
| `docs/publishing/tools/lint_docs.py` | OK |
| `render_site.py --check` (into scratch) | link audit OK |
| `cargo xtask statics` | no shared mutable global state |
| `gitleaks stdin` over `patch.diff` (the target's pre-commit secret guard) | no leaks |

One clippy error showed up only in the madsim build (`absurd_extreme_comparisons` on
`floor >= NO_SUCCESSOR`). It is fixed as `floor == NO_SUCCESSOR` (`inode_alloc.rs:335`),
which means the same thing for a `u64`.

I did not run the full `cargo xtask ci`. It includes cargo-deny, machete, the conformance
vectors and container tiers, none of which this patch touches. Check's C4-ci runs it.

I did not run `engine/scripts/run-verify.sh` itself. It registers a git worktree and a
`pdca-verify*` branch in the shared wyrd repo, which is outside the roots I may write to.
I ran its read-only `--classify` mode: it treats `crates/server/tests/inode_allocator_safety.rs`
as the only added test (crates core, dst, server). My red and green runs used the same split
it uses (production reverted, added test kept), each under `timeout`.

## Size

`patch.diff` is **133,425 bytes across 15 files**. The brief aims for under 90 KB. The
sizing record's hard cap is 150 KB / 15 files, so the patch is inside the cap but over the
aim.

| File | Diff bytes |
|---|---|
| `crates/server/tests/inode_allocator_safety.rs` (new test) | 36,886 |
| `crates/core/src/inode_alloc.rs` (new module) | 24,686 |
| `crates/dst/tests/concurrency.rs` (DST leg) | 24,348 |
| `crates/server/src/cli/store.rs` (mostly deletions: the move) | 15,163 |
| `crates/server/tests/s3_http_wire.rs` | 6,400 |
| `crates/server/src/lib.rs` | 5,893 |
| everything else (9 files) | 20,049 |

Code alone (without tests or the DST leg) is about 61 KB, against the sizing estimate of
40 KB. Most of the overage is in the tests: seven legs with two fault wrappers come to
37 KB, and the DST leg's ledger and non-vacuity checks come to 24 KB. I kept them because
each leg is a brief requirement. The cheapest cut, if the human wants one, is the test
file's doc comments and per-assert messages, which would save roughly 6-8 KB.

## External dependencies

`typos` (`/home/eddie/.cargo/bin/typos`) and the docs renderer's Python deps
(`markdown_it`, `yaml`) are both installed, and both gates ran. No NEEDS-HUMAN.

## Rubric self-review

- One clock per lifecycle: one allocation's budget is set and checked on `AllocClock`
  (tokio) in the server and on `SimClock` (madsim) in the DST. Nothing persisted is stamped
  with it.
- Narrow seams: `AllocRuntime` has two methods, the same shape as `CreateRuntime`. The
  `cli` delegates keep their signatures.
- No new crate root. The new test file carries `#![forbid(unsafe_code)]`.
- Docs current: module docs, ops.rs, multipart.rs module docs, the `recover` docs and the
  blueprint all updated. The three `#687` markers are discharged, and one
  `deferred: #1249` is added at the range read.
- Serialization identity: the counter is still written as decimal ASCII
  (`next.to_string()`), exactly as on base. Only the read grammar got stricter (see "Strict
  digit grammar").
- Absent entries explicit: an absent counter → `FIRST_ID` (`start_of`, `:154`). An absent
  `inode:` key at the claim is pinned by `require_absent`.
- Transactions: a `CommitUnknownResult` is never treated as a `Conflict`. It is returned
  from `allocate` and attributed `outcome-unknown`.
- Await discipline: every loop is bounded, by the budget (allocate, walk) or by
  `SEED_ATTEMPTS` (seed).
- Test fidelity: the concurrent path has a seeded Tier-0 DST leg with demonstrated red.

## Follow-ups (not in this patch)

- Stale pointers to `crates/server/src/cli.rs:1027-1049` for `alloc_inode` were already
  stale on base: `crates/metadata-fdb/src/lib.rs:199`, `crates/metadata-fdb/tests/timeout.rs:30`,
  `crates/metadata-fault-conformance/src/lib.rs:461`. They should point at
  `wyrd_core::inode_alloc`. Left alone to stay within the 15-file cap. Accepted proposals
  0007/0015 mention `alloc_inode` too, but those documents are frozen.
- #1249: the range precondition that would close the obligation window.
