# Result — issue 1288 / published-write-answers-success

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a write that has taken effect can answer an error. Once the publishing commit lands, the
  write deletes its `pending:` entries in a second commit, `write::release`, and passes that commit's
  failure on with `?` (`crates/server/src/lib.rs:479-482`). A client told that its PUT or CopyObject
  failed may retry it over a later write. The same `?` follows the publishing commit in both functions
  behind `wyrd put`: `write_new_object` (`crates/core/src/write.rs:569`) and `write_new_object_placed`
  (`:641`).
- Success criterion: once the publishing commit has answered `Committed`, the write answers success,
  whatever happens to the removal of its pending entries. A new test,
  `crates/server/tests/published_write_release_fault.rs`, uses a metadata store that fails every commit
  that only deletes `pending:` keys:
  (a) a buffered PUT, a streaming PUT (new key and overwrite of each) and a CopyObject through
  `Gateway`, and `write_new_object` and `write_new_object_placed`, all answer success. The
  PUT and copy answers carry the same facts as with a healthy store, and the object reads back whole;
  (b) the same when the removal answers `CommitUnknownResult`, in both forms that error can take: the store
  did not apply the batch, and the store **did** apply it and then answered the error;
  (c) the failed removal is reported: one warning event per write, naming the key or the write, the number
  of entries whose removal was **attempted**, and the cause. It says that they may have been left behind.
  It does not say that they were, nor how many: after `CommitUnknownResult` nobody knows
  (`crates/traits/src/lib.rs:208-216`, `:243-250`). The text holds in both forms of (b);
  (d) entries left behind do no harm: the object is still readable, and an overwrite and a delete of it
  succeed afterwards;
  (e) a **publishing** commit that fails or loses still answers its error or conflict, exactly as today.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the answer of every write path that removes pending entries after a winning commit: the
  gateway's shared commit step and the two whole-write functions in core. `write::release` itself may
  keep reporting failure to callers that want to know. / out of scope: retrying the removal; how expired
  pending entries are removed. State the leftover's fate truthfully in the comment at the call. It costs no
  bytes: GC never reclaims a fragment a committed object names, and after a delete the grace mark
  outranks the expired lease (`crates/custodian/src/gc.rs:903-912`, `:945-957`). But nothing removes it
  while the object lives. Where the operator arms `--gc-expired-pending`, GC deletes the entry together
  with the chunk's last fragment (`gc.rs:671-682`); in the default deployment nothing ever does. A crash
  between the two commits leaves the same entry today, so this adds no new kind of leftover.
  **This is a partial fix of the issue, on purpose.** The issue also expects the entries to be "cleaned up
  later". #1301 (open) owns that: its first case is an object published by a writer that failed to release
  its leases, and it names #1288. It covers a custodian run with `--gc-expired-pending`; without the flag,
  the default, GC does not touch these entries by design (#557). Put `// deferred: #1301` at each site
  where the failed removal is reported, and name #1301 in the PR text.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran, 5 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 12 of 12 instrumentable changed lines executed (floor 80%); 12 of 71 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1288 patch correctly preserves successful PUT, CopyObject, and core-write answers after a confirmed publishing commit despite pending-entry cleanup errors.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The success boundary is a publishing commit that answered `Committed`; publishing errors remain errors, and later cleanup is explicitly separate work (`brief.md:11`, `brief.md:26`, `brief.md:50`). |
| C2 Reproduction (red pre-fix) | PASS | Independent stashing reproduced five failures while the objects remained readable; both publishing-error tests still passed (`reviewer-rerun.log:269`, `reviewer-rerun.log:314`; `crates/server/tests/published_write_release_fault.rs:519`). |
| C3 Change | PASS | All three client-facing release sites are covered within the five-file scope; the sole new test uses existing APIs and the supplied patch matches the restored target (`crates/core/src/write.rs:696`, `crates/core/src/write.rs:769`, `crates/server/src/lib.rs:480`, `reviewer-integrity.log:13`). |
| C4 Verification (red→green) | PASS | Independent restoration made all seven tests pass; scanners also pass, and the frozen full-CI log records successful compilation, tests and checks (`reviewer-rerun.log:354`, `reviewer-scanners.log:28`, `gate-logs/C4-ci.log:6792`). |
| C5 Causal adequacy | PASS | Cleanup can no longer overturn a confirmed publication, while unknown publishing outcomes still fail; the fix removes erroneous error propagation without a capability probe (`crates/core/src/write.rs:482`, `crates/server/tests/published_write_release_fault.rs:856`, `crates/server/tests/published_write_release_fault.rs:887`). |
| T1 Structure | PASS | The shared policy stays behind the metadata trait seam, and architecture documentation describes the changed success boundary without a schema or dependency change (`crates/core/src/write.rs:482`, `docs/design/architecture/05-building-block-view.md:309`). |
| T2 Shape | PASS | Low-level callers retain release errors, and the shared client-facing helper cannot accidentally propagate them; warning fields distinguish attempted removal from an unknown outcome (`crates/core/src/write.rs:446`, `crates/core/src/write.rs:482`, `crates/core/src/write.rs:493`). |
| T3 Runtime | PASS | Executed cases preserve readback, overwrite/delete behavior and one warning per failed cleanup; tests bound their runtime and abort the S3 helper on drop (`crates/server/tests/published_write_release_fault.rs:306`, `crates/server/tests/published_write_release_fault.rs:350`, `crates/server/tests/published_write_release_fault.rs:560`, `crates/server/tests/published_write_release_fault.rs:759`). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote, so the brief's clearance cannot be substantiated from this bundle (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`, `brief.md:63`). |
| T5 Judgment | PASS | No builder-fixable concern remains: publishing ambiguity is preserved, helper teardown is owned, and cleanup deferrals remain settled under the standing protocol (`crates/server/tests/published_write_release_fault.rs:100`, `crates/server/tests/published_write_release_fault.rs:350`, `crates/core/src/write.rs:488`, `AGENTS.md:217`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this partial fix is sufficient for sign-off and closure of #1288 — successful responses are repaired, but pending-entry cleanup remains assigned to #1301 and is not guaranteed in the default deployment (`brief.md:50`, `brief.md:74`, `docs/design/architecture/06-runtime-view.md:38`). |

No implementation defect was found. The independent regression run establishes the requested failure boundary, and the source review confirms that ambiguous publishing outcomes still reach the caller. Prior-art confirmation and fitness-to-purpose remain human decisions; this report does not gate acceptance.

- Independent verification used `cargo test --offline --locked -p wyrd-server --test published_write_release_fault`, retaining the new test while stashing the four tracked changed files. The pre-fix result was five failures and two passes; after `git stash pop`, all seven passed. The assertions read the object before inspecting the answer, so the red result demonstrates the reported defect rather than a compilation failure (`reviewer-rerun.log:282`, `reviewer-rerun.log:354`; `crates/server/tests/published_write_release_fault.rs:519`).
- Independently rerun scanners passed: patch whitespace, formatting, spelling, docs lint, rendering/link audit, DST shared-state scan, and conformance vectors (`reviewer-scanners.log:1`, `reviewer-scanners.log:18`, `reviewer-scanners.log:24`, `reviewer-scanners.log:28`).
- The full CI, coverage and TiKV feature checks below are adjudicated from their frozen logs; they were not independently rerun as complete suites. The supplied target is readable and matches the patch. Its synthetic history limits prior-art investigation, not compilation or patch applicability (`reviewer-integrity.log:1`, `reviewer-prior-art.log:1`). No `INTEGRATION.md` is present in that target (`reviewer-prior-art.log:20`).

| Frozen gate | Adjudication |
|-------------|--------------|
| C4-ci | PASS from captured execution: formatting, clippy, build, tests, dependency checks, conformance and DST completed (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:6037`, `gate-logs/C4-ci.log:6792`). |
| C4-verify | PASS, independently reproduced: five red tests before the fix and all seven green afterward (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:60`; `reviewer-rerun.log:354`). |
| C4-diff-cov | PASS from captured execution: 12/12 instrumentable changed lines executed; 59 other changed production lines were unscored, so this is not coverage of every changed line (`gate-logs/C4-diff-cov.log:1160`, `gate-logs/C4-diff-cov.log:1173`). |
| C5-mutants | The frozen run obtained no mutation verdict: its unmutated baseline timed out after 300 seconds. This is a runner/budget caveat, not evidence of a patch defect or surviving mutant (`gate-logs/C5-mutants.log:10`, `gate-logs/C5-mutants.log:1255`). |
| T4-batch-review | PASS from captured execution: three review passes report no findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A: contribution artifacts are intentionally drafted later; the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS from captured compilation of the TiKV crate and server feature selection; this does not assert a live-cluster test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

The independent focused mutation check supplies additional evidence without changing the frozen gate's result. With compiler lints capped and this regression target selected for both build and execution, the baseline passed and all six compilable mutants were caught; two generated `Ok(Default::default())` replacements were unviable because `CommitOutcome` does not implement `Default`. This was a focused check, not a rerun of the original whole-crate campaign (`reviewer-mutants-capped.log:2`, `reviewer-mutants-capped.log:5`, `reviewer-mutants-capped.log:14`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1288, iteration 3

**Verdict: I tried to refute the fix and could not.** No builder-fixable defect found. One question for the human, and two notes that need no rebuild.

## Finding

- NEEDS-HUMAN [human] — `crates/core/src/write.rs:487`, `crates/server/src/lib.rs:483-484`: a removal that is **slow** rather than failed can still produce the symptom of #1288. The write awaits the removal before it answers. **Failing case:** on TiKV, the publishing commit answers `Committed`, then the region that holds the `pending:` keys loses its leader. The removal may take up to the store's 50 s default deadline (`crates/metadata-tikv/src/lib.rs:181`). An S3 client with a shorter read timeout, for example 30 s, gives up on a PUT that has landed and may send it again over a later write. This comes from reading the code; I did not run it on TiKV, and no test here covers a slow removal. It is not a regression: the base waited just as long. The patch says so openly (`docs/design/architecture/06-runtime-view.md:38`, "sets no limit of its own"). Decide whether that is acceptable for closing #1288, or whether a follow-up should bound the wait or answer first. It may repeat one of the three deferred findings, which I cannot see.

## Notes, no action asked

- `crates/core/src/write.rs:494` logs only the error's top line (`error = %error`). Before the patch, the S3 front door logged this same failure with its full `cause_chain` (`crates/gateway-s3/src/error.rs:145`). **Case:** a TiKV transport error while the removal takes its locks (`crates/metadata-tikv/src/lib.rs:1463`) would now read "gRPC error: transport error", without the underlying reason. FoundationDB errors and `CommitUnknownResult` keep their code or detail in the top line. Other warnings in the server crate log the same way (`crates/server/src/container_delete.rs:335`), so I do not think it is worth another round.
- `check-gates.json`, row `C5-mutants`, is still pending. When it runs, a clean result will say nothing about `release_published` itself: the generated mutant that empties the function does not compile, because unused variables are errors in this workspace. I mutated it by hand instead; see below.

## What I attacked, and what held

- **Red to green, reproduced in a scratch copy.** With production reverted, 5 of 7 tests fail, each because the write answered the injected error for an object that is there. With the fix, all 7 pass. The two (e) tests are green on both sides, as the brief asks. 25 repeat runs gave no failure.
- **Production path.** The tests drive the real `Gateway`, the S3 front door through a stock SDK, and the two core functions. Only the metadata store's answers are scripted (`crates/server/tests/published_write_release_fault.rs`).
- **Could the test pass for the wrong reason?** Four hand-made mutants were all caught: `release_published` does nothing, no empty-object guard, the gateway drops the error without a warning, and a wrong entry count. A narrow `cargo mutants` run over the changed functions gave 8 mutants: 2 caught, 6 that do not compile, 0 missed.
- **A removal that answers `Conflict` and is dropped silently** (`release` ignores the outcome). Not reachable: the removal has no preconditions, and the store contract forbids `Conflict` for such a batch. TiKV returns an error instead (`crates/metadata-tikv/src/lib.rs:1463`).
- **Another error after the publishing commit.** None found in `commit_written`, `put_object`, `stream_publish`, the copy handler or the two core functions. All three production calls that followed a publishing commit with `release(...)?` are converted (`crates/server/src/lib.rs:483`, `crates/core/src/write.rs:698`, `:771`).
- **The text on what becomes of a leftover entry** (`crates/core/src/write.rs:464-481`, `docs/design/architecture/06-runtime-view.md:36-38`). I checked it against `crates/custodian/src/gc.rs` and `crates/custodian/src/restore.rs`, and it holds. The remaining cleanup and the race with a moved fragment are tracked in #1301 and #1314, so I treat them as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings. The shared helper suppresses only post-publication release errors (`crates/core/src/write.rs:482`); all three callers retain publishing errors and conflicts (`crates/core/src/write.rs:695`, `crates/core/src/write.rs:768`, `crates/server/src/lib.rs:480`). The regression tests exercise failed releases, both applied and unapplied unknown outcomes, publishing failures, and fixture teardown (`crates/server/tests/published_write_release_fault.rs:199`, `crates/server/tests/published_write_release_fault.rs:350`, `crates/server/tests/published_write_release_fault.rs:821`).
- No actionable reuse, simplification, or efficiency findings. The three callers share one helper, which reuses `release` and avoids an empty cleanup commit (`crates/core/src/write.rs:482`).

Validation: inspected the target source and frozen gate logs; no builds were rerun. The recorded CI and TiKV checks passed. All seven regression tests passed with the fix; five failed when the production fix was reverted. This diff is clean on both advisory lenses.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, pending leases, fragments, and operational logs. Boundaries: client–gateway (L1), gateway/core–metadata (L4), and custodian reclamation of stored fragments.

- No security findings or adverse security effect identified. Cleanup errors are suppressed only after publication answers `Committed` (`crates/server/src/lib.rs:480`, `crates/core/src/write.rs:696`, `crates/core/src/write.rs:769`). Publication errors and conflicts retain their existing handling; the patch does not relax admission, lease validation, or atomic publication (§14.5 Torn write / half-commit observable; ADR-0015).
- The cleanup still performs the same pending-entry deletion (`crates/core/src/write.rs:446`); retained entries and the deferred cleanup are existing states, not a new reclamation mechanism. Reference protection and reader grace remain unchanged (`crates/custodian/src/gc.rs:854`, `crates/custodian/src/gc.rs:907`; §14.5 Premature GC; §14.6–§14.7). The new warning follows the existing object-key/error logging convention (`crates/core/src/write.rs:489`, `crates/gateway-s3/src/error.rs:137`; §14.4 Information disclosure), with no new credential or payload disclosure identified.

Validation: read-only source review. The new tests assert whole-object readback and preserve publication-error handling, including an applied-but-unknown commit (`crates/server/tests/published_write_release_fault.rs:521`, `crates/server/tests/published_write_release_fault.rs:821`). Existing GC assertions still require referenced and within-grace fragments to survive (`crates/dst/tests/custodian.rs:1092`; §14.7). Frozen `gate-logs/C4-ci.log` reports these tests passing; `gate-logs/C4-verify.log` records seven passing tests with the fix and five failures without it. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A removal that stalls rather than fails still holds back a published write's success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout may still retry over a later write. | crates/core/src/write.rs:487 | check-advisory-adversary \(also two findings deferred from earlier rounds, at crates/core/src/write.rs:484/:487 and crates/server/src/lib.rs:483-484\) |
| HUMAN | P2 | Prior art \(merged history, and closed or rejected PRs by the five affected paths\) cannot be confirmed from the one-commit synthetic target with no remote. | brief.md:63 | check-review T4 Contribution \(also T5 prior-art finding deferred from an earlier round\) |
| HUMAN | P2 | The patch is a partial fix: leftover pending entries are not cleaned up, the cleanup is assigned to #1301, and a default deployment never removes them. | brief.md:40-50 | open-items §6 \(plan-review finding, carried to sign-off by the brief\) |
| IMPL | P3 | The C5 mutants gate obtained no verdict because the unmutated baseline cargo test timed out after 300 s. | gate-logs/C5-mutants.log:10 | C5 surviving mutants \(cargo mutants --in-diff\) |
| IMPL | P3 | The new warning logs only the error's top line \(error = %error\), losing the cause\_chain the S3 front door logged before, for example the underlying reason of a TiKV transport error. | crates/core/src/write.rs:494 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Raise or scope the C5 mutants baseline timeout so whole-crate in-diff runs complete
* Log the full error cause chain in release\_published's warning

Notes: All gating gates pass \(xtask ci, batch review clean, tikv compile\). Red→green was reproduced independently \(5 of 7 tests red before the fix, 7 green after\), and the reviewer, code review and security review found no implementation defect. Three §6 items are left out of the list: the plan-review item on the unknown-outcome warning wording, which the revised brief resolved and the patch implements \("attempted" count, "may have been left"\); and the two deferred stalled-removal findings, which are merged into the single P1 HUMAN finding above. The builder notes that two statements in the brief's Scope do not hold with --gc-expired-pending on: GC can delete a live object's entry after a repair, and a leftover can cost a fragment during a move \(#1314\). The patch's text follows the code. The PR should name #1301 and #1314. Contribution artifacts are deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote, so the brief's clearance cannot be substantiated from this bundle (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`, `brief.md:63`).
- [ ] Validation — fitness-to-purpose — Decide whether this partial fix is sufficient for sign-off and closure of #1288 — successful responses are repaired, but pending-entry cleanup remains assigned to #1301 and is not guaranteed in the default deployment (`brief.md:50`, `brief.md:74`, `docs/design/architecture/06-runtime-view.md:38`).
- [ ] `crates/core/src/write.rs:487`, `crates/server/src/lib.rs:483-484`: a removal that is **slow** rather than failed can still produce the symptom of #1288. The write awaits the removal before it answers. **Failing case:** on TiKV, the publishing commit answers `Committed`, then the region that holds the `pending:` keys loses its leader. The removal may take up to the store's 50 s default deadline (`crates/metadata-tikv/src/lib.rs:181`). An S3 client with a shorter read timeout, for example 30 s, gives up on a PUT that has landed and may send it again over a later write. This comes from reading the code; I did not run it on TiKV, and no test here covers a slow removal. It is not a regression: the base waited just as long. The patch says so openly (`docs/design/architecture/06-runtime-view.md:38`, "sets no limit of its own"). Decide whether that is acceptable for closing #1288, or whether a follow-up should bound the wait or answer first. It may repeat one of the three deferred findings, which I cannot see.
- [ ] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [ ] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.
- [ ] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).
- [ ] `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.
- [ ] `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm merged and closed/rejected prior art by all five affected paths — the supplied target has one synthetic commit and no remote, so the brief's clearance cannot be substantiated from this bundle (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`, `brief.md:63`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
