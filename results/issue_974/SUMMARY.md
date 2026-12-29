# Result — issue 974 / part-staging-request-check-and-abort-wording

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: two gaps in staging one part of a multipart upload (`crates/core/src/multipart/stage.rs`).
  (1) A request with `max_part_chunks = 0` passes `StageRequest::check` (`:305-343`), whose rule is that a
  request no staging can honour is refused before anything is read or written. It reserves a slot and
  returns a staged part of zero chunks with `chunk_bound_exceeded` set.
  (2) A comment promises more than the code does. When the outcome of a chunk's intent commit is unknown,
  the code finds out later whether it landed. Found through the entry or slot read, the chunk is written
  even if the upload was aborted meanwhile. Found after the session was read as moved, it is refused. The
  comment at `:2417-2418` ("under a session no longer `Open` this is the refusal, and no fragment of the
  chunk is written") is true only for the second path. The public doc of `stage_part` makes the same
  promise to callers (`:1489-1492`): a session that leaves `Open` while the part stages is answered
  `NoSuchUpload`. That is not true of an Abort which staging never sees.
- Success criterion: (a) `max_part_chunks = 0` is refused with `Stop::InvalidRequest` by both entry
  points (`reserve_slot` and `stage_part`), with a reason that names the field. No store read, no commit
  and no fragment write happens, and no body is read. `max_part_chunks = 1` still works. The new test
  `crates/core/tests/multipart_stage_zero_chunk_bound.rs` covers this;
  (b) the comments say what each path does, and two tests in
  `crates/core/tests/multipart_upload_part_stage.rs` pin both. In each, chunk 1's intent is held with an
  unknown outcome, then lands, and then a real Abort runs (the hook `[ReleaseHeld, Abort]`). What differs
  is the read after which that happens:
  - after the **first entry read**: the slot read that follows sees the landed batch, the chunk is adopted
    without a look at the session, and the call ends `Staged`, with the chunk's fragments written;
  - after the **slot read** that follows it: that read's answer is from before the landing, so the session
    is read next and found moved, and the call ends `NoSuchUpload` with no fragment written.
  In both, the test checks that the owned entry is durable when the call returns. Without that, the second
  one would only repeat `e_prime_2_a_held_intent_then_an_abort_stops_with_nothing_in_doubt` (`:4123`),
  where the intent never lands. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the request check, and the wording of the adopt rule with tests for both paths, in the
  comment at `:2417` and in the public doc of `stage_part` (`:1477-1494`). That doc must say that a move of
  the session which staging **observes** is answered `NoSuchUpload` (its exception for an unsettled write
  stays), that an Abort it does not observe before it finishes can still end `Staged`, and that what was
  staged then stays for the reaper. Its list of refused requests gains the zero `max_part_chunks`.
  **Decided at
  Plan, between the issue's two options:** the behaviour stays and the comment changes. The ordinary path
  does not look at the session again either: an intent that commits is adopted at once (`:2356`), since
  its own batch required the session to be `Open`, and an Abort just after that commit meets the same
  fragments. They are safe: the entry is durable before any write and evidences them for reclamation. An
  extra session read would only narrow the window. / out of scope: any change to what is written after an
  Abort; the other limits in `StageRequest::check`; the renewal path's comment at `:1765`, unless it is
  wrong in the same way.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (3 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 4 of 4 instrumentable changed lines executed (floor 80%); 4 of 34 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 3 mutants tested in 39s: 2 caught, 1 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_974/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.25s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #974: the patch satisfies the brief’s zero-chunk rejection and Abort-path documentation requirements; fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The boundary behavior and two distinct Abort outcomes are explicit and falsifiable, with behavior preservation decided at Plan (`brief.md:16`, `brief.md:45`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production fix makes both zero-bound tests fail with `Reserved`/empty `Staged`, while bound one passes (`reviewer-red-green.log:10`, `reviewer-red-green.log:19`, `reviewer-red-green.log:25`). |
| C3 Change | PASS | The patch stays within the agreed validation/documentation scope and adds exactly the prescribed regression file; source and test blobs match `patch.diff` (`target/crates/core/src/multipart/stage.rs:329`, `target/crates/core/src/multipart/stage.rs:1500`, `target/crates/core/tests/multipart_upload_part_stage.rs:4148`). |
| C4 Verification (red→green) | PASS | Restoring the fix yields 3 boundary tests plus 91 staging tests passing; independent lint and coverage checks pass, and the frozen full CI log records success (`reviewer-red-green.log:80`, `reviewer-red-green.log:177`, `reviewer-checks.log:157`, `reviewer-coverage-summary.log:3`, `gate-logs/C4-ci.log:6734`). |
| C5 Causal adequacy | PASS | The missing request invariant is enforced before either entry point reaches storage; tests prove no side effects and preserve the valid boundary, without a capability probe or symptom fallback (`target/crates/core/src/multipart/stage.rs:1278`, `target/crates/core/src/multipart/stage.rs:1531`, `target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:272`, `target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:300`). |
| T1 Structure | PASS | Shared validation remains the single policy boundary, and the existing race rig retains real Create/Abort and store semantics without adding production dependencies (`target/crates/core/src/multipart/stage.rs:305`, `target/crates/core/tests/multipart_upload_part_stage.rs:708`, `target/crates/core/tests/multipart_upload_part_stage.rs:809`). |
| T2 Shape | PASS | The small production change and focused tests fit the existing conventions; formatting, spelling, diff hygiene and Clippy all pass (`reviewer-checks.log:1`, `reviewer-checks.log:157`). |
| T3 Runtime | PASS | Invalid requests produce no reads, commits, body polls or fragment writes; valid bound one still works, and the added predicate introduces no clock, task or external wait (`target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:279`, `target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:290`, `target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:300`). |
| T4 Contribution | PASS | Independent affected-path history queries and file-list inspection of all 31 closed/unmerged search candidates found no rejected overlapping attempt; frozen multi-pass review is clean, while contribution-artifact auditing is N/A until publish (`reviewer-prior-art.json:5`, `reviewer-prior-art.json:108`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Both read-order races prove durable intent ownership and opposite outcomes; the corrected public wording permits renewal through return, resolving the earlier overclaim without expanding scope (`target/crates/core/tests/multipart_upload_part_stage.rs:4167`, `target/crates/core/tests/multipart_upload_part_stage.rs:4182`, `target/crates/core/tests/multipart_upload_part_stage.rs:4206`, `target/crates/core/src/multipart/stage.rs:1503`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the completed fix under the agreed Abort/reaper contract — tests establish that an unobserved Abort can still yield `Staged` with reclaimable fragments, but final fitness for callers remains a human decision (`brief.md:45`, `target/crates/core/src/multipart/stage.rs:1500`). |

No implementation defect found. The independent evidence supports the missing-input-validation fix, the accuracy of the revised Abort contract, and the fidelity of its two regression scenarios.

- **Independent execution:** `reviewer-red-green.log:4` records the real pre-fix run, with only production `stage.rs` stashed and the tests retained. Both new Abort tests also pass before the fix (`reviewer-red-green.log:48`), as the brief requires for a documentation-only correction. Restoring the stash produces 94 passing tests; all three affected files were subsequently checked against the patch’s blob hashes, and no stash remains. LLVM coverage independently confirms all four executable additions ran (`reviewer-coverage-summary.log:3`).
- **Frozen gate evidence:** the full CI and TiKV feature builds were assessed from their captured logs, not independently repeated in full. CI records fmt, clippy, build, workspace tests, dependency checks, conformance and DST completion (`gate-logs/C4-ci.log:30`, `gate-logs/C4-ci.log:6004`, `gate-logs/C4-ci.log:6734`); both TiKV/server feature checks finish successfully (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). The verify and coverage logs agree with the independent reruns (`gate-logs/C4-verify.log:42`, `gate-logs/C4-diff-cov.log:38`). Local Clippy, formatting, spelling and documentation lint were rerun successfully. No unmet external dependency was encountered.
- **Deferred work is not a pass claim:** T4 contribution-artifact audit is **N/A** because the PR description is drafted later; its substantive gate must rerun at publish (`gate-logs/T4-contribution.log:10`). C5 mutation evidence is **N/A for this round**: the supplied row is pending for the settled round, and no mutation result is asserted (`check-gates.json:70`). Existing seeded-race coverage deferrals remain settled under #660/#665 (`target/crates/core/src/multipart/stage.rs:204`).
- **Prior art and grounding:** live GitHub queries returned nine source-history commits, three existing-test-history commits and no history for the new test path. Complete file lists for all 31 closed/unmerged search candidates contain none of the affected paths (`reviewer-prior-art.json:465`); this resolves the prior round’s synthetic-history limitation. Source citations above resolve inside the supplied `$PDCA_TARGET`, which compiled successfully and is not stale for this patch. No additional `INTEGRATION.md` was present in the supplied target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 974

**Result: I tried to refute the fix, the red→green evidence and the new wording, and could not. No NEEDS-HUMAN findings.**

I re-ran everything in a throwaway copy of the target, which I have since removed. The target itself was not changed.

## Refutation attempts that failed

- **Red→green is real.** With only the new row at `crates/core/src/multipart/stage.rs:329` removed, `stage_part_refuses_a_zero_chunk_bound_before_any_effect` and `reserve_slot_refuses_a_zero_chunk_bound_before_any_effect` fail and the bound-of-1 test passes, as `gate-logs/C4-verify.log` says. With the fix, all 3 pass, and so do all 91 in `multipart_upload_part_stage.rs`. The tests call the public `stage_part` and `reserve_slot` over in-memory redb, with a session made by the real Create, so no parallel copy of the check is under test.
- **"Before any effect" is really tested.** The red leg stops at the outcome assertion, so it does not show that the counters work. I moved `request.check()` in `stage_part` to after the session read: `stage_part_refuses_a_zero_chunk_bound_before_any_effect` (`crates/core/tests/multipart_stage_zero_chunk_bound.rs`) then fails. I did not try the same move in `reserve_slot`.
- **The boundary is exact.** Changing `== 0` to `<= 1` at `crates/core/src/multipart/stage.rs:329` fails `a_chunk_bound_of_one_still_stages_and_reserves`.
- **No caller breaks.** The only production `StageRequest` passes the constant `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and `xtask ci` is green, so no existing test relies on 0 being accepted.
- **The two pinning tests are not vacuous.** Adding a session read before the slot-read adoption fails only E′3. Adopting the chunk despite the refusal at `crates/core/src/multipart/stage.rs:2438` fails only E′4. Before this patch, no test in the two suites I ran (part stage and part commit) caught either change.
- **The new doc and comment match the code.** I checked `crates/core/src/multipart/stage.rs:1495-1506` and `:2431-2437` against `renewing`, `run`, `intent` and `write_fragments`. The round-1 error is gone: the doc now says a renewal can run until staging returns, and that there is no final check. The claim that the residue stays for the reaper also holds through the part commit, which writes nothing for a fenced session (`crates/core/src/multipart/commit.rs:65`).

## Notes, no action asked

- The comment at `crates/core/src/multipart/stage.rs:2431-2437` names three paths that adopt without looking at the session, but only the slot-read path is pinned. Adding a session read to the `Committed` path or to the entry-read path leaves the part stage, part commit and new test files green. The brief asked for exactly the two tests delivered, so this is a limit of the evidence and not a missed criterion.
- E′4 pins the answer, not the second entry read its doc comment describes. With that re-read block deleted, E′4 still passes. The existing `e_a_held_intent_landing_before_the_session_moves_is_adopted` does fail, so the behaviour is covered.
- No deployed path can send `max_part_chunks = 0` today, so the PR description, not drafted yet, should present (a) as hardening of the core API and not as a user-visible failure.
- `C5-mutants` is still pending in `check-gates.json`. The hand mutations above cover the one production row this patch adds; they do not replace that sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No findings on either advisory lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency issues. Reviewed the shared request guard (`crates/core/src/multipart/stage.rs:329`), zero-bound and bound-one regressions (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:279`), revised Abort documentation (`crates/core/src/multipart/stage.rs:1500`, `crates/core/src/multipart/stage.rs:2431`), and both Abort interleavings with durable-entry assertions (`crates/core/tests/multipart_upload_part_stage.rs:4148`).

Validation used the frozen gate logs: the zero-bound tests fail before the fix and pass afterward; both Abort tests and `cargo xtask ci` pass. Gates were not rerun; the target was read only.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata, staging leases and chunk fragments; boundaries: gateway/core request validation, metadata commit authority and D-server writes, with custodian reclamation evidence (§14.1–§14.2).

No security findings. The diff strengthens request validation and clarifies existing abort behavior without weakening a defence or requiring a threat-model update.

- `crates/core/src/multipart/stage.rs:329` rejects a zero `max_part_chunks` through the shared check before either entry point performs I/O (`:1278`, `:1531`). The tests at `crates/core/tests/multipart_stage_zero_chunk_bound.rs:279` and `:290` assert the named refusal and absence of effects; `:300` preserves the valid bound of one. This supports fail-closed resource handling (§14.5 Write-path DoS / resource exhaustion; §14.6).
- `crates/core/src/multipart/stage.rs:1500` and `:2431` only clarify existing abort handling. The added tests at `crates/core/tests/multipart_upload_part_stage.rs:4182` and `:4206` check both outcomes, including durable ownership records (`:4166`), fragment-to-record coverage (`:4196`) and no fragment writes after an observed abort (`:4215`). Commit fencing, write deadlines and reclamation safeguards remain unchanged (§14.5 Torn write / half-commit observable and Premature GC; §14.6–§14.7).

Reading-only review of the target, SECURITY.md, threat model and relevant ADRs. Frozen gate evidence records both abort tests passing, all three bound tests passing, and both zero-bound tests failing without the fix. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The new comment names three paths that adopt a landed intent without reading the session, but only the slot-read path is pinned by a test; adding a session read to the \`Committed\` or entry-read path leaves all suites green. | crates/core/src/multipart/stage.rs:2431-2437 | check-advisory-adversary |
| IMPL | P3 | E′4 pins the NoSuchUpload answer but not the second entry read its doc comment describes; deleting that re-read block leaves E′4 green. | crates/core/tests/multipart\_upload\_part\_stage.rs:4206 | check-advisory-adversary |
| IMPL | P3 | The module doc says reserve, intent and renewal "adopt the batch if it is there" after seeing the session move, but an intent under a non-Open session is recognised as landed and then refused. | crates/core/src/multipart/stage.rs:171-174 | build-notes \(left for judgment\) |

Proposed follow-up issues (IMPL P3):

* Pin the Committed and entry-read adopt paths of stage.rs intent with regression tests
* Align E′4 doc comment with what it asserts or make it bind the re-read entry path
* Tighten stage.rs module doc on adopt-vs-refuse after an observed session move

Notes: All gating gates pass, and C5 mutants show pass \(2 caught, 1 unviable\). The reviewer's and adversary's "pending" remark about C5 is stale. The T4 contribution row is deferred to publish. When the PR description is drafted, present \(a\) as hardening of the core API, not as a user-visible failure: no deployed path sends max\_part\_chunks = 0 \(the server passes MAX\_PART\_CHUNKS\). The two \[human\] §6 items from plan review \(stage\_part rustdoc scope; read ordering for criterion \(b\)\) were folded into the revised brief, and the patch implements them; reviewers confirm both. The deferred prior-art item \(T5/T4\) now has evidence: the reviewer ran live GitHub queries and checked the file lists of all 31 closed or unmerged candidates, and the builder did its own history search. The human can tick these three rows rather than treat them as open.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the completed fix under the agreed Abort/reaper contract — tests establish that an unobserved Abort can still yield `Staged` with reclaimable fragments, but final fitness for callers remains a human decision (`brief.md:45`, `target/crates/core/src/multipart/stage.rs:1500`).
- [x] **The documentation-only fix omits the public contract that contradicts the retained behavior.** `brief.md:9-13` identifies the internal comment at `stage.rs:2417`, and `brief.md:31-38` scopes the correction to the adopt rule. But `crates/core/src/multipart/stage.rs:1489-1492` publicly promises that a session leaving `Open` while staging is answered `NoSuchUpload` (with an unsettled-write exception). The brief's intended `Staged`-after-Abort result (`brief.md:19-21`) contradicts that promise too. The internal comment is already inside the branch that calls `moved_on` before adopting (`stage.rs:2419`); correcting only it leaves the caller-facing contract false. Explicitly include the `stage_part` rustdoc in scope and require it to distinguish an observed session transition from an Abort not observed before staging finishes.
- [x] **Criterion (b) does not specify the ordering that determines its expected result.** `brief.md:19-21` says an Abort landing “right after the entry or slot read” ends `Staged`. With the thread's `[ReleaseHeld, Abort]` actions, those hook locations produce opposite results: after the entry read, the slot read can observe the landed batch and adopt (`crates/core/src/multipart/stage.rs:2380-2394`); after the slot read, its saved answer still predates the landing, so reconciliation observes Abort and refuses (`stage.rs:2403-2419`, `stage.rs:1841`). The test wrapper reads before firing its hook (`crates/core/tests/multipart_upload_part_stage.rs:808-813`). Revise the criterion to state the held-batch release point as well as the Abort point: release-then-Abort after the first entry read for `Staged`, versus after the reconciliation slot read for `NoSuchUpload`. Require the held entry to be durable in both cases; otherwise the refusal test can merely repeat the already-covered never-landed intent at `multipart_upload_part_stage.rs:4123-4138`.
- [x] T5 Judgment — Confirm the affected-path search of merged history and closed/rejected work — the brief asserts it, but the supplied target has one synthetic commit, no remote, and no search records, so superseded or previously rejected work cannot be independently excluded (`brief.md:61`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`).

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
- Follow-up issue to file (#974 leftovers, all minor): in `crates/core/src/multipart/stage.rs`, pin the `Committed` and entry-read adopt paths with tests; align the E′4 test's doc comment with what it proves; tighten the module doc at `:171-174` (adopt vs refuse); say in the `stage_part` doc that a store fault during a session move can answer `InDoubt`.
