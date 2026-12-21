# Build notes — issue 687 / inode-allocator-never-mints-a-live-id

Target: getwyrd/wyrd @ main, base `41ef9cf`. Worktree `/home/eddie/wyrd/wyrd.pdca-wt`.
Citations are `path:line` on `41ef9cf` ("main") unless marked "patched", which means the
line in the tree after `patch.diff` is applied.

## What changed, and why

### A(1) — the allocator stops trusting the counter

On main the allocator (`crates/server/src/cli/store.rs:86-118`) took the counter as the
truth: absent → id 1 (`:93`), any stored number → that id, unparseable bytes → `Err` on
every allocation (`:92`), `u64::MAX` → `id + 1` overflow (`:99`). The only guard was a
compare-and-set on the counter itself, which says nothing about whether the id is live.

The allocator now lives in core as `wyrd_core::inode_alloc::allocate`
(patched `crates/core/src/inode_alloc.rs:176-233`). It treats the counter as a hint:

- start at the parsed counter, or at `FIRST_ID` (1) when the counter is absent or does not
  parse (`parse_counter`, patched `:154`; ASCII digits only, then `u64` parse);
- walk forward to the first id whose `inode:` record is absent (`first_free`, patched
  `:247-266`), checking the time budget after every occupied id;
- claim it in **one batch**: compare-and-set on the exact counter bytes read (or
  `require_absent` when it was absent), `require_absent(inode_key(id))`, counter = id + 1
  (`advance` / `guarded`, patched `:272-295`). So an id whose record appears between the
  probe and the commit loses with `Conflict` and is retried, and no allocation ever returns
  an id whose record existed when the claim committed;
- because the claim writes `id + 1` after the walk, the occupied ids walked past are never
  re-walked by the next allocation (the "repaired by use" clause of A(1));
- at the end of the id space (`id == SPENT`, `SPENT = u64::MAX`) the walk answers
  `Exhausted`; the allocator returns `AllocError::Exhausted` and never wraps or returns 0
  (patched `:255-259`, `:192-201`). If it walked occupied ids to get there it parks the
  counter at `SPENT`, so the next allocation fails at once;
- out of budget mid-walk → the counter is advanced past what was walked, then
  `AllocError::Contended`. Lost compare-and-set → capped exponential backoff (2 ms … 64 ms,
  same constants main had at `crates/server/src/cli.rs:150-155`) within a 2 s budget
  (`ALLOC_BUDGET_MILLIS`, same as main's `ALLOC_INODE_BUDGET`).
- an unparseable counter is replaced by the compare-and-set on its exact bytes and the
  replacement is attributed on the audit seam once, with its real outcome (`DamageWitness`,
  patched `:411-463`, and `attribute_unreadable_next_inode`, patched `:473`, moved from main
  `store.rs:281` with the same target, action, fields and metric; a new `writer` field says
  whether recovery or an allocation did it, and the message text now names the outcomes an
  allocation can have too).

Ids are re-issued after delete (an id whose record is gone is free again). That is safe only
together with A(2) and A(5), which is why they are one bundle (brief, Size budget).

**Clock ownership (rubric: one clock per lifecycle).** Core has no runtime, so the clock and
the wait come from the caller through `AllocRuntime` (patched `inode_alloc.rs:103-112`),
mirroring `CreateRuntime` (`crates/core/src/multipart/create.rs:72-87`). The budget for one
allocation is measured on that one clock and nothing else. Production:
`RoleAllocRuntime` (patched `crates/server/src/cli/store.rs:90-118`) reads
`tokio::time::Instant` (the same clock main's allocator used at `store.rs:87`) and sleeps
with `tokio::time::sleep`. DST: `SimAllocRuntime` (patched
`crates/dst/tests/concurrency.rs`) reads madsim's virtual clock. No new wall-clock read.

### A(2) — no write path's chunk ids derive from the inode id

Main minted CLI chunk ids as `(inode_id << 64) | seq` (`crates/server/src/cli/store.rs:301`,
called at `cli/put_get.rs:108` and `store.rs:396`), so a re-issued inode id re-minted the
same chunk ids and the second writer's fragments replaced the first's files (legs 1, 2, 3, 7).
`chunk_id_minter()` (patched `store.rs:159-162`) now hands out a fresh `ChunkIds` per
object: ADR-0019's random 63-bit epoch with the top bit set, plus a sequence. This is the
gateway's own minter (`crates/server/src/lib.rs:479-527` on main), made `pub(crate)` so the
CLI module in the same crate can use it; no copy. Both CLI call sites use it: local
`cli/put_get.rs:110` (patched) and cluster `cli/store.rs` (patched, `cluster_store_put`).
The unit test that pinned the old scheme (`cli/tests.rs:459-472`) is replaced with
`chunk_id_minter_is_coordination_free` (patched `cli/tests.rs:460-479`). The stale mutants
exclusion for the old minter (`.cargo/mutants.toml:34`) is removed with its comment.

### A(3) — both counter writers in core, CLI entry points delegate

`wyrd_server::cli::alloc_inode` (patched `store.rs:87-89`) and `seed_next_inode_floor`
(patched `store.rs:142-144`) keep their signatures and delegate to
`inode_alloc::allocate` / `inode_alloc::seed_floor`. `NEXT_INODE_KEY` and the
`ALLOC_INODE_*` constants leave `cli.rs` (`cli.rs:99`, `:150-155` on main) for core.

### A(4) — the seed is bounded

Main's seed retried forever (`store.rs:187-249`). `seed_floor` (patched
`inode_alloc.rs:319`) makes at most 8 attempts with no wait (so it stays usable from the
`pollster::block_on` callers existing tests have) and returns `Ok(())` when it reaches the
floor, when a concurrent writer is already past it, or when it gives up. On giving up it logs
`wyrd.metadata.recovery` / `next-inode-seed-gave-up` and leaves the counter as it was. That
is safe because of A(1): the allocator neither trusts nor chokes on what the seed left, and
the first allocation once contention ends repairs it (leg 5 proves the store still writes).
The reasoning is recorded where the `deferred` markers sat, and the doc that named the seed
as the only repairer (`store.rs:182-185` on main) is rewritten.

### A(5) — a resolved id is used only while its name still binds it

- **Flat overwrite.** `commit_written` (`crates/server/src/lib.rs:362-374` on main) now
  builds a `NamePin` (patched `crates/core/src/metadata/inode.rs:272-296`) for the name and
  the id it resolved, and commits with `write::commit_overwrite_bound` (patched
  `crates/core/src/write.rs:367`). The batch then requires the dirent's exact bytes as well
  as the prior record (patched `crates/core/src/metadata/ops.rs:516`, and the `match
  binding` in the batch), the same pin the supersede flip uses
  (`crates/core/src/staged_publication.rs:1062-1064`). A name that no longer binds the id
  loses with `Conflict`. `commit_overwrite` keeps its signature and pins no name; its doc says
  so.
- **Read lookups.** `read::committed_inode` and `read::read_path` (main `read.rs:578-593`,
  `:625-634`) now go through `bound_inode` (patched `read.rs:649`): dirent → id → record →
  dirent again (must equal) → record again (must equal) → decode. A mismatch resolves again,
  up to `BINDING_READ_ATTEMPTS = 4`; after that the lookup returns a `TransientFault` over
  the new `ReadError::BindingUnsettled` (patched `read.rs:771`), never the record it read.
  Why a second record read and not just a second dirent read: the dirent carries only the id,
  so delete → re-issue → re-bind of the same name to the same id between the reads (ABA) passes
  a dirent-only check. The record re-read closes that for every object with at least one
  chunk, because each record names chunk ids minted fresh per object (A(2)), so two records
  are never byte-equal. The residual is two empty objects under the same name, same id, same
  metadata, which are indistinguishable to a reader anyway. Why a fault and not `None` on
  exhaustion: under steady overwrite churn `None` would turn into a spurious 404 for a name
  that is bound the whole time.
- `read_object` (by id, no name) is split into a state check plus `read_committed`
  (patched `read.rs:516` and `:532`), so `read_path` reuses the body without a second lookup.
- DELETE (`metadata::unlink`) already pins both and is unchanged.

### B — the recovery walk pages

`metadata::high_water_marks` (main `ops.rs:693-695`: one `scan(b"inode:")`, which fails past
the scan cap) now walks `inode:` with `scan_page` in pages of 1024 (patched `ops.rs:732`),
each page checked by `checked_inode_page` (patched `:800`), which mirrors the custodian's
`checked_page` (`crates/custodian/src/gc.rs:2255-2292`): a page longer than the limit or one
that does not advance past the cursor is an error, not silently accepted. #652's totality
rules are unchanged (key read before value, damaged rows attributed and skipped, store faults
propagate). The doc states that a key inserted behind the cursor can be missed and why that is
harmless now (A(1)).

### Markers and docs

All four `deferred: getwyrd/wyrd#687` markers (`ops.rs:676`, `store.rs:180`, `store.rs:248`,
`lib.rs:228`) are rewritten to say how the work was done; `grep -rn "deferred.*#687"` over
the patched tree finds none. Docs that described inode-derived chunk ids or the old allocator
are corrected: `ops.rs:678-692`, `lib.rs:485-488`, `lib.rs:520-522`,
`segmented_shape_invariants.rs:738-749`, `store.rs:310-325`, the `s3_role.rs` recover comment
(main `cli/s3_role.rs:453-457`), the module doc of `crates/server/tests/gateway_cluster.rs:22`,
and the living architecture doc `docs/design/architecture/m4-first-deployment-blueprint.md:
221-234` (recover floor is paged and only a starting point; the allocator never hands out an
occupied id and fails closed at the end).

### Existing tests that had to change

- `crates/server/tests/s3_http_wire.rs:701` (`recover_seeds_the_allocator_over_a_legacy_store_
  without_meta_next_inode`). Part (1) asserted the old collision: a PUT over a legacy store
  without `recover` re-used inode 1. It now asserts the safe outcome (the PUT commits and both
  objects read back). Part (2) is unchanged.
- `crates/server/tests/gateway_lease_expiry.rs:128` (`losing_put_leaves_a_future_dated_lease`)
  forced a losing PUT by pre-occupying inode 1, which only loses under the old allocator. Its
  `MemMeta` double now refuses (answers `Conflict` to) the conditional create commit for the
  test's key, so the PUT still loses at its create commit and the test still checks what it
  is about (the lease left behind).
- Every test call of `metadata::commit_chunk_map_superseding_leased` passes `None` for the new
  name-pin parameter (9 call sites, listed in the diff).

### STOP rule

Respected. No new persisted key namespace or record kind: the allocator uses the existing
`meta:next_inode` and `inode:` keys; the pin `require`s the existing `dirent:` key. No phase
reorder: intent → fragments → commit is untouched in every write path.

## Alternatives ruled out, with costs

1. **Change `write::commit_overwrite`'s signature** instead of adding
   `commit_overwrite_bound`. `commit_overwrite(` has 25 call sites outside `write.rs` across 13
   files (`grep -rn "commit_overwrite(" crates`), all tests, custodian tests and DST legs. Each
   would need a new argument, for no safety gain: the one production caller is
   `commit_written`, which now uses the bound variant. Chosen: one new public function
   (`commit_overwrite_bound`, patched `write.rs:357-386`, 10 lines of doc and 20 of code) and a
   private `supersede` that both entry points delegate to.
2. **Pin the name in reads with a require-only commit** (a no-op batch that requires the
   dirent and the record). That is a write transaction per GET/HEAD on every backend. The
   four-read lookup costs two extra point reads per lookup and no write.
3. **The #652 v5-v7 approach** (an allocator guard plus conflict-disambiguation reads, keeping
   inode-derived chunk ids). Rejected by the brief: it cannot hold the id across the
   fragment-write window. Here the fragment overwrite is removed at its cause (A(2)).
4. **A reserving record, or create-before-fragments.** Forbidden by the STOP rule; not needed
   (brief, Invariant (i)).
5. **Seed with a backoff wait.** The seed runs under `pollster::block_on` in existing tests
   (no Tokio timer), and `PeerWinsTheCas`-style tests expect it to return quickly. A bounded
   attempt count with no wait keeps those callers working; the allocator owns the waiting.

## Deviations from the brief (for the reviewer and the human)

- **Leg 9's HEAD uses key `b/k`, not `k`.** The gateway's `head_object` first checks
  `container_exists` for the part before the first `/`, and a key with no `/` is rejected
  there before any lookup, so the hook could never fire on `k`. The test creates container
  `b` and drives `head_object("b/k")` (reuser `j2`); GET still uses `k`. The assertion that
  the hook fired is kept for both runs.
- **One extra test** in `inode_allocator_safety.rs`: `the_seed_gives_up_without_writing`
  (seed over a store that always conflicts returns `Ok` and leaves the counter unchanged).
  It pins A(4)'s "giving up leaves the counter as it was".
- **New public API in core**: `wyrd_core::inode_alloc` (module), `metadata::NamePin`,
  `write::commit_overwrite_bound`, `read::BINDING_READ_ATTEMPTS`,
  `ReadError::BindingUnsettled`, and a new `binding: Option<&NamePin>` parameter on
  `metadata::commit_chunk_map_superseding_leased`. The binding test uses none of them (it
  calls only API public on main, so the red leg compiles).

## Flagged for the maintainer at sign-off (from the brief)

- Invariant (i): the tracker's "held through the commit" acceptance is met by its harm, not by
  a reservation. After counter damage, one of two writers handed the same id can get a
  spurious `Conflict` (its PUT fails, nothing acknowledged is lost). Leg 7 and the DST leg
  show it.
- A(5) widens the earlier "read path out of scope" decision to the name-to-record lookup.

Not done (out of scope 4): segmented resolution restarts against the current root mid-resolve
and is not given the binding check; streamed and ranged GET reach it only through
`committed_inode`.

## Verification

### Binding test — `crates/server/tests/inode_allocator_safety.rs`

10 tests (legs 1-9 + the extra seed test). Run through the project's verify runner,
`PDCA_BUNDLE=results/issue_687 ./engine/scripts/run-verify.sh` (C4-verify): it applied
`patch.diff` to a clean `../wyrd-verify` worktree off `41ef9cf` and ran
`cargo test -p wyrd-server --test inode_allocator_safety`.

- Green with the fix: 10 passed.
- Red with production reverted, test kept: 10 of 10 failed. Verdict line:
  `run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red)`.

How each leg fails on main:

| Leg | Test | Failure on main |
|---|---|---|
| 1 | `absent_counter_never_hands_out_a_live_id` | B's PUT answers `Conflict` (handed A's id) |
| 2 | `stale_counter_never_hands_out_a_live_id` | same |
| 3 | `a_reissued_deleted_id_never_remints_its_chunk_ids` | B (inode 1) re-minted `0x10000000000000000…04`, A's chunk ids, still in the orphan ledger |
| 4 | `the_id_space_fails_closed_at_its_end` | `attempt to add with overflow` at `crates/server/src/cli/store.rs:99:56` |
| 5 | `a_seed_that_gives_up_leaves_the_store_writable` | `Gateway::recover` did not return within 30 s |
| 6 | `recovery_pages_past_the_scan_cap_to_the_exact_floor` | recover fails with `ScanCapExceeded { cap: 2, prefix: "inode:" }` |
| 7 | `two_writers_sharing_an_id_never_damage_each_other` | acknowledged `w1` reads back W2's bytes `Q…` instead of `P…` |
| 8 | `an_overwrite_never_lands_on_the_object_that_took_the_id` | `k`'s PUT answered `Ok` and `j` reads back `k`'s new bytes |
| 9 | `a_read_never_answers_with_the_object_that_took_the_id` | GET of `k` answered `Ok(Some("j: other size"))`, `j`'s bytes |
| extra | `the_seed_gives_up_without_writing` | `seed_next_inode_floor` did not return within 30 s |

### DST leg — `crates/dst/tests/concurrency.rs`, `inode_allocator_survives_counter_damage_under_commit_ambiguity`

Four writers × three allocate-then-create rounds on the simulated-FDB store at
`FdbFidelity::CommitUnknownResult`. Six mixed 1021/1031 strikes are armed at seed-chosen
positions among the first 36 commits (so they land on claims, leases, creates and releases,
not just the first commits). At a seed-chosen allocation (1st-3rd), the writer that just got
its id damages the counter directly on the inner store (delete / rewind to a handed-out id /
unparseable bytes) while it is in flight. Then two allocators race at `SPENT - 1`. Asserts
(a)-(d) from the brief plus per-seed reach checks: damage with a writer in flight, a used id
put in an allocator's way afterwards, and at least one nemesis strike.

Two reach-check refinements found while making it pass, both recorded in the leg's docs:
- In-flight batches are settled (`quiesce`) right before the damage. Without that, a claim
  that had read the value a rewind restores could land a moment after the rewind and move the
  counter on before anyone read the damage (seen on seed 1797400500039077659).
- "Reuse reached" also counts a claim whose compare-and-set lands on bytes a rewind restored
  (the ABA case: the allocator read `4` before the damage, the rewind put `4` back, the claim
  landed and re-issued id 4, seen on seed 1797400547327958157), including when the nemesis
  struck that claim's reply (seed 1797400621902836060).

Green: `cargo xtask dst` exit 0 (all DST binaries, 50 seeds, plus its clippy step); the leg
alone also passed sweeps of 5,000 and 20,000 seeds
(`RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=… cargo test -p wyrd-dst --test concurrency
inode_allocator`).

Red (temporary negations in `crates/core/src/inode_alloc.rs`, each restored from a byte copy
afterwards; `grep NEGATION` finds nothing):
1. Trust the counter: `first_free` returns the start id without probing, and `advance` drops
   `require_absent(inode_key(id))`. `cargo xtask dst` → exit 1, only the seeded test step
   failed (clippy passed). Failing seed **1797400933081344506**, damage `Delete` at the 2nd
   allocation: `alloc-w3-r1 was handed inode 1 at seq 33, but that id's record was committed
   at seq 13, before the allocation` (assertion (a)).
2. Drop the end-of-space refusal (`if id == SPENT` disabled). `cargo xtask dst` → exit 1.
   Failing seed **1797400951706276377**: `panicked at crates/core/src/inode_alloc.rs:211:20:
   attempt to add with overflow` in the leg's end-of-space race.

### Project gates

`cargo xtask ci` (the C4-ci gate) on the patched tree ran every step: typos, docs lint, the
docs renderer (`render_site.py --check`), gitlink / unsafe / blackbox guards,
`cargo fmt --check`, build, `cargo test --workspace --exclude wyrd-dst` (no failures),
cargo-machete, the four cargo-deny checks (all ok), conformance vectors, statics,
deploy-guard, then the DST clippy step and `cargo test -p wyrd-dst` (50 seeds, all pass).

One step failed: workspace clippy, a `type_complexity` lint on a tuple in the new test
(`Mutex<Option<(Vec<u8>, Vec<u8>, Reuse)>>`). I named it (`struct Armed`) and re-ran
`cargo clippy --workspace --exclude wyrd-dst --all-targets` (clean),
`cargo fmt --all -- --check` (clean), typos over every changed file (clean) and the binding
test (10 passed). I did not re-run the whole `cargo xtask ci` after that fix. The only edits
after the CI run started are that struct refactor in the test, one doc sentence in
`crates/server/tests/gateway_cluster.rs:22`, and comment text in the DST leg (which CI's DST
steps compiled and ran, since they ran last). `patch.diff` was generated after all of them and
matches the worktree byte for byte.

## Refute my own test

**(a) Genuine red?** Yes. C4-verify reverted every production change, kept the test, and all
10 tests failed on main with the defect messages in the table above; with the fix they pass.
The failures are the defects themselves (a conflict over a live id, fragment overwrite, an
overflow panic, a hang, a cap refusal, another object's bytes), not compile errors. For the
DST leg, which has no pre-fix red by
design (it calls core API this slice adds), the two temporary negations above turn
`cargo xtask dst` red with the seeds and assertions quoted, and restoring the allocator turns
it green.

**(b) Production path?** Yes. The binding test drives `cli::cluster_store_put` /
`cluster_store_get` / `alloc_inode` / `seed_next_inode_floor`, `Gateway::new` / `recover` /
`put_object` / `get_object` and the gateway's `head_object`, over a real `RedbMetadataStore`
on disk and a real `FsChunkStore`. The wrappers (`HoldAtCreate`, `ReuseHook`, the
conflicting store in leg 5) forward every call to the real redb store; they only pause or
inject at a named point, and the hooks assert that point was reached. The DST leg calls the
production `inode_alloc::allocate` and the production `write::{plan_write, intent,
write_fragments, commit_create, release}` and `read::{resolve, read_path}`; only the store is
the simulator's FoundationDB model, which is the point of the tier.

**(c) Fixture includes the fault?** Yes. Legs 1-3 and 7 actually delete, rewind or re-point
the counter at a live or deleted id (leg 3 also asserts A's chunk ids are in the orphan
ledger, so the deleted id's fragments are really still owned). Leg 4 sets the counter to
`u64::MAX` and stores a raw `inode:18446744073709551615` record. Leg 5's store really answers
`Conflict` to every commit and holds `not-a-number`. Leg 6 opens redb with
`with_scan_cap(2)` and asserts `scan` fails on the fixture before recovering. Leg 7 asserts
W2 was handed W1's id. Legs 8-9 assert the hook fired and that the reuser really took the
deleted name's id. The DST leg asserts per seed that the damage landed with a writer in
flight, that a used id was put in an allocator's way afterwards, and that the nemesis struck.

## External dependencies

`typos` (typos-cli 1.48.0, `~/.cargo/bin/typos`) and the docs renderer
(`docs/publishing/tools/render_site.py --check`, run by `cargo xtask ci`) were both present.
No NEEDS-HUMAN external dependency.
