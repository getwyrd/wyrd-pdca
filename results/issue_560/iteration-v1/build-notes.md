# Build notes — issue 560 / buffered-put-lease-keepalive

Target: `getwyrd/wyrd @ main`, base `6f1e868` (the worktree `HEAD`). Line refs are written
`base:N` for `origin/main @ 6f1e868` and `patched:N` for the tree with `patch.diff` applied.
`patch.diff` applies cleanly to the base (`git apply --check --cached`).

## What changed and why

The defect: every buffered PUT path stamped its pending leases once, wrote all fragments, then
committed through the lease-conditional create (#490). Nothing renewed the leases in between,
so any data phase longer than the TTL committed over a lapsed lease and answered `Conflict`.

The fix applies **the streaming path's existing lease-keeping rule** to the buffered paths. The
rule is now one piece of code that both kinds of path call, so it cannot drift between them.

1. **The rule is extracted, unchanged, from the streaming path.**
   - `renew_due_leases` (`crates/core/src/write.rs` patched:727) is the renewal block that sat
     inline in `lease_write_chunk` (base:595-618), moved out verbatim:
     - same condition (`leased` non-empty and `now >= renew_at`);
     - same conditional `metadata::renew_pending` to `now + TTL`;
     - same `renew_at = now + TTL/2` on success.
   - It returns the `CommitOutcome` instead of building the error. Each caller decides how to
     report a refused renewal:
     - streaming keeps `Err(WriteError::LeaseLapsed)` (patched:676-682);
     - the buffered helpers answer `Ok(CommitOutcome::Conflict)`, which is their documented
       answer and what the three `buffered_lease_lapse.rs` tests pin.
   - `renew_after` (patched:703) gives the half-TTL cadence one source. It is used by the
     streaming arm (base:630 → patched:696), the renewal itself, and the buffered stamp.
   - The streaming path's behaviour is unchanged. All 4 `stream_lease_renewal.rs` tests and all
     5 `stream_lease_lapse.rs` tests pass. That includes the exact-deadline `<=` boundary test.

2. **New public `write::intent_and_write`** (patched:297-325) is Phases 1–2 for a buffered plan:
   - It stamps every chunk's lease from `now_fn()`.
   - It writes **every fragment of every chunk concurrently**: one `FuturesUnordered` holding a
     per-chunk `try_join_all`.
   - At each **progress point** (a chunk fully written, `written?` then patched:318) it reads
     `now_fn()` and calls `renew_due_leases` on all the plan's chunk ids. That matches the
     brief's definition of a progress point.
   - A refused renewal returns `Conflict`. That drops the in-flight puts, exactly as
     `try_join_all` already drops them on a failed put (`write_fragments`' fail-closed
     contract).
   - `FuturesUnordered` is already used in core (`read.rs:19`, `multipart/stage.rs:211`), so
     there is no new dependency.

3. **`write_chunk_fragments`** (patched:253) is the per-chunk fan-out, factored out of
   `write_fragments` (base:238-260). The placement lookup now exists once. `write_fragments`
   (patched:240) keeps its signature and semantics: everything is still in flight at once and
   it fails on the first error. It is now a `try_join_all` over per-chunk `try_join_all`s.
   Benches and tests still call it.

4. **`write_new_object` / `write_new_object_placed`** (patched:501-506 and :574-579) call
   `intent_and_write(…, &mut now_fn, …)` in place of `intent` + `write_fragments` (base:433-434
   and :502-503).
   - The public signatures are unchanged (`impl FnMut() -> u64` bound kept), so the CLI, the
     ~20 test files and the binding test compile as before.
   - The commit still reads `now_fn()` again (#490 commit-instant check retained).

5. **`Gateway::put_object`** (`crates/server/src/lib.rs` patched:311-322) calls the same
   `write::intent_and_write` with `now_millis`. That is the gateway's single wall-clock source,
   the same fn `commit_written` stamps the commit with (`lib.rs:1432` comment). There is **no
   separate copy** of the rule in the gateway.
   - A lapsed lease answers through `lost_commit` (patched:441). This is the `Conflict` arm of
     `commit_written` (base:414-422), extracted unchanged. So a stalled buffered PUT keeps its
     current answer:
     - `GatewayError::NoSuchContainer` if the container is lost;
     - `GatewayError::Conflict` otherwise.
   - `commit_written` now calls it too (patched:433).

6. **Docs currency.**
   - `docs/design/architecture/05-building-block-view.md:270`: the write protocol's Data step
     now states the lease-keeping rule and its fail-closed side. It is scoped to buffered and
     streamed objects, because multipart has its own protocol.
   - Module doc of `write.rs:5-7`, and the doc comments of the touched fns, including
     `lease_write_chunk`'s. That comment stated only the "stall ≥ TTL lapses" bound; it now
     states both bounds, as the brief observed.
   - `lint_docs.py`: OK. `typos`: clean.

## Rule-by-rule check against the brief's invariant (C-1)

- **Progress points < TTL/2 apart keep leases live through the commit.**
  - At each progress point either a renewal was due and succeeded (expiry = p + TTL), or
    `p < renew_at = r + TTL/2`, so expiry = r + TTL > p + TTL/2.
  - The commit follows the last progress point immediately in core. In the gateway it follows
    after a SHA-256 of the body and two metadata reads, far below TTL/2 = 15 s.
- **A stall ≥ TTL lapses and fails closed.** At the first progress point ≥ TTL after the last
  stamp, `renew_pending` refuses (`expiry <= now`, `pending.rs:240-242`), so nothing is
  committed and the pending entries stay for the sweep.
- **A lapsed lease is never revived.** The conditional renewal is unchanged.
- **One clock per lifecycle.**
  - Core reads only the caller's `now_fn`, the closure the commit reads.
  - The gateway reads only `now_millis`.
  - No tokio timer, no second clock.
- **One lease-keeping rule.** Streaming and all three buffered paths call `renew_due_leases` /
  `renew_after`.

## Alternatives considered and rejected (with costs)

1. **Chunk-serial buffered loop.** Write chunk i, renew if due, then chunk i+1.
   - The code is the same size: about 5 lines (`for chunk in &plan.chunks {
     write_chunk_fragments(..).await?; if renew_due_leases(..)? != Committed { return
     Ok(Conflict) } }`) against my ~8-line `FuturesUnordered` loop.
   - Rejected on behaviour, not size. It turns the data phase from one concurrent fan-out (all
     `chunks × n` fragments in flight) into `chunks` sequential round trips: 158 for the largest
     single PUT (`MAX_MAP_CHUNKS`). That breaks `write_fragments`' documented "the data phase
     costs one round trip, not n" (`write.rs` base:228-229).
2. **A background timer renewing the leases alongside the data phase.** Rejected:
   - a second clock (a tokio timer) inside the lease lifecycle (rubric, ADR-0009);
   - core is runtime-free;
   - the brief names this explicitly.
3. **Renew once, just before the commit.** Does not satisfy the criterion. With a 2×TTL data
   phase the lease has already lapsed by then, and the conditional renewal correctly refuses
   to revive it.
4. **Keep a hand-rolled renewal loop in `Gateway::put_object`.** That is the drift the brief
   rules out ("A second hand-rolled copy … does not restore the invariant").
5. **On a refused renewal, fall through to the commit and let its lease check answer.**
   Rejected because it is not fail-closed by construction:
   - the data phase stopped early, so some fragments were never written;
   - the gateway's clock is the wall clock;
   - an NTP step backwards between the progress point and the commit could make the commit's
     lease check pass and publish a chunk map naming unwritten fragments.

   Returning before the commit avoids that.
6. **Gateway answers `WriteError::LeaseLapsed`, as the streaming gateway path does.** Rejected
   because it changes the buffered gateway's current answer. Factoring `lost_commit` out keeps
   that answer exactly (~+10 lines in `lib.rs`).
7. **A longer TTL for buffered writes.** Out of scope (TTL values). It also doesn't bound a slow
   backend.

## Refute-your-own-test (forced)

- **(a) Genuine red?** **Yes.**
  - I reverted only the production files (`git checkout -- crates/core/src/write.rs
    crates/server/src/lib.rs docs/...`), kept the final test, and re-ran
    `cargo test -p wyrd-core --test buffered_lease_renewal`.
  - Result: `slow_buffered_create_keeps_its_leases_and_commits` and
    `slow_buffered_placed_create_keeps_its_leases_and_commits` FAILED (`left: Conflict, right:
    Committed`), exit 101.
  - The stall guard leg passes on both sides by design.
  - Re-applying the saved diff restored the tree byte-identical (`cmp`), and the test went
    green again.
  - The same red was also observed before any production edit (first red run).
- **(b) Production path?** **Yes.**
  - The test calls the real `write::write_new_object` / `write::write_new_object_placed`
    against a real `RedbMetadataStore::in_memory()` and a real `FsChunkStore` in a tempdir.
  - The only wrapper is `SlowChunks`. It delegates every `ChunkStore` method to the inner
    `FsChunkStore` and, after each fragment write lands, advances an `Arc<AtomicU64>` by the
    step. That is the brief's falsifiability model, not a re-implementation.
  - The read-back goes through the production `read::read_path` and verifies byte identity.
- **(c) Fixture includes the fault?** **Yes.**
  - The fault is "the data phase outruns the TTL". Each leg asserts its own premise first,
    `clock >= 2 × TTL` (`assert_published`), before asserting the outcome. So a fixture that
    silently stopped advancing the clock would fail, not pass vacuously.
  - 8 chunks × TTL/4 = 2 × TTL. The stamp reads 0, so the original lease expiry is TTL.
  - `EcScheme::None` gives one fragment per chunk, so each step is one progress point.

## Verification log

All runs used `timeout`. They are the brief's repro command plus the `cargo xtask ci` steps
scoped to the touched crates:

- `cargo test -p wyrd-core --test buffered_lease_renewal`:
  - base + test: 2 FAILED / 1 ok;
  - patched: 3 ok.
- `buffered_lease_lapse.rs` (3), `stream_lease_renewal.rs` (4), `stream_lease_lapse.rs` (5):
  all pass, **unmodified**.
- `cargo test -p wyrd-core -p wyrd-server`: **1392 passed, 0 failed**. This includes
  `gateway_lease_expiry.rs`, which reads the lease `put_object` now stamps through core.
- `cargo clippy -p wyrd-core -p wyrd-server --all-targets` (workspace lints, warnings denied):
  clean.
- `cargo fmt --all -- --check`: clean (I rustfmt'd the new test once).
- `python3 docs/publishing/tools/lint_docs.py`: OK. `typos` on the touched files: clean.
- Target commit hooks (`.pre-commit-config.yaml`):
  - no machine-local path in the patch;
  - `gitleaks stdin` over `patch.diff`: no leaks.
- Not run locally: full `cargo xtask ci` (the workspace-wide build, DST under madsim, deny,
  conformance). C4-ci runs it. DST already drives the restructured fan-out:
  - `crates/dst/tests/network.rs:345,403` call `write_new_object` over a real gRPC fan-out
    under madsim;
  - `crates/dst/tests/custodian.rs:588` calls `write_new_object_placed`.

  All of them use `|| 0` clocks, so the renewal never fires there. The renewal logic is
  deterministic and is bound by the new test.

## Environment note (not a NEEDS-HUMAN: the evidence is real)

- The lane's `Cargo.lock` pins crates missing from the host's `~/.cargo/registry`:
  - `tonic 0.14.11`, `hyper 1.13.1`, `hyper-util 0.1.22`;
  - `serde`/`serde_derive 1.0.230`, `serde_json 1.0.157`.

  These are the recent dependabot merges. My sandbox mounts `~/.cargo` read-only.
- So I built with `CARGO_HOME=$PDCA_SCRATCH/pdca-builder-560-cargo-home`: a local copy of the
  existing registry plus a `cargo fetch` from crates.io for the missing crates. The toolchain,
  lockfile and crates are the real ones; nothing was shimmed.
- The driver's gates run outside this sandbox, with a writable cargo home, so they will fetch
  the same crates themselves.

## Observations for sign-off (not defects in this patch)

- **The #490 helper tests now fail closed one step earlier.**
  - In `buffered_lease_lapse.rs`, the `stalling_clock(TTL)` legs still answer `Ok(Conflict)`,
    publish nothing, and leave the ledger, as the brief requires. The refusal now comes from
    the renewal at the first progress point (expiry `<=` now), not from the commit-instant
    check.
  - The commit-instant read (`commit_create(…, now_fn())`) is still in both helpers and is the
    backstop for any gap between the last progress point. It is pinned at its seam by
    `stream_lease_renewal.rs` `create_commit_refuses_at_exact_lease_deadline` /
    `create_commit_refuses_when_lease_swept`.
  - Through the helpers it is no longer *independently* bound. Binding it again needs a clock
    that moves between the last progress-point read and the commit read, which only a
    read-count clock or a metadata wrapper can do. I judged that too contrived for this slice.
    It may be worth a follow-up.
- **`wyrd put` (CLI) passes a constant `|| NOW_MILLIS` clock** (`cli/put_get.rs:124`,
  `cli/store.rs:197`). Renewal is never due there, so the CLI behaves exactly as before. Its
  logical-zero stamp is the existing #557 deferral, untouched here.
- **`Gateway::put_object` has no deterministic test.** It runs on the wall clock with a 30 s
  TTL, as the brief anticipated. Its coverage today:
  - it calls the same `write::intent_and_write` the binding test drives;
  - reading confirms that;
  - `gateway_lease_expiry.rs` still passes.

  `now_millis` is virtualised under madsim (`lib.rs:1433-1436`), so a seeded DST leg driving
  `put_object` over a sleeping chunk store would reach it without making the clock injectable.
  That is a possible follow-up, outside this brief's test file.
- **Throughput effect.** While a renewal's metadata round trip runs, the in-flight chunk
  futures are not polled. That happens at most once per TTL/2 (15 s on the gateway), so one
  metadata RTT is paused per 15 s of data phase.
- **Out of scope, as briefed.** A single chunk whose own fragment acks take ≥ TTL/2 (slow
  RS(6,3) acks) is not a progress point on any path. It is unchanged here, as it is for
  streaming.

## Self-review against the target's Review rubric

- **One clock per lifecycle.**
  - Each new clock read states its owner: `intent_and_write` doc (caller's `now_fn`, the
    commit's clock) and the gateway comment (`now_millis`, which the commit reads too).
  - No clock is mixed in.
- **Narrow seams / dependency direction.** The gateway uses only `wyrd_core::write`. No new
  trait or seam.
- **No new crate.** No new dependency.
- **No shared mutable global state.** The test's `Arc<AtomicU64>` is per-test.
- **Docs currency.** No port, RPC, CLI flag or persisted field changed. The architecture
  write-protocol text was updated anyway, because the guarantee is architectural.
- **Absent/unsupported entries.**
  - A swept lease makes the renewal refuse (explicit `Conflict`, the ledger left for the
    sweep).
  - A malformed pending value is an error from `renew_pending` (`?`).
  - No silent skip.
- **Transactions.** The renewal is one atomic conditional batch (existing `renew_pending`).
  The patch adds no new multi-step transaction.
- **Await discipline.**
  - No spawned tasks.
  - The fragment-put futures are dropped on abort, as before.
  - The renewal await is the same unbounded metadata await the streaming path has. Core takes
    no timer (ADR-0009).
- **Test fidelity.**
  - Real redb and a real `FsChunkStore`; the wrapper only delegates and ticks the clock.
  - The restructured concurrent fan-out stays under the existing seeded DST tests listed
    above.
