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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.39s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No builder-fixable defect found in #975’s documentation correction and regression pin for post-deadline multipart fragments; accepting the remaining Alpha storage leaks requires human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The approved scope is explicit: document existing behavior, pin the covered case, and leave reclamation changes to #1225; no external environment is required (`brief.md:95`, `brief.md:106`). |
| C2 Reproduction (red pre-fix) | N/A | This is coverage of existing behavior, so an ordinary pre-fix test failure is inapplicable; stash/pop confirmed the obsolete bounded-effect claim on the base, and the mutation red is independently demonstrated under C4 (`brief.md:109`, `reviewer-base-comparison.log:12`). |
| C3 Change | PASS | The three-file patch stays within the approved scope; the deadline, mark-class exceptions, residuals, and risk owner agree with the source, including the corrected X96 qualification (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1646`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2773`, `docs/design/architecture/10-quality-risks-glossary.md:45`). |
| C4 Verification (red→green) | PASS | Independent compilation and execution produced the expected mutation failure, restored-test success, and 45/45 surrounding tests; formatting, clippy, spelling, docs lint, and render/link checks also passed (`reviewer-validation.log:11`, `reviewer-validation.log:35`, `reviewer-validation.log:94`, `reviewer-scanners.log:153`). |
| C5 Causal adequacy | PASS | Retaining the owned-walk event explains the covered late landing; removing that arm fails during setup exactly as the revised comment states, and restoring it passes. No capability probe or production guard is introduced (`crates/custodian/src/gc.rs:1044`, `crates/custodian/tests/multipart_session_terminal.rs:1791`, `reviewer-validation.log:11`). |
| T1 Structure | PASS | The regression uses the existing retirement/GC rig and its clock seam without changing production dependencies or interfaces (`crates/custodian/tests/multipart_session_terminal.rs:1799`, `crates/custodian/tests/multipart_session_terminal.rs:968`). |
| T2 Shape | PASS | The draft retains its historical X-table structure with explicit qualifications, and the new assertions compare exact mark bytes and fragment identities; source formatting and rendered links pass (`crates/custodian/tests/multipart_session_terminal.rs:1818`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2727`, `reviewer-scanners.log:6`, `reviewer-scanners.log:23`). |
| T3 Runtime | PASS | The finite clock-advance loop exercises retention beyond both deadlines; the late fragment is reclaimed while committed fragments on the same servers survive (`crates/custodian/tests/multipart_session_terminal.rs:1814`, `crates/custodian/tests/multipart_session_terminal.rs:1827`, `reviewer-validation.log:94`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; their substantive audit is required at publish, so the deferred row is neither verified nor a finding (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Scope and existing tracked deferrals are respected; merged history was checked for all three affected paths, and all 26 closed/unmerged PR file lists contain no overlapping path (`brief.md:95`, `reviewer-prior-art.json:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept documentation plus a covered-case regression as sufficient for Alpha — unbounded orphan marks and unmarked late fragments remain storage leaks until #1225; passing tests cannot decide their operational acceptability (`docs/design/architecture/10-quality-risks-glossary.md:45`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1685`). |

The independent evidence supports the regression’s stated limits. Removing only `event-may-await-write` from the disposable target makes the new test fail at `crates/custodian/tests/multipart_session_terminal.rs:1806`, because the setup’s grace pass already swept the empty position’s mark. Restoring the production file makes it pass; the full `multipart_session_terminal` suite then passes all 45 tests. This is a mutation red, not an ordinary pre-fix failure. Stash/pop separately reproduced the old documentation claim. At completion, the target’s entire diff equals the supplied `patch.diff` byte-for-byte, and no reviewer stash remains (`reviewer-validation.log:2`, `reviewer-validation.log:27`, `reviewer-base-comparison.log:15`).

The citation offset is a confirmed target-state caveat, not a patch defect. The supplied synthetic base represents `01d4403d37760267ee925cf414ad659d19ef55b2`; the comparison to the notes’ explicitly named `6a34d54` shows it is two commits behind, with a net 40 lines added to `gc.rs` (`reviewer-target-state.json:2`). The revision declaration is grounded in `patch.diff:209`. On this supplied target, the retention arm is `crates/custodian/src/gc.rs:1044`, the retirement-token arm is `:1037`, and its late-publication rationale is `:983`. Those named mechanisms support the amended account. Source citations in this report refer to `$PDCA_TARGET`; evidence-file citations refer to the review cwd.

The frozen gates support only the verdicts their output records:

- Full CI completed successfully, including the named new test, workspace checks, dependency checks, and DST; this full orchestration result is from the frozen log, while the independent reruns are recorded above (`gate-logs/C4-ci.log:2161`, `gate-logs/C4-ci.log:5776`).
- The per-fix verifier explicitly reports green-only, not red→green (`gate-logs/C4-verify.log:208`). Diff coverage is N/A because no production Rust line changed (`gate-logs/C4-diff-cov.log:10`). The settled-round mutant row remains pending; no automated mutant result is claimed, and the manual negation supplies the relevant causal evidence.
- The batch review records three clean passes, and the TiKV/server feature checks completed; these are frozen evidence, not additional reviews or feature builds performed by this leaf (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:213`). Contribution checking remains deferred to publish.

The acceptance scan covered every requested search term and the surrounding qualifications, including X49, X87, X88, X91, X96, X100, the clock/knob tables, and the headline invariants (`reviewer-acceptance-scan.log:1`). The new test claims only a named position’s retained evidence; it does not claim to close the uncovered late-landing cases. The in-process rig can exhibit the forbidden mark loss, as the mutation run demonstrates, so it is not a fixture that makes failure impossible. The brief names no external dependency, and no `INTEGRATION.md` was supplied or exists in the target.

Prior-art checks used GitHub history filtered by each affected file path and paginated changed-file lists for every returned closed/unmerged PR, rather than relying solely on topic searches. No superseding correction or rejected overlapping patch was found. The owner #1225 and adjacent documentation issue #1122 remain open; their tracked work is not re-raised as an implementation finding (`reviewer-prior-art.json:1`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #975 (iteration 5)

I tried to break the new test leg and the document's claims. The test held up: it is a real pin on the production path, and I could not make it pass for the wrong reason. Three findings remain, all about the document. Two need a human decision, and one is a wording fix the builder can make. Line numbers are on the checked tree (`$PDCA_TARGET`: base `01d4403` plus the patch) unless stated otherwise.

## Evidence (red→green): could not refute

- Re-ran the leg on a scratch copy of the target: `cargo test -p wyrd-custodian --test multipart_session_terminal e2_` passes both E2 legs. It drives the production `reconcile_step` through the rig (`crates/custodian/tests/multipart_session_terminal.rs:947-971`), so nothing is re-implemented or mocked away.
- Negation 1 (the brief's): I removed the `event-may-await-write` arm (`crates/custodian/src/gc.rs:1044-1047` on this tree). The new leg then fails at `multipart_session_terminal.rs:1806` ("…survives the setup's past-grace pass"), as its doc comment says (`:1791-1795`).
- Negation 2 (mine, the regression the long passes exist to catch): I kept event marks only while `now < orphaned_at + 200_000`. The setup pass keeps them, and the leg fails at the byte-identical check (`:1819`, left `None`). So the three long passes (`:1814-1817`) catch a deadline-bounded keep that the setup pass alone would miss.
- No second deleter exists for the owned walk's marks. The orphan-identity cleanup leaves a mark that nothing names (`crates/custodian/src/orphan_identity.rs:80-83`), so "kept forever" holds.

## Findings

- NEEDS-HUMAN [human] — **The `gc.rs` line citations still point at different code on the tree Check ran.** Every #975 citation into `gc.rs` past line 302 is 40 lines off. The patch cites `gc.rs:1084-1087` for the event arm; on this tree that is `commit_sweep`'s doc comment, and the arm is at `crates/custodian/src/gc.rs:1044-1047`. The same 40-line shift holds for the rest: `1077-1083`→`1037-1043`, `1012-1028`→`972-988`, `1002-1039`→`962-999`, `1063-1090`→`1023-1050`, and `805-813`→`765-773` (the `within-grace` check). The shifted citations sit at 0016 lines 1370, 1436-1452, 1567, 1651, 1680, 1701-1704, 1911, 1921, 2656-2657, 2727, 2764-2777 and 2839-2860. This round, the builder answered four rounds of "[impl] re-locate" with one disclaimer at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1429-1430`: "Line citations in the #975 notes are to `main` at `6a34d54`". Commit `6a34d54` is not in this checkout, so I cannot check that claim. The disclaimer also appears only once, so a reader of X49 or the knob row never sees it. Which commit the PR merges onto decides whether these numbers are right, and the builder cannot settle that by iterating; sending it back as `[impl]` again will loop. If the base is `01d4403`, subtract 40 and drop the disclaimer. If `main` really carries the longer `gc.rs`, rebase and re-run Check there. Every citation also names its arm (`event-may-await-write`, `draining-retirement`, `within-grace`), so a reader can still find the code. This is a trust problem for readers, not a false claim.

- NEEDS-HUMAN [human] — **The patch moves 0016's text, and production comments cite 0016 by line number.** The patch adds about 170 lines from 0016:870 onward. On this tree, 646 `0016:NNNN` citations past line 870, across 92 files, now point at shifted text. The worst are about 20 comments that cite the exact late-fragment argument this PR rewrites, `0016:1547-1576`. Examples: `crates/custodian/src/gc.rs:200`, `:206`, `:235`, `:243`; `crates/traits/src/lib.rs:817`, `:828`, `:891`, `:949`, `:1094`; `crates/chunkstore-fs/src/lib.rs:347`, `:400`, `:415`; `crates/core/src/multipart/stage.rs:35`, `:37`, `:50`; `crates/custodian/src/reconstruction.rs:139`; `crates/custodian/src/rebalance.rs:114`. After the patch, 0016:1551-1567 is the knob table. Also, `crates/custodian/src/gc.rs:977` cites `0016:1406-1408` as its source for "nothing else would ever delete one". The sentence it meant, which this patch now qualifies to say two kinds of mark have no deleter, is at 0016:1492-1495, and 1406-1408 is now the X96-style observation text. Re-pointing these means editing production files, which the brief rules out. A human should decide: accept the drift, allow comment-only re-pointing in this PR, or file a follow-up.

- NEEDS-HUMAN [impl] — **Residual (3) is narrowed to the teardown, but the same leak follows any retirement of a committed part.** Two places name only the teardown: `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1699-1701` ("The teardown that retires the part later marks that position under the session's token") and the risk row (`docs/design/architecture/10-quality-risks-glossary.md:45`, "the teardown's drained mark"). Two other retirements carry a retirement token and drain the same way. A client re-upload of the part number installs a `{chunks}` obligation for the prior part (`crates/core/src/multipart/commit.rs:13`), under the token `s:<id>:<E>:<n>:<attempt>` (`crates/core/src/multipart/keys.rs:727-734`). A Complete that leaves the part unnamed installs `retire:bytes:{parts}`. A concrete failing case:
  1. A session is `Open` and part 1 is committed.
  2. A staged re-place authorizes an in-place write of fragment `C:2` on server `S` (`crates/custodian/src/reconstruction/staged.rs:17-23`), and that write's publication hangs.
  3. The client re-uploads part 1. Its drain marks `(S, C:2)` under the re-upload's token and drains.
  4. GC lists `S` at least `D` after the mark's stamp, finds the position empty, and sweeps the mark through `draining-retirement` (`gc.rs:1037-1043`).
  5. The publication finishes. `C:2` is now unmarked and unreferenced, and GC keeps it forever.

  The general statement in decision 4.2 (0016:1454-1461) already covers this case, so this is a wording fix. At 0016:1699 and in the risk row, say "a retirement of that part (its session's teardown, a re-upload of its number, or a Complete that leaves it unnamed)".

## Attempted, could not refute

- "A compensated attempt adds no fourth" (0016:1706-1711). Compensation follows only a fully staged attempt. `StageOutcome::Staged` means every chunk's fragments are written (`crates/core/src/multipart/stage.rs:362-367`). The compensation triggers are all post-staging stops (`crates/core/src/multipart/commit.rs:286-296`), and a stop with an `Unknown` write never compensates. The claim holds.
- The X88 note says a pre-mark is kept however old. The committed movers' pre-mark event is a per-move nonce, not a token (`crates/custodian/src/premark.rs:78-79`, `:632`), so the claim holds for them too.
- I re-ran the brief's acceptance grep. Every unchanged hit of `W_write`, `late-write deadline`, `fragment-less`, `straggler` or `arbitrarily late` (for example 0016:1360, 1405-1421) either has a #975 qualifier in the same paragraph or talks only about acceptance.
- Gates: C4-ci is green and runs the new leg (`gate-logs/C4-ci.log:2161`). C4-verify is green-only, as the brief's posture (a) allows, and the negations above supply the red. Diff coverage is n/a because no production lines changed. I found no gate red to adjudicate.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no introduced correctness bugs or material reuse, simplification, or efficiency issues identified.

The regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` reuses the E2 rig and checks mark retention, late-fragment reclamation, and committed-fragment preservation. The documented distinction between retained owned-staging marks and drained retirement-token marks matches `crates/custodian/src/gc.rs:1037` and `crates/custodian/src/gc.rs:1044`.

Validation evidence: the frozen C4-ci log records the new test passing; C4-verify is green-only. No tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, multipart/orphan metadata and lease timing; boundaries: D servers, custodian, and zonal metadata/coordination (§14.1–§14.2), through documentation and regression coverage only.

No runtime security effect or weakened defence found. The added test checks retained marks, eventual reclamation of the late fragment, and preservation of committed fragments (`crates/custodian/tests/multipart_session_terminal.rs:1814`, `crates/custodian/tests/multipart_session_terminal.rs:1834`; §14.5 Premature GC, §14.6–§14.7). Frozen `gate-logs/C4-ci.log` records this test and the existing GC sweep tests passing; no builds or tests were run for this review.

- Threat-model wording update: `docs/design/architecture/10-quality-risks-glossary.md:45` now records indefinitely retained marks and unmarked late fragments under #1225, but `docs/design/architecture/14-threat-model.md:102` (§14.5 Torn write / half-commit) still describes failed-write chunks as collectable, and `docs/design/architecture/14-threat-model.md:128` (§14.6) unconditionally says their orphans are collected. Qualify those collection claims and cross-reference the documented residuals in §14.8/§14.9. This finding concerns model currency; deferred reclamation remains owned by #1225.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept documentation plus a covered-case regression as sufficient for Alpha — unbounded orphan marks and unmarked late fragments remain storage leaks until #1225; passing tests cannot decide their operational acceptability (`docs/design/architecture/10-quality-risks-glossary.md:45`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1685`).
- [ ] **The `gc.rs` line citations still point at different code on the tree Check ran.** Every #975 citation into `gc.rs` past line 302 is 40 lines off. The patch cites `gc.rs:1084-1087` for the event arm; on this tree that is `commit_sweep`'s doc comment, and the arm is at `crates/custodian/src/gc.rs:1044-1047`. The same 40-line shift holds for the rest: `1077-1083`→`1037-1043`, `1012-1028`→`972-988`, `1002-1039`→`962-999`, `1063-1090`→`1023-1050`, and `805-813`→`765-773` (the `within-grace` check). The shifted citations sit at 0016 lines 1370, 1436-1452, 1567, 1651, 1680, 1701-1704, 1911, 1921, 2656-2657, 2727, 2764-2777 and 2839-2860. This round, the builder answered four rounds of "[impl] re-locate" with one disclaimer at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1429-1430`: "Line citations in the #975 notes are to `main` at `6a34d54`". Commit `6a34d54` is not in this checkout, so I cannot check that claim. The disclaimer also appears only once, so a reader of X49 or the knob row never sees it. Which commit the PR merges onto decides whether these numbers are right, and the builder cannot settle that by iterating; sending it back as `[impl]` again will loop. If the base is `01d4403`, subtract 40 and drop the disclaimer. If `main` really carries the longer `gc.rs`, rebase and re-run Check there. Every citation also names its arm (`event-may-await-write`, `draining-retirement`, `within-grace`), so a reader can still find the code. This is a trust problem for readers, not a false claim.
- [ ] **The patch moves 0016's text, and production comments cite 0016 by line number.** The patch adds about 170 lines from 0016:870 onward. On this tree, 646 `0016:NNNN` citations past line 870, across 92 files, now point at shifted text. The worst are about 20 comments that cite the exact late-fragment argument this PR rewrites, `0016:1547-1576`. Examples: `crates/custodian/src/gc.rs:200`, `:206`, `:235`, `:243`; `crates/traits/src/lib.rs:817`, `:828`, `:891`, `:949`, `:1094`; `crates/chunkstore-fs/src/lib.rs:347`, `:400`, `:415`; `crates/core/src/multipart/stage.rs:35`, `:37`, `:50`; `crates/custodian/src/reconstruction.rs:139`; `crates/custodian/src/rebalance.rs:114`. After the patch, 0016:1551-1567 is the knob table. Also, `crates/custodian/src/gc.rs:977` cites `0016:1406-1408` as its source for "nothing else would ever delete one". The sentence it meant, which this patch now qualifies to say two kinds of mark have no deleter, is at 0016:1492-1495, and 1406-1408 is now the X96-style observation text. Re-pointing these means editing production files, which the brief rules out. A human should decide: accept the drift, allow comment-only re-pointing in this PR, or file a follow-up.
- [ ] **Residual (3) is narrowed to the teardown, but the same leak follows any retirement of a committed part.** Two places name only the teardown: `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1699-1701` ("The teardown that retires the part later marks that position under the session's token") and the risk row (`docs/design/architecture/10-quality-risks-glossary.md:45`, "the teardown's drained mark"). Two other retirements carry a retirement token and drain the same way. A client re-upload of the part number installs a `{chunks}` obligation for the prior part (`crates/core/src/multipart/commit.rs:13`), under the token `s:<id>:<E>:<n>:<attempt>` (`crates/core/src/multipart/keys.rs:727-734`). A Complete that leaves the part unnamed installs `retire:bytes:{parts}`. A concrete failing case:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] Residual (2) excludes a supported failure case. `brief.md:30-32` limits the unmarked late-fragment leak to an owned entry that will not decode, and `brief.md:37-38` requires documenting only those stated residuals. The target explicitly includes a write landing after the listing where the entry's “value [is] undecodable, or its placement damaged where the write went” (`crates/custodian/src/retirement.rs:185-188`). The implementation covers named positions and additional positions found by the listing (`crates/custodian/src/retirement/sessions.rs:765-785`); a later write to an omitted position escapes both even when the entry decodes. Broaden residual (2) to include damaged but decodable placement, and qualify the claimed coverage accordingly. The proposed E2-based test deliberately lands at a named position and cannot establish coverage of this omitted case.
- [ ] The enumerated edit scope leaves the repaired argument contradicted elsewhere in the same proposal. `brief.md:33-39` requires eliminating the bounded-landing claim, but `brief.md:67-69` restricts edits to the listed sites. Unlisted `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1776` still requires asserting that a fragment “cannot land at or after its position's grace elapses”; `:2715-2718` repeats that deadline-based guarantee. Separately, `:1371-1390` and X87 at `:2626` promise deadline-based deletion of fragment-less planned-placement marks, contradicting the retained-event mechanism at `crates/custodian/src/gc.rs:1084-1087` and the brief's permanent-ledger-leak account. Expand the brief's documentation scope and acceptance check to reconcile these claims too; otherwise its new late-landing test contradicts the proposal's own required observable, and its “every claim” invariant (`brief.md:55-58`) remains unmet.
- [ ] The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
- [ ] The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:
- [ ] **The `gc.rs` citations are still 40 lines too high on the harness base. This is the fourth round to raise it, so treat it as a base mismatch, not a builder slip.** On the target, the `event-may-await-write` arm is `crates/custodian/src/gc.rs:1044-1047`, the `draining-retirement` arm is `:1037-1043`, the late-landing trade is `:972-988`, the sweep's rules doc is `:962-1009` and the `within-grace` check is `:766-772`. The patch cites `gc.rs:1084-1087` (15 times), `:1077-1083` (5), `:1012-1028` (4), `:1002-1039`, `:1063-1090` and `:805-813` (2). On this tree, `:1084-1087` is `commit_sweep`'s error doc and `:805-813` is the expired-pending `None` arm. The bad citations are on these lines of the patched `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: 1370, 1429, 1430, 1435, 1439, 1445, 1560, 1644, 1673, 1694, 1697, 1903, 1913, 2648, 2649, 2719, 2756, 2757, 2760, 2769, 2831 and 2852. Every citation into other files lands correctly here (`traits/src/lib.rs:1128-1141`, `retirement/sessions.rs:89-90`, `orphan.rs:119-126`, `premark.rs:497-510`, `staged.rs:17-19`, `keys.rs:722-726`, `retirement.rs:184-188`), as do the `gc.rs` citations at or below line 302. The brief and the body of getwyrd/wyrd#1225, both written at Plan against `origin/main` `6a34d54`, also cite `gc.rs:1084-1087`. Every gate ran in the builder's worktree (`gate-logs/C4-ci.log:4`, `PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`). So the builder's `gc.rs` probably differs from the harness base (`01d4403`) by 40 lines somewhere between line 302 and line 766. A human needs to decide which tree the PR targets. Then either re-run Check on that base, or have the builder re-cite. A fifth `[impl]` round will not converge.
- [ ] **Code comments that cite 0016 by line number now point at unrelated text, and several paraphrase the claim this patch retracts.** The patch adds 134 net lines to 0016, starting at line 870. Code comments cite 0016 by line number in about 645 places past that point, and no gate checks them (`cargo xtask ci` passed). The worst cases cite exactly the passages the patch rewrote:
- [ ] **getwyrd/wyrd#1225 does not yet list everything the patch now assigns to it.** Its body names residual (1) and the undecodable-entry case only. It also repeats "GC keeps every structured, non-`reclaiming` mark that carries an event forever", the overclaim that iterations 1 and 2 removed from 0016. The patch makes #1225 the owner of three more cases:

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — **Residual (3) is narrowed to the teardown, but the same leak follows any retirement of a committed part.** Two places name only the teardown: `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1699-1701` ("The teardown that retires the part later marks that position under the session's token") and the risk row (`docs/design/architecture/10-quality-risks-glossary.md:45`, "the teardown's drained mark"). Two other retirements carry a retirement token and drain the same way. A client re-upload of the part number installs a `{chunks}` obligation for the prior part (`crates/core/src/multipart/commit.rs:13`), under the token `s:<id>:<E>:<n>:<attempt>` (`crates/core/src/multipart/keys.rs:727-734`). A Complete that leaves the part unnamed installs `retire:bytes:{parts}`. A concrete failing case:. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
