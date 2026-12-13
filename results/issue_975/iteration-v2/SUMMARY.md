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
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.35s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

#975 corrects proposal 0016's multipart late-publication guarantees, records the leaks owned by #1225, and pins retention of a named position's orphan mark beyond every deadline.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Alpha's documentation-and-regression scope and #1225 ownership are settled; production reclamation changes are excluded (`brief.md:4`, `brief.md:95`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing reproduced the original false landing bound; this existing-behavior pin intentionally has no pre-fix runtime failure, and removing the retention arm independently produced the required failing witness (`pdca-reviewer-975-evidence/base-comparison.log:13`, `pdca-reviewer-975-evidence/negation.log:151`). |
| C3 Change | PASS | The patch stays within the three permitted files and supplies the risk entry and named-position regression without changing production behavior (`docs/design/architecture/10-quality-risks-glossary.md:45`, `crates/custodian/tests/multipart_session_terminal.rs:1796`). |
| C4 Verification (red→green) | PASS | Independent runs passed 45 session tests and 21 mark-sweep tests; the retention-arm negation failed and restoration passed; the frozen full-CI log also records success (`pdca-reviewer-975-evidence/session-suite.log:52`, `pdca-reviewer-975-evidence/gc-mark-suite.log:28`, `pdca-reviewer-975-evidence/restored-green.log:8`, `gate-logs/C4-ci.log:5776`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Qualify the remaining deadline-driven pre-mark deletion account in decision 4.2 and X88 — it contradicts indefinite retention and leaves the brief's no-overclaim criterion unmet (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1347`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2696`, `crates/custodian/src/gc.rs:1044`). |
| T1 Structure | PASS | The regression exercises the existing deployed reconciliation seam and real metadata backend; no new dependency direction or production abstraction is introduced (`crates/custodian/tests/multipart_session_terminal.rs:9`, `crates/custodian/tests/multipart_session_terminal.rs:1799`). |
| T2 Shape | PASS | Exact stored mark bytes, event class, late-fragment removal, and committed-fragment survival are asserted directly; draft status permits the prose edits and the X-register remains tabular (`crates/custodian/tests/multipart_session_terminal.rs:1818`, `crates/custodian/tests/multipart_session_terminal.rs:1828`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:4`). |
| T3 Runtime | PASS | One rig clock drives the long GC passes, and the negative control demonstrates that the test can detect the forbidden mark loss; production runtime behavior is unchanged (`crates/custodian/tests/multipart_session_terminal.rs:968`, `crates/custodian/tests/multipart_session_terminal.rs:1815`, `pdca-reviewer-975-evidence/negation.log:151`). |
| T4 Contribution | PASS | Affected-path merged history and closed/rejected work were checked; the frozen rubric review and TiKV compile passed. Contribution-artifact audit is N/A until its required publish rerun (`pdca-reviewer-975-evidence/prior-art.json:2`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`, `gate-logs/host-tikv.log:213`). |
| T5 Judgment | PASS | The covered named-position case is distinguished from the accepted leaks and retirement-token exception; the patch adds no capability probe or runtime symptom guard and does not reopen deferred production work (`crates/custodian/tests/multipart_session_terminal.rs:1785`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1413`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1633`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the corrected design record and regression are sufficient for Alpha handover with the storage leaks owned by #1225 — automated retention checks cannot decide that operational trade (`docs/design/architecture/10-quality-risks-glossary.md:45`, `brief.md:4`). |

One builder-fixable documentation inconsistency remains; the independent regression, negation, and document checks pass. This is an advisory correction, not a deterministic acceptance gate.

**Remaining correction.** Decision 4.2 still says a worker can pause before authorizing its write while GC ages its empty pre-mark through `G_orphan`, CASes it to `reclaiming`, and removes it (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1344`). X88 repeats that execution without a historical/as-designed qualification (`:2696`). The new text explicitly identifies a repoint nonce as an event whose empty mark is retained indefinitely (`:1421`). On the target, the grace path reaches only listed fragments (`crates/custodian/src/gc.rs:60`), while the fragment-less sweep retains this non-retirement event class (`:1044`). B(viii), which includes repoint nonces, passed independently (`crates/custodian/tests/gc_mark_sweep.rs:1210`; `pdca-reviewer-975-evidence/gc-mark-suite.log:13`). Qualify these two passages as the historical design motivating `W_repoint`, and state the actual retention behavior, as the patch already does for X49/X87/X91. This is a prose correction within `brief.md:59` and `brief.md:95`, not a request to implement #825, #1100, or #1225.

**Independent evidence.** Stash/pop reproduced the original contradictory sentence and restored the patch byte-for-byte. The new test passed, failed with exit 101 when only the `event-may-await-write` branch was temporarily removed, and passed again after byte-for-byte restoration. The failure occurs during the setup mark read at `crates/custodian/tests/multipart_session_terminal.rs:1806`, before the three additional long passes, exactly as the revised comment states. The complete session suite passed 45/45 and mark-sweep suite 21/21. `cargo fmt --all -- --check`, `typos`, docs lint, and `git diff --check` passed (`pdca-reviewer-975-evidence/validators.log:1`); the renderer generated 100 pages and passed its link audit (`pdca-reviewer-975-evidence/docs-render.log:2`). The acceptance-term scan was read in context; the remaining correction above is the outstanding contradictory corollary (`pdca-reviewer-975-evidence/acceptance-scan.log:31`).

The focused commands were `cargo test --offline -p wyrd-custodian --test multipart_session_terminal` and `cargo test --offline -p wyrd-custodian --test gc_mark_sweep`, run against the disposable target with build and temporary output under this review directory. The negation used the first command with `e2_a_fragment_landing_past_every_deadline_at_a_named_position_finds_the_walks_mark -- --exact --nocapture`. This exercises the requested in-process retention property; it does not claim to reproduce a physical hung-device publication. No external dependency is required by this slice (`brief.md:106`).

**Frozen gate evidence.** The instance-scoped wrappers were adjudicated from their captured logs; their absence from the target is expected. Full workspace CI is supported by its log, rather than claimed as an independent full rerun here.

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | The log includes typos, docs lint/render, guards, fmt, clippy, build, tests, dependency checks and DST; it names the new regression as passing and ends with all checks passed (`gate-logs/C4-ci.log:2157`, `gate-logs/C4-ci.log:5776`). |
| C4-verify | PASS | Green-only custodian run; the log explicitly says no isolated pre-fix runtime red was run. Independent negation supplies the planned falsification, without relabeling this gate as red→green (`gate-logs/C4-verify.log:208`). |
| C4-diff-cov | N/A | No production Rust lines changed, exactly as the captured output states (`gate-logs/C4-diff-cov.log:10`). |
| C5-mutants | N/A | The configured row is pending for the settled round and carries no completed mutation result; this diff has no production-code mutation subject. The specific retention-arm negation was run independently (`check-gates.json`, `pdca-reviewer-975-evidence/negation.log:1`). |
| T4-batch-review | PASS | Three captured review passes report no findings; the independent prose finding above remains advisory (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both metadata-TiKV and server feature compilations finish successfully; this is compilation evidence, not a live-service test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

**Target-state caveat.** Source citations above are relative to `$PDCA_TARGET`, the disposable `target/` directory. Its synthetic base identifies `01d4403d37760267ee925cf414ad659d19ef55b2`, whereas the brief identifies `6a34d54`; several patch citations therefore do not resolve to the same lines in this snapshot. In particular, the patch's `gc.rs:1084` retention arm is at target `gc.rs:1044`, and its grace-check citation `:806` is at target `:767`. I relocated the logic for this review and used `patch.diff` for the intended added citations. This is a target/base alignment caveat, not a patch compilation defect or a revived citation finding. The target compiled and both test suites passed; all temporary source changes were restored.

**Prior art.** GitHub default-branch history was queried by each of the three exact affected paths (14 proposal commits, 10 risk-register commits, and 7 session-test commits). Closed PR searches by filename found related merged work, including [#1082](https://github.com/getwyrd/wyrd/pull/1082), whose documented late-landing residual agrees with this slice. All three returned closed, unmerged, non-Dependabot PRs (#647, #400, #336) were checked by their actual changed filenames; none intersects these paths. No prior implementation or rejected equivalent of this correction was found. Query results and path intersections are recorded in `pdca-reviewer-975-evidence/prior-art.json`. The supplied rubric was applied; DCO was not independently judged, and the accepted production deferrals remain settled. No `INTEGRATION.md` was supplied or present under the target, so no additional project-specific human-only checklist was available beyond the mandated fitness decision.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 975 (post-deadline-publication-owner)

Grounded on `$PDCA_TARGET` (pre-fix base `01d4403` with the patch applied). I re-ran the
evidence myself in a scratch copy; findings first, failed refutation attempts after.

## Findings

- NEEDS-HUMAN [impl] — **The `gc.rs` line citations are still wrong on this base. This is the same finding the iteration-1 carry-forward raised, and it is not fixed.** Every new `gc.rs` citation past line 302 is exactly 40 lines too high. `gc.rs:1084-1087` is cited 13 times as the `event-may-await-write` keep (0016:1424, 1518, 1601, 1843, 1853, 2587, 2588, 2658, 2695, 2699, 2708, 2770, 2790). On the target, `crates/custodian/src/gc.rs:1084-1087` is `commit_sweep`'s doc comment ("An `Err` ends the pass…"). The arm is `gc.rs:1044-1047`. The same +40 shift breaks the other new citations: `gc.rs:1077-1083` for the retirement-drain arm (0016:1414, 2699) should be `:1037-1043`; `gc.rs:1063-1090` for "its arms" (0016:1408) should be `:1020-1050`; `gc.rs:1002-1040` for "its rules" (0016:1407) should be `:962-999`; `gc.rs:1012-1028` for the accepted late landing (0016:1419, 2695, 2770) should be `:972-988`; and `gc.rs:806-813` for the inclusive `≥` grace check (0016:1628, 2587) points at the expired-pending `None` arm, when the check is `gc.rs:766-771`. The citations below line 302 (`:60-63`, `:277-285`, `:287-302`) are correct. A constant +40 shift suggests the builder read a different `gc.rs` revision than the harness's pre-fix base. Either re-locate the citations on the base the PR targets, or confirm that base and re-run Check on it. Today the patch's central citation, the one #975 exists to make honest, points at unrelated text.

- NEEDS-HUMAN [impl] — **The headline invariant exceptions leave out the leak the patch itself now documents.** The new decision 4.2 paragraph (0016:1414-1420) says a compensated attempt's straddling publication can land after GC swept its drained retirement mark, and is then "left unmarked, and GC keeps it" (`gc.rs:983-988`). That fragment is residue of a failed in-flight part (decision 5 rule 2, 0016:1648), and nothing reclaims it. But the three exceptions the patch adds name only "the two late-fragment residuals rule 1 names": 0016:873-876, 0016:1831-1834 and 0016:2318-2321. Decision 4 rule 2 is also untouched: "There is therefore no instant at which a durable byte is both unprotected and unevidenced — invariant (2) restated" (0016:1128-1129). Residual (2) and the compensated-attempt leak are both exactly such bytes. The fix is to add the compensated-attempt leak to each exception and give 0016:1128 the same one-clause qualifier. This is the headline-invariant class iteration 1 raised; these sites were missed.

- NEEDS-HUMAN [impl] — **Blanket class statements are still contradicted within the same sentence or cell** (the iteration-1 class, reworded but not removed). 0016:1377 says "one whose writer may still be publishing is kept however old". X87's bold note (0016:2695) says "as landed, the sweep keeps a mark whose writer may still be publishing". The file-change list (0016:2770) says "not a mark whose writer may still be publishing: … while a retirement drain's mark is swept …, accepting that a straddling write then lands unmarked". Each statement then names the case it gets wrong: a compensated attempt's writer may still be publishing, and its mark is swept (`gc.rs:983-988`, arm `:1037-1043`). Separately, "the reaper's marks" and "The reaper's teardown marks are of the last kind" (0016:1426, 1518, 1596, 2789; risk row `docs/design/architecture/10-quality-risks-glossary.md:45`) name the wrong class. An Abort teardown also marks `part:` records under the session's `retire:bytes:` token `s:<id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`; the test file's `teardown()` at `crates/custodian/tests/multipart_session_terminal.rs:1102-1108`, used by `retired_under` at `:1665-1669`). The sweep removes those marks once their obligation drains. The late-fragment argument is unaffected, because a `part:` chunk's fragments all land before its commit (`crates/custodian/src/retirement.rs:183`). But the class that is actually kept is "the owned-staging walk's marks" (`<upload-id>:<epoch>`), and the sentences should say that.

## Refutation attempts that failed

- **Red→green evidence holds.** The new leg passes on the patched tree. In a scratch copy I deleted the `event-may-await-write` arm (`crates/custodian/src/gc.rs:1044-1047`), and the leg then fails at `crates/custodian/tests/multipart_session_terminal.rs:1806` ("the walk's mark over FragmentId { chunk: 24007, index: 3 } on 3 … survives the setup's past-grace pass"). That matches its corrected doc comment (`:1791-1794`). Under the same change the existing E2 leg (`:1753`) still passes, so the new leg adds coverage E2 did not have. It drives production GC through `rig.gc()`, not a copy of it. C4-verify is green-only by design (brief posture (a)). This negation is the red.
- **Passing for the wrong reason?** No. The marks at servers 3 and 4 are in the fleet (`Rig::new(6)`), and the negation proves the sweep reaches them, so the keep is not `server-not-in-fleet`. The byte-identical check (`:1818-1825`) would catch a re-stamp or a re-creation, because the clock has moved. The one limit is that no finite test pins "forever": a change that kept these marks for an hour would pass. That is inherent, not a defect.
- **Can the walk's event be read as a retirement token?** No. `<upload-id>:<epoch>` cannot parse as one. `UploadId` is 32 lowercase hex characters with no `:` (`crates/core/src/multipart/keys.rs:30-46`, `is_token`), and every token spelling starts with `s:` or `g:` (`keys.rs:721-739`).
- **Another deleter of the walk's marks?** None found. The grace arm acts only on listed fragments (`gc.rs:60-62`), and the post-restore pass marks but deletes nothing (`crates/custodian/src/restore.rs:26-28`). The core claim (a late landing at a named position stays evidenced, past every deadline) holds on this base.
- **Other citations checked and correct:** `crates/traits/src/lib.rs:1128-1141`, `:872-892`; `crates/chunkstore-fs/src/lib.rs:367`, `:403`; `crates/core/src/metadata/orphan.rs:119-126`; `crates/custodian/src/retirement/sessions.rs:89-90`, `:765-785`; `crates/custodian/src/retirement.rs:184-188`; `crates/core/src/multipart/stage.rs:46-56`, `:122-123`; `AGENTS.md:196`; B(viii) and B(ix) in `crates/custodian/tests/gc_mark_sweep.rs:1201`, `:1264`.

## Note (not a NEEDS-HUMAN item)

- The roughly 70 inserted lines shift every `0016:NNNN` citation in code that points past 0016:873. One example sits in the patch's own evidence chain. The patch cites `crates/core/src/multipart/stage.rs:46-56` as backing, and `stage.rs:50` cites "position coverage, `0016:1549-1552`". After the patch, that range is expired-pending text, and position coverage is at 0016:1590. Every 0016 edit (#1122 too) causes this kind of drift, the brief requires inserted notes, and production files are out of scope, so this is for awareness only.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1407`: Re-ground the new GC citations on the supplied target. The thirteen references to `gc.rs:1084-1087` point into `commit_sweep` error-handling documentation; the `event-may-await-write` arm is actually at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1414 is at `crates/custodian/src/gc.rs:1037`, its late-publication rationale cited at line 1419 is at `crates/custodian/src/gc.rs:983`, and the inclusive grace check cited at line 1628 is at `crates/custodian/src/gc.rs:767`. The sweep overview's ranges at lines 1407–1408 also miss the described rules/arms. Correct these references throughout the changed prose and tables so readers can verify the documented mechanism against the code.

No additional correctness bugs or material reuse, simplification, or efficiency findings. The new test exercises retained marks and eventual reclamation using the existing rig. Frozen `C4-ci` evidence records that test passing and all CI checks passing; `C4-verify` is green-only. No tests were rerun against the read-only target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and multipart/orphan metadata; boundaries: D servers, custodian, and zonal metadata/coordination (§14.1–14.2), touched through documentation and test coverage only.

- **No security findings in this diff.** It has no runtime security effect: no production code, dependencies, permissions, or input boundaries change. The added regression at `crates/custodian/tests/multipart_session_terminal.rs:1796` checks that the walk's marks survive repeated GC passes beyond the deadline, then asserts reclamation of the late fragment and preservation of committed fragments (`:1814`, `:1834`). This strengthens coverage of the orphan-ledger defence without relaxing reader-safe reclamation (§14.5 **Premature GC**, §14.6–14.7).
- The documentation distinguishes retained owned-walk marks from sweepable drained-retirement marks (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1402`), matching the target's branch ordering at `crates/custodian/src/gc.rs:1037`. The risk row at `docs/design/architecture/10-quality-risks-glossary.md:45` records existing storage/ledger leaks and assigns #1225; it introduces no new weakening of §14.5 **Torn write / half-commit observable**, **Premature GC**, or **Write-path DoS / resource exhaustion**. Those deferred leaks are not raised again.

Read-only review. Frozen `gate-logs/C4-ci.log` reports the new regression and existing B(viii), B(ix), E2 and E3 tests passing. `C4-verify` supplies green-only evidence, not a demonstrated negation. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Qualify the remaining deadline-driven pre-mark deletion account in decision 4.2 and X88 — it contradicts indefinite retention and leaves the brief's no-overclaim criterion unmet (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1347`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2696`, `crates/custodian/src/gc.rs:1044`).
- [ ] Validation — fitness-to-purpose — Confirm that the corrected design record and regression are sufficient for Alpha handover with the storage leaks owned by #1225 — automated retention checks cannot decide that operational trade (`docs/design/architecture/10-quality-risks-glossary.md:45`, `brief.md:4`).
- [ ] **The `gc.rs` line citations are still wrong on this base. This is the same finding the iteration-1 carry-forward raised, and it is not fixed.** Every new `gc.rs` citation past line 302 is exactly 40 lines too high. `gc.rs:1084-1087` is cited 13 times as the `event-may-await-write` keep (0016:1424, 1518, 1601, 1843, 1853, 2587, 2588, 2658, 2695, 2699, 2708, 2770, 2790). On the target, `crates/custodian/src/gc.rs:1084-1087` is `commit_sweep`'s doc comment ("An `Err` ends the pass…"). The arm is `gc.rs:1044-1047`. The same +40 shift breaks the other new citations: `gc.rs:1077-1083` for the retirement-drain arm (0016:1414, 2699) should be `:1037-1043`; `gc.rs:1063-1090` for "its arms" (0016:1408) should be `:1020-1050`; `gc.rs:1002-1040` for "its rules" (0016:1407) should be `:962-999`; `gc.rs:1012-1028` for the accepted late landing (0016:1419, 2695, 2770) should be `:972-988`; and `gc.rs:806-813` for the inclusive `≥` grace check (0016:1628, 2587) points at the expired-pending `None` arm, when the check is `gc.rs:766-771`. The citations below line 302 (`:60-63`, `:277-285`, `:287-302`) are correct. A constant +40 shift suggests the builder read a different `gc.rs` revision than the harness's pre-fix base. Either re-locate the citations on the base the PR targets, or confirm that base and re-run Check on it. Today the patch's central citation, the one #975 exists to make honest, points at unrelated text.
- [ ] **The headline invariant exceptions leave out the leak the patch itself now documents.** The new decision 4.2 paragraph (0016:1414-1420) says a compensated attempt's straddling publication can land after GC swept its drained retirement mark, and is then "left unmarked, and GC keeps it" (`gc.rs:983-988`). That fragment is residue of a failed in-flight part (decision 5 rule 2, 0016:1648), and nothing reclaims it. But the three exceptions the patch adds name only "the two late-fragment residuals rule 1 names": 0016:873-876, 0016:1831-1834 and 0016:2318-2321. Decision 4 rule 2 is also untouched: "There is therefore no instant at which a durable byte is both unprotected and unevidenced — invariant (2) restated" (0016:1128-1129). Residual (2) and the compensated-attempt leak are both exactly such bytes. The fix is to add the compensated-attempt leak to each exception and give 0016:1128 the same one-clause qualifier. This is the headline-invariant class iteration 1 raised; these sites were missed.
- [ ] **Blanket class statements are still contradicted within the same sentence or cell** (the iteration-1 class, reworded but not removed). 0016:1377 says "one whose writer may still be publishing is kept however old". X87's bold note (0016:2695) says "as landed, the sweep keeps a mark whose writer may still be publishing". The file-change list (0016:2770) says "not a mark whose writer may still be publishing: … while a retirement drain's mark is swept …, accepting that a straddling write then lands unmarked". Each statement then names the case it gets wrong: a compensated attempt's writer may still be publishing, and its mark is swept (`gc.rs:983-988`, arm `:1037-1043`). Separately, "the reaper's marks" and "The reaper's teardown marks are of the last kind" (0016:1426, 1518, 1596, 2789; risk row `docs/design/architecture/10-quality-risks-glossary.md:45`) name the wrong class. An Abort teardown also marks `part:` records under the session's `retire:bytes:` token `s:<id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`; the test file's `teardown()` at `crates/custodian/tests/multipart_session_terminal.rs:1102-1108`, used by `retired_under` at `:1665-1669`). The sweep removes those marks once their obligation drains. The late-fragment argument is unaffected, because a `part:` chunk's fragments all land before its commit (`crates/custodian/src/retirement.rs:183`). But the class that is actually kept is "the owned-staging walk's marks" (`<upload-id>:<epoch>`), and the sentences should say that.
- [ ] `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1407`: Re-ground the new GC citations on the supplied target. The thirteen references to `gc.rs:1084-1087` point into `commit_sweep` error-handling documentation; the `event-may-await-write` arm is actually at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1414 is at `crates/custodian/src/gc.rs:1037`, its late-publication rationale cited at line 1419 is at `crates/custodian/src/gc.rs:983`, and the inclusive grace check cited at line 1628 is at `crates/custodian/src/gc.rs:767`. The sweep overview's ranges at lines 1407–1408 also miss the described rules/arms. Correct these references throughout the changed prose and tables so readers can verify the documented mechanism against the code.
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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Qualify the remaining deadline-driven pre-mark deletion account in decision 4.2 and X88 — it contradicts indefinite retention and leaves the brief's no-overclaim criterion unmet (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1347`, `docs/design/proposals/draft/0016-multipart-commit-protocol.md:2696`, `crates/custodian/src/gc.rs:1044`).; **The `gc.rs` line citations are still wrong on this base. This is the same finding the iteration-1 carry-forward raised, and it is not fixed.** Every new `gc.rs` citation past line 302 is exactly 40 lines too high. `gc.rs:1084-1087` is cited 13 times as the `event-may-await-write` keep (0016:1424, 1518, 1601, 1843, 1853, 2587, 2588, 2658, 2695, 2699, 2708, 2770, 2790). On the target, `crates/custodian/src/gc.rs:1084-1087` is `commit_sweep`'s doc comment ("An `Err` ends the pass…"). The arm is `gc.rs:1044-1047`. The same +40 shift breaks the other new citations: `gc.rs:1077-1083` for the retirement-drain arm (0016:1414, 2699) should be `:1037-1043`; `gc.rs:1063-1090` for "its arms" (0016:1408) should be `:1020-1050`; `gc.rs:1002-1040` for "its rules" (0016:1407) should be `:962-999`; `gc.rs:1012-1028` for the accepted late landing (0016:1419, 2695, 2770) should be `:972-988`; and `gc.rs:806-813` for the inclusive `≥` grace check (0016:1628, 2587) points at the expired-pending `None` arm, when the check is `gc.rs:766-771`. The citations below line 302 (`:60-63`, `:277-285`, `:287-302`) are correct. A constant +40 shift suggests the builder read a different `gc.rs` revision than the harness's pre-fix base. Either re-locate the citations on the base the PR targets, or confirm that base and re-run Check on it. Today the patch's central citation, the one #975 exists to make honest, points at unrelated text.; **The headline invariant exceptions leave out the leak the patch itself now documents.** The new decision 4.2 paragraph (0016:1414-1420) says a compensated attempt's straddling publication can land after GC swept its drained retirement mark, and is then "left unmarked, and GC keeps it" (`gc.rs:983-988`). That fragment is residue of a failed in-flight part (decision 5 rule 2, 0016:1648), and nothing reclaims it. But the three exceptions the patch adds name only "the two late-fragment residuals rule 1 names": 0016:873-876, 0016:1831-1834 and 0016:2318-2321. Decision 4 rule 2 is also untouched: "There is therefore no instant at which a durable byte is both unprotected and unevidenced — invariant (2) restated" (0016:1128-1129). Residual (2) and the compensated-attempt leak are both exactly such bytes. The fix is to add the compensated-attempt leak to each exception and give 0016:1128 the same one-clause qualifier. This is the headline-invariant class iteration 1 raised; these sites were missed.; **Blanket class statements are still contradicted within the same sentence or cell** (the iteration-1 class, reworded but not removed). 0016:1377 says "one whose writer may still be publishing is kept however old". X87's bold note (0016:2695) says "as landed, the sweep keeps a mark whose writer may still be publishing". The file-change list (0016:2770) says "not a mark whose writer may still be publishing: … while a retirement drain's mark is swept …, accepting that a straddling write then lands unmarked". Each statement then names the case it gets wrong: a compensated attempt's writer may still be publishing, and its mark is swept (`gc.rs:983-988`, arm `:1037-1043`). Separately, "the reaper's marks" and "The reaper's teardown marks are of the last kind" (0016:1426, 1518, 1596, 2789; risk row `docs/design/architecture/10-quality-risks-glossary.md:45`) name the wrong class. An Abort teardown also marks `part:` records under the session's `retire:bytes:` token `s:<id>:<epoch>` (`crates/core/src/multipart/keys.rs:722-726`; the test file's `teardown()` at `crates/custodian/tests/multipart_session_terminal.rs:1102-1108`, used by `retired_under` at `:1665-1669`). The sweep removes those marks once their obligation drains. The late-fragment argument is unaffected, because a `part:` chunk's fragments all land before its commit (`crates/custodian/src/retirement.rs:183`). But the class that is actually kept is "the owned-staging walk's marks" (`<upload-id>:<epoch>`), and the sentences should say that.; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:1407`: Re-ground the new GC citations on the supplied target. The thirteen references to `gc.rs:1084-1087` point into `commit_sweep` error-handling documentation; the `event-may-await-write` arm is actually at `crates/custodian/src/gc.rs:1044`. Likewise, the retirement-token arm cited at proposal line 1414 is at `crates/custodian/src/gc.rs:1037`, its late-publication rationale cited at line 1419 is at `crates/custodian/src/gc.rs:983`, and the inclusive grace check cited at line 1628 is at `crates/custodian/src/gc.rs:767`. The sweep overview's ranges at lines 1407–1408 also miss the described rules/arms. Correct these references throughout the changed prose and tables so readers can verify the documented mechanism against the code.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
