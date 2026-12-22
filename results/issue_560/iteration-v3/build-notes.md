# Build notes — issue 560 / buffered-put-lease-keepalive (iteration 3)

Target: `getwyrd/wyrd` @ `main` = `6f1e868`. `patch.diff` applies cleanly there. I checked with
`git apply --cached --check` against a scratch index of `6f1e868`. Unless marked *base*, line
numbers are in the patched tree.

## What this iteration changes, and why

Round 2 sent back two implementation findings:

1. **T3 Runtime: cross-chunk concurrency was lost.** A 16-chunk latency fixture took 30 ms on the
   base and 368 ms through the round-2 helper.
2. **Docs currency.** The new public `lease_and_write` and the buffered PUT lifecycle were missing
   from the living architecture doc.

Round 2 wrote one chunk at a time. Round 1 fanned out every chunk at once and renewed as chunks
completed. Each failed on one axis:

- **Round 1:** a bandwidth-shared backend finishes every chunk together near the end, so the
  first progress point comes after the TTL and the defect remains. Round 1's adversary noted
  that "capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee
  reachable in production".
- **Round 2:** it lost the concurrency.

This iteration takes the cap: **a bounded window of `BUFFERED_WRITE_WINDOW` = 8 chunks in
flight**. Round 2's single rule is kept and the DST coverage is extended to the concurrent case.

### `crates/core/src/write.rs`

**`InFlightLeases` (`:650`) is the one lease rule.** It is the base streaming code
(*base* `:584-633`) moved into a struct, unchanged.

- `renew_if_due` (`:676`) holds the base condition `!leased.is_empty() && now >= renew_at`
  (*base* `:595`).
  - It calls `metadata::renew_pending` the same way, with expiry `now + ttl`.
  - It re-arms `renew_at = now + ttl/2` only when the renewal commits (*base* `:617`).
- `lease` (`:703`) does the `put_pending` stamp `now + ttl` (*base* `:539-547`) and arms the
  first chunk (*base* `:627-630`). It reads no clock: every caller passes instants from its own
  `now_fn`.

**`pub async fn lease_and_write(meta, chunks, plan, now_fn, ttl) -> Result<CommitOutcome>`
(`:458`).** This is the windowed Intent + Data phase.

- It keeps up to 8 chunks in a `FuturesUnordered` (`:474`) and leases each chunk just before
  pushing its fan-out.
- On each completed chunk it calls `renew_if_due(now_fn())` (`:488`). That is the progress point
  the brief defines: all of the chunk's fragments acknowledged.
- A refusal returns `Ok(Conflict)` and drops the in-flight fan-outs. No further chunk is leased or
  dispatched.
- It renews at the **last** completion as well. So the commit starts with more than TTL/2 left on
  every lease. That closes, for the buffered paths, round 2's deferred "the doc claim is false
  for the gateway" item: the gateway does metadata work before its commit instant.
- No spawn: it polls cooperatively on one task (ADR-0009).

**`pub const BUFFERED_WRITE_WINDOW: usize = 8` (`:433`).** Its doc states the trade-off in
numbers (see *Cost* below).

**`write_chunk_fragments` (`:258`)** is the per-chunk fan-out.

- It uses the placement rule from *base* `write_fragments:238-260`.
- `write_fragments` (`:246`) now joins it per chunk, with the same all-at-once semantics.
- The streaming path uses it too. That removes the third copy of the placement fallback
  (*base* `:549-558`).

**`write_new_object` (`:518`, call at `:533`) and `write_new_object_placed` (`:588`, call at
`:605`).**

- They replace *base* `intent(now_fn()+ttl)` and `write_fragments` (*base* `:433-434`,
  `:502-503`) with `lease_and_write(.., &mut now_fn, ..)`.
- On `Conflict` they return `Ok(Conflict)` without committing, so nothing is published or
  released.
- **Public signatures unchanged.** The brief's test compiles against the base.

**Streaming is behaviourally unchanged.**

- `lease_write_chunk` (`:736`) still runs, in order: renew-if-due (a refusal is
  `Err(WriteError::LeaseLapsed{chunks})` with the same chunk list), encode, identity placement,
  `put_pending`, fan-out. It still returns the chunk with its bytes dropped.
- `stream_write_data` only swaps its two locals for `InFlightLeases::new(ttl)` (`:809`).
- One difference: the id is pushed into `leased` before the fan-out instead of after it. It is
  unobservable, because a failed fan-out aborts the upload and drops the set.
- `stream_lease_renewal` (4) and `stream_lease_lapse` (5) pass unmodified. Mutant M7 below shows
  the streaming tests do exercise the shared rule.

**Docs.** The module doc (`:12-18`) and the helper docs describe the windowed, renewing data
phase.

### `crates/server/src/lib.rs`: the gateway uses the same code, no second copy

- `Gateway::put_object` (`:308-324`) replaces *base* `:301-303` (`now_millis()+ttl` stamp,
  `intent`, `write_fragments`) with `write::lease_and_write(.., now_millis,
  self.lease_ttl_millis)`. That is the core helpers' function, on the gateway's one clock, which
  its commit reads too (`commit_written`, `now_millis()`).
- On `Conflict` it returns `self.lost_write(bucket)` (`:323`). `lost_write` (`:443`) is the
  base `commit_written` Conflict arm (*base* `:414-422`) moved verbatim; `commit_written` now
  calls it (`:435`). So a stalled buffered PUT answers what its lapsed commit answered on the
  base: `NoSuchContainer` if the container is gone or fenced, `Conflict` otherwise.
- The doc (`:287-292`) states the rule. It does not claim the PUT "commits however long it runs".

### Living architecture doc (round-2 finding 2)

- `docs/design/architecture/06-runtime-view.md:22`: a new §6.1 paragraph, "Steps 1–2 —
  keeping the leases live while the data moves". It covers:
  - the one rule and what counts as a progress point;
  - conditional renewal and no revival (#490);
  - stop-on-refusal (abandons in-flight writes, answers a conflict, leaves leases for the sweep);
  - the TTL/2 and TTL bounds;
  - streaming one chunk at a time versus buffered `lease_and_write` with
    `BUFFERED_WRITE_WINDOW` = 8;
  - the more-than-TTL/2 margin at the last chunk;
  - the window's latency cost.
- `docs/design/architecture/05-building-block-view.md:269`: one sentence on the write protocol's
  step 1, pointing at §6.1. It is worded so it does not overclaim the streaming path's gap
  between its last chunk and its commit.

## Cost: measured, not adjectives

I used a throwaway probe: a latency-bound store with every put at 20 ms, unlimited concurrency,
and redb in memory. It was appended to `write.rs`'s test module, run once, and removed; `cmp`
against the saved final file confirms it is gone.

| object | base all-at-once (`intent`+`write_fragments`) | **window 8 (this patch)** | chunk-by-chunk (round 2) |
|---|---|---|---|
| 16 chunks, `None` | 28.8 ms | **50.4 ms** | 359 ms |
| 16 chunks, RS(6,3) | 29.2 ms | **51.2 ms** | 365 ms |
| 158 chunks, `None` | 89 ms | **521 ms** | 3.61 s |
| 158 chunks, RS(6,3) | 101 ms | **502 ms** | 3.60 s |

Round 2's number reproduces (≈360 ms, against the reviewer's 368 ms).

- **Latency-bound backend.** The window costs about `⌈P/8⌉` round trips instead of 1:
  - 1.7× the base at 16 chunks, against 12.5× for round 2;
  - about 5× at the 158-chunk single-PUT cap, against 36×.
- **Bandwidth-shared backend.** The window is what makes progress reachable at all. A wave of 8
  chunks must complete within TTL/2. At the gateway's 1 MiB chunk, RS(6,3) (1.5 MiB on the
  wire) and 30 s TTL, that is 12 MiB in 15 s, about **0.8 MiB/s**.
  - Round 2 (W = 1) needed about 0.1 MiB/s.
  - Round 1 or the base (unbounded) needed the *whole* object inside the first TTL: about
    7.9 MiB/s for 158 chunks, with no renewal before that.
- **Why 8 and not 16.** 16 would match the base on the 16-chunk fixture, but would double the
  bandwidth floor to about 1.6 MiB/s. 8 is a judgment call. It is one constant, and the human
  can retune it (see sign-off items).
- **Who pays.** The S3 front door is the *streaming* PUT, which already writes one chunk at a time
  and is unchanged. The buffered `put_object` serves the CLI demo and in-process callers (its own
  doc). `write_new_object` backs `wyrd put`. The throughput bench drives `write_fragments`
  directly (`benches/throughput.rs:124,135`), and that is unchanged.

## Carry-forward, point by point

**Round 2, item 1: T3 Runtime.** Concurrency is restored up to 8 chunks; the numbers are above.
The fixture's 368 ms becomes about 50 ms. The trade-off is now explicit in the constant's doc and
in §6.1.

**Round 2, item 2: docs currency.** Done (§6.1 and §5, above).

**Round 1 items, kept and extended to the concurrent case:**

1. **"Stop on refused renewal" untested.** Pinned four ways:
   - the core stall leg (`puts == 1`);
   - a new direct unit test of `lease_and_write`'s own `Conflict` answer
     (`write.rs:1083`, which also answers round 2's P3 "no direct test of the Conflict
     return");
   - the gateway stall test;
   - the DST stall leg.

   The mutant matrix below shows each is load-bearing.
2. **Seeded Tier-0 DST for the new concurrent path.** Property 9 in `crates/dst/tests/network.rs`
   (`:1073-1750`):
   - It runs `write::write_new_object` over the real gRPC `FanoutChunkStore`/`GrpcChunkStore` to
     9 madsim-tonic D servers: RS(6,3), 24 chunks = 3 windows.
   - Each D server is throughput-bound: `Paced`, `:1173`. It takes its writes one at a time in
     arrival order, for a seeded duration scheduled on the write's clock (`free_at`), so a chunk's
     fragments complete out of order and the other chunks of the window are still in flight
     whenever one completes.
   - Metadata is the existing simulated-TiKV model. A concurrent `write::sweep_expired_leases`
     runs at a seeded cadence (`sweep_beside`, `:1399`).
   - `Ledger` (`:1296`) records the apply order.
   - Invariants checked at every seed (`paced_put`, `:1463`):
     - no lease revived;
     - no publication over a reclaimed lease;
     - on Committed: every 24×9 fragment survives, a byte-identical read, pending released;
     - on Conflict: nothing resolves, no fragment write is left in flight (`:1529`), and a later
       sweep reclaims everything.
   - **New evidence for the concurrent interleavings the round-1 reviewers named** (none of it
     curated):
     - the steady leg asserts that a renewal *applied while other chunks' writes were in flight*
       (`:1687`; 6–7 per run);
     - the stall leg asserts that the refusal *abandoned in-flight writes* (`:1710`; about 60 per
       run), and that the PUT dispatched exactly the window it had in flight when the stall
       began: `asked.last() == stall + 7`, with chunks past it never asked;
     - the brink leg races the renewal against a millisecond sweep at the lease deadline.

   Statistics from an 8-seed run:
   - steady: data phase about 40 s, which is 4 TTL; 24–30 sweeps beside it; Committed;
   - stall: Conflict; the sweep reclaimed every lease;
   - 64-seed brink sweep: **10 Committed, 54 refused, 21 lease-conditional commits that read live
     leases and lost them to a sweep before applying**. The test asserts each outcome is reached.
3. **Gateway timing/topology (round-1 sign-off item; round-2 deferred "success case untested").**
   It now has a **success-case** test on the gateway's real clock, in addition to the stall test.
   See *Tests*.
4. **Prior art.** `gh` has no credentials in this sandbox, so this is unchanged from round 2.
   Local `git log` agrees with the brief: no merged change adds renewal to a buffered path.
   PR-side confirmation remains the human's.

**Round-2 P3 notes, also addressed:**

- **"No test pins the TTL/2 bound."** The brief's test now has
  `chunks_just_under_half_a_ttl_apart_keep_their_leases`: the first chunk at TTL/8, then
  steps of TTL/2 − 1, out of phase with the stamp. A 3·TTL/4 cadence mutant fails it (M4).
- **"No direct test of `lease_and_write`'s Conflict."** Added, as above.

## Tests (red → green)

| test | runner | base | patched |
|---|---|---|---|
| `crates/core/tests/buffered_lease_renewal.rs` (**brief-named**, new, base API only) | `cargo test -p wyrd-core --test buffered_lease_renewal` | **4/4 FAIL**: three `left: Conflict right: Committed` (plain, placed, under-half-TTL); stall `left: 8 right: 1` | 4/4 ok |
| `write.rs` `tests::` (2, in-file unit tests of `lease_and_write`) | `cargo test -p wyrd-core --lib` | n/a (the function is new); killed by M1–M3, M5–M7 | ok |
| `crates/server/src/lib.rs` `tests::a_buffered_put_that_keeps_progressing_past_its_lease_commits` | `cargo test -p wyrd-server --lib` | **FAIL** with `put_object`'s base body: `Conflict` | ok (2.1 s) |
| `crates/server/src/lib.rs` `tests::a_buffered_put_stalled_past_its_lease_stops_writing_and_loses` | same | **FAIL** with the base body: `left: 24 right: 1` | ok |
| DST property 9 (`buffered_put_keeps_its_leases_racing_the_sweep`, `the_brink_leg_reaches_every_outcome_of_the_race`) | `RUSTFLAGS=--cfg madsim MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test network` | **FAIL** on base `write.rs` plus only the constant (so the file compiles): steady `left: Conflict right: Committed`; brink "no seed's renewal won the race" | ok, 50 seeds |
| `buffered_lease_lapse.rs` (3, **unmodified**), `stream_lease_renewal.rs` (4), `stream_lease_lapse.rs` (5) | — | ok | ok |

**Whole gate.** `./engine/xtask.sh ci` (= `cargo xtask ci` in `$PDCA_WORKTREE`) **exited 0**,
"xtask ci: all checks passed". It covers:

- `typos`, `lint_docs`, and `render_site --check` with its link audit (both ran, renderer deps
  present);
- the repo guards (unsafe, gitlink, blackbox), `cargo fmt --check`, and workspace clippy
  `-D warnings`;
- the workspace tests, deny, and conformance;
- the DST tier: clippy under `--cfg madsim` and 50 seeds.

After that run I made two wording-only edits:

- the `05-building-block-view.md` sentence;
- the `put_object` doc and comment in `lib.rs` (`:287-292`, `:308-312`).

I then re-ran `lint_docs` (OK), `typos` over every changed file (clean),
`cargo fmt --all -- --check` (clean), `cargo clippy -p wyrd-server --all-targets` (clean) and the
two gateway tests (ok).

**C4-verify.** It sees one *added* test file, the brief's. It uses only base API
(`write_new_object`, `write_new_object_placed`, `sweep_expired_leases`, `read::*`,
`metadata::decode`), so it compiles on the red leg. Everything else lives in modified files: the
DST in the existing `network.rs`, the gateway tests in `lib.rs`'s `mod tests`, and the unit tests
in `write.rs`. So no second added test file forces cfgs or base-incompatible API onto the red
leg.

## Mutant matrix (all run, `--no-fail-fast`, each reverted after)

| mutant in `write.rs` | killed by |
|---|---|
| M1: ignore a refused renewal, keep writing | `write::tests::a_refused_renewal…`, brief `stalled_buffered_create…` (puts 8 ≠ 1), gateway stall |
| M2: answer `Committed` on a refused renewal | `write::tests::a_refused_renewal…` (the commit's #490 check would otherwise mask it) |
| M3: window + 1 (`<=`) | `write::tests::a_refused_renewal…` (9 leased ≠ 8), gateway stall |
| M4: renewal cadence 3·TTL/4 | brief `chunks_just_under_half_a_ttl_apart…` |
| M5: no renewal once every chunk is dispatched | `write::tests::a_write_that_keeps_progressing…` (under TTL/2 left), brief plain/placed/half-TTL/stall, gateway success |
| M6: unbounded window | `write::tests::a_refused_renewal…`, gateway stall |
| M7: renew only the newest lease | `write::tests::a_write_that_keeps…`, brief plain/placed/half-TTL, gateway success, **streaming** `slow_streaming_put_renews_in_flight_leases_before_commit` |

## Refuting my own test (forced)

- **(a) Genuine red? Yes.** I reverted the fix and re-ran:
  - with base `write.rs`, the brief's test fails 4/4 (outputs in the table above);
  - with base `put_object`, both gateway tests fail;
  - with base `write.rs` plus the bare constant, both DST tests fail.

  Each of the seven mutants is killed by at least one test.
- **(b) Production path? Yes.** Nothing re-implements the logic under test:
  - the brief's test calls `wyrd_core::write::write_new_object` and `write_new_object_placed`
    over a real `RedbMetadataStore` and `FsChunkStore`; `SlowChunks` only advances the shared
    logical clock and counts puts, then delegates;
  - the unit tests call `lease_and_write` itself;
  - the gateway tests call `Gateway::put_object`;
  - the DST calls `write::write_new_object` and `write::sweep_expired_leases` over real gRPC D
    servers.
- **(c) Fixture includes the fault? Yes.**
  - Core: every write advances the clock (TTL/4, or TTL/2 − 1 out of phase); the stall leg's
    first write advances it a full TTL.
  - Gateway: real 125 ms writes against a 1 s TTL over 2.1 s; a real 100 ms stall against 50 ms.
  - DST: a 2-TTL stall that the sweep *actually* reclaims (`swept ≥ 1`, all leases). Renewals
    that *actually* apply with writes in flight. Writes the refusal *actually* abandons. A brink
    race that *actually* loses at commit on 21 of 64 seeds.

## Sign-off items (for the human; not external dependencies)

- **Window size 8.** A tuning judgment: the latency cost against the bandwidth floor (numbers
  above). One constant. A follow-up could let the throughput bench measure `lease_and_write`
  instead of `write_fragments`.
- **The gateway tests set the private `lease_ttl_millis`** from the crate's own `mod tests`
  (`lib.rs:1608`). This adds no injection API (out of scope per the brief), but say so if you
  count it as one.
  - The success test uses real time. Its margin is chunks 125 ms apart against a 500 ms half-TTL,
    so a scheduler stall over 375 ms would be needed to flake it.
  - The stall test cannot flake: load only lengthens a stall.
- **Unchanged, out of scope:**
  - A single chunk whose own fragment writes take TTL/2 or longer still lapses on every path
    (brief scope).
  - The streaming PUT still has no renewal between its last chunk and `commit_written`'s
    pre-commit metadata work (round-2 deferred item). The brief froze streaming. The buffered
    paths now leave more than TTL/2 at the last chunk.
  - Both `wyrd put` CLI callers pass a constant clock (`|| NOW_MILLIS`, 0) (round-2 deferred
    item), so renewal never fires there, before or after the fix. The gateway's `put_object` is
    the production path with a moving clock, and it now has a red→green success test.
- **Prior art:** PR-side confirmation (see above).

## Rubric self-review

- **One clock per lifecycle.** Each read names its source:
  - core: `now_fn` (the `lease_and_write` doc and `InFlightLeases`, "reads no clock");
  - gateway: `now_millis`, commented at `lib.rs:308-312`;
  - DST: `PacedClock`, documented as the one madsim virtual clock for stamps, renewals, commit,
    D-server scheduling and sweep.

  No tokio timer is added to production code, and no new `SystemTime::now`.
- **Narrow seams.** Only `MetadataStore` and `PlacementChunkStore`; the gateway calls the core
  helper.
- **`#![forbid(unsafe_code)]`** is on the new test file. No new crate.
- **No statics added.** All DST state is per instance.
- **Docs currency.** §6.1 and §5 are updated for the new `lease_and_write` and
  `BUFFERED_WRITE_WINDOW` and the changed lifecycle.
- **Absent entries / no silent skip.** A refused renewal is an explicit `Conflict`, never
  committed over. The DST sweeper tolerates only the model's documented "lock race" `Err`.
- **Await discipline.** There is no new kind of external await. Fragment writes are bounded by
  the store's own timeouts as before. No spawn. The in-flight futures are dropped on refusal or
  on error, as `try_join_all` drops them on error in the base.
- **Test fidelity.** The DST uses the real gRPC client/server and the unmodified simulated-TiKV
  model. `Paced` only delays, then delegates, and passes errors through. The new concurrent path
  has seeded Tier-0 coverage.
- **Transactions.** No transaction is held across an early return (single-batch commits).

## Scratch

Throwaway copies lived in `$PDCA_SCRATCH/pdca-builder-560-red`: base and patched `write.rs`,
`lib.rs` and `network.rs`, the mutation script, the `ci` log, and a scratch git index. Two
heredoc inputs lived in `$TMPDIR` (`pdca-builder-560-*`). All were removed at the end. The
worktree holds only the patch. No probe or mutant remains: I ran `cmp` against the saved final
file, and the re-run after restore is green.
