# Result — issue 1311 / vacated-mark-settlement-survives-a-crash

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: when a repair or evacuation moves a fragment, its commit also marks the position it
  vacates, so GC keeps the old bytes for a grace period. If the store refuses to return the mark that
  is already there, the move lands without marking the position (`crates/custodian/src/premark.rs:607`)
  and settles the mark in a second commit (`settle`, `:655`). Nothing durable says the second commit
  is still owed. So the vacated fragment can lose its grace, or never be reclaimed, when:
  - the refused mark was replaced or cleared before the move landed, and the pass stops between the
    two commits;
  - a GC pass overlaps the two commits, after the mark was replaced by an old one;
  - the mark is **still refused** when `settle` reads it (`:676`), and an operator later clears it or
    writes an old one. This needs no crash and no race: it is the ordinary repair of a damaged mark.
- Success criterion: however a move ends, the fragment it vacates keeps its whole grace, counted
  from the move, and is reclaimed after it. `crates/custodian/tests/vacated_mark_settlement.rs`
  passes, RED on the base and GREEN with the change. It drives `reconcile_step` over a wrapper on
  in-memory redb that refuses values over 100,000 bytes, for both movers (a reconstruction and a
  rebalance):
  (a) **the pass stops between the commits:** another writer replaces the refused mark with one whose
  grace is long over, or clears it, just before the move lands. Every store call after the move's
  commit then fails, until the pass has ended. The same with the move's commit landing but answering
  `CommitUnknownResult`. Later passes run on a healthy store: one millisecond before the grace ends
  the fragment is still there, and after it the fragment and its mark are gone;
  (b) **the operator repairs the mark after the pass:** the mark is still refused when the pass ends,
  and is later cleared, or replaced by an old one. Same guarantee;
  (c) **while the mark stays refused:** the move still lands, the mark is unchanged byte for byte, the
  fragment is kept however long that lasts, and the mark is named to the operator;
  (d) **the fragment moves back first:** after (a) with the mark cleared, a second move returns the
  fragment to the position before anything has settled it. GC never deletes it, past the grace
  included, and no mark is left on the position. This holds in every order under
  `ExpiredPendingPolicy::Defer`, the default, and under `Reclaim` when no GC pass overlaps the second
  move; that overlap is #1314 (Scope);
  (e) **nothing is left over:** at the end of (a), (b) and (d) the store holds no row it would not
  hold after the same move with a readable mark;
  (f) **an expired lease does not cut the grace short:** the chunk still holds an expired `pending:`
  entry and GC runs under `Reclaim`. The mark is cleared, or replaced by an old one, just before the
  move lands. A GC pass then starts, and the move's second commit lands inside it. Run it once for
  each store call the pass makes, the commit landing just before that call. Every time the fragment is
  still there one millisecond before the grace ends, and gone after it.
  Seeded simulation (`crates/dst/tests/custodian.rs`, the property at `:9393`) gains two arms: the
  pass stops between the commits, and a GC pass overlaps them, starting anywhere from before the move
  lands to after the mark is settled. Both stay under `Defer`: under `Reclaim`, a pass that starts
  before the move lands can meet #1314. Its coverage leg shows that both windows are reached.
  `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the window in which a vacated fragment's grace is owed but nothing durable says so, for
  the committed movers, together with everything that may then delete the fragment or reuse the
  position. / out of scope: withholding the move when the mark is refused (#1281 rejected that: a
  damaged chunk would stay unrepaired); overwriting a mark that is still refused; the staged
  re-place's own vacated marks, which it withholds on (`reconstruction/staged.rs:350`); an in-place
  repair behind a late commit (#1100); settling the pre-marks of aborted moves (#825); a new
  `MetadataStore` operation; whether a fragment under a mark that stays unreadable should be reclaimed
  without an operator (#811 would change that rule; (c) keeps today's); a GC pass
  under `Reclaim` that deletes a fragment some move has just **placed** (#1314: it happens on the base
  with any move and any mark, so a durable settlement cannot close it); making stores refuse (#1282).

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran, 12 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 93.7% — 356 of 380 instrumentable changed lines executed (floor 80%); 380 of 1403 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.91s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Advisory: #1311’s durable vacated-mark settlement passes its regression suites, but a delayed older-custodian adoption can still cause GC to delete a live fragment.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, eventual reclamation, withheld double-refusal moves and the #1314 exception are explicit, falsifiable requirements; `brief.md:16`, `brief.md:66`, `brief.md:85`. |
| C2 Reproduction (red pre-fix) | PASS | Removing production changes preserves compilation and produces 12/16 failing regressions, including early reclamation; both focused DST tests also fail on base production; `reviewer-red.log:116`, `reviewer-dst-red.log:10`, `crates/custodian/tests/vacated_mark_settlement.rs:651`. |
| C3 Change | PASS | The patch stays within the authorized settlement, mover, GC, regression and documentation surfaces, including the carry-forward corrections; `crates/custodian/src/premark.rs:641`, `crates/custodian/src/vacated.rs:369`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |
| C4 Verification (red→green) | PASS | Restored production passes all 16 regressions within 889 passing custodian tests, and both focused DST tests pass; the additional counterexample is adjudicated under C5; `reviewer-custodian.log:1150`, `reviewer-dst-restored.log:12`, `gate-logs/C4-ci.log:6420`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close the late older-adoption window: settlement trusts an outdated placement snapshot and can authorize deletion of a now-live fragment under Defer; `crates/custodian/src/vacated.rs:377`, `crates/custodian/src/gc.rs:845`, `reviewer-handoff-probe.log:7`. |
| T1 Structure | PASS | The shared key protocol remains in core and settlement uses the existing MetadataStore seam without introducing a concrete backend dependency; `crates/core/src/metadata.rs:467`, `crates/custodian/src/vacated.rs:56`. |
| T2 Shape | PASS | Canonical mark encoding, namespace separation and current architecture documentation support the new persisted record; `crates/core/tests/multipart_keys.rs:595`, `crates/custodian/src/vacated.rs:149`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |
| T3 Runtime | PASS | Settlement bounds page memory and progresses past damaged records; reclaim batches account for the added precondition, and lifecycle stamps retain the supplied clock; `crates/custodian/src/vacated.rs:70`, `crates/custodian/src/vacated.rs:393`, `crates/custodian/src/gc.rs:222`, `crates/custodian/src/premark.rs:660`. |
| T4 Contribution | FAIL | The required batched review has one unresolved data-loss finding, independently corroborated here; its disposition remains incomplete; `gate-logs/T4-batch-review.log:13`, `reviewer-handoff-probe.log:7`. |
| T5 Judgment | NEEDS-HUMAN | Confirm the recorded path-based prior-art search covered merged and closed/rejected work sufficiently: the brief attests it, but the supplied target contains only a synthetic base commit and cannot establish that history; `brief.md:94`, `reviewer-prior-art.log:1`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the grace/reclamation guarantee after C5 is resolved and explicitly accept the pre-production format/rollback boundary and #1314 exception; `brief.md:66`, `brief.md:151`, `docs/design/architecture/08-crosscutting-concepts.md:93`. |

Source citations beginning `crates/` or `docs/` refer to the supplied `$PDCA_TARGET`; the other citations refer to evidence in this review directory. The supplied patch applies exactly in reverse to that target. No stale-target caveat applies.

The remaining implementation defect is a live-fragment deletion during an older mover’s delayed adoption. `settle_all` checks the reference sets read earlier by GC, then commits a batch requiring only the settlement record and orphan mark (`crates/custodian/src/gc.rs:581`, `crates/custodian/src/vacated.rs:364`, `crates/custodian/src/vacated.rs:215`). Its safety argument assumes every return mover deletes the settlement record during pre-marking (`crates/custodian/src/vacated.rs:306`). The older protocol does not perform the newly added delete at `crates/custodian/src/premark.rs:568`.

The independent probe prepares the return mover’s adoption before GC starts, after its destination pre-mark and fragment copy have completed. GC reads the old placement; the adoption then returns the fragment and consumes its pre-mark, leaving the old settlement record. Settlement subsequently finds no mark, installs the expired stamp and removes the record. The same GC pass, still using its earlier placement snapshot, reclaims the now-live fragment. Under `ExpiredPendingPolicy::Defer`, this happened at two of eleven tested landing points; the current-protocol control survived all eight of its landing points (`reviewer-handoff-probe.log:6`). The probe has no expired pending lease, so this is outside the deferred #1314 expired-lease failure.

This probe runs the supplied production GC and real in-memory redb. Its wrapper models the older mover by preserving `vacated:` records when applying the return mover’s pre-mark; an actual older binary was not run. A second probe also reproduces the absent → pre-mark → absent interleaving after GC has constructed its settlement batch (`reviewer-older-probe.log:15`). The defect therefore needs a settlement precondition that protects the placement observations, or an enforced exclusion of outstanding older adoptions, plus a regression for the delayed adoption. The existing older-custodian test starts after the return has completed and cannot expose this window (`crates/custodian/tests/vacated_mark_settlement.rs:1323`).

Reproduce the delayed-adoption counterexample from this review directory:

```sh
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1311-build" \
TMPDIR="$PWD/pdca-reviewer-1311-tmp" \
cargo test --offline --manifest-path pdca-reviewer-1311-probe/Cargo.toml \
  reviewer_older_adoption_already_sent_at_handoff -- --nocapture
```

The verification evidence supports the supplied test claims, with these boundaries:

- **PASS — independent red→green:** stashed tracked production changes while retaining the regression test, observed 12 failures and four passes, restored the patch, then ran the entire custodian suite: 889 passed, zero failed, one ignored. Separately retained the changed DST tests while stashing production: both failed on base and both passed after restoration. The DST base failures occur before the overlap-specific cases, so they do not independently establish each simulation arm’s sensitivity (`reviewer-red.log:116`, `reviewer-custodian.log:1150`, `reviewer-dst-red.log:10`, `reviewer-dst-restored.log:12`).
- **PASS — independent source checks:** `git diff --check` and the documentation linter passed. All 22 core key tests passed (`reviewer-core-keys.log:126`).
- **PASS — frozen C4-ci evidence:** the log records formatting, clippy, build, tests, dependency checks and simulation checks, ending with all checks passed (`gate-logs/C4-ci.log:6420`). Full CI was not independently rerun: this sandbox lacks cargo-fmt (`reviewer-fmt.log:1`). This is a host limitation, not a patch defect.
- **PASS — frozen coverage evidence:** 356/380 instrumentable changed lines executed, 93.7%; 1,023 changed production lines were unscored. This does not establish coverage of every changed line (`gate-logs/C4-diff-cov.log:1374`).
- **PASS — frozen TiKV compilation evidence:** both requested feature selections completed clippy; this establishes compilation, not a live-service exercise (`gate-logs/host-tikv.log:1`, `gate-logs/host-tikv.log:213`). The brief declares no external dependency, and the refusal wrapper demonstrably exposes the original failure.
- **FAIL — frozen T4 review:** the single reported finding is corroborated by the probes above, rather than accepted from the verdict alone (`gate-logs/T4-batch-review.log:13`).
- **N/A — T4-contribution:** contribution artifacts are intentionally absent at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **N/A this round — mutation gate:** the row is pending for the settled round; no mutation result is claimed (`check-gates.json:69`).

The capability-probe smell-test does not fire: the added guards inspect durable record state rather than hide a capability/load-time failure. The reported #1314, #1100 and other tracked deferrals remain settled. Restore still retains referenced/displaced copies and skips pending chunks when adding marks (`crates/custodian/src/restore.rs:824`, `crates/custodian/src/restore.rs:859`). Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this durability change, as the standing rubric requests; those non-gating campaigns were not run here.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1311

The core fix held. I found one real data-loss case, which is the T4 gate's blocking finding, now reproduced. I also found one policy question for a human and one gap in the tests. Every probe and mutation ran in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/vacated.rs:377`: **GC can delete a live fragment that the base keeps.** This is the T4-batch-review blocking finding, and it is real, so do not reject it as noise.
  - **Case:** `Defer` policy. A move left a settlement record stamped `T0`, the mark is cleared, and the grace has passed. A GC pass reads the placements. An older custodian then moves the fragment back: it pre-marks, copies, adopts and deletes its pre-mark, but does not know about `vacated:`.
  - **Failure:** `settle_all` finds the record present and the mark absent. It writes a mark stamped `T0` on a position the placement now names. The same pass reads that mark in its window, finds it past its grace, and deletes the fragment.
  - **Evidence:** I landed the older move before each of the pass's store calls in turn. With the patch, 4 of 11 landing points lost the live fragment (before calls 4 to 7). On base production code, none of 7 did.
  - **Unwarranted claim:** `vacated.rs:306-310` ("A mark is never written on a position a placement names") holds only if every mover deletes the record. `docs/design/architecture/08-crosscutting-concepts.md` says the same of an older custodian's leftover record, and the brief's §5 says an older custodian "behaves as today".
  - **A fix that worked in a trial:** a pass does not start reclaiming under a mark it settled itself. It holds that fragment (`Partial`), and the next pass reads the placements again. The live fragment then survived all 11 landing points, and every wyrd-custodian test still passed. The stale mark does stay on the named position; see the next finding.

- NEEDS-HUMAN [human] — `crates/custodian/src/vacated.rs:35-47`: **decide whether old and new custodians may alternate or overlap, as in a rolling upgrade or a rollback.** The module says a leftover record "never costs the fragment its grace". Two cases break that, and the fix above closes neither:
  - **An older custodian makes the next move off the position.** `:44-45` assumes the next mover knows about records. Take a leftover record stamped `T0`, and an older custodian that vacates the position ten graces later over a mark that does not decode. An operator then clears the mark. GC settles on `T0` and deletes the fragment 1 ms after the move. Under `Defer` the base keeps it, so this turns a leak into an early delete.
  - **The stale mark left on a named position** in the first finding breaks what the orphan-identity marker relies on (`crates/custodian/src/orphan_identity.rs`, "What the certification rests on"). By reading, not reproduced: a later Complete supersede would be judged on that old stamp.
  - **Options:** declare in the PR that custodian versions must not alternate or overlap once a record exists (ADR-0050 decision 7), or have GC stamp the settled mark with its own clock. The second contradicts Design §3 ("write the mark the record carries") and keeps some fragments longer than leg (b) allows.

- NEEDS-HUMAN [impl] — `crates/custodian/src/vacated.rs:176`: **several preconditions this patch depends on have no test.** I removed each one alone, and all 889 wyrd-custodian tests still passed. The first three also passed both `unreadable_vacated_mark` simulation legs at 50 seeds; I did not run the simulation for the last.
  - **`require_absent(vacated:<P>)` in `Debt::owe` (`:176`).** Without it, a refused record that lands between the adoption's read and its commit is overwritten, which the sign-off forbids ("Never rewrite either value"). `h_a_refused_record_changes_under_a_move` does create that schedule, but `crates/custodian/tests/vacated_mark_settlement.rs:1291-1293` leaves the loop without an assertion when the move has landed. Assert there that the move did not land over the refused record.
  - **The pin on a mark as young as the move, in `Debt::settling` (`:203-207`).** Without it, a mark cleared between the read and the commit leaves neither record nor mark, so the fragment is never reclaimed.
  - **The pin on a `reclaiming` mark (`:211`).** It has the same gap.
  - **Deleting the record at a fragment rebuilt in place** (`crates/custodian/src/premark.rs:568`, `crates/custodian/src/reconstruction/staged.rs:582`). Skipping that delete for in-place destinations fails nothing, although `premark.rs:539-541` says it matters.

## Tried to refute, could not

- **Red→green evidence.** I re-ran the new test file with the fix: 16 of 16 pass, through the real `reconcile_step`. For the red leg I relied on `gate-logs/C4-verify.log`, where 12 of 16 fail for the stated reasons. The four that pass on the base are leg (c) and the three (d) tests, so (d) guards against regressions and is not red→green proof.
- **Simulation arms.** Both legs pass with the patch and fail on base production code. The GC-overlap arm now detects something of its own: with the record check removed from GC's swap (`crates/custodian/src/gc.rs:781`), the coverage leg fails on an overlap schedule. The 50-seed campaign leg does not.
- **Order of reads in the expired-lease delete (`gc.rs:976-984`).** Reading the mark before the record fails `f_the_mark_changes_during_a_gc_pass`.
- **The mover's own second commit.** Dropping its placement precondition fails four existing tests. Ignoring a record that has already gone fails both simulation legs.
- **Position named again by custodians that all have this patch.** Every mover I found that repoints a placement deletes the record in its pre-mark, so I found no failing order there.
- **Slow settling under constant removals.** With one obligation always present, a record was still unsettled after 199 graces. No bytes are lost, the sign-off asked for this hold, and `06-runtime-view.md` documents it, so I do not raise it.
- **Not checked:** the C5 mutation sweep is deferred to the settled round. The mutations above were made by hand, one at a time.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/vacated.rs:377`: Clarify whether older movers may remain in flight when the new GC starts. GC can read a placement excluding P, then an older mover can adopt P and delete its pre-mark without deleting `vacated:P`. Settlement subsequently reads the absent mark, writes the old debt's timestamp, and deletes the record; the same GC pass can reclaim the now-live fragment even under `Defer`. The settlement CAS checks the mark and debt, not the placement (`crates/custodian/src/vacated.rs:198`, `crates/custodian/src/vacated.rs:217`). This corroborates the frozen T4 finding. Brief §5 accepts a pre-release format incompatibility; explicitly decide whether that requires quiescing older movers and their outstanding commits before enabling this GC, or whether overlapping versions must be protected by the implementation.

- NEEDS-HUMAN [impl] — `crates/custodian/src/rebalance.rs:953` and `crates/custodian/src/reconstruction.rs:1823`: The new operator messages promise that bytes are kept after GC marks them “for their whole grace,” but GC settles using the original move's timestamp (`crates/custodian/src/vacated.rs:357`). If settlement happens after that grace expires, the same pass can immediately reclaim the fragment. Say that the full grace is counted from the move, without promising another grace period after settlement.

No additional correctness, reuse, simplification, or efficiency findings. Validation used target-source inspection and the frozen gate logs; no builds or tests were rerun, and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, placement/orphan metadata, and the commit point; boundaries: custodian (L4) delete authority ↔ metadata commit authority and D-server storage (§14.1–§14.2).

- NEEDS-HUMAN [human] — **Resolve the mixed-version settlement boundary.** `crates/custodian/src/vacated.rs:377` commits settlement using the record/mark preconditions assembled at `crates/custodian/src/vacated.rs:195`, without fencing the placement snapshot. Safety depends on every mover deleting the settlement record before reusing its position; the patch expressly acknowledges that older custodians do not (`crates/custodian/src/vacated.rs:35`). If an older mover's outstanding adoption becomes visible after GC reads its references, the record can survive over a newly live position. Settlement can then install its expired stamp, and the same GC pass's stale reference set permits reclamation even under `Defer` (`crates/custodian/src/gc.rs:845`). This weakens **§14.5 Premature GC** and exposes a **§14.6–§14.7** coverage gap: the overlapping move-back test uses current movers (`crates/custodian/tests/vacated_mark_settlement.rs:873`), while the older-custodian case starts after the move-back (`crates/custodian/tests/vacated_mark_settlement.rs:1323`). Decide whether to exclude old writers and their outstanding commits through the declared pre-release compatibility break allowed by ADR-0050 decision 7 (`docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:140`), or strengthen settlement's fencing and add a regression asserting that this overlap cannot mark or delete the live fragment. This is a source-supported conditional risk, also reported in the frozen T4 review; it was not executed here.

No other security findings. The patch strengthens grace retention and fail-closed handling without adding dependencies or changing authentication, TLS, tenant isolation, or key handling. Frozen evidence reports CI passing and all 16 settlement tests passing, with 12 failing against reverted production code. This review ran no builds or tests and did not modify the target.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | GC can delete a live fragment: an older custodian's move-back lands after GC reads its placement snapshot, leaves the \`vacated:\` record behind, and settlement then writes the record's expired stamp on the now-named position, so the same pass reclaims it even under Defer. | crates/custodian/src/vacated.rs:377 | T4 batched multi-pass rubric review \(gating\); corroborated by reviewer C5, adversary, code-review and security-review |
| HUMAN | P1 | Decide whether old and new custodian versions may overlap or alternate \(rolling upgrade, rollback, older movers still in flight\) once a settlement record exists, or must be excluded by a declared ADR-0050 decision-7 break. | crates/custodian/src/vacated.rs:35-47 | check-advisory-adversary; check-advisory-code-review; check-advisory-security-review |
| IMPL | P2 | Several safety preconditions have no test: \`require\_absent\(vacated:P\)\` in \`Debt::owe\`, the pins on a mark as young as the move and on a \`reclaiming\` mark in \`Debt::settling\`, and the record delete for in-place rebuilds; \`h\_a\_refused\_record\_changes\_under\_a\_move\` also exits its loop without an assertion when the move lands. | crates/custodian/src/vacated.rs:176 | check-advisory-adversary |
| IMPL | P2 | The new operator messages promise the bytes are kept 'for their whole grace' after GC marks them, but GC settles with the original move's timestamp and may reclaim in the same pass. | crates/custodian/src/rebalance.rs:953 | check-advisory-code-review |
| HUMAN | P2 | Size backstop: about 196 KB of production logic across 16 production files, above the 150 KB / 15-file thresholds; the driver recommends iterate-plan and a split. | — | size backstop |
| IMPL | P3 | A stale §6 plan-review item says the expired-lease hold specifies only half of the read order \(debt read versus mark read\). | brief.md:99-102 | open-items \(earlier plan review\) |
| IMPL | P3 | A stale §6 plan-review item says the move-back guarantee includes an existing reclamation race under Reclaim with an expired pending entry. | brief.md:29-31 | open-items \(earlier plan review\) |
| HUMAN | P3 | Confirm that the recorded path-based prior-art search covered merged and closed/rejected work, since the reviewer's target holds only a synthetic base commit. | brief.md:94 | reviewer T5 Judgment |

Proposed follow-up issues (IMPL P3):

* Close stale plan-review row on expired-lease read order \(resolved by brief §2.1\)
* Track Reclaim/expired-lease deletion of a just-placed fragment in #1314

Notes: The gating T4 review is red on one finding, and four reviewers independently reproduced or corroborated it, so it should not be recorded-rejected. The adversary reports a trial fix \(GC holds as Partial any fragment under a mark it settled in the same pass\) that survived all 11 landing points with the suite green; it does not cover the older-vacater case or the stale mark left on a named position, which is why the mixed-version question goes to the human. Not raised as findings: the builder's choice that GC does not wait for a pending removal over a \`reclaiming\` mark \(made defensibly, to avoid a deadlock\), and the still-needed MAX\_BATCH\_OPS follow-up issue already named at sign-off. The C5 mutation gate is pending and contribution artifacts are deferred to publish. The two stale plan-review rows in §6 can be ticked as resolved.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Close the late older-adoption window: settlement trusts an outdated placement snapshot and can authorize deletion of a now-live fragment under Defer; `crates/custodian/src/vacated.rs:377`, `crates/custodian/src/gc.rs:845`, `reviewer-handoff-probe.log:7`.
- [x] T5 Judgment — Confirm the recorded path-based prior-art search covered merged and closed/rejected work sufficiently: the brief attests it, but the supplied target contains only a synthetic base commit and cannot establish that history; `brief.md:94`, `reviewer-prior-art.log:1`.
- [ ] Validation — fitness-to-purpose — Approve the grace/reclamation guarantee after C5 is resolved and explicitly accept the pre-production format/rollback boundary and #1314 exception; `brief.md:66`, `brief.md:151`, `docs/design/architecture/08-crosscutting-concepts.md:93`.
- [ ] `crates/custodian/src/vacated.rs:377`: **GC can delete a live fragment that the base keeps.** This is the T4-batch-review blocking finding, and it is real, so do not reject it as noise.
- [ ] `crates/custodian/src/vacated.rs:35-47`: **decide whether old and new custodians may alternate or overlap, as in a rolling upgrade or a rollback.** The module says a leftover record "never costs the fragment its grace". Two cases break that, and the fix above closes neither:
- [ ] `crates/custodian/src/vacated.rs:176`: **several preconditions this patch depends on have no test.** I removed each one alone, and all 889 wyrd-custodian tests still passed. The first three also passed both `unreadable_vacated_mark` simulation legs at 50 seeds; I did not run the simulation for the last.
- [ ] `crates/custodian/src/vacated.rs:377`: Clarify whether older movers may remain in flight when the new GC starts. GC can read a placement excluding P, then an older mover can adopt P and delete its pre-mark without deleting `vacated:P`. Settlement subsequently reads the absent mark, writes the old debt's timestamp, and deletes the record; the same GC pass can reclaim the now-live fragment even under `Defer`. The settlement CAS checks the mark and debt, not the placement (`crates/custodian/src/vacated.rs:198`, `crates/custodian/src/vacated.rs:217`). This corroborates the frozen T4 finding. Brief §5 accepts a pre-release format incompatibility; explicitly decide whether that requires quiescing older movers and their outstanding commits before enabling this GC, or whether overlapping versions must be protected by the implementation.
- [ ] `crates/custodian/src/rebalance.rs:953` and `crates/custodian/src/reconstruction.rs:1823`: The new operator messages promise that bytes are kept after GC marks them “for their whole grace,” but GC settles using the original move's timestamp (`crates/custodian/src/vacated.rs:357`). If settlement happens after that grace expires, the same pass can immediately reclaim the fragment. Say that the full grace is counted from the move, without promising another grace period after settlement.
- [ ] **Resolve the mixed-version settlement boundary.** `crates/custodian/src/vacated.rs:377` commits settlement using the record/mark preconditions assembled at `crates/custodian/src/vacated.rs:195`, without fencing the placement snapshot. Safety depends on every mover deleting the settlement record before reusing its position; the patch expressly acknowledges that older custodians do not (`crates/custodian/src/vacated.rs:35`). If an older mover's outstanding adoption becomes visible after GC reads its references, the record can survive over a newly live position. Settlement can then install its expired stamp, and the same GC pass's stale reference set permits reclamation even under `Defer` (`crates/custodian/src/gc.rs:845`). This weakens **§14.5 Premature GC** and exposes a **§14.6–§14.7** coverage gap: the overlapping move-back test uses current movers (`crates/custodian/tests/vacated_mark_settlement.rs:873`), while the older-custodian case starts after the move-back (`crates/custodian/tests/vacated_mark_settlement.rs:1323`). Decide whether to exclude old writers and their outstanding commits through the declared pre-release compatibility break allowed by ADR-0050 decision 7 (`docs/design/adr/0050-upgrade-and-metadata-migration-policy.md:140`), or strengthen settlement's fencing and add a regression asserting that this overlap cannot mark or delete the live fragment. This is a source-supported conditional risk, also reported in the frozen T4 review; it was not executed here.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- [x] **The expired-lease hold specifies only half of the necessary read order.** `brief.md:99-102` requires a keyed debt read after the reference set, while §3 (`brief.md:109-118`) lets settlement atomically write the fresh mark and remove the debt. On the target, GC reads its orphan window before judging individual fragments (`crates/custodian/src/gc.rs:596`, `:782`), and the expired-lease branch deletes without another mark read (`:873-912`). Consequently, a per-position debt lookup during that judgement permits: GC reads no mark; settlement writes the fresh mark and removes the debt; GC reads no debt and deletes inside grace. The cited retirement precedent explicitly requires its obligation read **before the orphan window**, too (`gc.rs:581-584`); `crates/custodian/tests/retirement_routing.rs:2237-2244` describes precisely this failed ordering. Revise §2 to specify a bounded, safe debt-to-mark handoff, and require a regression with an expired pending entry, `ExpiredPendingPolicy::Reclaim`, and settlement parked between those reads. The existing simulation selected for extension uses `Defer` (`crates/dst/tests/custodian.rs:9723`), which cannot exercise this branch.
- [x] **The move-back guarantee includes an existing reclamation race that deleting the debt does not fix.** `brief.md:29-31` promises GC never deletes the returned fragment, §2.2 removes its debt in the return move's pre-mark commit (`:103-105`), and `:146-148` requires an argument covering every ordering with a second move. Consider an unreleased expired pending entry, a state the target explicitly admits (`crates/custodian/src/gc.rs:63-64`): GC revokes it and reads the placement while the fragment is away; the return move then pre-marks, deletes the debt as proposed, and adopts; GC subsequently reads neither debt nor mark. Its earlier reference set excludes this position, so `gc.rs:873-912` deletes the now-live fragment. Moving the debt lookup before the orphan window does not close this schedule. The flat repoint pins the inode, not the pending entry (`crates/core/src/metadata/resolve.rs:1187-1206`), and adoption consumes the destination pre-mark (`crates/custodian/src/premark.rs:592-595`), so lease revocation does not prevent that return. This is an additional protocol problem, not merely durable settlement. Explicitly decide its scope/prerequisite in the brief and require an overlapping return-move test under `Reclaim`; the sequential return case and current `Defer` simulation cannot establish the stated guarantee.
- [x] size backstop — this slice is behaving oversized: production logic is 196 KB, tests 115 KB (threshold 150 KB of logic); patch touches 16 production file(s), 7 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): The settlement-record design is right: keep it. The success criterion holds when every custodian is current. What is left comes from an older custodian on the same store, plus tests and wording. Keep this round small: close the four items below and add nothing else. 1. GC deletes a LIVE fragment when an older custodian's move back overlaps the pass (the red T4 finding; reproduced at sign-off). A record stands, its mark is cleared and its grace is over. GC reads the placements, then an older mover pre-marks, adopts and deletes its pre-mark without deleting the record. `settle_all` (`crates/custodian/src/vacated.rs:377`) writes the old stamp, and the same pass reclaims under it. Under `Defer` this lost the fragment at 4 of 12 landing points; a mover that deletes the record lost none. - Fix: in `reconcile` (`crates/custodian/src/gc.rs:607`), call `settle_all` AFTER `OrphanWindow::read` and `record_resume_point`, not before. A pass then never reclaims under a mark it has just settled. Tried at sign-off: no loss under `Defer` at any landing point, and all 16 tests in `vacated_mark_settlement.rs` passed. The full custodian suite, the simulation and `cargo xtask ci` were NOT run with it, so run them. - Re-argue the read order for the swap, resume and expired-lease arms in `build-notes.md`, and correct the comments that say settling comes before the window (`gc.rs`, the docs of `settle_all`, `06-runtime-view.md`). - Add the regression to `vacated_mark_settlement.rs`: the older move back (pre-mark, then adoption, record left standing) lands before each store call of a GC pass, under `Defer`, and the live fragment is never deleted. Under `Reclaim` the overlap can still meet #1314: leave that out and name it. 2. Mixed versions: ruled out in writing (human's decision). Before the first production release, an older custodian must not run on a store once a settlement record may exist: no rolling upgrade, no rollback, no older move still in flight. Do not build further protection for it. - Why it is needed: item 1 does not close every case. With an old record standing, an older custodian vacates the position over a mark that does not decode; once the mark is cleared, GC settles on the old stamp, and the fragment is gone 1 ms after the move (reproduced; without the record it is kept). Item 1 can also leave the old mark on a position a placement names. - Correct the claims that a leftover record never costs a fragment its grace: `vacated.rs:35-47`, `:306-310`, `orphan_identity.rs:149-166`, `08-crosscutting-concepts.md:93`, and `05-`, `06-`, `14-` and the 0016 note where they say the same. State the rule there, and keep the existing guards, described as extra care and not as support for mixed versions. - Put the rule in the format-change declaration in `build-notes.md` §6, for the PR description. ADR-0050 decision 7 allows a format change by discarding stores if the release notes say so. 3. Safeguards no test guards. Each was removed alone at sign-off, and every wyrd-custodian test still passed. Add a test that fails without each: - `require_absent(vacated:<P>)` in `Debt::owe` (`vacated.rs:176`). `h_a_refused_record_changes_under_a_move` reaches this schedule but leaves its loop with no assertion when the move has landed (`vacated_mark_settlement.rs:1291-1293`): assert there that it did not land over the refused record. - the pin on a mark as young as the move, in `Debt::settling` (`vacated.rs:203-207`). - the pin on a `reclaiming` mark (`vacated.rs:211`). - deleting the record at a fragment rebuilt in place (`premark.rs:568`). The staged twin (`reconstruction/staged.rs:582`) was reported by the adversary only, not checked at sign-off: cover it too. 4. Wording: the `unsettled-vacated-mark` texts (`rebalance.rs:953`, `reconstruction.rs:1823`) promise a whole grace after GC marks the bytes. The grace is counted from the move, so they may be reclaimed as soon as GC marks them. Say that. Out of scope, unchanged: #1314, and adoptions over `MAX_BATCH_OPS` (follow-up issue). Size: kept whole, as the brief already accepts.
- By / date: Eduard Ralph / 2026-12-25

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
