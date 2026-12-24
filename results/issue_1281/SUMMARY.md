# Result — issue 1281 / custodian-readers-contain-oversized-values

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the custodian's readers contain and report a row whose value they cannot decode, but
  they `?` a store that refuses to return it. So once stores refuse values over 100,000 bytes (#674,
  the last sibling), one oversized `inode:`, `pending:`, `orphan:`, `part:` or cursor row would fail
  every GC, restore, backfill, rebalance, reconstruction or retirement pass until a human repaired
  it.
- Success criterion: `crates/custodian/tests/oversized_value_readers.rs` passes, RED on this
  child's base and GREEN with the change. It drives the public entry points (`reconcile_step`,
  `backfill::reconcile`, `restore::reconcile_after_restore`, `desired_state`) over a test-local
  wrapper on in-memory redb that refuses values over 100,000 bytes with the typed error child-1
  added to `wyrd-traits`. It shows:
  (a) **equivalence:** for each changed reader, a run with an oversized row under key K gives the
  same contained / unresolvable / held / skipped result and counters as a run with a short
  undecodable value under K. Message text may differ;
  (b) **no healthy row lost:** healthy rows on both sides of the oversized one, in the same page or
  the same `scan`, are handled as before;
  (c) **protection:** an oversized owned entry whose key names its chunk holds that chunk whole; an
  oversized `part:` record makes the staged class incomplete;
  (d) **positions:** an oversized GC orphan, retirement or reaper cursor, owned-walk position or
  bookmark restarts its walk from the head and is replaced or cleared, as an unusable one is today;
  (e) **replaced or left records:** an oversized orphan-identity lap record or marker is replaced by a
  new lap, and an oversized mark on a position a committed object's move vacates does not stop it.
  Each case also runs on plain in-memory redb with 100,001 bytes that do not decode.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how `wyrd-custodian`'s readers handle the typed error (Design §1-§6). / out of scope:
  the error type and the core readers (child-1); any store raising it, the contract text and the
  conformance suite (sibling); moving a reader between `scan` and `scan_page` (its snapshot must not
  change); making `draining_servers` report what it skips.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (123 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.6% — 516 of 534 instrumentable changed lines executed (floor 80%); 534 of 1109 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.75s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1281: oversized-value containment in custodian readers is independently red→green; the retained settlement gap and production rollout still need human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The reader-only scope defines falsifiable containment, healthy-row preservation and protection outcomes, with backend enforcement explicitly separate (`brief.md:8`, `brief.md:30`, `brief.md:41`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining the new regression file produced compiled assertion failures: 60 passed, 63 failed; the reported stall is reproducible (`review-red.log:627`, `review-cycle.log:4`). |
| C3 Change | PASS | The three requested follow-up corrections are present and exercised: strict placement validation, preservation of a fresh pre-mark, and reaper fence-loss classification (`crates/custodian/src/premark.rs:727`, `crates/custodian/src/premark.rs:671`, `crates/custodian/src/reaper.rs:1591`; `review-green.log:131`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 123/123 passes; frozen full CI passes, while the independent full-CI run has the missing-gitlink host caveat detailed below (`review-green.log:131`, `gate-logs/C4-ci.log:6370`, `review-ci.log:5097`). |
| C5 Causal adequacy | NEEDS-HUMAN | Record acceptance and follow-up ownership for the deliberately retained adoption/settlement gap — concurrent GC or an interrupted adoption can still defeat the vacated fragment's grace; this is explicitly outside this iteration (`brief.md:174`, `crates/custodian/src/premark.rs:115`, `crates/custodian/src/premark.rs:605`). |
| T1 Structure | PASS | Shared stored-value handling keeps refusal classification consistent across readers without introducing a concrete backend dependency; the statics and dependency-direction guards pass (`crates/core/src/metadata/stored_value.rs:10`, `review-ci.log:5119`, `review-ci.log:5122`). |
| T2 Shape | PASS | The change preserves whole-scan versus paged-read boundaries and checks page budgets after merging refused keys; 98,065 bytes of added/deleted production-source text remain within the explicitly accepted 150 KB scope (`crates/custodian/src/gc.rs:2416`, `review-source-checks.log:7`, `brief.md:149`). |
| T3 Runtime | PASS | Within the documented C5 exception, settlement uses the lifecycle clock and eight bounded attempts; the lap/restore and vacated-mark simulation campaigns pass independently (`crates/custodian/src/premark.rs:645`, `crates/custodian/src/premark.rs:676`, `review-ci.log:5704`, `review-ci.log:5744`). |
| T4 Contribution | FAIL | The frozen batch gate still reports three blocking findings and no recorded rejection, all describing the excluded C5 gap; this records the gate's unresolved disposition, not a new implementation request (`gate-logs/T4-batch-review.log:13`, `brief.md:174`). |
| T5 Judgment | PASS | Path-based prior-art checks found no untriaged rejected approach; accepted size and tracked deferrals remain respected, and no capability probe masks a load-time cause (`review-prior-art.md:26`, `review-prior-art.md:33`, `crates/custodian/src/desired_state.rs:173`, `crates/custodian/src/retirement/sessions.rs:599`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether to accept this preparatory reader slice pending #674's actual-store enforcement and conformance — shipped refusal producers were not exercised, so the evidence rests on test-local redb/simulator wrappers, not production ceiling behavior (`brief.md:30`, `crates/custodian/tests/oversized_value_readers.rs:13`, `crates/dst/tests/custodian.rs:8842`). |

No new builder-fixable concern was found. The remaining substantive decision is the documented durability exception, not another iteration on the three local corrections. Source citations above resolve under `$PDCA_TARGET`; input and evidence citations resolve in the reviewer cwd. The target's standing rubric was applied, and the implementation patch was restored unchanged after the red leg (`review-source-checks.log:2`).

- **The requested corrections have concrete regression coverage.** The malformed-placement test covers both truncated layouts in flat roots and segment records (`crates/custodian/tests/oversized_value_readers.rs:1813`). Fresh structured pre-marks are checked against their expected bytes, including in the simulator (`crates/custodian/tests/oversized_value_readers.rs:1869`, `crates/dst/tests/custodian.rs:9311`). The reaper case compares both stores with the undecodable-value outcome and checks lost-fence versus held-session counters (`crates/custodian/tests/oversized_value_readers.rs:2368`). The earlier refused-owned-entry race retains the entry after its session changes (`crates/custodian/tests/oversized_value_readers.rs:2865`). The equivalence harness compares answers, counters, rows, fragments and events, followed by case-specific assertions (`crates/custodian/tests/oversized_value_readers.rs:607`).
- **The gap is disclosed, not proved closed.** Adoption commits without the refused mark's pin, then calls settlement (`crates/custodian/src/premark.rs:605`, `crates/custodian/src/premark.rs:611`, `crates/custodian/src/premark.rs:617`). A raced old mark can authorize GC between those commits; a crash or indeterminate adoption can prevent settlement. Both the source and living architecture describe this (`crates/custodian/src/premark.rs:115`, `docs/design/architecture/06-runtime-view.md:44`). The new simulation runs its grace checks after the movers finish, so it does not demonstrate safety in that interval (`crates/dst/tests/custodian.rs:9404`, `crates/dst/tests/custodian.rs:9451`). The frozen review's three reports describe this same exception. Per the brief, it is carried to human disposition without an invented tracking number or an `[impl]` retry request.
- **Independent verification is strong but the local full-CI result is not green.** `cargo test --offline -p wyrd-custodian --test oversized_value_readers` reproduced 63 failures before the fix and all 123 passes afterward. `cargo xtask ci` reran formatting, clippy, builds, tests, docs, conformance and repository guards; its custodian simulator binary finished with 70 passed and one ignored (`review-ci.log:5744`). It exited 1 because the disposable index omits `.github/advisory-db`: one index-presence test fails and the pinned advisory audit cannot start (`review-ci.log:5097`, `review-ci.log:5828`). This is a harness-copy caveat, not a patch defect. The frozen original log actually shows the pinned database and successful default/all-feature audits (`gate-logs/C4-ci.log:5613`, `gate-logs/C4-ci.log:5636`, `gate-logs/C4-ci.log:5655`, `gate-logs/C4-ci.log:5658`). Both requested TiKV/server clippy commands passed independently (`review-tikv.log:105`, `review-tikv.log:204`).
- **Unrerun and deferred evidence is not overstated.** Frozen diff coverage is PASS at 96.6%, 516/534 instrumentable changed lines, with 575 unscored lines; it was read, not independently remeasured (`gate-logs/C4-diff-cov.log:1471`). `T4-contribution` is **N/A**: the PR description is absent by design and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` remains pending for the settled round and receives no verification credit (`check-gates.json:70`).
- **Prior art and rollout boundaries are accounted for.** Commit-history and closed-PR searches ran for all 20 affected paths, supplemented by actual file-list intersections for all 28 closed, unmerged PRs. The overlaps were #647, rejected for size, and #336, withdrawn as a duplicate of ADR-0035; this brief accepts the slice size and the existing statics substrate remains enforced (`review-prior-art.md:28`, `review-prior-art.md:33`). Dependency #1280 is present and compiled. Backend enforcement/conformance remains #674's scope; these tests do not establish its allocation bound or production adapter behavior. Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns were not run; they warrant follow-up when refusal enforcement is wired into the stores.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1281, round 3

**I could not refute the fix.** One item needs a human decision. It is the gap the brief already
excluded from this round, and it is the only reason the gating T4 row is red.

All runs were on a scratch copy of the target. Paths are the patched tree.

## Needs a decision

- NEEDS-HUMAN [human] — `crates/custodian/src/premark.rs:605`, `:617`: decide how to settle the gap
  between the adoption commit and `settle`. All three blocking rows of `T4-batch-review` are this one
  finding, and the brief forbids fixing it this round ("Not in this round"). It has no tracking issue
  and no `deferred: #N` marker, so another build can neither fix it nor settle it for review.
  - **Failing case:** the move reads a refused mark, another writer replaces it with an expired one,
    the adoption lands, and a GC pass runs before `settle`. GC can then delete the vacated fragment
    inside its grace. A crash in the same window leaves the old mark, or none, for good. I did not
    re-run this case. `premark.rs:117-122` and `06-runtime-view.md` both describe it honestly.
  - **Reach looks small:** I found no shipped writer that replaces or clears a refused mark at a
    position a move is vacating. GC, the retirement drain and the restore pass leave such a mark
    alone. The unconditional marks an overwrite or delete writes
    (`crates/core/src/metadata/retirement.rs:448`) go with a root change, which makes the adoption
    lose. What remains is an operator repairing the mark by hand, or a caller of the public
    `mark_orphaned` (`crates/custodian/src/gc.rs:477`), which has no caller in the shipped source.
  - **Options:** accept the gap and open an issue whose number goes at `premark.rs:605`, or ask for
    the durable record that would close it.

## Attempts to refute that failed

- **Red→green proof.** The new test file passes on my copy, 123 of 123. The frozen red run is real:
  63 tests fail without the fix, and they drive the crate's public entry points, not a copy.
- **Missed readers.** I made each of the 48 converted reads in `crates/custodian/src` return the
  store's refusal again, one at a time. At least one test failed every time. I also listed the core
  helpers the custodian passes its store to. `lost` was the only one still returning a refusal as an
  error, and `crates/custodian/src/reaper.rs:1591-1594` now handles it.
- **Round-2 bug 1, malformed placement** (`premark.rs`, `names`). Going back to the liberal
  `fragments()` fails `a_vacated_marks_second_write_never_trusts_a_malformed_placement`.
- **Round-2 bug 2, another move's pre-mark** (`premark.rs`, `settle`). Removing the "at least as
  young" guard fails `a_vacated_mark_as_young_as_the_move_is_left_to_its_writer` and both seeded
  simulation legs.
- **Round-2 bug 3, the reaper's lost fence** (`reaper.rs:1592`). Removing the new arm fails
  `the_reaper_loses_an_upload_damaged_under_its_fence` on the refusing store.
- **Round-1 test gap** (`crates/custodian/src/retirement/sessions.rs`, `pins_session = true` in
  `delete`). Removing it now fails `an_unread_owned_entry_outlives_a_session_that_changed`.
- **Simulation legs that might pass without testing anything**
  (`crates/dst/tests/custodian.rs:8765` onward). The four new legs pass at 50 seeds. Skipping
  `settle` fails both vacated-mark legs. Dropping its pin on the placement record fails the leg that
  walks every schedule, though not the seeded one.
- **Breaking inputs for `settle`, by reading.** I tried a deleted root, a later flat or segmented
  generation, a segment record the drain removed, a fragment moved back and then superseded, and a GC
  swap to `reclaiming` before or after the second write. None gave a wrong mark beyond the gap above.

## Corrections to the evidence, no action needed

- `C4-verify` says "123 test(s) ran red". In its log 63 failed and 60 passed. Of those 60, 59 are the
  plain-redb legs the brief expects to be green both ways.
- The other one is
  `a_committed_move_passes_a_segment_damaged_under_it::on_a_store_that_refuses_it`
  (`crates/custodian/tests/oversized_value_readers.rs:2069`). It was already green before this patch,
  so it guards against regression but is not evidence for this change.
- `C5-mutants` is still pending. My mutations were chosen by hand and do not replace that sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No additional in-scope findings in either lens: introduced correctness bugs or weak tests; reuse, simplification, or efficiency.

The adoption-to-settlement gap at `crates/custodian/src/premark.rs:605` remains explicitly documented at `crates/custodian/src/premark.rs:117`. Iteration 2 of `brief.md` excludes closing it from this round; the three frozen T4 batch-review findings repeat that same gap, so it is not re-raised here.

Validation evidence: frozen CI and red/green verification passed; diff coverage was 96.6%. The frozen CI log confirms the new malformed-placement, pre-mark preservation, refused-session conflict, owned-entry deletion race, and seeded DST regressions ran successfully. No tests were rerun and no target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, commit authority, leases/fencing and audit events; boundaries: zonal metadata/coordination ↔ fenced custodian ↔ D-server reclamation (§14.1–§14.2).

- NEEDS-HUMAN [human] — **Carried-forward reader-grace risk remains open.** `crates/custodian/src/premark.rs:605` omits the precondition on a refused vacated mark; adoption commits at `:611`, before settlement at `:617`. If that mark changes meanwhile, the intervening state can authorize premature GC, and interruption or an unknown adoption outcome can leave it unrepaired, as `crates/custodian/src/premark.rs:117` acknowledges. This weakens **§14.5 Premature GC** and **§14.6** protection of readers holding the old version. The added DST case awaits the move before running GC (`crates/dst/tests/custodian.rs:9404`, `:9454`), so it does not establish safety across this gap. The brief explicitly carries this architectural issue forward and excludes its durable remedy from this round; its security disposition remains a sign-off item. Exposure is latent until a backend emits the typed refusal.
- **Threat-model currency:** `docs/design/architecture/14-threat-model.md:103` still states the reader-safe grace mitigation without this exception, and **§14.9** (`:186`) does not record it. The patch documents the exception in `docs/design/architecture/06-runtime-view.md:44`. Carry that known gap and the limited **§14.7 Premature GC** test coverage into the threat model; postponing the remedy does not itself establish an accepted risk under §14.8.

No additional security findings. The refusal-handling paths preserve conservative reference holds, restore/admission checks and applicable fencing; no dependency or transport changes occur. Existing deferrals #660 and #1303 are not reopened.

Reading review only: no builds or tests run. Frozen evidence reports CI and all 123 reader tests passing; the three batch-review findings concern the same carried-forward grace gap above. This report is advisory and makes no acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The adoption commit at premark.rs:605 omits the refused vacated mark's precondition before \`settle\` runs at :617, so a raced or expired mark can let GC reclaim the vacated fragment inside its reader grace, and a crash or an unknown adoption outcome can leave it unsettled for good. | crates/custodian/src/premark.rs:605 | T4-batch-review \(gating gate, 3 blocking rows\) + check-review C5 + advisory adversary + advisory security |
| IMPL | P3 | The threat model \(14-threat-model.md:103 and §14.9 at :186\) still states the reader-safe grace mitigation without the adoption/settle exception that 06-runtime-view.md:44 now documents. | docs/design/architecture/14-threat-model.md:103 | advisory security review |
| IMPL | P3 | The size backstop flags 232 KB of production logic across 16 files and recommends a split. | — | size backstop |

Proposed follow-up issues (IMPL P3):

* Record the premark adoption/settle grace gap and limited §14.7 coverage in the threat model
* Make the size backstop count added and removed production lines, not diff context

Notes: The new test file goes red→green \(63 fail before the fix, 123 pass after\), \`cargo xtask ci\` is green, and all three round-2 bugs are fixed and mutation-checked by the adversary. The only gating red, T4-batch-review, consists entirely of the adoption/settle gap that the brief excludes from this round. A rebuild cannot clear it: the human must accept it and supply a tracking issue number for a \`deferred:\` marker at premark.rs:605 \(which would settle the rows\), or record rejections. The live route's red-gate rule would otherwise rebuild pointlessly. Reach looks latent: no shipped store emits the refusal yet, and the adversary found no shipped writer that races such a mark. The validation row's point that only test-local wrappers exercise the refusal matches the brief's stated production reach \(#674 wires the stores\). C4-verify's '123 ran red' overstates the result: 63 failed and 60 passed, as expected. C5-mutants is still pending.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Record acceptance and follow-up ownership for the deliberately retained adoption/settlement gap — concurrent GC or an interrupted adoption can still defeat the vacated fragment's grace; this is explicitly outside this iteration (`brief.md:174`, `crates/custodian/src/premark.rs:115`, `crates/custodian/src/premark.rs:605`).
- [x] Validation — fitness-to-purpose — Decide whether to accept this preparatory reader slice pending #674's actual-store enforcement and conformance — shipped refusal producers were not exercised, so the evidence rests on test-local redb/simulator wrappers, not production ceiling behavior (`brief.md:30`, `crates/custodian/tests/oversized_value_readers.rs:13`, `crates/dst/tests/custodian.rs:8842`).
- [x] `crates/custodian/src/premark.rs:605`, `:617`: decide how to settle the gap between the adoption commit and `settle`. All three blocking rows of `T4-batch-review` are this one finding, and the brief forbids fixing it this round ("Not in this round"). It has no tracking issue and no `deferred: #N` marker, so another build can neither fix it nor settle it for review.
- [x] **Carried-forward reader-grace risk remains open.** `crates/custodian/src/premark.rs:605` omits the precondition on a refused vacated mark; adoption commits at `:611`, before settlement at `:617`. If that mark changes meanwhile, the intervening state can authorize premature GC, and interruption or an unknown adoption outcome can leave it unrepaired, as `crates/custodian/src/premark.rs:117` acknowledges. This weakens **§14.5 Premature GC** and **§14.6** protection of readers holding the old version. The added DST case awaits the move before running GC (`crates/dst/tests/custodian.rs:9404`, `:9454`), so it does not establish safety across this gap. The brief explicitly carries this architectural issue forward and excludes its durable remedy from this round; its security disposition remains a sign-off item. Exposure is latent until a backend emits the typed refusal.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- [x] size backstop — this slice is behaving oversized: production logic is 232 KB, tests 173 KB (threshold 150 KB of logic); patch touches 16 production file(s), 4 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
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
- (empty is the common case)
- Required before #1282: close the gap between a move and its second mark write (premark.rs:605), and record it in the threat model until then.
- Required before #1282: settle the four core/server readers listed in issue_1280's build-notes.md.
- Before #1282 runs: add both new issues to its Depends on line, and the two tests that will fail to its brief.
- Test that an unrelated store fault in the reaper's lost_any (reaper.rs:1592) is still held, not counted as a lost fence.
