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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 21 of 21 instrumentable changed lines executed (floor 80%); 21 of 49 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1274: buffered PUTs must drain started chunk-store calls after metadata faults; the original failure is fixed, but post-fault dispatch and missing seeded coverage need revision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The client-call completion criterion is falsifiable and explicitly preserves fragment-failure and late-server-arrival exceptions; `brief.md:12`, `target/crates/core/src/write.rs:473`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix reproduced two failures: only one of eight started calls answered in the renewal-read case; `target/crates/core/tests/buffered_metadata_fault_drains.rs:297`, `review-evidence/red.log`. |
| C3 Change | PASS | The patch stays within the buffered metadata-failure scope, preserves the public signature, adds only the prescribed test file, and updates the living runtime contract; `target/crates/core/src/write.rs:486`, `target/docs/design/architecture/06-runtime-view.md:24`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:24`. |
| C4 Verification (red→green) | PASS | The supplied regression genuinely goes from two failures to all five passing after stash-pop; independent coverage is 21/21; full CI is confirmed by its frozen log, with a disposable-copy caveat in the rerun below; `review-evidence/green.log:13`, `gate-logs/C4-ci.log:6773`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix post-fault fragment dispatch: a supported RS(16,16) plan starts 210 additional calls after each metadata fault, contradicting the stop contract; `target/crates/core/src/write.rs:514`, `target/crates/core/src/write.rs:469`, `review-evidence/fanout.log:8`. |
| T1 Structure | PASS | Abstract store boundaries, the single caller-supplied clock, and per-call state remain intact; no shared global or runtime dependency is introduced; `target/crates/core/src/write.rs:486`, `target/crates/core/src/write.rs:499`. |
| T2 Shape | PASS | Both metadata-failure sources preserve the primary error through the same drain; the separate fragment-error and refused-renewal behaviors remain testable and unchanged; `target/crates/core/src/write.rs:509`, `target/crates/core/src/write.rs:529`, `target/crates/core/src/write.rs:544`. |
| T3 Runtime | PASS | Concurrency remains capped at eight chunks with no spawned work; completion time still depends on the backend, a limitation retained for the fitness decision below; `target/crates/core/src/write.rs:440`, `target/crates/core/src/write.rs:500`, `target/crates/core/src/write.rs:543`. |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged-history and closed/rejected-work check: the brief asserts it, but the supplied target has only a synthetic base commit and no remote or PR records, so prior-art disposition cannot be independently established; `brief.md:62`, `review-evidence/prior-art.txt:2`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Add the required seeded Tier-0 evidence for metadata faults during concurrent writes: fixed Tokio schedules do not establish this property, and existing buffered DST excludes metadata errors; `target/AGENTS.md:205`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:283`, `target/crates/dst/tests/network.rs:1836`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether client-call completion with backend-dependent latency and the documented intra-chunk/transport exceptions is sufficient for failed PUTs; it cannot promise no later D-server writes; `brief.md:47`, `target/crates/core/src/write.rs:473`, `target/crates/traits/src/lib.rs:1510`. |

Two implementation concerns remain despite the supplied regression passing. The original early-return defect is addressed, but the dispatch promise fails under a legal poll schedule, and the standing rubric's seeded coverage requirement is not met. The review is advisory; the frozen batch-review gate remains red.

1. **Post-fault writes are reproducible, not just a code-read concern.** The guard at `target/crates/core/src/write.rs:514` runs once before entering a chunk. Its nested `try_join_all` at `target/crates/core/src/write.rs:286` can suspend with some fragment futures still unpolled. The error drain at `target/crates/core/src/write.rs:543` then polls those futures without revisiting the guard. A standalone probe calls the unchanged target library through its public API, using the supplied fixture with RS(16,16), immediately self-waking pending writes, and a faster first chunk. For renewal-read, renewal-commit, and ninth-chunk lease faults, it records 256 started/256 answered calls, including **210 started after the fault**. The identical schedule with three or thirty fragments per chunk records zero post-fault calls. This violates both `target/crates/core/src/write.rs:469` and `target/docs/design/architecture/06-runtime-view.md:24`. Prevent an unstarted fragment from entering the store after a metadata fault while still draining already-started calls, and retain a regression crossing this fan-out boundary. Evidence: `review-evidence/fanout.log:5`; executable probe: `pdca-reviewer-1274-fanout/fanout.rs:420`.

2. **Seeded coverage is absent for the new error-drain path.** The added fixture covers only one and three fragments (`target/crates/core/tests/buffered_metadata_fault_drains.rs:52`) with fixed yield counts (`:85`) and five `#[tokio::test]` cases. No seeded regression was added. The existing paced buffered-PUT DST explicitly expects no metadata error (`target/crates/dst/tests/network.rs:1836`), so its passing runs do not establish the fault-path property. Extend an existing DST module with seeded metadata faults and concurrent fragment failures, asserting completion and no post-fault dispatch at the reply boundary. This can preserve the brief's restriction on newly added test files. Evidence: `review-evidence/dst-audit.txt:1`; binding requirement: `target/AGENTS.md:205`.

The six entries in `gate-logs/T4-batch-review.log:13` collapse to three distinct claims. The three dispatch entries are the first finding above; the two DST entries are the second. The timeout claim is declined as an in-PR implementation demand under issue #1274's explicit deadline exclusion (`brief.md:47`): the existing #638 contract already says a `None` deadline is unbounded (`target/crates/traits/src/lib.rs:1510`), and the filesystem adapter awaits blocking work without a timeout (`target/crates/chunkstore-fs/src/lib.rs:252`). This limitation is real and is carried into Validation, rather than silently treating every backend as time-bounded. No unrelated deadline change is requested. The new fault flag is lifecycle cancellation state, not a capability probe concealing an eager/load-time side effect; the C5 symptom-guard trigger does not apply.

Independent evidence and gate disposition:

- **C4-ci — frozen PASS; independent rerun has a target-state caveat:** the disposable copy omits `.github/advisory-db` from both its synthetic base and index (`review-evidence/target-state.txt:1`). This makes the unmodified index-pin test fail (`review-evidence/ci.log:5385`) and prevents the pinned dependency audit (`:5404`); it is not caused by this patch and is not a C4 patch-defect FAIL. The frozen log actually executes the dependency audits (`gate-logs/C4-ci.log:6001`, `:6022`, `:6041`) and finishes all CI checks successfully (`:6773`). The independent rerun exits 1 with exactly two failures from that same missing gitlink (`review-evidence/ci.log:6135`); formatting, Clippy, build, conformance, statics/dependency-direction guards and existing DST pass, including the 16 network tests (`review-evidence/ci.log:6094`). The local advisory audit is not claimed to have run.
- **C4-verify — PASS:** ran `cargo test --locked --offline -p wyrd-core --test buffered_metadata_fault_drains` after stashing only production/docs changes, retaining the new test: three passed and two failed. Restored the stash and reran: all five passed. Logs: `review-evidence/red.log`, `review-evidence/green.log:13`; consistent with `gate-logs/C4-verify.log:17`.
- **C4-diff-cov — PASS:** independently reran `cargo llvm-cov test` on the new regression and intersected LLVM regions with the added production lines: 21 covered of 21 instrumented, out of 49 added lines. The other 28 are unscored. This agrees with `gate-logs/C4-diff-cov.log:44`; it does not discharge the missed schedule. Evidence: `review-evidence/diff-coverage.txt:1`, `review-evidence/coverage.json`.
- **host-tikv — PASS:** independently ran both actual `cargo clippy` feature builds (`wyrd-metadata-tikv --features tikv --tests` and `wyrd-server --features tikv,etcd --tests`) with the installed compiler; both exited zero. Evidence: `review-evidence/host-tikv.log`; consistent with the full captured build in `gate-logs/host-tikv.log`.
- **T4-batch-review — FAIL remains recorded:** its full frozen output was read and its substantive claims independently adjudicated above. Its instance-scoped wrapper was not available in the target; that absence is expected and is not an additional finding.
- **T4-contribution — N/A:** PR-description/commit artifacts are deliberately absent at Check; their substantive audit must rerun at publish. This is the recorded deferral, not an unmet human action (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A for this round:** `check-gates.json` marks it pending until the settled round; no mutation result is claimed.

The source files match this bundle, with the index-copy caveat above: `git apply --reverse --check patch.diff` succeeds against it, and all source citations were read from its files. The production files and supplied test are restored unchanged after the red/green exercise. The brief's prior-art claim cannot be independently confirmed from the one-commit target; the exact three affected paths were checked with `git log --all`, and the missing history/closed-work evidence is recorded in `review-evidence/prior-art.txt`. No compiler shim or substitute core library was used. The pinned advisory audit rests on the frozen CI log because the target copy lacks its gitlink; live-server late-arrival guarantees are explicitly outside this task.

To reproduce the additional finding from this review directory:

```sh
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1274-build" TMPDIR="$PWD/pdca-reviewer-1274-temp" \
  cargo test --offline --locked --manifest-path pdca-reviewer-1274-fanout/Cargo.toml \
  reviewer_ -- --nocapture
```

Expected result on the supplied patch: the three/thirty-fragment control passes; the 32-fragment case fails with 210 post-fault calls for each metadata fault.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1274

The core fix holds. When a metadata call fails, every call already made to the chunk store is waited
for, for all three faults. I could not refute that. I could refute three claims the patch makes around
it. All results below come from probes run in a scratch copy of the target (since deleted).

## Findings

- NEEDS-HUMAN [human] — **The new wait has no bound on the cluster write path, so a PUT that used to
  report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's
  await is, by the chunk store" (`crates/core/src/write.rs:481`,
  `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But
  `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain
  `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel
  has no request deadline, and that a call to a silent peer "would hang the future indefinitely"
  (`crates/chunkstore-grpc/src/client.rs:308-312`).
  Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the
  patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s
  timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result.
  In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a
  refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one
  partition cuts off both the metadata store and a D server.
  Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout
  (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out
  of scope, so the builder should not choose alone.

- NEEDS-HUMAN [impl] — **"Starts no further fragment write" is false for chunks of more than 30
  fragments** (`crates/core/src/write.rs:469`, `06-runtime-view.md:24`). The `faulted` flag is read once per
  chunk (`write.rs:514`), before `try_join_all` (`write.rs:286`). Above 30 futures, `try_join_all` switches to
  `FuturesOrdered`, which can return before it has polled every fragment. The drain then starts the rest.
  I reproduced it with a store whose writes wake themselves while being polled. RS(20,10), 30 fragments,
  started 0 writes after the fault. RS(20,11), 31 fragments, started 203 of its 248. RS(16,16) started 210
  of 256. `--durability` accepts such schemes (`crates/server/src/cli/put_get.rs:12-23`). The default RS(6,3)
  is not affected.
  Every one of those writes was still waited for, so the brief's main criterion holds; only the stronger
  sentence and the comment at `write.rs:497-498` fail. Either check the flag per fragment and add a case with
  more than 30, or narrow the text to "starts no further chunk". The T4 gate's three `write.rs:514` findings
  are this defect, and they are correct.

- NEEDS-HUMAN [impl] — **The docs say a refused renewal also starts no further fragment write. It does.**
  `06-runtime-view.md:24` says the write "stops as it does at a refused renewal: it leases no further chunk,
  starts no further fragment write", and `write.rs:468-469` says it "stops the same way". The `Conflict`
  branch (`write.rs:531`) never sets `faulted`, so its wait begins chunks that were leased but not yet polled.
  Failing case: a store that answers on the first poll, with the first chunk's lease lapsed. The refused
  renewal ends with 8 of 8 chunks written (24 fragments under RS(2,1)), 7 of them begun after the refusal.
  The same schedule with a failing renewal ends with 1 chunk written.
  Fix the wording, not the code. Existing tests pin the refusal behaviour: setting the flag there breaks three
  tests in `crates/core/tests/buffered_lease_renewal.rs`, including the one at `:322`. The brief also wants
  that path unchanged. The text should say the two endings differ here.

- NEEDS-HUMAN [impl] — **No seeded DST run covers a metadata fault during a buffered PUT.** This is the T4
  gate's test-gap finding, and it matches the rubric's *Test fidelity* rule. Property 9 can delay a renewal
  (`crates/dst/tests/network.rs:1431`), but none of its legs (`:1647-1661`) fails a lease or a renewal. The new
  tests use one fixed schedule per case (`crates/core/tests/buffered_metadata_fault_drains.rs:283`), and the
  31-fragment defect above depends on the schedule. A leg added to the existing `network.rs` respects the
  brief's limit of one new test file. The brief did not ask for it, so recording a reason to decline is the
  alternative.

## Attempted and not refuted

- **Red→green evidence.** Reproduced against the production `lease_and_write`. The gate log only shows the
  first failing case, because each test stops at its first assertion, so I ran all 12 combinations of fault,
  shape and failing write. Before the fix, each returned with only the first chunk answered (1 of 8 writes, or
  3 of 24). After it, all answered, except the 2 dropped siblings in the failing RS chunk, which is the
  documented exception.
- **The returned error.** The metadata error came back in all 12, including those where a waited-for write
  also failed.
- **The `faulted` flag.** The tests do guard it: with the flag never set,
  `a_chunk_not_yet_begun_is_not_begun_after_the_fault` fails. The C5 mutants gate is still pending; this
  settles only that one mutant.
- **Criterion (e).** A refused renewal still answers `Conflict` after its wait, and a failing write with no
  metadata fault is still returned at once.
- **T4's bounded-await finding (`write.rs:543`).** It cites `FsChunkStore`. The brief rules a deadline on these
  writes out of scope, so I do not support it as an implementation defect. The gRPC case in the first finding
  is the concrete form of it that needs a decision.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:514`: **The stop flag misses partially started fragment fan-outs.** The flag is checked only before entering `write_chunk_fragments`. For more than 30 fragments (for example RS(16,16)), its `try_join_all` uses `FuturesOrdered` and can yield before every fragment future has been polled. If another chunk completes and metadata then fails, the new drain resumes the partially started chunk and can dispatch its remaining fragments after the fault. This contradicts the new stop guarantee; the tests cover only one or three fragments. Guard each fragment's initial dispatch and add a regression that faults while a large fan-out is partially started. The frozen T4 log independently flags this same case.

- NEEDS-HUMAN [impl] — `crates/core/tests/buffered_metadata_fault_drains.rs:283`: **The new concurrent error path lacks the required seeded Tier-0 regression.** All five added tests use fixed-schedule Tokio execution; fragment delays are fixed yield counts, and the diff adds no simulated metadata-failure scenario. The existing buffered-lease DST scenario does not assert this metadata-error drain contract. Add a seeded scenario to an existing DST test file covering metadata failure with outstanding writes, preservation of the metadata error, and completion of unaffected chunks when a fragment also fails. This meets the standing test-fidelity rubric while preserving the brief's one-new-test-file restriction.

No separate reuse, simplification, or efficiency findings. Validation used target-source inspection and frozen gate logs; no checks were rerun. The brief explicitly excludes changing write deadlines, so the batch review's timeout concern is not raised here.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, pending-lease metadata, commit atomicity; boundaries: core ↔ D servers, core ↔ zonal metadata, and custodian GC interaction (§14.1–§14.2).

- NEEDS-HUMAN [impl] — Missing seeded abuse-case coverage for the new metadata-error drain at `crates/core/src/write.rs:543`. The added tests at `crates/core/tests/buffered_metadata_fault_drains.rs:283` use fixed Tokio schedules without GC; the existing seeded buffered-write/GC scenario explicitly excludes error outcomes at `crates/dst/tests/network.rs:1836`. Extend that scenario with lease errors and renewal read/commit errors during delayed multi-fragment writes and concurrent GC. Assert that the failed write publishes nothing, referenced fragments survive, no new fragment calls start after the fault, and outstanding calls drain within the documented exceptions. This covers the changed concurrent path under §14.5 Torn write / half-commit observable and Premature GC, and the seeded abuse-test requirements of §14.6–§14.7 and ADR-0009.

No direct weakening of a mitigation found by source inspection. Reviewed frozen gate evidence; no builds or tests were run. This report is advisory only.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 5 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric-review gate is red, with 6 unchecked blocking entries. | results/issue\_1274/review-batch.md | T4 batched multi-pass rubric review \(gating\) |
| IMPL | P1 | For chunks of more than 30 fragments, such as RS\(16,16\) or RS\(20,11\), fragment writes start after the metadata fault because the \`faulted\` flag is checked only once per chunk. | crates/core/src/write.rs:514 | C5 reviewer; advisory adversary; advisory code-review; T4 batch-review \(3 BUG entries\) |
| IMPL | P1 | No seeded Tier-0 DST scenario covers a metadata fault \(failed lease, renewal read or renewal commit\) during a buffered PUT; the new tests use fixed Tokio schedules only. | crates/core/tests/buffered\_metadata\_fault\_drains.rs:283 | T5 reviewer; advisory adversary; advisory code-review; T4 batch-review \(2 TEST-GAP entries\) |
| HUMAN | P1 | The new drain has no bound on the cluster write path: \`connect\_fanout\` uses a gRPC client with no request deadline, so a PUT that used to report a metadata error can now hang behind a silent D server. | crates/server/src/cli/store.rs:151 | advisory adversary |
| IMPL | P2 | The seeded abuse case for the metadata-error drain is missing: it needs concurrent GC, and assertions that the failed write publishes nothing and referenced fragments survive. | crates/dst/tests/network.rs:1836 | advisory security-review |
| IMPL | P2 | The docs and the function comment say a refused renewal also starts no further fragment write, but the Conflict branch never sets \`faulted\` and still begins leased, unpolled chunks. | docs/design/architecture/06-runtime-view.md:24 | advisory adversary |
| HUMAN | P3 | The brief's prior-art check \(merged history and closed or rejected work on the affected paths\) cannot be verified independently from the one-commit target. | brief.md:62 | T4 Contribution reviewer |

Notes: The core fix holds: every chunk-store call already made is awaited after all three metadata faults, the metadata error is preserved, \(e\) is unchanged, and xtask ci and red→green pass. The criterion is still not met because \(d\) and the docs' stop promise fail above 30 fragments, the docs misdescribe the refused-renewal ending, and the gating T4 review is red. The two \[human\] §6 rows on intra-chunk cancellation and store quiescence are plan-review findings the revised brief already resolves \(it names the intra-chunk exception and promises only client-call completion\); they look stale and can be ticked, so they are not listed. C5 mutants is pending and T4 contribution is deferred to publish; neither is a finding.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix post-fault fragment dispatch: a supported RS(16,16) plan starts 210 additional calls after each metadata fault, contradicting the stop contract; `target/crates/core/src/write.rs:514`, `target/crates/core/src/write.rs:469`, `review-evidence/fanout.log:8`.
- [ ] T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work check: the brief asserts it, but the supplied target has only a synthetic base commit and no remote or PR records, so prior-art disposition cannot be independently established; `brief.md:62`, `review-evidence/prior-art.txt:2`.
- [ ] T5 Judgment — Add the required seeded Tier-0 evidence for metadata faults during concurrent writes: fixed Tokio schedules do not establish this property, and existing buffered DST excludes metadata errors; `target/AGENTS.md:205`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:283`, `target/crates/dst/tests/network.rs:1836`.
- [ ] Validation — fitness-to-purpose — Decide whether client-call completion with backend-dependent latency and the documented intra-chunk/transport exceptions is sufficient for failed PUTs; it cannot promise no later D-server writes; `brief.md:47`, `target/crates/core/src/write.rs:473`, `target/crates/traits/src/lib.rs:1510`.
- [ ] **The new wait has no bound on the cluster write path, so a PUT that used to report a metadata error can now hang.** The patch says the wait "is bounded as every fragment write's await is, by the chunk store" (`crates/core/src/write.rs:481`, `docs/design/architecture/06-runtime-view.md:24`), and the brief's scope assumes the same. But `wyrd put --endpoints` and the S3 role's cluster mode dial through `connect_fanout`, which calls plain `GrpcChunkStore::connect` (`crates/server/src/cli/store.rs:151`). That client's own doc says the channel has no request deadline, and that a call to a silent peer "would hang the future indefinitely" (`crates/chunkstore-grpc/src/client.rs:308-312`). Failing case: RS(6,3), 24 chunks, chunk 2's writes never answer, and the ninth lease fails. Before the patch the metadata error comes back at once. After it, `lease_and_write` had not returned when my 3 s timeout cut it off, stuck in the drain at `write.rs:543`. A failing renewal gives the same result. In fairness, a PUT to a silent D server with no metadata fault already hung, and so did the wait after a refused renewal. What is new is that a metadata error is now hidden behind the hang, for example when one partition cuts off both the metadata store and a D server. Decision needed: accept this and correct the two sentences, or give `connect_fanout` a request timeout (`connect_with_timeout` exists), here or in a tracked issue. The brief puts a deadline on these writes out of scope, so the builder should not choose alone.
- [ ] **"Starts no further fragment write" is false for chunks of more than 30 fragments** (`crates/core/src/write.rs:469`, `06-runtime-view.md:24`). The `faulted` flag is read once per chunk (`write.rs:514`), before `try_join_all` (`write.rs:286`). Above 30 futures, `try_join_all` switches to `FuturesOrdered`, which can return before it has polled every fragment. The drain then starts the rest. I reproduced it with a store whose writes wake themselves while being polled. RS(20,10), 30 fragments, started 0 writes after the fault. RS(20,11), 31 fragments, started 203 of its 248. RS(16,16) started 210 of 256. `--durability` accepts such schemes (`crates/server/src/cli/put_get.rs:12-23`). The default RS(6,3) is not affected. Every one of those writes was still waited for, so the brief's main criterion holds; only the stronger sentence and the comment at `write.rs:497-498` fail. Either check the flag per fragment and add a case with more than 30, or narrow the text to "starts no further chunk". The T4 gate's three `write.rs:514` findings are this defect, and they are correct.
- [ ] **The docs say a refused renewal also starts no further fragment write. It does.** `06-runtime-view.md:24` says the write "stops as it does at a refused renewal: it leases no further chunk, starts no further fragment write", and `write.rs:468-469` says it "stops the same way". The `Conflict` branch (`write.rs:531`) never sets `faulted`, so its wait begins chunks that were leased but not yet polled. Failing case: a store that answers on the first poll, with the first chunk's lease lapsed. The refused renewal ends with 8 of 8 chunks written (24 fragments under RS(2,1)), 7 of them begun after the refusal. The same schedule with a failing renewal ends with 1 chunk written. Fix the wording, not the code. Existing tests pin the refusal behaviour: setting the flag there breaks three tests in `crates/core/tests/buffered_lease_renewal.rs`, including the one at `:322`. The brief also wants that path unchanged. The text should say the two endings differ here.
- [ ] **No seeded DST run covers a metadata fault during a buffered PUT.** This is the T4 gate's test-gap finding, and it matches the rubric's *Test fidelity* rule. Property 9 can delay a renewal (`crates/dst/tests/network.rs:1431`), but none of its legs (`:1647-1661`) fails a lease or a renewal. The new tests use one fixed schedule per case (`crates/core/tests/buffered_metadata_fault_drains.rs:283`), and the 31-fragment defect above depends on the schedule. A leg added to the existing `network.rs` respects the brief's limit of one new test file. The brief did not ask for it, so recording a reason to decline is the alternative.
- [ ] `crates/core/src/write.rs:514`: **The stop flag misses partially started fragment fan-outs.** The flag is checked only before entering `write_chunk_fragments`. For more than 30 fragments (for example RS(16,16)), its `try_join_all` uses `FuturesOrdered` and can yield before every fragment future has been polled. If another chunk completes and metadata then fails, the new drain resumes the partially started chunk and can dispatch its remaining fragments after the fault. This contradicts the new stop guarantee; the tests cover only one or three fragments. Guard each fragment's initial dispatch and add a regression that faults while a large fan-out is partially started. The frozen T4 log independently flags this same case.
- [ ] `crates/core/tests/buffered_metadata_fault_drains.rs:283`: **The new concurrent error path lacks the required seeded Tier-0 regression.** All five added tests use fixed-schedule Tokio execution; fragment delays are fixed yield counts, and the diff adds no simulated metadata-failure scenario. The existing buffered-lease DST scenario does not assert this metadata-error drain contract. Add a seeded scenario to an existing DST test file covering metadata failure with outstanding writes, preservation of the metadata error, and completion of unaffected chunks when a fragment also fails. This meets the standing test-fidelity rubric while preserving the brief's one-new-test-file restriction.
- [ ] Missing seeded abuse-case coverage for the new metadata-error drain at `crates/core/src/write.rs:543`. The added tests at `crates/core/tests/buffered_metadata_fault_drains.rs:283` use fixed Tokio schedules without GC; the existing seeded buffered-write/GC scenario explicitly excludes error outcomes at `crates/dst/tests/network.rs:1836`. Extend that scenario with lease errors and renewal read/commit errors during delayed multi-fragment writes and concurrent GC. Assert that the failed write publishes nothing, referenced fragments survive, no new fragment calls start after the fault, and outstanding calls drain within the documented exceptions. This covers the changed concurrent path under §14.5 Torn write / half-commit observable and Premature GC, and the seeded abuse-test requirements of §14.6–§14.7 and ADR-0009.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-
- [ ] **The mixed-failure criterion overlooks cancellation inside each chunk.** `brief.md:12-18` promises completion of every started fragment after a metadata error, including when a drained write fails, while `brief.md:38-40` excludes changes to fragment-failure behavior. On the target, `crates/core/src/write.rs:493` queues chunk futures, and each chunk uses fail-fast `try_join_all` (`crates/core/src/write.rs:260-284`): one fragment error drops that chunk's pending sibling futures. Merely draining every queued chunk therefore cannot satisfy the promised fragment guarantee. The `EcScheme::None` reproduction (`brief.md:41`) cannot expose this. Resolve the mixed-failure exception explicitly, or include fragment draining during metadata-error handling in scope; require a multi-fragment case where a fragment fails after the metadata fault while a sibling remains pending. Preserve the ordinary fragment-error behavior promised in `brief.md:20-21`.
- [ ] **The store-quiescence invariant exceeds what the proposed test and drain can establish.** `brief.md:27-28` promises that nothing remains “acting on the store,” and `brief.md:18` retains the metadata error even when a drained fragment fails. But the buffered writer passes no authorization deadline (`crates/core/src/write.rs:282`); the trait explicitly calls that write unbounded (`crates/traits/src/lib.rs:1510-1513`). The production adapter also states that a client timeout cannot distinguish a definite refusal from a write that “may still land” (`crates/chunkstore-grpc/src/client.rs:422-429`). Thus even awaiting every fragment future through a transport error cannot guarantee that the D server has stopped writing. Revise the criterion and both planned documentation changes to distinguish completion of client futures from remote completion, explicitly covering transport errors masked by the metadata error. Otherwise this promises a separate remote-write guarantee that the yielding-store counters cannot verify.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix post-fault fragment dispatch: a supported RS(16,16) plan starts 210 additional calls after each metadata fault, contradicting the stop contract; `target/crates/core/src/write.rs:514`, `target/crates/core/src/write.rs:469`, `review-evidence/fanout.log:8`.; T4 Contribution — Confirm the affected-path merged-history and closed/rejected-work check: the brief asserts it, but the supplied target has only a synthetic base commit and no remote or PR records, so prior-art disposition cannot be independently established; `brief.md:62`, `review-evidence/prior-art.txt:2`.; T5 Judgment — Add the required seeded Tier-0 evidence for metadata faults during concurrent writes: fixed Tokio schedules do not establish this property, and existing buffered DST excludes metadata errors; `target/AGENTS.md:205`, `target/crates/core/tests/buffered_metadata_fault_drains.rs:283`, `target/crates/dst/tests/network.rs:1836`.; **"Starts no further fragment write" is false for chunks of more than 30 fragments** (`crates/core/src/write.rs:469`, `06-runtime-view.md:24`). The `faulted` flag is read once per chunk (`write.rs:514`), before `try_join_all` (`write.rs:286`). Above 30 futures, `try_join_all` switches to `FuturesOrdered`, which can return before it has polled every fragment. The drain then starts the rest. I reproduced it with a store whose writes wake themselves while being polled. RS(20,10), 30 fragments, started 0 writes after the fault. RS(20,11), 31 fragments, started 203 of its 248. RS(16,16) started 210 of 256. `--durability` accepts such schemes (`crates/server/src/cli/put_get.rs:12-23`). The default RS(6,3) is not affected. Every one of those writes was still waited for, so the brief's main criterion holds; only the stronger sentence and the comment at `write.rs:497-498` fail. Either check the flag per fragment and add a case with more than 30, or narrow the text to "starts no further chunk". The T4 gate's three `write.rs:514` findings are this defect, and they are correct.; **The docs say a refused renewal also starts no further fragment write. It does.** `06-runtime-view.md:24` says the write "stops as it does at a refused renewal: it leases no further chunk, starts no further fragment write", and `write.rs:468-469` says it "stops the same way". The `Conflict` branch (`write.rs:531`) never sets `faulted`, so its wait begins chunks that were leased but not yet polled. Failing case: a store that answers on the first poll, with the first chunk's lease lapsed. The refused renewal ends with 8 of 8 chunks written (24 fragments under RS(2,1)), 7 of them begun after the refusal. The same schedule with a failing renewal ends with 1 chunk written. Fix the wording, not the code. Existing tests pin the refusal behaviour: setting the flag there breaks three tests in `crates/core/tests/buffered_lease_renewal.rs`, including the one at `:322`. The brief also wants that path unchanged. The text should say the two endings differ here.; **No seeded DST run covers a metadata fault during a buffered PUT.** This is the T4 gate's test-gap finding, and it matches the rubric's *Test fidelity* rule. Property 9 can delay a renewal (`crates/dst/tests/network.rs:1431`), but none of its legs (`:1647-1661`) fails a lease or a renewal. The new tests use one fixed schedule per case (`crates/core/tests/buffered_metadata_fault_drains.rs:283`), and the 31-fragment defect above depends on the schedule. A leg added to the existing `network.rs` respects the brief's limit of one new test file. The brief did not ask for it, so recording a reason to decline is the alternative.; `crates/core/src/write.rs:514`: **The stop flag misses partially started fragment fan-outs.** The flag is checked only before entering `write_chunk_fragments`. For more than 30 fragments (for example RS(16,16)), its `try_join_all` uses `FuturesOrdered` and can yield before every fragment future has been polled. If another chunk completes and metadata then fails, the new drain resumes the partially started chunk and can dispatch its remaining fragments after the fault. This contradicts the new stop guarantee; the tests cover only one or three fragments. Guard each fragment's initial dispatch and add a regression that faults while a large fan-out is partially started. The frozen T4 log independently flags this same case.; `crates/core/tests/buffered_metadata_fault_drains.rs:283`: **The new concurrent error path lacks the required seeded Tier-0 regression.** All five added tests use fixed-schedule Tokio execution; fragment delays are fixed yield counts, and the diff adds no simulated metadata-failure scenario. The existing buffered-lease DST scenario does not assert this metadata-error drain contract. Add a seeded scenario to an existing DST test file covering metadata failure with outstanding writes, preservation of the metadata error, and completion of unaffected chunks when a fragment also fails. This meets the standing test-fidelity rubric while preserving the brief's one-new-test-file restriction.; Missing seeded abuse-case coverage for the new metadata-error drain at `crates/core/src/write.rs:543`. The added tests at `crates/core/tests/buffered_metadata_fault_drains.rs:283` use fixed Tokio schedules without GC; the existing seeded buffered-write/GC scenario explicitly excludes error outcomes at `crates/dst/tests/network.rs:1836`. Extend that scenario with lease errors and renewal read/commit errors during delayed multi-fragment writes and concurrent GC. Assert that the failed write publishes nothing, referenced fragments survive, no new fragment calls start after the fault, and outstanding calls drain within the documented exceptions. This covers the changed concurrent path under §14.5 Torn write / half-commit observable and Premature GC, and the seeded abuse-test requirements of §14.6–§14.7 and ADR-0009.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1274/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
