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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 16 of 16 instrumentable changed lines executed (floor 80%); 16 of 78 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1288/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1288: preserve successful PUT, CopyObject, and core-write answers after a confirmed publishing commit when pending-entry removal fails.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Confirmed publication, ambiguous publication, and cleanup failure have distinct, testable answers; cleanup is explicitly deferred to #1301 (brief.md:11, brief.md:26, brief.md:50; docs/design/architecture/06-runtime-view.md:36). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining its test produced five failures after readable publication; both publishing-error controls passed (reviewer-red.log:279, reviewer-red.log:300, reviewer-red.log:310). |
| C3 Change | PASS | All three client-answer paths preserve a confirmed commit; raw release remains fallible, and the sole added test uses existing interfaces (crates/core/src/write.rs:446, crates/core/src/write.rs:703, crates/core/src/write.rs:776; crates/server/src/lib.rs:483; reviewer-integrity.log:7). |
| C4 Verification (red→green) | PASS | Restoring the identical patch independently changed five failures to seven passes; targeted Clippy and scanners also passed, with full CI supported by frozen output (reviewer-green.log:19; reviewer-clippy.log:228; gate-logs/C4-ci.log:6792). |
| C5 Causal adequacy | PASS | The post-publication error propagation itself is removed at every affected caller; tests distinguish applied and unapplied unknown outcomes for both commits, without a capability-probe workaround (crates/core/src/write.rs:488; crates/server/tests/published_write_release_fault.rs:225, crates/server/tests/published_write_release_fault.rs:896). |
| T1 Structure | PASS | One shared policy uses the existing MetadataStore seam without new backend coupling, clocks, or dependencies; repository guards pass (crates/core/src/write.rs:483; reviewer-hygiene.log:18). |
| T2 Shape | PASS | The bounded change, public helper documentation, and living write-path documentation agree on confirmed publication and uncertain cleanup; formatting and documentation lint pass (crates/core/src/write.rs:451, crates/core/src/write.rs:974; docs/design/architecture/06-runtime-view.md:36; reviewer-format.log:4; reviewer-docs.log:3). |
| T3 Runtime | PASS | Executed cases preserve returned object facts, complete reads, later overwrite/delete, and one accurate warning; the test server is aborted on drop and tests have a deadline (crates/server/tests/published_write_release_fault.rs:333, crates/server/tests/published_write_release_fault.rs:390, crates/server/tests/published_write_release_fault.rs:600, crates/server/tests/published_write_release_fault.rs:799; reviewer-green.log:19). |
| T4 Contribution | PASS | Merged history for all six paths and all 31 closed/unmerged PR file lists were checked; the only rejected overlap concerns segmented maps, not this defect; publication-artifact review is separately N/A until publish (reviewer-prior-art.log:5, reviewer-prior-art.log:12, reviewer-prior-art.log:44; gate-logs/T4-contribution.log:10). |
| T5 Judgment | PASS | No builder-fixable defect remains: the regression preserves publishing errors, teardown owns its helper, and current documentation resolves the carried-forward concerns; #1301/#1314 stay tracked deferrals (crates/server/tests/published_write_release_fault.rs:393, crates/server/tests/published_write_release_fault.rs:896; crates/core/src/write.rs:480, crates/core/src/write.rs:492, crates/core/src/write.rs:974, crates/core/src/write.rs:1085). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept closing #1288 as a partial fix — successful client answers are restored, but cleanup remains with #1301, default deployments retain entries, and the documented #1314 GC race remains outside this patch (brief.md:73; crates/core/src/write.rs:473; docs/design/architecture/06-runtime-view.md:38). |

No implementation finding warrants another builder iteration. Independent execution confirms the specified answer contract; the remaining acceptance decision is the deliberately deferred cleanup scope. The mutation gate supplies no mutation-strength evidence.

All source citations above refer to the supplied `$PDCA_TARGET`. Every changed file matches its patch blob, and the stash/pop rerun preserved the original patch and regression test (`reviewer-integrity.log:1`). No stale-target failure was observed. No `INTEGRATION.md` was present in the supplied target or review inputs.

Independent checks used `cargo test --locked --offline -p wyrd-server --test published_write_release_fault`: the base ran seven tests, with five failures and two passes; the restored patch passed all seven. The wrapper drives real in-memory redb and filesystem chunks, including S3 CopyObject through a loopback server and stock SDK. Its injected outcomes can exhibit the forbidden failure, as the red run demonstrates. No external service or substituted compiler was required. Formatting, typos, docs lint, conformance (five valid/seven invalid vectors), statics, repository hygiene, and targeted core/server Clippy also passed (`reviewer-conformance.log:3`, `reviewer-statics.log:5`, `reviewer-clippy.log:228`). The hygiene command's subsequent Cargo steps were dry-run listings, not a second full CI execution.

Frozen gates were adjudicated from their captured output; instance-scoped wrappers were not treated as missing target files:

- **C4-ci — PASS:** captured fmt, Clippy, build, tests, dependency checks, conformance, statics, and DST finish successfully (`gate-logs/C4-ci.log:6792`). Full host CI was not independently repeated.
- **C4-verify — PASS:** captured seven green tests and five red tests agree with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:61`).
- **C4-diff-cov — PASS:** 16/16 instrumentable changed lines executed; 62 additional changed lines were unscored. This is not a claim that all 78 lines were measured (`gate-logs/C4-diff-cov.log:1160`, `gate-logs/C4-diff-cov.log:1173`).
- **C5-mutants — FAIL, advisory runner caveat:** the unmutated baseline built, then its test command exhausted the 300-second budget before any mutant was tested. The capture ends during compilation and establishes neither a surviving mutant nor a patch-caused assertion failure (`gate-logs/C5-mutants.log:10`, `gate-logs/C5-mutants.log:899`, `gate-logs/C5-mutants.log:1258`). C5 rests on the fault regression and source review, not a claimed mutation pass.
- **T4-batch-review — PASS:** the frozen three-pass review reports zero findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** `pr-description.md` is absent by design; the substantive artifact audit must rerun at publish, including the required #1301 reference (`gate-logs/T4-contribution.log:10`; brief.md:54).
- **host-tikv — PASS:** the captured feature-enabled Clippy commands compile successfully; this establishes compilation, not a live TiKV integration test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).

Prior-art clearance is now independently evidenced rather than inferred from the synthetic local history. GitHub returned complete per-path main histories and all 31 closed/unmerged PRs; their changed-file lists were checked. The sole overlap, [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerned segmented maps and was [closed for excessive scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), not this answer policy (`reviewer-prior-art.log:44`). The brief's historical statement that no open PR touches these paths is outdated: [PR #1416](https://github.com/getwyrd/wyrd/pull/1416) overlaps `write.rs`, and several open PRs overlap living docs (`reviewer-prior-art.log:47`). These are integration caveats, not patch defects.

The runtime conclusion covers cleanup calls that return an outcome. The helper retains the existing wait on the metadata store and adds no independent deadline (`crates/core/src/write.rs:456`); neither the test nor this review claims a bounded answer if that store never returns. Cleanup and the existing GC race are not re-raised as implementation requests, in accordance with the standing deferral rule (`AGENTS.md:217`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1288, published-write-answers-success

**Result: could not refute the fix.** No finding needs a rebuild or a human decision. Below is what I tried. I ran everything in a scratch copy whose `crates/` matched the target, and the target's changes match `patch.diff`.

## The evidence

- **Red→green reproduces.** With the fix, 7 of 7 tests in `crates/server/tests/published_write_release_fault.rs` pass. With the base `crates/core/src/write.rs` and `crates/server/src/lib.rs`, 5 fail and the 2 (e) tests pass, as the brief predicts and as the `C4-verify` row says.
- **The test covers each production site by itself.** I put `release(..).await?` back at one site at a time, and the test went red each time: `crates/server/src/lib.rs:483` (4 tests fail), `crates/core/src/write.rs:703` (1 test) and `crates/core/src/write.rs:776` (1 test). The test drives the production `Gateway`, the S3 front door for copies, and the two core functions. It is not a parallel copy of them.
- **The warning assertions are not tautologies.** Each of these changes in `crates/core/src/write.rs` turned the test red: dropping the empty-object guard (`:485`), reporting a count that is one too high in the warning (`:488-503`), dropping the cause texts (`:499`), and inverting the guard so that nothing is released.
- **Not flaky here.** 200 runs, 16 at a time, all passed, as did one run with `--test-threads=1`. I looked because round 4's `C5-mutants` run failed on an unmutated tree. That row is still pending this round, so mutation testing of the whole diff has not been settled by the gate. I ran only the hand-made mutations above, not a sweep.

## The fix

- **A removal that answers `Ok(Conflict)`.** `release` drops the `CommitOutcome` (`crates/core/src/write.rs:446-449`), so a removal that lost a race would leave its entries with no warning. This cannot happen on a conforming store. The removal batch has no preconditions, and such a batch never answers `Conflict` (`crates/traits/src/lib.rs:1969-1977`, `:1989`). TiKV turns that race into `Err` (`crates/metadata-tikv/src/lib.rs:1420`), and a shared conformance contract pins the rule (`crates/metadata-conformance/src/lib.rs:1421`).
- **Another step after the commit that can still fail.** Found none. After `commit_written` returns, `put_object` and the streaming path only build their answer (`crates/server/src/lib.rs:354`, `:725`), the copy only renders its result, and both `wyrd put` paths only pass on or print the outcome (`crates/server/src/cli/put_get.rs:109`, `crates/server/src/cli/store.rs:207`).
- **Another caller that still passes the removal's error on.** Found none. Apart from the call inside `release_published` (`crates/core/src/write.rs:488`), every direct call of `write::release` is in test code.
- **A warning nobody sees under `wyrd put`.** Not so. The log subscriber is installed before any command runs (`crates/server/src/cli.rs:136-150`).
- **A removal that hangs.** The write waits for it with no limit of its own. The TiKV adapter bounds each commit at 50 s by default (`crates/metadata-tikv/src/lib.rs:175-181`), so a client with a shorter timeout can still give up on a published write. This wait was there before the patch, which adds no delay and states it openly (`crates/core/src/write.rs:456-457`, `docs/design/architecture/06-runtime-view.md:38`). I note it for information and do not count it against the fix.

## The text about leftover entries

- I checked the claims at `crates/core/src/write.rs:466-482` and `docs/design/architecture/06-runtime-view.md:36-38` against the code, and they hold: when GC deletes the entry (`crates/custodian/src/gc.rs:680-684`), that a grace mark outranks the lease (`:953`), the #1314 overlap (`:984-990`), and that a post-restore pass skips the chunk (`crates/custodian/src/restore.rs:855-860`).
- The comments that rounds 3 and 5 found wrong are now right (`crates/core/src/write.rs:971-975`, `:1084-1088`). I searched the crates and the architecture docs for other text the patch makes false and found none.

## The verdict

- I found no unwarranted claim in the `C4` rows. The removal of leftover entries is deferred to #1301, both in the brief and in the code (`crates/core/src/write.rs:492`), so I treat it as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff introduces no identified correctness bugs or actionable reuse, simplification, or efficiency issues.

Reviewed the shared release helper, its three production call sites, the regression tests, and the changed documentation against the read-only target source. Validation relied on the supplied frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment integrity, metadata/namespace, commit point, pending leases and event diagnostics; boundaries: client–L1 gateway–L4 metadata, custodian reclamation, and operator logging.

No security findings: no weakened defence or adverse security effect attributable to this diff was identified.

- **Commit authority preserved** — `crates/core/src/write.rs:701`, `crates/core/src/write.rs:774` and `crates/server/src/lib.rs:480` suppress only cleanup errors after `Committed`. Publishing errors, unknown outcomes and conflicts still propagate; `crates/server/tests/published_write_release_fault.rs:861` and `:913` assert that distinction. This preserves **§14.5 Torn write / half-commit observable** and its **§14.6–14.7** abuse-case obligation.
- **GC protections unchanged** — `crates/core/src/write.rs:488` attempts the same pending-entry removal; failure leaves the already-existing post-commit state. Reference protection and reader grace remain at `crates/custodian/src/gc.rs:862` and `:908`. The seeded test at `crates/dst/tests/custodian.rs:2845` still asserts referenced and within-grace fragments survive, including stale pending leases. Existing cleanup deferral #1301 and GC-race deferral #1314 remain outside this diff. Relevant rubric: **§14.5 Premature GC**, **§14.7 Premature GC**.
- **No new disclosure boundary identified** — the warning at `crates/core/src/write.rs:493` records an object name and cleanup diagnostics through the existing operator logging channel. Request paths and backend cause chains already use that channel (`crates/gateway-s3/src/lib.rs:494`, `crates/gateway-s3/src/error.rs:137`); cleanup diagnostics are not added to client responses. Relevant rubric: **§14.4 Information disclosure**, **§14.8 Single-provider operator trust**.

Read-only review. Frozen gate evidence reports all seven new regression tests passing and the existing DST atomicity/GC tests passing. No builds or tests were run for this review. No dependency, CI-action, unsafe-code or trust-boundary changes were introduced.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A published write still waits, with no limit of its own, for the pending-entry removal to answer, so a removal that stalls or hangs can withhold the success. | crates/core/src/write.rs:487 | open-items \(§6, three deferred HUMAN findings merged: hanging removal, unanswered removal, slow removal\); check-review.md; check-advisory-adversary.md |
| HUMAN | P2 | Closing #1288 with this patch is a partial fix: cleanup of leftover pending entries is left to #1301, nothing removes them in a default deployment, and the #1314 GC race stays outside this patch. | brief.md:40-54 | open-items \(§6, scope/tracker-requirement item\); check-review.md Validation row; build-notes.md |
| IMPL | P3 | The C5 mutation gate failed because the unmutated baseline's cargo test ran out of its 300 s budget, so no mutants were tested. | gate-logs/C5-mutants.log:1258 | C5 surviving mutants \(cargo mutants --in-diff\), advisory |
| IMPL | P3 | The edited doc of \`stream\_write\_data\` still names \`commit\_overwrite\` where a caller that found the object by name should use \`commit\_named\_overwrite\`. | crates/core/src/write.rs:972-975 | build-notes.md |

Proposed follow-up issues (IMPL P3):

* Raise or fix the cargo-mutants baseline timeout for the wyrd-server test suite
* Fix stream\_write\_data doc to name commit\_named\_overwrite for by-name overwrites

Notes: All gating gates pass, T4 batch review has zero findings, and the reviewer, adversary, code and security reviews find no defect. Red→green was reproduced independently \(5 red on base, 7 green with the fix\). Two older §6 items are left out because they are settled. The warning-criterion item was resolved by the brief revision and the patch tests both CommitUnknownResult forms. The deferred prior-art item is now independently evidenced: the T4 Contribution row passes. Still to check: T4 contribution \(PR text naming #1301, and ideally #1314\) runs at publish. The brief's statement that no open PR touches these files is out of date, since PR #1416 overlaps write.rs. The builder also reports that two Scope sentences in the brief do not hold with --gc-expired-pending on; the patch's text follows the code. Case \(e\) by design still answers an error when the publishing commit itself returns unknown but landed.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept closing #1288 as a partial fix — successful client answers are restored, but cleanup remains with #1301, default deployments retain entries, and the documented #1314 GC race remains outside this patch (brief.md:73; crates/core/src/write.rs:473; docs/design/architecture/06-runtime-view.md:38).
- [x] **The warning criterion treats an unknown cleanup outcome as confirmed leftovers.** `brief.md:18-20` requires the same behavior for `CommitUnknownResult` and a warning reporting the leftover entries and their count. But the target contract explicitly says the batch “may or may not have been applied” (`crates/traits/src/lib.rs:208-216`), and it can even apply after the error returns (`:243-250`). Release submits the pending-key deletes as that batch (`crates/core/src/metadata/pending.rs:196-204`). A wrapper that only refuses the batch cannot verify the applied-but-unacknowledged case; a warning asserting that all entries remain would be false there. Revise the criterion to report cleanup uncertainty and the number of entries attempted, and require both apply-then-error and refuse-without-applying cases to return the published write's success without asserting a known residual count.
- [x] **The scope leaves an explicit tracker requirement unresolved without a tracked disposition.** The expected behavior in `notes.json:1` is: “A published write answers success. The pending entries left behind are reported and cleaned up later.” `brief.md:40-46` excludes cleanup and acknowledges that nothing removes these entries while the object lives or in the default deployment. The target confirms that gap: deployment defaults to `ExpiredPendingPolicy::Defer` (`crates/server/src/cli/custodian_role.rs:184-187`); GC removes a pending entry only after reclaiming bytes of its chunk (`crates/custodian/src/gc.rs:672-680`), while referenced fragments are protected (`:850-864`). Read/overwrite/delete assertions in `brief.md:21-22` do not establish eventual entry cleanup. Preserve the single-fix scope by explicitly identifying this as a partial resolution and assigning the cleanup requirement to a concrete follow-up for human acceptance, or revise the scope and criterion to provide and verify that cleanup. Merely documenting the permanent residue does not fulfill the recorded expectation.
- [x] T5 Judgment — Confirm merged-history and closed/rejected prior-art searches by affected file path — the one-commit snapshot cannot substantiate the brief’s assertion, so prior rejection or superseding work remains unverified (`brief.md:63`; `pdca-reviewer-1288-scratch/source-checks.log:11`).
- [x] `crates/core/src/write.rs:484` (called at `:694`, `:767` and `crates/server/src/lib.rs:482`): the write still waits for the removal before it answers, so a removal that does not answer withholds the success. **Failing case:** the publishing commit lands and the store then stops answering. In a scratch run with a removal commit that never completes, neither a streaming PUT through `Gateway` nor an S3 `PutObject` had answered after 3 s. Both objects were readable, both writes' entries stayed, and nothing was logged. The S3 client had given up by then, so criterion (c)'s warning was missing too. In production the wait is limited by the store's own deadline, which is 50 s by default on TiKV (`crates/metadata-tikv/src/lib.rs:181`) and 10 s on FoundationDB (`crates/metadata-fdb/src/lib.rs:397`). A client whose timeout is shorter than that sees a failure and may retry over a later write, which is the harm #1288 describes. The wait is not new, and every removal fault in the patch's test answers at once, so the test does not show it. Decide whether "whatever happens to the removal" is meant to cover this. Closing it needs a shorter bound or a detached removal, and `core::write` is documented as runtime-agnostic (`crates/core/src/write.rs:30-32`), so it is a design choice and not a slip by the builder.
- [x] `crates/core/src/write.rs:487`: a removal that never answers still keeps a published write from answering success. The success criterion says the write answers success "whatever happens to the removal", but the tests only cover removals that answer.
- [x] `crates/core/src/write.rs:487`, `crates/server/src/lib.rs:483-484`: a removal that is **slow** rather than failed can still produce the symptom of #1288. The write awaits the removal before it answers. **Failing case:** on TiKV, the publishing commit answers `Committed`, then the region that holds the `pending:` keys loses its leader. The removal may take up to the store's 50 s default deadline (`crates/metadata-tikv/src/lib.rs:181`). An S3 client with a shorter read timeout, for example 30 s, gives up on a PUT that has landed and may send it again over a later write. This comes from reading the code; I did not run it on TiKV, and no test here covers a slow removal. It is not a regression: the base waited just as long. The patch says so openly (`docs/design/architecture/06-runtime-view.md:38`, "sets no limit of its own"). Decide whether that is acceptable for closing #1288, or whether a follow-up should bound the wait or answer first. It may repeat one of the three deferred findings, which I cannot see.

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
- Follow-up issue to file (wyrd): a published write still waits for the removal of its pending entries, with no limit of its own (store default 50 s on TiKV, 10 s on FoundationDB), so a client with a shorter timeout can still see a failure; decide between a shorter bound and answering first (#1288).
