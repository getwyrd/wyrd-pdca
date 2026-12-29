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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 4 of 4 instrumentable changed lines executed (floor 80%); 4 of 41 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_974/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.65s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #974’s zero-chunk-bound rejection and Abort-contract clarification pass implementation review; prior-art confirmation and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract is falsifiable: zero must fail before effects at both entry points, one must work, and the two Abort interleavings must retain their distinct outcomes (`brief.md:16`, `brief.md:39`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting production makes both zero-bound assertions fail with the original `Reserved`/empty `Staged` outcomes; both positive controls still pass (`reviewer-red.log:190`, `reviewer-red.log:196`, `reviewer-red.log:203`). |
| C3 Change | PASS | The patch stays within the agreed validation and documentation scope; the earlier overpromise about checks after the final chunk is corrected to account for renewal during EOF waits (`crates/core/src/multipart/stage.rs:329`, `crates/core/src/multipart/stage.rs:1507`, `brief.md:75`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently yields 4/4 boundary tests and 91/91 staging tests; focused Clippy, formatting, spelling and docs lint also pass; the frozen full-CI log ends successfully (`reviewer-green.log:11`, `reviewer-green.log:108`, `reviewer-clippy.log:146`, `gate-logs/C4-ci.log:6726`). |
| C5 Causal adequacy | PASS | The shared entry check prevents the original side effect, positive controls exercise the counters, and both Abort schedules assert the landed entry’s exact durable bytes; this is input validation, not a capability probe masking a load-time cause (`crates/core/src/multipart/stage.rs:329`, `crates/core/tests/multipart_stage_zero_chunk_bound.rs:300`, `crates/core/tests/multipart_upload_part_stage.rs:4169`). |
| T1 Structure | PASS | Both public entry points retain one validation boundary before store access; production gains no dependency, trait seam, global state or clock source (`crates/core/src/multipart/stage.rs:1278`, `crates/core/src/multipart/stage.rs:1537`). |
| T2 Shape | PASS | The added regression covers both entry points and the smallest valid bound, while the race cases reuse the existing rig; formatting and focused Clippy accept the resulting code (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:285`, `crates/core/tests/multipart_upload_part_stage.rs:4148`, `reviewer-clippy.log:146`). |
| T3 Runtime | PASS | Zero-bound calls produce no store reads, commits, fragment writes or body polls; the valid-bound control still performs the expected work, and both real-Abort schedules pass (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:289`, `crates/core/tests/multipart_stage_zero_chunk_bound.rs:296`, `crates/core/tests/multipart_stage_zero_chunk_bound.rs:309`, `reviewer-green.log:56`, `reviewer-green.log:73`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path search covered merged history and closed/rejected work — the brief records that search, but this target contains one synthetic base commit and no remotes, so duplicate/rejected-work risk cannot be independently settled from the supplied evidence (`brief.md:61`, `reviewer-history.log:1`). |
| T5 Judgment | PASS | The settled choice to preserve Abort behavior is respected, and the prior implementation-level wording concern is resolved without introducing another session read or changing concurrent behavior (`brief.md:45`, `crates/core/src/multipart/stage.rs:1507`, `crates/core/src/multipart/stage.rs:2437`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm the resulting caller contract meets the intended use — an impossible zero bound is rejected, while an unobserved Abort can still leave a staged result and fragments for reclamation; automated tests establish behavior, not product acceptance (`brief.md:16`, `crates/core/src/multipart/stage.rs:1505`, `crates/core/src/multipart/stage.rs:1511`). |

The independent execution confirms the defect and its correction. Source citations above resolve under `$PDCA_TARGET`; evidence citations resolve in the review workspace. All three patched files match the post-image Git blob IDs in `patch.diff`, so there is no target-state caveat. The production file was stashed for each base run and restored afterward; checksums confirm all supplied source files are unchanged after review.

- **Red:** `cargo test --offline --locked -p wyrd-core --test multipart_stage_zero_chunk_bound` with production reverted exited 101: two zero-bound failures and two passing positive controls (`reviewer-rerun.log:3`, `reviewer-red.log:203`).
- **Green:** `cargo test --offline --locked -p wyrd-core --test multipart_stage_zero_chunk_bound --test multipart_upload_part_stage` with the patch restored exited 0: all 95 tests passed (`reviewer-rerun.log:17`, `reviewer-green.log:108`). The zero-bound tests assert the named error and every side-effect counter, rather than merely counting returned chunks.
- **Behavior-preserving documentation:** the base run filtered by `e_prime_` passed nine matching tests, including both new Abort cases (`reviewer-base-abort.log:12`, `reviewer-base-abort.log:13`). The existing hook obtains the read result before releasing the held intent and executing the real Abort (`crates/core/tests/multipart_upload_part_stage.rs:787`, `crates/core/tests/multipart_upload_part_stage.rs:809`). The new shared assertion proves the owned entry landed in both cases; the successful case checks every fragment’s presence and placement evidence (`crates/core/tests/multipart_upload_part_stage.rs:4169`, `crates/core/tests/multipart_upload_part_stage.rs:4191`).
- **Prior-round correction:** EOF is read through `renewing` after a full chunk has been staged, so the revised documentation correctly allows renewal to observe Abort before return (`crates/core/src/multipart/stage.rs:2124`, `crates/core/src/multipart/stage.rs:2151`). The unchanged renewal-path comment is conditional on an observed move and does not repeat the rejected unconditional promise (`crates/core/src/multipart/stage.rs:1784`).

The frozen gate evidence supports its recorded verdicts, within the following limits. Instance-scoped wrappers and the full CI orchestration were not rerun here; their captured output was inspected alongside the independent targeted tests and validators.

- **C4-ci — PASS from captured execution:** the log includes the new tests, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:1468`, `gate-logs/C4-ci.log:1650`, `gate-logs/C4-ci.log:5996`, `gate-logs/C4-ci.log:6726`). Local formatting, changed-file spelling, docs lint and focused Clippy were rerun successfully.
- **C4-verify — PASS, independently corroborated:** its two failing base cases and four passing patched cases agree with this review’s rerun (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:43`).
- **C4-diff-cov — PASS from captured execution:** 4/4 instrumentable changed lines were covered. The 37 unscored lines are documentation/comments in the supplied patch; the coverage result does not itself verify their meaning (`gate-logs/C4-diff-cov.log:46`, `gate-logs/C4-diff-cov.log:55`).
- **T4-batch-review — PASS from captured execution:** three completed review passes reported no findings (`gate-logs/T4-batch-review.log:10`). This does not substitute for the independent review above.
- **host-tikv — PASS from captured execution:** both requested feature-enabled Clippy commands completed; this is compile evidence, not live TiKV integration evidence, which the brief does not require (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`, `brief.md:54`).
- **T4-contribution — N/A:** the PR description is absent by design at Check; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferral is not a finding.
- **C5-mutants — pending, not credited as passed:** execution is scheduled for the settled round, and this round supplies no mutation result (`check-gates.json:70`).

The prior-art limitation is specific: `git log -- <all three affected paths>` exposes only the harness’s synthetic base, and `git remote -v` returns no entries (`reviewer-history.log:1`). The brief’s path-based search is recorded, but its merged-history and closed/rejected-work results are not independently inspectable in this artifact-only review. No external service or substituted tool was needed for the independent regression runs, and no new implementation finding remains.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 974

**Result: I tried to refute the evidence, the fix and the new wording, and could not.** There are no
NEEDS-HUMAN findings. I re-ran everything below in a scratch copy of `$PDCA_TARGET`, with the
toolchain available.

## Refutation attempts

- **Red→green evidence: holds.** With `stage.rs` reverted to the base, both refusal tests fail, with
  `Ok(Reserved …)` and `Ok(Staged …)`. With the fix, all 4 tests pass. They call the production
  `stage_part` and `reserve_slot`
  (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:226`, `:245`). They cannot pass vacuously:
  the bound-of-1 staging case shows all four counters (reads, commits, puts, body polls) moving.
- **The check itself (`crates/core/src/multipart/stage.rs:329`): no breaking input found.** Both entry
  points run `check` before their first store read. No other caller passes 0: the server uses
  `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and the custodian, DST and unit-test
  callers use non-zero bounds. An empty body with a bound of 0 is now refused too, which is what the
  brief's criterion (a) asks for.
- **The two pinning tests: each catches a break of the rule it names**
  (`crates/core/tests/multipart_upload_part_stage.rs:4183`, `:4208`). Making the slot-read adoption
  look at the session fails E′3. Dropping the refusal at `stage.rs:2445` fails E′4, and no other test
  in that file. Both pass on the base, as the brief says they should. The E′ tests (`e_prime_`)
  passed 20 repeat runs with no flake.
- **Round 1's rejected claim, now reworded (`stage.rs:1507`): correct.** In a throwaway test, the
  Abort ran after chunk 1's only intent landed, and a renewal then fell due while the body's end was
  pending. The call answered `NoSuchUpload` with all 6 fragments already written, as the new text says.
- **"An Abort staging does not observe can still end `Staged`" (`stage.rs:1505`): correct.** An intent
  found by its first entry read, with an Abort right after that read, ended `Staged` with 6 puts. With
  a second chunk to stage, the same kind of unseen Abort was caught at chunk 2 and answered
  `NoSuchUpload`.
- **"That is safe" (`stage.rs:2443`): no counterexample found, by reading only.** The custodian's walk
  of an `Aborting` session does not wait for leases, so it can delete the owned entry before a late
  fragment lands. It marks every position first and deletes the entry only in a later step, and GC
  keeps a mark whose write has not landed (`crates/custodian/src/retirement/sessions.rs:102`). The
  position therefore stays evidenced.

## Observations (no action needed)

- `stage.rs:2439`: "only this one has read the session" is loose when an intent takes several rounds.
  Round 1 can read an unchanged session, and round 2's entry read can then find round 1's batch. That
  earlier look came before the batch landed, so the comment's conclusion still holds.
- E′4 pins the outcome, not the second entry read: it still passes with that re-read disabled. Two
  existing tests do fail then (`e_a_held_intent_landing_before_the_session_moves_is_adopted` and
  `e_an_intent_read_that_fails_while_a_batch_is_in_doubt_keeps_the_doubt`), so the re-read is covered.
- `C4-verify` and `C4-diff-cov` are evidence for part (a) only, since part (b) changes no behaviour.
  `C5-mutants` is still pending. The mutations above were made by hand, and I ran no `cargo mutants`
  sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness defects or actionable reuse, simplification, or efficiency issues found.

Reviewed the shared request guard (`crates/core/src/multipart/stage.rs:329`), the Abort and renewal wording (`crates/core/src/multipart/stage.rs:1497`, `crates/core/src/multipart/stage.rs:2437`), the zero/one-bound tests (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:285`), and both Abort interleavings with durable-entry assertions (`crates/core/tests/multipart_upload_part_stage.rs:4148`).

Validation used the frozen gate evidence: both zero-bound regressions fail without the fix and pass with it; both Abort tests pass in `cargo xtask ci`; all four instrumentable changed production lines are covered. No builds or tests were rerun, and the target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata, leases and bulk fragments (§14.1); boundaries: gateway/core requests into metadata commit authority and D servers, with custodian reclamation (§14.2).

No security findings: the diff strengthens request validation and does not weaken a defence or require a threat-model update.

- `crates/core/src/multipart/stage.rs:329` rejects a zero chunk bound before either entry point performs storage I/O. `crates/core/tests/multipart_stage_zero_chunk_bound.rs:286` and `crates/core/tests/multipart_stage_zero_chunk_bound.rs:293` assert the named refusal and zero reads, commits, fragment writes and body polls; positive controls retain the valid bound of one. This supports the fail-closed posture in §14.5 “Write-path DoS / resource exhaustion.”
- `crates/core/src/multipart/stage.rs:1497` and `crates/core/src/multipart/stage.rs:2437` clarify existing Abort behaviour without changing session fences, write deadlines or reclamation. The tests at `crates/core/tests/multipart_upload_part_stage.rs:4183` and `crates/core/tests/multipart_upload_part_stage.rs:4208` verify durable owned entries, fragment-position evidence for the unseen Abort, and no fragment writes for the observed Abort. Existing fence-refusal assertions remain intact, consistent with §14.5 “Torn write / half-commit observable” and “Premature GC,” and §14.6–14.7.

Read-only review of the target and frozen gate evidence. The supplied CI log records both Abort tests passing; verification records both zero-bound tests failing before the fix and passing afterward. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The adoption comment's phrase "only this one has read the session" is loose when an intent takes several rounds, though its conclusion still holds. | crates/core/src/multipart/stage.rs:2439 | advisory adversary \(observation\) |
| IMPL | P3 | No test pins the schedule where a renewal during the EOF wait after the last full chunk observes an Abort and returns NoSuchUpload; the reworded doc rests on reading the code and on an adversary's throwaway test. | crates/core/src/multipart/stage.rs:1507 | build-notes / advisory adversary |
| HUMAN | P3 | The prior-art check \(affected-path search of merged history and closed or rejected work\) cannot be independently confirmed, because the target has one synthetic base commit and no remotes. | brief.md:61 | reviewer T4 Contribution \(NEEDS-HUMAN\); same item deferred from an earlier round as T5 Judgment |

Proposed follow-up issues (IMPL P3):

* Tighten the multi-round wording of the adoption comment at stage.rs:2439
* Add a test pinning renewal observing an Abort during the EOF wait after the final chunk

Notes: Both \[human\] plan-review items in §6 \(the public stage\_part doc being out of scope, and the ambiguous hook ordering in criterion \(b\)\) were resolved by the brief revision of 2026-12-28. The patch implements them: the stage\_part doc is rewritten, and E′3 and E′4 name the exact reads and assert the entry is durable. All reviewers confirm this, so these items can be ticked off rather than carried. The T4 Contribution and deferred T5 prior-art items are the same concern, listed once here. All gating gates pass and the independent red/green reruns agree with them. C5 mutants is pending for the settled round and T4-contribution is deferred to publish; neither is a finding. The bundle runs over the intake cap \(8 of 6\), which the human already overrode.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path search covered merged history and closed/rejected work — the brief records that search, but this target contains one synthetic base commit and no remotes, so duplicate/rejected-work risk cannot be independently settled from the supplied evidence (`brief.md:61`, `reviewer-history.log:1`).
- [ ] Validation — fitness-to-purpose — Confirm the resulting caller contract meets the intended use — an impossible zero bound is rejected, while an unobserved Abort can still leave a staged result and fragments for reclamation; automated tests establish behavior, not product acceptance (`brief.md:16`, `crates/core/src/multipart/stage.rs:1505`, `crates/core/src/multipart/stage.rs:1511`).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The documentation-only fix omits the public contract that contradicts the retained behavior.** `brief.md:9-13` identifies the internal comment at `stage.rs:2417`, and `brief.md:31-38` scopes the correction to the adopt rule. But `crates/core/src/multipart/stage.rs:1489-1492` publicly promises that a session leaving `Open` while staging is answered `NoSuchUpload` (with an unsettled-write exception). The brief's intended `Staged`-after-Abort result (`brief.md:19-21`) contradicts that promise too. The internal comment is already inside the branch that calls `moved_on` before adopting (`stage.rs:2419`); correcting only it leaves the caller-facing contract false. Explicitly include the `stage_part` rustdoc in scope and require it to distinguish an observed session transition from an Abort not observed before staging finishes.
- [ ] **Criterion (b) does not specify the ordering that determines its expected result.** `brief.md:19-21` says an Abort landing “right after the entry or slot read” ends `Staged`. With the thread's `[ReleaseHeld, Abort]` actions, those hook locations produce opposite results: after the entry read, the slot read can observe the landed batch and adopt (`crates/core/src/multipart/stage.rs:2380-2394`); after the slot read, its saved answer still predates the landing, so reconciliation observes Abort and refuses (`stage.rs:2403-2419`, `stage.rs:1841`). The test wrapper reads before firing its hook (`crates/core/tests/multipart_upload_part_stage.rs:808-813`). Revise the criterion to state the held-batch release point as well as the Abort point: release-then-Abort after the first entry read for `Staged`, versus after the reconciliation slot read for `NoSuchUpload`. Require the held entry to be durable in both cases; otherwise the refusal test can merely repeat the already-covered never-landed intent at `multipart_upload_part_stage.rs:4123-4138`.
- [ ] T5 Judgment — Confirm the affected-path search of merged history and closed/rejected work — the brief asserts it, but the supplied target has one synthetic commit, no remote, and no search records, so superseded or previously rejected work cannot be independently excluded (`brief.md:61`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`).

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path search covered merged history and closed/rejected work — the brief records that search, but this target contains one synthetic base commit and no remotes, so duplicate/rejected-work risk cannot be independently settled from the supplied evidence (`brief.md:61`, `reviewer-history.log:1`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
