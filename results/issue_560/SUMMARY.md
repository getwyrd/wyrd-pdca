# Result — issue 560 / buffered-put-lease-keepalive

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a buffered PUT whose data phase takes longer than the lease TTL always fails, and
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
- Success criterion: a buffered create through `write::write_new_object` **and**
  `write::write_new_object_placed`, with a data phase that runs past the TTL while making
  progress (logical time advances by **≤ TTL/4 per progress point**, total **≥ 2 × TTL**),
  returns `CommitOutcome::Committed`. The key resolves, the object reads back byte-identical,
  and its pending entries are released. RED on `origin/main` (both answer `Conflict`), GREEN
  with the fix. The three existing tests in `crates/core/tests/buffered_lease_lapse.rs` pass
  **unmodified**: a stall past the TTL with no progress still answers `Ok(Conflict)`, publishes
  nothing, and leaves the pending entries for the sweep.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make every buffered PUT path keep its pending leases live across its data phase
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 1800s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.6% — 259 of 271 instrumentable changed lines executed (floor 80%); 271 of 771 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.75s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #560 — keep buffered PUT leases alive during progressing uploads: the core fix passes red→green, with one test-premise concern and CI/runtime decisions outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Completed chunks define progress, both core helpers must publish after at least two TTLs, and stalled writes must fail closed; the boundaries and exclusions are falsifiable (`brief.md:37`, `brief.md:94`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the new regression retained, both slow-create legs returned Conflict instead of Committed; all 11 regression tests failed on assertions, not compilation (`reviewer-redgreen.log:57`, `reviewer-redgreen.log:111`). |
| C3 Change | PASS | All three buffered entry points reach the shared lease lifecycle without changing the existing helper signatures; the patch addresses the specified paths and updates living architecture (`crates/core/src/write.rs:550`, `crates/core/src/write.rs:622`, `crates/server/src/lib.rs:316`, `docs/design/architecture/06-runtime-view.md:22`). |
| C4 Verification (red→green) | NEEDS-HUMAN | Resolve the incomplete full-CI verdict — targeted red→green, gateway and seeded network checks pass independently, but the frozen CI run timed out after 1,800 seconds; its stalled suite passes independently, so the timeout is not established as a patch defect (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3852`, `reviewer-capacity-parallel.log:11`). |
| C5 Causal adequacy | PASS | Progress renews the authority needed by publication, while refused or late renewals stop both helpers and the gateway; deadline and commit-instant boundary tests pass, and no capability probe masks a load-time cause (`crates/core/src/write.rs:501`, `crates/core/src/write.rs:742`, `crates/core/tests/buffered_lease_renewal.rs:508`, `reviewer-gateway.log:179`). |
| T1 Structure | PASS | One runtime-independent lease state machine serves buffered and streaming callers, using each caller's existing clock and trait seams; no new shared mutable production global is introduced (`crates/core/src/write.rs:469`, `crates/core/src/write.rs:680`, `crates/core/src/write.rs:801`). |
| T2 Shape | PASS | Existing public helper signatures remain compatible, the new operation is documented, and independent pinned-toolchain formatting/clippy plus documentation lint pass (`crates/core/src/write.rs:535`, `crates/core/src/write.rs:605`, `docs/design/architecture/06-runtime-view.md:22`, `reviewer-clippy.log:283`). |
| T3 Runtime | NEEDS-HUMAN | Accept the eight-chunk window's latency cost for buffered callers — an independent 158-chunk, 20-ms asynchronous-ack fixture measured medians of 77.28 ms before versus 491.73 ms with the helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:431`, `reviewer-latency.log:4`). |
| T4 Contribution | FAIL | The frozen required multi-pass review has an unresolved test-premise concern, consolidated under T5; affected-path merged/closed prior art was checked, and the contribution-artifact audit is N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `reviewer-path-history-all.log:1`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Establish and assert completed-chunk cadence in the steady success fixture — independent per-server fragment queues do not guarantee its claimed sub-half-TTL progress, so unconditional Committed is not justified for arbitrary arrival orders; this is a test-design concern, not a reproduced failing seed (`crates/dst/tests/network.rs:1230`, `crates/dst/tests/network.rs:2018`, `reviewer-steady-schedule.log:12`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether completed-chunk progress, the bounded concurrency cost and the documented late-write limitation meet the intended workload — automated correctness checks do not settle that operational fit (`brief.md:94`, `docs/design/architecture/06-runtime-view.md:22`). |

The implementation concern is the steady DST test's unsupported progress premise, not a demonstrated production failure. Its nine servers each schedule fragments in arrival order, taking 1,250–2,000 ms per fragment against a 10,000-ms lease (`crates/dst/tests/network.rs:1085`, `crates/dst/tests/network.rs:1227`). With eight chunks in flight, cyclic arrival orders can put every chunk last on at least one server. At an allowed 1,500 ms per service, no complete chunk is available until 12,000 ms, despite continuing fragment progress. The source-level schedule calculation is recorded in `reviewer-steady-schedule.log:1`; it is explicitly **not** a replayed madsim seed. This schedule falls outside the brief's completed-chunk guarantee, so Conflict would be correct. The two frozen batch findings describe this same concern and should be treated as one test issue, without asserting that CI actually hit it.

The success fixture should establish a sub-half-TTL completed-chunk cadence, record/assert that premise, and retain asynchronous writes and concurrent GC. Arbitrary arrival ordering can remain in a separate safety scenario that permits Conflict and checks publication/reclamation invariants. The current steady test passed a 50-seed sweep, an additional 500-seed sweep, and fixed seeds 0–49 with 1–100-ms network latency (`reviewer-dst-steady.log:5`, `reviewer-dst-steady-500.log:6`, `reviewer-dst-network-config.log:5`). These passing samples limit the finding: no failing simulator seed was reproduced.

The behavioral evidence supports the bounded buffered-write fix. Independent execution used the supplied disposable target, stashed only tracked changes, retained the regression file, observed 11 assertion failures, restored the stash, and passed all 11 regressions plus the three unchanged lapse tests and four streaming-renewal tests (`reviewer-redgreen.log:114`, `reviewer-redgreen.log:142`, `reviewer-redgreen.log:159`, `reviewer-redgreen.log:169`). All three gateway timing tests passed (`reviewer-gateway.log:181`). All 12 network tests passed with `MADSIM_TEST_NUM=50`; the plain brink test additionally drives its own 64 fixed seeds (`reviewer-dst-all.log:16`, `crates/dst/tests/network.rs:2102`). The frozen 95.6% diff-coverage result scores 259 of 271 instrumentable changed lines; 500 other changed lines are unscored, so it is not blanket coverage (`gate-logs/C4-diff-cov.log:1370`, `gate-logs/C4-diff-cov.log:1395`).

Full CI remains incomplete, without evidence assigning its timeout to this patch. The frozen log reaches `request_capacity_planes` and stops with five tests running beyond 60 seconds (`gate-logs/C4-ci.log:3847`). That exact seven-test executable passed independently both serially and with its default parallel runner (`reviewer-capacity.log:14`, `reviewer-capacity-parallel.log:11`). The log establishes completed formatting, clippy, build and many tests; it does not establish completion of later CI stages. Instance-root gate wrappers were not available in the target, so their full frozen logs were read rather than treating wrapper absence as a defect. Independent `cargo +1.96.0 fmt --all -- --check`, clippy for core/server with all targets, documentation lint and `git diff --check` passed. Behavioral reruns used installed Rust 1.96.1; formatting and clippy used the repository's 1.96.0 pin (`reviewer-target.json:6`). The TiKV/server feature compilation is supported by its successful frozen clippy log, not a live-service claim (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

Prior art was checked by affected file path, including closed work. GitHub path-filtered commit history was inspected for all eight changed files (`reviewer-path-history-all.log:1`), alongside closed-PR searches by path (`reviewer-prior-art.json:1`). Merged [#565](https://github.com/getwyrd/wyrd/pull/565) and [#568](https://github.com/getwyrd/wyrd/pull/568) establish the lease-check/lapse-test predecessor. Closed, unmerged [#647](https://github.com/getwyrd/wyrd/pull/647) touches overlapping core/server/docs files but concerns segmented maps, was closed for excessive scope, and supplies no competing buffered-renewal fix. The publish-artifact audit is **N/A**: its log explicitly defers to the substantive publish rerun because the PR description is not drafted yet (`gate-logs/T4-contribution.log:10`). Mutation testing is pending for the settled round; no mutation result is claimed (`check-gates.json:73`).

The scope boundaries remain visible. Gateway tests exercise real wall time with test-local shorter TTLs, and network DST exercises RS(6,3), asynchronous publication, late renewals and GC; these are not a production workload benchmark. The patch documents the existing possibility that fragments arriving after expired pending evidence is retired remain without a record (`crates/dst/tests/network.rs:1701`, `crates/dst/tests/network.rs:1933`). The custodian sweep and slow progress within one chunk are explicitly excluded by the brief; this report does not turn that pre-existing limitation into an in-scope production defect. The CLI logical-zero clock is already a tracked deferral in #557 and is not re-raised (`crates/server/src/cli/put_get.rs:118`). No external service dependency is declared by the brief, and no live-service verification is claimed.

All repository source citations above refer to the supplied `$PDCA_TARGET`; bundle and reviewer-log citations refer to this review directory. The target matches the submitted tracked patch and new regression byte-for-byte after stash restoration (`reviewer-target.json:4`). No target-state caveat or source modification remains.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 560 / buffered-put-lease-keepalive

**What I re-ran.** I built a scratch copy of `$PDCA_TARGET` with the patch applied. `$PDCA_SCRATCH` is read-only in this sandbox, so the build went under `$TMPDIR` and has been removed.
- `cargo test -p wyrd-core --test buffered_lease_renewal`: 11/11 pass. `buffered_lease_lapse` (unmodified): 3/3. `stream_lease_renewal`: 4/4.
- `cargo test -p wyrd-core -p wyrd-server`: 1405 passed, 0 failed.
- `RUSTFLAGS=--cfg madsim cargo test -p wyrd-dst` with `MADSIM_TEST_NUM=50` (the CI count, `xtask/src/main.rs:1780`): every binary passes.
- Property-9 legs at fixed seeds 1–1000 each (steady, gate, brink): all pass.
- C4-verify's red leg is real for the binding legs: both helpers answer `Conflict` where `Committed` is expected (`gate-logs/C4-verify.log`).

## Findings

- NEEDS-HUMAN [human] — **The two gating T4 findings do not reproduce, and their premise does not hold in this harness.** The findings are at `crates/dst/tests/network.rs:1230/1231` in the frozen log; the code is now `crates/dst/tests/network.rs:1228` (`Pace::Steady`) and `:2014-2022` (the unconditional `Committed` assertion).
  - T4's claim: independent arrival orders can put a different chunk last on each D server, so the steady leg can return `Conflict` on valid seeds.
  - What I measured: the steady leg passes all seeds 1–1000. I traced `Pacer::received` at 33 seeds (3, 7, 100–130, 999). Each chunk's 9 RPCs reach all 9 D servers within about 1 ms, chunks arrive about 2 ms apart, and every D server sees the same chunk order. The first window's order, `[0,1,4,7,3,6,5,2]`, is the same at every seed.
  - So "a different chunk last on each D server" never arises in the first window, where it could matter.
  - Contrast: a Monte Carlo of the same `Steady` pacing, with the first window shuffled independently per D server, puts the first completion at or past the TTL in about 67% of runs. The leg's unconditional `Committed` therefore rests on a madsim delivery property that nothing asserts.
  - Production reaches the same order: each server's requests go out in the order the futures are polled, over one channel. So this is not a production defect.
  - Decision for the human: record the T4 finding as rejected with this evidence. Optionally, have the builder pin the dependency so a change to the harness fails with the right diagnosis rather than as a lease `Conflict`. Either assert that the per-server arrival order matches, or have `Pace::Steady` serve in chunk-id order.

- NEEDS-HUMAN [impl] — **A metadata error mid-write abandons in-flight fragment writes, which the new doc says cannot happen.**
  - The claim: `crates/core/src/write.rs:463-468` says "when this returns, no fragment write it started is still running". It excepts only a failing fragment write.
  - The gap: the `?` on `leases.lease(..)` (`write.rs:489`) and on `leases.renew_if_due(..)` (`write.rs:501`) returns at once and drops `writing`, with up to 7 chunks still in flight.
  - Concrete case: I wrote a probe with a redb wrapper whose renewal `commit` returns `Err`, a chunk store whose writes yield before finishing, and 24 one-byte chunks under `EcScheme::None`. `lease_and_write` returned `Err` with **9 fragment writes started and 2 finished: 7 abandoned**.
  - Why this is new: before #560 the buffered paths could not hit a metadata error while data writes were in flight. Intent ran before any write and the commit ran after all of them. This path is realistic: on TiKV a renewal that meets the GC's retire lock is an error, the "lock race" the new DST `Gc::pass` already expects on its own side.
  - Effect: a networked write whose RPC is dropped can still publish (`crates/chunkstore-grpc/src/server.rs:78-79`), after the PUT has already answered with an error. The gateway's `put_object` propagates this error with the same `?` (`crates/server/src/lib.rs:1908`).
  - Fix: either drain `writing` before propagating a metadata `Err`, as the `Conflict` path does at `:502-504`, or narrow the doc and the matching sentence in `docs/design/architecture/06-runtime-view.md:22`. In both cases add a failing-renewal test over a store that does not finish writes on first poll.

- NEEDS-HUMAN [human] — **The streaming path's late-renewal hole is declined without an issue reference.**
  - Where: `crates/core/src/write.rs:676` and `:796-800`, plus `docs/design/architecture/06-runtime-view.md:22` ("the streaming PUT … does not re-check yet").
  - What it means: a buffered PUT now fails closed when a renewal lands at or past the earliest expiry. A streaming PUT still relies on such a renewal, because it passes `|| now_millis`. So the brief's "one lease-keeping rule" invariant holds only partly, by design: the brief froze the streaming path.
  - Why it needs a human: the rubric (Reviewer protocol, *Out of scope*) wants a decline with an issue reference, but the "yet" carries no `#N`. A maintainer should open or link the tracking issue; it may already be among `deferred-findings.json`.

- NEEDS-HUMAN [human] — **C4-ci is UNVERIFIABLE because of the gate environment, not the patch (verdict provisional).**
  - The gate hit its 1800 s limit with 5 tests in `crates/server/tests/request_capacity_planes.rs` running over 60 s (`gate-logs/C4-ci.log:3847` onward).
  - With the patch applied, that binary passes here in 0.25 s. So do all of wyrd-core and wyrd-server (1405 tests) and the full wyrd-dst suite at 50 seeds. This looks like a gate-host networking hang (that test binds `127.0.0.1` listeners).
  - I did not re-run fmt, clippy, deny, conformance or the other crates' tests. The deterministic gate still needs a clean run.

- **The "11 tests ran red" headline overstates the red→green proof (no action needed).** Six of the 11 are red on `main` by construction, not because of #560:
  - The four commit-instant tests (`crates/core/tests/buffered_lease_renewal.rs:609`, `:694`, `:735`). Their clock flips on the third read; `main` reads twice, so its commit reads 0 and correctly publishes.
  - The two "lands at the deadline" legs. On `main` no renewal exists, and the clock only reaches TTL/2, so `main` correctly commits.
  - The legs that really show the defect or the new stop-early behaviour: the plain and placed slow-create legs, the just-under-half-TTL leg, the "just before the deadline" leg and the stall leg. The brief's binding legs are among them and fail for the right reason.

- **Mutation probes on the new lease logic.** No action needed; recorded so the next reviewer need not repeat them.
  - `lapses_at = lapses_at.min(expiry)` → `= expiry` (`write.rs:773`): survives every wyrd-core and wyrd-server test, because every core late-renewal test leases all chunks at one instant. The DST brink legs kill it at seed 1 (`network.rs:1844`, "published after a renewal that landed at or past its deadline"), and CI runs that tier.
  - Deleting the `Conflict`-path drain (`write.rs:502-504`): killed by `write::tests::a_refused_renewal_answers_conflict_and_stops_the_write` (`write.rs:1139`).

- **Attacks that failed:**
  - *Renewal rule.* With progress points less than TTL/2 apart, renewal always lands before expiry: `renew_at` is set to stamp + TTL/2, and the next progress point comes before stamp + TTL (`write.rs:715-750`).
  - *Window slides.* `lapses_at` stays a lower bound on every stored expiry as the window slides.
  - *Streaming equivalence.* `lease_write_chunk` behaves as before: after `renew_pending` succeeds, its `then()` reading (`now_millis`) is always below `lapses_at`, and the encode, lease and write order is unchanged.
  - *Gateway.* It runs the shared helper (`crates/server/src/lib.rs:1901-1912`), not a second copy.
  - *Empty plan.* A zero-chunk plan returns `Committed` immediately: `FuturesUnordered` is empty.
  - *TTL of 0 or 1.* It still fails closed at the first progress point, matching the old commit-time answer.
  - *Test fidelity.* The binding test drives the production `write_new_object` and `write_new_object_placed`, not a re-implementation.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:1230`, `crates/dst/tests/network.rs:2018`: The new steady DST fixture bounds fragment service time, but unconditionally requires the PUT to commit. Each D server independently queues eight chunks at 1.25–2 seconds per fragment; differing arrival orders can leave each chunk last on some server, so the first completed chunk can arrive after the 10-second lease expires. `Conflict` is correct for that schedule, making the test reject valid behavior. Make the success fixture guarantee and assert completed-chunk gaps below half a TTL while retaining a total duration above two TTLs; keep unrestricted ordering as a separate fail-closed scenario. The frozen T4 review reports the same issue; no failing seed was independently reproduced here.

No additional actionable correctness or reuse/simplification findings in this diff. Review used the target source and frozen gate evidence; no builds were rerun.
<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit point, pending leases. Boundaries: gateway/client ↔ D servers, gateway/client ↔ metadata, and custodian GC ↔ fragment storage (§§14.1–14.2).

No weakened production defence identified in this diff. Buffered renewal checks the same lifecycle clock after metadata work, refuses late renewals, and preserves lease-conditional publication. One threat-model currency finding:

- **Record the documented reclamation exception in the threat model.** `docs/design/architecture/06-runtime-view.md:22` now states that fragments arriving after GC retires their pending entry can remain without reclamation evidence; the new assertions at `crates/dst/tests/network.rs:1933` explicitly permit those leftovers. This qualifies §14.5 “Torn write / half-commit observable,” whose mitigation says failed-write chunks remain collectable, and §14.6's interrupted-write orphan-collection assertion. Update §14.9 with this limitation and its disposition, and qualify the corresponding mitigation/test description in §§14.5–14.7. The underlying GC behavior predates this patch; the finding is the mismatch between this diff's documented/tested boundary and the threat model, not a request to change GC here.

Reading review only, using the target source and frozen gate evidence; no builds or tests run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 7 HUMAN finding\(s\) held for the handover; but the rebuild cap \(max\_auto\_iters\) is spent.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batch review is red: the steady DST success leg asserts Committed unconditionally, but nothing in the test guarantees the sub-half-TTL completed-chunk cadence that would make Committed correct. | crates/dst/tests/network.rs:1230 | T4 batched multi-pass rubric review \(gating\); check-review T5; advisory code-review; advisory adversary |
| IMPL | P1 | A metadata error from lease\(\) or renew\_if\_due\(\) returns through \`?\` and drops up to seven in-flight fragment writes, contradicting the new doc claim that no started write is still running on return. | crates/core/src/write.rs:501 | advisory adversary |
| HUMAN | P1 | The full-CI gate \(cargo xtask ci\) is unverifiable because it hit its 1800 s timeout in request\_capacity\_planes, so fmt, clippy, deny, conformance and later stages have no frozen verdict. | gate-logs/C4-ci.log:3847 | C4 Wyrd gate \(cargo xtask ci\); check-review C4; advisory adversary |
| IMPL | P2 | The threat model \(§14.5–14.7, §14.9\) still claims failed-write chunks stay collectable, while the new runtime-view text and DST assertions explicitly allow late fragments with no reclamation record. | docs/design/architecture/06-runtime-view.md:22 | advisory security-review |
| HUMAN | P2 | The custodian GC late-write gap \(a fragment landing after the retiring pass's listing is kept with no record\) needs a tracking issue, the T4-related decline needs recording, and \`deferred: #N\` references need adding. | crates/dst/tests/network.rs:1933 | advisory security-review; build-notes sign-off item 1; deferred T4 blocker \(network.rs:1720\) |
| HUMAN | P2 | The streaming path still passes \`// now\_millis\` and does not re-check late renewals, so the brief's 'one lease-keeping rule' holds only partly, and the 'yet' carries no issue reference. | crates/core/src/write.rs:796 | advisory adversary; deferred HUMAN \(one lease-keeping rule / scope decision for streaming stale-instant\) |
| HUMAN | P2 | Accept or tune the eight-chunk window's latency cost: 77.28 ms before versus 491.73 ms with the helper on a 158-chunk, 20 ms-ack fixture. | crates/core/src/write.rs:431 | check-review T3 Runtime; deferred HUMAN \(throughput trade-off\) |
| HUMAN | P2 | On a bandwidth-bound link with concurrent fan-out, chunks may all complete near the end, so the progress points the fix relies on may not arrive before the TTL. | crates/chunkstore-grpc/src/fanout.rs:159 | deferred HUMAN \(earlier round\) |
| HUMAN | P3 | Sign-off should not record the fix as repairing a user-visible \`wyrd put\` failure: the CLI paths run on a frozen zero clock, and only Gateway::put\_object runs with a moving clock. | crates/server/src/cli/store.rs:197 | deferred HUMAN \(production-reach claim; brief overstates production path\) |
| HUMAN | P3 | The 'less than TTL/2 apart keeps the leases' promise does not hold once a renewal takes real time: a renewal that lands late now fails closed even for a progressing writer. | brief.md:56 | deferred HUMAN \(earlier round\) |

Notes: Both binding core legs \(plain and placed\) go red→green. The three unmodified buffered\_lease\_lapse tests and the streaming tests pass, and the gateway runs the shared helper. The red gates are a DST test-premise concern and an environmental CI timeout, not a failure of the criterion. Instead of fixing the test, the adversary suggests recording the T4 finding as rejected with its 1000-seed evidence. Pinning the premise \(assert same per-server order, or serve in chunk-id order\) satisfies both views. Two §6 \[human\] items are plan-review findings the brief already took: streaming liveness bound and RS\(6,3\) progress definition. Two deferred items appear superseded by this round's work and are left out: gateway success path untested \(gateway timing tests now pass\) and the false gateway doc claim \(docs corrected\). Size signal: 5 auto-iterations and a 133 KB patch, so the size and iteration backstops are near.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C4 Verification (red→green) — Resolve the incomplete full-CI verdict — targeted red→green, gateway and seeded network checks pass independently, but the frozen CI run timed out after 1,800 seconds; its stalled suite passes independently, so the timeout is not established as a patch defect (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3852`, `reviewer-capacity-parallel.log:11`).
- [x] T3 Runtime — Accept the eight-chunk window's latency cost for buffered callers — an independent 158-chunk, 20-ms asynchronous-ack fixture measured medians of 77.28 ms before versus 491.73 ms with the helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:431`, `reviewer-latency.log:4`).
- [x] T5 Judgment — Establish and assert completed-chunk cadence in the steady success fixture — independent per-server fragment queues do not guarantee its claimed sub-half-TTL progress, so unconditional Committed is not justified for arbitrary arrival orders; this is a test-design concern, not a reproduced failing seed (`crates/dst/tests/network.rs:1230`, `crates/dst/tests/network.rs:2018`, `reviewer-steady-schedule.log:12`).
- [x] Validation — fitness-to-purpose — Decide whether completed-chunk progress, the bounded concurrency cost and the documented late-write limitation meet the intended workload — automated correctness checks do not settle that operational fit (`brief.md:94`, `docs/design/architecture/06-runtime-view.md:22`).
- [x] **The two gating T4 findings do not reproduce, and their premise does not hold in this harness.** The findings are at `crates/dst/tests/network.rs:1230/1231` in the frozen log; the code is now `crates/dst/tests/network.rs:1228` (`Pace::Steady`) and `:2014-2022` (the unconditional `Committed` assertion).
- [x] **A metadata error mid-write abandons in-flight fragment writes, which the new doc says cannot happen.**
- [x] **The streaming path's late-renewal hole is declined without an issue reference.**
- [x] **C4-ci is UNVERIFIABLE because of the gate environment, not the patch (verdict provisional).**
- [x] `crates/dst/tests/network.rs:1230`, `crates/dst/tests/network.rs:2018`: The new steady DST fixture bounds fragment service time, but unconditionally requires the PUT to commit. Each D server independently queues eight chunks at 1.25–2 seconds per fragment; differing arrival orders can leave each chunk last on some server, so the first completed chunk can arrive after the 10-second lease expires. `Conflict` is correct for that schedule, making the test reject valid behavior. Make the success fixture guarantee and assert completed-chunk gaps below half a TTL while retaining a total duration above two TTLs; keep unrestricted ordering as a separate fail-closed scenario. The frozen T4 review reports the same issue; no failing seed was independently reproduced here.
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 1800s timeout
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- [x] The streaming peer does not satisfy the liveness guarantee attributed to it. `brief.md:22–24` says only a stall longer than the TTL between chunks lapses; `brief.md:44–56` then requires the same progress/liveness property on streaming and buffered paths while `brief.md:80–81` forbids changing streaming behavior. On the target, `crates/core/src/write.rs:595` renews only after the half-TTL threshold, and `:617` resets that threshold only after renewal. With TTL=100 and chunk writes at times 0, 49, and 100, the second write does not renew the first chunk; the third encounters its expired lease although neither inter-chunk gap reaches the TTL (`crates/core/src/metadata/pending.rs:240–242`). Revise the invariant to state the bounded progress cadence actually guaranteed, consistently with the success criterion's TTL/4 bound, rather than treating unchanged streaming as proof of unrestricted progress-based liveness.
- [x] The proposed success test collapses fragment progress into chunk progress and can approve a fix that still fails the gateway's default durability scheme. `brief.md:35–38` advances time per fragment but tests only `EcScheme::None`; `brief.md:103–105` names the streaming helper as the peer. That helper renews before a chunk, then awaits all of that chunk's fragments without another renewal (`crates/core/src/write.rs:548–559`, `:595–627`). The gateway defaults to RS(6,3), i.e. nine fragments per chunk (`crates/server/src/lib.rs:57–58`; `crates/core/tests/write_fanout.rs:100`). A single chunk whose nine fragment acknowledgments arrive at TTL/4 intervals takes 2.25 TTL with the required steady fragment progress, yet the peer's renewal placement lets its lease expire. Reusing that placement can pass both proposed multi-chunk, single-fragment tests while leaving this case broken. Define whether a progress point means a fragment acknowledgment or a completed chunk. If fragment acknowledgments count, require a deterministic single-chunk RS(6,3) regression and clarify how that obligation coexists with leaving streaming unchanged; otherwise explicitly narrow the promised outcome to chunk-level progress.
- [x] The brief's production-reach claim doesn't hold. Under Defect and Production reach, the brief says the core helpers "back the `wyrd put` CLI". But both CLI callers pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`; constant at `crates/server/src/cli.rs:109`). With stamp 0, expiry 60 000 and commit at 0, the lease check at commit can never fail, so `wyrd put` never had this defect. After the patch, renewal is never due on those paths (0 < 30 000), so they behave exactly as before. The only caller with a real clock is `Gateway::put_object`, whose own doc says it "serves the CLI demo and in-process callers, not the S3 front door" (`crates/server/src/lib.rs:287`). Its only non-test caller is `cmd_demo`, which writes 11 bytes (`crates/server/src/cli/demo.rs:17`). The DST callers also pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). In short, the patch hardens a library property that no shipped path runs with a moving clock. That is worth having, but sign-off should not record it as fixing a user-visible `wyrd put` failure.
- [x] With a real concurrent fan-out, the progress points the fix relies on may never arrive. `intent_and_write` starts every chunk's fragment writes at once (`crates/core/src/write.rs:310-314`), and the production gRPC fan-out places no client-side limit on in-flight puts (`crates/chunkstore-grpc/src/fanout.rs:159-169`). On a bandwidth-bound link the chunks share bandwidth and finish together near the end. Concrete case: a 158-chunk (158 MiB) `Gateway::put_object` at RS(6,3) is 1 422 concurrent puts. At about 4 MB/s its data phase takes about 40 s, and no chunk completes before the 30 s TTL. The first renewal then finds the original lease lapsed, and the PUT still answers `Conflict`. My scratch "lockstep" probe (every chunk in flight, first completion at 2×TTL) gets `Conflict` after 1 fragment. The brief's out-of-scope clause ("a single chunk whose own fragment writes take TTL/2 or longer") technically covers this, because with full fan-out every chunk's writes span the whole data phase. But the brief also says the test fixture "models a slow backend, which is how a real buffered PUT outruns its lease", and that is not accurate. `SlowChunks` (`crates/core/tests/buffered_lease_renewal.rs:62`) finishes each put on its first poll under `pollster`, so chunks complete one at a time, as on a backend that serializes writes. Capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee reachable in production. That is a design and scope decision: raise it as a follow-up issue, not an in-PR fix.
- [x] **The fix only changes behaviour on one production path, and that path's success case is untested.** Item 1 of the round-1 sign-off ("accept the unexercised slow-gateway timing boundary"), with new evidence.
- [x] **Chunk-by-chunk writes are a throughput trade-off the brief did not ask for.**
- [x] **A new doc claim is false for the gateway.**
- [x] **Scope decision for the fix above.** The same stale-instant renewal was already on the streaming path before this patch: `write.rs:745` goes through the same `renew_if_due`. The commit guard has a twin of it, `live_lease_guards` at `crates/core/src/metadata/pending.rs:264-282`, which is older and which this diff does not touch. Fixing it inside the shared `InFlightLeases` keeps the brief's "one lease-keeping rule" (`brief.md:68-70`), but it changes streaming behaviour, which the brief puts out of scope (`brief.md:94`). Fixing it only in `lease_and_write` stays in scope but lets the two paths' rules drift. Decide which, and whether the commit-guard twin gets a decline-with-issue reference.
- [x] **The brief overstates which production path this fixes, and the PR text should not repeat it.**
- [x] **The "one lease-keeping rule" is shared code, but buffered and streaming PUTs now behave differently, and there is no tracking issue.** The streaming path passes `|| now_millis` as the re-read (`crates/core/src/write.rs:789`), so its late-renewal check can never fire. The code says it "does not catch a late renewal yet" (`write.rs:664`, `:788`), and `06-runtime-view.md` says the same in §6.
- [x] **The patch does not deliver the brief's "less than TTL/2 apart keeps the leases" promise (`brief.md:56-60`) once a renewal takes any time at all.**
- [x] **The gating T4 blocker (`crates/dst/tests/network.rs:1720`) is real, but it cannot be closed honestly within this brief's scope.**

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up (issue_560): drain in-flight fragment writes before returning a metadata error from lease_and_write; add a failing-renewal test (write.rs ~489/501).
- Follow-up (issue_560): pin the steady DST leg's per-server arrival-order premise (assert it, or serve in chunk-id order) — the cause of the gating T4 red (network.rs:1228/2014).
- Follow-up (issue_560): tracking issue for the streaming path's missing late-renewal re-check ("does not re-check yet" has no #N).
- Follow-up (issue_560): tracking issue for the GC late-write gap, and update threat model §14.5–14.7/§14.9 to match 06-runtime-view.md:22.
- Follow-up (issue_560): bandwidth-bound fan-out and tuning the 8-chunk window's latency cost (77 ms → 492 ms fixture).
- Follow-up (issue_560): full CI timed out and mutants never ran — confirm the draft PR's GitHub CI is green before ready; PR text must not claim a `wyrd put` fix.
- Follow-up (issue_560): file all six follow-ups above in the getwyrd/wyrd "0.1 Alpha" milestone (#16).
