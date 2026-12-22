# Build notes — issue 560 / buffered-put-lease-keepalive (iteration 2)

Target: `getwyrd/wyrd` @ `main` = `6f1e868`. `patch.diff` applies cleanly there (checked with
`git apply --cached --check` against a scratch index of `6f1e868`). Unless marked *base*,
line numbers are in the patched tree.

## What changed

**One lease-keeping rule, shared by every PUT path.**

- `crates/core/src/write.rs:626` adds `struct InFlightLeases`. It holds the in-flight lease set,
  the renewal clock and the TTL. It is the streaming path's rule moved out of the old
  `lease_write_chunk` (*base* `write.rs:584-633`), unchanged:
  - `renew_if_due` (`:650`) holds the condition that was inline at *base* `:595`
    (`!leased.is_empty() && now >= renew_at`). It calls `metadata::renew_pending` the same way,
    with expiry `now + ttl`, and re-arms `renew_at = now + ttl/2` only when the renewal commits.
  - `write_chunk` (`:677`) holds the per-chunk stamp (`now + ttl`), the arming of the first chunk
    and the `push`.
- `crates/core/src/write.rs:421` adds `pub async fn lease_and_write(meta, chunks, plan, now_fn,
  ttl) -> Result<CommitOutcome>`. This is phases 1–2 of a buffered plan, chunk by chunk, through
  the same two methods:
  - It reads `now_fn()` once per chunk.
  - It runs `renew_if_due` and then `write_chunk`, in the same order the streaming path uses.
  - A refused renewal returns `Ok(Conflict)` at `:432`, before the next chunk is written.
  - Within a chunk, the fragments still fan out concurrently (`try_join_all`, `:603`).
- `write_new_object` (`:464`, call at `:479-483`) and `write_new_object_placed` (`:534`, call at
  `:551-555`) replace the base `intent(now_fn()+ttl)` and `write_fragments` (*base* `:433-434`,
  `:502-503`) with `lease_and_write(.., &mut now_fn, ..)`. On `Conflict` they return
  `Ok(CommitOutcome::Conflict)` without committing, so nothing is published or released. Their
  public signatures are unchanged.
- `intent_and_write_chunk` (`:575`) now takes a `&PlannedChunk` and writes at its `placement`. The
  placed path keeps its selector placement; streaming builds the same identity placement it built
  before.
- **Streaming is behaviourally unchanged.** `lease_write_chunk` (`:700`) still runs, in order:
  renew-if-due (a refusal gives `Err(WriteError::LeaseLapsed{chunks: leased.clone()})` as
  before), then encode, identity placement, `put_pending`, fan-out, arm, push. It still returns
  the chunk with its bytes dropped. `stream_write_data` (`:758`) only swaps its two locals for
  `InFlightLeases::new(ttl)` (`:777`). All of `stream_lease_renewal.rs` (4) and
  `stream_lease_lapse.rs` (5) pass unmodified.
- The module doc (`write.rs:12-15`) and the `write_new_object(_placed)` docs now describe the
  per-chunk data phase.

**Gateway: same code, no second copy.**

- `crates/server/src/lib.rs:313-324`: `Gateway::put_object` replaces *base* `:301-303`
  (`now_millis()+ttl` stamp, `intent`, `write_fragments`) with
  `write::lease_and_write(.., now_millis, self.lease_ttl_millis)`. That is the core helpers'
  function, on the gateway's one clock (`now_millis`, *base* `lib.rs:1432`).
- On `Conflict` it returns `self.lost_write(bucket)`. This new helper (`:442`) is the base's
  `commit_written` Conflict arm (*base* `:414-422`) moved verbatim, and `commit_written` now calls
  it (`:435`). So a stalled buffered PUT answers what its lapsed commit answered on the base:
  `NoSuchContainer` if the container is gone or fenced, `Conflict` otherwise.
- `put_object`'s doc (`:287-290`) states the rule.

## Tests (red → green)

| test | runner | base | patched |
|---|---|---|---|
| `crates/core/tests/buffered_lease_renewal.rs` (brief-named, new) | `cargo test -p wyrd-core --test buffered_lease_renewal` | **3/3 FAIL**: `left: Conflict right: Committed` (plain and placed); `left: 8 right: 1` (stall puts) | 3/3 ok |
| `crates/dst/tests/network.rs` property 9 (`buffered_put_keeps_its_leases_racing_the_sweep`, `the_brink_leg_reaches_every_outcome_of_the_race`) | `RUSTFLAGS=--cfg madsim MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test network` | **FAIL**: steady leg `left: Conflict right: Committed`; brink `no seed's renewal won the race` | ok, 50 seeds + 64-seed sweep, 5.5 s |
| `crates/server/src/lib.rs` `tests::a_buffered_put_stalled_past_its_lease_stops_writing_and_loses` | `cargo test -p wyrd-server --lib` | **FAIL** with `put_object`'s base body restored: `left: 4 right: 1` | ok (88/88 lib tests) |
| `crates/core/tests/buffered_lease_lapse.rs` (3, unmodified) | — | ok | ok |

Whole gate: `./engine/xtask.sh ci` (= `cargo xtask ci` in `$PDCA_WORKTREE`) exited **0**,
`xtask ci: all checks passed`, with `typos` installed and run. That covers fmt, clippy -D
warnings, build, the workspace tests, deny, conformance, and the DST tier with clippy under
`--cfg madsim` and 50 seeds. This run came before the last two edits: the in-crate gateway test,
plus doc-comment wording in `write.rs`/`network.rs`. After those edits I re-ran
`cargo fmt --check` (ok), `cargo clippy -p wyrd-server --all-targets` (clean),
`RUSTFLAGS=--cfg madsim cargo clippy -p wyrd-dst --all-targets` (clean),
`cargo test -p wyrd-server --lib` (88 ok), and the four core lease suites (all ok).

C4-verify will see one added test file, the brief's. A DST file is `#![cfg(madsim)]`, and
`run-verify.sh` would build *every* added test under the union of their cfgs, so a new DST file
would force `--cfg madsim` onto the core test's build. That configuration has never been
exercised. So property 9 lives in the **existing** `network.rs`, as the carry-forward suggested.
C4-verify reverts it as a modified file, and it runs in C4-ci's `cargo xtask dst`.

## Iteration-1 carry-forward, point by point

1. **"stop on refused renewal" untested (mutant passed).** I applied the same mutant to
   `lease_and_write` (`let _ = leases.renew_if_due(..).await?;`). Now:
   - `stalled_buffered_create_stops_at_the_lapsed_lease_and_fails_closed` fails with
     `left: 8 right: 1` (fragments written).
   - The DST stall leg fails with `left: Some(15) right: Some(6)` (last chunk asked for vs the
     stalled chunk).

   Both tests count puts, as suggested. The core guard test is red on the base too, by the puts
   count.
2. **Seeded Tier-0 DST coverage (all three T4 passes).** Property 9 in `network.rs`:
   - It runs `write::write_new_object` over the real gRPC `FanoutChunkStore`/`GrpcChunkStore` to 9
     madsim-tonic D servers (RS(6,3), 16 chunks).
   - Each D server takes writes one at a time, for a seeded duration (`Paced`, `:1134`), so
     fragment completions arrive asynchronously and out of order.
   - The clock is one madsim virtual clock (`PacedClock`) for stamps, renewals, the commit and
     the sweep.
   - A concurrent `write::sweep_expired_leases` task runs on a seeded cadence (`sweep_beside`,
     `:1342`).
   - Metadata is the existing simulated-TiKV model (`support/mod.rs`). Its reads and commits each
     take a network hop (`:365`, `:314-348`), so a sweep can land between a renewal's read-back
     and its commit.
   - A wrapper (`Ledger`, `:1247`) records the order commits applied in. The model's apply at
     `support/mod.rs:348` is followed by no await, so record order is apply order.

   Invariants asserted at every seed (`paced_put`, `:1402`):
   - **No lease revived**: no `pending:` key is written after the sweep reclaimed it (`:1481`).
   - **No publication over a reclaimed lease**: no sweep reclaims a lease of the object *before*
     its publication applies (`:1490`).
   - On Committed: every fragment of all 16×9 is on its D server, the object reads back
     byte-identical, and pending is empty.
   - On Conflict: nothing resolves, and a later sweep leaves pending empty (failed writes stay
     reclaimable).

   Legs:
   - **steady**: Committed, data phase ≥ 2 TTL, ≥ 4 sweeps ran beside it.
   - **stall**: Conflict, the sweep reclaimed ≥ 1 lease, and no chunk after the stall was asked
     for.
   - **brink**: a chunk's writes end 0–40 ms before the first lease's deadline, and the sweep
     ticks every ms across it.

   The 64-seed brink sweep reached **15 Committed, 49 Conflict, and 14 lease-conditional commits
   that read their leases live and lost them to a sweep before applying**. It asserts each of the
   three outcomes was reached at least once.

   Is the ordering invariant load-bearing? I made `metadata::renew_pending` blind (no read-back,
   no `require`) in a throwaway edit (reverted; not in the patch). Both property-9 tests then
   failed with `pending:… was leased again after the sweep reclaimed it`.

   An honest correction I made along the way:
   - My first draft asserted "Committed ⇒ the sweep reclaimed none of the object's leases". The
     base broke it **legitimately**: a sweep reclaimed leases that expired *after* the commit and
     before the release.
   - That is why the invariant is now stated over apply order.
   - My first pacing let the base's all-at-once fan-out finish in about 2 s, so the base passed
     the steady leg's outcome. The D servers are now throughput-bound (one lane each), which is
     what a slow server is.
3. **Gateway timing/topology boundary (sign-off decision, item 1).** Narrowed but not closed;
   see *Sign-off items*.
4. **Prior art (T4 item, item 2).** `gh` has no credentials in this sandbox ("gh auth login"),
   so I could not query PRs. Local merged history agrees with the brief:
   - `git log -i --grep=renew` over `write.rs`, `server/src/lib.rs` and `metadata/pending.rs`
     shows only multipart staging (`6a85eaa`, `79284d4`), #490's lapse guard (`b3ae23f`) and
     coordination commits.
   - `--grep=buffered` shows #490's commit-instant guard (`3130b60`) and its test suite
     (`fcdc051`).
   - No merged change adds renewal to a buffered path. Open and closed-unmerged PRs remain the
     human's to confirm.

## Why chunk-by-chunk, and what it costs

The base buffered paths wrote every fragment of every chunk at once (*base* `write.rs:238-260`).
Iteration 1 kept that concurrency and renewed as chunks completed.

**I did not take that route, and not because of cost.** Under one shared link, concurrent chunks
complete *together*, near the end of the data phase. So a throughput-bound data phase longer than
the TTL reaches its first progress point after every lease has lapsed: the defect remains in
exactly the real case. The DST steady leg shows it: on the base all 16 chunks finish together at
≥ 20 s (2 TTL) and the create answers `Conflict`. Concurrency also interleaves renewals with
in-flight fragment writes, the new concurrent path the T4 review flagged, and a refusal would
have to cancel outstanding writes. Writing chunks one after another turns steady byte progress
into evenly spaced progress points, which is the streaming path's model. Renewals then happen
with no fragment write in flight, and a refusal naturally stops the write.

**Cost, concretely.** Take P chunks, a per-chunk fan-out round trip L (the slowest of the n D
servers) and one metadata commit c.

- Metadata: unchanged. The base `intent` already did P sequential `put_pending` commits
  (*base* `write.rs:203-220`, `for chunk … .await?`). The patch adds one renewal commit per half
  TTL.
- Fragment writes, latency-bound backend: from ≈ L (all P·n puts at once) to P·L. At the
  gateway's 1 MiB default chunk, a single buffered PUT is at most 158 chunks (`MAX_MAP_CHUNKS`),
  so at most 158 rounds instead of 1.
- Fragment writes, throughput-bound backend: the same bytes cross the same links, so the total is
  roughly unchanged.

This is exactly what the streaming PUT, the S3 front door, already pays per chunk
(`stream_write_data`). Who is affected:

- The buffered `Gateway::put_object` serves only the CLI demo (`cli/demo.rs:17`) and in-process
  callers. Its own doc says it is not the S3 front door.
- `write_new_object` backs `wyrd put`.
- The throughput bench drives `write::write_fragments` directly (`benches/throughput.rs:124,135`),
  which is unchanged.

## Refuting my own test (forced)

- **(a) Genuine red? Yes.** With the production files reverted to `6f1e868` and the tests kept:
  - core test: 3/3 FAIL (outputs in the table above);
  - DST property 9: both FAIL;
  - gateway test: FAIL (`4 != 1`) with `put_object`'s base body.

  The carry-forward's mutant is caught by two tests, and a blind-renewal mutant by the DST
  invariant.
- **(b) Production path? Yes.**
  - The core test calls `wyrd_core::write::write_new_object` and `write_new_object_placed`
    themselves, over a real `RedbMetadataStore` and a real `FsChunkStore`. `SlowChunks` only
    advances the shared logical clock and counts puts, then delegates.
  - The DST calls `write::write_new_object` and `write::sweep_expired_leases` over real gRPC D
    servers.
  - The gateway test calls `Gateway::put_object`.
- **(c) Fixture includes the fault? Yes.**
  - The fault is a slow backend and a lapsed lease:
    - Core: every write advances the clock TTL/4, and the stall leg's first write advances it a
      full TTL.
    - DST: the stall leg holds a chunk 2 TTL and asserts the sweep *actually reclaimed* leases
      (`swept >= 1`). The brink leg asserts the race was actually lost at a commit on some seeds
      (14/64).
    - Gateway: a real 100 ms stall against a 50 ms TTL.
  - Nothing is curated out.

## Sign-off items (for the human; not external dependencies)

- **Gateway liveness at its real 30 s TTL is still inferred.** The new in-crate test (`lib.rs:1589`)
  proves the gateway's *wiring* red→green:
  - it calls the shared helper with its own clock and TTL (a wrong clock such as `|| 0`, or a
    wrong TTL, would write all 4 chunks and fail the test);
  - it stops at a lapsed lease;
  - it answers `Conflict`, publishes nothing, and leaves the lease for the sweep.

  It sets the private `lease_ttl_millis` from the crate's own `mod tests`. That adds no
  injection API, which stays out of scope per the brief, but say so if you count it as one.

  I deliberately did **not** add a wall-clock *progress* leg: its renewal margin is real time
  that CI load can eat. The stall leg cannot flake that way, because load only lengthens a stall.

  To validate by hand, add to that test module: a store sleeping 150 ms per fragment write,
  `with_chunk_size(16)`, `with_durability(EcScheme::None)`, `lease_ttl_millis = 1000`, and a
  16-chunk `put_object` (2.4 s, more than 2 TTL). Expect `Ok(())` and a byte-identical
  `get_object`, and `Err(Conflict)` on the base. Or, at the real 30 s TTL, sleep 4 s per write
  (about 64 s).
- **Out of scope, unchanged:** a single chunk whose own fragment writes take TTL/2 or longer
  (brief scope) still lapses, on every path.
- **Prior art:** PR-side confirmation (see item 4 above).
- **Docs currency:** I did not edit the living architecture doc. The patch adds no port, S3/API
  operation, RPC, CLI flag or persisted field. `lease_and_write` is an internal `wyrd-core`
  helper over existing traits, and the pending-entry format is untouched. §5's write protocol
  (`05-building-block-view.md:269-272`) stays true per chunk. If you want the renewal rule
  stated there, it is one sentence on step 1.

## Rubric self-review

- **One clock:** each new clock read says which source owns it.
  - `lease_and_write` doc: `now_fn` is the write's one clock, also used for the commit.
  - Gateway comment: `now_millis`, the gateway's one clock.
  - DST: `PacedClock` doc, madsim virtual time for stamps, renewals, commit and sweep.
  - No tokio timer, no second clock.
- **`#![forbid(unsafe_code)]`:** the new integration test has it.
- **No statics added:** all DST state is per instance.
- **Absent entries / no silent skip:** a refused renewal is an explicit `Conflict` and is never
  committed over. The sweeper tolerates only the model's documented lock-race `Err` (matched on
  its text, `support/mod.rs` "lock race") and asserts on any other error.
- **Await discipline:** no new kind of external await. The per-chunk fan-out is the same
  `try_join_all` the base used; the store's own timeouts bound it as before.
- **Test fidelity:** the DST uses the real gRPC client and server and the existing simulated-TiKV
  model, unmodified. `Paced` only delays, then delegates, and passes every error through.
- **`CommitOutcome` as `lease_and_write`'s return:** reuses the vocabulary `renew_pending` already
  answers in (`Conflict` = refused, nothing written). It is documented at `write.rs:415-420`. A
  reviewer may prefer a dedicated enum; that would be cosmetic.
