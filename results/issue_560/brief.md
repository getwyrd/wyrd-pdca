# Brief — issue 560 / buffered-put-lease-keepalive

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file.

- **Slug:** buffered-put-lease-keepalive
- **Track:** alpha
- **Defect:** a buffered PUT whose data phase takes longer than the lease TTL always fails, and
  a retry fails the same way. The buffered write paths stamp every chunk's pending lease once,
  at `now + ttl`, write all fragments, then commit with a lease-conditional create (#490) that
  is evaluated at the commit instant. Nothing extends the leases in between, so any data phase
  past the TTL commits over a lapsed lease and answers `Conflict`, even while the writer is
  making steady progress. The three buffered paths on `origin/main @ 6f1e868`:
  - `wyrd_core::write::write_new_object` (`crates/core/src/write.rs:418-447`): `intent` at
    `:433` stamps `now_fn() + lease_ttl_millis` once; `write_fragments` at `:434`; commit at
    `now_fn()` at `:435-443`. It backs the `wyrd put` CLI (`crates/server/src/cli/store.rs:182`,
    `cli/put_get.rs:109`; CLI TTL 60 s, `crates/server/src/cli.rs:110`).
  - `wyrd_core::write::write_new_object_placed` (`write.rs:485-515`): the same sequence.
  - `Gateway::put_object` (`crates/server/src/lib.rs:295-318`): stamps
    `now_millis() + self.lease_ttl_millis` once at `:301-302`, writes at `:303`, commits through
    `commit_written` (TTL 30 s, `lib.rs:123`).

  The streaming path does not have this defect, within a bounded cadence. `lease_write_chunk`
  (`write.rs:570-633`) renews the in-flight leases to `now + TTL` at the first chunk that
  arrives at or after `renew_at` (`:595`), then sets `renew_at` half a TTL out (`:617`). It
  refuses to revive a lapsed lease (`metadata/pending.rs:240-242`). So chunks that arrive
  **less than TTL/2 apart** always keep their leases, and a stall of **TTL or more** always
  lapses them. Between those two bounds a lapse is possible: with TTL = 100, chunks at 0, 49
  and 100 renew nothing at 49 and find the first lease expired at 100. (The function's doc
  comment, "a stall longer than the TTL between two chunks still lapses", states only the
  second bound.)
  **What counts as progress.** A progress point is **a chunk becoming fully written** (all of
  its fragments acknowledged), the unit the streaming path renews at. The buffered paths write
  every fragment of every chunk at once (`write_fragments`, `write.rs:238-260`,
  `try_join_all`), so a chunk is done when its last fragment is.
- **Success criterion:** a buffered create through `write::write_new_object` **and**
  `write::write_new_object_placed`, with a data phase that runs past the TTL while making
  progress (logical time advances by **≤ TTL/4 per progress point**, total **≥ 2 × TTL**),
  returns `CommitOutcome::Committed`. The key resolves, the object reads back byte-identical,
  and its pending entries are released. RED on `origin/main` (both answer `Conflict`), GREEN
  with the fix. The three existing tests in `crates/core/tests/buffered_lease_lapse.rs` pass
  **unmodified**: a stall past the TTL with no progress still answers `Ok(Conflict)`, publishes
  nothing, and leaves the pending entries for the sweep.
- **Falsifiability:** RED is deterministic on the plain cargo runner with an in-memory redb and
  an `FsChunkStore` in a tempdir. No service, no wall clock. The test wraps the chunk store so
  that each fragment write advances a shared logical clock (an `Arc<AtomicU64>`) by TTL/4, and
  passes `now_fn` as a closure reading that clock. That models a slow backend, which is how a
  real buffered PUT outruns its lease. Use `EcScheme::None` and a chunk size giving
  **≥ 8 chunks**, so the data phase advances the clock ≥ 2 × TTL. Under `EcScheme::None` each
  chunk has exactly one fragment, so one fragment write is one completed chunk, one progress
  point, TTL/4 apart: inside the TTL/2 guarantee. On `origin/main` the stamp
  reads 0 and the commit reads ≥ 2 × TTL ≥ expiry, so the create answers `Conflict` (checked
  against `write.rs:418-447` and the lease-conditional create at `write.rs:263-276`).
- **Invariant to restore:** **C-1** (`docs/principles.md` §5, active for *Storage lifecycle /
  reclamation* in §6). Every durable byte is, at every instant, protected by a record that names
  it or evidenced for reclamation, and no state is one nothing can exit. Applied here, on every
  PUT path (streaming and all three buffered paths): a writer whose progress points (completed
  chunks, see Defect) are **less than TTL/2 apart** keeps its in-flight leases live through the
  commit, and a writer that stalls for **TTL or more** between progress points loses them and
  fails closed. The band between TTL/2 and TTL is not promised either way, on any path; this
  is the guarantee the unchanged streaming path gives today. **A lapsed lease is never revived**
  (`crates/core/src/metadata/pending.rs:201-208`, #490). Today a buffered PUT whose data phase
  outruns the TTL is a state no retry can exit. Two in-tree rules bound the shape:
  - **One clock per correctness lifecycle.** Lease keeping reads the same clock the path
    already stamps and commits with: the caller's `now_fn` in `wyrd-core`, `now_millis()` in the
    gateway. Never a second clock or a tokio timer (`clippy.toml` header, AGENTS.md § Review
    rubric; `write.rs:651-656`: a clock closure "so a DST run still drives a deterministic
    logical clock", ADR-0009).
  - **One lease-keeping rule.** The buffered paths and the streaming path keep their leases by
    the same rule. A second hand-rolled copy in `Gateway::put_object` that can drift from the
    core helpers does not restore the invariant.

  **Plan-exit gate (lifecycle category).** (1) Scope names no mechanism. (2) No single-module
  guard satisfies it: three buffered paths in two crates (`wyrd-core`, `wyrd-server`) plus the
  streaming peer must hold the same property.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`. The batch's other briefs touch
  `crates/telemetry/**` (1264) and the metadata trait, backends, conformance suite and
  read-side walkers (674). 674 reads `write.rs:752+` (`sweep_expired_leases`) as a walker and
  may edit that function. This brief edits the PUT paths of `write.rs` above `:752`. Same file,
  different functions: git merges both, and with no wave ordering both build on `main`. If 674's
  Do edits lines next to this brief's, the second PR to merge rebases.
- **Surfaces:** data
- **Difficulty:** medium (two crates, three call paths, and a public helper pair used by about 20
  test files and the CLI)
- **Do model:** opus
- **Scope:** make every buffered PUT path keep its pending leases live across its data phase
  under the invariant above: `write::write_new_object`, `write::write_new_object_placed`, and
  `Gateway::put_object`. Keep the public signatures of `write_new_object` /
  `write_new_object_placed` as they are on `origin/main`: the CLI, about 20 test files and the
  binding test call them. If they must change, the new test will not compile on C4-verify's red
  leg (scored UNVERIFIABLE), so say so in `build-notes.md`. A stall past the TTL keeps its
  current answer, `Ok(CommitOutcome::Conflict)` from the core helpers, and nothing is
  published. /
  out of scope: the streaming path's behaviour (`stream_write_data`, `lease_write_chunk`): it
  may be reused but must not change; multipart (its own renewal protocol in
  `crates/core/src/multipart/`); the TTL values; making `Gateway`'s clock or TTL injectable for
  tests; the custodian sweep; **a single chunk whose own fragment writes take TTL/2 or longer**
  (e.g. one RS(6,3) chunk, the gateway default at `crates/server/src/lib.rs:57-58`, whose nine
  fragment acknowledgments trickle in slowly). Progress inside one chunk is not a progress
  point on any path, streaming included. Making it one would change the streaming rule, which
  this brief keeps fixed. If the reviewer or Do thinks that case matters, it is a follow-up
  issue raised at sign-off, not part of this fix.
- **Repro instruction:** on `origin/main`, write the test under Falsifiability as
  `crates/core/tests/buffered_lease_renewal.rs` and run
  `cargo test -p wyrd-core --test buffered_lease_renewal`. Both legs (plain and placed) fail
  with `Conflict` where `Committed` is expected.
- **External dependencies:** none
- **Test file:** `crates/core/tests/buffered_lease_renewal.rs` (NEW file;
  `#![forbid(unsafe_code)]`; one leg for `write_new_object`, one for `write_new_object_placed`
  with a one-server `Topology`, as `buffered_lease_lapse.rs:105-140` builds it). It must call
  only API that exists on `origin/main`. Write the clock closure so it is `Fn + Send + Sync`
  (an atomic read), so it compiles against today's `FnMut` bound and against any stricter one.
  The test shape to mirror is `crates/core/tests/stream_lease_renewal.rs` (redb + `FsChunkStore`
  + logical clock).
- **Production reach:** the binding test drives the two `wyrd-core` helpers, which back the
  `wyrd put` CLI. `Gateway::put_object` reads the wall clock with a fixed 30 s TTL, so no
  deterministic test reaches it at Check. It is covered because it must keep its leases through
  the same code the core helpers use (invariant above), which a reviewer confirms by reading,
  plus `cargo xtask ci`. If Do leaves the gateway on a separate copy, `build-notes.md` must
  say why, and that becomes a sign-off item.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer to
  mirror: the streaming path's lease keeping, `lease_write_chunk`, `crates/core/src/write.rs:584-633`
  (renew half a TTL ahead with `metadata::renew_pending`; a refused renewal aborts before more
  is written toward commit).
- **Prior-art check (triage cycles):** searched by path (`crates/core/src/write.rs`,
  `crates/server/src/lib.rs`, `crates/core/tests/buffered_lease_lapse.rs`) across merged history
  and open/closed PRs.
  - Merged: PR #565 "core: a lapsed pending lease can no longer publish an object" (#490)
    added the commit-instant lease check that makes the defect deterministic. `fcdc051` added
    `buffered_lease_lapse.rs` (the stall legs that must stay green). No merged change adds
    renewal to a buffered path.
  - Open: no PR touches these files.
  - Closed-unmerged: none relevant.
- **Disposition hint:** likely-fix
- **Plan-review response:** both findings taken, brief revised in place. The streaming path's guarantee is now stated as it is (progress points less than TTL/2 apart keep leases; a stall of TTL or more lapses them; the band between is not promised), and the invariant uses that bound. A progress point is defined as a completed chunk; a single chunk whose own fragment writes take TTL/2 or longer (e.g. slow RS(6,3) acks) is out of scope on every path, since covering it would change the streaming rule.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C4 Verification (red→green) — Decide whether to accept the unexercised slow-gateway timing/topology boundary — 25 targeted tests and feature compilation passed independently, but a Gateway PUT exceeding its real 30-second TTL remains inferred from shared code, and diff coverage produced no measurement; `brief.md:115`, `crates/server/src/lib.rs:311`, `gate-logs/C4-diff-cov.log:103`.; T4 Contribution — Confirm the affected-file merged and closed/rejected prior-art disposition — the brief records the search, but this one-commit snapshot has no remote or PR evidence to settle competing or previously rejected work; `brief.md:125`, `reviewer-target.log:1`.; T5 Judgment — Add the required seeded Tier-0 renewal/write/sweep regression — synchronous single-fragment tests leave the newly concurrent lifecycle unproved under reclamation interleavings; `AGENTS.md:203`, `crates/core/tests/buffered_lease_renewal.rs:68`, `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`.; The new "stop on refused renewal" early return at `crates/core/src/write.rs:318-322` is untested. I replaced it with `let _ = renew_due_leases(..).await?;` (keep writing), and every test in `buffered_lease_renewal` and `buffered_lease_lapse` still passed. The reason: the lease check at commit (#490) answers `Conflict` anyway. So the guard test `stalled_buffered_create_still_fails_closed` (`crates/core/tests/buffered_lease_renewal.rs:237`) passes before the fix, after it, and under the mutant. It never checks the promise that "the write stops there" (`write.rs:293`). I measured it with a put counter on the stall case: 8 of 8 fragments are written before the fix and under the mutant, 1 of 8 with the fix. Suggested fix: count puts in `SlowChunks` and assert the stalled create stops after its first chunk. That also turns the guard test red→green.; The gating T4 review is red: all 3 passes ask for seeded Tier-0 DST coverage (`gate-logs/T4-batch-review.log`). The rubric backs this: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage". The patch does add a new interleaving: metadata renewals (`crates/core/src/write.rs:727`) awaited between the completions of a concurrent fragment fan-out. No seeded DST test runs a moving clock through any buffered path, because both DST callers pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). The harness to add one already exists: `crates/dst/tests/network.rs:335-360` runs `write_new_object` over a real gRPC `FanoutChunkStore` under madsim. A new test there with a madsim clock closure, slow D servers and a concurrent `sweep_expired_leases` would cover renewal racing the sweep, and the concurrent-completion case above. I could not produce a failing interleaving (out-of-order completion held), so this is a coverage gap, not a known bug.; `crates/core/tests/buffered_lease_renewal.rs:176`: Add seeded Tier-0 coverage for the concurrent renewal loop at `crates/core/src/write.rs:315`. These regression tests run `FsChunkStore` under `pollster`, where filesystem operations execute inline (`crates/chunkstore-fs/src/lib.rs:242`), with synchronous redb metadata. They therefore never exercise renewal while other writes are suspended, renewal racing a custodian sweep, or cancellation of outstanding writes after renewal refusal. Existing DST callers use fixed clocks and do not reach renewal (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`). Keep the useful red→green tests and add a seeded scenario with asynchronous chunk completions, one advancing clock, and a concurrent sweep; assert byte-identical publication while leases remain live and no publication or lease resurrection when reclamation wins. This is the rubric's required coverage for a new concurrent path, also identified in the frozen T4 batch-review evidence.; `crates/core/tests/buffered_lease_renewal.rs:176`, `crates/core/src/write.rs:315`: Missing seeded abuse-case coverage for buffered renewal racing reclamation. The new loop renews leases while other fragment writes can remain in flight, but the added tests use single-fragment chunks and synchronous FsChunkStore/redb operations under `pollster`, with no concurrent sweep. Existing DST helper calls use a fixed clock (`crates/dst/tests/network.rs:354`, `crates/dst/tests/custodian.rs:601`), so they never reach renewal. Add seeded Tier-0 coverage using one advancing clock and interleaving chunk completion, renewal and reclamation; assert that referenced fragments survive, expired/swept leases cannot publish, and failed writes remain reclaimable. This is the missing evidence for §14.5 “Premature GC” and “Torn write / half-commit observable,” and §§14.6–14.7 (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether losing cross-chunk concurrency is acceptable for buffered callers — a 16-chunk latency fixture took 30 ms through the previous calls versus 368 ms through the new helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:429`, `reviewer-probe.log:189`).; `crates/core/src/write.rs:421`: Update the living architecture for the new public `lease_and_write` operation and the buffered PUT lifecycle it now implements. All three buffered entry points now interleave per-chunk intent/data and renew outstanding leases, but this diff changes no architecture document; `docs/design/architecture/06-runtime-view.md:20` still describes staging without this renewal lifecycle. The rubric requires an architecture update alongside API-operation changes. Document the shared renewal rule, sequential chunk writes, and stop-on-lapsed-lease behavior in §6.1.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent expired authority from being renewed after metadata latency — the independent probe starts renewal at 60, applies it at 110 over expiry 100, and still publishes (`crates/core/src/write.rs:488`, `crates/core/src/write.rs:684`, `reviewer-renewal-probe.log:2`).; T3 Runtime — Accept the eight-chunk window’s latency cost for buffered callers — a 158-chunk asynchronous 20-ms-ack fixture measured medians of 76.48 ms before versus 473.43 ms with the helper; this is not a production benchmark (`crates/core/src/write.rs:432`, `reviewer-latency-probe.log:6`).; T5 Judgment — Exercise refusal after server-side writes have begun, with byte reclamation — client-side pre-dispatch sleeps and a metadata-only sweep cannot prove cancellation leaves remote writes reclaimable (`crates/dst/tests/network.rs:1219`, `crates/dst/tests/network.rs:1418`, `crates/dst/tests/network.rs:1526`).; **T4's blocking finding is real, and it is a regression this patch introduces on the buffered paths, not old debt.** Location: `crates/core/src/write.rs:488`, which reaches `renew_if_due` at `write.rs:676` and then `metadata::renew_pending` at `crates/core/src/metadata/pending.rs:221-247`.; **The DST property-9 test cannot see the failure above, and its "fragments survive" assertion can never fail.**; `crates/core/src/write.rs:488`: The new buffered renewal samples `now_fn()` before asynchronous metadata work, and `renew_if_due` uses that unchanged instant throughout `renew_pending` (`crates/core/src/write.rs:684`, `crates/core/src/metadata/pending.rs:234`). A lease expiring at 100 can therefore be checked against 60 and renewed to 160 by a batch that only lands at 110. With expired-pending reclamation enabled, GC can observe the expired lease at 105 and subsequently delete its acknowledged fragments (`crates/custodian/src/gc.rs:554`, `crates/custodian/src/gc.rs:883`); the renewal's value CAS can still succeed because GC deletes bytes before removing the pending entry. A buffered commit at 120 then accepts the renewed lease, whereas the old buffered path would reject the original expiry. Fail closed if renewal crosses the previously protected deadline, using the same lifecycle clock, and add a seeded regression with delayed metadata renewal and actual fragment reclamation. The current DST sweep only removes ledger entries and cannot expose this byte-deletion interleaving.; `crates/dst/tests/network.rs:1219`: The new cancellation scenario sleeps before calling the gRPC store, so its stalled futures can be abandoned without ever reaching a D server. `Flight::drop` decrements the local counter unconditionally (`crates/dst/tests/network.rs:1161`), making the zero-in-flight assertion at `crates/dst/tests/network.rs:1527` insufficient to establish the claimed server-side cleanup. Production explicitly permits a blocking publication to outlive cancellation of its RPC handler (`crates/chunkstore-grpc/src/server.rs:78`). Add a seeded case that parks a write after server receipt, triggers the new renewal-refusal return, then releases the parked write and verifies no publication and continued reclamation evidence for any late fragments. This would exercise the cancellation boundary introduced by the new early return.; **Buffered renewal can cross expiry without failing closed.** `crates/core/src/write.rs:488` samples the clock before the asynchronous renewal; `crates/core/src/write.rs:684` passes that fixed instant through the reads and commit in `crates/core/src/metadata/pending.rs:234`. If metadata I/O crosses the previous expiry, unchanged pending bytes still satisfy the CAS, allowing renewal after the lease became reclaimable. With `ExpiredPendingPolicy::Reclaim`, GC can classify and delete acknowledged fragments before removing their pending keys (`crates/custodian/src/gc.rs:554`, `crates/custodian/src/gc.rs:883`, `crates/custodian/src/gc.rs:613`); renewal and subsequent publication can therefore succeed over missing bytes. This patch introduces that renewal exposure into the buffered paths. The deployed default `Defer` limits the byte-deletion exposure (`crates/custodian/src/gc.rs:439`). Require validity across the renewal operation or fencing against reclamation, and add seeded expiry-during-metadata-I/O coverage with actual byte GC: the new sweep fixture only removes pending keys (`crates/dst/tests/network.rs:1418`). **Threat model:** §14.5 “Premature GC” and “Torn write / half-commit observable”; §§14.6–14.7 lease-expiry/GC tests (ADR-0011, ADR-0015, ADR-0024).; **Missing abuse-case coverage for remote writes surviving renewal refusal.** `crates/dst/tests/network.rs:1219` injects the stall before dispatching the RPC, and its D-server store publishes synchronously (`crates/dst/tests/network.rs:167`). Thus the abandonment assertion does not establish safety for an already-accepted RPC whose server-side work outlives the new return-and-drop path (`crates/core/src/write.rs:488`). The refusal check only verifies that pending entries disappear (`crates/dst/tests/network.rs:1615`), not that late fragments remain evidenced and collectable. Add a seeded case with server-side work outstanding when renewal is refused, allow that work to settle, and verify no publication, no lease resurrection, and continued reclamation evidence for any late bytes. **Threat model:** §14.5 “Torn write / half-commit observable” (failed-write chunks remain collectable), and §§14.6–14.7 interrupted-write/GC tests (ADR-0009, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the eight-chunk window's latency cost for buffered callers — a 158-chunk, 20-ms asynchronous-ack fixture measured medians of 75.47 ms before versus 499.39 ms with the helper; this is a tradeoff measurement, not production throughput; `crates/core/src/write.rs:419`, `reviewer-probes.log:110`.; T5 Judgment — Add regression coverage for expiry after the final progress check — both existing stall tests now exit before the commit clock read, leaving the helper's fresh-commit-time contract unprotected; `crates/core/tests/buffered_lease_lapse.rs:49`, `crates/core/src/write.rs:539`, `reviewer-probes.log:114`.; **The T4 blocking finding is real: no test checks the buffered helpers' commit-instant lease check (#490) any more.** I replaced the commit-instant `now_fn()` with `0` at `crates/core/src/write.rs:551` and `:623`. That is exactly the #490 regression: the commit is judged at the stamp instant. The mutant **survives every test**: 747/747 `wyrd-core`, 652/652 `wyrd-server`, and 12/12 `wyrd-dst --test network` (madsim, default seed; the network suite includes the three new property-9 tests).; `crates/core/src/write.rs:539` and `crates/core/src/write.rs:611`: the new renewal-refusal returns bypass the commit-time clock regression coverage. `stalling_clock` (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on its second read, which now occurs at the progress check (`crates/core/src/write.rs:492`). Both existing stalled-create tests therefore return before `commit_create`; they no longer detect either helper passing an earlier timestamp to that call. Add companion tests for both helpers with a one-chunk write whose clock stays at zero through the lease and final progress check, then reaches the expiry only at the commit read. Assert `Conflict`, no published key, and retained pending entries, plus a successful expiry-minus-one boundary. Keep the existing tests unchanged. This confirms the frozen T4 batch-review finding against the target source; it is a coverage regression, not an observed production failure.; **Restore abuse-case coverage of expiry at the commit instant.** The new progress-point clock read and refusal at `crates/core/src/write.rs:492` make both existing stalled-create tests stop before `commit_create`: their clock (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on every read after the lease stamp. Consequently, those tests no longer protect the separate commit-time readings at `crates/core/src/write.rs:551` and `crates/core/src/write.rs:623`. Add companion cases for both buffered helpers where leases remain live through the final progress check but expire before the commit-time reading; assert `Conflict`, no namespace publication, and retained pending entries. Keep the existing stall tests unchanged. This is a coverage regression, not an observed fail-open implementation; the frozen T4 review independently identifies it. **Threat model:** §14.5 “Premature GC of a still-referenced fragment” and “Torn write / half-commit observable”; §§14.6–14.7 lease-expiry/atomicity abuse cases (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Accept the eight-chunk window’s latency cost for buffered callers — a 158-chunk asynchronous 20-ms-ack fixture measured medians of 78.50 ms for the unbounded phase sequence versus 510.56 ms for the new helper; this measures a tradeoff, not production throughput; `crates/core/src/write.rs:431`, `reviewer-latency.log:30`.; T5 Judgment — Exercise staggered late fragments while GC continues — stopping GC before parked writes land excludes pending-entry retirement between fragments, so the claimed late-write reclaimability remains unproved; `crates/dst/tests/network.rs:1234`, `crates/dst/tests/network.rs:1720`, `crates/dst/tests/network.rs:1894`.; **Two safety-critical early returns are not covered by any test; removing either one lets a torn object be published.** The locations are `crates/core/src/write.rs:613-617` (the placed helper) and `crates/server/src/lib.rs:314-325` (the gateway). In both, I replaced the `if lease_and_write(..) != Committed { return .. }` check with `let _ = lease_and_write(..).await?;`.; **Two CLI comments are now wrong.** `crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` say "Both clock reads return the CLI's fixed logical zero". `write_new_object` now reads the clock once per chunk lease (`write.rs:483`), once per completed chunk (`:494`), and again at the commit. Behaviour is unchanged, because a clock fixed at 0 never reaches `renew_at`; only the comment needs updating.; `crates/dst/tests/network.rs:1720`: The new late-write reclamation test excludes the overlap it needs to cover. GC stops at 1.5 TTL, before parked writes publish at 2 or 2.25 TTL; each parked chunk's fragments share one publication time (`crates/dst/tests/network.rs:1234`). The reclamation assertions then run another GC pass only after every write has landed (`crates/dst/tests/network.rs:1907`). This cannot detect GC reclaiming early fragments and retiring their chunk's pending entry before remaining fragments arrive, leaving those late bytes without reclamation evidence. Add a seeded case with staggered fragment publications within a chunk and GC active through the late arrivals; assert no object publication and that every late fragment remains evidenced or is reclaimed. This confirms the test gap recorded in the frozen T4 review; it is not an independently reproduced production failure.; **Missing abuse-case coverage for reclamation racing late fragment publication after renewal refusal.** `crates/dst/tests/network.rs:1720` stops GC before parked writes publish, and `crates/dst/tests/network.rs:1234` schedules every fragment of a parked chunk at the same instant. The reclaimability assertion at `crates/dst/tests/network.rs:1894` therefore excludes GC running between partial publication and the remaining fragments landing. This matters for the new return-and-drop path at `crates/core/src/write.rs:495`: accepted remote writes can continue after cancellation (`crates/chunkstore-grpc/src/server.rs:78`), while GC retires a chunk's pending entry after reclaiming its visible fragments (`crates/custodian/src/gc.rs:613`). Add seeded coverage with staggered fragment publication and GC continuing across refusal and late completion; require no object publication and reclamation evidence plus eventual collection for every late fragment. Scope this finding to the new cancellation path's missing test, not a proven new GC implementation defect. The frozen T4 review independently identifies this gap. **Threat model:** §14.5 “Torn write / half-commit observable” (failed-write chunks remain collectable), and §§14.6–14.7 interrupted-write/GC abuse cases (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
