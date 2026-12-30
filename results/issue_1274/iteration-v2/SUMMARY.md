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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 33 of 33 instrumentable changed lines executed (floor 80%); 33 of 84 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.72s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Independent checks support #1274's fix for buffered PUTs returning before outstanding chunk calls finish after metadata errors; timeout scope, prior-art evidence, and fitness-to-purpose remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required completion guarantee, metadata-error precedence, and fragment-failure exceptions are falsifiable and explicitly scoped; `brief.md:12`, `brief.md:47`, `target/docs/design/architecture/06-runtime-view.md:24`. |
| C2 Reproduction (red pre-fix) | PASS | Independently removing the production fix makes two regressions fail: a failed renewal returns with eight calls begun and only one answered; `review-evidence/rerun.log:198`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:374`. |
| C3 Change | PASS | Both metadata-error exits now preserve outstanding chunks until completion while retaining the original error and stopping further dispatch; the public signature and refusal behavior remain intact; `target/crates/core/src/write.rs:513`, `target/crates/core/src/write.rs:535`, `target/crates/core/src/write.rs:549`, `target/crates/core/src/write.rs:572`. |
| C4 Verification (red→green) | PASS | Restoring the fix independently changes the regression result from two failures to six passes; 877 core tests, 18 network DST tests, core Clippy, formatting, and docs lint also pass; full CI and coverage are supported by frozen logs, not claimed as independently rerun; `review-evidence/rerun.log:251`, `review-evidence/core-checks.log:1110`, `review-evidence/dst-network.log:276`, `gate-logs/C4-ci.log:6776`. |
| C5 Causal adequacy | PASS | The early-return cause is removed for lease and renewal errors; the stop state prevents remaining fragment dispatch even in partially polled fan-outs, without replacing the metadata error; 1-, 3-, and 31-fragment regressions cover the boundary; `target/crates/core/src/write.rs:302`, `target/crates/core/src/write.rs:565`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:360`. |
| T1 Structure | PASS | Existing trait boundaries, the single-task concurrency model, and the shared lease clock remain intact; stop state belongs to one operation and introduces no shared global or spawned helper; `target/crates/core/src/write.rs:522`, `target/crates/dst/tests/network.rs:1115`. |
| T2 Shape | PASS | The four affected files stay within the authorized behavior, regression, simulation, and living-documentation surfaces; exactly one new test file is added and the public API is unchanged; `patch.diff:925`, `target/crates/core/src/write.rs:513`, `target/docs/design/architecture/06-runtime-view.md:24`. |
| T3 Runtime | NEEDS-HUMAN | Decide whether #1274 may retain an unbounded drain with a tracked timeout follow-up, or requires Plan re-entry — the CLI uses deadline-free clients, so a stalled fragment can indefinitely postpone the metadata error; the finite-delay tests do not establish a production wait bound; `brief.md:47`, `target/crates/server/src/cli/store.rs:151`, `target/crates/chunkstore-grpc/src/client.rs:308`, `target/crates/core/src/write.rs:573`. |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts prior-art clearance, but the supplied history contains only a synthetic base and no remote or PR records, so duplicate or rejected work cannot be independently excluded; `brief.md:62`, `review-evidence/scanners-and-history.log:8`. |
| T5 Judgment | PASS | The previous fan-out and seeded-coverage concerns are addressed: tests distinguish metadata faults from refusal, preserve unaffected chunks after a fragment failure, and exercise metadata faults beside GC across 64 seeds; `target/crates/core/tests/buffered_metadata_fault_drains.rs:416`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:447`, `target/crates/dst/tests/network.rs:2667`, `review-evidence/dst-network.log:274`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept whether the documented client-call guarantee meets the operational need — same-chunk sibling calls can still be dropped after a fragment failure, and failed or dropped RPCs may still land remotely; automatic tests cannot decide whether those retained exceptions satisfy users; `brief.md:70`, `target/docs/design/architecture/06-runtime-view.md:30`. |

The scoped drain behavior is supported; the remaining runtime concern requires a scope decision. The frozen overall verdict remains `fail` because the batch-review gate reported one timeout finding (`check-gates.json:3`, `gate-logs/T4-batch-review.log:13`). Its premise grounds in the target: `connect_fanout` uses `GrpcChunkStore::connect`, which sets no request timeout, and the drain waits for completion. However, the brief explicitly excludes deadlines. I therefore record this under T3 for human disposition rather than route an unplanned timeout change back to the builder. The bounded-wait statement at `target/crates/core/src/write.rs:507` is conditional on the supplied store and is not established for that CLI composition. No stalled-server runtime reproduction was performed; this limitation is established by the actual composition and its documented transport behavior.

Independent evidence establishes both the regression and its correction. I stashed only `crates/core/src/write.rs`, retained the new tests, observed two failures, popped the stash, and observed all six tests pass. The production file was restored byte-for-byte. The broader core run passed 877 tests; the network run passed all 18 tests, including the 64-seed fault sweep and the existing buffered/streaming lease scenarios. Core Clippy, formatting, documentation lint, and whitespace checks passed (`review-evidence/core-checks.log:1259`, `review-evidence/scanners-and-history.log:1`). These are real Rust compilations and executions, with no tool alias replacing the compiler. The brief declares no external service dependency; these checks establish the core and Tier-0 contracts, not real-cluster liveness.

The production stop flag is cancellation state following an observed metadata error, not a capability probe hiding an eager/load-time side effect. Its per-fragment check addresses the prior partially polled fan-out defect. The refusal branch still writes out its leased window, and the documentation now distinguishes that behavior from metadata failure. The simulation also checks that the failed PUT publishes nothing and that the previously published object survives GC (`target/crates/dst/tests/network.rs:2269`, `target/crates/dst/tests/network.rs:2350`). The existing no-fragment lease cleanup exception remains tracked as #1301 (`target/crates/dst/tests/network.rs:2327`); it is not reopened here.

Frozen gate evidence has the following limits and dispositions:

- **C4-ci — PASS from its log:** compilation, tests, scanners, and DST finish successfully; `gate-logs/C4-ci.log:6776`. The instance-scoped wrapper was not rerun from this target.
- **C4-verify — PASS independently corroborated:** the frozen two-red/six-green result matches the rerun; `gate-logs/C4-verify.log:44`, `review-evidence/rerun.log:251`.
- **C4-diff-cov — PASS from its log:** 33 of 33 instrumentable changed production lines were covered; 51 other changed lines were unscored. This is not a claim that every changed line or schedule was tested; `gate-logs/C4-diff-cov.log:338`, `gate-logs/C4-diff-cov.log:351`.
- **C5-mutants — N/A for this round's executed evidence:** the row is pending for the settled round; no mutation result or survivor clearance is asserted; `check-gates.json:68`.
- **T4-batch-review — FAIL as recorded:** its single finding is the timeout-scope decision described under T3; `gate-logs/T4-batch-review.log:13`.
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive contribution audit must run at publish; `gate-logs/T4-contribution.log:10`.
- **host-tikv — PASS from its log:** both TiKV backend and server-feature Clippy checks finish successfully; this is compilation evidence, not a live TiKV service test; `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`.

All source citations ground in the supplied target. Reverse-application checking confirms that it contains the supplied patch; no stale-target caveat applies. The final target retains the original four patch files and no stash (`review-evidence/final-state.log:1`). No `INTEGRATION.md` was present to supply additional human-only items (`review-evidence/scanners-and-history.log:13`). The prior-art limitation remains an evidence gap, not a claim that conflicting work exists.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1274, iteration 2

**Result:** the main criterion holds; I could not refute it. Two things break. The new wait can hang
for good on the client `wyrd put --endpoints` uses, and one documented promise is false for chunks of
more than 30 fragments.

## Findings

- NEEDS-HUMAN [human] — **A metadata fault beside a silent D server now hangs the PUT, where it used
  to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The
  brief accepts that because the wait "stays bounded … by the chunk store", but that premise is
  false for the cluster CLI: `cluster_put` dials with `connect_fanout`
  (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect`
  (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says
  such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`).
  Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never
  answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call
  was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s.
  The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no
  admission layer. A live Wyrd D server cuts a stuck handler after 30 s
  (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no
  metadata fault already hangs there, and so does the wait after a refused renewal. Only the
  metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout`
  dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should
  not choose.

- NEEDS-HUMAN [impl] — **The doc says the wait is bounded, and for that client it is not**
  (`crates/core/src/write.rs:507-508`). The sentence was there before for the refused renewal; this
  patch extends it to the metadata fault, which had no wait.
  `docs/design/architecture/06-runtime-view.md:30` gives no bound at all. Both should say that the
  wait lasts as long as the chunk store lets a write last, and that a client dialed without a
  request timeout sets no limit. This is wording only; a timeout belongs to the decision above.

- NEEDS-HUMAN [impl] — **"Returned at once" is false for a chunk of more than 30 fragments, and the
  tests leave that case out** (`crates/core/src/write.rs:501`, `:506`;
  `docs/design/architecture/06-runtime-view.md:28`, `:30`). Above 30 futures `try_join_all` uses
  `FuturesOrdered`, which reports results in index order. A failed fragment is therefore reported
  only after every lower-numbered fragment of its chunk has answered. Reproduced with fragment 1
  refused, fragment 0 never answering and no metadata fault. RS(2,1) and RS(20,10) return the error.
  RS(20,11), 31 fragments, had not returned after 3 s. The behaviour is older than this patch, but
  the patch restates the promise in both documents, and the brief wants them exact. The same applies
  to "a chunk one of whose fragment writes fails ends there".
  `a_failed_fragment_write_is_still_returned_at_once` runs only `[ONE, THREE]`
  (`crates/core/tests/buffered_metadata_fault_drains.rs:469`), and the "ends at once" assertion is
  guarded by `scheme == THREE` (`:433`). Neither place says why the 31-fragment scheme is excluded.
  Fix the wording and note the exclusion in the test. The default RS(6,3) is not affected.

## Attempted and could not refute

- **Red→green** (`crates/core/tests/buffered_metadata_fault_drains.rs:374`, `:423`). Re-run in a scratch
  copy: 6 of 6 pass with the fix; with `write.rs` reverted, 2 fail, the first with 8 writes begun and 1
  answered. It calls the public `lease_and_write`, not a copy. The other four pass either way: they are
  guards for (d) and (e), and a control.
- **Iteration 1's 31-fragment dispatch defect** (`crates/core/src/write.rs:302`). Fixed. Moving the flag
  check back to once per chunk fails both the new test file and the simulation leg.
- **Weak tests.** I applied seven hand mutations: flag per chunk, flag never set, drain ending at the
  first failed chunk, fragment error replacing the metadata error, no drain after a renewal fault, no
  drain after a lease fault, and a refused renewal that also stops. The new test file catches all seven.
  The simulation leg catches the first six; the seventh is outside what it covers. The C5 mutation gate
  has not run yet.
- **A flaky simulation leg** (`crates/dst/tests/network.rs`,
  `a_put_whose_metadata_call_fails_waits_out_its_writes_beside_gc`). It expects the chosen metadata call
  to be reached at every seed. 8,400 seeds passed, against the 50 that CI runs.
- **The refused-renewal wording from iteration 1** (`crates/core/src/write.rs:491-494`). It now matches
  the code: chunks already leased are begun and written out before `Conflict`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:2351`: The new seeded GC guard does not establish that the previously published object's fragments remain untouched. `kept` uses RS(6,3) (`crates/dst/tests/network.rs:2100`), and `read_path` reconstructs from any six valid fragments (`crates/core/src/read.rs:379`), so deleting up to three referenced fragments still passes this assertion. The deletion recorder also excludes `kept` (`crates/dst/tests/network.rs:1361`). Assert that every fragment named by its committed map remains on its D server, or record and reject any GC deletion of those fragments; retain the byte-identical read as a separate check.

- `crates/core/src/write.rs:573`: **Frozen T4 timeout finding — declined for this diff under issue #1274's explicit deadline exclusion.** The concern is technically supported: the new drain waits for every remaining chunk, while `connect_fanout` uses the unbounded `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`; `crates/chunkstore-grpc/src/client.rs:308`). A stalled RPC can therefore indefinitely delay returning the metadata error. This remains a limitation of relying on the chunk store to bound the wait, rather than an in-scope request to add a drain timeout that drops outstanding calls.

No further in-scope production correctness or reuse/simplification findings. Validation evidence was read from the supplied frozen logs; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/commit integrity, pending leases and write-path availability; boundaries: core ↔ D servers, core ↔ metadata/coordination, and custodian GC (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **The new metadata-error drain has no assured completion bound.** `crates/core/src/write.rs:573` waits for every outstanding chunk before returning the metadata error. Its assumption that the chunk store bounds each await (`crates/core/src/write.rs:507`) does not hold for the CLI composition: `crates/server/src/cli/store.rs:151` uses `GrpcChunkStore::connect`, whose channel has no request timeout (`crates/chunkstore-grpc/src/client.rs:296`, `crates/chunkstore-grpc/src/client.rs:308`), and the CLI awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). A silent or compromised D server can therefore keep the buffered PUT and its memory alive indefinitely after a metadata failure. Previously that failure returned immediately; the regression is the new failure-path dependency on the unbounded RPC. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and violates the standing bounded-await rule. Wire a finite client-side request timeout into the affected composition while preserving the original metadata error. Add a regression for metadata failure with an outstanding fragment call that never answers: the PUT must return that metadata error within the configured bound and publish nothing (§14.6–§14.7). This does not require adding a server-side publication deadline.

No other weakening found. The per-fragment stop check preserves fail-closed publication, and the added seeded assertions cover stopping and draining (`crates/dst/tests/network.rs:2642`), non-publication (`crates/dst/tests/network.rs:2270`), and survival of an existing object through GC (`crates/dst/tests/network.rs:2350`), consistent with §14.5 Torn write / half-commit observable and Premature GC.

Reading-only review; no builds or tests run. Frozen evidence records CI and red/green verification passing, including the new DST tests. The frozen T4 review independently reports the same unbounded-wait concern. This report is advisory.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | After a metadata fault, the new drain can hang the buffered PUT indefinitely on the cluster CLI path, where it used to return the metadata error at once, because \`connect\_fanout\` dials gRPC clients with no request deadline. | crates/core/src/write.rs:573 | T4 batched multi-pass rubric review \(gating, fail\); reviewer T3 Runtime NEEDS-HUMAN; advisory adversary; advisory security review; deferred HUMAN finding from round 1; advisory code review \(declined as out of scope\) |
| IMPL | P2 | The function doc and section 6.1 say the drain's wait is bounded by the chunk store, but a client dialed without a request timeout sets no bound; both should say the wait lasts as long as the store lets a write last. | crates/core/src/write.rs:507 | advisory adversary |
| IMPL | P2 | For chunks of more than 30 fragments, 'a failed fragment write is returned at once' and 'that chunk ends there' are false: \`try\_join\_all\` uses \`FuturesOrdered\` above 30 futures, so a failure waits on lower-numbered siblings. The \(e\) tests exclude the 31-fragment scheme without saying why. | crates/core/src/write.rs:501 | advisory adversary |
| IMPL | P2 | The seeded DST GC guard only checks that the earlier RS\(6,3\) object still reads byte-identically, which survives deletion of up to three of its fragments, and the deletion recorder excludes \`kept\`. | crates/dst/tests/network.rs:2351 | advisory code review |
| HUMAN | P3 | The prior-art and duplicate-work clearance cannot be independently confirmed: the supplied history has only a synthetic base, and the builder's search did not list open PRs by the files they touch. | brief.md:62 | reviewer T4 Contribution NEEDS-HUMAN |

Notes: The core criterion holds. Reviewers, the adversary and seven hand mutations confirm red to green, the drain after lease and renewal errors, preservation of the metadata error, no dispatch after the fault \(including 31-fragment fan-outs\), and green xtask ci. What remains is documentation exactness and the unbounded-wait scope question. The T4 batch-review gate stays red until its single finding \(the unbounded wait\) is either fixed or recorded-rejected in review-rejected.md, so the routing code's 'red gating gate → rebuild' rule will fire. A rebuild cannot clear that gate without the human's scope decision, and should be limited to the wording and DST-assertion fixes. Two \[human\] rows in §6 \(cancellation inside a chunk, and the store-quiescence invariant\) are plan-review findings the revised brief already resolves; they are not open findings and can be ticked. Two further items are left out of the list. The builder flags the gateway \`put\_object\` doc \(\`crates/server/src/lib.rs:304-306\`\) as slightly loose; this is outside the two named documents and is at most a follow-up. The C5 mutants gate is pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Decide whether #1274 may retain an unbounded drain with a tracked timeout follow-up, or requires Plan re-entry — the CLI uses deadline-free clients, so a stalled fragment can indefinitely postpone the metadata error; the finite-delay tests do not establish a production wait bound; `brief.md:47`, `target/crates/server/src/cli/store.rs:151`, `target/crates/chunkstore-grpc/src/client.rs:308`, `target/crates/core/src/write.rs:573`.
- [ ] T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts prior-art clearance, but the supplied history contains only a synthetic base and no remote or PR records, so duplicate or rejected work cannot be independently excluded; `brief.md:62`, `review-evidence/scanners-and-history.log:8`.
- [ ] Validation — fitness-to-purpose — Accept whether the documented client-call guarantee meets the operational need — same-chunk sibling calls can still be dropped after a fragment failure, and failed or dropped RPCs may still land remotely; automatic tests cannot decide whether those retained exceptions satisfy users; `brief.md:70`, `target/docs/design/architecture/06-runtime-view.md:30`.
- [ ] **A metadata fault beside a silent D server now hangs the PUT, where it used to answer at once** (`crates/core/src/write.rs:573`). `stop_on_fault` has no bound of its own. The brief accepts that because the wait "stays bounded … by the chunk store", but that premise is false for the cluster CLI: `cluster_put` dials with `connect_fanout` (`crates/server/src/cli/put_get.rs:227`), which uses plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That channel has no request deadline, and its own doc says such a call "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-311`). Reproduced over loopback gRPC: chunk 0 is acknowledged, the other seven chunks' writes never answer, and the ninth lease fails. Before the fix the error came back in 4 ms. With it, the call was still pending when I stopped it at 20 s. With `connect_with_timeout(2s)` it answers in 2.0 s. The T4 gate's one blocking finding is this defect, and it is correct. Limits: my server had no admission layer. A live Wyrd D server cuts a stuck handler after 30 s (`crates/server/src/dserver.rs:73`), so the case is a paused or partitioned one. A PUT with no metadata fault already hangs there, and so does the wait after a refused renewal. Only the metadata-fault path is new. Decision: accept this with a tracked issue, or have `connect_fanout` dial with a timeout. The brief puts a deadline on these writes out of scope, so the builder should not choose.
- [ ] **The doc says the wait is bounded, and for that client it is not** (`crates/core/src/write.rs:507-508`). The sentence was there before for the refused renewal; this patch extends it to the metadata fault, which had no wait. `docs/design/architecture/06-runtime-view.md:30` gives no bound at all. Both should say that the wait lasts as long as the chunk store lets a write last, and that a client dialed without a request timeout sets no limit. This is wording only; a timeout belongs to the decision above.
- [ ] **"Returned at once" is false for a chunk of more than 30 fragments, and the tests leave that case out** (`crates/core/src/write.rs:501`, `:506`; `docs/design/architecture/06-runtime-view.md:28`, `:30`). Above 30 futures `try_join_all` uses `FuturesOrdered`, which reports results in index order. A failed fragment is therefore reported only after every lower-numbered fragment of its chunk has answered. Reproduced with fragment 1 refused, fragment 0 never answering and no metadata fault. RS(2,1) and RS(20,10) return the error. RS(20,11), 31 fragments, had not returned after 3 s. The behaviour is older than this patch, but the patch restates the promise in both documents, and the brief wants them exact. The same applies to "a chunk one of whose fragment writes fails ends there". `a_failed_fragment_write_is_still_returned_at_once` runs only `[ONE, THREE]` (`crates/core/tests/buffered_metadata_fault_drains.rs:469`), and the "ends at once" assertion is guarded by `scheme == THREE` (`:433`). Neither place says why the 31-fragment scheme is excluded. Fix the wording and note the exclusion in the test. The default RS(6,3) is not affected.
- [ ] `crates/dst/tests/network.rs:2351`: The new seeded GC guard does not establish that the previously published object's fragments remain untouched. `kept` uses RS(6,3) (`crates/dst/tests/network.rs:2100`), and `read_path` reconstructs from any six valid fragments (`crates/core/src/read.rs:379`), so deleting up to three referenced fragments still passes this assertion. The deletion recorder also excludes `kept` (`crates/dst/tests/network.rs:1361`). Assert that every fragment named by its committed map remains on its D server, or record and reject any GC deletion of those fragments; retain the byte-identical read as a separate check.
- [ ] **The new metadata-error drain has no assured completion bound.** `crates/core/src/write.rs:573` waits for every outstanding chunk before returning the metadata error. Its assumption that the chunk store bounds each await (`crates/core/src/write.rs:507`) does not hold for the CLI composition: `crates/server/src/cli/store.rs:151` uses `GrpcChunkStore::connect`, whose channel has no request timeout (`crates/chunkstore-grpc/src/client.rs:296`, `crates/chunkstore-grpc/src/client.rs:308`), and the CLI awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). A silent or compromised D server can therefore keep the buffered PUT and its memory alive indefinitely after a metadata failure. Previously that failure returned immediately; the regression is the new failure-path dependency on the unbounded RPC. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and violates the standing bounded-await rule. Wire a finite client-side request timeout into the affected composition while preserving the original metadata error. Add a regression for metadata failure with an outstanding fragment call that never answers: the PUT must return that metadata error within the configured bound and publish nothing (§14.6–§14.7). This does not require adding a server-side publication deadline.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- [ ] **The mixed-failure criterion overlooks cancellation inside each chunk.** `brief.md:12-18` promises completion of every started fragment after a metadata error, including when a drained write fails, while `brief.md:38-40` excludes changes to fragment-failure behavior. On the target, `crates/core/src/write.rs:493` queues chunk futures, and each chunk uses fail-fast `try_join_all` (`crates/core/src/write.rs:260-284`): one fragment error drops that chunk's pending sibling futures. Merely draining every queued chunk therefore cannot satisfy the promised fragment guarantee. The `EcScheme::None` reproduction (`brief.md:41`) cannot expose this. Resolve the mixed-failure exception explicitly, or include fragment draining during metadata-error handling in scope; require a multi-fragment case where a fragment fails after the metadata fault while a sibling remains pending. Preserve the ordinary fragment-error behavior promised in `brief.md:20-21`.
- [ ] **The store-quiescence invariant exceeds what the proposed test and drain can establish.** `brief.md:27-28` promises that nothing remains “acting on the store,” and `brief.md:18` retains the metadata error even when a drained fragment fails. But the buffered writer passes no authorization deadline (`crates/core/src/write.rs:282`); the trait explicitly calls that write unbounded (`crates/traits/src/lib.rs:1510-1513`). The production adapter also states that a client timeout cannot distinguish a definite refusal from a write that “may still land” (`crates/chunkstore-grpc/src/client.rs:422-429`). Thus even awaiting every fragment future through a transport error cannot guarantee that the D server has stopped writing. Revise the criterion and both planned documentation changes to distinguish completion of client futures from remote completion, explicitly covering transport errors masked by the metadata error. Otherwise this promises a separate remote-write guarantee that the yielding-store counters cannot verify.
- [ ] **The new wait has no bound on the cluster write path, so a PUT that used to report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's await is, by the chunk store" (`crates/core/src/write.rs:481`, `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel has no request deadline, and that a call to a silent peer "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-312`). Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result. In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one partition cuts off both the metadata store and a D server. Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out of scope, so the builder should not choose alone.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether #1274 may retain an unbounded drain with a tracked timeout follow-up, or requires Plan re-entry — the CLI uses deadline-free clients, so a stalled fragment can indefinitely postpone the metadata error; the finite-delay tests do not establish a production wait bound; `brief.md:47`, `target/crates/server/src/cli/store.rs:151`, `target/crates/chunkstore-grpc/src/client.rs:308`, `target/crates/core/src/write.rs:573`.; T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work search — the brief asserts prior-art clearance, but the supplied history contains only a synthetic base and no remote or PR records, so duplicate or rejected work cannot be independently excluded; `brief.md:62`, `review-evidence/scanners-and-history.log:8`.; **The doc says the wait is bounded, and for that client it is not** (`crates/core/src/write.rs:507-508`). The sentence was there before for the refused renewal; this patch extends it to the metadata fault, which had no wait. `docs/design/architecture/06-runtime-view.md:30` gives no bound at all. Both should say that the wait lasts as long as the chunk store lets a write last, and that a client dialed without a request timeout sets no limit. This is wording only; a timeout belongs to the decision above.; **"Returned at once" is false for a chunk of more than 30 fragments, and the tests leave that case out** (`crates/core/src/write.rs:501`, `:506`; `docs/design/architecture/06-runtime-view.md:28`, `:30`). Above 30 futures `try_join_all` uses `FuturesOrdered`, which reports results in index order. A failed fragment is therefore reported only after every lower-numbered fragment of its chunk has answered. Reproduced with fragment 1 refused, fragment 0 never answering and no metadata fault. RS(2,1) and RS(20,10) return the error. RS(20,11), 31 fragments, had not returned after 3 s. The behaviour is older than this patch, but the patch restates the promise in both documents, and the brief wants them exact. The same applies to "a chunk one of whose fragment writes fails ends there". `a_failed_fragment_write_is_still_returned_at_once` runs only `[ONE, THREE]` (`crates/core/tests/buffered_metadata_fault_drains.rs:469`), and the "ends at once" assertion is guarded by `scheme == THREE` (`:433`). Neither place says why the 31-fragment scheme is excluded. Fix the wording and note the exclusion in the test. The default RS(6,3) is not affected.; `crates/dst/tests/network.rs:2351`: The new seeded GC guard does not establish that the previously published object's fragments remain untouched. `kept` uses RS(6,3) (`crates/dst/tests/network.rs:2100`), and `read_path` reconstructs from any six valid fragments (`crates/core/src/read.rs:379`), so deleting up to three referenced fragments still passes this assertion. The deletion recorder also excludes `kept` (`crates/dst/tests/network.rs:1361`). Assert that every fragment named by its committed map remains on its D server, or record and reject any GC deletion of those fragments; retain the byte-identical read as a separate check.; **The new metadata-error drain has no assured completion bound.** `crates/core/src/write.rs:573` waits for every outstanding chunk before returning the metadata error. Its assumption that the chunk store bounds each await (`crates/core/src/write.rs:507`) does not hold for the CLI composition: `crates/server/src/cli/store.rs:151` uses `GrpcChunkStore::connect`, whose channel has no request timeout (`crates/chunkstore-grpc/src/client.rs:296`, `crates/chunkstore-grpc/src/client.rs:308`), and the CLI awaits the PUT without an enclosing timeout (`crates/server/src/cli/put_get.rs:226`). A silent or compromised D server can therefore keep the buffered PUT and its memory alive indefinitely after a metadata failure. Previously that failure returned immediately; the regression is the new failure-path dependency on the unbounded RPC. This concerns §14.4 Denial of service and §14.5 Write-path DoS / resource exhaustion, and violates the standing bounded-await rule. Wire a finite client-side request timeout into the affected composition while preserving the original metadata error. Add a regression for metadata failure with an outstanding fragment call that never answers: the PUT must return that metadata error within the configured bound and publish nothing (§14.6–§14.7). This does not require adding a server-side publication deadline.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
