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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 12 of 12 instrumentable changed lines executed (floor 80%); 12 of 66 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.88s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1288: keep confirmed PUT/CopyObject writes successful when pending-entry removal fails; no implementation defect found, with fitness-to-purpose reserved for maintainer sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Confirmed publication is the success boundary; ambiguous publication and eventual cleanup have explicit, distinct scope (brief.md:11; brief.md:41; docs/design/architecture/06-runtime-view.md:36). |
| C2 Reproduction (red pre-fix) | PASS | Independent stashing of the production fix reproduced five assertion failures despite published objects; both publishing-failure tests remained green (reviewer-rerun.log:266; reviewer-rerun.log:311). |
| C3 Change | PASS | All three client-answer paths preserve confirmed success while retaining publishing errors/conflicts; the sole added test compiles against the base (crates/core/src/write.rs:695; crates/core/src/write.rs:768; crates/server/src/lib.rs:480; reviewer-rerun.log:263). |
| C4 Verification (red→green) | PASS | Independent restoration produced seven passing tests, and local formatting, lint, shared-state and conformance checks passed; broader CI/coverage evidence is identified below (reviewer-rerun.log:347; reviewer-validation.log:260; reviewer-validation.log:265; reviewer-validation.log:269). |
| C5 Causal adequacy | PASS | Cleanup errors can no longer replace a confirmed publication's answer; this removes the erroneous error propagation, with no capability probe or load-time workaround (crates/core/src/write.rs:487; crates/server/src/lib.rs:481). |
| T1 Structure | PASS | The policy remains at the core write seam using MetadataStore; existing callers retain access to fallible release without new backend coupling or dependencies (crates/core/src/write.rs:446; crates/core/src/write.rs:482). |
| T2 Shape | PASS | Operators receive one warning with object identity, attempted count and cause, without claiming an unknown removal definitely left entries; empty objects produce no false warning (crates/core/src/write.rs:483; crates/core/src/write.rs:489; crates/server/tests/published_write_release_fault.rs:306). |
| T3 Runtime | PASS | Cleanup retains the existing wait for the store’s answer and adds no deadline, retry or background work; the fixture bounds each test and aborts its serving task on drop (crates/core/src/write.rs:457; crates/server/tests/published_write_release_fault.rs:353; crates/server/tests/published_write_release_fault.rs:560). |
| T4 Contribution | PASS | Living docs match the confirmed/unknown publication distinction; merged history and all 595 closed/merged PRs were checked by all five affected paths, with no competing or rejected version of this fix found (docs/design/architecture/06-runtime-view.md:36; reviewer-prior-art.log:252; reviewer-prior-art.log:396; reviewer-prior-art.log:403). |
| T5 Judgment | PASS | Tests distinguish applied and unapplied unknown outcomes for both commits, check subsequent read/overwrite/delete behavior, and discharge the earlier helper-task lifetime defect (crates/server/tests/published_write_release_fault.rs:199; crates/server/tests/published_write_release_fault.rs:350; crates/server/tests/published_write_release_fault.rs:759; crates/server/tests/published_write_release_fault.rs:856). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the response-semantics-only delivery of #1288 — cleanup remains assigned to #1301, default deployments retain leftover entries, and unknown publishing outcomes still answer errors (brief.md:74; docs/design/architecture/06-runtime-view.md:36; docs/design/architecture/06-runtime-view.md:38). |

The independently reproduced behavior supports the patch's stated scope. Running `cargo test --offline --locked -p wyrd-server --test published_write_release_fault` with the tracked fix stashed and the new test retained gave 5 failed / 2 passed; after `git stash pop`, it gave 7 passed / 0 failed. The failures were the intended assertions, not compilation or host failures. The tests exercise real in-memory redb, filesystem chunks and a loopback S3 server with SDK retries disabled, including both applied and unapplied unknown commits. The brief declares no external dependency, and none was substituted for these checks (brief.md:57; crates/server/tests/published_write_release_fault.rs:137; crates/server/tests/published_write_release_fault.rs:415).

Gate evidence is limited to what each execution actually shows:

- **C4-ci — PASS:** local `cargo fmt --all -- --check`, `typos`, docs lint, Clippy for core/server with all targets and warnings denied, `cargo xtask statics`, and `cargo xtask conformance` passed (reviewer-validation.log:1; reviewer-validation.log:260; reviewer-validation.log:269). The full workspace CI invocation was adjudicated from its frozen log, which records compilation, tests, dependency checks and seeded DST, ending with all checks passed (gate-logs/C4-ci.log:32; gate-logs/C4-ci.log:573; gate-logs/C4-ci.log:6018; gate-logs/C4-ci.log:6322; gate-logs/C4-ci.log:6792).
- **C4-verify — PASS:** the frozen 5-red/7-green result agrees with the independent rerun (gate-logs/C4-verify.log:14; gate-logs/C4-verify.log:61; reviewer-rerun.log:311; reviewer-rerun.log:347).
- **C4-diff-cov — PASS from frozen evidence:** 12/12 instrumentable changed lines executed; 54 other changed production lines were unscored. This is not a claim that all 66 changed lines were measured (gate-logs/C4-diff-cov.log:1160; gate-logs/C4-diff-cov.log:1173).
- **C5-mutants — independent supplemental check:** the harness row is pending for its settled round (check-gates.json:70). An independent diff-scoped run using the regression suite tested eight candidates: two caught, six unviable, zero surviving or timed out. The unviable cases failed compilation on unused-variable denials or the absence of `CommitOutcome: Default`; they are not test catches (reviewer-mutants.log:4; reviewer-mutants.log:6).
- **T4-batch-review — PASS from frozen evidence:** all three review passes report no findings (gate-logs/T4-batch-review.log:10).
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit is owed at publish (gate-logs/T4-contribution.log:10).
- **host-tikv — PASS from frozen evidence:** both requested feature selections completed Clippy compilation. This establishes compilation, not a live-cluster fault campaign (gate-logs/host-tikv.log:2; gate-logs/host-tikv.log:213).

The path-based prior-art check is complete. It enumerated merged history separately for each changed path and compared the full changed-file lists of all 595 closed/merged PRs. The only closed-unmerged overlap, PR #647, concerns segmented chunk maps, not post-publication release errors; its description supplies no rejected version of this fix (reviewer-prior-art.log:356; reviewer-prior-art.log:401). The earlier missing-history concern is discharged by this investigation.

The standing rubric's cleanup deferrals remain settled. The documented lease-move race is already tracked as #1314 at the affected GC branch; cleanup is explicitly deferred to #1301. Neither is raised as a new implementation finding (crates/custodian/src/gc.rs:990; crates/core/src/write.rs:488). The empty-plan check is a data boundary, not a capability probe. No new clock source, persisted field, dependency, workflow, or concurrent/destructive production path is introduced.

Source citations resolve against the supplied, patch-applied `$PDCA_TARGET`; evidence-file citations resolve in the review sandbox. The patch reverse-check succeeds, the original tracked changes and sole new test are restored, and no reviewer stash remains. No `INTEGRATION.md` was supplied or exists in the target; the provided standing rubric was applied.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary: issue 1288

I could not refute the fix. The red→green proof holds, and it covers each changed call site separately. One comment became false because of this patch, and one limit of the fix needs a human decision.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:1080`: the patch makes an existing comment in the same file false. The doc of `sweep_expired_leases` says it reports skipped rows "through the one channel this module has, its result (it has no `tracing` seam)". That was true on the base, where `write.rs` had no `tracing` call. The patch adds `tracing::warn!` at `crates/core/src/write.rs:489`, so the module now logs. A reader would take the comment as the reason this sweep stays silent, and that reason no longer holds. Reword it to speak of the sweep only, for example "through its result; this sweep logs nothing".

- NEEDS-HUMAN [human] — `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.
  - **Failing case, run in a scratch copy:** I made the test's store never answer the removal. A buffered PUT, a streaming PUT, a CopyObject and `write_new_object` were each published, and none answered before the test's deadline, which I had cut to 5 s.
  - **In production** the store's own deadline bounds the wait: 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client or proxy with a 30 s read timeout gives up first on TiKV and may resend the PUT over a later write, which is the symptom of #1288.
  - The patch states this wait openly (`crates/core/src/write.rs:456`, `docs/design/architecture/06-runtime-view.md:38`), so it is not hidden, and the base waited the same way. **To decide:** accept the store's deadline as the bound, or ask for a shorter bound or a removal that does not hold up the answer. If this is already one of the findings held for handover, count it once.

## Attempted and not refuted

- **The evidence.** The new test passes 7 of 7 in a scratch build, and 50 repeat runs (10 of them on one test thread) gave no failure. The frozen red run (`gate-logs/C4-verify.log`) stops at the first failure in each test, so it does not show `write_new_object_placed` red. I reverted each site alone, and the test went red for each: `crates/core/src/write.rs:698`, `crates/core/src/write.rs:771` and `crates/server/src/lib.rs:483`.
- **Weak assertions.** `C5-mutants` has not run yet, so I made six more changes by hand, and the test caught all six: no guard for an empty object, a wrong entry count, "were left behind" in place of "may have been", no warning, no removal at all, and a removal after a lost commit.
- **A silent `Conflict`.** `write::release` drops the outcome of the removal commit, so a `Conflict` would leave entries with no warning. The store contract rules this out: a batch with no preconditions never answers `Conflict` (`crates/traits/src/lib.rs`, `CommitOutcome`, clause 3), and the TiKV adapter follows it.
- **A lost warning.** `wyrd put` used to print the error, so I checked that the warning is still seen. `run` installs the log sink before any command, at level `info`, on stderr.
- **Other steps after the commit.** The buffered PUT, the streaming PUT, the CopyObject handler and both `wyrd put` paths have no further step that can fail once the publishing commit has answered.
- **What the text says about leftover entries.** The statements in `crates/core/src/write.rs:467-481` match `crates/custodian/src/gc.rs` and `crates/custodian/src/restore.rs`. I checked this by reading, not by running GC. The brief is the one that overstates: it says a leftover "costs no bytes", while #1314, already tracked at `crates/custodian/src/gc.rs:990`, can delete a named fragment when `--gc-expired-pending` is on. The patch says so correctly.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No patch-introduced correctness findings. The release helper preserves confirmed publication success and reports uncertain cleanup truthfully (`crates/core/src/write.rs:482`); its gateway caller retains the committed response metadata (`crates/server/src/lib.rs:480`). The regression fixture covers applied and unapplied unknown outcomes and aborts its server on drop (`crates/server/tests/published_write_release_fault.rs:199`, `crates/server/tests/published_write_release_fault.rs:350`).
- No actionable reuse, simplification, or efficiency findings. All three affected write paths share the helper, which reuses `release` and skips empty plans (`crates/core/src/write.rs:482`, `crates/core/src/write.rs:698`, `crates/core/src/write.rs:771`, `crates/server/src/lib.rs:483`).

Validation: inspected the diff and read-only target; relied on frozen gate evidence rather than rerunning builds. CI passed; all seven regression tests passed with the fix, and five failed without it. Diff coverage reported 12/12 instrumentable changed lines executed. This report is advisory only.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit point, pending leases, fragment integrity, and event logs (§14.1). Boundaries: external clients ↔ gateway (L1) ↔ metadata (L4), with downstream custodian reclamation (§14.2).

- No security findings: the diff does not weaken the reviewed defences. Cleanup errors are suppressed only after `Committed` at `crates/core/src/write.rs:696`, `crates/core/src/write.rs:769`, and `crates/server/src/lib.rs:480`. Publication errors and conflicts retain their existing handling; the atomic publication, lease guards, and bucket/name fences are unchanged (§14.5 Torn write / half-commit observable; Premature GC; A write racing a bucket's deletion).
- The new fault tests preserve failure responses for unconfirmed publishing commits, including applied-but-unknown outcomes (`crates/server/tests/published_write_release_fault.rs:821`, `crates/server/tests/published_write_release_fault.rs:873`). Existing atomicity and reader-grace assertions remain intact (`crates/dst/tests/commit_ambiguity.rs:140`, `crates/dst/tests/custodian.rs:1092`; §14.6–14.7). The warning reports uncertain cleanup without adding payload or credentials (`crates/core/src/write.rs:489`); object paths and backend errors already enter operator diagnostics (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`; §14.4 Information disclosure). No dependency, workflow, transport, or parser surface changes.

The documented leftover-entry and GC issues remain with #1301/#1314 (`docs/design/architecture/06-runtime-view.md:38`); they are not new findings here. This was a reading-only review. Frozen gate evidence reports all seven new tests and the existing commit-ambiguity and GC checks passing; no builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A pending-entry removal that never answers still holds back a published write's success until the store's own deadline \(50 s on TiKV, 10 s on FoundationDB\), so a client with a shorter timeout sees a failure and may retry. | crates/core/src/write.rs:487 | advisory adversary; deferred finding from an earlier round \(§6\) |
| HUMAN | P2 | 1288 is only partly fixed on purpose: cleanup of leftover pending entries is assigned to #1301, and in the default deployment \(no \`--gc-expired-pending\`\) nothing ever removes them. | brief.md:40-46 | §6 open item \(plan review\); reviewer Validation row |
| IMPL | P3 | The patch makes the existing doc comment on \`sweep\_expired\_leases\` false: it says the module has no \`tracing\` seam, but the patch now adds \`tracing::warn\!\` at write.rs:489. | crates/core/src/write.rs:1080 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Reword sweep\_expired\_leases doc: drop the stale 'no tracing seam' claim in core::write

Notes: All gating gates pass. C5 mutants is pending for the settled round, and the contribution check is deferred to publish. The reviewer, code-review and security advisories found no implementation defects. The adversary re-ran the red→green check per call site and could not refute the fix. Two §6 items look already discharged and are left out of the findings. First, the warning-criterion objection: the brief was revised, and the patch reports "may have been left" with the attempted count, tested in both CommitUnknownResult forms. Second, the T5 prior-art concern: the reviewer and builder checked merged history and all 595 closed PRs by path. The human may want to tick both off in §6. Separately, the brief's Scope overstates that a leftover "costs no bytes": with \`--gc-expired-pending\` on, #1314 can delete a named fragment. The patch's text is correct here, and the PR text should name both #1301 and #1314. Finally, a publishing commit that lands but answers CommitUnknownResult still returns an error, as criterion \(e\) requires; the human should know that this residual form of #1288's symptom remains.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept the response-semantics-only delivery of #1288 — cleanup remains assigned to #1301, default deployments retain leftover entries, and unknown publishing outcomes still answer errors (brief.md:74; docs/design/architecture/06-runtime-view.md:36; docs/design/architecture/06-runtime-view.md:38).
- [ ] `crates/core/src/write.rs:1080`: the patch makes an existing comment in the same file false. The doc of `sweep_expired_leases` says it reports skipped rows "through the one channel this module has, its result (it has no `tracing` seam)". That was true on the base, where `write.rs` had no `tracing` call. The patch adds `tracing::warn!` at `crates/core/src/write.rs:489`, so the module now logs. A reader would take the comment as the reason this sweep stays silent, and that reason no longer holds. Reword it to speak of the sweep only, for example "through its result; this sweep logs nothing".
- [ ] `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [ ] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.
- [ ] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).
- [ ] `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/core/src/write.rs:1080`: the patch makes an existing comment in the same file false. The doc of `sweep_expired_leases` says it reports skipped rows "through the one channel this module has, its result (it has no `tracing` seam)". That was true on the base, where `write.rs` had no `tracing` call. The patch adds `tracing::warn!` at `crates/core/src/write.rs:489`, so the module now logs. A reader would take the comment as the reason this sweep stays silent, and that reason no longer holds. Reword it to speak of the sweep only, for example "through its result; this sweep logs nothing".. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
