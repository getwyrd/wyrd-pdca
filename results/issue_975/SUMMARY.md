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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass —  INFO No mutants to filter

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_975/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.35s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #975 documentation correction and late-fragment regression pin pass advisory review; Alpha acceptance of the remaining storage leaks stays a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The approved scope is testable: document acceptance versus publication, identify the retained-mark mechanism and owned residuals, and pin existing behavior without changing production code (`brief.md:109`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1689`). |
| C2 Reproduction (red pre-fix) | PASS | The required negation independently fails at the missing-mark assertion, establishing that retention is load-bearing; an ordinary pre-fix test failure is inapplicable to this coverage-only slice (`reviewer-evidence/negation.log:7`; `crates/custodian/tests/multipart_session_terminal.rs:1806`). |
| C3 Change | PASS | The three-file patch stays within the approved documentation/test scope and records the late-publication leaks without altering reclamation behavior (`patch.diff:1`; `docs/design/architecture/10-quality-risks-glossary.md:45`). |
| C4 Verification (red→green) | PASS | Restoring the negated arm returns the regression to green; independent runs pass all 45 multipart-session and 21 mark-sweep tests, with formatting, targeted clippy, spelling, docs lint and rendering also passing (`reviewer-evidence/restored-green.log:28`; `reviewer-evidence/restored-green.log:79`; `reviewer-evidence/clippy.log:125`). |
| C5 Causal adequacy | PASS | The revised guarantees match the causal distinction: owned-walk events retain evidence, while drained retirement-token marks may disappear before an in-place publication lands; both remaining consequences are disclosed (`crates/custodian/src/gc.rs:1037`; `crates/custodian/src/gc.rs:1044`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1701`). |
| T1 Structure | PASS | The regression exercises the existing retirement/GC rig and production seams, preserving the established dependency and clock boundaries (`crates/custodian/tests/multipart_session_terminal.rs:946`; `crates/custodian/tests/multipart_session_terminal.rs:1799`). |
| T2 Shape | PASS | Proposal 0016 remains an editable draft, its historical tables retain explicit corrections, and the changed prose renders with a clean link audit (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:4`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2789`; `reviewer-evidence/docs-render.log:3`). |
| T3 Runtime | PASS | The test uses bounded passes and the rig's single manual clock, checks exact mark bytes, and verifies both reclamation and committed-fragment preservation (`crates/custodian/tests/multipart_session_terminal.rs:968`; `crates/custodian/tests/multipart_session_terminal.rs:1814`; `crates/custodian/tests/multipart_session_terminal.rs:1834`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check; their substantive audit is owed at publish, while the path-based prior-art check is complete (`gate-logs/T4-contribution.log:10`; `reviewer-evidence/prior-art.json:1`). |
| T5 Judgment | PASS | The test claims only the named-position case, the widened residual account includes each later retirement of a rebuilt part, and the existing tracked deferrals remain settled (`crates/custodian/tests/multipart_session_terminal.rs:1789`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1703`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm this truthful account and regression pin satisfy the Alpha decision while #1225 remains open — indefinite ledger growth and unreclaimed late fragments remain storage costs that this slice does not eliminate (`docs/design/architecture/10-quality-risks-glossary.md:45`). |

No builder-fixable concern remains in the reviewed patch. Source citations above resolve under `$PDCA_TARGET`; evidence paths resolve in this review directory.

Independent verification establishes the specified falsification, rather than a production-fix red→green. Stashing the patch left all 44 existing multipart-session tests green (`reviewer-evidence/base.log`). After restoring the patch, removing only the `event-may-await-write` branch made the new test fail at line 1806 during setup, exactly as its revised comment says. Restoring that branch passed both complete integration-test files with `cargo test --locked -p wyrd-custodian --test multipart_session_terminal --test gc_mark_sweep`. The final target diff is byte-identical to the initial diff. I also reviewed all 44 acceptance-grep hits in context (`reviewer-evidence/acceptance-grep.txt`), including the explicit supersession notes in the X rows.

The frozen gates support their recorded outcomes, with these limits:

- **PASS, C4-ci:** the captured run includes the new test and ends with all checks passed (`gate-logs/C4-ci.log:2157`; `gate-logs/C4-ci.log:5776`). The full instance-scoped CI wrapper was not independently rerun; the relevant tests and validators were rerun as described above.
- **PASS, C4-verify, green-only:** its log explicitly disclaims an isolated red leg; the independent negation supplies the brief's required falsification (`gate-logs/C4-verify.log:208`).
- **N/A, C4-diff-cov and C5 mutation coverage:** no production Rust lines change; the diff-coverage log confirms that scope, and the mutation row is pending for the settled round, not evidence of a completed mutation campaign (`gate-logs/C4-diff-cov.log:10`; `check-gates.json:73`).
- **PASS, T4-batch-review and host-tikv:** the frozen logs show three clean review passes and successful feature compilation; neither outcome is presented as an independent rerun (`gate-logs/T4-batch-review.log:10`; `gate-logs/host-tikv.log:213`). The contribution-artifact row is **N/A** until its mandatory publish audit (`gate-logs/T4-contribution.log:10`).

The GC citation offset is a confirmed target-state caveat, not a patch defect. The disposable target represents `01d4403`, while the patch explicitly anchors its new line references to `6a34d54` (`patch.diff:209`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1429`). GitHub's comparison reports that revision two commits ahead, with a net 40-line addition to `gc.rs` (`reviewer-evidence/target-state.json:3`). On the supplied target, the named retention arm is at `crates/custodian/src/gc.rs:1044`, the retirement arm at `:1037`, and the inclusive grace comparison at `:767`. Those mechanisms were inspected and exercised there; affected historical line citations are grounded on the patch's revision note rather than treated as erroneous current-target coordinates.

Prior art was checked by all three affected paths: default-branch commit histories returned 14 proposal commits, 10 risk-register commits and 7 test-file commits, and closed-PR searches were run by each filename. I also fetched the actual changed-file lists for all 26 closed, unmerged PRs; none touched any of the three paths (`reviewer-evidence/prior-art.json`). No competing implementation of this correction surfaced. The supplied tree contains no `INTEGRATION.md`; no additional project-specific human-only checklist was available. The brief declares no external dependencies, and the specified in-process regression compiled and ran with the real Rust toolchain (`brief.md:106`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 975 (iteration 6)

I could not break the test leg, and I found no remaining sentence in 0016 that claims `W_write` bounds when bytes land. One finding needs a human: the `gc.rs` line numbers are still 40 lines off on this tree. Two notes at the end are informational only.

- NEEDS-HUMAN [human] — **The `gc.rs` citations are still 40 lines off on this tree. The patch now pins them to `6a34d54`, but that pin doesn't match the other citations in the same notes.** In this tree, `gc.rs:1084-1087` (cited 16 times; first use at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1370`, before the disclaimer) and `gc.rs:1077-1083` (6 times) are part of `commit_sweep`'s doc comment. `gc.rs:805-813` (cited at 0016:1684 and 0016:2668) is the expired-pending `None` arm. The arms the text means are at `crates/custodian/src/gc.rs:1037-1047`, and the grace check is at `gc.rs:766-771`. `gc.rs:1012-1028`, `:1063-1090` and `:1002-1039` are shifted by the same 40 lines. The patch handles this with one parenthetical at 0016:1429-1430: "Line citations in the #975 notes are to `main` at `6a34d54`". That sentence is wrong for most of the notes. Every other citation in them matches this tree, not a different revision: `gc.rs:60-62`, `:277-285`, `:287-302`, `crates/traits/src/lib.rs:1128-1141`, `retirement/sessions.rs:765-785`, `retirement.rs:183-188`, `staged.rs:17-19`, and `gc_mark_sweep.rs` B(viii) at `:1201`. So the notes cite two revisions while claiming to cite one, and the brief's own `6a34d54` numbers match this tree everywhere except high in `gc.rs`. `6a34d54` is not in this checkout, so I could not check the pin. The gate logs show C4/T4 ran in a different worktree (`PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`), which may explain why T4 passed clean this round when earlier rounds flagged the same lines. Five `[impl]` rounds have not settled this, so a human should say which base the PR targets. If it is this tree, the fix is mechanical: subtract 40 and drop the disclaimer. If it is `6a34d54`, the non-`gc.rs` citations need checking against that revision instead.

- **Tried to refute the test leg and could not.** `crates/custodian/tests/multipart_session_terminal.rs:1796` (`e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark`). I ran it in a scratch copy of this tree:
  - Patched tree: green, along with E2 and E3.
  - **Negation 1** (delete the `event-may-await-write` arm, `gc.rs:1044-1047`): the new leg fails at `:1806` ("…survives the setup's past-grace pass"). That matches its doc comment at `:1791-1795`, which now states the iteration-1 correction accurately. The original E2 and E3 still pass under this negation, so this leg is the only one in the file that pins retention.
  - **Negation 2** (keep event marks only until `LATE_WRITE_DEADLINE_MILLIS + 100_000`, then sweep them): the setup passes, and the leg fails at the byte-identical check (`:1819`). So the three long passes are not redundant; they catch a sweep that keys on a larger age.
  - It runs the production path: the real `reconcile_step` through `Rig::gc` (`:947-971`) and the real reaper walk through `drain_until_ended`.
  - It cannot pass for the wrong reason. Under `Defer`, an unmarked late fragment is kept (E3, `:1759-1776`), so `assert_gone(&[late])` holds only if the walk's mark is still there.
  - The `committed` positions are recomputed outside the rig (`:1800`), but if they drifted from `committed_object`, `assert_kept` would fail loudly. It could not pass silently.
  - C4-verify's "green-only" reason in `gate-logs/C4-verify.log` ("no separate `*/tests/*.rs`") is wrong: the leg *is* in a separate test file. The real reason is that there is no production change to revert. The gate does not block, and my negation runs above supply the red that gate could not.

- **Tried to refute the doc's new mechanism claims and could not.**
  - The walk's event `<upload-id>:<epoch>` can never parse as a retirement token. It has two fields, and `parse_retire_key` (`crates/core/src/multipart/keys.rs:721-739`) needs `s`/`g` plus three or five fields. Upload ids are 32 hex characters (`keys.rs:45-50`), so they contain no `:`.
  - The repoint pre-mark event `repoint:<chunk>:<nonce>` (`crates/custodian/src/premark.rs:632-634`) likewise never parses as a token.
  - "A compensated attempt adds no fourth" holds. `upload_part` (`crates/core/src/multipart/commit.rs:1705-1721`) reaches `commit_part`, the only place compensation runs, only with `StageOutcome::Staged`, and that means every write answered `Ok`.
  - Grepping 0016 for landing-bound phrasing ("strictly before", "lands within", "cannot land", "no straggler", "late-write deadline") finds only the hits the patch already qualified, plus X49's property (2), which is marked superseded.

- *Informational, not a finding (already deferred to #825, and the brief excludes #825).* The exception lists the patch adds to the headline invariants (0016:873-880, decision 4 rule 2 at 0016:1133-1141, 0016:2398-2402) are not complete. They leave out one post-deadline landing that is already deferred in the code. A mover's destination write answered `Unknown` can land after GC reclaimed its pre-mark through an earlier aborted attempt's bytes, which leaves those bytes unmarked (`crates/custodian/src/reconstruction/staged.rs:584-591`, `crates/custodian/src/premark.rs:111-116`). Under the rubric's rule that deferrals are settled, I'm not raising this. It matters only if a human wants those lists to be complete.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

The regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` checks retained mark bytes, late-fragment reclamation, and committed-fragment retention using the existing rig. The documentation's mark classifications and residuals at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1428` and `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1690` agree with the target implementation.

Frozen C4-ci evidence records the new test passing. C4-verify provides green-only evidence; no tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, lease/grace coordination state; boundaries: D servers ↔ custodian ↔ zonal metadata/coordination (§14.1–§14.2), through documentation and test coverage only.

No diff-scoped security findings. This patch has no runtime security effect: it changes design documentation and adds a regression test without weakening a production defence or an existing assertion.

- `crates/custodian/tests/multipart_session_terminal.rs:1796` adds coverage for marks surviving repeated GC passes beyond the write deadline and grace, followed by reclamation of a late fragment and preservation of committed fragments. This supports §14.5 **Premature GC** and §14.6–§14.7; the retention mechanism remains at `crates/custodian/src/gc.rs:1044`, with reference protection at `crates/custodian/src/gc.rs:740`.
- `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1665` and `docs/design/architecture/10-quality-risks-glossary.md:45` document existing acceptance-versus-publication limits and storage leaks owned by #1225. They do not introduce a new bypass of §14.5 **Torn write / half-commit**, **Premature GC**, or **Write-path DoS / resource exhaustion**. The deferred leaks are not new findings against this diff.

Read-only review; no builds or tests run. Frozen `gate-logs/C4-ci.log` records the new test, existing mark-sweep controls, and referenced-fragment protection test passing. `C4-verify` reports green-only evidence, not an independently verified red leg.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm this truthful account and regression pin satisfy the Alpha decision while #1225 remains open — indefinite ledger growth and unreclaimed late fragments remain storage costs that this slice does not eliminate (`docs/design/architecture/10-quality-risks-glossary.md:45`).
- [x] **The `gc.rs` citations are still 40 lines off on this tree. The patch now pins them to `6a34d54`, but that pin doesn't match the other citations in the same notes.** In this tree, `gc.rs:1084-1087` (cited 16 times; first use at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1370`, before the disclaimer) and `gc.rs:1077-1083` (6 times) are part of `commit_sweep`'s doc comment. `gc.rs:805-813` (cited at 0016:1684 and 0016:2668) is the expired-pending `None` arm. The arms the text means are at `crates/custodian/src/gc.rs:1037-1047`, and the grace check is at `gc.rs:766-771`. `gc.rs:1012-1028`, `:1063-1090` and `:1002-1039` are shifted by the same 40 lines. The patch handles this with one parenthetical at 0016:1429-1430: "Line citations in the #975 notes are to `main` at `6a34d54`". That sentence is wrong for most of the notes. Every other citation in them matches this tree, not a different revision: `gc.rs:60-62`, `:277-285`, `:287-302`, `crates/traits/src/lib.rs:1128-1141`, `retirement/sessions.rs:765-785`, `retirement.rs:183-188`, `staged.rs:17-19`, and `gc_mark_sweep.rs` B(viii) at `:1201`. So the notes cite two revisions while claiming to cite one, and the brief's own `6a34d54` numbers match this tree everywhere except high in `gc.rs`. `6a34d54` is not in this checkout, so I could not check the pin. The gate logs show C4/T4 ran in a different worktree (`PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`), which may explain why T4 passed clean this round when earlier rounds flagged the same lines. Five `[impl]` rounds have not settled this, so a human should say which base the PR targets. If it is this tree, the fix is mechanical: subtract 40 and drop the disclaimer. If it is `6a34d54`, the non-`gc.rs` citations need checking against that revision instead.
- [x] Residual (2) excludes a supported failure case. `brief.md:30-32` limits the unmarked late-fragment leak to an owned entry that will not decode, and `brief.md:37-38` requires documenting only those stated residuals. The target explicitly includes a write landing after the listing where the entry's “value [is] undecodable, or its placement damaged where the write went” (`crates/custodian/src/retirement.rs:185-188`). The implementation covers named positions and additional positions found by the listing (`crates/custodian/src/retirement/sessions.rs:765-785`); a later write to an omitted position escapes both even when the entry decodes. Broaden residual (2) to include damaged but decodable placement, and qualify the claimed coverage accordingly. The proposed E2-based test deliberately lands at a named position and cannot establish coverage of this omitted case.
- [x] The enumerated edit scope leaves the repaired argument contradicted elsewhere in the same proposal. `brief.md:33-39` requires eliminating the bounded-landing claim, but `brief.md:67-69` restricts edits to the listed sites. Unlisted `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1776` still requires asserting that a fragment “cannot land at or after its position's grace elapses”; `:2715-2718` repeats that deadline-based guarantee. Separately, `:1371-1390` and X87 at `:2626` promise deadline-based deletion of fragment-less planned-placement marks, contradicting the retained-event mechanism at `crates/custodian/src/gc.rs:1084-1087` and the brief's permanent-ledger-leak account. Expand the brief's documentation scope and acceptance check to reconcile these claims too; otherwise its new late-landing test contradicts the proposal's own required observable, and its “every claim” invariant (`brief.md:55-58`) remains unmet.
- [x] The new `gc.rs` citations in 0016 still don't match `$PDCA_TARGET`. This is the third round with this finding, and nothing moved. The patch adds the following, each with what the line on this target actually holds:
- [x] The patch adds about 108 net lines in the middle of 0016. That moves roughly 646 `0016:N` line citations (N ≥ 874) in `.rs`/`.md` files outside 0016, by between 5 and 108 lines. 185 of them cite the base range 1340-1599 alone. Before the patch they matched: I sampled `crates/core/src/multipart/commit.rs:5` (`0016:1420-1431`, the post-staging refusal rule) and `knobs.rs` (`0016:1466`, the `MAX_MAP_CHUNKS` row). The ones that cite the passages #975 corrects now point at unrelated text:
- [x] **The `gc.rs` citations are still 40 lines too high on the harness base. This is the fourth round to raise it, so treat it as a base mismatch, not a builder slip.** On the target, the `event-may-await-write` arm is `crates/custodian/src/gc.rs:1044-1047`, the `draining-retirement` arm is `:1037-1043`, the late-landing trade is `:972-988`, the sweep's rules doc is `:962-1009` and the `within-grace` check is `:766-772`. The patch cites `gc.rs:1084-1087` (15 times), `:1077-1083` (5), `:1012-1028` (4), `:1002-1039`, `:1063-1090` and `:805-813` (2). On this tree, `:1084-1087` is `commit_sweep`'s error doc and `:805-813` is the expired-pending `None` arm. The bad citations are on these lines of the patched `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: 1370, 1429, 1430, 1435, 1439, 1445, 1560, 1644, 1673, 1694, 1697, 1903, 1913, 2648, 2649, 2719, 2756, 2757, 2760, 2769, 2831 and 2852. Every citation into other files lands correctly here (`traits/src/lib.rs:1128-1141`, `retirement/sessions.rs:89-90`, `orphan.rs:119-126`, `premark.rs:497-510`, `staged.rs:17-19`, `keys.rs:722-726`, `retirement.rs:184-188`), as do the `gc.rs` citations at or below line 302. The brief and the body of getwyrd/wyrd#1225, both written at Plan against `origin/main` `6a34d54`, also cite `gc.rs:1084-1087`. Every gate ran in the builder's worktree (`gate-logs/C4-ci.log:4`, `PDCA_WORKTREE: /home/eddie/wyrd/wyrd.pdca-wt-l0`). So the builder's `gc.rs` probably differs from the harness base (`01d4403`) by 40 lines somewhere between line 302 and line 766. A human needs to decide which tree the PR targets. Then either re-run Check on that base, or have the builder re-cite. A fifth `[impl]` round will not converge.
- [x] **Code comments that cite 0016 by line number now point at unrelated text, and several paraphrase the claim this patch retracts.** The patch adds 134 net lines to 0016, starting at line 870. Code comments cite 0016 by line number in about 645 places past that point, and no gate checks them (`cargo xtask ci` passed). The worst cases cite exactly the passages the patch rewrote:
- [x] **getwyrd/wyrd#1225 does not yet list everything the patch now assigns to it.** Its body names residual (1) and the undecodable-entry case only. It also repeats "GC keeps every structured, non-`reclaiming` mark that carries an event forever", the overclaim that iterations 1 and 2 removed from 0016. The patch makes #1225 the owner of three more cases:
- [x] **The `gc.rs` line citations still point at different code on the tree Check ran.** Every #975 citation into `gc.rs` past line 302 is 40 lines off. The patch cites `gc.rs:1084-1087` for the event arm; on this tree that is `commit_sweep`'s doc comment, and the arm is at `crates/custodian/src/gc.rs:1044-1047`. The same 40-line shift holds for the rest: `1077-1083`→`1037-1043`, `1012-1028`→`972-988`, `1002-1039`→`962-999`, `1063-1090`→`1023-1050`, and `805-813`→`765-773` (the `within-grace` check). The shifted citations sit at 0016 lines 1370, 1436-1452, 1567, 1651, 1680, 1701-1704, 1911, 1921, 2656-2657, 2727, 2764-2777 and 2839-2860. This round, the builder answered four rounds of "[impl] re-locate" with one disclaimer at `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1429-1430`: "Line citations in the #975 notes are to `main` at `6a34d54`". Commit `6a34d54` is not in this checkout, so I cannot check that claim. The disclaimer also appears only once, so a reader of X49 or the knob row never sees it. Which commit the PR merges onto decides whether these numbers are right, and the builder cannot settle that by iterating; sending it back as `[impl]` again will loop. If the base is `01d4403`, subtract 40 and drop the disclaimer. If `main` really carries the longer `gc.rs`, rebase and re-run Check there. Every citation also names its arm (`event-may-await-write`, `draining-retirement`, `within-grace`), so a reader can still find the code. This is a trust problem for readers, not a false claim.
- [x] **The patch moves 0016's text, and production comments cite 0016 by line number.** The patch adds about 170 lines from 0016:870 onward. On this tree, 646 `0016:NNNN` citations past line 870, across 92 files, now point at shifted text. The worst are about 20 comments that cite the exact late-fragment argument this PR rewrites, `0016:1547-1576`. Examples: `crates/custodian/src/gc.rs:200`, `:206`, `:235`, `:243`; `crates/traits/src/lib.rs:817`, `:828`, `:891`, `:949`, `:1094`; `crates/chunkstore-fs/src/lib.rs:347`, `:400`, `:415`; `crates/core/src/multipart/stage.rs:35`, `:37`, `:50`; `crates/custodian/src/reconstruction.rs:139`; `crates/custodian/src/rebalance.rs:114`. After the patch, 0016:1551-1567 is the knob table. Also, `crates/custodian/src/gc.rs:977` cites `0016:1406-1408` as its source for "nothing else would ever delete one". The sentence it meant, which this patch now qualifies to say two kinds of mark have no deleter, is at 0016:1492-1495, and 1406-1408 is now the X96-style observation text. Re-pointing these means editing production files, which the brief rules out. A human should decide: accept the drift, allow comment-only re-pointing in this PR, or file a follow-up.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- issue_975: reviewer/adversary sandboxes checked base 01d4403 while origin/main was 6a34d54 — 4 rounds of false "gc.rs citations 40 lines off"; harness bug, file upstream (eduralph/pdca-harness).
- issue_975 follow-up: ~570 code comments cite 0016 by line number and drifted with this patch (~20 at the rewritten late-fragment passage); file a wyrd issue to re-point them or switch to section anchors.
- issue_975 follow-up: update getwyrd/wyrd#1225 body — add damaged-but-decodable placement and retirement cases, drop the "kept forever" overclaim.
