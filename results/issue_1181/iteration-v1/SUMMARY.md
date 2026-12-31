# Result — issue 1181 / unreadable-mark-holds-only-its-position

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: one damaged record can stop reclamation for a whole cluster. When a large object is deleted
  or overwritten, the custodian drains a *retirement obligation* by writing a grace mark (`orphan:`) at
  every position the object used. If the mark already at one position cannot be read, the drain stops
  there and holds the whole obligation as `unreadable-mark`, on every pass
  (`crates/custodian/src/retirement/marks.rs:483-492`). The object's other fragments are never reclaimed.
  And while any such obligation exists, GC reclaims no garbage from expired write leases anywhere, under
  `--gc-expired-pending` (`crates/custodian/src/gc.rs:613`).
- Success criterion: an unreadable mark holds back its own fragment and nothing else. A new test,
  `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, works through the production writers
  and `reconcile_step`, with the orphan-identity marker made valid by the production cleanup. It runs
  once with a mark that does not decode and once with one over 100,000 bytes, which the store refuses to
  return:
  (a) after a routed delete, a routed overwrite, and a Complete replacing the object, for a flat and a
  segmented object, with such a mark on one owed position, the drain finishes the obligation in a
  bounded number of passes. Every other fragment is kept to one millisecond before its grace ends and
  gone after it;
  (b) under `ExpiredPendingPolicy::Reclaim`, unrelated expired-lease garbage waits while the obligation
  is being drained and is reclaimed once it is gone;
  (c) the damaged mark stays byte for byte as it was, its fragment is kept however long that lasts, and
  every GC pass names the mark to the operator;
  (d) once the operator clears the mark, or replaces it with an old one, the fragment is kept for a whole
  grace counted from the drain and is then reclaimed; no `retire:`, `orphan:` or other leftover row
  remains. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: what the drain does at an owed position whose mark nobody can read, when no record the drain
  keeps still names that position (`retained` false, `marks.rs:327-329`): the obligations of a removed
  generation and of a chunk list. **Decided at Plan, among the issue's three options:** the drain gets
  past the mark. Refusing the delete up front would leave a user unable to delete an object, and not
  certifying the cleanup would stop all marked reclamation over one record. Docs in the same PR: the hold
  lists in `crates/custodian/src/retirement.rs:154-163` and `marks.rs:51`, and the paragraph of
  `06-runtime-view.md` that says an operator must clear such a drain hold. Also correct one sentence in
  the same crate, which #1182 needs before it can close: `crates/custodian/src/orphan_identity.rs:171-172`
  calls an older custodian's marks a one-time population. It must name the rollback case, by pointing at
  the rule that exists and no wider: until the first production release, no custodian older than the
  settlement record (`vacated:`, #1311) may run on a store once one may exist (architecture section 8.7,
  `08-crosscutting-concepts.md:95`; `crates/custodian/src/vacated.rs:43-49`). It is a comment only, and
  makes no new rule. / out of scope: a session's own staged records, whose hold stays
  (`retirement/sessions.rs:553-564`, and a `part:` record in `marks.rs`); reclaiming the fragment under a
  mark that stays unreadable without an operator (#811); a `reclaiming` mark under a retained record; GC's
  rule that expired-lease garbage waits while an obligation is owed.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 76.2% — 77 of 101 instrumentable changed lines executed (below the 80% floor); 101 of 310 changed lines we
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.56s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1181: let retirement finish past unreadable orphan marks while preserving each fragment's grace — one implementation defect remains in the damaged-settlement-record case.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required isolation, grace boundary, operator repair and expired-lease behavior are observable across both object shapes and all three removal paths; exclusions are explicit (`brief.md:12`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting only production changes leaves all four new tests failing at “the drain never finishes,” rather than at compilation (`review-red.log:149`, `review-red.log:185`). |
| C3 Change | PASS | The change addresses unretained positions without removing retained-record holds, and updates the living lifecycle documentation within the agreed scope (`patch.diff:516`, `patch.diff:1253`, `brief.md:55`). |
| C4 Verification (red→green) | FAIL | The four tests independently turn green, but the frozen advisory coverage check establishes only 77/101 changed executable lines reached, below its 80% floor; this is a coverage failure, not a build failure (`review-green-restored.log:13`, `gate-logs/C4-diff-cov.log:1176`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix the permanent wait after a damaged settlement record is preserved and its orphan mark becomes reclaiming — GC cannot discharge that record, so healthy later positions and the retirement remain stranded (`patch.diff:535`, `review-deadlock-probe.log:150`). |
| T1 Structure | PASS | Existing settlement ownership, codec and transactional preconditions support the new debt without a new backend dependency or protocol representation (`patch.diff:210`, `/home/eddie/wyrd/wyrd.pdca-wt/crates/custodian/src/vacated.rs:186`). |
| T2 Shape | PASS | The patch adds exactly the specified regression file; other test changes preserve retained-position protection and exercise batch limits, with formatting, spelling and documentation lint reruns passing (`patch.diff:1322`, `patch.diff:1098`, `review-checks.log:1`). |
| T3 Runtime | FAIL | Individual steps stay bounded, but ten drain/GC rounds beyond grace leave the obligation present and a later healthy fragment unmarked; the lifecycle has no automatic exit in the reproduced case (`review-deadlock-probe.log:150`, `review-deadlock-probe.log:159`). |
| T4 Contribution | FAIL | The frozen multi-pass review's sole unresolved finding is independently reproduced; contribution-artifact checks are N/A until their mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Scope and rollback wording follow the accepted Plan; the explicit #660 simulation deferral is settled, and the change records missing reclamation evidence rather than adding a capability probe around a load-time cause (`brief.md:83`, `patch.diff:603`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept position-local operator remediation and preserved reader grace for the intended deployments — passing automated cases cannot decide operational fitness (`brief.md:23`, `brief.md:31`). |

One builder-fixable liveness finding remains; this review is advisory and does not decide acceptance. The ordinary regression matrix succeeds, the damaged-record counterexample fails, and the frozen changed-line coverage remains below its configured floor.

**The drain can strand healthy fragments after an operator repairs the orphan mark.** In a segmented retirement, let an early step encounter an undecodable `orphan:` mark beside an undecodable `vacated:` record. The patch preserves and pins that record, treating it as evidence (`patch.diff:551`). If the operator replaces the mark with an old `reclaiming` value before that segment is revisited, the new branch recognizes only `Recorded::Own` and routes `Recorded::Damaged` to `AwaitingGc` (`patch.diff:535`). GC cannot settle the undecodable debt: its existing reader emits an audit event and continues (`/home/eddie/wyrd/wyrd.pdca-wt/crates/custodian/src/vacated.rs:387`); the record's presence still protects the fragment (`/home/eddie/wyrd/wyrd.pdca-wt/crates/custodian/src/vacated.rs:307`). Waiting for GC therefore cannot finish this retirement.

The independent probe uses the existing real-redb rig and production `reconcile_step`, two segments containing one and 100 chunks, and damage at the first position of the second segment. After the first drain step, it installs the old reclaiming mark and alternates ten drain/GC rounds, advancing more than a grace each time. Rounds 1–9 report `awaiting-gc`; the retirement and an unmarked healthy fragment remain, and the completion assertion fails (`review-deadlock-probe.log:151`, `review-deadlock-probe.log:161`). The probe is retained in `reviewer-deadlock-probe.rs`; to reproduce on the correct patched base, append it to the existing `multipart_retirement_marks.rs` test module in a disposable copy and run `cargo test -p wyrd-custodian --test multipart_retirement_marks reviewer_damaged_debt_reclaiming_does_not_block_retirement -- --nocapture`. Preserve the damaged position's protection while allowing the rest to finish, and add this combined damaged-debt/operator-repair case to the regression coverage. This confirms the frozen finding, rather than adding a second finding (`gate-logs/T4-batch-review.log:13`).

**Verification supports the main fix but does not close that missed case.** Independently reproduced results are four failures with production reverted, four passes with it restored, 30 passes in `multipart_retirement_marks`, and 123 passes in `oversized_value_readers` (`review-red.log:185`, `review-green-restored.log:13`, `review-existing-tests.log:180`, `review-existing-tests.log:309`). Formatting, typos and documentation lint also passed (`review-checks.log:1`). The new regression exercises undecodable and over-ceiling marks, all removal/shape combinations, repair during and after drain, exact grace boundaries, repeated audit naming, and final row equality. It does not combine a damaged settlement record with reclaiming-mark repair.

Frozen gate adjudication, where the original instance-scoped oracle was not rerun:

- **C4-ci: PASS from captured execution**, including build, tests, lint, dependency checks and DST; no claim of an independent full-CI rerun (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:6751`).
- **C4-verify: PASS**, corroborated by the independent compiled red→green rerun (`gate-logs/C4-verify.log:56`).
- **C4-diff-cov: FAIL**, an advisory measurement of 76.2%, with 24 missed executable lines; this is substantive output, not a missing-tool or host failure (`gate-logs/C4-diff-cov.log:1152`, `gate-logs/C4-diff-cov.log:1176`).
- **T4-batch-review: FAIL**, its single finding corroborated above (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution: N/A**, artifacts are intentionally drafted later and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv: PASS for compilation/clippy only**, as actually shown; it does not establish a live TiKV service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`).
- **C5-mutants: N/A this round**, explicitly scheduled for the settled round and still pending; no mutation result is claimed (`check-gates.json:69`).

**The supplied target is not the frozen build tree.** `$PDCA_TARGET` resolves to a linked shared worktree at `40298bb5`, containing unrelated multipart-stage edits, not the advertised disposable patched copy. It was never stashed or modified. Its sources lack unrelated #1180 preimage changes; two architecture hunks also do not apply directly. An initial exact-preimage replay exposed the missing #1180 imports (`review-green.log:128`). Reapplying this issue's source hunks directly to the available target base compiled and produced the independent results above. This is a target-state caveat, not a patch compilation defect or an unmet external dependency. Changed-code citations therefore use `patch.diff`; unchanged-source citations use the target. No other checkout was inspected (`replay-setup.log:1`).

**Prior art was checked by affected path, including rejected work.** All 14 affected paths were queried in target history; the relevant earlier behavior is retirement marking and the #1311 settlement mechanism, with no merged commit naming #1181 (`review-prior-art.log:1`). The connected GitHub search returned three closed, unmerged non-Dependabot PRs; their actual changed filenames were checked. [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps shared source/docs, but its [closure](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requests a smaller segmented-map change, not rejection of this solution. The other two do not overlap this patch. Current open-PR file lists show expected #1180 overlap in [PR #1409](https://github.com/getwyrd/wyrd/pull/1409), plus architecture-document overlap in #1411 and #1408; the brief's blanket “no open PR touches these files” is no longer current. The checked file lists are retained in `review-prior-art-github.json:1`. These overlaps require normal integration care, not scope re-entry.

The brief declares no external dependencies, and the relevant production paths were compiled and exercised over real in-memory redb. The #660 seeded-concurrency deferral is not reopened. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would be useful non-gating durability follow-up; neither is represented as completed or as a new acceptance gate. Operational fitness remains the human decision recorded above.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1181

**How this was checked.** `$PDCA_TARGET` does not hold this patch: it is at `40298bb` with another bundle's uncommitted edits, and `patch.diff` does not apply there (two docs files conflict). I applied it in a scratch clone at `6c64510f`, the commit whose blobs match the patch's `index` lines. Line numbers below are of that patched tree. Each case was run with temporary probe tests through the real `reconcile_step` drain and GC passes, on the patched code and, unless a bullet says otherwise, with `crates/*/src` reverted to the base.

**Result.** The fix holds for the case the issue describes, one damaged mark. It fails where the settlement record at the same position is damaged as well: one new permanent leak and one permanent stall.

## Findings

- NEEDS-HUMAN [impl] — **New leak: the drain gives up its obligation over a settlement record that states no grace** (`crates/custodian/src/retirement/marks.rs:566-570`). Where the mark is unreadable and the record under `vacated:` does not decode, the step counts the position as answered for and finishes the obligation.
  - Failing case: a `{chunks}` obligation over one RS(2,1) chunk, with `b"no mark"` under both `orphan:` and `vacated:` at one position. The drain finishes. The operator then clears both rows, as the new audit message says to ("repaired or cleared", `crates/custodian/src/retirement.rs:1443-1445`).
  - Observed, clearing the rows in either order: after 50 more graces the fragment is still on disk, with zero `orphan:`, `vacated:` and `retire:` rows. Nothing names it, so nothing will ever reclaim it.
  - On the base the same steps reclaim the fragment, because the obligation is still there to mark it. This is a regression, and it breaks the brief's invariant that every byte is protected or evidenced for reclamation. The new sentence in `docs/design/architecture/06-runtime-view.md:96` (once "repaired or cleared it goes when its grace … is over") is also false here.
  - The neighbouring arm for a record the store refuses to return (`marks.rs:571-584`) holds the obligation and avoids this. `u_a_record_standing_at_the_position_is_replaced_left_or_held_on` (`crates/custodian/tests/multipart_retirement_marks.rs:1404`) stops before the operator acts, so it passes over the leak.

- NEEDS-HUMAN [impl] — **The T4 blocking finding is real, and wider than reported** (`crates/custodian/src/retirement/marks.rs:552-555`). Under a `reclaiming` mark, every record but the drain's own is treated as "GC will finish this". GC cannot settle a record it cannot read (`crates/custodian/src/vacated.rs:399-404`) and will not finish the reclaim while one stands (`crates/custodian/src/gc.rs:892`), so each waits for the other for good.
  - Failing case: a two-segment generation with an unreadable mark and an undecodable record in the second segment. One step runs, then the operator puts a `reclaiming` mark there.
  - Observed after 50 graces: the obligation is present, one `seg:` row is left, and all 6 fragments are on disk, 5 of them healthy. The drain raised 0 holds and 49 `awaiting-gc` waits, so it never names the obligation to an operator. GC does name the record.
  - The same happens when the record is over 100,000 bytes, which T4 did not mention. There the first step stops before the position, so no earlier step past it is needed.
  - The base ends in the same state, so this is a gap in the new arm and not a regression. It still contradicts `crates/custodian/src/retirement.rs:174`, which says the drain "holds there only if" the store refuses the record.
  - No test in the patch covers a `reclaiming` mark beside a record that is undecodable or refused.

- NEEDS-HUMAN [human] — **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
  - Failing case, using that file's own rig: a routed overwrite with the damaged mark at position 310, and one drain step (positions 0 to 232). The operator then replaces the mark with an old legacy, old structured or old `reclaiming` one, and one GC pass runs.
  - Observed for flat and segmented objects alike: the fragment is deleted 0 ms after the removal, with the obligation still in the ledger. Clearing the mark instead is safe.
  - Cause: GC checks only the obligation named by the mark's own event (`crates/custodian/src/gc.rs:915`), not one that still owes the position.
  - This is existing GC behaviour. A `{chunks}` variant of the probe loses the fragment on the base too, so the patch did not cause it. But (d) says "replaces it with an old one" with no such limit. Decide whether to narrow (d) and tell operators to clear rather than replace a mark while its obligation is owed, or to open a follow-up issue.

## Attempted and not refuted

- **Red→green evidence.** Reproduced: with production reverted all 4 tests fail at `unreadable_mark_on_an_owed_position.rs:838` ("the drain never finishes"), and with the patch all 4 pass. They use the production writers, the production cleanup marker and `reconcile_step`, and fail for the stated reason. The 30 tests in `multipart_retirement_marks.rs` also pass.
- **One damaged mark, no other damage.** By reading, I found no way to lose the grace or strand the fragment. The drain's own record is matched by event, so its stamp is not renewed at each step. GC's `reclaiming` swap requires the record absent, and `settle_all` settles nothing over a cleared or stamped mark while any obligation is present.
- **Step bounds.** The extra read, two operations and record bytes are charged to the step's budget (`marks.rs:722-767`). I found no batch over its limit and no step that repeats without progress.
- **The diff-coverage failure (76.2%)** is not itself a defect. It scores only the new test file, and most of the missed arms run in `multipart_retirement_marks.rs`. The missed lines do include both arms in the first two findings (`marks.rs:553-554` and `566-569`).
- **Not checked.** `C5-mutants` is still pending and I ran no sweep of my own. Seeded DST of the new commit is deferred to #660 in the code and was not raised.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement/marks.rs:480`: The diff's replacement `Arm::Reclaiming` branch advances only for `Recorded::Own`, although the new unreadable-mark branch also accepts `Recorded::Damaged` as protection. With two segments, the first step can preserve a damaged settlement record in the second segment while leaving that segment to be revisited. If the operator replaces its orphan mark with `reclaiming` before that revisit, every subsequent step waits for GC. GC cannot finish this: `settle_all` skips undecodable settlement records (`crates/custodian/src/vacated.rs:387`), and resumed reclamation keeps fragments while any settlement record stands (`crates/custodian/src/gc.rs:891`). The obligation therefore remains indefinitely, holding its healthy fragments and unrelated expired-lease garbage. Preserve progress under the damaged record's exact-byte precondition here too, and add the damaged-record → reclaiming-mark transition to the segmented revisit regression. This independently confirms the frozen T4 finding.

No additional correctness or reuse/simplification/efficiency findings. Citations use the read-only target's pre-patch line numbers. Validation used the supplied frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, retirement/orphan/settlement metadata, lease/grace state and audit events; boundaries: the fenced custodian (L4), metadata/coordination (L4/L5), and D-server deletion authority (§14.1–§14.2).

- No diff-scoped security findings. The changed unreadable-mark branch (`crates/custodian/src/retirement/marks.rs:484`) transfers protection through the existing conditional settlement write (`crates/custodian/src/vacated.rs:186`) in the obligation's commit (`crates/custodian/src/retirement.rs:1024`). Settlement presence still prevents reclamation (`crates/custodian/src/gc.rs:791`, `crates/custodian/src/vacated.rs:310`), and settlement retains the reader grace (`crates/custodian/src/vacated.rs:208`). Unreadable values remain untouched; retained-part holds, bounded reads/batches, and leadership fencing remain intact. No new dependency, credential exposure or trust boundary was identified. Rubric: §14.5 Premature GC, Torn write, Clock skew, Split-brain custodian and Oversized metadata value; §14.6–§14.7 abuse-case coverage.

The patch updates §14.7 and adds grace-boundary, operator-repair and unreadable/oversized-mark assertions. Seeded drain/GC concurrency coverage is explicitly deferred to #660, as permitted by the supplied rubric. Frozen evidence reports `C4-ci` passing and all four new regression tests red before the fix and green afterward. The recorded coverage and T4 liveness-review failures remain separate; this advisory makes no acceptance decision. Review was read-only; no builds or tests were run.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Permanent drain/GC deadlock: when a \`reclaiming\` orphan mark sits beside a damaged \(undecodable or store-refused\) settlement record, the drain waits on GC forever and GC never settles the record. | crates/custodian/src/retirement/marks.rs:552-555 \(patch.diff:535\) | T4 batched multi-pass rubric review \(gating gate\); check-review C5/T3/T4; advisory code-review; advisory adversary |
| IMPL | P1 | New leak: when both the mark and the \`vacated:\` record at a position do not decode, the drain counts the position as answered and finishes the obligation; once the operator clears both rows, the fragment is never reclaimed. | crates/custodian/src/retirement/marks.rs:566-570 | advisory adversary |
| HUMAN | P1 | Criterion \(d\) holds only when the operator repairs the mark after the drain has met it; replacing it with an old mark before the drain reaches that position lets GC delete the fragment at 0 ms while the obligation is still owed. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 \(cause gc.rs:915\) | advisory adversary |
| IMPL | P2 | Diff coverage is 76.2% \(77/101 changed lines\), below the 80% floor, and the missed lines include the two defective arms \(marks.rs:553-554, 566-569\). | gate-logs/C4-diff-cov.log:1176 | C4 diff coverage gate \(non-gating\); check-review C4 |
| IMPL | P3 | Plan-review objection that the #1182 rollback-sentence correction is separate and overbroad. | brief.md:49-52 \(orphan\_identity.rs:172-179\) | open-items §6 \(plan review\) |
| IMPL | P3 | The brief's prior-art claim that no open PR touches these files is stale: PR #1409 \(#1180\) and #1411/#1408 overlap the architecture docs. | review-prior-art-github.json:1 | check-review |

Proposed follow-up issues (IMPL P3):

* Confirm the orphan\_identity.rs rollback sentence closes #1182 with the narrowed 8.7 wording
* Rebase/integrate issue 1181 docs hunks against PRs #1409, #1411, #1408

Notes: The main single-damaged-mark case is fixed and verified red→green \(4 tests\) with cargo xtask ci green, but the gating T4 review is red. Two damaged-settlement-record cases break the invariant 'every state has an actor that exits it' \(deadlock\) and 'every byte protected or evidenced' \(leak regression\), so the criterion is not met. The T4, C5 and code-review findings are one defect, listed once. Reviewers found $PDCA\_TARGET was a shared worktree with another bundle's uncommitted edits rather than the frozen build tree, so they replayed the patch elsewhere; worth fixing the harness setup. C5 mutants is still pending, and the builder left 7 surviving mutants with reasons. The plan-review HUMAN row in §6 was already settled by the human's Plan response; tick it if you agree.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix the permanent wait after a damaged settlement record is preserved and its orphan mark becomes reclaiming — GC cannot discharge that record, so healthy later positions and the retirement remain stranded (`patch.diff:535`, `review-deadlock-probe.log:150`).
- [ ] Validation — fitness-to-purpose — Accept position-local operator remediation and preserved reader grace for the intended deployments — passing automated cases cannot decide operational fitness (`brief.md:23`, `brief.md:31`).
- [ ] **New leak: the drain gives up its obligation over a settlement record that states no grace** (`crates/custodian/src/retirement/marks.rs:566-570`). Where the mark is unreadable and the record under `vacated:` does not decode, the step counts the position as answered for and finishes the obligation.
- [ ] **The T4 blocking finding is real, and wider than reported** (`crates/custodian/src/retirement/marks.rs:552-555`). Under a `reclaiming` mark, every record but the drain's own is treated as "GC will finish this". GC cannot settle a record it cannot read (`crates/custodian/src/vacated.rs:399-404`) and will not finish the reclaim while one stands (`crates/custodian/src/gc.rs:892`), so each waits for the other for good.
- [ ] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
- [ ] `crates/custodian/src/retirement/marks.rs:480`: The diff's replacement `Arm::Reclaiming` branch advances only for `Recorded::Own`, although the new unreadable-mark branch also accepts `Recorded::Damaged` as protection. With two segments, the first step can preserve a damaged settlement record in the second segment while leaving that segment to be revisited. If the operator replaces its orphan mark with `reclaiming` before that revisit, every subsequent step waits for GC. GC cannot finish this: `settle_all` skips undecodable settlement records (`crates/custodian/src/vacated.rs:387`), and resumed reclamation keeps fragments while any settlement record stands (`crates/custodian/src/gc.rs:891`). The obligation therefore remains indefinitely, holding its healthy fragments and unrelated expired-lease garbage. Preserve progress under the damaged record's exact-byte precondition here too, and add the damaged-record → reclaiming-mark transition to the segmented revisit regression. This independently confirms the frozen T4 finding.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- [ ] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix the permanent wait after a damaged settlement record is preserved and its orphan mark becomes reclaiming — GC cannot discharge that record, so healthy later positions and the retirement remain stranded (`patch.diff:535`, `review-deadlock-probe.log:150`).; **New leak: the drain gives up its obligation over a settlement record that states no grace** (`crates/custodian/src/retirement/marks.rs:566-570`). Where the mark is unreadable and the record under `vacated:` does not decode, the step counts the position as answered for and finishes the obligation.; **The T4 blocking finding is real, and wider than reported** (`crates/custodian/src/retirement/marks.rs:552-555`). Under a `reclaiming` mark, every record but the drain's own is treated as "GC will finish this". GC cannot settle a record it cannot read (`crates/custodian/src/vacated.rs:399-404`) and will not finish the reclaim while one stands (`crates/custodian/src/gc.rs:892`), so each waits for the other for good.; `crates/custodian/src/retirement/marks.rs:480`: The diff's replacement `Arm::Reclaiming` branch advances only for `Recorded::Own`, although the new unreadable-mark branch also accepts `Recorded::Damaged` as protection. With two segments, the first step can preserve a damaged settlement record in the second segment while leaving that segment to be revisited. If the operator replaces its orphan mark with `reclaiming` before that revisit, every subsequent step waits for GC. GC cannot finish this: `settle_all` skips undecodable settlement records (`crates/custodian/src/vacated.rs:387`), and resumed reclamation keeps fragments while any settlement record stands (`crates/custodian/src/gc.rs:891`). The obligation therefore remains indefinitely, holding its healthy fragments and unrelated expired-lease garbage. Preserve progress under the damaged record's exact-byte precondition here too, and add the damaged-record → reclaiming-mark transition to the segmented revisit regression. This independently confirms the frozen T4 finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
