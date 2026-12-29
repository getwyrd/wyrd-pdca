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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 4 of 4 instrumentable changed lines executed (floor 80%); 4 of 32 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_974/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 21.04s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #974: reject zero `max_part_chunks` before staging effects and correct the documented behavior when an intent lands before Abort.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance criteria distinguish invalid-request rejection from preserving the two existing Abort outcomes, with explicit effect and durability requirements (`brief.md:16`, `brief.md:45`). |
| C2 Reproduction (red pre-fix) | PASS | With production stashed and tests retained, both zero-bound calls incorrectly succeed; the positive bound-one test passes, establishing a behavioral reproduction (`reviewer-red.log:192`, `reviewer-red.log:198`, `reviewer-red.log:205`). |
| C3 Change | PASS | The three reviewed files match the patch exactly and stay within the agreed request-validation, documentation, and regression-test scope (`reviewer-integrity.log:1`, `target/crates/core/src/multipart/stage.rs:329`, `target/crates/core/src/multipart/stage.rs:1495`). |
| C4 Verification (red→green) | PASS | Restoring production gives 3/3 boundary tests and 91/91 staging tests; frozen full CI is green, while the independent full replay has the snapshot caveat detailed below (`reviewer-green.log:13`, `reviewer-green.log:110`, `gate-logs/C4-ci.log:6725`). |
| C5 Causal adequacy | PASS | Rejecting zero capacity at the existing request boundary prevents the unwanted reservation itself; this is input validation, not a capability probe masking a load-time cause (`target/crates/core/src/multipart/stage.rs:329`, `target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:287`). |
| T1 Structure | PASS | Both public entry points share the same validation before their first store access, keeping rejection consistent across callers (`target/crates/core/src/multipart/stage.rs:1278`, `target/crates/core/src/multipart/stage.rs:1528`). |
| T2 Shape | PASS | The tests distinguish the requested interleavings using the existing rig and establish that the intent actually landed, so the refusal case is distinct from the existing never-landed case (`target/crates/core/tests/multipart_upload_part_stage.rs:4156`, `target/crates/core/tests/multipart_upload_part_stage.rs:4171`). |
| T3 Runtime | PASS | The smallest valid bound still stages and reserves; both Abort outcomes preserve their required fragment accounting and pass independently on base and patched production (`target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:312`, `reviewer-abort-base.log:14`, `reviewer-green.log:65`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; the substantive artifact audit must rerun at publish, so this deferred result requires no human clearance (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm the affected-path search of merged history and closed/rejected work — the brief asserts it, but the supplied target has one synthetic commit, no remote, and no search records, so superseded or previously rejected work cannot be independently excluded (`brief.md:61`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated caller contract as fulfilling #974 — zero capacity fails before effects, while an unobserved Abort may still yield `Staged` with durable reclamation evidence; passing tests cannot decide suitability (`target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:282`, `target/crates/core/src/multipart/stage.rs:1495`). |

No builder-fixable defect was found. Independent reproduction, effect checks, and both Abort schedules support the specified fix. Prior-art confirmation and final fitness-to-purpose remain human decisions.

Source citations under `target/` refer to the supplied `$PDCA_TARGET`; the other citations refer to this review directory. All three patched blobs match `patch.diff`, reverse-application checks succeed, and the production stash was restored (`reviewer-integrity.log:1`).

Independent verification establishes the requested behavior:

- **Red→green:** stashed only `crates/core/src/multipart/stage.rs`, retaining the regression tests. `cargo test --locked --offline -p wyrd-core --test multipart_stage_zero_chunk_bound` produced two expected assertion failures and one passing positive control. After `git stash pop`, running that target together with `--test multipart_upload_part_stage` passed all 94 tests (`reviewer-red.log:205`, `reviewer-green.log:13`, `reviewer-green.log:110`).
- **Abort causality:** both new tests also passed against base production (`reviewer-abort-base.log:14`, `reviewer-abort-base.log:16`). The hook applies the held batch before calling the real Abort, verifies its fence, and checks the exact durable entry; the adoption test additionally checks each stored fragment against its owned placement (`target/crates/core/tests/multipart_upload_part_stage.rs:708`, `target/crates/core/tests/multipart_upload_part_stage.rs:787`, `target/crates/core/tests/multipart_upload_part_stage.rs:4171`, `target/crates/core/tests/multipart_upload_part_stage.rs:4193`). The existing renewal comment remains correctly conditional on an observed move (`target/crates/core/src/multipart/stage.rs:1775`).
- **Coverage and feature compilation:** an independent `cargo llvm-cov test` run covered all four changed executable lines; their LLVM region has execution count four. The other 28 added production lines are comments/documentation (`reviewer-coverage.log:194`). Both TiKV feature-check commands passed with the real compiler (`reviewer-tikv.log:227`, `reviewer-tikv.log:414`).

The full local CI replay is **not green because the disposable snapshot lacks the advisory-db gitlink**. Its index-pin test fails on the empty `git ls-files -s -- .github/advisory-db` result, and the same missing pin prevents the advisory audit; `cargo xtask ci` exits 1 with those two failed checks (`reviewer-ci.log:5319`, `reviewer-ci.log:6065`, `reviewer-integrity.log:6`). Formatting, workspace clippy/build, documentation checks, repository guards, conformance, statics, and the seeded simulation run completed successfully. The default workspace test command stopped at the unrelated pin test, so this replay does not establish a complete workspace-test pass. This is a target-state caveat, not a defect introduced by the patch. The frozen original-worktree evidence shows the pin resolved, all dependency audits passing, and the full gate completing successfully (`gate-logs/C4-ci.log:5948`, `gate-logs/C4-ci.log:5972`, `gate-logs/C4-ci.log:5991`, `gate-logs/C4-ci.log:6725`).

The remaining frozen gate records have explicit limits:

- `C4-verify` and `C4-diff-cov`: PASS, corroborated by the independent runs above (`gate-logs/C4-verify.log:42`, `gate-logs/C4-diff-cov.log:134`).
- `T4-batch-review`: the captured gate records three clean passes and zero blocking findings; no additional batch review was claimed (`gate-logs/T4-batch-review.log:10`).
- `T4-contribution`: N/A for this round; publish owes the substantive audit (`gate-logs/T4-contribution.log:10`).
- `C5-mutants`: pending for the settled round, with no mutation result asserted in this review (`check-gates.json:70`).

The prior-art investigation of all three affected paths returned only the synthetic base commit; it supplies no merged-history or closed/rejected-work evidence beyond the brief's assertion (`reviewer-prior-art.log:6`). No `INTEGRATION.md` was present in the supplied target, so no additional project-specific human-only checklist could be derived from it (`reviewer-prior-art.log:9`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 974

**Result: not refuted.** I tried to break the evidence, the check and the new wording. Nothing here
needs a human decision or another build round, so no bullet is tagged NEEDS-HUMAN. I re-ran the tests
and mutations below in a scratch copy of the target.

## Attempted, could not refute

- **The red→green proof is real** (`crates/core/tests/multipart_stage_zero_chunk_bound.rs:282`, `:296`).
  With `stage.rs` reverted, both refusal tests fail for the stated defect: `stage_part` returns
  `Ok(Staged)` with no chunks, `reserve_slot` returns `Ok(Reserved)`. With the fix, 3 of 3 pass. The
  tests call the production entry points. The "nothing was touched" assertion is not vacuous: the
  bound-of-1 test (`:312`) shows the same log records `get`, `scan`, `commit`, `put` and `body`.
- **The check covers both entry points, and no production caller is newly refused**
  (`crates/core/src/multipart/stage.rs:329`). The one production request uses the constant
  `MAX_PART_CHUNKS` (`crates/server/src/multipart.rs:661`), and a stored profile with 0 is already
  refused (`crates/core/src/multipart/admission.rs:215`).
- **The two pinning tests catch the behaviour changes they are for**
  (`crates/core/tests/multipart_upload_part_stage.rs:4185`, `:4208`). A session read added before the
  slot-read adoption turns only E′3 red. Adopting without `moved_on` at `stage.rs:2439` turns E′4 red
  (and one older test). Both pass on the base too, as the brief says. 200 runs of the E′ tests gave no
  failure.

## Observations, not blocking

- **The public doc names one exception, and there is another** (`stage.rs:1495-1498`). It says a session
  observed to have left `Open` is answered `NoSuchUpload`, except for `WriteEffectUnknown`. Failing case,
  which I ran: E′4's schedule, plus a store fault on the entry re-read that follows the session read.
  Staging has then read the session as `Aborting`, but answers `Err(InDoubt { cause: Store(..) })`. The
  behaviour is right, since the doubt is kept. The sentence is what the brief asked for, and a store
  fault overriding a refusal is the module's general rule, so I do not ask for a rebuild. If the doc is
  edited again, "unless a store fault leaves an intent or renewal in doubt" would close the gap.
- **Two of the three "adopted without a look at the session" paths have no test**
  (`stage.rs:2433-2435`). I added a session read before adoption on the `Committed` path (`:2366`), and
  separately on the entry-read path (`:2383`). All 94 tests in the two files stayed green each time. The
  brief asked only for the slot-read path and the moved-session path, so this meets the criterion. But the
  comment's claim about the ordinary `Committed` path rests on reading the code, not on a test.
- **E′4 does not prove that the commented branch ran** (`stage.rs:2419-2439`). With that whole branch
  disabled, E′4 still passes, because the `moved_on` at `:2443` gives the same refusal. The branch itself
  is covered: two older tests fail without it (`multipart_upload_part_stage.rs:3888`, `:3980`). So E′4
  pins the outcome, not the route.
- **Cosmetic:** `stage.rs:1491` is a 115-column doc line left unwrapped by the edit. `cargo fmt` does not
  catch it, and I found no written line-length rule in `AGENTS.md` or `CONTRIBUTING.md`.

## Gate evidence

- `C5-mutants` is `pending` in `check-gates.json`, so no whole-diff mutation sweep backs this round. The
  five hand mutations above cover the adoption logic. I did not mutate the new check separately, because
  the red leg already removes it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/stage.rs:1500`: The new claim that “nothing looks after the last chunk” is too strong. When the body length is an exact multiple of `chunk_size`, `run` stages the final full chunk at `crates/core/src/multipart/stage.rs:2142`, then awaits EOF through `renewing` at `crates/core/src/multipart/stage.rs:2115`. If EOF remains pending until renewal is due, that renewal can observe an Abort and return `NoSuchUpload` after all fragments have been written. Say that there is no unconditional final session check, while renewals can still observe the session until staging returns.

No introduced runtime correctness defects or material reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; did not rerun builds. The evidence records passing CI, both abort tests, and the zero-bound tests failing before the fix and passing afterward.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata/leases and staged fragments; boundaries: admitted caller → metadata/D-server storage, and the custodian cleanup handoff (§14.1–§14.2).

No security findings. The diff strengthens request validation and has no adverse security effect identified.

- `crates/core/src/multipart/stage.rs:329`: rejects a zero chunk bound before either entry point performs storage operations or consumes the body. The regressions at `crates/core/tests/multipart_stage_zero_chunk_bound.rs:282` and `crates/core/tests/multipart_stage_zero_chunk_bound.rs:296` assert the typed refusal and absence of effects; the bound-of-one control remains valid. This supports the fail-closed posture in §14.5 Write-path DoS / resource exhaustion.
- `crates/core/src/multipart/stage.rs:1495` and `crates/core/src/multipart/stage.rs:2430`: the abort wording describes existing behavior without relaxing the intent's session fence or changing reclamation. Tests at `crates/core/tests/multipart_upload_part_stage.rs:4185` and `crates/core/tests/multipart_upload_part_stage.rs:4208` pin both observation paths, check durable owned-entry evidence, and require no fragment writes when the abort is observed. No mitigation regression or missing abuse-case test introduced by this diff was found against §14.5 Torn write / half-commit observable, §14.5 Premature GC, and §14.6–§14.7. No threat-model update is needed for these changes.

Reading-only review against the target's threat model, SECURITY.md, and relevant ADRs. Frozen C4-ci and C4-verify logs confirm the new tests passed and the zero-bound refusals failed before the fix. No build or test suite was run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The patched \`stage\_part\` doc says "nothing looks after the last chunk", but when the body length is an exact multiple of \`chunk\_size\` a renewal while awaiting EOF can still observe an Abort and return \`NoSuchUpload\` after all fragments are written. | crates/core/src/multipart/stage.rs:1500 | advisory code-review |
| IMPL | P3 | The \`stage\_part\` doc names \`WriteEffectUnknown\` as the only exception to \`NoSuchUpload\` on an observed move, but a store fault on the entry re-read after the session read answers \`InDoubt\` instead. | crates/core/src/multipart/stage.rs:1495-1498 | advisory adversary |
| IMPL | P3 | The comment's claim that the \`Committed\` and entry-read paths adopt without a session read has no test: adding a session read on either path keeps all 94 tests green. | crates/core/src/multipart/stage.rs:2433-2435 | advisory adversary |
| IMPL | P3 | E′4 pins the \`NoSuchUpload\` outcome but not the commented branch: with that branch disabled, the later \`moved\_on\` gives the same refusal. | crates/core/tests/multipart\_upload\_part\_stage.rs:4208 | advisory adversary |
| IMPL | P3 | The edit left a 115-column doc line unwrapped. | crates/core/src/multipart/stage.rs:1491 | advisory adversary |
| HUMAN | P3 | Confirm the prior-art search by path: the review target had one synthetic commit, no remote and no search records, so merged history and closed or rejected work could not be checked independently. | brief.md:61 | reviewer T5 Judgment |

Proposed follow-up issues (IMPL P3):

* stage\_part doc: mention that a store fault leaving an intent or renewal in doubt overrides the NoSuchUpload refusal
* Pin adopt-without-session-read on the Committed and entry-read paths with tests
* Make E′4 distinguish the reconciliation-branch refusal from the later moved\_on refusal
* Wrap the long doc line in stage\_part rustdoc

Notes: Both parts of the criterion are shown met. \(a\) Zero \`max\_part\_chunks\` is refused by both entry points: red without the fix, green with it, independently reproduced. \(b\) Both new abort-schedule tests pass and check the entry is durable, and the frozen \`cargo xtask ci\` gate is green. The one rebuild-worthy item is the doc overclaim at stage.rs:1500, a one-sentence fix; the store-fault exception at :1495-1498 could go into the same edit. The two \[human\] §6 rows about brief scope \(the \`stage\_part\` rustdoc and the hook ordering\) are plan-review findings already resolved by the 2026-12-28 brief revision, and the patch implements both. I did not list them, but the human should tick them as resolved. The reviewer's independent full CI replay failed only because its snapshot lacked the advisory-db gitlink; the frozen gate log shows that pin resolved and CI green. C5 mutants are pending for the settled round. Builder scratch files remain in $PDCA\_SCRATCH.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm the affected-path search of merged history and closed/rejected work — the brief asserts it, but the supplied target has one synthetic commit, no remote, and no search records, so superseded or previously rejected work cannot be independently excluded (`brief.md:61`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:6`).
- [ ] Validation — fitness-to-purpose — Accept the demonstrated caller contract as fulfilling #974 — zero capacity fails before effects, while an unobserved Abort may still yield `Staged` with durable reclamation evidence; passing tests cannot decide suitability (`target/crates/core/tests/multipart_stage_zero_chunk_bound.rs:282`, `target/crates/core/src/multipart/stage.rs:1495`).
- [ ] `crates/core/src/multipart/stage.rs:1500`: The new claim that “nothing looks after the last chunk” is too strong. When the body length is an exact multiple of `chunk_size`, `run` stages the final full chunk at `crates/core/src/multipart/stage.rs:2142`, then awaits EOF through `renewing` at `crates/core/src/multipart/stage.rs:2115`. If EOF remains pending until renewal is due, that renewal can observe an Abort and return `NoSuchUpload` after all fragments have been written. Say that there is no unconditional final session check, while renewals can still observe the session until staging returns.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The documentation-only fix omits the public contract that contradicts the retained behavior.** `brief.md:9-13` identifies the internal comment at `stage.rs:2417`, and `brief.md:31-38` scopes the correction to the adopt rule. But `crates/core/src/multipart/stage.rs:1489-1492` publicly promises that a session leaving `Open` while staging is answered `NoSuchUpload` (with an unsettled-write exception). The brief's intended `Staged`-after-Abort result (`brief.md:19-21`) contradicts that promise too. The internal comment is already inside the branch that calls `moved_on` before adopting (`stage.rs:2419`); correcting only it leaves the caller-facing contract false. Explicitly include the `stage_part` rustdoc in scope and require it to distinguish an observed session transition from an Abort not observed before staging finishes.
- [ ] **Criterion (b) does not specify the ordering that determines its expected result.** `brief.md:19-21` says an Abort landing “right after the entry or slot read” ends `Staged`. With the thread's `[ReleaseHeld, Abort]` actions, those hook locations produce opposite results: after the entry read, the slot read can observe the landed batch and adopt (`crates/core/src/multipart/stage.rs:2380-2394`); after the slot read, its saved answer still predates the landing, so reconciliation observes Abort and refuses (`stage.rs:2403-2419`, `stage.rs:1841`). The test wrapper reads before firing its hook (`crates/core/tests/multipart_upload_part_stage.rs:808-813`). Revise the criterion to state the held-batch release point as well as the Abort point: release-then-Abort after the first entry read for `Staged`, versus after the reconciliation slot read for `NoSuchUpload`. Require the held entry to be durable in both cases; otherwise the refusal test can merely repeat the already-covered never-landed intent at `multipart_upload_part_stage.rs:4123-4138`.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/multipart/stage.rs:1500`: The new claim that “nothing looks after the last chunk” is too strong. When the body length is an exact multiple of `chunk_size`, `run` stages the final full chunk at `crates/core/src/multipart/stage.rs:2142`, then awaits EOF through `renewing` at `crates/core/src/multipart/stage.rs:2115`. If EOF remains pending until renewal is due, that renewal can observe an Abort and return `NoSuchUpload` after all fragments have been written. Say that there is no unconditional final session check, while renewals can still observe the session until staging returns.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
