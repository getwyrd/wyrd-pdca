# Build notes — issue 560 / buffered-put-lease-keepalive (iteration 4)

Target: `getwyrd/wyrd` @ `main` = `6f1e868`. `patch.diff` applies cleanly there; I checked with
`git apply --cached --check` against a scratch index read from `6f1e868`. Line numbers are in the
patched tree unless marked *base*.

This iteration starts from the iteration-3 patch (`iteration-v3/patch.diff`, applied unchanged as
the base of this work) and changes three things, one per round-3 implementation finding:

1. the stale-instant renewal;
2. the DST's client-side stall;
3. the DST's ledger-only sweep.

The window, the gateway wiring, the gateway tests and the round-3 docs are kept as they were.

## Round-3 carry-forward, point by point

### P0 — "buffered renewal can cross expiry without failing closed" (C5, T4 blocking)

**The defect, restated.** The renewal judged its leases at the progress point's instant `t`. Its
reads and its batch then took time, and nothing checked when the batch actually landed. It could
land after the earliest lease lapsed. By then the custodian GC could have read that lease as
expired and begun deleting the chunk's fragments (`crates/custodian/src/gc.rs:883`). GC retires the
`pending:` entry only after the fragments (`gc.rs:615`, an unconditional delete through `Cleanup`,
`gc.rs:2349`), so the renewal's `require(current bytes)` preconditions
(`crates/core/src/metadata/pending.rs:221-247`) still held and the batch landed. The write then
committed over the deleted bytes.

The DST below reproduces exactly that against the real GC. With the old behaviour the PUT
**publishes an object GC had already deleted fragments of** (see *Mutants*, M8).

**The fix — validity across the renewal, on the write's one clock**
(`crates/core/src/write.rs:654-737`):

- `InFlightLeases` now tracks `lapses_at` (`write.rs:676`): the earliest expiry among the leases
  it holds.
  - A lease sets it to `min(lapses_at, now + ttl)` (`write.rs:761`). The `min` guards against a
    caller clock that steps back.
  - A renewal that counts sets it to the renewed expiry (`write.rs:734`).
- `renew_if_due(meta, now_millis, then)` (`write.rs:703`): once `renew_pending` has committed,
  `then()` reads the clock again. A reading `>= lapses_at` answers `Conflict`, exactly like a
  refused renewal (`write.rs:730`).
  - **Why this is sound.** The batch applied at some instant `≤ then()`. If `then() < lapses_at ≤`
    every lease's expiry, every lease was live when it applied. A GC on the same clock cannot have
    classified any of them expired before that instant: it reaps at `expiry <= now`.
  - **Why `>=`.** It is the sweep's own reap boundary (`pending.rs` doc, `write.rs` sweep).
  - **What is left behind.** The entries the late batch extended stay for the sweep, and are reaped
    after their new expiry. Nothing publishes over them, because the caller stops.
- `lease_and_write` passes its clock (`write.rs:492-493`), so all three buffered paths get the
  check: `write_new_object`, `write_new_object_placed`, and `Gateway::put_object`
  (`crates/server/src/lib.rs:313`).
- Clock reads on the buffered path: one more `now_fn()` per *committed* renewal. Nothing else
  changes.

**The scope decision (the held HUMAN P1): the re-check lives in the one rule
(`InFlightLeases::renew_if_due`), but the streaming caller passes its progress-point instant**
(`write.rs:785-789`, `|| now_millis`). On streaming that makes the check vacuous: `renew_pending`
has just judged every expiry `> now_millis`. Streaming's clock reads and behaviour stay exactly as
on the base.

- **Why not re-check on streaming too.** I tried it first: `lease_write_chunk` took `now_fn` and
  re-read it.
  - The unmodified `crates/core/tests/stream_lease_renewal.rs` then **failed** with
    `LeaseLapsed { chunks: [1] }`.
  - Its clock (`stream_lease_renewal.rs:57-61`) returns `[0, TTL-1, 2·(TTL-1)]` **per read**. So
    the extra read is observable, and the next chunk's instant is read as the renewal's landing.
  - The brief freezes streaming ("may be reused but must not change"). The rubric sends
    out-of-scope findings to decline-with-issue.
  - So I reverted that and kept the scope.
- **The cost of flipping it, concretely.**
  - `write.rs`: about 6 lines.
    - `lease_write_chunk` takes `now_fn: &mut impl FnMut() -> u64` and reads `let now_millis =
      now_fn();`.
    - It passes `now_fn` as `then`.
    - Its two call sites (`write.rs:867,878`) pass `&mut now_fn` instead of `now_fn()`.
  - `stream_lease_renewal.rs:58`: one line, the clock becomes `[0, TTL-1, TTL-1, 2·(TTL-1)]`.
  - Everything else (`stream_lease_lapse`, 5 tests) passes either way. I ran this.
- The comments at `write.rs:654-663` and `write.rs:785-788` and architecture §6.1 say plainly that
  streaming does not re-check yet. **Sign-off item.** The human decides whether to flip it in-PR
  or file a follow-up. I cannot file issues: `gh` has no credentials in this sandbox.

### P1 — "the DST cancellation scenario sleeps before dispatching the RPC" (T5)

The pacing now lives **on the D server, after it received the RPC**.

- **The D server.** `PacedDServer` (`crates/dst/tests/network.rs:1283`) is the store behind the
  real gRPC `ChunkStoreService`. On receipt it asks the shared `Pacer` (`network.rs:1149`) when to
  publish.
- **Publication outlives cancellation.** It runs the publication as **its own task on the D-server
  node** (`network.rs:1300`) and awaits it. This mirrors production:
  - the blocking write "runs on to its publish point" after a client reset drops the handler
    (`crates/chunkstore-grpc/src/server.rs:78-87`);
  - madsim's `JoinHandle` detaches on drop (`madsim-0.2.34/src/sim/task/join.rs:73-78`).

  So a write the PUT abandons after the D server received it **still lands**.
- **The test's own counters are server-side:** received, landed, landed after the PUT returned,
  and deleted by GC. They replace v3's client-side `Flight` counter.
- **The new gate leg, `a_refused_renewal_leaves_its_late_writes_reclaimable`
  (`network.rs:2010`).**
  - Setup: the D servers park every write from a seeded chunk `from` on. Chunk `from` publishes two
    TTLs in; the rest of the window publishes a quarter TTL later.
  - What it asserts:
    - The PUT answers `Conflict` and dispatched exactly its window (`asked.last() == from + 7`).
    - **63 = 7×9 writes were received and unpublished when it returned** (`outstanding`).
    - **All 63 landed after it returned** (`late`).
    - Every late fragment's chunk **still holds its `pending:` entry** (`network.rs:1904`).
    - **One more real GC pass reclaims every fragment and every lease the PUT left**: no fragment
      of the object remains on any D server.
    - Nothing is published.

### P1 — "the DST sweeper is ledger-only, so 'fragments survive' can never fail" (adversary, reviewer)

The sweeper is now **the real custodian GC**.

- `Gc` (`network.rs:1495`) runs `reconcile_step` with a `GcContext` under
  **`ExpiredPendingPolicy::Reclaim`** (`network.rs:1541`), over the 9 D servers via gRPC. It deletes
  fragments first and retires entries last, the production order.
- Its metadata handle `GcSide` (`network.rs:1466`) records its retirements in apply order.
- It runs at a seeded cadence beside every leg (`gc_beside`, `network.rs:1578`) on the write's one
  clock.
- "A published object is whole" now means GC **deleted none** of its fragments
  (`network.rs:1849`), and that assertion fires under the old renewal (M8).

**The seeded regression the reviewers asked for ("delayed metadata renewal and actual fragment
reclamation") is the brink leg** (`network.rs:2054`, 64-seed sweep `network.rs:2065`).

- **Setup.** One chunk completes just before the first lease's deadline. Its renewal re-reads all
  24 leases, one 1 ms sim-TiKV hop each (`crates/dst/tests/support/mod.rs:190-192`). Its batch
  reaches the store a seeded 0–160 ms later: `Ledger.renewal_lag`, a slow metadata link
  (`network.rs:1968`). So it lands on either side of the deadline, while GC runs every millisecond
  across it.
- **Ledger checks.** The `Ledger` (`network.rs:1369`) decodes each renewal's preconditions to know
  the deadline it was renewing against, and records when it applied. The per-seed invariant is: **no
  publication after a renewal that applied at or past its deadline** (`network.rs:1824`).
- **64-seed sweep with the fix:**
  - 11 commits (the renewal landed in time);
  - 53 fail closed on a late renewal;
  - in **20** of them, GC had already **deleted fragments of the object before the late renewal
    landed**: the exact byte-loss interleaving.

  The test asserts each of the three is reached.
- **Steady leg** (`network.rs:1977`). Throughput-bound D servers, real GC throughout. It commits
  after a data phase of at least two TTLs with every fragment intact, and a renewal applied while D
  servers still held unpublished writes of the object.

**Harness change.** `Cluster::start` now delegates to a generic `Cluster::start_serving`
(`network.rs:243`). Properties 1–8 call `start` exactly as before.

**What the gate leg deliberately does not race.** GC runs during the stall, while the leases
lapse, and it reclaims and retires the chunks already written: the assertion is `reclaimed >= 1 &&
retired >= 1`. But GC stops before any parked write lands (`gc_last_end < 2·TTL` is asserted).

The reason is a pre-existing gap, not a #560 one. A GC pass that lists a chunk while only *some* of
its fragments have landed:

1. reclaims those;
2. retires the chunk's entry (`gc.rs:607-616` accounts only for listed fragments);
3. leaves the chunk's later-landing fragments with no evidence.

Buffered writes carry no write deadline (`put_fragment_at(.., None)`, `write.rs:278`), so such a
late write is unbounded. On the base the same thing happens whenever a lapsed buffered PUT's writes
are still in flight under GC. This is reasoning from the code; I did not build a test for it. It
belongs with #638's write deadlines, so it is a **sign-off item (follow-up issue)**, not something
this patch introduces. Racing it in the gate leg would fail the leg for that pre-existing reason.

## Tests: red → green

| test | where / runner | base | patched |
|---|---|---|---|
| **brief-named** `crates/core/tests/buffered_lease_renewal.rs`, 6 tests, base API only | `cargo test -p wyrd-core --test buffered_lease_renewal` | **6/6 FAIL**: plain, placed and half-TTL (`Conflict` ≠ `Committed`); stall (`8` ≠ `1` puts); late renewal (`8` ≠ `2` puts); renewal just in time (`Conflict` ≠ `Committed`) | 6/6 ok |
| — new: `a_renewal_that_lands_at_the_deadline_stops_the_write` (`:447`), `a_renewal_that_lands_just_before_the_deadline_keeps_the_write_going` (`:481`) | a `LateRenewal` metadata wrapper (`:349`) advances the shared clock while the first renewal batch is in flight, landing it at `TTL` exactly / `TTL − 1` | see row above | ok; kills M8, M9, M10, M13 |
| `write.rs` `tests::` (2) | `cargo test -p wyrd-core --lib write::tests` | n/a (new fn) | ok |
| gateway `a_buffered_put_that_keeps_progressing…`, `…stalled…stops_writing_and_loses` (`lib.rs:1618,1655`) | `cargo test -p wyrd-server --lib` | FAIL with base `put_object` (iteration-3 evidence; unchanged code) | ok |
| DST property 9: steady, gate, brink, 64-seed brink sweep | `RUSTFLAGS=--cfg madsim MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test network` | base `write.rs` + only the window constant: steady `Conflict`; gate `asked.last() 23 ≠ 21` (dispatched everything); sweep "no seed's renewal landed past its deadline". The single-seed brink leg passes on base: it is an invariant guard that the base, which never renews, cannot violate. | 4/4 ok (12/12 in the file) |
| `buffered_lease_lapse.rs` (3, **unmodified**), `stream_lease_renewal.rs` (4, **unmodified**), `stream_lease_lapse.rs` (5, **unmodified**) | — | ok | ok |

**Whole gate.** `./engine/xtask.sh ci` (= `cargo xtask ci` in `$PDCA_WORKTREE`) **exited 0** with
"xtask ci: all checks passed". It covers:

- `typos`, `lint_docs`, and `render_site --check` with its link audit;
- the repo guards, `cargo fmt --check` and workspace clippy `-D warnings`;
- the workspace tests, deny, machete, conformance, statics and deploy-guard;
- the DST tier: madsim clippy plus 50 seeds, all 12 network tests green.

After it I made two edits:

- one doc sentence on `write_new_object` (`write.rs:507-511`);
- `PacedRun.gc_last_end` made relative to the PUT's start, so the gate leg's `< 2·TTL` bound means
  what it says (`network.rs`, `paced_put`).

Then I re-ran:

- `cargo fmt --all -- --check`;
- `cargo clippy -p wyrd-core -p wyrd-server --all-targets -- -D warnings`;
- madsim `cargo clippy -p wyrd-dst --all-targets`;
- the four lease test files, `write::tests`, the two gateway tests;
- the DST network file at 50 seeds (12/12);
- `typos` over every changed file;
- `lint_docs`.

All clean.

**C4-verify.** The one *added* test file is the brief's, and it uses only base API:
`write_new_object`, `write_new_object_placed`, `sweep_expired_leases`, `read::*`,
`metadata::decode`, and the `MetadataStore`/`WriteBatch`/`ScanPage` trait surface. So it compiles
on the red leg. Everything else is in modified files.

## Mutants (all run; each restored byte-for-byte with `cmp`)

| mutant in `write.rs` | killed by |
|---|---|
| **M8**: no post-renewal check (the round-3 behaviour) | brief `a_renewal_that_lands_at_the_deadline…` (`Committed` ≠ `Conflict`); DST brink leg (50 seeds) and 64-seed sweep: "published after a renewal that landed at or past its deadline (11127 ≥ 11036)". With that ordering assertion switched off in a scratch copy, the sweep fails on **"GC deleted none of a published object's fragments: left Some(11099)"**: the old code published over GC-deleted bytes. |
| **M9**: `>` instead of `>=` | brief `a_renewal_that_lands_at_the_deadline…` |
| **M10**: `lapses_at` not refreshed on renewal | brief plain/placed/half-TTL/just-in-time; `write::tests::a_write_that_keeps_progressing…`; streaming `slow_streaming_put_renews…`; DST steady |
| **M11**: `lapses_at` = latest instead of earliest expiry | DST brink leg and 64-seed sweep |
| **M12**: release the leases on a refused data phase | `buffered_lease_lapse::stalled_buffered_create_fails_closed…` (unmodified), brief stall and late-renewal tests, **DST gate leg** (late fragment with no evidence) |
| **M13**: check against `renew_at` (too strict) | brief plain/placed/half-TTL/just-in-time; `buffered_lease_lapse::buffered_create_inside_the_ttl_still_publishes`; `write::tests`; streaming; DST steady and sweep |
| **M1**: ignore a refused renewal | brief stall and late-renewal; `write::tests::a_refused_renewal…`; DST gate (dispatches past the window), brink, sweep |

Iteration 3's M2–M7 targeted code this iteration leaves unchanged (window, cadence, last-completion
renewal, renew-all), and the tests that killed them are unchanged.

## Refuting my own test (forced)

- **(a) Genuine red? Yes.**
  - I reverted `write.rs` to base with the test kept: the brief's file fails 6/6 (outputs in the
    table).
  - Under the round-3 code (M8): the new deadline test fails, and the DST fails both on ordering and
    on actual byte loss.
  - Each new mutant is killed by at least one test.
- **(b) Production path? Yes.**
  - The brief's tests call `wyrd_core::write::write_new_object` and `write_new_object_placed` over
    real redb and `FsChunkStore`. `SlowChunks` and `LateRenewal` only advance the shared logical
    clock, then delegate.
  - The DST runs `write::write_new_object` over the real gRPC client and server, with the
    **production custodian GC** (`reconcile_step`, `Reclaim`) and the existing simulated-TiKV
    model. `PacedDServer` delegates to the existing `DStore` model; `Ledger` only delays and
    records, then delegates.
- **(c) Fixture includes the fault? Yes.**
  - A renewal batch that *actually* lands at the deadline (core).
  - GC that *actually* deletes the object's fragments before a late renewal lands, on 20 of 64 seeds
    (DST).
  - Writes the D servers *actually* hold, unpublished, when the PUT returns: 63. They *actually*
    land afterwards and are *actually* reclaimed by a real GC pass.
  - A stall that GC *actually* reclaims under.

## Sign-off items (for the human; no external dependency is missing)

1. **Streaming re-check** (the held HUMAN P1). It is in-scope as built: the buffered paths
   re-check and streaming does not. Flipping it costs about 7 lines (see the P0 section). Either
   flip it in-PR or file the follow-up "streaming renewal can land after its deadline (stale
   instant)".
2. **The commit's twin.** `commit_create` / `live_lease_guards` (`pending.rs:264-282`) judge the
   leases at the commit's pre-read instant, and the commit batch can land later. This is
   pre-existing (#490's design), and a published commit cannot be re-checked after the fact. The
   buffered paths now start their commit with more than TTL/2 left on every lease, so the commit's
   metadata I/O would have to take over TTL/2. **File a decline-with-issue.**
3. **Late writes without a deadline vs a GC pass that sees a partially-landed chunk.** Pre-existing
   (base and every path); see "What the gate leg deliberately does not race". A follow-up issue
   alongside #638 write deadlines.
4. **Unchanged from round 3, still the human's:**
   - the window size, 8, against its latency cost (round-3 numbers: 158 chunks at 20 ms ack, about
     5× base);
   - production reach: both `wyrd put` CLI callers pass a frozen clock, so the gateway's buffered
     `put_object` is the moving-clock path;
   - the gateway tests use a shortened TTL through the private field;
   - the RS(6,3) single-slow-chunk case is out of scope by the brief.
5. **Prior art.** Round 3's reviewer checked it (no competing or rejected renewal PR). Unchanged.

## Rubric self-review

- **One clock per lifecycle.** The new read (`then`) is the caller's `now_fn`, the same clock that
  stamps and commits (`write.rs:699-702` doc, `:727-731`). In the DST, `PacedClock` drives the
  write, the D servers' publication schedule and GC's `now_millis`. No new `SystemTime::now`, and
  no tokio timer in production code.
- **Narrow seams.** Production touches only `MetadataStore` and `PlacementChunkStore`. The DST uses
  the custodian's public `reconcile_step` and `GcContext`.
- **Await discipline.** No new production await. The detached publication task is test code,
  modelling production's blocking write deliberately. `gc_beside` is joined.
- **Test fidelity.** The real gRPC client and server, the real GC, and the unmodified sim-TiKV and
  `DStore` models (delay and record, then delegate). The new concurrent and destructive path has
  seeded Tier-0 coverage, the 64-seed sweep included.
- **Absent entries / no silent skip.** A late renewal is an explicit `Conflict`. The DST tolerates
  only the model's documented "lock race" `Err` from a GC pass.
- **Statics, unsafe.** No statics. `#![forbid(unsafe_code)]` is on the new test file. No new crate.
- **Docs currency.** `docs/design/architecture/06-runtime-view.md:22` (§6.1) now states the
  late-renewal rule, that streaming does not re-check yet, and that late-landing writes stay
  reclaimable under the leases left. The module, `lease_and_write`, `write_new_object` and gateway
  docs (`lib.rs:291`) say the same.
- **Commit-ready.** `cargo fmt --all` and clippy `-D warnings` are clean, and so are `typos` and
  `lint_docs`.

## Scratch

Throwaway files lived in `$PDCA_SCRATCH/pdca-builder-560-mut`: saved copies of `write.rs` and
`network.rs`, `mutate.py`, `prop9.rs`, `ci.log`, and a scratch git index. All are removed at the
end. The worktree holds only the patch: no probe, mutant or debug print remains. I compared against
the saved final file with `cmp`, and the debug `eprintln!` lines are grep-verified gone.
