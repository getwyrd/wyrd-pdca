# Result — issue 975 / post-deadline-publication-owner

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: proposal 0016 claims a property the landed code does not give, and credits the
  wrong mechanism for the one it does give. It says a fragment write authorized before a fence
  "can **not** land arbitrarily late" because `W_write` is an end-to-end deadline enforced at
  both ends (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1546-1576`; the knob
  row `:1480`; the clock-table rows `:2518-2519`; X49 `:2589`; X100 `:2639`), so
  `G_orphan > W_write + δ_clock` keeps every straggler evidenced. The storage contract that
  landed with #932 says otherwise: both ends judge the deadline *before* publishing, but the
  publishing step (a `rename`, an object `PUT`) can straddle it with no bound the store
  controls, and the store then answers `WriteEffect::Unknown` and leaves the bytes
  (`crates/traits/src/lib.rs:1128-1141`, rationale `:872-892`; `crates/chunkstore-fs/src/lib.rs:367`,
  `:403`). So `W_write` bounds **acceptance, not effect** (GC already says so,
  `crates/custodian/src/gc.rs:287-299`). What actually keeps a late multipart-part fragment
  evidenced today is that GC **never sweeps** a structured, event-carrying mark on the deadline
  (`event-may-await-write`, `gc.rs:1084-1087`, pinned by
  `crates/custodian/tests/gc_mark_sweep.rs` B(viii), `:1200-1210`), and the reaper's owned-staging
  walk writes exactly such marks over the full planned placement. Two residuals follow, and 0016
  names neither: (1) those marks are kept forever over positions where no fragment ever lands
  (an aborted upload's unwritten positions), so the `orphan:` ledger grows without bound; (2) a
  late fragment that lands, after the reaper's chunk-id listing, at a position the owned entry
  does not name is unmarked and kept forever. That happens when the entry's value will not decode
  (no position is known in advance; `crates/custodian/tests/multipart_session_terminal.rs`, E3,
  `:1757-1775`, "the stated residual") **and** when it decodes but its placement is damaged where
  the write went (`crates/custodian/src/retirement.rs:184-188`). The walk marks the positions the
  entry names plus the other fragments of its chunk the fleet listings find at that moment
  (`crates/custodian/src/retirement/sessions.rs:765-785`); a write to any other position after
  that listing escapes both. Both residuals are storage leaks, never data loss.
- Success criterion: (1) Proposal 0016 (`status: draft`, so editable) is made consistent at
  **every** site that makes the deadline claim or its corollaries:
  - the late-fragment argument (`:1546-1576`), the `W_write` knob row (`:1480`), the clock-table
    rows (`:2518-2519`), X49 (`:2589`), X100 (`:2639`);
  - the late-fragment row of the required-observables table (`:1776`), whose assertion (b) — the
    fragment write is `W_write`-bounded so it cannot land at or after its position's grace — is
    rewritten to the observable the code gives (the late fragment lands on an `orphan:`-covered
    position, which GC keeps because the mark carries an event);
  - the file-change list's late-fragment bound (`:2712-2719`: "bounded by the fail-closed
    `W_write` write deadline … so no straggler lands unevidenced");
  - the fragment-less mark sweep (`:1368-1390`) and X87 (`:2626`), which say GC deletes a
    fragment-less mark once it is older than the late-write deadline: qualified to what `gc.rs`
    does — it sweeps such a mark only when no write can still land under it, and keeps every
    structured, event-carrying, non-`reclaiming` mark (`event-may-await-write`, `gc.rs:1084-1087`,
    reasoning at `:287-299`), which is why the reaper's teardown marks over never-written
    positions stay (residual 1).
  At those sites 0016 states that the fragment-write deadline bounds *acceptance* at both ends,
  not when the bytes land; that a late landing at a marked position stays evidenced because the
  reaper's event-carrying marks are never swept on the deadline (citing `gc.rs` and B(viii)); the
  two residuals above, each called a leak, never a loss, with residual (2) covering both the
  undecodable entry and the damaged-but-decodable placement; and getwyrd/wyrd#1225 as the owner
  that closes them. **Acceptance check:** after the edit, no sentence of 0016 says or implies that
  a fragment cannot land arbitrarily late, cannot land at or after its grace, or is bounded in
  *effect* by `W_write`; and none says an event-carrying fragment-less mark is deleted on the
  deadline. Do greps 0016 for `arbitrarily late`, `cannot land`, `can not land`, `W_write`,
  `straggler`, `fragment-less` and `late-write deadline`, reads every hit, and lists in
  `build-notes.md` each hit with "fixed" or "true as written, because …". (2) The architecture risk register
  (`docs/design/architecture/10-quality-risks-glossary.md` §11, table at `:36`) gains one row for
  this gap naming #1225. (3) A new test leg in `crates/custodian/tests/multipart_session_terminal.rs`
  passes: an aborted session's owned entry is retired by the reaper walk (the E2 setup,
  `retire_by_chunk_id`, `:1677`), then GC runs several passes with the clock advanced far past
  `LATE_WRITE_DEADLINE_MILLIS + G_orphan` (as E3 advances it, `:1766-1769`), and only **then** a
  fragment lands at a position the entry named. It finds the walk's mark — read back through the
  rig — and is gone after the grace, while the committed object's fragments on the same servers
  are kept. This is the late landing 0016 now describes, at a delay no `W_write` bound covers. It
  pins the covered case only (a named position); the uncovered case is residual (2), already
  pinned for the undecodable entry by E3, and the new leg's doc comment says so rather than
  claiming more.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: edit proposal 0016 at every site the criterion lists (and any further hit the
  acceptance grep turns up that makes the same claim) so the late-fragment argument is true of
  the landed code; add the risk-register row; add the one test leg. Keep 0016's own
  voice and structure (the X-row tables stay tables; add a note to X49 and X100 rather than
  deleting their history). / out of scope: any production change — GC, the reaper, the storage
  servers and the `ChunkStore` contract stay as they are; implementing or designing #1225's
  reclaim-by-deadline (it needs its own design note); the ledger-growth bound itself; #1122's
  0016 edits; #825 and #1100 (other writers' late-landing gaps, already owned).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass —                as its own file to earn the full red->green.
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage n/a — no production Rust lines changed
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_975/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.37s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #975: correct proposal 0016's late-publication guarantees, record the storage leaks owned by #1225, and pin reclamation of a fragment landing late at a marked position.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The agreed Alpha outcome is documentation plus coverage of existing behavior, with both storage leaks explicitly deferred to #1225; success and exclusions are concrete (`brief.md:38`, `brief.md:95`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing reproduced the unconditional cannot-land-late claim, contradicted by the unchanged publication contract; a pre-fix runtime failure is not expected for this coverage-only slice (`pdca-reviewer-975-evidence/stash-reproduction.log:4`, `crates/traits/src/lib.rs:1128`, `brief.md:109`). |
| C3 Change | PASS | The requested deadline sites now distinguish acceptance from effect, both residuals have an owner, and the risk register records their operational impact; the diff contains only the two documents and the requested test (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1574`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1606`, `docs/design/architecture/10-quality-risks-glossary.md:45`). |
| C4 Verification (red→green) | PASS | Independent retention-arm negation fails and restoration passes all 66 focused tests; the frozen full gate is green, while the independent full-gate run has the disposable-target caveat below (`pdca-reviewer-975-evidence/negation.log:9`, `pdca-reviewer-975-evidence/restored.log:30`, `pdca-reviewer-975-evidence/restored.log:81`, `gate-logs/C4-ci.log:5776`). |
| C5 Causal adequacy | PASS | Removing the actual retention cause destroys the expected mark; the new test detects that failure and claims only named-position coverage. No capability probe or production symptom guard is added (`crates/custodian/src/gc.rs:1044`, `crates/custodian/tests/multipart_session_terminal.rs:1787`, `pdca-reviewer-975-evidence/negation.log:9`). |
| T1 Structure | PASS | Coverage uses the existing retirement and GC rig without introducing a production seam, dependency, or alternative implementation (`crates/custodian/tests/multipart_session_terminal.rs:1796`, `crates/custodian/tests/multipart_session_terminal.rs:947`). |
| T2 Shape | PASS | The proposal is editable draft material, the historical X49/X100 entries retain explicit corrections, and formatting, spelling, and documentation checks pass (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:4`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2626`, `pdca-reviewer-975-evidence/ci.log:4`). |
| T3 Runtime | PASS | The exercised case preserves the marks beyond repeated deadline/grace advances, then removes the late fragment while retaining committed controls; the lifecycle uses the rig's single clock (`crates/custodian/tests/multipart_session_terminal.rs:1806`, `crates/custodian/tests/multipart_session_terminal.rs:1823`, `crates/custodian/tests/multipart_session_terminal.rs:968`). |
| T4 Contribution | PASS | Prior art was independently checked by all three affected paths in merged history and closed work; none of the 26 closed, unmerged PRs touches those paths. Contribution-artifact auditing is N/A until publish (`pdca-reviewer-975-evidence/prior-art.log:4`, `pdca-reviewer-975-evidence/prior-art.log:66`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The patch honors the decided scope: it neither promises bounded leak recovery nor implements #1225, and its in-process regression requires no external deployment dependency (`brief.md:95`, `brief.md:106`, `crates/custodian/tests/multipart_session_terminal.rs:1787`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that truthful documentation and named-position regression coverage suffice for Alpha sign-off — unbounded retained marks and unmarked late fragments remain storage leaks owned by #1225 (`docs/design/architecture/10-quality-risks-glossary.md:45`, `crates/custodian/tests/multipart_session_terminal.rs:1787`). |

No substantive patch defect was found. The evidence supports the agreed documentation-and-regression outcome; it does not establish that the deferred leaks are fixed. Repository-source citations above are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory.

- **The causal red and restored green were reproduced.** Removing only the `event-may-await-write` arm produced exit 101 at the new test's initial mark read, line 1802. The shared setup already runs post-grace GC, so the mutant fails there, before the three additional passes or late-fragment insertion; those later mutant outcomes were not observed. Restoring the source passed 21 `gc_mark_sweep` tests and 45 `multipart_session_terminal` tests. Stash/pop separately reproduced the documentation contradiction and restored the supplied diff byte-for-byte; the exact new test passed again (`pdca-reviewer-975-evidence/negation.log:9`, `pdca-reviewer-975-evidence/restored.log:30`, `pdca-reviewer-975-evidence/restored.log:81`, `pdca-reviewer-975-evidence/stash-reproduction.log:17`).
- **The independent full CI failure is a target-copy limitation.** `cargo xtask ci` exited 1 because `.github/advisory-db` is absent from both this disposable Git index and its base tree. That causes the unchanged advisory-index test and dependency-pin step to fail; the patch changes neither. Formatting, Clippy, build, docs rendering, conformance, and the subsequent simulation checks ran successfully. This rerun is not claimed as a full green (`pdca-reviewer-975-evidence/ci.log:4513`, `pdca-reviewer-975-evidence/ci.log:5197`, `pdca-reviewer-975-evidence/target-caveat.log:2`). The frozen original-worktree log does show the pinned RustSec fetch, dependency audits, and final successful CI result, so the dependency audit was exercised there (`gate-logs/C4-ci.log:5062`, `gate-logs/C4-ci.log:5086`, `gate-logs/C4-ci.log:5776`).
- **The documentation and scope checks are supported.** I read every hit for the brief's deadline/straggler/fragment-less search terms, including the explicitly superseded historical claims. The current retention branch is at `crates/custodian/src/gc.rs:1044`; several numeric references in the draft still reflect older locations, so review grounding used the named mechanism and B(viii) at `crates/custodian/tests/gc_mark_sweep.rs:1201`. The missing-position residual matches `crates/custodian/src/retirement.rs:184`. Prior-art queries returned 7, 10, and 14 merged-history commits for the respective changed paths, and inspecting every closed, unmerged PR's changed-file list found no overlap (`pdca-reviewer-975-evidence/prior-art.log:4`, `pdca-reviewer-975-evidence/prior-art.log:66`).

Remaining gate dispositions:

- **C4-verify: PASS, green-only in the frozen log.** It does not establish a pre-fix runtime red; the independent negation above supplies the causal check (`gate-logs/C4-verify.log:208`).
- **C4-diff-cov: N/A.** No production Rust lines changed (`gate-logs/C4-diff-cov.log:12`).
- **C5-mutants: N/A for this production-free diff.** The configured run is pending the settled round, not an observed passing scan; the explicit retention-arm mutation was independently exercised (`check-gates.json:69`).
- **T4-batch-review: PASS from frozen evidence.** The log records three completed passes with no findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution: N/A.** The publish artifacts are absent by design; the substantive check must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv: PASS from frozen evidence.** Both feature-enabled Clippy commands completed successfully; these were not independently rerun (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 975 (post-deadline-publication-owner)

The test pin holds up: I re-ran it and it goes red when I remove the keep rule. The weak points are in the docs: 0016's new text overstates what GC keeps, and many of its new `path:line` citations point at the wrong lines. All findings below are wording or citation fixes. None needs a production change.

## Re-run of the evidence

- I copied `$PDCA_TARGET` to scratch and ran `cargo test -p wyrd-custodian --test multipart_session_terminal -- e2_ e3_`. All 3 legs passed. Then I deleted the `event-may-await-write` arm (`crates/custodian/src/gc.rs:1044-1047`) and ran again: the new leg failed and E2/E3 still passed. So the red is real. The leg runs the production `reconcile_step` GC and the production reaper walk. The late landing is a direct fleet insert, the same stand-in E2's `Late` wrapper uses.
- The `C4-verify` row in `check-gates.json` is labelled "red pre-fix, green post-fix" and marked `pass`, but its log (`gate-logs/C4-verify.log`) says "PASS (green-only)". It is not red→green evidence. My negation run above supplies the red; the brief expected this (posture (a)).

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/tests/multipart_session_terminal.rs:1790-1791`: the doc comment says that under the negation "the mark is swept during the long passes and the first assertion fails". That is not what happens. With the arm removed, the leg panics at `:1802` (`"the walk marked FragmentId { chunk: 24007, index: 3 } on 3"`), before any long pass runs. The cause: `retire_by_chunk_id` already calls `reclaim_past_grace` (`:976-985`), which advances the clock 60_001 ms, and that is past `LATE_WRITE_DEADLINE_MILLIS` = 41_000 (`gc.rs:215,231,244`). So the three "past every deadline" passes (`:1806-1809`) are not what turns the leg red; it fails the same way without them. The pin is still valid. Fix the comment so it says the mark is already swept during the setup's grace pass and the capture at `:1802` fails.

- NEEDS-HUMAN [impl] — The new citations do not match this base. Twelve added lines cite `gc.rs:1084-1087` as the `event-may-await-write` keep (0016:1402, 1497, 1597, 1813, 2555, 2556, 2626, 2663, 2667, 2676, 2738, 2757). On this tree, those lines are `commit_sweep`'s doc comment; the arm is `gc.rs:1044-1047`. `gc.rs:1060-1088` (0016:1405, "past the deadline it sweeps only…") points at the end of the loop and that same doc comment; the arms are `gc.rs:1020-1050`. The rewritten sentence at 0016:1591 again places the inclusive-`≥` grace check at `gc.rs:171-176`, but that range is a batch-size doc comment; the check is `gc.rs:767-771`. The rewritten 0016:1578 and 0016:2754 cite `AGENTS.md:181-183` for *await discipline*, but that range is *grammar strictness*; await discipline is `AGENTS.md:196`. The brief said "re-locate them on your base", and the whole point of #975 is that claims must be sourced.

- NEEDS-HUMAN [impl] — 0016:1397 (and the inline note at 0016:1373-1374) says "As landed, the sweep deletes a fragment-less mark **only when no write can still land under it**". `gc.rs` says the opposite for one class. A retirement drain's mark is swept once its `retire:bytes:` obligation is gone, even though "a write that may still be unsettled there is a compensated attempt's … or such an in-place repair's", and "a publication that straddles its deadline by longer lands after the sweep and leaves its fragment unmarked" (`gc.rs:975-988`). Legacy marks have a similar documented exception (#1100, `gc.rs:276-285`). This repeats the defect class #975 exists to remove: a design claim the code does not give. (The brief's own criterion text used this phrase, so the builder copied it.) Reword to what `gc.rs` does: the sweep keeps marks whose writer may still be publishing and has not settled, and sweeps a drained retirement's mark accepting that a straddling write lands unmarked — kept, never lost.

- NEEDS-HUMAN [impl] — "GC keeps **every** structured, event-carrying, non-`reclaiming` mark however old" (0016:1401-1402, 0016:1596) and "never sweeps an event-carrying mark on the deadline" (the knob row at 0016:1497, the risk row at `docs/design/architecture/10-quality-risks-glossary.md:45`, the test doc at `multipart_session_terminal.rs:1785`) are false as written. A retirement drain's mark is structured, non-`reclaiming`, and carries an event (its retire token). `gc.rs:1037-1043` sweeps it once its obligation is gone, and that arm runs before the event arm. 0016:1401 and 0016:1404 contradict each other within three lines. The class actually kept is "an event that is not a retirement token" — the owned walk's `<upload-id>:<epoch>` or a repoint nonce (`crates/core/src/metadata/orphan.rs:124-126`). The late-fragment argument still holds, because the owned walk's event is never a token, but each sentence should name the right class.

- NEEDS-HUMAN [impl] — The headline invariants still claim the property the patch now says is missing. 0016:1803-1804 (decision 5's "Invariant preserved. (2) — the residue of a failed in-flight part is garbage-with-a-sound-reclamation-path within `W_session`") sits directly above the failure-table row the patch rewrote (0016:1813). Residual (2), a late fragment with no mark and no record, kept forever, has no reclamation path. Residual (1), marks kept forever, is not bounded by `W_session`. The same applies to 0016:870-873 (every durable byte classifiable, "fourth category … closed") and 0016:2287-2289 ("no residency is unbounded"). These lines are not hits for the brief's grep, but they say what the brief's invariant forbids: a stated property with no mechanism behind it. Each needs a one-clause exception naming the #975 residuals and #1225.

- Minor, not a sign-off item: 0016:1565 says "Two properties make this hold. The second is the marks' *retention*", but three bullets follow (coverage, the `W_write` bullet, retention). As listed, the "second" is the `W_write` bullet, which the text then says is *not* what keeps the straggler evidenced.

## Attacks that did not land

- **Tautology or over-broad assertions:** `found.event().is_some()` (`:1821`) is loose on its own. But the byte-identical check (`:1810-1817`) compares against marks that `retire_by_chunk_id` already checked carry the walk's event (`assert_marked`, `:1724`), so together they are tight. `assert_kept(&committed)` recomputes the committed positions instead of reusing the rig's, but a wrong position would fail (`fleet.holds` false), not pass silently.
- **Other ways to break it:** if the owned walk's event were misparsed as a retire token, or if the walk skipped the never-written named positions 3 and 4, the leg would fail (swept mark, or a panic at `:1802`). A sweep with a time limit longer than about 363 s would still pass, but no finite test can pin "kept forever". That is a limit of testing, not a defect.
- **Scope and gates:** the patch has no production change (`C4-diff-cov`: n/a), and `C4-ci` ran the new leg green (`gate-logs/C4-ci.log:2153`). The risk-register row matches the §11 table's three columns and names #1225.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1397`: The new claim that GC sweeps a fragment-less mark **only when no write can still land under it** overstates the implementation. Retirement-token marks are structured, event-carrying, non-`reclaiming` marks too, but `crates/custodian/src/gc.rs:1037` sweeps them after their obligation disappears. The source explicitly permits a compensated attempt's or in-place repair's publication to land after that sweep and remain unmarked (`crates/custodian/src/gc.rs:983`); B(ix) pins the retirement-mark exception (`crates/custodian/tests/gc_mark_sweep.rs:1264`). Listing that exception at line 1405 does not reconcile the blanket guarantee or the adjacent “every structured” retention claim. Qualify these new statements, including their repetitions in X87 and the file-change list, to distinguish the owned-walk marks retained indefinitely from drained retirement marks whose removal still admits a late-landing leak. This requires a documentation correction, not a production change to the deferred paths.

No correctness or material reuse/simplification/efficiency findings in the added regression test. Frozen C4-ci evidence explicitly records the new test passing; C4-verify is green-only. No tests were rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and multipart/orphan metadata; boundaries: D servers, custodian (L4), and zonal metadata/coordination (L4/L5), touched through documentation and tests only.

No security findings. The diff has no production security effect and weakens no defence identified in the target threat model.

- `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1574` distinguishes write acceptance from publication and identifies retained orphan marks as the protection for late arrivals. `docs/design/architecture/10-quality-risks-glossary.md:45` records the existing storage leaks and their owner, #1225. These changes do not relax GC, fencing, deadline enforcement, or admission controls (§14.5 Premature GC; Clock skew; Write-path DoS / resource exhaustion). The deferred leaks are not new findings against this diff.
- `crates/custodian/tests/multipart_session_terminal.rs:1793` adds coverage using the existing manual-clock rig: marks remain byte-identical after repeated GC passes beyond the deadline and grace, a subsequently arriving fragment is reclaimed, and committed fragments remain. Existing assertions are preserved, including `crates/custodian/tests/gc_mark_sweep.rs:1210` for event-mark retention (§14.6 abuse-case tests; §14.7 Premature GC). No missing abuse-case test was identified for the change.

Reading-only review. Frozen `gate-logs/C4-ci.log` records the new test passing; `C4-verify` reports green-only verification. No build or test suite was run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm that truthful documentation and named-position regression coverage suffice for Alpha sign-off — unbounded retained marks and unmarked late fragments remain storage leaks owned by #1225 (`docs/design/architecture/10-quality-risks-glossary.md:45`, `crates/custodian/tests/multipart_session_terminal.rs:1787`).
- [ ] `crates/custodian/tests/multipart_session_terminal.rs:1790-1791`: the doc comment says that under the negation "the mark is swept during the long passes and the first assertion fails". That is not what happens. With the arm removed, the leg panics at `:1802` (`"the walk marked FragmentId { chunk: 24007, index: 3 } on 3"`), before any long pass runs. The cause: `retire_by_chunk_id` already calls `reclaim_past_grace` (`:976-985`), which advances the clock 60_001 ms, and that is past `LATE_WRITE_DEADLINE_MILLIS` = 41_000 (`gc.rs:215,231,244`). So the three "past every deadline" passes (`:1806-1809`) are not what turns the leg red; it fails the same way without them. The pin is still valid. Fix the comment so it says the mark is already swept during the setup's grace pass and the capture at `:1802` fails.
- [ ] The new citations do not match this base. Twelve added lines cite `gc.rs:1084-1087` as the `event-may-await-write` keep (0016:1402, 1497, 1597, 1813, 2555, 2556, 2626, 2663, 2667, 2676, 2738, 2757). On this tree, those lines are `commit_sweep`'s doc comment; the arm is `gc.rs:1044-1047`. `gc.rs:1060-1088` (0016:1405, "past the deadline it sweeps only…") points at the end of the loop and that same doc comment; the arms are `gc.rs:1020-1050`. The rewritten sentence at 0016:1591 again places the inclusive-`≥` grace check at `gc.rs:171-176`, but that range is a batch-size doc comment; the check is `gc.rs:767-771`. The rewritten 0016:1578 and 0016:2754 cite `AGENTS.md:181-183` for *await discipline*, but that range is *grammar strictness*; await discipline is `AGENTS.md:196`. The brief said "re-locate them on your base", and the whole point of #975 is that claims must be sourced.
- [ ] 0016:1397 (and the inline note at 0016:1373-1374) says "As landed, the sweep deletes a fragment-less mark **only when no write can still land under it**". `gc.rs` says the opposite for one class. A retirement drain's mark is swept once its `retire:bytes:` obligation is gone, even though "a write that may still be unsettled there is a compensated attempt's … or such an in-place repair's", and "a publication that straddles its deadline by longer lands after the sweep and leaves its fragment unmarked" (`gc.rs:975-988`). Legacy marks have a similar documented exception (#1100, `gc.rs:276-285`). This repeats the defect class #975 exists to remove: a design claim the code does not give. (The brief's own criterion text used this phrase, so the builder copied it.) Reword to what `gc.rs` does: the sweep keeps marks whose writer may still be publishing and has not settled, and sweeps a drained retirement's mark accepting that a straddling write lands unmarked — kept, never lost.
- [ ] "GC keeps **every** structured, event-carrying, non-`reclaiming` mark however old" (0016:1401-1402, 0016:1596) and "never sweeps an event-carrying mark on the deadline" (the knob row at 0016:1497, the risk row at `docs/design/architecture/10-quality-risks-glossary.md:45`, the test doc at `multipart_session_terminal.rs:1785`) are false as written. A retirement drain's mark is structured, non-`reclaiming`, and carries an event (its retire token). `gc.rs:1037-1043` sweeps it once its obligation is gone, and that arm runs before the event arm. 0016:1401 and 0016:1404 contradict each other within three lines. The class actually kept is "an event that is not a retirement token" — the owned walk's `<upload-id>:<epoch>` or a repoint nonce (`crates/core/src/metadata/orphan.rs:124-126`). The late-fragment argument still holds, because the owned walk's event is never a token, but each sentence should name the right class.
- [ ] The headline invariants still claim the property the patch now says is missing. 0016:1803-1804 (decision 5's "Invariant preserved. (2) — the residue of a failed in-flight part is garbage-with-a-sound-reclamation-path within `W_session`") sits directly above the failure-table row the patch rewrote (0016:1813). Residual (2), a late fragment with no mark and no record, kept forever, has no reclamation path. Residual (1), marks kept forever, is not bounded by `W_session`. The same applies to 0016:870-873 (every durable byte classifiable, "fourth category … closed") and 0016:2287-2289 ("no residency is unbounded"). These lines are not hits for the brief's grep, but they say what the brief's invariant forbids: a stated property with no mechanism behind it. Each needs a one-clause exception naming the #975 residuals and #1225.
- [ ] `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1397`: The new claim that GC sweeps a fragment-less mark **only when no write can still land under it** overstates the implementation. Retirement-token marks are structured, event-carrying, non-`reclaiming` marks too, but `crates/custodian/src/gc.rs:1037` sweeps them after their obligation disappears. The source explicitly permits a compensated attempt's or in-place repair's publication to land after that sweep and remain unmarked (`crates/custodian/src/gc.rs:983`); B(ix) pins the retirement-mark exception (`crates/custodian/tests/gc_mark_sweep.rs:1264`). Listing that exception at line 1405 does not reconcile the blanket guarantee or the adjacent “every structured” retention claim. Qualify these new statements, including their repetitions in X87 and the file-change list, to distinguish the owned-walk marks retained indefinitely from drained retirement marks whose removal still admits a late-landing leak. This requires a documentation correction, not a production change to the deferred paths.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] Residual (2) excludes a supported failure case. `brief.md:30-32` limits the unmarked late-fragment leak to an owned entry that will not decode, and `brief.md:37-38` requires documenting only those stated residuals. The target explicitly includes a write landing after the listing where the entry's “value [is] undecodable, or its placement damaged where the write went” (`crates/custodian/src/retirement.rs:185-188`). The implementation covers named positions and additional positions found by the listing (`crates/custodian/src/retirement/sessions.rs:765-785`); a later write to an omitted position escapes both even when the entry decodes. Broaden residual (2) to include damaged but decodable placement, and qualify the claimed coverage accordingly. The proposed E2-based test deliberately lands at a named position and cannot establish coverage of this omitted case.
- [ ] The enumerated edit scope leaves the repaired argument contradicted elsewhere in the same proposal. `brief.md:33-39` requires eliminating the bounded-landing claim, but `brief.md:67-69` restricts edits to the listed sites. Unlisted `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1776` still requires asserting that a fragment “cannot land at or after its position's grace elapses”; `:2715-2718` repeats that deadline-based guarantee. Separately, `:1371-1390` and X87 at `:2626` promise deadline-based deletion of fragment-less planned-placement marks, contradicting the retained-event mechanism at `crates/custodian/src/gc.rs:1084-1087` and the brief's permanent-ledger-leak account. Expand the brief's documentation scope and acceptance check to reconcile these claims too; otherwise its new late-landing test contradicts the proposal's own required observable, and its “every claim” invariant (`brief.md:55-58`) remains unmet.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/custodian/tests/multipart_session_terminal.rs:1790-1791`: the doc comment says that under the negation "the mark is swept during the long passes and the first assertion fails". That is not what happens. With the arm removed, the leg panics at `:1802` (`"the walk marked FragmentId { chunk: 24007, index: 3 } on 3"`), before any long pass runs. The cause: `retire_by_chunk_id` already calls `reclaim_past_grace` (`:976-985`), which advances the clock 60_001 ms, and that is past `LATE_WRITE_DEADLINE_MILLIS` = 41_000 (`gc.rs:215,231,244`). So the three "past every deadline" passes (`:1806-1809`) are not what turns the leg red; it fails the same way without them. The pin is still valid. Fix the comment so it says the mark is already swept during the setup's grace pass and the capture at `:1802` fails.; The new citations do not match this base. Twelve added lines cite `gc.rs:1084-1087` as the `event-may-await-write` keep (0016:1402, 1497, 1597, 1813, 2555, 2556, 2626, 2663, 2667, 2676, 2738, 2757). On this tree, those lines are `commit_sweep`'s doc comment; the arm is `gc.rs:1044-1047`. `gc.rs:1060-1088` (0016:1405, "past the deadline it sweeps only…") points at the end of the loop and that same doc comment; the arms are `gc.rs:1020-1050`. The rewritten sentence at 0016:1591 again places the inclusive-`≥` grace check at `gc.rs:171-176`, but that range is a batch-size doc comment; the check is `gc.rs:767-771`. The rewritten 0016:1578 and 0016:2754 cite `AGENTS.md:181-183` for *await discipline*, but that range is *grammar strictness*; await discipline is `AGENTS.md:196`. The brief said "re-locate them on your base", and the whole point of #975 is that claims must be sourced.; 0016:1397 (and the inline note at 0016:1373-1374) says "As landed, the sweep deletes a fragment-less mark **only when no write can still land under it**". `gc.rs` says the opposite for one class. A retirement drain's mark is swept once its `retire:bytes:` obligation is gone, even though "a write that may still be unsettled there is a compensated attempt's … or such an in-place repair's", and "a publication that straddles its deadline by longer lands after the sweep and leaves its fragment unmarked" (`gc.rs:975-988`). Legacy marks have a similar documented exception (#1100, `gc.rs:276-285`). This repeats the defect class #975 exists to remove: a design claim the code does not give. (The brief's own criterion text used this phrase, so the builder copied it.) Reword to what `gc.rs` does: the sweep keeps marks whose writer may still be publishing and has not settled, and sweeps a drained retirement's mark accepting that a straddling write lands unmarked — kept, never lost.; "GC keeps **every** structured, event-carrying, non-`reclaiming` mark however old" (0016:1401-1402, 0016:1596) and "never sweeps an event-carrying mark on the deadline" (the knob row at 0016:1497, the risk row at `docs/design/architecture/10-quality-risks-glossary.md:45`, the test doc at `multipart_session_terminal.rs:1785`) are false as written. A retirement drain's mark is structured, non-`reclaiming`, and carries an event (its retire token). `gc.rs:1037-1043` sweeps it once its obligation is gone, and that arm runs before the event arm. 0016:1401 and 0016:1404 contradict each other within three lines. The class actually kept is "an event that is not a retirement token" — the owned walk's `<upload-id>:<epoch>` or a repoint nonce (`crates/core/src/metadata/orphan.rs:124-126`). The late-fragment argument still holds, because the owned walk's event is never a token, but each sentence should name the right class.; The headline invariants still claim the property the patch now says is missing. 0016:1803-1804 (decision 5's "Invariant preserved. (2) — the residue of a failed in-flight part is garbage-with-a-sound-reclamation-path within `W_session`") sits directly above the failure-table row the patch rewrote (0016:1813). Residual (2), a late fragment with no mark and no record, kept forever, has no reclamation path. Residual (1), marks kept forever, is not bounded by `W_session`. The same applies to 0016:870-873 (every durable byte classifiable, "fourth category … closed") and 0016:2287-2289 ("no residency is unbounded"). These lines are not hits for the brief's grep, but they say what the brief's invariant forbids: a stated property with no mechanism behind it. Each needs a one-clause exception naming the #975 residuals and #1225.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1397`: The new claim that GC sweeps a fragment-less mark **only when no write can still land under it** overstates the implementation. Retirement-token marks are structured, event-carrying, non-`reclaiming` marks too, but `crates/custodian/src/gc.rs:1037` sweeps them after their obligation disappears. The source explicitly permits a compensated attempt's or in-place repair's publication to land after that sweep and remain unmarked (`crates/custodian/src/gc.rs:983`); B(ix) pins the retirement-mark exception (`crates/custodian/tests/gc_mark_sweep.rs:1264`). Listing that exception at line 1405 does not reconcile the blanket guarantee or the adjacent “every structured” retention claim. Qualify these new statements, including their repetitions in X87 and the file-change list, to distinguish the owned-walk marks retained indefinitely from drained retirement marks whose removal still admits a late-landing leak. This requires a documentation correction, not a production change to the deferred paths.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
