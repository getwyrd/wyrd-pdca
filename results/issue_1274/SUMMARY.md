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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 90 of 90 instrumentable changed lines executed (floor 80%); 90 of 211 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.86s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1274: make a buffered PUT wait for outstanding chunk-store calls after a metadata error; no implementation defect found, with prior-art confirmation and fitness acceptance remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The completion and error-precedence contract is falsifiable and explicitly retains the fragment-failure exceptions; the carry-forward requires the client timeout (`brief.md:13`, `brief.md:96`, `target/crates/core/src/write.rs:495`). |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution failed 2 of 6 tests, including returning with 8 calls begun and only 1 answered; this is an assertion failure after compilation (`review-evidence/core-red.log:18`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:397`). |
| C3 Change | PASS | The changes address the specified failure and the requested timeout follow-up without changing the public data-phase signature or adding a second test file (`target/crates/core/src/write.rs:523`, `target/crates/server/src/cli/put_get.rs:230`, `review-evidence/target-grounding.log:13`). |
| C4 Verification (red→green) | PASS | Both the core drain and whole-response timeout independently went red→green; seeded tests and enabled backend branches also passed, while full CI and coverage are supported by frozen logs (`review-evidence/core-green-restored.log:14`, `review-evidence/timeout-green.log:9`, `gate-logs/C4-ci.log:6779`). |
| C5 Causal adequacy | PASS | Both metadata-error exits now preserve the original error while waiting for other chunks; the per-fragment stop prevents fresh dispatch in partly polled fan-outs, and the tests cover concurrent fragment failure (`target/crates/core/src/write.rs:302`, `target/crates/core/src/write.rs:545`, `target/crates/core/src/write.rs:561`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:439`). |
| T1 Structure | PASS | Cancellation state belongs to one write task, concrete transport composition stays in the server, and the change introduces no competing lifecycle clock or shared mutable global (`target/crates/core/src/write.rs:535`, `target/crates/server/src/cli/store.rs:250`, `review-evidence/scanners.log:36`). |
| T2 Shape | PASS | The API and test-file constraints hold, and the living architecture describes the observable exceptions and timeout; formatting, documentation and repository guards pass (`target/crates/core/src/write.rs:523`, `target/docs/design/architecture/06-runtime-view.md:30`, `review-evidence/scanners.log:30`). |
| T3 Runtime | PASS | The remote CLI's fragment-call bound includes response completion, and its incomplete-response regression fails without that bound and passes with it; timeout errors retain the transient classification (`target/crates/chunkstore-grpc/src/client.rs:461`, `review-evidence/timeout-red.log:14`, `review-evidence/grpc-timeout.log:69`). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged-history and closed/rejected-work clearance for all ten affected paths — the supplied target has one synthetic commit and no remote or PR records, so the brief's prior-art assertion cannot independently establish clearance (`brief.md:62`, `review-evidence/prior-art.log:15`, `review-evidence/prior-art.log:20`). |
| T5 Judgment | PASS | Seeded coverage now establishes metadata faults with outstanding writes, preservation of unaffected chunks, GC reclamation before PUT return, and survival of every fragment of the existing object (`target/crates/dst/tests/network.rs:2162`, `target/crates/dst/tests/network.rs:2405`, `target/crates/dst/tests/network.rs:2690`, `review-evidence/dst-network.log:275`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the fixed 60-second CLI budget and documented completion exceptions as satisfying #1274 — a client call that fails or is dropped can still land remotely, and the budget applies even when the D server has a longer configured timeout (`target/docs/design/architecture/06-runtime-view.md:32`, `target/docs/design/architecture/06-runtime-view.md:34`). |

The independent runs support the implementation verdict:

- **Core red→green:** stashed the tracked patch while retaining the new regression test, reproduced two failures, restored the patch, and obtained six passes. The cases cover lease errors, renewal-read errors, renewal-commit errors, 1/3/31-fragment chunks, error precedence, and unchanged refusal/fragment-error behavior. The 14 existing lease-lapse/renewal tests also pass (`review-evidence/core-red.log:34`, `review-evidence/core-green-restored.log:14`, `review-evidence/core-existing.log:10`, `review-evidence/core-existing.log:27`).
- **Timeout red→green:** with only the client changes stashed, the existing incomplete-response integration test fails at its completion deadline; restoring them makes it pass. All three gateway integration tests pass, as does the timeout-classification unit test. These use the actual gRPC client; the failure case establishes that the fixture can expose the missing whole-call bound (`review-evidence/timeout-red.log:14`, `review-evidence/timeout-green.log:9`, `review-evidence/gateway-cluster.log:155`, `review-evidence/grpc-timeout.log:71`).
- **Seeded and structural checks:** `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test -p wyrd-dst --test network` passes all 18 tests, including the 64-seed fault-reach sweep. `cargo clippy -p wyrd-server --features tikv,etcd,fdb --tests` passes, so the changed feature branches were type-checked. Re-ran diff whitespace, formatting, typos, docs lint, repository guards, statics, conformance and dependency-use checks (`review-evidence/dst-network.log:275`, `target/crates/dst/tests/network.rs:1107`, `review-evidence/scanners.log:379`). `ci-dry-run` executes repository guards only; its printed build/test commands are not counted as runs.

The frozen gate evidence has the following limits; none of these entries is substituted for an independent run:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured full CI run ends successfully and includes build, tests, lint, dependency policy, conformance and DST; the full gate was not independently repeated (`gate-logs/C4-ci.log:6779`). |
| C4-verify | PASS | Captures six post-fix passes and two pre-fix failures, independently reproduced above (`gate-logs/C4-verify.log:44`). |
| C4-diff-cov | PASS | Reports 90/90 instrumentable changed lines executed; 121 other changed lines are unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1662`). |
| C5-mutants | N/A | Scheduled for the settled round and still pending; no mutation result is supplied or claimed for this round (`check-gates.json:70`). |
| T4-batch-review | PASS | The captured three-pass review reports zero findings; this is separate from the independent review above (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are intentionally not drafted yet; the substantive audit must re-run at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Captures the TiKV crate and server feature checks completing; the independent server Clippy run additionally enabled FDB (`gate-logs/host-tikv.log:213`, `review-evidence/scanners.log:49`). |

Source citations were checked only against the supplied target. Both stash cycles restored the tracked diff byte-for-byte, and reverse application of the complete patch checks successfully. All nine Rust file hashes match the patch. The architecture document's whole-file hash differs, but its complete changed hunk and line positions match exactly; this is a target-state caveat outside the reviewed change, not a patch defect (`review-evidence/target-grounding.log:1`, `review-evidence/target-grounding.log:14`). No target source edits remain from this review.

The stop flag is an error-driven dispatch boundary, not a capability probe concealing an eager initialization cause. Existing tracked deferrals, including the CLI clock and fragmentless-lease cleanup, remain settled under the standing rubric. No new external dependency was needed to exercise the stated contract; live TiKV/FDB service behavior is not claimed by the compile checks.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1274, round 6

**I tried to refute the fix and could not.** One scope decision is left for the human, and there is one small wording note. All runs below were mine, in a scratch copy of the target.

## For the human

- NEEDS-HUMAN [human] — **The patch adds a 60 s limit to every fragment write of `wyrd put --endpoints`, and it can fail a PUT that used to succeed** (`crates/server/src/cli/store.rs:156`, `:250`; `crates/chunkstore-grpc/src/client.rs:460`). The brief puts "a deadline on these writes" out of scope, but the findings of rounds 2 to 4 asked for this limit.
  - Failing case: a healthy D server, with no request timeout of its own, that takes 62 s to answer each write, and no metadata fault. The old composition (`connect_fanout` and `cluster_store_put`) answered `Committed`. `cluster_put_object` answered `Cancelled: Timeout expired`.
  - Who is affected: a D server ends its own requests after 30 s by default, so this needs one started with `--request-timeout-secs` above 60. No flag on `wyrd put` raises the limit.
  - The architecture doc states all of this (`docs/design/architecture/06-runtime-view.md:34`). The open question is whether #1274 should carry the change, or a separate issue. Without the limit, a D server that never finishes an answer would hold back the metadata error for good.

## Note, no rebuild needed

- The doc of the gateway's buffered `put_object` still has the old wording: at a lost lease it "dispatches no further chunk, waits out the writes already in flight" (`crates/server/src/lib.rs:305-306`). The patch corrected that sentence in `crates/core/src/write.rs:488-522` and in `06-runtime-view.md:22`, because chunks already leased but not begun are still begun and written. The gateway doc also says nothing about a failed metadata call. The code is right; only this copy lags.

## What I tried to refute, and could not

- **The red→green proof** (`crates/core/tests/buffered_metadata_fault_drains.rs`). It drives the production `lease_and_write`. All 6 tests pass with the fix, and the frozen log shows 2 failing without it, for the right reason: 8 writes begun, 1 answered. I broke `crates/core/src/write.rs` in eight ways, and the new tests caught every one:
  - no wait after the fault, a wait that ends at the first failed write, and a failed lease that returns at once;
  - a stop flag that is never set, one read once per chunk, and one also set after a refused renewal;
  - no wait after a refused renewal, and a wait there that ignores a failed write.
- **Round 5's finding, that the "never ends its answer" test passed without its fix.** This is resolved. With `put_timeout: None` at `crates/chunkstore-grpc/src/client.rs:341`, `crates/server/tests/gateway_cluster.rs:441` fails, and so does the new unit test in `client.rs`. Dialing without the limit at `store.rs:250` fails both silent-server tests. `C4-verify` does not cover this half of the patch, since it runs only the core test. The two silent-server tests did not flake in 450 runs, 300 of them 48 at a time.
- **The command path.** `wyrd put --endpoints` now calls `cluster_put_object` itself (`crates/server/src/cli/put_get.rs:230`), which is the function the tests drive. The FoundationDB arm at `:240`, which no gate builds, type-checks with `--features fdb`.
- **The simulated fault test** (`crates/dst/tests/network.rs:2644`). It passed on 20,000 further seeds. Its fixed 64 seeds reach every case it claims: 34 failed leases, 14 failed renewal reads and 13 failed renewal commits with writes open, 7 partly begun chunks, 32 refused writes beside others, and 38 runs where GC reclaimed fragments during the wait. It fails with the fix reverted, with the flag read once per chunk, and with a wait that ends at the first failed write.
- **The claims about tonic's timer** (`client.rs:323-325`). They match the tonic 0.14 source: the channel timer ends when the response headers arrive.
- **Not covered.** `C5-mutants` is still pending. My changes were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both requested lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the per-fragment stop check and metadata-error drain (`crates/core/src/write.rs:281`, `crates/core/src/write.rs:575`), complete fragment-RPC timeout (`crates/chunkstore-grpc/src/client.rs:459`), CLI composition (`crates/server/src/cli/store.rs:242`), and regression assertions (`crates/core/tests/buffered_metadata_fault_drains.rs:383`, `crates/dst/tests/network.rs:2160`, `crates/server/tests/gateway_cluster.rs:365`) against the read-only target.

Validation used the frozen gate evidence: CI passed, all six core regression tests passed with two failing when the production fix was reverted, and the timeout and seeded DST tests passed. No builds were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit point, pending leases; boundaries: buffered writer ↔ least-trusted D servers, writer ↔ zonal metadata, and writer ↔ custodian GC (§14.1–§14.2).

No security findings: no weakened defence or missing abuse-case coverage identified in this diff.

- Metadata failures stop new fragment calls and preserve the original error while draining other chunks (`crates/core/src/write.rs:302`, `crates/core/src/write.rs:545`, `crates/core/src/write.rs:582`). Publication remains conditional on successful completion (`crates/core/src/write.rs:627`), preserving §14.5 Torn write / half-commit observable and Premature GC.
- The CLI composition installs a finite timeout (`crates/server/src/cli/store.rs:250`), and the client bounds the complete fragment RPC (`crates/chunkstore-grpc/src/client.rs:461`). This strengthens availability at the D-server boundary under §14.4 Denial of service / §14.5 Write-path DoS / resource exhaustion. Tests cover both absent and incomplete responses, preserve the metadata error, and require no publication (`crates/server/tests/gateway_cluster.rs:407`, `crates/server/tests/gateway_cluster.rs:441`).
- Seeded coverage checks no post-fault dispatch, completion of unaffected chunks, concurrent reclamation, and survival of every referenced fragment (`crates/dst/tests/network.rs:2162`, `crates/dst/tests/network.rs:2411`, `crates/dst/tests/network.rs:2665`, `crates/dst/tests/network.rs:2690`), supporting §14.6–§14.7 Torn write / atomicity and Premature GC. The documented per-chunk failure and late-server-write exceptions remain explicit (`docs/design/architecture/06-runtime-view.md:32`).

Reading review only; no build or tests run. Frozen C4-ci and C4-diff-cov logs record the cited regressions passing; C4-verify records the core regression failing before the fix and passing after it. Advisory only; no acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The patch gives every fragment write of \`wyrd put --endpoints\` a fixed 60 s client limit with no flag to raise it, although the brief puts 'a deadline on these writes' out of scope. | crates/server/src/cli/store.rs:156 | check-advisory-adversary \(also Validation NEEDS-HUMAN row in check-review; deferred findings from rounds 2–5\) |
| IMPL | P3 | The doc of the gateway's buffered \`put\_object\` still says it 'dispatches no further chunk' at a lost lease and says nothing about a failed metadata call. | crates/server/src/lib.rs:305 | check-advisory-adversary |
| IMPL | P3 | No test would notice \`cluster\_put\` going back to a dial without a timeout. | crates/server/src/cli/put\_get.rs:230 | build-notes \(carried from round-4/5 findings\) |
| HUMAN | P3 | Prior-art clearance \(merged history and closed or rejected work\) for all ten affected paths cannot be independently confirmed from the supplied target. | brief.md:62 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Align gateway put\_object doc with the buffered-write ending semantics \(lost lease, metadata error\)
* Add a test pinning that \`wyrd put --endpoints\` dials through the timed cluster\_put\_object

Notes: All gating gates pass, and the reviewer, code review, security review and adversary all failed to find an implementation defect. C5-mutants is still pending for the settled round. The §6 items on fragment cancellation within a chunk and on store quiescence were answered by the plan-review revision of the brief: the per-chunk exception is now named, and the promise covers client calls only. The patch and docs follow that revision, so these items look resolved, but the human still has to tick them. The several deferred 'unbounded drain / hang' items are resolved by the 60 s whole-call timeout if the human accepts it. If the human drops the timeout, they come back as an accepted risk needing a tracked issue. Two side effects the list does not show: the client fix also bounds the custodian's repair writes \(connector.rs:17\). And \`get\_fragment\`, \`delete\_fragment\`, \`health\`, \`wyrd get\` and the S3 role still lack whole-call bounds, which the builder proposes as separate issues. This is round 6 with five auto-iterations and a large patch \(about 104 KB\), so splitting the timeout into its own issue is a reasonable option.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm merged-history and closed/rejected-work clearance for all ten affected paths — the supplied target has one synthetic commit and no remote or PR records, so the brief's prior-art assertion cannot independently establish clearance (`brief.md:62`, `review-evidence/prior-art.log:15`, `review-evidence/prior-art.log:20`).
- [x] Validation — fitness-to-purpose — Accept the fixed 60-second CLI budget and documented completion exceptions as satisfying #1274 — a client call that fails or is dropped can still land remotely, and the budget applies even when the D server has a longer configured timeout (`target/docs/design/architecture/06-runtime-view.md:32`, `target/docs/design/architecture/06-runtime-view.md:34`).
- [x] **The patch adds a 60 s limit to every fragment write of `wyrd put --endpoints`, and it can fail a PUT that used to succeed** (`crates/server/src/cli/store.rs:156`, `:250`; `crates/chunkstore-grpc/src/client.rs:460`). The brief puts "a deadline on these writes" out of scope, but the findings of rounds 2 to 4 asked for this limit.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The mixed-failure criterion overlooks cancellation inside each chunk.** `brief.md:12-18` promises completion of every started fragment after a metadata error, including when a drained write fails, while `brief.md:38-40` excludes changes to fragment-failure behavior. On the target, `crates/core/src/write.rs:493` queues chunk futures, and each chunk uses fail-fast `try_join_all` (`crates/core/src/write.rs:260-284`): one fragment error drops that chunk's pending sibling futures. Merely draining every queued chunk therefore cannot satisfy the promised fragment guarantee. The `EcScheme::None` reproduction (`brief.md:41`) cannot expose this. Resolve the mixed-failure exception explicitly, or include fragment draining during metadata-error handling in scope; require a multi-fragment case where a fragment fails after the metadata fault while a sibling remains pending. Preserve the ordinary fragment-error behavior promised in `brief.md:20-21`.
- [x] **The store-quiescence invariant exceeds what the proposed test and drain can establish.** `brief.md:27-28` promises that nothing remains “acting on the store,” and `brief.md:18` retains the metadata error even when a drained fragment fails. But the buffered writer passes no authorization deadline (`crates/core/src/write.rs:282`); the trait explicitly calls that write unbounded (`crates/traits/src/lib.rs:1510-1513`). The production adapter also states that a client timeout cannot distinguish a definite refusal from a write that “may still land” (`crates/chunkstore-grpc/src/client.rs:422-429`). Thus even awaiting every fragment future through a transport error cannot guarantee that the D server has stopped writing. Revise the criterion and both planned documentation changes to distinguish completion of client futures from remote completion, explicitly covering transport errors masked by the metadata error. Otherwise this promises a separate remote-write guarantee that the yielding-store counters cannot verify.
- [x] **The new wait has no bound on the cluster write path, so a PUT that used to report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's await is, by the chunk store" (`crates/core/src/write.rs:481`, `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel has no request deadline, and that a call to a silent peer "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-312`). Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result. In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one partition cuts off both the metadata store and a D server. Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out of scope, so the builder should not choose alone.
- [x] **A metadata fault beside a silent D server now hangs the PUT, where it used to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The brief accepts that because the wait "stays bounded … by the chunk store", but that premise is false for the cluster CLI: `cluster_put` dials with `connect_fanout` (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`). Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s. The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no admission layer. A live Wyrd D server cuts a stuck handler after 30 s (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no metadata fault already hangs there, and so does the wait after a refused renewal. Only the metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout` dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should not choose.
- [x] **After a metadata fault, one silent D server now keeps the PUT from ever answering. Before this patch the PUT answered at once.** The drain at `crates/core/src/write.rs:581` has no limit, and `connect_fanout` dials without a timeout (`crates/server/src/cli/store.rs:151`).
- [x] **The new failure drain can retain a failed PUT indefinitely.** `crates/core/src/write.rs:581` now waits for outstanding chunks before returning a metadata error. The CLI uses timeout-free clients (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`), so a connected but nonresponding D server can retain the PUT and its buffers after a metadata failure that previously returned immediately. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and conflicts with bounded-await discipline. The new documentation acknowledges it (`docs/design/architecture/06-runtime-view.md:34`), but does not establish a bound. The brief carries the timeout scope decision forward for human judgment: authorize a finite client request timeout, preserving the metadata error, or explicitly accept and track the risk in §14.8/§14.9. The corresponding missing abuse-case test is a metadata failure with an outstanding fragment call that never answers, asserting bounded failure and no publication (§14.6–§14.7).
- [x] **The patch now sets a fixed time limit on every `wyrd put --endpoints`, which the brief put out of scope.** The brief excludes "a deadline on these writes" and leaves the bound to the chunk store. `crates/server/src/cli/store.rs:155` applies 60 s to every fragment write, with or without a metadata fault, and there is no flag to raise it. Failing case: a D server started with `--request-timeout-secs 120` that takes 90 s over a fragment. That PUT could succeed before and now fails; `store.rs:154` says so. With the default 30 s server limit nothing is lost. The earlier rounds asked for this decision and the builder took one side of it. Please either accept the limit as part of #1274, or split it into its own issue and keep the wait documented as unbounded.
- [x] **`wyrd put --endpoints` now fails some PUTs that used to succeed, with no fault involved, and no flag changes the limit** (`crates/server/src/cli/store.rs:156`, `:250`).

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up: the doc of the gateway's buffered `put_object` (`crates/server/src/lib.rs:305`) still says a lost lease "dispatches no further chunk" and is silent on a failed metadata call; align it with `lease_and_write`.
- Follow-up: no test notices `cluster_put` (`crates/server/src/cli/put_get.rs:230`) going back to a dial without the 60 s limit.
- Follow-up: `wyrd get` and the S3 role dial D servers without a timeout, and `get_fragment`, `delete_fragment` and `health` have no whole-call limit, so a silent D server can still hang them.
