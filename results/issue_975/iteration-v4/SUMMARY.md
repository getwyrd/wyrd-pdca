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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.26s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #975: correct the multipart late-publication claims and risk register, and pin retained-mark behavior without changing production code.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The Alpha decision is explicit and falsifiable: document existing coverage and owned residuals, with implementation deferred to #1225; no production fix is promised (`brief.md:3`, `brief.md:75`). |
| C2 Reproduction (red pre-fix) | N/A | This is new coverage of existing behavior, so an ordinary pre-fix red is inapplicable; stashing the patch left all 44 existing tests green, and the required negation independently failed (`reviewer-checks.log:6`, `reviewer-checks.log:84`). |
| C3 Change | PASS | The three-file change stays within the approved documentation/test scope and states the uncovered cases instead of promising bounded reclamation (`patch.diff:1`, `patch.diff:93`, `patch.diff:370`). |
| C4 Verification (red→green) | PASS | Removing the event-retention arm produced the expected assertion failure; restoring it made all 45 tests pass, and independent formatting/docs/spelling checks passed; the frozen full-CI log also ends successfully (`reviewer-checks.log:76`, `reviewer-checks.log:153`, `reviewer-scanners.log:1`, `gate-logs/C4-ci.log:5776`). |
| C5 Causal adequacy | PASS | Coverage depends on retaining the owned-walk event, not on bounding publication time; the test detects loss of that mechanism and the prose distinguishes retirement-token exceptions and unmarked leaks (`crates/custodian/src/gc.rs:1037`, `crates/custodian/src/gc.rs:1044`, `crates/traits/src/lib.rs:1128`, `patch.diff:326`). |
| T1 Structure | PASS | Reusing the existing rig preserves the clock and metadata/fleet seams; the test adds no production dependency or shared mutable global (`crates/custodian/tests/multipart_session_terminal.rs:887`, `crates/custodian/tests/multipart_session_terminal.rs:968`, `crates/custodian/tests/multipart_session_terminal.rs:1799`). |
| T2 Shape | PASS | The draft remains editable, historical X-row accounts are explicitly qualified, and the resulting documentation renders with a clean link audit (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:4`, `patch.diff:457`, `reviewer-scanners.log:18`). |
| T3 Runtime | N/A | No production runtime behavior or performance changes; the bounded test exercises late landing and committed-fragment preservation through the existing reconcile path (`crates/custodian/tests/multipart_session_terminal.rs:1814`, `crates/custodian/tests/multipart_session_terminal.rs:1827`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; their substantive audit is required at publish, so the deferred row is neither a pass nor an outstanding human decision (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | No unresolved implementation concern remains within scope; affected-path merged history and all 25 closed/unmerged PR file lists reveal no overlapping rejected work, and the citation offset is explained by target staleness (`reviewer-prior-art.json:7`, `reviewer-prior-art.json:170`, `reviewer-target-state.json:1`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this documentation-and-regression pin is sufficient for Alpha while #1225 owns indefinite mark growth and unmarked late fragments — the passing test establishes named-position cleanup, not bounded reclamation for every late write (`docs/design/architecture/10-quality-risks-glossary.md:45`, `crates/custodian/tests/multipart_session_terminal.rs:1789`). |

No implementation defect was found. The independent negation establishes test sensitivity, the revised claims match the inspected retention mechanism, and the remaining acceptance decision is the documented Alpha trade-off.

The runtime evidence is an actual compile and execution. I stashed the patch in the disposable target, ran the existing test file (44 passed), restored the patch, temporarily removed only the `event-may-await-write` arm, and ran the new test. It failed at `crates/custodian/tests/multipart_session_terminal.rs:1806`: the setup's past-grace pass had already swept position 3's mark. This agrees with the corrected test comment at line 1791. Restoring the arm yielded 45/45 passing tests, including the late landing, existing E3 leak case, and committed-object controls. The original target diff was restored byte-for-byte (`reviewer-checks.log:158`). The test deliberately models publication after an arbitrary delay; it does not claim to time a real hung device.

The supplied target is stale relative to the brief's declared base. Its snapshot identifies `01d4403d37760267ee925cf414ad659d19ef55b2`; the read-only GitHub comparison reaches the brief's `6a34d54977efce9906529e4185b87d69617bc618` two commits later and reports 42 additions/2 deletions in `gc.rs` (`reviewer-target-state.json:1`). Thus the patch's `gc.rs:1084` references must not be read as this target's line 1084: the retention arm here is at `crates/custodian/src/gc.rs:1044`, the retirement-token arm at line 1037, and the grace check at line 767. I grounded the affected edits in `patch.diff:202`, `patch.diff:331`, and `patch.diff:448`, and checked their mechanisms at those actual target locations. This is a target-state caveat, not a C4 failure or a renewed citation-defect finding.

The acceptance search covered every occurrence of `arbitrarily late`, `cannot land`, `can not land`, `W_write`, `straggler`, `fragment-less`, and `late-write deadline`, plus the changed headline invariants and all-marks-have-a-deleter statement. The current accounts distinguish acceptance from effect, owned-walk events from retirement tokens, and covered positions from unmarked landings. Historical deadline claims carry explicit supersession or as-designed qualifications. The in-place rebuild residual is named, while #825 and #1100 remain settled deferrals (`patch.diff:197`, `patch.diff:250`, `patch.diff:370`). No capability probe or runtime guard is introduced.

Gate evidence beyond the independent checks was read as frozen evidence, not claimed as independently re-run:

- `C4-ci`: the log records formatting, clippy, build/tests, dependency checks, conformance and DST, ending “all checks passed” (`gate-logs/C4-ci.log:5055`, `gate-logs/C4-ci.log:5109`, `gate-logs/C4-ci.log:5776`).
- `C4-verify`: the wrapper reports green-only, not a pre-fix red; the independent negation above supplies the brief's required falsifiability (`gate-logs/C4-verify.log:208`).
- `C4-diff-cov`: N/A because no production Rust lines change (`gate-logs/C4-diff-cov.log:10`). The settled-round mutant row is pending, not passed; there is no production diff to mutate, and the specified manual negation was exercised.
- `T4-batch-review`: three clean passes are recorded (`gate-logs/T4-batch-review.log:10`). `host-tikv` records both requested feature builds finishing successfully (`gate-logs/host-tikv.log:213`). Contribution checking remains deferred to publish.

Prior art was checked by all three affected paths using merged commit history, then by enumerating 531 closed PRs and inspecting the complete file lists of all 25 that were not merged. None of those 25 intersects the changed paths. The merged histories include the existing session-terminal tests and earlier proposal edits; no competing correction of this deadline claim was identified (`reviewer-prior-art.json:7`, `reviewer-prior-art.json:170`, `reviewer-prior-art.json:372`). No external service or hardware dependency is required for this scoped pin, and no additional `INTEGRATION.md` human-only checklist was present in the supplied target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 975 (iteration 4)

The test leg holds up. Two doc problems remain, plus two follow-ups for a human: the `gc.rs`
citations that four rounds have not fixed, and code comments that now cite 0016 lines the patch
moved or contradicted.

## Findings

- NEEDS-HUMAN [human] — **The `gc.rs` citations are still 40 lines too high on the harness base.
  This is the fourth round to raise it, so treat it as a base mismatch, not a builder slip.** On
  the target, the `event-may-await-write` arm is `crates/custodian/src/gc.rs:1044-1047`, the
  `draining-retirement` arm is `:1037-1043`, the late-landing trade is `:972-988`, the sweep's
  rules doc is `:962-1009` and the `within-grace` check is `:766-772`. The patch cites
  `gc.rs:1084-1087` (15 times), `:1077-1083` (5), `:1012-1028` (4), `:1002-1039`, `:1063-1090`
  and `:805-813` (2). On this tree, `:1084-1087` is `commit_sweep`'s error doc and `:805-813` is
  the expired-pending `None` arm. The bad citations are on these lines of the patched
  `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: 1370, 1429, 1430, 1435, 1439,
  1445, 1560, 1644, 1673, 1694, 1697, 1903, 1913, 2648, 2649, 2719, 2756, 2757, 2760, 2769, 2831
  and 2852. Every citation into other files lands correctly here (`traits/src/lib.rs:1128-1141`,
  `retirement/sessions.rs:89-90`, `orphan.rs:119-126`, `premark.rs:497-510`, `staged.rs:17-19`,
  `keys.rs:722-726`, `retirement.rs:184-188`), as do the `gc.rs` citations at or below line 302.
  The brief and the body of getwyrd/wyrd#1225, both written at Plan against `origin/main`
  `6a34d54`, also cite `gc.rs:1084-1087`. Every gate ran in the builder's worktree
  (`gate-logs/C4-ci.log:4`, `PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`). So the builder's
  `gc.rs` probably differs from the harness base (`01d4403`) by 40 lines somewhere between line
  302 and line 766. A human needs to decide which tree the PR targets. Then either re-run Check
  on that base, or have the builder re-cite. A fifth `[impl]` round will not converge.

- NEEDS-HUMAN [impl] — **X96 is the one acceptance-grep hit still left unqualified, and the
  patch's own residual (3) contradicts it.** `0016:2765` (X96, unchanged; it contains `W_write`,
  one of the brief's grep words) says outcome (a), "unreferenced and unevidenced", is closed by
  making the sweep wait for a listing taken after `orphaned_at + W_repoint + W_write + δ_clock`.
  That implies such a listing proves the position stays empty. Here is a case that breaks it,
  taken from the patch's own text at `0016:1690-1697` and its X91 note at `0016:2760`. A staged
  re-place rebuilds a committed part's fragment in place, with no mark of its own. Abort's
  teardown then marks that position under `s:<id>:<epoch>`, and the obligation drains. A
  post-deadline listing shows the position empty, and `gc.rs:1037-1043` sweeps the mark. The
  straddling publication then lands with no mark and no record: X96's outcome (a). The patch
  added a #975 note to X87, X88 and X91 but not to X96. Fix: add the same one-line note to X96.
  The post-deadline listing licenses the delete only for marks written after their fragment, or
  for a drained retirement's mark, which accepts the late landing (residual (3), #1225). Marks
  written ahead of their fragment are kept.

- NEEDS-HUMAN [human] — **Code comments that cite 0016 by line number now point at unrelated
  text, and several paraphrase the claim this patch retracts.** The patch adds 134 net lines to
  0016, starting at line 870. Code comments cite 0016 by line number in about 645 places past
  that point, and no gate checks them (`cargo xtask ci` passed). The worst cases cite exactly the
  passages the patch rewrote:
  - `crates/traits/src/lib.rs:828-829` cites `0016:1557-1564` for "the bound is on when the write
    *takes effect*, not on when it was accepted". The patched 0016 now says the opposite, and
    that range is now knob-table rows.
  - `crates/custodian/src/gc.rs:200-201` says "a fragment write lands within `W_write` … or not
    at all", citing `0016:1551-1576`.
  - `gc.rs:946-949` says "every `orphan:` mark has a deleter", citing `0016:1406-1408`. The patch
    qualified that sentence (now `0016:1485`), and residual (1) contradicts it.
  - `crates/traits/src/lib.rs:890-891` and `crates/chunkstore-fs/src/lib.rs:415` say late bytes
    are "garbage their position's evidence covers", which residuals (2) and (3) contradict.

  #975's invariant ("a stated invariant must be sourced") now fails from the code side. The brief
  rules out production changes, so a human should decide: allow comment-only edits in this PR, or
  file a follow-up to re-anchor these citations (by section name, not line number).

- NEEDS-HUMAN [human] — **getwyrd/wyrd#1225 does not yet list everything the patch now assigns to
  it.** Its body names residual (1) and the undecodable-entry case only. It also repeats "GC keeps
  every structured, non-`reclaiming` mark that carries an event forever", the overclaim that
  iterations 1 and 2 removed from 0016. The patch makes #1225 the owner of three more cases:
  - the damaged-placement case (`0016:1688-1689`);
  - residual (3), the staged re-place's in-place rebuild (`0016:1690-1697`);
  - a committed object's in-place repair whose publication straddles its deadline (`0016:878-880`,
    `0016:1137-1139`, `0016:1453-1454`).

  The rubric treats "Deferred — tracked in #N" as settled, so the issue has to say what it
  tracks. Edit #1225's body before merge.

## Refutation attempts that failed

- **The red→green proof.** I copied the target into scratch and ran it. The new leg
  `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark` passes, as
  do E2 and E3. With the `event-may-await-write` arm removed (`gc.rs:1044-1047`), the new leg
  fails at `crates/custodian/tests/multipart_session_terminal.rs:1806` ("survives the setup's
  past-grace pass"). That is what its rewritten doc comment says (`:1791-1795`); the iteration-1
  comment fault is fixed. E2 and E3 still pass under that negation, so the new leg is the only
  test that catches it.
- **Whether the three long GC passes matter.** I limited the arm to keep marks only for 100 s
  instead of forever. The setup capture then passes, and the leg fails at `:1819` on the
  byte-identical assertion (`left: None`). So the passes past `LATE_WRITE + GRACE` do catch
  time-bounded retention.
- **Production path.** Marks come from the real reaper walk (`drain_until_ended`), and GC runs
  through `reconcile_step` (`:947-972`). Nothing is mocked or copied. The late landing is
  simulated with `fleet.store_at`, as E2 and E3 already do. That is the right tool, because what
  the leg pins is GC's retention, not the store's `Unknown`.
- **"A compensated attempt adds no fourth" (`0016:1698-1705`).** This holds.
  `crates/core/src/multipart/commit.rs:1715-1720` calls `commit_part`, the only path to
  compensation, only on `StageOutcome::Staged`. A staging stop (`Unknown`, or an abandoned write)
  returns `UploadPartError::Stage` without compensating (`stage.rs:40-44`).
- **Acceptance grep.** I searched the patched 0016 for `arbitrarily late`, `cannot land`,
  `can not land`, `lands within`, `strictly before`, `no straggler` and `has a deleter`. Every hit
  is qualified (`:1485`, `:1560`, `:1669`, `:1701`, `:2648`, `:2719`). Among unchanged lines that
  mention `W_write` or stragglers, only X96 (finding above) still makes the claim.
- **Gates.** C4-verify is green only, as the brief expected (no production change to revert). I
  supplied the red above. T4 batch review reported no findings.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1445`: The added GC citations still point to unrelated code on the supplied target. `gc.rs:1084-1087` documents `commit_sweep` error handling; the cited retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1435 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1439 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1673 is at `crates/custodian/src/gc.rs:767`. The sweep overview at proposal lines 1429–1430 also misses the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.

No additional correctness or actionable reuse/efficiency findings. The new regression test reuses the existing rig, checks retained mark bytes before publication, and verifies reclamation and committed-fragment preservation; the frozen C4-ci log records it passing.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments and staging/orphan metadata; boundaries: D servers, custodian delete authority, and zonal metadata (§14.1–§14.2), through documentation and regression coverage only.

No runtime security effect or weakened defence found. Two documentation findings:

- Threat-model wording: `docs/design/architecture/10-quality-risks-glossary.md:45` now records indefinitely retained marks and uncollectable late fragments, owned by #1225. The threat model still describes failed-write chunks as collectable (§14.5 Torn write, `docs/design/architecture/14-threat-model.md:102`) and says interrupted writes' orphans are collected (§14.6, `docs/design/architecture/14-threat-model.md:128`), without recording these exceptions in §14.8/§14.9. Cross-reference the newly documented residuals and qualify the collection claim. This is model synchronization, not a request to implement the deferred reclamation work.
- Mitigation references: `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1445` cites `gc.rs:1084-1087` for retention, but those target lines describe `commit_sweep` error handling. The retention arm is at `crates/custodian/src/gc.rs:1044`; likewise, the retirement-token arm cited at proposal line 1435 is at `crates/custodian/src/gc.rs:1037`, and the grace check cited at proposal line 1673 is at `crates/custodian/src/gc.rs:767`. Correct the repeated references so the orphan-ledger and grace mechanisms supporting §14.5 Premature GC remain directly verifiable.

The added test at `crates/custodian/tests/multipart_session_terminal.rs:1796` asserts mark retention, late-fragment reclamation, and preservation of committed fragments (§14.6–§14.7). Frozen `gate-logs/C4-ci.log` records it and the existing B(viii)/B(ix) sweep tests passing. Review was read-only; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm this documentation-and-regression pin is sufficient for Alpha while #1225 owns indefinite mark growth and unmarked late fragments — the passing test establishes named-position cleanup, not bounded reclamation for every late write (`docs/design/architecture/10-quality-risks-glossary.md:45`, `crates/custodian/tests/multipart_session_terminal.rs:1789`).
- [ ] **The `gc.rs` citations are still 40 lines too high on the harness base. This is the fourth round to raise it, so treat it as a base mismatch, not a builder slip.** On the target, the `event-may-await-write` arm is `crates/custodian/src/gc.rs:1044-1047`, the `draining-retirement` arm is `:1037-1043`, the late-landing trade is `:972-988`, the sweep's rules doc is `:962-1009` and the `within-grace` check is `:766-772`. The patch cites `gc.rs:1084-1087` (15 times), `:1077-1083` (5), `:1012-1028` (4), `:1002-1039`, `:1063-1090` and `:805-813` (2). On this tree, `:1084-1087` is `commit_sweep`'s error doc and `:805-813` is the expired-pending `None` arm. The bad citations are on these lines of the patched `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: 1370, 1429, 1430, 1435, 1439, 1445, 1560, 1644, 1673, 1694, 1697, 1903, 1913, 2648, 2649, 2719, 2756, 2757, 2760, 2769, 2831 and 2852. Every citation into other files lands correctly here (`traits/src/lib.rs:1128-1141`, `retirement/sessions.rs:89-90`, `orphan.rs:119-126`, `premark.rs:497-510`, `staged.rs:17-19`, `keys.rs:722-726`, `retirement.rs:184-188`), as do the `gc.rs` citations at or below line 302. The brief and the body of getwyrd/wyrd#1225, both written at Plan against `origin/main` `6a34d54`, also cite `gc.rs:1084-1087`. Every gate ran in the builder's worktree (`gate-logs/C4-ci.log:4`, `PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`). So the builder's `gc.rs` probably differs from the harness base (`01d4403`) by 40 lines somewhere between line 302 and line 766. A human needs to decide which tree the PR targets. Then either re-run Check on that base, or have the builder re-cite. A fifth `[impl]` round will not converge.
- [ ] **X96 is the one acceptance-grep hit still left unqualified, and the patch's own residual (3) contradicts it.** `0016:2765` (X96, unchanged; it contains `W_write`, one of the brief's grep words) says outcome (a), "unreferenced and unevidenced", is closed by making the sweep wait for a listing taken after `orphaned_at + W_repoint + W_write + δ_clock`. That implies such a listing proves the position stays empty. Here is a case that breaks it, taken from the patch's own text at `0016:1690-1697` and its X91 note at `0016:2760`. A staged re-place rebuilds a committed part's fragment in place, with no mark of its own. Abort's teardown then marks that position under `s:<id>:<epoch>`, and the obligation drains. A post-deadline listing shows the position empty, and `gc.rs:1037-1043` sweeps the mark. The straddling publication then lands with no mark and no record: X96's outcome (a). The patch added a #975 note to X87, X88 and X91 but not to X96. Fix: add the same one-line note to X96. The post-deadline listing licenses the delete only for marks written after their fragment, or for a drained retirement's mark, which accepts the late landing (residual (3), #1225). Marks written ahead of their fragment are kept.
- [ ] **Code comments that cite 0016 by line number now point at unrelated text, and several paraphrase the claim this patch retracts.** The patch adds 134 net lines to 0016, starting at line 870. Code comments cite 0016 by line number in about 645 places past that point, and no gate checks them (`cargo xtask ci` passed). The worst cases cite exactly the passages the patch rewrote:
- [ ] **getwyrd/wyrd#1225 does not yet list everything the patch now assigns to it.** Its body names residual (1) and the undecodable-entry case only. It also repeats "GC keeps every structured, non-`reclaiming` mark that carries an event forever", the overclaim that iterations 1 and 2 removed from 0016. The patch makes #1225 the owner of three more cases:
- [ ] `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1445`: The added GC citations still point to unrelated code on the supplied target. `gc.rs:1084-1087` documents `commit_sweep` error handling; the cited retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1435 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1439 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1673 is at `crates/custodian/src/gc.rs:767`. The sweep overview at proposal lines 1429–1430 also misses the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] Residual (2) excludes a supported failure case. `brief.md:30-32` limits the unmarked late-fragment leak to an owned entry that will not decode, and `brief.md:37-38` requires documenting only those stated residuals. The target explicitly includes a write landing after the listing where the entry's “value [is] undecodable, or its placement damaged where the write went” (`crates/custodian/src/retirement.rs:185-188`). The implementation covers named positions and additional positions found by the listing (`crates/custodian/src/retirement/sessions.rs:765-785`); a later write to an omitted position escapes both even when the entry decodes. Broaden residual (2) to include damaged but decodable placement, and qualify the claimed coverage accordingly. The proposed E2-based test deliberately lands at a named position and cannot establish coverage of this omitted case.
- [ ] The enumerated edit scope leaves the repaired argument contradicted elsewhere in the same proposal. `brief.md:33-39` requires eliminating the bounded-landing claim, but `brief.md:67-69` restricts edits to the listed sites. Unlisted `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1776` still requires asserting that a fragment “cannot land at or after its position's grace elapses”; `:2715-2718` repeats that deadline-based guarantee. Separately, `:1371-1390` and X87 at `:2626` promise deadline-based deletion of fragment-less planned-placement marks, contradicting the retained-event mechanism at `crates/custodian/src/gc.rs:1084-1087` and the brief's permanent-ledger-leak account. Expand the brief's documentation scope and acceptance check to reconcile these claims too; otherwise its new late-landing test contradicts the proposal's own required observable, and its “every claim” invariant (`brief.md:55-58`) remains unmet.
- [ ] The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
- [ ] The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — **X96 is the one acceptance-grep hit still left unqualified, and the patch's own residual (3) contradicts it.** `0016:2765` (X96, unchanged; it contains `W_write`, one of the brief's grep words) says outcome (a), "unreferenced and unevidenced", is closed by making the sweep wait for a listing taken after `orphaned_at + W_repoint + W_write + δ_clock`. That implies such a listing proves the position stays empty. Here is a case that breaks it, taken from the patch's own text at `0016:1690-1697` and its X91 note at `0016:2760`. A staged re-place rebuilds a committed part's fragment in place, with no mark of its own. Abort's teardown then marks that position under `s:<id>:<epoch>`, and the obligation drains. A post-deadline listing shows the position empty, and `gc.rs:1037-1043` sweeps the mark. The straddling publication then lands with no mark and no record: X96's outcome (a). The patch added a #975 note to X87, X88 and X91 but not to X96. Fix: add the same one-line note to X96. The post-deadline listing licenses the delete only for marks written after their fragment, or for a drained retirement's mark, which accepts the late landing (residual (3), #1225). Marks written ahead of their fragment are kept.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1445`: The added GC citations still point to unrelated code on the supplied target. `gc.rs:1084-1087` documents `commit_sweep` error handling; the cited retention arm is at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1435 is at `crates/custodian/src/gc.rs:1037`, the late-publication rationale cited at line 1439 is at `crates/custodian/src/gc.rs:983`, and the grace check cited at line 1673 is at `crates/custodian/src/gc.rs:767`. The sweep overview at proposal lines 1429–1430 also misses the described rules and arms. Correct these references throughout the changed prose and tables so readers can verify the mechanism this documentation correction depends on.. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
