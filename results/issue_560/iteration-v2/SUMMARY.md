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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.8% — 145 of 158 instrumentable changed lines executed (floor 80%); 158 of 328 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.97s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #560 fix keeps progressing buffered PUTs alive beyond their lease TTL and passes functional checks; the required architecture update is missing, and sequential chunk scheduling needs a throughput decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The success and refusal boundaries are falsifiable: sustained completed-chunk progress must publish, while a full-TTL stall must fail closed; the single-chunk limitation is explicit (`brief.md:35`, `brief.md:53`, `brief.md:94`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix made both progressing writes return Conflict and the stalled write perform eight puts instead of one; all three assertions failed for the expected reasons (`reviewer-rerun.log:184`, `reviewer-rerun.log:218`). |
| C3 Change | PASS | All three buffered entry points share the streaming lease rule without changing the existing helper signatures or streaming refusal semantics (`crates/core/src/write.rs:421`, `crates/core/src/write.rs:479`, `crates/core/src/write.rs:551`, `crates/server/src/lib.rs:313`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed 28 targeted tests, including the seeded network races; a separate default-TTL gateway PUT committed after 32.830 seconds and read back identically (`reviewer-rerun.log:257`, `reviewer-checks.log:435`, `reviewer-checks.log:695`, `reviewer-probe.log:192`). |
| C5 Causal adequacy | PASS | Renewing the actual pending records removes the single-stamp cause while conditional renewal preserves revoked authority; this is lifecycle maintenance, not a capability probe hiding an eager side effect (`crates/core/src/write.rs:650`, `crates/core/src/metadata/pending.rs:234`). |
| T1 Structure | PASS | Lease policy has one owner in core, retains placement routing, and uses the caller's existing clock; the gateway adds no independent renewal implementation or dependency (`crates/core/src/write.rs:591`, `crates/core/src/write.rs:628`, `crates/server/src/lib.rs:313`). |
| T2 Shape | PASS | The private lease state groups the renewal invariant, public helper contracts explain failure, and fragment fan-out remains bounded to the current chunk (`crates/core/src/write.rs:402`, `crates/core/src/write.rs:591`, `crates/core/src/write.rs:628`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether losing cross-chunk concurrency is acceptable for buffered callers — a 16-chunk latency fixture took 30 ms through the previous calls versus 368 ms through the new helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:429`, `reviewer-probe.log:189`). |
| T4 Contribution | FAIL | Add the required living architecture update in this patch — the new public helper and changed buffered PUT lifecycle are documented only in Rust, leaving the architecture's write-path description unchanged despite the standing rule (`AGENTS.md:169`, `crates/core/src/write.rs:421`, `docs/design/architecture/05-building-block-view.md:82`). |
| T5 Judgment | PASS | The earlier coverage defects are addressed: the stall assertion now distinguishes stopping from merely losing at commit, and seeded tests exercise both race winners plus a conditional commit losing to reclamation (`crates/core/tests/buffered_lease_renewal.rs:277`, `crates/dst/tests/network.rs:1590`, `crates/dst/tests/network.rs:1636`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the completed-chunk progress guarantee and its operating limits — functional evidence now includes the real gateway clock/default TTL, but production workload suitability and the excluded slow-single-chunk case remain sign-off decisions (`brief.md:94`, `reviewer-probe.log:191`). |

**Required correction — architecture currency (P2).** Update the living write-path description in `docs/design/architecture/05-building-block-view.md:82` or `docs/design/architecture/06-runtime-view.md:20` to explain per-chunk intent/data, renewal of earlier leases, refusal after lapse, and sequential chunk scheduling. The public helper at `crates/core/src/write.rs:421` and buffered operation at `crates/server/src/lib.rs:300` change that lifecycle. `AGENTS.md:169` requires this documentation in the same PR; passing documentation lint establishes syntax, not currency. No production correctness failure was found.

**Throughput decision.** The independent probe compared the unchanged pre-fix `intent` + `write_fragments` calls with `lease_and_write`, using the same 16 RS(6,3) chunks, real filesystem storage, and an asynchronous 20-ms delay per fragment. Peak outstanding writes fell from 144 to 9, and measured data-phase duration rose from 30 to 368 ms (`reviewer-probe.log:189`). This deliberately latency-bound fixture demonstrates the scheduling cost; it does not estimate deployed throughput. The decision is whether that cost is acceptable for the buffered CLI/in-process paths. Separately, eight RS(6,3) chunks delayed 4.1 seconds each successfully exercised `Gateway::put_object` beyond its unchanged 30-second TTL, with byte-identical readback (`reviewer-probe.log:191`). The probe is retained in `pdca-reviewer-560-probe/src/main.rs` and uses the patched target crates without modifying them.

**Verification and gate disposition.** Source citations above were checked against `$PDCA_TARGET`; all four changed-file blob hashes match `patch.diff`, and the patch was restored after the red leg. Scratch work stayed inside this review directory.

- Independent reruns: three expected red failures; then 17 core tests, one gateway stall test, and 10 network DST tests passed. The network suite includes the 64-seed race-outcome assertion. Formatting, diff whitespace, the statics scanner, documentation lint, spelling, core/server clippy, and TiKV/server `tikv,etcd` feature clippy passed (`reviewer-rerun.log:238`, `reviewer-checks.log:1`, `reviewer-feature-checks.log:1`).
- Frozen full-CI evidence: the captured output completes with all checks passed (`gate-logs/C4-ci.log:6003`). The instance-scoped full wrapper was not independently replayed; the focused commands above were.
- Frozen diff-coverage evidence: 145/158 instrumentable changed lines executed, 91.8%; 170 changed lines were unscored. This is the recorded measurement, not an independent coverage rerun (`gate-logs/C4-diff-cov.log:1457`).
- Frozen batch-review evidence: three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). This advisory review independently identifies the documentation omission above.
- **T4 contribution-artifact audit: N/A.** The PR description is absent by design; the substantive audit is required at publish, not a missing-evidence finding (`gate-logs/T4-contribution.log:10`).
- The mutation row is **pending**, explicitly scheduled for the settled round; no mutation result is supplied or claimed here (`check-gates.json:69`).

**Prior art is checked by affected path.** GitHub default-branch history was retrieved for all four changed paths, and changed-file lists were checked for all 28 closed/unmerged PRs returned by the repository search (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:82`). The merged lease-conditional publication and commit-instant-clock changes explain the prerequisite behavior; no buffered renewal fix appeared in that history. The only overlapping closed/unmerged work was [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerning segmented chunk maps and closed for excessive scope; its two overlapping file patches do not implement this renewal change (`reviewer-prior-art.log:111`). No unresolved prior-art decision remains.

<!-- pdca:leaf-complete -->

### Advisory — adversary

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

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:421`: Update the living architecture for the new public `lease_and_write` operation and the buffered PUT lifecycle it now implements. All three buffered entry points now interleave per-chunk intent/data and renew outstanding leases, but this diff changes no architecture document; `docs/design/architecture/06-runtime-view.md:20` still describes staging without this renewal lifecycle. The rubric requires an architecture update alongside API-operation changes. Document the shared renewal rule, sequential chunk writes, and stop-on-lapsed-lease behavior in §6.1.

No introduced correctness bugs or actionable reuse/simplification/efficiency findings identified. Validation relied on the frozen gate evidence; tests were not rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, the commit point, and pending leases; boundaries: gateway/core writers ↔ D servers and zonal metadata, and writers ↔ custodian reclamation (§14.1–§14.2).

- No security findings or adverse security effect identified in this diff. The shared renewal path retains conditional renewal, stops buffered writes on refusal, and uses the caller's lifecycle clock (`crates/core/src/write.rs:430`, `crates/core/src/write.rs:658`, `crates/server/src/lib.rs:313`). Publication still requires live-lease and namespace preconditions; pending entries are released only after success (`crates/core/src/write.rs:484`, `crates/server/src/lib.rs:396`). These preserve §14.5 “Premature GC,” “Torn write / half-commit observable,” and “A write racing a bucket's deletion” (ADR-0011, ADR-0015, ADR-0046). The existing time-source gap remains as recorded in §14.9 (ADR-0024).
- Abuse-case coverage supports the preserved defences (§14.6–§14.7): the buffered stall regression asserts that writing stops and nothing publishes (`crates/core/tests/buffered_lease_renewal.rs:272`); seeded network tests assert no swept lease is revived or published over, and exercise both race outcomes plus a sweep between lease read-back and commit (`crates/dst/tests/network.rs:1471`, `crates/dst/tests/network.rs:1636`). No missing abuse-case test or threat-model update identified for this diff.

Read-only review of the target source and frozen gate evidence. The supplied logs report these tests and existing lease-lapse tests passing; no build or tests were run during this review. Advisory only.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The patch adds the public lease\_and\_write operation and changes the buffered PUT lifecycle, but the living architecture docs are not updated. | crates/core/src/write.rs:421 | check-review T4 Contribution \(FAIL\); check-advisory-code-review |
| HUMAN | P2 | Buffered paths now write chunks one after another instead of fanning out every fragment of every chunk at once, which costs latency on latency-bound backends; the brief did not ask for this. | crates/core/src/write.rs:429 | check-review T3 Runtime \(NEEDS-HUMAN\); check-advisory-adversary |
| HUMAN | P2 | The defect is only reachable in production on Gateway::put\_object, since both wyrd put CLI callers pass a constant clock \(0\), so the brief's claim that the fix repairs the wyrd put CLI overstates what changes. | crates/server/src/cli/store.rs:197 | check-advisory-adversary; deferred HUMAN finding from an earlier round |
| HUMAN | P2 | The new doc comments promise that a PUT whose chunks complete less than TTL/2 apart commits however long it runs, but on the gateway the metadata work in commit\_written before the commit instant can push past the lease. | crates/server/src/lib.rs:287 | check-advisory-adversary |
| IMPL | P3 | No test checks lease\_and\_write's Conflict return directly; a mutant returning Committed on a refused renewal passes all core tests because the #490 commit-time lease check catches it. | crates/core/src/write.rs:432 | check-advisory-adversary \(notes\) |
| IMPL | P3 | No test pins the TTL/2 renewal bound: the tests step at TTL/4 \(core\) and at most TTL/5 \(DST\), so a 3·TTL/4 renewal cadence would still pass. | crates/core/tests/buffered\_lease\_renewal.rs | check-advisory-adversary \(notes\) |

Proposed follow-up issues (IMPL P3):

* Add a direct test pinning lease\_and\_write's Conflict return on a refused renewal
* Add a regression pinning the TTL/2 renewal cadence for buffered and streaming PUTs

Notes: Both gating gates pass, and the reviewer and adversary both reproduced red→green, including the seeded DST races that answer iteration 1's T4 requests. I left out the §6 open items that are already settled. The two plan-review items \(streaming liveness band, fragment vs chunk progress\) were taken into the revised brief, which now defines both. The deferred concurrent fan-out concern is moot, because the patch writes chunks sequentially. That sequential choice is the throughput trade-off listed above. The only rebuild-routing item is the missing architecture doc update \(IMPL P2\). The builder argued no API operation changed, but the reviewer and the code-review advisory both require the update. Also note that the gateway test sets the private lease\_ttl\_millis from within its own crate's test module; the builder asks whether you count that as the out-of-scope injection. C5 mutants are still pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Decide whether losing cross-chunk concurrency is acceptable for buffered callers — a 16-chunk latency fixture took 30 ms through the previous calls versus 368 ms through the new helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:429`, `reviewer-probe.log:189`).
- [ ] Validation — fitness-to-purpose — Accept the completed-chunk progress guarantee and its operating limits — functional evidence now includes the real gateway clock/default TTL, but production workload suitability and the excluded slow-single-chunk case remain sign-off decisions (`brief.md:94`, `reviewer-probe.log:191`).
- [ ] **The fix only changes behaviour on one production path, and that path's success case is untested.** Item 1 of the round-1 sign-off ("accept the unexercised slow-gateway timing boundary"), with new evidence.
- [ ] **Chunk-by-chunk writes are a throughput trade-off the brief did not ask for.**
- [ ] **A new doc claim is false for the gateway.**
- [ ] `crates/core/src/write.rs:421`: Update the living architecture for the new public `lease_and_write` operation and the buffered PUT lifecycle it now implements. All three buffered entry points now interleave per-chunk intent/data and renew outstanding leases, but this diff changes no architecture document; `docs/design/architecture/06-runtime-view.md:20` still describes staging without this renewal lifecycle. The rubric requires an architecture update alongside API-operation changes. Document the shared renewal rule, sequential chunk writes, and stop-on-lapsed-lease behavior in §6.1.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] The streaming peer does not satisfy the liveness guarantee attributed to it. `brief.md:22–24` says only a stall longer than the TTL between chunks lapses; `brief.md:44–56` then requires the same progress/liveness property on streaming and buffered paths while `brief.md:80–81` forbids changing streaming behavior. On the target, `crates/core/src/write.rs:595` renews only after the half-TTL threshold, and `:617` resets that threshold only after renewal. With TTL=100 and chunk writes at times 0, 49, and 100, the second write does not renew the first chunk; the third encounters its expired lease although neither inter-chunk gap reaches the TTL (`crates/core/src/metadata/pending.rs:240–242`). Revise the invariant to state the bounded progress cadence actually guaranteed, consistently with the success criterion's TTL/4 bound, rather than treating unchanged streaming as proof of unrestricted progress-based liveness.
- [ ] The proposed success test collapses fragment progress into chunk progress and can approve a fix that still fails the gateway's default durability scheme. `brief.md:35–38` advances time per fragment but tests only `EcScheme::None`; `brief.md:103–105` names the streaming helper as the peer. That helper renews before a chunk, then awaits all of that chunk's fragments without another renewal (`crates/core/src/write.rs:548–559`, `:595–627`). The gateway defaults to RS(6,3), i.e. nine fragments per chunk (`crates/server/src/lib.rs:57–58`; `crates/core/tests/write_fanout.rs:100`). A single chunk whose nine fragment acknowledgments arrive at TTL/4 intervals takes 2.25 TTL with the required steady fragment progress, yet the peer's renewal placement lets its lease expire. Reusing that placement can pass both proposed multi-chunk, single-fragment tests while leaving this case broken. Define whether a progress point means a fragment acknowledgment or a completed chunk. If fragment acknowledgments count, require a deterministic single-chunk RS(6,3) regression and clarify how that obligation coexists with leaving streaming unchanged; otherwise explicitly narrow the promised outcome to chunk-level progress.
- [ ] The brief's production-reach claim doesn't hold. Under Defect and Production reach, the brief says the core helpers "back the `wyrd put` CLI". But both CLI callers pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`; constant at `crates/server/src/cli.rs:109`). With stamp 0, expiry 60 000 and commit at 0, the lease check at commit can never fail, so `wyrd put` never had this defect. After the patch, renewal is never due on those paths (0 < 30 000), so they behave exactly as before. The only caller with a real clock is `Gateway::put_object`, whose own doc says it "serves the CLI demo and in-process callers, not the S3 front door" (`crates/server/src/lib.rs:287`). Its only non-test caller is `cmd_demo`, which writes 11 bytes (`crates/server/src/cli/demo.rs:17`). The DST callers also pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). In short, the patch hardens a library property that no shipped path runs with a moving clock. That is worth having, but sign-off should not record it as fixing a user-visible `wyrd put` failure.
- [ ] With a real concurrent fan-out, the progress points the fix relies on may never arrive. `intent_and_write` starts every chunk's fragment writes at once (`crates/core/src/write.rs:310-314`), and the production gRPC fan-out places no client-side limit on in-flight puts (`crates/chunkstore-grpc/src/fanout.rs:159-169`). On a bandwidth-bound link the chunks share bandwidth and finish together near the end. Concrete case: a 158-chunk (158 MiB) `Gateway::put_object` at RS(6,3) is 1 422 concurrent puts. At about 4 MB/s its data phase takes about 40 s, and no chunk completes before the 30 s TTL. The first renewal then finds the original lease lapsed, and the PUT still answers `Conflict`. My scratch "lockstep" probe (every chunk in flight, first completion at 2×TTL) gets `Conflict` after 1 fragment. The brief's out-of-scope clause ("a single chunk whose own fragment writes take TTL/2 or longer") technically covers this, because with full fan-out every chunk's writes span the whole data phase. But the brief also says the test fixture "models a slow backend, which is how a real buffered PUT outruns its lease", and that is not accurate. `SlowChunks` (`crates/core/tests/buffered_lease_renewal.rs:62`) finishes each put on its first poll under `pollster`, so chunks complete one at a time, as on a backend that serializes writes. Capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee reachable in production. That is a design and scope decision: raise it as a follow-up issue, not an in-PR fix.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether losing cross-chunk concurrency is acceptable for buffered callers — a 16-chunk latency fixture took 30 ms through the previous calls versus 368 ms through the new helper; this measures a tradeoff, not production throughput (`crates/core/src/write.rs:429`, `reviewer-probe.log:189`).; `crates/core/src/write.rs:421`: Update the living architecture for the new public `lease_and_write` operation and the buffered PUT lifecycle it now implements. All three buffered entry points now interleave per-chunk intent/data and renew outstanding leases, but this diff changes no architecture document; `docs/design/architecture/06-runtime-view.md:20` still describes staging without this renewal lifecycle. The rubric requires an architecture update alongside API-operation changes. Document the shared renewal rule, sequential chunk writes, and stop-on-lapsed-lease behavior in §6.1.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
