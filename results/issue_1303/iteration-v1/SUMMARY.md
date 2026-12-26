# Result — issue 1303 / rebalance-names-unreadable-drain-records

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when rebalance meets a drain record (`desired:dserver:<id>`) it cannot read, it skips
  the record and says nothing. `draining_servers` (`crates/custodian/src/desired_state.rs:167-184`)
  drops a value that is not UTF-8, is no known lifecycle, or that the store refuses to return as too
  large. Rebalance (`crates/custodian/src/rebalance.rs:180-183`) then answers `Satisfied` when no
  other drain is recorded. The operator never learns that the drain is stalled. Destinations exclude
  only the readable drains (`rebalance.rs:557`), so evacuating another server can put fragments on
  the one being retired.
- Success criterion: `crates/custodian/tests/unreadable_drain_record.rs` passes, RED on the base
  and GREEN with the change. It drives `reconcile_step` with a rebalance context, and shows for an
  unreadable record of server S:
  (a) **alone:** the pass answers `Blocked`, not `Satisfied`, and one audit event names the record's
  key. That holds whether S holds fragments or not;
  (b) **not a destination:** with a readable drain on server 1 and S free, the evacuated fragment
  goes to another free server. When S has the only free failure domain, nothing is written to S, the
  fragment stays, and the pass answers `Blocked`;
  (c) **the readable drains are still carried out:** with readable drains on both sides of S's
  record in key order, both servers are emptied in that same pass, which still answers `Blocked`;
  (d) **hold only:** while S has no readable record, fragments on S stay where they are, and the
  record is unchanged byte for byte;
  (e) **recovery:** once the record is replaced by a readable lifecycle, the next pass empties S.
  Once it is deleted instead, the next pass answers `Satisfied`, and S may be chosen again;
  (f) **two rows for one server:** `desired:dserver:2` and `desired:dserver:02` both name server 2.
  With one readable and the other not, whichever is which, that pass empties server 2, never chooses
  it as a destination, names the unreadable row's key, leaves both rows unchanged and answers
  `Blocked`.
  Cases (a) to (d) run for a short value that does not decode, for one that is not UTF-8, and for
  100,001 bytes on a store that refuses them. (a) also runs for a key under the prefix that names no
  server (`desired:dserver:x`). `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: rebalance's silent loss of a drain request it cannot read, and the false `Satisfied`
  and the unsafe destinations that follow from it. / out of scope: emptying a server whose record is
  unreadable (Decision 1); `reconciliation_status` and the multipart staging writer
  (`crates/core/src/multipart/stage.rs:1121`), which already treat any record as a request; the
  drain fence on a committed move's own commit, and the drain filter for repairs of committed objects,
  which 0016 requires and the code lacks (#1120 owns both); rewriting or
  deleting a damaged record; making stores refuse values (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (7 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.1% — 49 of 51 instrumentable changed lines executed (floor 80%); 51 of 114 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1303/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1303 — rebalance must report and hold unreadable drain records while completing readable drains: no implementation defect found; human fitness sign-off remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Operator safety and recovery are decidable: the brief specifies blocked certification, destination exclusion, byte preservation, and readable-row precedence for duplicate server IDs; brief.md:12, brief.md:79. |
| C2 Reproduction (red pre-fix) | PASS | Independently reproduced seven assertion failures on the exact base with only the new test added: unreadable requests incorrectly yielded Satisfied or Changed; reviewer-red.log:148, reviewer-red.log:219. |
| C3 Change | PASS | The patch stays within the approved drain-record scope, preserves the public readable-drain contract, and updates the living runtime description; patch.diff:14, patch.diff:128, patch.diff:751. |
| C4 Verification (red→green) | PASS | The same seven tests pass with the patch, all 123 existing oversized-reader tests pass, and independent formatting, spelling, docs lint, and clippy checks pass; reviewer-green.log:14, reviewer-compatibility.log:130, reviewer-scanners.log:1, reviewer-clippy.log:125. |
| C5 Causal adequacy | PASS | The silent loss is removed at classification, so unreadable requests affect certification and destination eligibility without authorizing evacuation; duplicate readable rows retain authority. This is input validation, not a capability probe masking a load-time cause; patch.diff:55, patch.diff:134, patch.diff:145, patch.diff:168. |
| T1 Structure | PASS | Existing metadata, placement, and audit seams retain their responsibilities; no new backend dependency, clock source, transaction, or concurrent path is introduced; patch.diff:43, patch.diff:202, patch.diff:215. |
| T2 Shape | PASS | One regression file covers the specified cases, keys are escaped through the established helper, and diagnostics expose lengths rather than arbitrary value contents; patch.diff:80, patch.diff:132, patch.diff:257, reviewer-scanners.log:3. |
| T3 Runtime | PASS | Tests establish that held servers receive no evacuated fragments even when they offer the only free domain, readable neighbors still drain, and replacement/deletion restores progress; patch.diff:650, patch.diff:671, patch.diff:691, reviewer-green.log:6. |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally drafted after Check; their substantive contribution audit must rerun at publish. This deferred row is neither verified nor a missing-evidence finding; gate-logs/T4-contribution.log:10. |
| T5 Judgment | PASS | File-path checks of merged history and all 28 returned closed/unmerged PRs found no competing unreadable-drain fix; the sole overlapping PR concerns segmented object maps. The explicit #1120 and #1282 deferrals remain settled; reviewer-history.log:2, reviewer-prior-art.json:216, brief.md:54, patch.diff:200. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operator report-and-hold policy and readable-row precedence, with refused-value assurance limited to the typed-error wrapper pending #1282 — real backend refusal was not exercised, so this is not production-backend validation; brief.md:79, patch.diff:333. |

No builder-fixable concern remains from this review. Independent execution supports the specified behavior, the frozen logs support the broader gates, and the remaining decision is whether the documented operator policy and evidence boundary are fit for use.

**Independent evidence and target state.** The supplied target is at `00e8c932`, a linked worktree without the prerequisite oversized-value reader implementation. Its patch-application failure is a target-state caveat, not a C4 defect. All five existing-file preimage hashes match `bd13ee0` in that target's Git object database. I exported that exact revision into `pdca-reviewer-1303-checkout/` inside this harness directory, added only the supplied regression for the red run, then applied the remainder of the supplied patch for green. The target source was not modified. Changed-source citations therefore use `patch.diff`; see reviewer-target-state.log:14 and reviewer-target-state.log:26.

The independently executed command was `cargo test --offline --locked -p wyrd-custodian --test unreadable_drain_record`: seven assertion failures before the fix, seven passes afterward. `cargo test --offline --locked -p wyrd-custodian --test oversized_value_readers` passed 123 tests, including both store variants of `drain_records_are_read_past_a_damaged_one` and `rebalance_passes_a_drain_record` (reviewer-compatibility.log:8, reviewer-compatibility.log:50). Reverse patch applicability, workspace formatting, changed-file spelling, docs lint, and `cargo clippy --offline --locked -p wyrd-custodian --all-targets -- -D warnings` also passed. Build output and scratch files stayed under this harness directory.

**Frozen gate evidence.** These are log-supported results, not claims that I independently reran the instance-scoped wrappers:

- `C4-ci`: the captured run executes formatting, clippy, build, tests, dependency checks, conformance, statics, deployment checks, and DST, ending with all checks passed; gate-logs/C4-ci.log:30, gate-logs/C4-ci.log:5636, gate-logs/C4-ci.log:5690, gate-logs/C4-ci.log:6403.
- `C4-verify`: seven green tests and seven pre-fix assertion failures agree with the independent rerun; gate-logs/C4-verify.log:14, gate-logs/C4-verify.log:88.
- `C4-diff-cov`: 49 of 51 instrumentable changed lines executed, or 96.1%; 63 additional changed lines were unscored. This does not claim coverage of every changed line; gate-logs/C4-diff-cov.log:34, gate-logs/C4-diff-cov.log:49.
- `host-tikv`: both requested feature builds completed, including the server selection arms; gate-logs/host-tikv.log:2, gate-logs/host-tikv.log:114, gate-logs/host-tikv.log:213.
- `T4-batch-review`: the captured three passes report no findings; gate-logs/T4-batch-review.log:10. The contribution-artifact check remains **N/A** until its mandatory publish rerun; gate-logs/T4-contribution.log:10.
- `C5-mutants`: **N/A for this round**; it is pending for the settled round, and no mutation-test result is claimed; check-gates.json:69. The standing rubric treats mutation testing as non-gating; AGENTS.md:72.

**Prior art and scope.** The independent history check covered every affected path through `bd13ee0`. Commit `ebc2bb3`, merged through PR #1313, deliberately left the #1303 gap visible in this patch's removed comment (patch.diff:48). I enumerated all 28 closed/unmerged PRs returned by GitHub and inspected their changed-file lists; only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps these paths. Its relevant hunks address segmented committed-object maps, not malformed drain requests; reviewer-prior-art.json:216. No `INTEGRATION.md` exists in either the supplied target source or the exact base tree. No new disk-fault or kill/reconstruct campaign is warranted for this classification change: it adds no destructive or concurrent path and retains the existing move protocol. The concurrent drain fence remains explicitly tracked in #1120.

**Evidence boundary for sign-off.** The malformed-value and invalid-key cases run through the production reconciliation entry over in-memory redb. The 100,001-byte refusal is generated by a test adapter preserving admissible rows and the typed refusal contract; no shipped backend currently emits it (patch.diff:333). This is the brief's planned #1282 boundary, not a newly raised implementation defect. The topology does permit the forbidden destination choice: the tests exercise both another available destination and the held server as the only free domain. Human sign-off should accept the report-and-hold policy with that backend limitation visible.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary review: issue 1303

**Result:** I could not refute the fix. I found one gap in the tests and one question for sign-off.

**Which source the line numbers use:** `$PDCA_TARGET` is checked out at `00e8c93`, an ancestor of the brief's base `bd13ee0`, and `patch.diff` is written against `bd13ee0`. I exported `bd13ee0` from the target's own git objects into scratch and applied the patch there. Lines in `crates/custodian` refer to that patched tree. `crates/server/src/custodian.rs` is identical in both commits.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/tests/unreadable_drain_record.rs:318` (`blocked_pass`): no test puts two unreadable drain records in one pass, so "every row is named and held" is not tested.
  - **Failing case:** I changed `crates/custodian/src/rebalance.rs:189` and `:202-207` to name and hold only the first unreadable row. All 7 new tests still passed, and so did the rest of `cargo test -p wyrd-custodian`. With that change, the second damaged request is lost without a word, which is the defect this issue is about.
  - **The shipped code is correct.** My probe drained server 1 with unreadable records for servers 2 and 5. Each record was named once, neither server was chosen, and the fragment went to server 6.
  - **Fix:** add that case to the test file. No production change is needed.

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:547-556`, `:841-850`, `:947-956`: the deployed custodian never runs rebalance, so this fix does not yet reach an operator.
  - These are the only three `reconcile_pass` calls in `crates/server/src`, and each passes `None` for `rebalance`. Only tests build a `RebalanceContext`.
  - The gap predates this patch and is not a reason to reject it.
  - It does affect two claims. The new sentence in `docs/design/architecture/06-runtime-view.md:45` says a damaged row "is named to the operator on the audit seam each pass". The PR's user-impact opener, not yet drafted, should not say operators will now see the alert.
  - **To decide:** is it enough to word the PR as a fix to the loop, with the wiring tracked separately? I found no tracking marker for it in the server source.

## What I tried and could not break

- **Red to green, re-run.** On the base sources all 7 tests fail. With the patch all 7 pass. They go through the production `reconcile_step`, not a copy of it.
- **Assertions hidden in the red run.** Every red failure stops at the same line, the `Blocked` check at `unreadable_drain_record.rs:323`, so C4-verify alone does not show that the later placement checks work. I tested those with one mutation each, and each was caught:
  - Excluding only readable drains as destinations fails both (b) tests, with the fragment landing on server 2.
  - Emptying the held server as well fails (c)/(d).
  - Letting the hold win over a readable row for the same server fails (f).
  - Dropping the unreadable rows from the final answer fails four tests.
- **Odd rows.** I tried an empty value, `draining\n`, `DRAINING`, and the keys `desired:dserver:+2`, a zero-padded `2`, `desired:dserver:` and an id too large to parse. Each pass answered `Blocked` and named the row once. Server 2 was never chosen when the key named it.
- **Everything held.** With unreadable rows for every free server, for a server outside the fleet, and two for server 2, nothing moved and every row was named.
- **Neighbouring suites.** The custodian unit tests, `oversized_value_readers`, `rebalance`, `segmented_map_evacuate` and `staged_drain_status` all pass with the patch.

## Not checked

- I did not run a `cargo mutants` sweep. The C5-mutants row is still pending, so the hand mutations above are the only mutation evidence so far.
- I did not re-run `cargo xtask ci`. I relied on the C4-ci log, which ends with "all checks passed".

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in the supplied diff.

Review limitation: `$PDCA_TARGET` does not match the patch's base. At `crates/custodian/src/desired_state.rs:166`, it still calls `meta.scan`, whereas the diff's preimage uses `rows_under`; the new test file is also absent. Review therefore used the diff, available target-source context, and frozen gate evidence; the complete patched implementation could not be independently grounded in this target. This is a review limitation, not a patch defect.

Frozen evidence confirms all seven new tests pass with the fix and fail without it, both existing drain-reader regressions pass, and `cargo xtask ci` passes. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/placement, stored fragments, audit/event log (§14.1). Boundaries: admin desired state → zonal metadata → fenced custodian → D servers (§14.2).

- No security findings. The patch strengthens fail-closed handling at the drain-reading and destination-selection sites (`crates/custodian/src/desired_state.rs:162`, `crates/custodian/src/rebalance.rs:178`, `crates/custodian/src/rebalance.rs:555`): unreadable requests withhold certification and exclude destinations without authorizing evacuation from malformed values. It preserves the fencing, atomic-move and reclamation protections (§14.5 Split-brain custodian, Torn write, Premature GC; ADR-0006, ADR-0015, ADR-0011). The new audit event uses the existing key escaping (`crates/custodian/src/gc.rs:2017`), and the new lifecycle decoder reports lengths rather than value contents (§14.4 Repudiation / Information disclosure). No dependency, privilege or trust-boundary expansion appears in the diff.

Abuse-case coverage (§14.6–§14.7): the added tests assert blocked certification, destination exclusion, record preservation and recovery for malformed, non-UTF-8 and refused values, including duplicate server identities. Existing referenced-fragment, grace-window and stale-leader assertions remain intact (`crates/custodian/tests/gc.rs:344`, `crates/custodian/tests/gc.rs:869`, `crates/custodian/tests/skeleton.rs:84`). Frozen `C4-ci.log` reports these tests passing; `C4-verify.log` records seven regressions failing without the fix and passing with it. No builds or tests were run for this review.

Inspection limit: the supplied target predates some patch context; the unchanged `rows_under` / `decoded` helpers are absent there. Their implementation could not be inspected. Citations above use the supplied target's line numbers.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test puts two unreadable drain records in one pass, so a regression that names and holds only the first one still passes all seven new tests. | crates/custodian/tests/unreadable\_drain\_record.rs:318 | advisory adversary |
| IMPL | P3 | The deployed custodian never runs rebalance: all three server reconcile\_pass calls pass None for it, so the new report-and-hold behaviour does not yet reach an operator. | crates/server/src/custodian.rs:547-556 | advisory adversary |

Proposed follow-up issues (IMPL P3):

* Wire rebalance into the deployed custodian's reconcile\_pass \(server passes None today\)

Notes: All gating gates pass. Red→green holds for 7 tests, and the independent reviewer, the code review and the security review all found no defects. The §6 \[human\] item about two keys naming one server is stale: it was the plan-review finding, and the brief now settles it in Decision 1 \(the readable row wins\) and case \(f\), which the patch implements and tests. I left it out as an open finding. Because the deployed server never calls rebalance, the PR's user-impact opener should describe this as a fix to the reconciliation loop and not promise operators a visible alert. The new 06-runtime-view.md:45 sentence \('named to the operator on the audit seam each pass'\) should be read the same way. The refused-value leg uses only a test wrapper until #1282, as the brief planned. C5 mutants is pending and the contribution check is deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept the operator report-and-hold policy and readable-row precedence, with refused-value assurance limited to the typed-error wrapper pending #1282 — real backend refusal was not exercised, so this is not production-backend validation; brief.md:79, patch.diff:333.
- [ ] `crates/custodian/tests/unreadable_drain_record.rs:318` (`blocked_pass`): no test puts two unreadable drain records in one pass, so "every row is named and held" is not tested.
- [ ] `crates/server/src/custodian.rs:547-556`, `:841-850`, `:947-956`: the deployed custodian never runs rebalance, so this fix does not yet reach an operator.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The hold policy and readable-drain policy conflict when two keys name the same server.** `brief.md:20-22` requires readable drains to proceed while fragments on unreadable-record server S stay in place; Decision 1 (`brief.md:73-75`) repeats the hold. The tracker likewise says “Every readable drain record is still acted on in the same pass” (`notes.json`, Expected Behavior). On target `bd13ee0`, `crates/core/src/metadata.rs:482-487` parses the suffix directly as a numeric server id (`u64`, `crates/traits/src/lib.rs:66`), so both `desired:dserver:02` and `desired:dserver:2` name server 2. With `draining` at the former and `not-a-lifecycle` at the latter, the current reader inserts server 2 from the readable row (`crates/custodian/src/desired_state.rs:171-179`), and evacuation planning selects its fragments (`crates/custodian/src/rebalance.rs:429-434`). The brief's cases cover distinct servers but never this overlap: honoring the readable row violates the unconditional hold, while holding violates the readable-drain promise. Specify which rule takes precedence and add this paired-record case to the criterion, keeping the public listing compatibility required by `brief.md:86-88` explicit.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/custodian/tests/unreadable_drain_record.rs:318` (`blocked_pass`): no test puts two unreadable drain records in one pass, so "every row is named and held" is not tested.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
