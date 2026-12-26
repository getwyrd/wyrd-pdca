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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.4% — 53 of 55 instrumentable changed lines executed (floor 80%); 55 of 122 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 11 mutants tested in 3m: 6 caught, 5 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1303/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.93s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1303's fix for unreadable drain records being silently skipped, falsely certified, and selected as evacuation destinations; fitness-to-purpose still requires human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes holding unreadable requests, honoring readable aliases, reporting malformed keys, and recovery; live drain races and backend value-ceiling enforcement have explicit separate owners (`brief.md:13`, `brief.md:54`, `brief.md:79`). |
| C2 Reproduction (red pre-fix) | PASS | With the production fix stashed, the unchanged regression test compiled and all eight cases failed on false `Satisfied`/`Changed` answers, establishing behavioral failure on the supplied base (`reviewer-red.log:148`, `reviewer-red.log:228`; `crates/custodian/tests/unreadable_drain_record.rs:348`). |
| C3 Change | PASS | The six-file patch stays within drain-record containment, preserves the public listing contract, adds the single specified test file, and updates the living operator-facing description (`crates/custodian/src/desired_state.rs:168`, `docs/design/architecture/06-runtime-view.md:45`). |
| C4 Verification (red→green) | PASS | Restoring the fix produced 8/8 regression passes plus 133 existing test passes; independent coverage is 53/55 changed instrumented lines. Full original-host CI passed; the local full-CI rerun has the synthetic-gitlink caveat detailed below (`reviewer-green.log:130`, `reviewer-green.log:146`, `reviewer-green.log:160`, `reviewer-diff-coverage.log:4`, `gate-logs/C4-ci.log:6410`). |
| C5 Causal adequacy | PASS | Unreadable rows retain their identity through classification, destination exclusion, and refusal to certify; the silent-loss cause is addressed without a capability probe. All six buildable diff mutants were caught (`crates/custodian/src/desired_state.rs:196`, `crates/custodian/src/rebalance.rs:189`, `crates/custodian/src/rebalance.rs:202`, `crates/custodian/src/rebalance.rs:254`, `reviewer-mutants.log:3`). |
| T1 Structure | PASS | The change preserves the traits/core dependency boundary and the single fenced reconciliation entry, with private classification types and the existing shared metadata reader (`crates/custodian/src/desired_state.rs:175`, `crates/custodian/src/desired_state.rs:199`, `crates/custodian/tests/unreadable_drain_record.rs:332`). |
| T2 Shape | PASS | Original keys remain available for escaped diagnostics, readable aliases retain precedence, and unreadable rows are preserved byte-for-byte; the public map's existing behavior remains tested (`crates/custodian/src/rebalance.rs:891`, `crates/custodian/tests/unreadable_drain_record.rs:342`, `crates/custodian/tests/unreadable_drain_record.rs:508`, `crates/custodian/tests/oversized_value_readers.rs:1561`). |
| T3 Runtime | PASS | The exercised cases preserve held fragments, refuse the only unsafe destination, continue neighboring readable drains, and recover after replacement/deletion; the change adds no clock, task, or commit protocol (`crates/custodian/tests/unreadable_drain_record.rs:419`, `crates/custodian/tests/unreadable_drain_record.rs:435`, `crates/custodian/tests/unreadable_drain_record.rs:456`, `crates/custodian/tests/unreadable_drain_record.rs:476`). |
| T4 Contribution | PASS | Merged history for all six affected paths and changed-file lists for all 28 closed/unmerged PRs were inspected; the only overlapping rejection concerned a different feature. Contribution-artifact auditing is N/A until its mandatory publish rerun (`reviewer-prior-art.log:4`, `reviewer-prior-art.log:12`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The earlier implementation findings are resolved: multiple damaged rows, exact audit action, counter total, fault text, and distinct malformed-key recovery guidance have passing assertions. The #1120/#1282 scope deferrals remain settled (`crates/custodian/tests/unreadable_drain_record.rs:354`, `crates/custodian/tests/unreadable_drain_record.rs:382`, `crates/custodian/tests/unreadable_drain_record.rs:401`, `crates/custodian/tests/unreadable_drain_record.rs:532`, `crates/custodian/src/rebalance.rs:580`, `brief.md:60`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept report-and-hold with operator recovery as sufficient for this release, including the refusal-case evidence limit — actual backend refusal was not exercised because no shipped store implements it yet (#1282); those cases use a typed-error wrapper over real redb (`brief.md:79`, `crates/custodian/tests/unreadable_drain_record.rs:81`, `docs/design/architecture/06-runtime-view.md:45`). |

No builder iteration is requested. Source citations above are relative to `$PDCA_TARGET`; evidence-log citations are relative to this review directory. The supplied target matches the patch, and the stash/pop exercise restored its tracked diff and status exactly (`reviewer-target-state.json:6`).

The independent verification supports the scoped fix:

- **PASS — regression and compatibility:** `cargo test --offline --locked -p wyrd-custodian --test unreadable_drain_record` failed all eight cases with the production fix stashed. After restoration, that suite, `oversized_value_readers`, and `rebalance` passed all 141 tests. The new cases exercise all three damage types, multiple unreadable rows, malformed/non-UTF-8 keys, aliases, blocked destinations, unchanged bytes, and recovery (`reviewer-red.log:228`, `reviewer-green.log:130`, `reviewer-green.log:146`, `reviewer-green.log:160`).
- **PASS — coverage and test sensitivity:** an independent `cargo llvm-cov test` run and changed-line calculation reproduced 53/55 (96.4%). The two uncovered lines are the public listing wrapper exercised by the existing suite. Supplemental `cargo mutants --in-diff` ran against four relevant integration suites with lint caps enabled: six caught, five unviable because required `Default` implementations do not exist, zero survivors/timeouts. Removing the audit emitter was buildable and caught. The frozen C5 row remains recorded as pending for the settled round; this is additional independent evidence (`reviewer-diff-coverage.log:1`, `reviewer-mutants.log:3`, `pdca-reviewer-1303-mutants/mutants.out/caught.txt:6`, `check-gates.json:69`).
- **PASS — feature compilation:** both TiKV-feature clippy commands from `host-tikv` completed successfully in this review environment (`reviewer-host-tikv.log:204`). This establishes compilation, not a live TiKV service test.

The local full-CI failure is a review-copy limitation, not a patch defect. Both the synthetic base tree and index lack `.github/advisory-db`, while `.gitmodules` still declares it (`reviewer-target-state.json:3`). Consequently, `xtask/tests/advisory_db.rs:67` fails and the dependency audit cannot acquire its pin (`reviewer-ci.log:5128`, `reviewer-ci.log:5147`). The frozen original-host log explicitly shows the pinned database, all three dependency-audit invocations succeeding, and the complete CI pass (`gate-logs/C4-ci.log:5650`, `gate-logs/C4-ci.log:5673`, `gate-logs/C4-ci.log:5692`, `gate-logs/C4-ci.log:5695`, `gate-logs/C4-ci.log:6410`). The rerun completed with exactly those two failed checks (`reviewer-ci.log:5861`). Formatting, workspace clippy/build, docs checks, conformance, statics, the deployment guard, and DST completed successfully; the custodian DST suite passed 72 cases with one existing ignored case (`reviewer-ci.log:5777`). The local run must not be described as fully green.

The remaining frozen evidence is accounted for: **PASS** for the three recorded clean rubric-review passes (`gate-logs/T4-batch-review.log:10`), and **N/A** for `T4-contribution`, whose inputs are drafted after Check and whose substantive audit is required at publish (`gate-logs/T4-contribution.log:10`). No missing-oracle finding is raised for instance-scoped wrappers.

The prior-art investigation is complete for the reviewed base: exact-path history queries returned 9/18/17/1/0/58 commits across the six changed files; every closed/unmerged PR's filenames were checked. [PR #647's closing comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) rejects the size of its segmented-map feature, not this drain-record remedy. The relevant merged predecessor is #1281/PR #1313, which left this issue deferred (`reviewer-prior-art.log:5`, `reviewer-prior-art.log:12`, `reviewer-prior-art.log:17`).

Routine Tier-1/Tier-2 nightly observation is sufficient for this classification change; the existing move protocol is unchanged. Human validation remains the operational decision in the table, with #1282's real-backend refusal coverage and #1120's concurrent drain fence explicitly outside this patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1303

**Result: I could not refute the fix.** I found one small test gap and no failing input. Nothing here needs a human decision or another build round, so no bullet carries a NEEDS-HUMAN tag.

I ran everything below in a scratch copy of the target, not from the gate logs.

## Finding

- `crates/custodian/src/rebalance.rs:187`: the comment promises that unreadable records are named "before any work, so a later store fault cannot cost the operator its name". No test covers that order. **Case:** I moved the naming loop (`:189`) to the end of the pass, and all 8 tests in `unreadable_drain_record.rs` stayed green. With server 1 draining, `junk` under `desired:dserver:2` and a store that fails the `inode:` read, the moved version returns the error and names nothing. The patch as shipped names the record once and then returns the error, so **the code is right** and only the test is missing. The brief does not ask for this case, so I would not rebuild for it alone.

## What I tried and could not break

- **The red→green evidence.** With the base `desired_state.rs` and `rebalance.rs`, all 8 tests fail. With the fix, all 8 pass. They call the real `reconcile_step` (`crates/custodian/tests/unreadable_drain_record.rs:348` asserts its answer), not a copy of it. 200 repeat runs of the test binary had no failure.
- **"Red for only one reason."** On the base, every test stops at the same `Blocked` assertion (`unreadable_drain_record.rs:348`), so the red run alone does not prove the checks on destinations, holding and readable drains. I broke each part separately, and each break was caught:
  - Destinations exclude only the readable drains (`rebalance.rs:582`): 3 tests fail, because the fragment lands on server 2.
  - Destinations exclude only the unreadable ones: 7 fail.
  - The held server is emptied too: 2 fail.
  - The pass stops early when any record is unreadable, without carrying out the readable drains: 5 fail.
  - The final answer ignores unreadable records (`rebalance.rs:254`): 5 fail.
  - A key that names no server is skipped (`crates/custodian/src/desired_state.rs:207`): 2 fail.
  - The counter is dropped (`rebalance.rs:887`): all 8 fail. This closes the gap reported in round 2.
- **Odd keys and values** (`desired_state.rs:199`). Each of these answers `Blocked`, counts one record and leaves the fragments in place: an empty id, `-2`, a space before or after the 2, an id too large for the type, an empty value, `draining` with a trailing newline, and `junk` under `+2`. A readable `+2` drains server 2, because the existing key parser accepts it.
- **The remedy text** (`rebalance.rs:884`). It now says that a key naming no server can only be deleted, and the test checks both wordings. For a row under a second spelling (`desired:dserver:02`), `set_lifecycle` and `clear_lifecycle` write only `desired:dserver:2`, so the pass stays `Blocked` after either call. The event names the exact row to fix, so the text is still correct.
- **Neighbouring tests.** `oversized_value_readers` (123), `rebalance` (10) and `segmented_map_rebalance` (5) pass with the fix.

## Limits

- `C5-mutants` is still pending in `check-gates.json`. The breaks above were made by hand and do not replace that sweep.
- `reconciliation_status` (`desired_state.rs:292`) still answers `Pending`, or `Satisfied` once the server is empty, for a server whose record cannot be read. The brief puts that function out of scope, so I do not raise it as a finding.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness bugs found. Readable aliases remain actionable, unreadable rows are reported individually, both classes exclude destinations, and unreadable rows withhold certification (`crates/custodian/src/desired_state.rs:196`, `crates/custodian/src/rebalance.rs:186`, `crates/custodian/src/rebalance.rs:254`). The regression tests exercise those behaviors and check audit actions, counter increments, unchanged records, and recovery (`crates/custodian/tests/unreadable_drain_record.rs:342`, `crates/custodian/tests/unreadable_drain_record.rs:476`, `crates/custodian/tests/unreadable_drain_record.rs:532`).
- No actionable reuse, simplification, or efficiency findings. The change reuses the stored-value decoder, topology exclusion, and escaped-key helper (`crates/custodian/src/desired_state.rs:201`, `crates/custodian/src/rebalance.rs:582`, `crates/custodian/src/rebalance.rs:891`).

Validation evidence: the frozen logs show CI passing, all eight regression tests failing without the fix and passing with it, and 96.4% changed-line coverage. Review was read-only against the supplied target; gates were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: desired-state metadata, fragment placement/integrity, and audit events (§14.1). Boundaries: admin/management → zonal metadata → custodian (L4), and custodian → D servers (§14.2).

No security findings. The diff strengthens fail-closed handling of unreadable drain records; no weakened defence or threat-model wording update was identified.

- `crates/custodian/src/desired_state.rs:196` classifies malformed/refused records without rewriting them. `crates/custodian/src/rebalance.rs:186` reports them, withholds certification, and excludes identifiable held servers from destinations while preserving readable drains. This respects the high-consequence custodian boundary (§14.2; ADR-0045 decision 3). The selector change at `crates/custodian/src/rebalance.rs:582` preserves failure-domain selection and the existing commit/pre-mark protections (§14.5 Torn write / half-commit observable; Premature GC).
- `crates/custodian/src/rebalance.rs:887` emits a fixed counter and audit action with escaped keys. `crates/custodian/src/desired_state.rs:223` reports value length and fault category, without logging raw values. No new credential or tenant-data disclosure was identified (§14.1 Audit / event log; §14.4 Repudiation and Information disclosure).
- `crates/custodian/tests/unreadable_drain_record.rs:342` asserts blocked outcomes, unchanged records, per-record attribution and counter increments; cases cover refused/invalid values, invalid keys, destination exclusion, recovery and duplicate IDs. Existing atomicity and referenced-fragment protections remain asserted at `crates/custodian/tests/rebalance.rs:1422` and `crates/custodian/tests/gc.rs:343` (§14.6–§14.7). No missing abuse-case coverage was identified for this change.

Reading-only review of the target and supplied evidence. Frozen `gate-logs/C4-verify.log` records eight tests failing without the fix and passing with it; `gate-logs/C4-ci.log` reports all checks passed. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The deployed custodian never runs rebalance, so this fix does not yet reach an operator. | crates/server/src/custodian.rs:547-556 | open-items \(deferred from an earlier round\) |
| IMPL | P3 | No test checks that unreadable drain records are named before any other work in the pass, which the comment at rebalance.rs:187 promises. | crates/custodian/src/rebalance.rs:187 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Test that rebalance names unreadable drain records before a later store fault aborts the pass

Notes: All gating gates pass: xtask ci, the batch review with 0 findings, and tikv clippy. Red→green covers 8 tests and diff coverage is 96.4%. The reviewer, code review and security review found no defects. The round-2 findings \(counter and action untested, wrong remedy text, prior art\) are fixed and independently confirmed. Two older §6 items look resolved and only need ticking: - The two-keys-one-server hold-vs-drain conflict: the brief now decides that the readable row wins \(Decision 1\), and case \(f\) tests it. - The C5 mutant-adequacy item: C5-mutants now passes with 6 caught, 5 unviable and 0 survivors, and the reviewer's own sweep agrees. Other points for sign-off: - The refused-value leg is shown only against the seam's typed error, through a test wrapper, because no shipped store refuses values yet \(#1282\). - \`reconciliation\_status\` still reports \`Pending\` or \`Satisfied\` for a server whose record is unreadable. The brief puts this out of scope. - The builder left scratch clones and caches under /var/tmp/pdca/.../pdca-builder-1303-\* that need manual cleanup.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept report-and-hold with operator recovery as sufficient for this release, including the refusal-case evidence limit — actual backend refusal was not exercised because no shipped store implements it yet (#1282); those cases use a typed-error wrapper over real redb (`brief.md:79`, `crates/custodian/tests/unreadable_drain_record.rs:81`, `docs/design/architecture/06-runtime-view.md:45`).
- [x] **The hold policy and readable-drain policy conflict when two keys name the same server.** `brief.md:20-22` requires readable drains to proceed while fragments on unreadable-record server S stay in place; Decision 1 (`brief.md:73-75`) repeats the hold. The tracker likewise says “Every readable drain record is still acted on in the same pass” (`notes.json`, Expected Behavior). On target `bd13ee0`, `crates/core/src/metadata.rs:482-487` parses the suffix directly as a numeric server id (`u64`, `crates/traits/src/lib.rs:66`), so both `desired:dserver:02` and `desired:dserver:2` name server 2. With `draining` at the former and `not-a-lifecycle` at the latter, the current reader inserts server 2 from the readable row (`crates/custodian/src/desired_state.rs:171-179`), and evacuation planning selects its fragments (`crates/custodian/src/rebalance.rs:429-434`). The brief's cases cover distinct servers but never this overlap: honoring the readable row violates the unconditional hold, while holding violates the readable-drain promise. Specify which rule takes precedence and add this paired-record case to the criterion, keeping the public listing compatibility required by `brief.md:86-88` explicit.
- [x] `crates/server/src/custodian.rs:547-556`, `:841-850`, `:947-956`: the deployed custodian never runs rebalance, so this fix does not yet reach an operator.
- [x] C5 Causal adequacy — Assess the scheduled settled-round mutation results before concluding mutant adequacy — `C5-mutants` is pending with no log, and the stale target prevents an independent run; direct cause removal and multi-record regression coverage are supported, but surviving-mutant results are unknown (`check-gates.json:69`, `patch.diff:55`, `patch.diff:755`).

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
- By / date: Eduard Ralph / 2026-12-24

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue to file: the deployed custodian never runs rebalance (`crates/server/src/custodian.rs:547`, `:841`, `:947` pass none), so drains and #1303's warning do not reach an operator; not needed by #1282.
- Follow-up issue to file: no test checks that rebalance names unreadable drain records before a later store fault ends the pass (`crates/custodian/src/rebalance.rs:187`); not needed by #1282.
