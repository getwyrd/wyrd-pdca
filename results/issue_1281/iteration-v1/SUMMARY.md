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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (110 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.0% — 431 of 449 instrumentable changed lines executed (floor 80%); 449 of 897 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.63s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1281: contain oversized metadata values without stalling custodian maintenance; one vacated-mark concurrency defect needs revision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Containment, preservation of healthy rows, cursor recovery and the preparatory rollout boundary are explicit and falsifiable; `brief.md:8`, `brief.md:30`, `brief.md:41`. |
| C2 Reproduction (red pre-fix) | PASS | Frozen execution shows 55 refusal cases failing with production changes reverted while 55 returned-value cases pass, establishing the intended failure rather than a compilation failure; `gate-logs/C4-verify.log:16`, `gate-logs/C4-verify.log:547`. |
| C3 Change | PASS | The changes address the specified reader surfaces and document their operational consequences; shared core helpers support that scope without introducing a backend implementation; `patch.diff:1`, `patch.diff:260`, `patch.diff:3599`. |
| C4 Verification (red→green) | PASS | Frozen evidence shows 110/110 green and complete CI success; independent pinned-toolchain formatting and spelling checks also pass, with the stale-target rerun limitation documented below; `gate-logs/C4-verify.log:15`, `gate-logs/C4-ci.log:6337`, `reviewer-source-check.log:27`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Restore reader-grace safety when a refused vacated mark changes before adoption: the unguarded move can retain an earlier replacement timestamp and permit premature reclamation (F1); `patch.diff:1513`. |
| T1 Structure | PASS | A shared refusal/row representation preserves dependency direction and lets each reader retain its own protection policy; no new production clock or shared mutable global is introduced; `patch.diff:9`, `patch.diff:721`, `gate-logs/C4-ci.log:5630`. |
| T2 Shape | PASS | All 18 changed Rust files pass independent Rust 1.96.0 formatting checks, all reconstructed files match the patch's resulting blob hashes, and the repository-configured spelling scan passes; `reviewer-source-check.log:1`, `reviewer-source-check.log:27`. |
| T3 Runtime | NEEDS-HUMAN | Accept the preparatory rollout boundary: no shipped backend's actual refusal path was exercised, so runtime evidence rests on redb/simulation wrappers until sibling #674 supplies and validates the real store contract; `brief.md:30`, `brief.md:42`, `patch.diff:3787`. |
| T4 Contribution | FAIL | The frozen batch gate remains red with F1 independently grounded; five other entries are rejected below under explicit scope and tracked deferrals, and contribution-artifact checking is N/A until publish; `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Review the settled-round mutation results, or explicitly accept that evidence remaining unavailable: C5-mutants is pending with no log, so surviving mutants have not been assessed in this round; this is non-gating evidence, not a confirmed defect; `check-gates.json:69`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the operational suitability of contained/held/skipped outcomes and the #1280 → #1281 → #674 rollout after F1 is resolved; automated equivalence cannot decide whether those operator-recovery obligations are acceptable; `brief.md:13`, `brief.md:44`, `brief.md:52`. |

**F1 — Preserve the concurrency protection of a vacated mark.** The new `Vacated::Refused` arm supplies neither a precondition nor a fresh grace mark (`patch.diff:1513`, corresponding to proposed `crates/custodian/src/premark.rs:574`). The claim that leaving the key unwritten costs no safety (`patch.diff:1420`) overlooks another writer replacing that key between the read and adoption.

A concrete interleaving is possible when two committed objects name the same fragment, a case rebalance explicitly supports (`crates/custodian/src/rebalance.rs:327`). A's move reads the oversized vacated mark; B's concurrent unlink replaces it with a normal mark stamped at t1; A's adoption at t2 succeeds because neither A's root nor its destination pre-mark changed. The unlink's inline mark is an unconditional put (`crates/core/src/metadata/retirement.rs:443`). Once A has moved and B is gone, GC can reclaim the old position at t1 + grace (`crates/custodian/src/gc.rs:841`), before the t2 + grace window owed to a reader holding A's old placement has ended. The orphan-identity marker may already be valid, so cleanup need not revisit that replacement.

This also breaks the specified equivalence with a short undecodable value: its exact-byte precondition rejects the same intervening replacement. The existing raced-vacated-mark regression asserts precisely that rejection (`crates/custodian/tests/move_destination_marks.rs:1517`); the new refusal test only leaves the damaged value in place throughout a sequential move (`patch.diff:5237`). Preserve an atomic guard or equivalent durable grace protection, and extend the raced regression to the refusal path. A second unguarded read is insufficient. This is a source-grounded counterexample, not an independently executed integration reproduction; it revisits the unsafe no-pin default in `brief.md:112`.

**Five batch entries are not additional findings.** The three `desired_state.rs` entries ask for reporting that this child's scope explicitly excludes (`brief.md:44`, `brief.md:70`); preserving the existing skip is intentional. The two generic seeded-DST gaps are already tracked: session walking, terminal deletion and competing drainers in #660 (`crates/custodian/src/retirement/sessions.rs:259`), and committed move interleavings in #682 (`crates/custodian/src/rebalance.rs:671`, `crates/custodian/src/reconstruction.rs:1280`). The standing protocol treats those deferrals as settled (`AGENTS.md:215`). F1 concerns newly lost safety, not a renewed demand to complete either deferred campaign. The capability-probe smell-test does not fire: these branches classify a typed data refusal, rather than hide a load-time capability dependency.

**Verification is supported by frozen executions, with a target-state limitation.** `$PDCA_TARGET` is `/home/eddie/wyrd/wyrd.pdca-wt`, at `478d125`; its Git common directory belongs to another checkout, and it lacks prerequisite #1280's `metadata/stored_value.rs`. It is not the promised self-contained, patched disposable copy. The read-only apply check fails on those prerequisite surfaces; this is target lag, not a C4 patch failure. I did not stash, apply changes, or build in that target, and did not open another checkout or `build-notes.md`.

Changed-line citations therefore use `patch.diff`; unchanged-source citations above were checked directly against `$PDCA_TARGET`. For independent syntax/format and spelling checks, I reconstructed only the 19 affected files inside this review sandbox from the patch and its old blob objects in the target repository. Every resulting hash matches the patch. The default stable toolchain lacked rustfmt; rerunning with the repository's pinned 1.96.0 toolchain succeeded (`reviewer-source-check.log:22`). These checks do not substitute for compiling the full prerequisite stack.

| Gate evidence | Assessment | What the captured output establishes |
|---|---|---|
| C4-ci | PASS | Formatting, clippy, build, tests, dependency checks, conformance, statics and DST complete successfully; both new lap-race tests execute; `gate-logs/C4-ci.log:6221`, `gate-logs/C4-ci.log:6246`, `gate-logs/C4-ci.log:6337`. |
| C4-verify | PASS | 110 green; reverted production yields 55 failures and 55 passes; `gate-logs/C4-verify.log:15`, `gate-logs/C4-verify.log:547`. |
| C4-diff-cov | PASS | 431/449 instrumentable changed lines execute (96.0%); 448 additional changed lines are unscored, so this is not 96% of the entire diff; `gate-logs/C4-diff-cov.log:1915`. |
| host-tikv | PASS | Both requested feature-enabled clippy compilations finish; this is compile evidence, not a live TiKV refusal test; `gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`. |
| T4-batch-review | FAIL | Six reported entries reduce to F1 plus five rejected entries under the standing protocol; the frozen gate result is unchanged; `gate-logs/T4-batch-review.log:13`. |
| T4-contribution | N/A | PR-description artifacts are absent by design; the mandatory substantive audit runs at publish; `gate-logs/T4-contribution.log:10`. |
| C5-mutants | NEEDS-HUMAN | Scheduled for the settled round; no execution log is supplied and no survivor verdict can be inferred; `check-gates.json:69`. |

**Prior art was checked by affected file path.** Local merged-history queries cover all 19 paths (`reviewer-prior-art-local.log:1`). I also enumerated all 28 closed, unmerged PRs returned by GitHub and compared their actual changed-file lists, including renamed paths, against those same paths (`reviewer-prior-art-closed.json:1`). Two overlap: [#647 was closed for needing a smaller scope](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), and [#336 was withdrawn as duplicating merged ADR-0035](https://github.com/getwyrd/wyrd/pull/336#issuecomment-4826535816). This child does not reintroduce either the segmented-map monolith or the competing ADR; its instance-local simulation state follows ADR-0035. No unresolved prior-art conflict was found.

The brief declares no external dependencies, but the unexercised production-store integration is explicitly retained in T3 rather than called verified. Tier-2 reconstruction/GC observation is warranted when #674 activates refusal in real stores; this reader-only patch does not itself call for a new Tier-1 disk-fault campaign. No `INTEGRATION.md` was present in the target or supplied inputs, so no additional project-specific human-only checklist could be applied. This report is advisory and does not change deterministic gate outcomes or accept the patch.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1281

**Verdict: the core change holds. One safety claim in it is false, and one new destructive path has a guard that no test covers.**

**What I judged.** `$PDCA_TARGET` is checked out at `478d125`, which predates #1280, so `patch.diff` does not apply there. The patch's base is `117e94b`, the commit the gates' worktree is on. I built that commit plus the patch in a scratch clone made from the target's own object store. `crates/custodian` is identical at both commits. Line numbers below are from the patched tree unless marked "(target)".

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:93-95` says leaving out the vacated mark's pin "costs … no safety … whatever lands on it meanwhile". **That is false, and I reproduced two failures.** A refused mark gets no precondition (`premark.rs:574`), while an undecodable one is still pinned (`:573`; `:560` (target)). I landed another writer's batch on that key between adopt's read (`:554`) and its commit, using rebalance to move a fragment off server 1:
  - **An old stamp lands** (an operator repairing the mark). With an undecodable value the move conflicts, retries and re-stamps, and GC keeps the fragment. With a refused value the move lands, the old stamp stays, and a GC pass at the same clock instant deletes the vacated fragment. Readers of the old placement lose their whole grace window.
  - **The mark is cleared.** With an undecodable value the position is re-marked and reclaimed after grace. With a refused value nothing marks it, and the fragment was still on disk 102 grace windows later.
  - Both break success criterion (a), equivalence. The window is narrow (one read to one commit), but the patch's own event asks an operator to repair this mark, and `inline_marks` (`crates/core/src/metadata/retirement.rs:448`) also writes marks there with no precondition.
  - The brief settles that the move goes on without the pin, and I am not disputing that. A small addition closes both cases: after the commit lands, re-read each mark left behind, re-stamp it under its exact bytes if it is now readable, or write one under `require_absent` if it is gone. I prototyped this; both cases then match the undecodable outcome and all 110 shipped tests still pass. A crash between the two commits would still leave the gap, so the paragraph needs correcting either way.
  - `a_committed_move_leaves_a_vacated_mark` (`crates/custodian/tests/oversized_value_readers.rs:1599`) is sequential, so it cannot see this. This confirms T4's two `premark.rs:574` rows with a concrete case.

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement/sessions.rs:600`: **the only guard on the new delete of a refused owned entry is untested.** That delete no longer requires the entry's bytes, only the session record. I removed `self.pins_session = true` and every `wyrd-custodian` test still passed.
  - The guard does work. When the upload's session record goes back to `Open` just before the commit (as a restore could do), the refused entry survives with the guard and is deleted without it. In that state the entry protects a live upload's staged bytes.
  - `the_owned_walk_retires_an_entry_by_its_chunk` (`oversized_value_readers.rs:2434`) never changes the session under the delete. The file's existing `raced` hook can do it in a few lines.
  - The simulation suite does not cover it either: only `lap_rows` (`crates/dst/tests/custodian.rs:8782`) refuses values. The rubric asks for seeded Tier-0 coverage of a new destructive path, so T4's `sessions.rs:600` row stands.

- NEEDS-HUMAN [human] — `crates/custodian/src/desired_state.rs:173`: **three of T4's six blocking rows ask for something the brief rules out**, so sending them back to Do cannot clear the gate. They object that a refused drain record is skipped silently. The brief says `draining_servers` "skips silently today and keeps doing so" and puts reporting it out of scope.
  - The effect is real: with server 2's drain record refused, the second rebalance pass answers `Satisfied`, where the base fails the pass. An undecodable record already behaves this way, and `reconciliation_status` still counts the refused record as a drain request (`:247`).
  - Decision needed: record the three rows as rejected, with a tracking issue (the brief names none), or widen the scope.

## Tried to refute, and could not

- **Red→green evidence.** The green leg reproduces at 110 of 110. I did not re-run the red leg as a whole; its log shows the 55 refusing-store tests failing because the store's error ends the pass, which is the right reason. The gate's "110 test(s) ran red" overstates it: 55 failed, and the other 55 (plain redb) pass before and after, as the brief says they should.
- **A missed or untested reader** (the brief's main risk). No direct `get`, `scan` or `scan_page` on the store remains in `crates/custodian/src` outside the `Observed` pass-through and test code. I put each of the 46 converted read sites back to its old behaviour, one at a time, and every one turned at least one refusing-store test red.
- **Page boundaries.** With the store limited to 1, 2 and 3 rows a page, no equivalence assertion failed at 1 or 2, where I checked every failure. Those were fixed expectations that failed the same way on both stores. At 3, the same single case failed on both stores.
- **The lap-record argument** (brief §4). The new simulation legs pass, and they fail when the lap's later writes pin whichever lap record is standing instead of the lap's own bytes. I found no schedule that certifies over evidence read before the begin.
- **Fence pin at the begin** (`crates/custodian/src/orphan_identity.rs:637`). Removing it also leaves every `wyrd-custodian` test green, but I found no input where that costs more than one extra lap. Not raised as a finding.

<!-- pdca:leaf-complete -->

### Advisory — code-review

Source references below are grounded in the read-only `$PDCA_TARGET`, which contains the pre-patch functions; the added behavior is identified from `patch.diff`.

- NEEDS-HUMAN [impl] — **Preserve reader grace when a refused vacated mark changes.** `crates/custodian/src/premark.rs:552` (the adoption match extended with `Vacated::Refused`) now commits without any condition on that mark. Let objects A and B reference the same fragment: A's evacuation reads its oversized mark; B's concurrent inline unlink replaces it with timestamp t1 (`crates/core/src/metadata/retirement.rs:443`); then A adopts its new placement at t2. B's unlink does not change A's root, so adoption succeeds and leaves t1 instead of the move's fresh stamp. Once A moves, GC can reclaim the old fragment at t1 + grace (`crates/custodian/src/gc.rs:840`), before t2 + grace, cutting short the protection for readers holding A's old placement. The previous exact-value condition rejected this interleaving. Preserve atomic protection against replacement of the refused mark, or equivalent grace protection, and add a regression covering refused read → other object's unlink → adoption → GC; the new sequential `a_committed_move_leaves_a_vacated_mark` case cannot detect it.

No additional reuse, simplification, or efficiency findings. The batch review's desired-state skipping complaints contradict the brief's explicit retained behavior. Its general DST coverage requests are already deferred to #682 (`crates/custodian/src/rebalance.rs:671`) and #660 (`crates/custodian/src/retirement/sessions.rs:259`), so they are not reopened here.

Validation used the frozen evidence: C4 CI passed, all 110 added integration tests passed with the patch, and 55 refusal-wrapper tests failed without it. No tests were rerun and no target files were modified. This report is advisory.
<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment durability, metadata/namespace, commit authority and lease/fencing state; boundaries: metadata/coordination → custodian maintenance and custodian → D-server deletion (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Refused vacated marks lose the reader-grace fence.** `crates/custodian/src/premark.rs:560` is the target's exact-value guard that the patch's new `Vacated::Refused` arm omits. Leaving the key unwritten does not ensure its mark remains unreadable. Where two committed objects name the same fragment, an unlink of the other object can replace that mark while adoption is pending: inline retirement writes marks without checking their prior values (`crates/core/src/metadata/retirement.rs:443`). Adoption can then succeed without refreshing the replacement's timestamp. Once the move removes the last reference, GC measures grace from that earlier timestamp (`crates/custodian/src/gc.rs:840`), shortening the window owed to readers of the moved object. Committed reconstruction accepts multiple references and selects the first (`crates/custodian/src/reconstruction.rs:750`); this case is not rejected at the maintenance boundary. Preserve detection of mark replacement and add seeded coverage asserting the full reader-grace interval. The added vacated-mark test checks only an unchanged mark. Threat model: **§14.5 Premature GC**, **§14.6–§14.7 Premature GC**, including §14.3's corrupt-writer adversary. This branch becomes reachable when stores raise the typed ceiling error.

- NEEDS-HUMAN [impl] — **The replacement fence for refused owned-entry deletion lacks seeded coverage.** At `crates/custodian/src/retirement/sessions.rs:588`, the patch replaces the exact `sidx:` value precondition with the session-record precondition when the value is refused. This changes the evidence authorizing a destructive operation. The added `the_owned_walk_retires_an_entry_by_its_chunk` case runs sequentially; the new DST campaign covers lap records, not this deletion branch. Add seeded coverage of competing owned walks and terminal session deletion, asserting that refusal never removes protection before durable marks exist, stale-session commits fail, and fragments survive their required grace. Threat model: **§14.5 Premature GC / Split-brain custodian**, **§14.6–§14.7**; ADR-0009 and the standing test-fidelity rubric require coverage of new destructive/concurrent paths.

No additional defence weakening found in the row-containment, restore-fence, admission-profile or page-budget changes. No dependency, build-script or CI-action changes appear in the diff. The brief explicitly preserves silent skipping of unreadable desired-state values, so that scope decision is not repeated as a finding.

Read-only review; no builds or tests run. Frozen evidence reports C4-ci, red/green verification and diff coverage passing, including the lap-race DST tests. Those results do not exercise the two interleavings above. All source line references are grounded on `$PDCA_TARGET`; added branches and tests were read from `patch.diff`.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | T4 batched rubric review is red and gating, with 6 unchecked blocking rows. | — | T4-batch-review gate |
| DESIGN | P0 | The new \`Vacated::Refused\` adoption arm commits the move with no precondition and no fresh mark on the vacated key. A concurrent writer \(another object's inline unlink, or an operator repair\) can replace or clear the refused mark between adopt's read and its commit; the move then lands, leaving an earlier stamp or no mark at all. | crates/custodian/src/premark.rs:574 | check-review \(C5 F1\); advisory adversary, code-review and security; T4-batch-review \(premark.rs:574 BUG and TEST-GAP\) |
| IMPL | P1 | The new delete of a refused owned \`sidx:\` entry is guarded only by \`pins\_session\`, and no test covers that guard: removing it leaves every \`wyrd-custodian\` test green. | crates/custodian/src/retirement/sessions.rs:600 | advisory adversary; advisory security \(sessions.rs:588\); T4-batch-review \(TEST-GAP\) |
| HUMAN | P2 | The size backstop fired: 214 KB of production logic across 16 production files exceeds the 150 KB and 15-file thresholds, and it recommends iterate-plan with a split. | — | size backstop |
| IMPL | P3 | Three T4 rows object that a refused drain record in \`draining\_servers\` is skipped silently, so rebalance can answer Satisfied without draining that server. | crates/custodian/src/desired\_state.rs:174 | T4-batch-review \(3x CONVENTION\); advisory adversary |
| HUMAN | P3 | Runtime evidence rests only on the redb and simulation wrappers: no shipped store's refusal path was exercised, pending sibling #674. | brief.md:30 | check-review \(T3 Runtime\) |

Proposed follow-up issues (IMPL P3):

* Report unreadable or refused drain records in draining\_servers instead of skipping silently

Notes: The new test file passes red→green and \`xtask ci\` is green, but four reviewers independently show that the refused vacated-mark path breaks criterion \(a\) equivalence under a concurrent write, so the criterion is not met in substance. That finding challenges the brief's own §4 no-pin default \(which the brief marked 'for plan review to confirm'\), so it needs a re-plan decision rather than a blind rebuild; the adversary's post-commit re-read and re-stamp prototype is one option but leaves a crash gap. Build-notes items 4 \(refused owned-walk bookmark replaced without exact bytes\) and 5 \(refused owned entry deleted under the session record's bytes\) are builder choices flagged NEEDS-HUMAN that no reviewer objected to; confirm or overrule them at sign-off. C5-mutants is pending for the settled round and is not listed. The run-verify gate's '110 test\(s\) ran red' overstates it: 55 failed and 55 were plain-redb legs that pass on both sides. The reviewer's $PDCA\_TARGET lacked prerequisite #1280, so its source checks used patch reconstruction rather than a full build.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Restore reader-grace safety when a refused vacated mark changes before adoption: the unguarded move can retain an earlier replacement timestamp and permit premature reclamation (F1); `patch.diff:1513`.
- [ ] T3 Runtime — Accept the preparatory rollout boundary: no shipped backend's actual refusal path was exercised, so runtime evidence rests on redb/simulation wrappers until sibling #674 supplies and validates the real store contract; `brief.md:30`, `brief.md:42`, `patch.diff:3787`.
- [ ] T5 Judgment — Review the settled-round mutation results, or explicitly accept that evidence remaining unavailable: C5-mutants is pending with no log, so surviving mutants have not been assessed in this round; this is non-gating evidence, not a confirmed defect; `check-gates.json:69`.
- [ ] Validation — fitness-to-purpose — Approve the operational suitability of contained/held/skipped outcomes and the #1280 → #1281 → #674 rollout after F1 is resolved; automated equivalence cannot decide whether those operator-recovery obligations are acceptable; `brief.md:13`, `brief.md:44`, `brief.md:52`.
- [ ] C5-mutants — Scheduled for the settled round; no execution log is supplied and no survivor verdict can be inferred; `check-gates.json:69`.
- [ ] `crates/custodian/src/premark.rs:93-95` says leaving out the vacated mark's pin "costs … no safety … whatever lands on it meanwhile". **That is false, and I reproduced two failures.** A refused mark gets no precondition (`premark.rs:574`), while an undecodable one is still pinned (`:573`; `:560` (target)). I landed another writer's batch on that key between adopt's read (`:554`) and its commit, using rebalance to move a fragment off server 1:
- [ ] `crates/custodian/src/retirement/sessions.rs:600`: **the only guard on the new delete of a refused owned entry is untested.** That delete no longer requires the entry's bytes, only the session record. I removed `self.pins_session = true` and every `wyrd-custodian` test still passed.
- [ ] `crates/custodian/src/desired_state.rs:173`: **three of T4's six blocking rows ask for something the brief rules out**, so sending them back to Do cannot clear the gate. They object that a refused drain record is skipped silently. The brief says `draining_servers` "skips silently today and keeps doing so" and puts reporting it out of scope.
- [ ] **Preserve reader grace when a refused vacated mark changes.** `crates/custodian/src/premark.rs:552` (the adoption match extended with `Vacated::Refused`) now commits without any condition on that mark. Let objects A and B reference the same fragment: A's evacuation reads its oversized mark; B's concurrent inline unlink replaces it with timestamp t1 (`crates/core/src/metadata/retirement.rs:443`); then A adopts its new placement at t2. B's unlink does not change A's root, so adoption succeeds and leaves t1 instead of the move's fresh stamp. Once A moves, GC can reclaim the old fragment at t1 + grace (`crates/custodian/src/gc.rs:840`), before t2 + grace, cutting short the protection for readers holding A's old placement. The previous exact-value condition rejected this interleaving. Preserve atomic protection against replacement of the refused mark, or equivalent grace protection, and add a regression covering refused read → other object's unlink → adoption → GC; the new sequential `a_committed_move_leaves_a_vacated_mark` case cannot detect it.
- [ ] **Refused vacated marks lose the reader-grace fence.** `crates/custodian/src/premark.rs:560` is the target's exact-value guard that the patch's new `Vacated::Refused` arm omits. Leaving the key unwritten does not ensure its mark remains unreadable. Where two committed objects name the same fragment, an unlink of the other object can replace that mark while adoption is pending: inline retirement writes marks without checking their prior values (`crates/core/src/metadata/retirement.rs:443`). Adoption can then succeed without refreshing the replacement's timestamp. Once the move removes the last reference, GC measures grace from that earlier timestamp (`crates/custodian/src/gc.rs:840`), shortening the window owed to readers of the moved object. Committed reconstruction accepts multiple references and selects the first (`crates/custodian/src/reconstruction.rs:750`); this case is not rejected at the maintenance boundary. Preserve detection of mark replacement and add seeded coverage asserting the full reader-grace interval. The added vacated-mark test checks only an unchanged mark. Threat model: **§14.5 Premature GC**, **§14.6–§14.7 Premature GC**, including §14.3's corrupt-writer adversary. This branch becomes reachable when stores raise the typed ceiling error.
- [ ] **The replacement fence for refused owned-entry deletion lacks seeded coverage.** At `crates/custodian/src/retirement/sessions.rs:588`, the patch replaces the exact `sidx:` value precondition with the session-record precondition when the value is refused. This changes the evidence authorizing a destructive operation. The added `the_owned_walk_retires_an_entry_by_its_chunk` case runs sequentially; the new DST campaign covers lap records, not this deletion branch. Add seeded coverage of competing owned walks and terminal session deletion, asserting that refusal never removes protection before durable marks exist, stale-session commits fail, and fragments survive their required grace. Threat model: **§14.5 Premature GC / Split-brain custodian**, **§14.6–§14.7**; ADR-0009 and the standing test-fidelity rubric require coverage of new destructive/concurrent paths.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1281/review-
- [x] size backstop — this slice is behaving oversized: production logic is 214 KB, tests 126 KB (threshold 150 KB of logic); patch touches 16 production file(s), 3 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Rebuild to fix one confirmed bug and one test gap. The rest of the round-1 patch holds: keep its design and its tests, and add to them. (Paths are the round-1 patched tree.) 1. BUG, must fix: a refused vacated mark loses the reader's grace window. `crates/custodian/src/premark.rs:574` (`Vacated::Refused` in `adopt`) adds no precondition. If another writer replaces or clears that mark between adopt's read and its commit, the move still lands and leaves the older stamp, or no mark. GC can then delete the vacated fragment too early, or never. Reproduced at sign-off: with a short undecodable mark the raced move answers `Blocked`; with a refused one it answers `Changed` and the old stamp stays. This breaks success criterion (a) and `06-runtime-view.md:82`. - Suggested fix, inside brief Design §4 (the move goes on, a refused mark is never overwritten): after the commit lands, re-read each mark left behind. Readable and not `reclaiming`: re-stamp it under its exact bytes. Absent: write one under `require_absent`. `reclaiming`, undecodable or still refused: leave it, and name a refused one. Handle a lost precondition on that second write too. - A crash between the two commits still leaves a gap. Say so where the code claims otherwise: `premark.rs:93-95` ("costs is no safety ... whatever lands on it meanwhile") is false. Correct it, and `06-runtime-view.md` if it needs it. - Tests: extend the raced-vacated-mark regression (`d4_vacated_raced`, `crates/custodian/tests/move_destination_marks.rs`) or `oversized_value_readers.rs` to a refused mark that is replaced by an older stamp, and one that is cleared, just before the adoption commits. Show the fragment keeps its full grace and is still reclaimed afterwards. Both must fail on the round-1 code. - Add a seeded DST case for this race. The `deferred: #682` markers do not cover it: #682 is closed. 2. TEST GAP, must fix: the guard on deleting a refused owned entry is untested. `crates/custodian/src/retirement/sessions.rs:600` (`self.pins_session = true`) can be removed and every `wyrd-custodian` test still passes (checked at sign-off). Add a race test where the session record changes (for example back to `Open`) just before the delete commits: the entry must survive, and the test must fail with that line removed. Wider seeded coverage of the session walk stays with #660, which is open. Do not widen the scope: `draining_servers` skipping a refused record silently (`desired_state.rs:174`, three of the six batch-review rows) is out of scope in the brief, so leave its behaviour as it is. It is deferred to #1303: add an in-code `// deferred: #1303` marker there, which settles those rows for review (AGENTS.md, "Deferrals are settled"). Size: the human overrode the size warning at sign-off. Under 150 KB of production code is fine; round 1 has about 86 KB of added and removed production lines (the warning's 214 KB also counts unchanged context and the architecture document). Keep this as one slice; do not split it.
- By / date: Eduard Ralph / 2026-12-23

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
