# Result — issue 1274 / failed-put-leaves-no-write-running

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a metadata call fails in the middle of a buffered PUT, the PUT answers with an error
  while some of its fragment writes are still on their way. `lease_and_write`
  (`crates/core/src/write.rs:472-511`) waits out the chunks in flight when a lease renewal is *refused*
  (`:504-508`). When `leases.lease(..)` (`:492`) or `leases.renew_if_due(..)` (`:504`) returns an `Err`,
  the `?` returns at once and drops up to eight chunks' writes. A dropped network write can still land on
  the D server after the client was told the PUT failed. The function's doc says the opposite: "when this
  returns, no fragment write it started is still running" (`:466-471`).
- Success criterion: when `lease_and_write` returns because a metadata call failed, it has waited for
  every chunk it had started: each call it made to the chunk store has answered. The one exception is the
  existing one, inside a single chunk: when one of a chunk's fragment writes fails, that chunk ends at once
  and the calls for its other fragments are dropped (`write.rs:260-284`). A new test, `crates/core/tests/buffered_metadata_fault_drains.rs`,
  uses a chunk store whose writes yield several times before they finish and that counts writes started
  and finished, and a metadata store that fails on cue:
  (a) a renewal whose read fails, and one whose commit fails: started equals finished on return;
  (b) a lease of a new chunk that fails while others are in flight: the same;
  (c) in both, the error returned is the metadata error, also when one of the writes waited for fails too.
  That failure does not end the wait: every fragment write of every **other** chunk in flight has still
  finished on return. This case uses chunks of several fragments (RS), with the failing write in one chunk
  and slower writes in the others. (a) and (b) run with several fragments per chunk as well as with one;
  (d) no chunk is leased or dispatched after the fault;
  (e) unchanged: a refused renewal still answers `Conflict` after waiting, and a failing fragment write is
  still returned at once.
  The function's doc, and `docs/design/architecture/06-runtime-view.md` section 6.1 where it describes the
  end of a buffered write, say exactly this. They keep the exception in (e), name the one inside a chunk,
  and promise only what the client can know: the calls have answered. They do not say that nothing can
  still reach a D server. The writes carry no deadline (`write.rs:282`, `crates/traits/src/lib.rs:1510`), so
  one that ended in a timeout or a transport error may still land there
  (`crates/chunkstore-grpc/src/client.rs:422-429`), and a metadata error that is returned hides such a
  failure. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how the buffered data phase ends when a metadata call fails. The wait stays bounded the way
  every fragment write's await is, by the chunk store. / out of scope: a failing **fragment write** with no
  metadata fault, which still returns at once (the documented exception); how one chunk ends when one of its
  own fragments fails, with or without a metadata fault; a deadline on these writes, or any promise about a
  D server that goes on after the client's call has failed; the streaming path, which has nothing in flight between
  two chunks; the leases left for the sweep; a caller that drops the whole PUT.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 86 of 86 instrumentable changed lines executed (floor 80%); 86 of 206 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.81s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1274 fix for buffered PUTs returning before outstanding writes finish after metadata errors passes technical review; prior-art clearance and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required completion guarantee, metadata-error precedence, cancellation exceptions, and subsequent timeout corrections are explicit and testable; `brief.md:12`, `brief.md:47`, `brief.md:96`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production patch reproduces premature return with 8 writes begun and 1 answered; two regression tests fail for behavioral assertions, not compilation; `review-evidence/core-red.log:20`, `review-evidence/core-red.log:36`. |
| C3 Change | PASS | The public lease API remains compatible, exactly one test file is added, and the living contract covers the requested behavior and exceptions; `target/crates/core/src/write.rs:523`, `target/docs/design/architecture/06-runtime-view.md:24`, `review-evidence/target-integrity.log:17`. |
| C4 Verification (red→green) | PASS | Restoring the patch makes all six regressions and fourteen existing lease tests pass; independent RPC and simulation suites also pass, with full CI supported by its frozen trace; `review-evidence/core-restored.log:42`, `review-evidence/server-tests.log:183`, `review-evidence/dst-network.log:278`, `gate-logs/C4-ci.log:6779`. |
| C5 Causal adequacy | PASS | Metadata faults no longer abandon unaffected chunks or lose their original error, including partially started 31-fragment fan-outs; this corrects the failing exit path rather than masking an absent capability; `target/crates/core/src/write.rs:301`, `target/crates/core/src/write.rs:545`, `target/crates/core/src/write.rs:582`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:383`. |
| T1 Structure | PASS | Core retains runtime-independent trait seams and task-owned state; the network bound belongs to the adapter and CLI composition, and the shared-global-state scanner passes; `target/crates/core/src/write.rs:535`, `target/crates/chunkstore-grpc/src/client.rs:460`, `target/crates/server/src/cli/store.rs:250`, `review-evidence/statics.log:5`. |
| T2 Shape | PASS | The documentation avoids promising server-side completion and distinguishes large-fan-out ordering and both cancellation exceptions; formatting, spelling, and documentation lint pass; `target/docs/design/architecture/06-runtime-view.md:30`, `target/docs/design/architecture/06-runtime-view.md:32`, `review-evidence/scanners.log:3`. |
| T3 Runtime | PASS | Real-gRPC tests establish bounded return with the original metadata error both before response headers and during an unfinished response; the actual CLI composition is exercised; `target/crates/server/tests/gateway_cluster.rs:149`, `target/crates/server/tests/gateway_cluster.rs:361`, `review-evidence/server-tests.log:179`, `target/crates/chunkstore-grpc/src/client.rs:461`. |
| T4 Contribution | NEEDS-HUMAN | Confirm merged-history and closed/rejected-work clearance for every affected path — the supplied history is one synthetic commit with no remote or PR records, so the brief's prior-art assertion cannot be independently established; `brief.md:62`, `review-evidence/prior-art.log:3`. |
| T5 Judgment | PASS | The 64-seed campaign reaches each metadata fault with writes open, partial fan-out, secondary failure, and GC during the drain; it checks every retained fragment and samples reclamation before further awaits; `target/crates/dst/tests/network.rs:2162`, `target/crates/dst/tests/network.rs:2389`, `target/crates/dst/tests/network.rs:2690`, `review-evidence/dst-network.log:276`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented client-call guarantee and 60-second CLI fragment timeout — sibling calls within a failed chunk may still be dropped, and timed-out or dropped writes may still reach D servers, so technical success does not establish operational fitness; `target/docs/design/architecture/06-runtime-view.md:30`, `target/docs/design/architecture/06-runtime-view.md:32`, `target/docs/design/architecture/06-runtime-view.md:34`. |

No builder-fixable defect was found. The independent evidence supports the drain's correctness, the complete-RPC timeout, and the required seeded concurrency coverage. Human sign-off still owes the two decisions above.

Independent verification used the supplied disposable target and its pinned Rust toolchain. `git stash push` left the new regression file available against the pre-fix production code; `git stash pop` restored the patch byte-for-byte. The final reverse-apply check passes and the stash is empty (`review-evidence/target-integrity.log:1`). No target-state caveat arose.

The 75 distinct passing tests comprise 20 core lease/drain tests, 3 server composition tests, 34 gRPC adapter unit tests, and all 18 network DST tests, including the 64-seed fault sweep. The adapter's own timeout test also runs without a channel timer (`review-evidence/grpc-tests.log:79`; `target/crates/chunkstore-grpc/src/client.rs:640`). Conformance independently passes 5 valid and 7 invalid vectors (`review-evidence/conformance.log:3`). The changed FDB selection branch type-checks with the actual `fdb` feature enabled (`review-evidence/fdb-compile.log:184`); this is a compile check, not a live FDB run.

Frozen gate adjudication is separate from those independent runs:

- **C4-ci — PASS:** the captured run includes documentation rendering, repository guards, fmt/clippy/build/tests, dependency checks, conformance, statics, and DST, ending with all checks passed (`gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:6047`, `gate-logs/C4-ci.log:6779`). The complete harness CI command was not independently repeated.
- **C4-verify — PASS:** the frozen two-red/six-green result agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:41`).
- **C4-diff-cov — PASS on its measured scope:** 86 of 86 instrumentable changed lines executed; 120 other changed lines were unscored, so this is not evidence that every feature branch executed (`gate-logs/C4-diff-cov.log:1663`, `gate-logs/C4-diff-cov.log:1676`). Coverage was adjudicated from the frozen log, not remeasured.
- **T4-batch-review — PASS:** all three recorded passes report no findings (`gate-logs/T4-batch-review.log:10`). This does not supply the missing prior-art search.
- **host-tikv — PASS:** the captured command actually checks the TiKV crate and server with `tikv,etcd` enabled and finishes successfully (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive contribution audit is owed at publish and must rerun there (`gate-logs/T4-contribution.log:10`). No human exception is requested.
- **C5-mutants — pending, not credited as verification:** `check-gates.json` schedules this non-gating check for the settled round and supplies no executed mutation result. No surviving-mutant claim is made.

The capability-probe smell-test does not fire: the stop flag records an actual metadata failure, not optional capability availability or a load-time side effect. Existing tracked deferrals, including the CLI clock decision at `target/crates/server/src/cli/store.rs:216`, remain settled. The supplied target contains no `INTEGRATION.md`; no additional project-specific human-only checklist was available.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1274, round 5

**Result:** I could not refute the core fix in `lease_and_write`. One of its regression tests does not work: the test for the whole-call write limit, which the last round asked for, almost always passes without that limit. One side effect on PUTs that meet no fault needs a human decision.

## Findings

- NEEDS-HUMAN [impl] — **The "never ends its answer" test passes without the fix it guards** (`crates/server/tests/gateway_cluster.rs:381`, `:413-417`; the fix is `crates/chunkstore-grpc/src/client.rs:341`).
  - **Failing case:** I changed `put_timeout: Some(timeout)` to `None` in `connect_with_timeout`. That brings back the round 4 defect: only the channel's timer is left, and it stops at the response headers. The unmodified test still passed 97 of 100 runs, and 194 of 200 in an earlier batch. The whole `wyrd-chunkstore-grpc` suite passed too, so nothing reliably catches this line being undone.
  - **Cause:** the test calls `tokio::time::pause()` as soon as the D server has *received* the eighth write. The paused clock can then jump 60 s before the response headers reach the client over the real socket. The channel's timer ends the call, so the test repeats the "never answers" case. The comment at `:413` ("so it does not end this one") is wrong for those runs.
  - **Check of the cause:** I kept polling the PUT for 300 ms of real time before the pause. The test then failed 30 of 30 runs without the fix and passed 30 of 30 with it.
  - **Fix:** make sure the client holds the response headers before the clock is paused. Or test it in `chunkstore-grpc` in real time, with a short `connect_with_timeout` against a server that sends headers and no end. The existing unit test (`client.rs:640-657`) sets the private field itself, so it does not cover `connect_with_timeout`. The production code is correct; only the test needs work.

- NEEDS-HUMAN [human] — **`wyrd put --endpoints` now fails some PUTs that used to succeed, with no fault involved, and no flag changes the limit** (`crates/server/src/cli/store.rs:156`, `:250`).
  - **Failing case:** a D server that takes 70 s to answer one write, which `wyrd d-server --request-timeout-secs 120` allows (`crates/server/src/cli/dserver_role.rs:185-189`). The previous composition (`connect_fanout`, then `cluster_store_put`) commits after 70 s. `cluster_put_object` fails at 60 s with `Cancelled: Timeout expired`.
  - **Who is affected:** only deployments that raised the D server's limit above 60 s. At the default 30 s the D server gives up first.
  - **Why a human:** the code comment admits this (`store.rs:155`), but the architecture doc (`docs/design/architecture/06-runtime-view.md:34`) and the command's usage text do not. The brief covers only how a write ends after a metadata failure. Accept the fixed 60 s, or ask for a flag.

## Smaller point, no action required

- **No test would notice `wyrd put` going back to a dial without a timeout** (`crates/server/src/cli/put_get.rs:230`). I put `connect_fanout` plus `cluster_store_put` back in the redb arm, and every test in `gateway_cluster.rs` passed (I ran only that file). The new tests call `cluster_put_object` directly; the one that runs the command has no silent D server. The builder did what round 4 asked, so this is a remaining gap, not a missed instruction.

## Tried and could not refute

- **Red to green.** `gate-logs/C4-verify.log` shows real failures on the old code: 8 writes begun, 1 answered. The tests call the production `lease_and_write`, not a copy. That gate runs only the `wyrd-core` test file, so its pass says nothing about the gRPC limit in the first finding.
- **The core fix.** I broke `crates/core/src/write.rs` in six ways, and each made at least one core test fail:
  - never setting the stop flag;
  - checking the flag once per chunk instead of once per fragment;
  - ending the wait at the first failed write;
  - returning at once from a failed lease;
  - returning at once from a failed renewal;
  - dropping the wait after a refused renewal.
- **The seeded simulation test.** It passed on 36,000 seeds in four separate ranges, so I found no schedule that breaks the fix and no sign of flakiness. It failed when I never set the stop flag, and when I ended the wait at the first failed write.
- **The limit itself.** With the headers certain to have arrived, a half-finished answer ends within the limit and the PUT returns the metadata error (30 of 30). The shipped test did not flake in 100 runs of the shipped code.
- **Other callers.** The S3 front door does not use the buffered path (`crates/server/src/lib.rs:308`), so its dial without a timeout does not reach this wait.

I ran no `cargo mutants` sweep. The `C5-mutants` row is still pending; the changes above were made by hand.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No correctness findings in this diff. The per-fragment stop check, metadata-error-preserving drain, and complete-RPC timeout are consistent with the documented exceptions (`crates/core/src/write.rs:301`, `crates/core/src/write.rs:575`, `crates/chunkstore-grpc/src/client.rs:459`). The added regressions cover partial fan-outs, a secondary fragment failure, seeded GC overlap, and incomplete RPC responses (`crates/core/tests/buffered_metadata_fault_drains.rs:383`, `crates/core/tests/buffered_metadata_fault_drains.rs:439`, `crates/dst/tests/network.rs:2644`, `crates/server/tests/gateway_cluster.rs:416`).
- No actionable reuse, simplification, or efficiency findings. Both metadata-error exits share the drain helper, and CLI endpoint dialing shares the existing fan-out construction (`crates/core/src/write.rs:546`, `crates/core/src/write.rs:561`, `crates/server/src/cli/store.rs:159`).

Validation used the frozen gate evidence: CI passed (including the seeded scenarios and RPC timeout tests), the focused regression was red before the fix and green after it, and instrumentable diff coverage was 100%. Tests were not rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit point, pending leases; boundaries: client ↔ least-trusted D servers and metadata/GC authority (§14.1–§14.2).

No security findings in this diff. The patch strengthens failure handling without an identified weakening of a defence.

- Metadata failures stop further fragment dispatch, drain outstanding chunks within the documented exceptions, and preserve the original error (`crates/core/src/write.rs:300`, `crates/core/src/write.rs:545`, `crates/core/src/write.rs:582`). Callers propagate that error before publication (`crates/core/src/write.rs:627`). Lease expiry, commit fencing and GC grace checks are preserved (§14.5 Torn write / half-commit observable; Premature GC; ADR-0015, ADR-0011).
- The CLI installs a finite timeout, and the gRPC client applies it through completion of each fragment response (`crates/server/src/cli/store.rs:250`, `crates/chunkstore-grpc/src/client.rs:461`). Tests cover both silent and unfinished responses while requiring the metadata error and no publication (`crates/server/tests/gateway_cluster.rs:382`, `crates/server/tests/gateway_cluster.rs:415`). This strengthens availability at the D-server boundary (§14.4 Denial of service; §14.5 Write-path DoS / resource exhaustion).
- Seeded coverage asserts no post-fault dispatch, completion of unaffected chunks, no failed-write publication, and survival of every committed fragment; GC reclamation is sampled before any post-return await (`crates/dst/tests/network.rs:2160`, `crates/dst/tests/network.rs:2257`, `crates/dst/tests/network.rs:2338`, `crates/dst/tests/network.rs:2664`). No missing abuse-case test identified for the changed behaviour (§14.6–§14.7; ADR-0009).

Reading-only review of the target and supplied inputs. Frozen gate logs record the relevant core, timeout and seeded tests passing; no build or tests were run for this review. No dependency or CI-action changes, new disclosure, or threat-model mismatch identified.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | \`wyrd put --endpoints\` now has a fixed 60 s timeout per fragment write, with no flag to change it, though the brief puts a deadline on these writes out of scope; PUTs to a D server allowed more than 60 s now fail where they used to succeed. | crates/server/src/cli/store.rs:156 | check-advisory-adversary; §6 deferred HUMAN rows \(unbounded drain / fixed time limit\) |
| IMPL | P2 | The regression test for the whole-call write limit almost always passes with the fix removed, because the paused clock lets the channel timer fire before response headers arrive. | crates/server/tests/gateway\_cluster.rs:381 | check-advisory-adversary |
| IMPL | P3 | No test would notice the redb arm of \`wyrd put\` going back to a timeout-free \`connect\_fanout\` dial. | crates/server/src/cli/put\_get.rs:230 | check-advisory-adversary |
| HUMAN | P3 | Prior-art clearance \(merged history and closed or rejected work\) for the affected paths cannot be independently confirmed from the synthetic single-commit history. | brief.md:62 | check-review T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Test \`wyrd put --endpoints\` end to end against a silent D server

Notes: All gating gates pass, and the reviewer, code and security reviewers find no defect. The core drain criterion \(a\)–\(e\) is shown red→green with six hand mutations caught. The many deferred HUMAN rows about an unbounded hang are mitigated by the 60 s timeout, so they collapse into the single timeout-scope decision above; if the timeout is dropped, they come back. The two plan-review HUMAN rows \(fragment cancellation inside a chunk; client-call vs remote quiescence\) appear resolved by the brief's revision and the reviewer's C1/T2 passes, but still need ticking in §6. Context for that decision: the client timeout also now reaches the custodian's repair writes, and get/delete/health still lack a whole-call bound. This is round 5, bundle 10 of 6 under a cap override, with a \~100 KB patch. C5 mutants are still pending.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm merged-history and closed/rejected-work clearance for every affected path — the supplied history is one synthetic commit with no remote or PR records, so the brief's prior-art assertion cannot be independently established; `brief.md:62`, `review-evidence/prior-art.log:3`.
- [ ] Validation — fitness-to-purpose — Accept the documented client-call guarantee and 60-second CLI fragment timeout — sibling calls within a failed chunk may still be dropped, and timed-out or dropped writes may still reach D servers, so technical success does not establish operational fitness; `target/docs/design/architecture/06-runtime-view.md:30`, `target/docs/design/architecture/06-runtime-view.md:32`, `target/docs/design/architecture/06-runtime-view.md:34`.
- [ ] **The "never ends its answer" test passes without the fix it guards** (`crates/server/tests/gateway_cluster.rs:381`, `:413-417`; the fix is `crates/chunkstore-grpc/src/client.rs:341`).
- [ ] **`wyrd put --endpoints` now fails some PUTs that used to succeed, with no fault involved, and no flag changes the limit** (`crates/server/src/cli/store.rs:156`, `:250`).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The mixed-failure criterion overlooks cancellation inside each chunk.** `brief.md:12-18` promises completion of every started fragment after a metadata error, including when a drained write fails, while `brief.md:38-40` excludes changes to fragment-failure behavior. On the target, `crates/core/src/write.rs:493` queues chunk futures, and each chunk uses fail-fast `try_join_all` (`crates/core/src/write.rs:260-284`): one fragment error drops that chunk's pending sibling futures. Merely draining every queued chunk therefore cannot satisfy the promised fragment guarantee. The `EcScheme::None` reproduction (`brief.md:41`) cannot expose this. Resolve the mixed-failure exception explicitly, or include fragment draining during metadata-error handling in scope; require a multi-fragment case where a fragment fails after the metadata fault while a sibling remains pending. Preserve the ordinary fragment-error behavior promised in `brief.md:20-21`.
- [ ] **The store-quiescence invariant exceeds what the proposed test and drain can establish.** `brief.md:27-28` promises that nothing remains “acting on the store,” and `brief.md:18` retains the metadata error even when a drained fragment fails. But the buffered writer passes no authorization deadline (`crates/core/src/write.rs:282`); the trait explicitly calls that write unbounded (`crates/traits/src/lib.rs:1510-1513`). The production adapter also states that a client timeout cannot distinguish a definite refusal from a write that “may still land” (`crates/chunkstore-grpc/src/client.rs:422-429`). Thus even awaiting every fragment future through a transport error cannot guarantee that the D server has stopped writing. Revise the criterion and both planned documentation changes to distinguish completion of client futures from remote completion, explicitly covering transport errors masked by the metadata error. Otherwise this promises a separate remote-write guarantee that the yielding-store counters cannot verify.
- [ ] **The new wait has no bound on the cluster write path, so a PUT that used to report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's await is, by the chunk store" (`crates/core/src/write.rs:481`, `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel has no request deadline, and that a call to a silent peer "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-312`). Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result. In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one partition cuts off both the metadata store and a D server. Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out of scope, so the builder should not choose alone.
- [ ] **A metadata fault beside a silent D server now hangs the PUT, where it used to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The brief accepts that because the wait "stays bounded … by the chunk store", but that premise is false for the cluster CLI: `cluster_put` dials with `connect_fanout` (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`). Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s. The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no admission layer. A live Wyrd D server cuts a stuck handler after 30 s (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no metadata fault already hangs there, and so does the wait after a refused renewal. Only the metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout` dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should not choose.
- [ ] **After a metadata fault, one silent D server now keeps the PUT from ever answering. Before this patch the PUT answered at once.** The drain at `crates/core/src/write.rs:581` has no limit, and `connect_fanout` dials without a timeout (`crates/server/src/cli/store.rs:151`).
- [ ] **The new failure drain can retain a failed PUT indefinitely.** `crates/core/src/write.rs:581` now waits for outstanding chunks before returning a metadata error. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`), so a connected but nonresponding D server can retain the PUT and its buffers after a metadata failure that previously returned immediately. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and conflicts with bounded-await discipline. The new documentation acknowledges it (`docs/design/architecture/06-runtime-view.md:34`), but does not establish a bound. The brief carries the timeout scope decision forward for human judgment: authorize a finite client request timeout, preserving the metadata error, or explicitly accept and track the risk in §14.8/§14.9. The corresponding missing abuse-case test is a metadata failure with an outstanding fragment call that never answers, asserting bounded failure and no publication (§14.6–§14.7).
- [ ] **The patch now sets a fixed time limit on every `wyrd put --endpoints`, which the brief put out of scope.** The brief excludes "a deadline on these writes" and leaves the bound to the chunk store. `crates/server/src/cli/store.rs:155` applies 60 s to every fragment write, with or without a metadata fault, and there is no flag to raise it. Failing case: a D server started with `--request-timeout-secs 120` that takes 90 s over a fragment. That PUT could succeed before and now fails; `store.rs:154` says so. With the default 30 s server limit nothing is lost. The earlier rounds asked for this decision and the builder took one side of it. Please either accept the limit as part of #1274, or split it into its own issue and keep the wait documented as unbounded.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged-history and closed/rejected-work clearance for every affected path — the supplied history is one synthetic commit with no remote or PR records, so the brief's prior-art assertion cannot be independently established; `brief.md:62`, `review-evidence/prior-art.log:3`.; **The "never ends its answer" test passes without the fix it guards** (`crates/server/tests/gateway_cluster.rs:381`, `:413-417`; the fix is `crates/chunkstore-grpc/src/client.rs:341`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
