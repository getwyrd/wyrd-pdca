# Adversarial review: issue #560 (buffered-put-lease-keepalive), round 2

**Bottom line:** I could not refute the fix's correctness. I re-ran the red→green proof myself, including the new DST property that C4-verify does not cover, and it holds on the production path. Hand mutants and edge inputs (listed below) found no failing case. What is left is three judgment items on scope, cost and wording, plus two optional test-tightening notes.

## Evidence re-run (not findings)

- **Core red→green reproduced** in a scratch copy of `$PDCA_TARGET`.
  - `cargo test -p wyrd-core --test buffered_lease_renewal`: 3/3 pass on the patch.
  - With only `crates/core/src/write.rs` reverted to the base, all 3 fail:
    - `crates/core/tests/buffered_lease_renewal.rs:202` and `:238` get `Conflict` instead of `Committed`;
    - `:277` counts 8 fragment writes instead of 1.
  - The unmodified `buffered_lease_lapse.rs` and `stream_lease_renewal.rs` stay green.
  - The tests call the production `write::write_new_object` / `write_new_object_placed` → `lease_and_write` (`crates/core/src/write.rs:421`). Nothing is re-implemented.
- **The DST red→green is real too.** I ran `RUSTFLAGS=--cfg madsim MADSIM_TEST_NUM=8 cargo test -p wyrd-dst --test network`:
  - with the patch, both new tests pass;
  - with `write.rs` reverted, both fail: the steady leg at `crates/dst/tests/network.rs:1594` (`Conflict` instead of `Committed`), and the brink sweep at `:1651` ("no seed's renewal won the race").
  - So the iteration-1 request for seeded Tier-0 coverage that would go red is met.
- **Refutation attempts that failed:**
  - *Streaming behaviour drift.* `lease_write_chunk` (`write.rs:700`) keeps the same order: renew, then encode, then lease and write, with identity placement and `LeaseLapsed`. A mutant that ignores the refusal at `write.rs:710` is killed by the existing `stream_lease_lapse::mid_upload_lapse_aborts_the_stream_and_publishes_nothing`. So diff-cov's MISS on `write.rs:710-713` only reflects which tests that gate ran.
  - *Placement or lease-encoding drift on the buffered path.* `intent_and_write_chunk` (`write.rs:575`) uses the same `placement.get(i).unwrap_or(i)` rule as `write_fragments` (`write.rs:254-258`) and the same `PendingEntry` as `intent` (`write.rs:214-221`).
  - *A renewal batch over the `MAX_BATCH_OPS` = 500 budget.* Not possible: it carries at most 2 × `MAX_MAP_CHUNKS` = 316 ops (`crates/core/src/multipart/knobs.rs:100`, `:283`).
  - *Reviving a lapsed lease.* `renew_pending` refuses an entry that is absent or has expiry `<= now` (`crates/core/src/metadata/pending.rs:236`, `:240`). Both new tests assert no revival: the core stall leg and the DST `Applied::Leased` ordering check.
  - *Iteration-1 gap ("stop on refused renewal" untested).* Now pinned by `puts == 1` at `buffered_lease_renewal.rs:277` and in the gateway test at `crates/server/src/lib.rs:1589`.

## Findings

- NEEDS-HUMAN [human] — **The fix only changes behaviour on one production path, and that path's success case is untested.** Item 1 of the round-1 sign-off ("accept the unexercised slow-gateway timing boundary"), with new evidence.
  - Both production callers of the core helpers pass a constant clock: `crates/server/src/cli/store.rs:197` and `crates/server/src/cli/put_get.rs:124` pass `|| NOW_MILLIS`, which is 0.
  - So on `wyrd put` the stamp, every renewal check and the commit all read 0. Renewal never fires, and the #560 `Conflict` cannot happen there, before or after the fix.
  - `write_new_object_placed` has no production caller.
  - The only production path where the defect shows up is `Gateway::put_object` (`crates/server/src/lib.rs:313`, called from `cli/demo.rs:17`). Its one test (`lib.rs:1589`) covers only the refusal case. Renewing and then committing on the gateway's wall clock is still inferred from shared code. I confirmed by reading that the gateway calls `write::lease_and_write` directly, with no copy of its own.
  - The brief's production-reach claim that the binding test reaches the `wyrd put` CLI (`brief.md:115-116`) therefore overstates what the test proves about production.
  - Decision: accept the inferred coverage, or ask for a gateway success-case test. One option: TTL 200 ms and 8 chunks of 40 ms real sleep each, which is 2.5× inside TTL/2.
- NEEDS-HUMAN [human] — **Chunk-by-chunk writes are a throughput trade-off the brief did not ask for.**
  - Before: one `try_join_all` over every fragment of every chunk (`write_fragments`, `crates/core/src/write.rs:243`, whose doc promises the data phase "costs one round trip, not n").
  - After: chunks are written one after another (`lease_and_write`, `write.rs:429-435`).
  - At the 158-chunk single-PUT cap under RS(6,3), that is 158 sequential 9-way fan-outs instead of one 1,422-way fan-out. On a latency-bound link the data phase grows by about 157 × the slowest-of-9 round trip.
  - On `wyrd put` this buys nothing, because the clock is constant (finding above).
  - Nothing measures the cost:
    - `write_fragments` no longer has a production caller, but the M2.7 throughput bench still measures it (`crates/core/benches/throughput.rs:124`, `:135`), so `cargo xtask bench` cannot see the change.
    - The DST `Paced` model (`crates/dst/tests/network.rs:1134`, one write at a time per D server) makes serial and concurrent writes take the same time, so it cannot show the cost either.
  - Decision: accept serial writes (they mirror streaming and are the simplest correct shape), or ask for pipelining or for the bench to measure `lease_and_write`.
- NEEDS-HUMAN [human] — **A new doc claim is false for the gateway.**
  - The claim: "a PUT whose chunks complete less than half a lease TTL apart commits however long it runs" (`crates/server/src/lib.rs:287-290`; the same wording at `crates/core/src/write.rs:410-412`).
  - It fails because nothing renews between the last chunk and the commit, and `commit_written` does metadata work before it reads the commit instant.
  - Concrete case, with TTL = 30 000 ms:
    1. The last renewal is at R.
    2. The last chunk starts at R+14 990, before renewal is due, and finishes at R+29 980, so it took less than TTL/2.
    3. `NamePin::read` (`lib.rs:396`) and `inode_alloc::allocate` (`lib.rs:425`, whose budget is up to `ALLOC_BUDGET_MILLIS` = 2 000 ms, `crates/core/src/inode_alloc.rs:96`) push `now_millis()` at `lib.rs:426` past R+30 000.
    4. `create_leased` sees the lease as lapsed, and the PUT answers `GatewayError::Conflict`, although every chunk completed less than TTL/2 after the previous one.
  - The core helpers do not have this gap: they read `now_fn()` straight into `commit_create` (`write.rs:484`).
  - The streaming PUT has the same gap, since it also commits through `commit_written`. So the shared rule is unchanged, and the fix would be a pre-commit `renew_if_due` in `InFlightLeases`. That changes streaming, which the brief froze.
  - Decision: either narrow the two doc comments now and file a follow-up issue, or widen the scope.

## Notes (not NEEDS-HUMAN)

- **`lease_and_write`'s `Conflict` answer is not pinned by any test, but this is harmless today.** A hand mutant returning `Ok(Committed)` on a refused renewal (`write.rs:432`) passes all 6 core tests. The caller goes on to commit, and `create_leased` refuses because the unwritten chunks have no `pending:` entry: the #490 lease check covers it. The new public contract "must not commit after a `Conflict`" (`write.rs:420`) has no direct test. A future caller that committed through a path without that lease check would publish unwritten chunks. Optional fix: assert `lease_and_write`'s return value directly.
- **The TTL/2 bound itself is not pinned.** The tests step at TTL/4 (core) and at most TTL/5 (DST), as the brief prescribed. A renewal cadence of 3·TTL/4 would pass both, yet break the promise for chunks that finish just under TTL/2 apart with an unlucky phase. Low value.

<!-- pdca:leaf-complete -->
