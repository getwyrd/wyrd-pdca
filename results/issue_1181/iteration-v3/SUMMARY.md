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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.8% — 73 of 77 instrumentable changed lines executed (floor 80%); 77 of 333 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 18.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1181: prevent an unreadable orphan mark from blocking retirement and unrelated garbage collection while preserving fragment grace and operator repair.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Isolation, grace boundaries, eventual cleanup, and retained-session exclusions are explicit and falsifiable (`brief.md:12`, `brief.md:43`). |
| C2 Reproduction (red pre-fix) | PASS | All six new tests compile against the supplied pre-fix source and fail because the drain never finishes, independently confirming the reported stall (`reviewer-red.log:198`; target `crates/custodian/src/retirement/marks.rs:484`). |
| C3 Change | PASS | The change stays within removed generations/chunk lists and the approved rollback clarification; retained-part protection remains exercised (`brief.md:43`, `patch.diff:558`, `reviewer-green.log:18`). |
| C4 Verification (red→green) | PASS | The independent rerun passes all 160 tests in the three changed suites; the frozen full CI log also ends successfully (`reviewer-green.log:39`, `reviewer-green.log:168`, `reviewer-green.log:180`, `gate-logs/C4-ci.log:6754`). |
| C5 Causal adequacy | PASS | Durable evidence survives obligation progress, including damaged-record and reclaiming-mark revisits; mutation triage leaves no actionable survivor (`patch.diff:577`, `patch.diff:744`, `reviewer-green.log:173`, `reviewer-mutants-analysis.md:9`). |
| T1 Structure | PASS | The existing metadata trait, settlement codec, and GC settlement actor support the new writer without widening backend dependencies or introducing another record format (`patch.diff:174`, `patch.diff:439`, `patch.diff:744`). |
| T2 Shape | PASS | The sole added test compiles before the fix; formatting, documentation lint, and spelling checks pass, and living architecture documentation covers the behavior (`patch.diff:1364`, `patch.diff:2441`, `reviewer-scanners.log:3`). |
| T3 Runtime | PASS | Grace, byte preservation, bounded batches, retained-part holds, and unrelated-lease progress pass executable checks; stamps retain the existing clock source (`reviewer-green.log:15`, `reviewer-green.log:22`, `reviewer-green.log:36`, `reviewer-green.log:180`; target `crates/custodian/src/retirement.rs:1007`). |
| T4 Contribution | PASS | All 14 affected paths were checked against merged history and all 31 closed/unmerged PRs; no rejected version of this fix was found; contribution drafting is N/A until publish (`reviewer-prior-art.log:1`, `reviewer-closed-prs.json:1`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The threat-model evidence now distinguishes deterministic drain tests from the settled #660 simulation deferral; the approved rollback scope adds no new compatibility rule (`patch.diff:126`, `patch.diff:626`, `patch.diff:2489`; target `AGENTS.md:217`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept operator repair as the recovery boundary — the damaged fragment intentionally remains protected until its mark is corrected while other reclamation proceeds (`brief.md:23`, `brief.md:55`). |

No implementation finding remains after the independent review. The evidence supports the requested isolation and grace behavior; fitness-to-purpose remains a human decision.

- **Executable verification:** the new test target produced six behavioral failures before the fix and six passes afterward. Adding `multipart_retirement_marks` and `oversized_value_readers` produced 160 passes total. These runs used real in-memory redb and the production removal/reconciliation paths; the failure was demonstrated in the same fixture used for green. The command was `cargo test --offline --locked -p wyrd-custodian --test unreadable_mark_on_an_owed_position --test multipart_retirement_marks --test oversized_value_readers`; the red run selected only the new test and retained the original production source. Formatting, docs lint, and spelling were also rerun. The frozen logs substantiate full CI, 94.8% instrumentable-line coverage, three clean review passes, and TiKV/server feature compilation (`gate-logs/C4-ci.log:6754`, `gate-logs/C4-diff-cov.log:1158`, `gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:213`). Those broader gates were adjudicated from their logs, not claimed as independently rerun.
- **Target-state caveat:** the supplied target was a shared worktree at `6ee83b6`, with unrelated edits and a Git directory outside the review sandbox. It lacked #1180 context present in the patch base. It was left untouched. Red/green ran in an archive inside this review directory; the #1181 code applied cleanly. Available patch-preimage blobs supplied the differing documentation and custodian comment context for subsequent checks. All custodian files/tests and changed documentation were verified against their exact patch postimage hashes after mutation testing. The inherited core metadata import/comment difference remains documented in `reviewer-target-state.log:1`. Patch-specific citations therefore use `patch.diff`; source citations explicitly marked “target” refer to the supplied checkout. This mismatch is not a patch defect or a C4 failure.
- **Mutation evidence:** the configured C5 row was pending for the settled round and supplied no result. Independent `cargo mutants --in-diff` work examined 34 candidates: 25 caught by tests, four equivalent under the independent read/batch bounds, and five type-invalid. Warning-only build rejections were rerun with standard lint capping. The one audit-event survivor from the three selected suites was then caught by the existing `vacated_mark_settlement` suite. The arithmetic equivalence rationale and evidence are recorded in `reviewer-mutants-analysis.md:1`; this does not relabel the harness's pending row as a completed gate.
- **Contribution and operating judgment:** the filename audit of all closed/unmerged PRs found only #647 overlapping; its maintainer closed that broad segmented-storage proposal because it needed splitting, not because this recovery approach was rejected ([closure discussion](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571); `reviewer-closed-prs.json:277`). T4 contribution-artifact validation is **N/A**: the PR description is deliberately drafted after Check and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). The brief declares no external dependency, and compilation used the actual Rust toolchain. The #660 deferral is settled and accurately disclosed. Observe settlement-record persistence in the next Tier-2 kill/reconstruct campaign; this metadata change does not warrant a separate Tier-1 disk-fault campaign (target `AGENTS.md:78`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1181

**Verdict: the core fix is not refuted.** I found one gap in a claim the new test makes, and one limit on criterion (d) that a human should accept or reject.

How this was checked: I applied `patch.diff` to its base (`6c64510`) in a scratch clone and ran everything there. `$PDCA_TARGET` itself is checked out at another commit (`6ee83b6`) with unrelated edits, and the docs hunks do not apply to it. Line numbers below are for the patched source.

## Findings

- NEEDS-HUMAN [impl] — **The new test claims criterion (d) for a case where it fails, and its case table leaves that case out.** The header of `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:22-27` says (a)–(d) also hold when the drain's settlement record is damaged between two steps, for a position that a later step reads again. The table at `:1051-1054` runs only two combinations: `LongAfter`/`Clear` and `InsideTheDrain`/`OldReclaiming`.
  - **Failing case:** I ran the three missing repairs through the patch's own helper: `an_overwrite_beside(DamagedInTheDrain(Undecodable), Segmented, [(InsideTheDrain, Clear | OldLegacy | OldStructured)])`. All three fail at `:950`, "it goes too". The `OldReclaiming` control passes.
  - **What happens:** the operator repairs the mark, so the next step takes arm (b) or (c), writes a fresh mark and never looks at the damaged `vacated:` record. The obligation finishes. GC's swap requires that record to be absent (`crates/custodian/src/gc.rs:795`), so the fragment, its mark and the damaged record were all still there 500 graces later. They went only once the record was cleared by hand as well.
  - **Severity: low.** It takes two damaged rows, it holds only that one fragment, and GC names the record. `crates/custodian/src/retirement/marks.rs:80-83` documents the behaviour as intended, so the code comment and the test header contradict each other.
  - **Fix, either way:** correct the header and add a test that pins the real outcome (kept, named, gone once the record is cleared). Or delete the record when a fresh mark is written, as a mover's pre-mark already does (`crates/custodian/src/premark.rs:572`). The second option adds an operation per mark, so `MARKS_PER_STEP` would have to shrink.

- NEEDS-HUMAN [human] — **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:
  - **An unrelated obligation held for a human** (an untrusted placement in another chunk list). Object A drained and its damaged mark was cleared. After 200 graces its fragment and `vacated:` row were still there, while its two sibling fragments were gone.
  - **Healthy traffic only.** With one new removal landing before each GC pass and draining normally afterwards, the fragment was still there after 200 graces. In the deployed step GC runs before the retirement leg (`crates/custodian/src/reconciliation.rs:167`, `:214`), so a store with at least one routed removal per interval can starve settling indefinitely.
  - **Why it needs a decision:** `06-runtime-view.md:88` accepts this wait as extra care over a record an older custodian left. That reason does not cover a record the drain wrote, which names its own obligation. A mover settles its own record at once, but a drain never does, so GC is the only way out for these records. The new sentence at `06-runtime-view.md:96` ("it goes when its grace, counted from the drain, is over") does not mention the wait.
  - **Options:** accept the limit and say so at `:96`. Or, for a record whose event is a retirement token, wait only for that token's own obligation, as GC already does for marks (`retirement_draining` in `gc.rs`). The second option narrows a rule #1311 set, so it is not the builder's call alone.

## Unwarranted claim, no action required

- `crates/custodian/src/vacated.rs:227` cites ADR-0045 decision 3 as "a malformed record is never acted on". The ADR says "never act on **or rewrite** a malformed record" (`docs/design/adr/0045-metadata-validation-boundaries.md:58`), and `Debt::supersede` does rewrite one. The behaviour is defensible: the pre-mark at `premark.rs:572` already deletes such a record, and leaving it in place brings back the leak or the deadlock found in round 1. Only the citation is incomplete. The old bytes are lost, because the audit event carries the decode fault and not the value.

## Attempted and could not refute

- **The red→green proof.** Reproduced. With `crates/*/src` reverted and the test kept, 6 of 6 fail, all at `:890` "the drain never finishes". With the fix, 6 of 6 pass, and so do all 31 tests in `multipart_retirement_marks`. The test drives the production writers, `reconcile_step` and the real orphan-identity cleanup. All six red failures stop at the drain assertion, so the red run shows (a) failing on the base, not (b), (c) or (d) separately.
- **The round 1 deadlock** (a `reclaiming` mark beside a damaged record). It no longer occurs: the drain leaves its own record and goes on.
- **Races with GC or an operator between a step's read and its commit.** I traced these by reading, not by running them. The drain's record is written with no precondition on the mark, but the commit requires the obligation. In each ordering I tried, either the record or a mark at least as young still protects the fragment. Seeded simulation is deferred to #660, which is settled.
- **Other repair timings.** Every repair at every timing passed for a record damaged before the drain (segmented) and an old record (flat), as did every repair during or after the grace for a record damaged inside the drain.
- **Step bounds.** An owed position costs two reads and one operation, so the read budget runs out before the operation budget can.
- **Weak assertions.** The `C5-mutants` row is still pending, so I ran two narrow sweeps, one after the other, over the new drain functions: 26 mutants, 13 caught, 9 unviable, 4 missed. The four missed are all in the budget arithmetic at `marks.rs:733-734`. They are equivalent, because neither the operation nor the byte budget can bind there. The settled-round gate will probably list them, and they need no new test.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the patch against the read-only target source, including settlement/GC interactions, cursor progress, batch budgets, retained-record holds, and regression assertions. Frozen gate evidence reports passing CI, six red-before/green-after regressions, and 94.8% instrumentable diff coverage. Tests were not re-run; the explicit seeded-DST deferral to #660 was treated as settled.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata retirement/orphan/settlement ledgers, commit point, audit log; boundaries: custodian delete authority, zonal metadata/coordination, D-server storage, and operator repair (§14.1–§14.2).

- No security findings in this diff. The handoff to per-position settlement records preserves the obligation's atomic commit precondition (`crates/custodian/src/retirement.rs:1024`) and uses the existing drain clock (`crates/custodian/src/retirement.rs:1004`). GC's settlement-presence checks and grace-conditioned settlement retain fail-closed deletion (`crates/custodian/src/gc.rs:891`, `crates/custodian/src/gc.rs:1000`, `crates/custodian/src/vacated.rs:239`): §14.5 Premature GC, Torn write / half-commit, and Clock skew. Unreadable orphan marks and retained-part holds remain protected; no new dependency, transport, credential, or tenant-access surface is introduced.
- Abuse-case evidence remains aligned with §14.6–§14.7. The patch updates `docs/design/architecture/14-threat-model.md:154` to distinguish the new deterministic drain regression from seeded simulation deferred to #660; that settled deferral is not a new finding. Frozen `C4-verify` evidence reports all six new tests green with the fix and red without it; `C4-ci` also reports the retained-part and existing settlement regressions passing.

Reading review only: no builds or tests were run, and the target was not modified. Advisory only; no acceptance decision.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 4 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | After the operator repairs the mark, the fragment is reclaimed only when a GC pass finds no retire:bytes: obligation anywhere in the store, so one held obligation or a steady stream of deletes can starve it indefinitely. | crates/custodian/src/vacated.rs:445-453 | check-advisory-adversary \(also deferred HUMAN finding, vacated.rs:413-421 / gc.rs:2258-2261\) |
| IMPL | P2 | The new test's header claims criteria \(a\)–\(d\) hold when the drain's settlement record is damaged mid-drain, but its case table omits the Clear/OldLegacy/OldStructured repairs, and those three fail. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:22-27 | check-advisory-adversary |
| HUMAN | P2 | Criterion \(d\) is not met when an operator puts an old mark in place before the drain reaches the position: GC judges it by its old stamp and can delete the fragment at once. | crates/custodian/tests/unreadable\_mark\_on\_an\_owed\_position.rs:193-194 | deferred HUMAN finding / build-notes §For the human 3 |
| HUMAN | P2 | Debt::supersede overwrites a settlement record it cannot read, although ADR-0045 decision 3 says maintenance loops never act on or rewrite a malformed record. | crates/custodian/src/vacated.rs:219-234 | deferred HUMAN finding / check-advisory-adversary |
| IMPL | P3 | The code comment cites ADR-0045 decision 3 as only 'never acted on' and omits 'or rewrite', so the citation understates the ADR. | crates/custodian/src/vacated.rs:227 | check-advisory-adversary |
| IMPL | P3 | An earlier finding called the #1182 rollback correction a separate, overbroad compatibility change. | brief.md:49-52 | open-items \(plan-review finding\) |
| HUMAN | P3 | Three surviving progress-condition mutants in finish: an earlier round asked whether they are equivalent or need a regression test. | patch.diff:660 | deferred HUMAN finding \(C5 Causal adequacy\) |

Proposed follow-up issues (IMPL P3):

* Quote ADR-0045 decision 3 in full at Debt::supersede and note the deliberate deviation
* Confirm orphan\_identity.rs rollback comment matches section 8.7 wording exactly

Notes: All gating gates pass, red→green is reproduced independently \(6/6\), and the reviewer and two advisory reviewers find no implementation defect in the core fix, so criterion \(d\) holds as tested. It holds only in a store with a single obligation: in a store with other or continuous obligations the repaired fragment may never be reclaimed, which is the HUMAN P1 item. The C5 mutants gate is still pending for the settled round; the adversary expects it to report the four budget-arithmetic survivors at marks.rs:733-734 and argues they are equivalent. The builder also discloses a pre-existing limit: if damage happens after the drain has passed a position for good and an operator clears both rows, nothing names the fragment. The patch is large \(192 KB across 14 files\) after 2 auto-iterations.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Accept operator repair as the recovery boundary — the damaged fragment intentionally remains protected until its mark is corrected while other reclamation proceeds (`brief.md:23`, `brief.md:55`).
- [ ] **The new test claims criterion (d) for a case where it fails, and its case table leaves that case out.** The header of `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:22-27` says (a)–(d) also hold when the drain's settlement record is damaged between two steps, for a position that a later step reads again. The table at `:1051-1054` runs only two combinations: `LongAfter`/`Clear` and `InsideTheDrain`/`OldReclaiming`.
- [ ] **After the operator repairs the mark, the fragment is reclaimed only if a GC pass finds no `retire:bytes:` obligation anywhere in the store.** `crates/custodian/src/vacated.rs:445-453` leaves every settlement record in place while any obligation is present. The brief asked for this rule to be checked against the new use. Criterion (d) has no such condition, and every test here uses a store with a single obligation. Two runs show the effect:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **Separate, overbroad compatibility change.** `brief.md:49-52` adds a correction “left over from #1182” and requires saying that no older custodian may run “on a store a newer one has used.” The supplied #1181 thread asks for an escape from the unreadable-mark retirement hold, restored expired-lease reclamation, and a red-before-fix test (`notes.json`, “Done when”); this compatibility correction is independently shippable. Moreover, the cited architecture rule is narrower: “Until the first production release, no custodian older than this record may run on a store once one may exist” (`$PDCA_TARGET/docs/design/architecture/08-crosscutting-concepts.md:95`), specifically the settlement record. That restriction is already documented at `$PDCA_TARGET/crates/custodian/src/vacated.rs:43-49` and `crates/custodian/src/orphan_identity.rs:162-164`. Remove the #1182 cleanup from this brief, or explain why this fix requires it and preserve the existing record-specific, pre-release restriction instead of introducing a blanket downgrade prohibition.
- [ ] **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
- [ ] C5 Causal adequacy — Decide whether three surviving progress-condition mutants are equivalent in reachable drain states or require a regression — the full 933-test suite does not distinguish them, so that part of the causal evidence remains unsettled (`patch.diff:660`, `review-mutants-full.log:8`).
- [ ] **Criterion (d) fails while any other bytes obligation is present** (`crates/custodian/src/vacated.rs:413-421`, post-patch 445; `crates/custodian/src/gc.rs:2258-2261`). The drain now hands the damaged position to `settle_all`, which settles nothing while *any* `retire:bytes:` row exists, whatever that row names.
- [ ] **The drain overwrites a settlement record it cannot read, which the ADR forbids as written** (`Debt::supersede`, post-patch `crates/custodian/src/vacated.rs:219-234`; `docs/design/adr/0045-metadata-validation-boundaries.md`, decision 3: maintenance loops must "never act on or rewrite a malformed record").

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — **The new test claims criterion (d) for a case where it fails, and its case table leaves that case out.** The header of `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:22-27` says (a)–(d) also hold when the drain's settlement record is damaged between two steps, for a position that a later step reads again. The table at `:1051-1054` runs only two combinations: `LongAfter`/`Clear` and `InsideTheDrain`/`OldReclaiming`.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
