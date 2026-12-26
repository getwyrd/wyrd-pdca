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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.4% — 245 of 268 instrumentable changed lines executed (floor 80%); 268 of 1084 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.78s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1311: preserve a vacated fragment's full reader grace across interrupted mark settlement; two implementation defects remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines falsifiable grace, reclamation and convergence outcomes for both movers, explicitly extends coverage to undecodable marks, and excludes the tracked re-placement race (brief.md:15, brief.md:79, brief.md:206). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix leaves the new integration test compiling with six failures, including premature reclamation; both changed DST tests also fail on base production (reviewer-red.log:64; reviewer-dst-red.log:31; crates/custodian/tests/vacated_mark_settlement.rs:645). |
| C3 Change | PASS | The patch stays within the authorized storage lifecycle and documents its new persisted record in the same change; the restored target passes reverse-application and whitespace checks (brief.md:71; crates/core/src/metadata.rs:465; docs/design/architecture/05-building-block-view.md:260). |
| C4 Verification (red→green) | PASS | The supplied regression independently changes from six failures to ten passes, and a failing DST seed replays green; full CI's local submodule caveat is separated below from the original gate's successful audit (reviewer-green.log:18; reviewer-dst-green.log:11; gate-logs/C4-ci.log:5676). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Close R1 before claiming full grace: a refused standing settlement record can disappear without invalidating adoption, and both movers' vacated fragments were reclaimed at move + 1 ms (crates/custodian/src/vacated.rs:165; crates/custodian/src/premark.rs:652; reviewer-probes.log:6). |
| T1 Structure | PASS | Shared keys and the existing mark codec preserve the narrow MetadataStore seam and exact-byte settlement conditions; the lifecycle remains owned by the custodian (crates/core/src/metadata.rs:482; crates/custodian/src/vacated.rs:176; crates/custodian/src/premark.rs:609). |
| T2 Shape | PASS | The settlement walk bounds retained records and reaches later work despite damaged entries, while canonical key checks prevent acting on alternate spellings (crates/custodian/src/vacated.rs:55, crates/custodian/src/vacated.rs:275, crates/custodian/src/vacated.rs:626). |
| T3 Runtime | FAIL | R2 crosses the transaction envelope: a valid 100-fragment repair sends 503 operations against the 500-operation budget, versus 303 on the base (crates/custodian/src/premark.rs:640; crates/custodian/src/premark.rs:644; crates/core/src/multipart/knobs.rs:283; reviewer-probes.log:7; reviewer-budget-base.log:8). |
| T4 Contribution | FAIL | The batch review's four unresolved reports reduce to the two independently confirmed defects below; their disposition is still owed. Contribution-artifact auditing itself is N/A until publish (gate-logs/T4-batch-review.log:13; gate-logs/T4-contribution.log:10). |
| T5 Judgment | NEEDS-HUMAN [impl] | Extend the regressions to changing refused settlement records and wide repairs: the existing damaged-record test preserves that record until 100 grace periods, so the supplied green suite misses R1 and R2 (crates/custodian/tests/vacated_mark_settlement.rs:1155; crates/custodian/tests/vacated_mark_settlement.rs:1179; crates/custodian/src/vacated.rs:696). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the pre-first-release format change and rollout/operator-repair contract after R1 and R2 are addressed: older custodians ignore the protection, so operational acceptance remains a human decision (brief.md:151; docs/design/architecture/08-crosscutting-concepts.md:93). |

Source citations beginning `crates/` or `docs/` refer to the supplied `$PDCA_TARGET`; evidence logs refer to this review directory. The source matches the patch and is not stale. Review experiments live separately under `pdca-reviewer-1311-probes/`; production and supplied tests were restored unchanged.

1. **R1 — P1: a refused settlement record is an observation, not durable protection for the adoption.** `Debt::owe` adds neither a precondition nor a replacement when the existing record is refused (`crates/custodian/src/vacated.rs:163`). Adoption proceeds, and `Unrecorded` bypasses settlement (`crates/custodian/src/premark.rs:644`, `crates/custodian/src/premark.rs:652`). I seeded a refused source mark and refused settlement record, paused each mover immediately before adoption, replaced the mark with an old readable timestamp, and cleared the record. Both movers returned `Changed` with the new placement and no settlement record; a subsequent GC pass under `Defer` deleted the source at move + 1 ms, inside its 60,000 ms grace (reviewer-probes.log:6, reviewer-probes.log:14).

   A second probe repaired only the source mark and let a real concurrent in-place repair remove the settlement record in its pre-mark (`crates/custodian/src/premark.rs:529`). The first adoption still succeeded; subsequent `Reclaim` GC again deleted the source at +1 ms for both movers (reviewer-probes.log:13, reviewer-probes.log:19). GC began after the passes, and the in-place write had already finished: this does not depend on #1314's overlapping re-placement or #1100's late fragment write. The operator-only probe establishes the defect without either concurrent repair. Preserve durable evidence when a refused standing record changes; add regression coverage for this case. The first three frozen batch findings describe this one defect.

2. **R2 — P2: the added debt operations exceed the adoption budget.** A real reconstruction with RS(1,100), one surviving fragment, 100 replacement servers and undecodable source marks reaches an adoption containing 301 preconditions, 101 puts and 101 deletes: **503 operations**. The identical probe against base production reaches **303 operations** and passes the budget assertion (reviewer-probes.log:7; reviewer-budget-base.log:8). The additions are assembled without a whole-batch bound before `meta.commit` (`crates/custodian/src/premark.rs:640`, `crates/custodian/src/premark.rs:644`). Account for the new operations while preserving atomic adoption and progress within `MAX_BATCH_OPS`. This establishes an envelope violation, not a measured backend timeout; its impact is loss of the calibrated termination margin described at `crates/core/src/multipart/knobs.rs:271`.

The reviewer probes are reproducible from this directory:

```sh
cargo test --manifest-path pdca-reviewer-1311-probes/Cargo.toml --offline reviewer_ -- --nocapture
```

All three assertions fail with the submitted production patch; two exercise R1 and one exercises R2. They reuse the supplied test's real `reconcile_step`/in-memory-redb fixture and compile against the target's production crates.

Verification evidence supports the following limited conclusions:

- **PASS — per-fix reproduction:** `cargo test --locked --offline -p wyrd-custodian --test vacated_mark_settlement` ran with tracked changes stashed and again after restoration: six failures, then ten passes. The frozen verify log independently records the same outcome (reviewer-red.log:64; reviewer-green.log:18; gate-logs/C4-verify.log:75).
- **PASS — seeded simulation:** with only production changes stashed, both `an_unreadable_vacated_mark*` tests compiled and failed. After restoration, `MADSIM_TEST_SEED=1798229815876807176 RUSTFLAGS='--cfg madsim' cargo test --locked --offline -p wyrd-dst --test custodian an_unreadable_vacated_mark_never_costs_the_grace -- --exact --nocapture` passed. The patched full DST custodian suite also passed 72 tests, with one pre-existing ignored test; its schedule-coverage test asserts actual GC swap attempts before and after the move's landing (reviewer-dst-red.log:31; reviewer-dst-green.log:11; reviewer-ci.log:5786; crates/dst/tests/custodian.rs:10026). The red coverage run fails in an earlier schedule, so it is not evidence of an isolated GC-only baseline failure.
- **Host caveat — full CI:** I reran `cargo xtask ci`. Formatting, documentation lint/render, clippy, builds, conformance, statics, dependency-usage checks and DST completed. The command exited 1 because the disposable snapshot's index lacks `.github/advisory-db`: the existing index test fails and the dependency audit cannot obtain its pin (reviewer-ci.log:5137, reviewer-ci.log:5870). `git ls-files --stage .github/advisory-db` returns no entry. This is snapshot packaging, not a patch defect. The frozen original CI log explicitly fetches pin `40f5be6…`, passes the default and all-feature dependency audits, and ends with all checks passed (gate-logs/C4-ci.log:5652, gate-logs/C4-ci.log:5676, gate-logs/C4-ci.log:5695, gate-logs/C4-ci.log:6413).
- **PASS — feature compilation:** independently reran both recorded TiKV/server clippy commands with the real installed toolchain; both completed successfully (reviewer-tikv.log:105, reviewer-tikv.log:204).
- **PASS from frozen evidence — diff coverage:** the instance-scoped wrapper's log reports 245/268 instrumentable changed lines executed, 91.4%, with 816 changed lines unscored. This does not certify the missing boundary cases above (gate-logs/C4-diff-cov.log:1331; gate-logs/C4-diff-cov.log:1367).
- **N/A — contribution audit:** `pr-description.md` is absent by design; the substantive audit is required at publish, not a missing Check dependency (gate-logs/T4-contribution.log:10).
- **N/A this round — mutation gate:** configured for the settled round and still pending; no mutation result is claimed (check-gates.json:69).

**Prior art was checked by affected path.** I queried merged-base history at `bd13ee0` for all 23 changed paths and compared all 28 closed, unmerged PRs' changed-file lists against them; no history page was truncated. The predecessor explicitly leaves this settlement gap to #1311. The closed PR overlaps are the earlier segmented-map proposal #647 and DST-global-state proposal #336, not a settlement implementation (reviewer-prior-art.json:1; reviewer-prior-art.json:1475; [predecessor](https://github.com/getwyrd/wyrd/commit/ebc2bb33891f1aaf473358b3dd028f7edd7712cf)). No declined finding is re-raised.

The C5 capability-probe smell-test does not fire: the change records a missing durable obligation rather than masking an eager capability dependency. Existing #825, #1100 and #1314 deferrals remain settled. The brief declares no external service dependency; these runs used real compilation and redb, with the explicitly requested refusal wrapper. The frozen dependency audit discharges the audit dependency that this synthetic snapshot omits. For operational sign-off, the standing rubric calls for deciding whether Tier-1/Tier-2 follow-up is warranted for custodian durability changes; the kill-and-reconstruct scenario is appropriate follow-up, especially when #1282 enables production value refusals (`AGENTS.md:83`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1311 (advisory)

Tests, mutations and simulation runs were done in throwaway clones of `$PDCA_TARGET`: one with the patch, one with base production code.

**Outcome:** the main guarantee held against every attack on a normal deployment. One new premature reclaim reproduces after a custodian rollback and roll-forward. The base does not have it. One brief-mandated safety check has no test.

## Findings

- NEEDS-HUMAN [impl] — **GC's settling can delete a fragment 0 ms after its object was removed; the base keeps it.** `crates/custodian/src/vacated.rs:298-304`, called at `crates/custodian/src/gc.rs:606`.
  - **Cause:** `settle_all` treats a position as unnamed when neither the committed nor the staged class names it. It does not consult the third naming class, a pending `retire:bytes:` obligation. It then writes a mark with the record's old stamp, and the same pass reclaims on that stamp.
  - **Failing case (reproduced, `Defer` and `Reclaim`):**
    1. A move leaves `vacated:<P>`, and the custodian is rolled back.
    2. The older custodian moves the fragment back to P and leaves the record. The patch documents this (`docs/design/architecture/08-crosscutting-concepts.md:93`) and tests for it (`crates/custodian/tests/vacated_mark_settlement.rs:1111`).
    3. The custodian is rolled forward. The object is then removed by a routed delete or a multipart Complete's supersede: the root goes, `retire:bytes:g:10:1` is installed, and the drain has not marked P yet.
    4. One GC pass answers `Changed`, and P's fragment is gone. Its two sibling fragments are kept.
  - **Controls:** the same sequence on base production code keeps the fragment and answers `Satisfied`. With the patch, an inline delete that marks in its own commit also keeps it.
  - **Test method:** I seeded the stale record and the obligation directly. I did not run an older binary or the real removal verb.
  - **Unwarranted claims:** `crates/custodian/src/orphan_identity.rs:160-161` says the GC pass settles only a position "its own reading found unnamed". That module's own rules count a pending obligation as a namer (`:52`). `crates/custodian/src/vacated.rs:28` states "A record names a position no placement names" without the rollback exception. Brief §5's "it misreads nothing" holds for the older custodian, not for the newer one that follows it.
  - **Possible fix (not tried):** leave the record waiting while `retirement_owed` is true, read after both classes, as the expired-lease arm does (`crates/custodian/src/gc.rs:912`). Add this case as a test.

- NEEDS-HUMAN [impl] — **Nothing tests that a staged-class position is never settled.** `crates/custodian/src/vacated.rs:300`.
  - I disabled the `staged.protection` check in `settle_all`, and the whole `wyrd-custodian` suite still passed (882 tests).
  - Brief §3 requires this check ("If the reference set or the staged class protects the position"). `a_position_that_is_named_or_may_be_is_never_marked` (`crates/custodian/src/vacated.rs:666`) covers only the committed class.
  - **Case to add:** a `part:` record still names P after Complete, a committed move has left P under an unreadable mark, and the mark is then cleared. GC must write no mark and answer `Partial`.

- NEEDS-HUMAN [human] — **T4 blocking findings 1-3 are real, share one cause, and are very hard to reach.** `crates/custodian/src/vacated.rs:162-170`.
  - **Cause:** when the store also refuses the *standing settlement record*, `owe` neither requires it nor writes its own.
  - **Reproduced for both movers:** the mark and the record are both refused, and between the adoption's reads and its commit the mark is replaced by an old one and the record is deleted. The move lands with no debt recorded, and the fragment is gone 1 ms later.
  - **Reach:** it needs a rollback that left a record on a named position, that record and the mark both oversized, and both changed inside one commit window. No shipped store refuses values yet.
  - **Decision:** accept or defer it with a tracking issue, or withhold the move when the *record* is refused. Overwriting the record breaks ADR-0045 decision 3. Withholding is what #1281 rejected for the mark, so this should not be left to the builder.

## Attempted and not refuted

- **T4 blocking finding 4** (operation budget, `crates/custodian/src/premark.rs:640`) looks overstated as a defect of this diff. By my count the ordinary path already sends 4 operations per moved fragment plus 3, so the base passes 500 at 125 fragments. The patch adds a fifth for an undecodable mark, which lowers that to 100. No mover checked `MAX_BATCH_OPS` before. Reaching it needs one chunk that moves 100 fragments at once.
- **Red to green.** I re-ran the new test file with the patch: 10 of 10 pass. The frozen `C4-verify` log shows 6 of 10 red on base, on grace, leftover-row and answer assertions rather than build errors. The tests drive the real `reconcile_step`.
- **Carry-forward 1 (undecodable marks).** Closed. Treating an undecodable mark as readable again fails 8 tests.
- **Carry-forward 2 (the GC-overlap simulation arm).** Closed. On base production code, with the mark replaced, 133 of 768 GC-overlap runs go red where the same run without GC is green. With the mark cleared, the arm finds nothing beyond what the run without GC finds. With the patch, the grace property passed 200 seeds. The coverage leg did not finish in my time limit at 200 seeds, but it passed in `C4-ci`.
- **Carry-forward 3 (GC's answers).** Closed. Removing `settled.any`, `settlement_held` or `settled.waiting` each fails leg (g).
- **The three GC delete paths.** Removing any of these fails a test: `require_absent` on the reclaim swap, the record check on a resumed reclaim, or either keyed read on the expired-lease path.
- **Moves back to the position.** Removing the record's delete from the committed or the staged pre-mark fails a test. So does removing the placement or record precondition from settling.
- **Remaining survivors.** Dropping the `stands` re-check in `settle` passes the custodian tests I ran against it, but the simulation catches it. Dropping `require_absent` in `owe` (`crates/custodian/src/vacated.rs:159`) also survives those tests. I found no writer that could exploit it.
- **By reading only:** the paged walk's cursor and termination, a stalled GC pass acting on an old window, a position vacated twice with identical record bytes, and a restored image that carries a record. I found no failure beyond what a restored mark already does today.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/vacated.rs:165`: A refused standing settlement record contributes neither a precondition nor a fresh debt; `premark.rs:644` still commits the adoption and skips settlement for this error at `premark.rs:652`. If both the source mark and its settlement record were refused, replacing the mark with an expired one and clearing the record after these reads lets adoption succeed with no durable protection. The next GC pass can reclaim the vacated fragment inside its grace, even under `Defer`. Preserve durable evidence when the standing record cannot be pinned, and cover its removal between the read and adoption. The new damaged-record test (`crates/custodian/tests/vacated_mark_settlement.rs:1179`) clears it only after 100 graces, so it misses this race.

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:640`: Adding settlement records can push a previously admissible adoption past `MAX_BATCH_OPS` without any budget check. A flat repair relocating 100 fragments from undecodable source marks, with no standing settlement records, now sends 503 operations: three fixed operations plus five per fragment (destination require/delete, source-mark require, settlement require-absent/put), versus 303 before this diff. This exceeds the 500-operation transaction budget (`crates/core/src/multipart/knobs.rs:283`) and loses its latency margin on networked backends. Account for the complete batch before issuing writes and add a boundary regression.

No additional reuse, simplification, or efficiency findings. Reviewed against the read-only target and frozen evidence; no tests rerun. The recorded CI and red/green checks passed (10 tests green, six red without the fix). The two findings above consolidate the corresponding frozen review-gate findings.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, placement/GC metadata, pending leases, commit point and audit events; boundaries: custodian ↔ metadata authority and D servers, plus operator metadata repair (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **A refused settlement record is relied on without preserving it atomically.** At `crates/custodian/src/vacated.rs:165`, `Debt::owe` adds neither a precondition nor a replacement when the existing record is refused. Adoption still commits at `crates/custodian/src/premark.rs:644`; the recording error only becomes an operator message afterward. If the source mark is also refused, concurrent repair of these records can leave the successful move with an old orphan mark and no settlement record protecting its newly owed grace. GC can then reclaim inside that grace. This leaves the new defence fail-open against **§14.5 Premature GC**, contrary to ADR-0045 decision 3. Preserve durable grace evidence through every successful adoption, including this fallback. The damaged-record test clears the record only after 100 grace windows (`crates/custodian/tests/vacated_mark_settlement.rs:1179`); extend **§14.7 Premature GC** coverage to changes of a refused settlement record during adoption, for both movers, asserting retention throughout grace. Current reach is the value-refusing wrappers: shipped stores do not yet refuse values (`crates/custodian/src/vacated.rs:38`; #1282).

No additional security findings. The normal settlement and GC paths strengthen grace protection; no dependency, authentication, TLS or tenant-isolation changes were found. Assessment used target-source inspection and frozen gate evidence; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric review gate is red \(gating\), with 4 blocking findings that are neither fixed nor recorded-rejected. | — | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P1 | GC's \`settle\_all\` ignores a pending \`retire:bytes:\` obligation, so after a custodian rollback and roll-forward a stale record can be settled with its old stamp and the fragment reclaimed 0 ms after the object's removal; the base keeps it. | crates/custodian/src/vacated.rs:298-304 | advisory adversary |
| DESIGN | P1 | When both the source mark and a standing settlement record are refused, \`Debt::owe\` neither pins nor replaces the record, so a concurrent or operator change before adoption lets the move commit with no durable debt. | crates/custodian/src/vacated.rs:165 | reviewer C5/T5 \(R1\); T4 batch review findings 1-3; advisory code review; advisory security review; advisory adversary |
| IMPL | P2 | The adoption adds settlement operations without a whole-batch \`MAX\_BATCH\_OPS\` check, so a 100-fragment repair over undecodable marks sends 503 operations against the 500-operation budget \(303 on base\). | crates/custodian/src/premark.rs:640 | reviewer T3 \(R2\); T4 batch review finding 4; advisory code review |
| IMPL | P2 | No test covers the brief-mandated rule that GC never settles a position the staged class protects; disabling the \`staged.protection\` check leaves all 882 custodian tests green. | crates/custodian/src/vacated.rs:300 | advisory adversary |
| HUMAN | P3 | The size backstop fires: 165 KB of logic across 16 production files exceeds the 150 KB / 15-file thresholds, and it recommends iterate-plan with a split. | — | size backstop |

Notes: The named test goes red→green \(6 red, 10 green\), \`cargo xtask ci\` is green, and all three iteration-1 carry-forward gaps are independently confirmed closed by the adversary. The 'however a move ends' criterion is still contradicted by the reviewer's R1 probes, though R1's reach is very narrow: it needs both the mark and a stale record to be oversized, and no shipped store refuses values until #1282. The R1 decision \(withhold the move, find a new evidence form, or accept/defer with a tracking issue\) touches the #1281 and ADR-0045 commitments, so it should be settled in the brief before another rebuild. The two plan-review \[human\] rows in §6 \(expired-lease read order; move-back race\) look resolved: brief §2.1 fixes the read order and is tested by \(f\), and the move-back race is tracked as #1314. Tick them rather than re-litigate them. The Validation row asks the human to approve the declared pre-release format change \(build-notes §5\) and the rollout contract. Mutants are pending for the settled round, and the contribution check is deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Close R1 before claiming full grace: a refused standing settlement record can disappear without invalidating adoption, and both movers' vacated fragments were reclaimed at move + 1 ms (crates/custodian/src/vacated.rs:165; crates/custodian/src/premark.rs:652; reviewer-probes.log:6).
- [ ] T5 Judgment — Extend the regressions to changing refused settlement records and wide repairs: the existing damaged-record test preserves that record until 100 grace periods, so the supplied green suite misses R1 and R2 (crates/custodian/tests/vacated_mark_settlement.rs:1155; crates/custodian/tests/vacated_mark_settlement.rs:1179; crates/custodian/src/vacated.rs:696).
- [ ] Validation — fitness-to-purpose — Approve the pre-first-release format change and rollout/operator-repair contract after R1 and R2 are addressed: older custodians ignore the protection, so operational acceptance remains a human decision (brief.md:151; docs/design/architecture/08-crosscutting-concepts.md:93).
- [ ] **GC's settling can delete a fragment 0 ms after its object was removed; the base keeps it.** `crates/custodian/src/vacated.rs:298-304`, called at `crates/custodian/src/gc.rs:606`.
- [ ] **Nothing tests that a staged-class position is never settled.** `crates/custodian/src/vacated.rs:300`.
- [ ] **T4 blocking findings 1-3 are real, share one cause, and are very hard to reach.** `crates/custodian/src/vacated.rs:162-170`.
- [ ] `crates/custodian/src/vacated.rs:165`: A refused standing settlement record contributes neither a precondition nor a fresh debt; `premark.rs:644` still commits the adoption and skips settlement for this error at `premark.rs:652`. If both the source mark and its settlement record were refused, replacing the mark with an expired one and clearing the record after these reads lets adoption succeed with no durable protection. The next GC pass can reclaim the vacated fragment inside its grace, even under `Defer`. Preserve durable evidence when the standing record cannot be pinned, and cover its removal between the read and adoption. The new damaged-record test (`crates/custodian/tests/vacated_mark_settlement.rs:1179`) clears it only after 100 graces, so it misses this race.
- [ ] `crates/custodian/src/premark.rs:640`: Adding settlement records can push a previously admissible adoption past `MAX_BATCH_OPS` without any budget check. A flat repair relocating 100 fragments from undecodable source marks, with no standing settlement records, now sends 503 operations: three fixed operations plus five per fragment (destination require/delete, source-mark require, settlement require-absent/put), versus 303 before this diff. This exceeds the 500-operation transaction budget (`crates/core/src/multipart/knobs.rs:283`) and loses its latency margin on networked backends. Account for the complete batch before issuing writes and add a boundary regression.
- [ ] **A refused settlement record is relied on without preserving it atomically.** At `crates/custodian/src/vacated.rs:165`, `Debt::owe` adds neither a precondition nor a replacement when the existing record is refused. Adoption still commits at `crates/custodian/src/premark.rs:644`; the recording error only becomes an operator message afterward. If the source mark is also refused, concurrent repair of these records can leave the successful move with an old orphan mark and no settlement record protecting its newly owed grace. GC can then reclaim inside that grace. This leaves the new defence fail-open against **§14.5 Premature GC**, contrary to ADR-0045 decision 3. Preserve durable grace evidence through every successful adoption, including this fallback. The damaged-record test clears the record only after 100 grace windows (`crates/custodian/tests/vacated_mark_settlement.rs:1179`); extend **§14.7 Premature GC** coverage to changes of a refused settlement record during adoption, for both movers, asserting retention throughout grace. Current reach is the value-refusing wrappers: shipped stores do not yet refuse values (`crates/custodian/src/vacated.rs:38`; #1282).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1311/review-
- [ ] **The expired-lease hold specifies only half of the necessary read order.** `brief.md:99-102` requires a keyed debt read after the reference set, while §3 (`brief.md:109-118`) lets settlement atomically write the fresh mark and remove the debt. On the target, GC reads its orphan window before judging individual fragments (`crates/custodian/src/gc.rs:596`, `:782`), and the expired-lease branch deletes without another mark read (`:873-912`). Consequently, a per-position debt lookup during that judgement permits: GC reads no mark; settlement writes the fresh mark and removes the debt; GC reads no debt and deletes inside grace. The cited retirement precedent explicitly requires its obligation read **before the orphan window**, too (`gc.rs:581-584`); `crates/custodian/tests/retirement_routing.rs:2237-2244` describes precisely this failed ordering. Revise §2 to specify a bounded, safe debt-to-mark handoff, and require a regression with an expired pending entry, `ExpiredPendingPolicy::Reclaim`, and settlement parked between those reads. The existing simulation selected for extension uses `Defer` (`crates/dst/tests/custodian.rs:9723`), which cannot exercise this branch.
- [ ] **The move-back guarantee includes an existing reclamation race that deleting the debt does not fix.** `brief.md:29-31` promises GC never deletes the returned fragment, §2.2 removes its debt in the return move's pre-mark commit (`:103-105`), and `:146-148` requires an argument covering every ordering with a second move. Consider an unreleased expired pending entry, a state the target explicitly admits (`crates/custodian/src/gc.rs:63-64`): GC revokes it and reads the placement while the fragment is away; the return move then pre-marks, deletes the debt as proposed, and adopts; GC subsequently reads neither debt nor mark. Its earlier reference set excludes this position, so `gc.rs:873-912` deletes the now-live fragment. Moving the debt lookup before the orphan window does not close this schedule. The flat repoint pins the inode, not the pending entry (`crates/core/src/metadata/resolve.rs:1187-1206`), and adoption consumes the destination pre-mark (`crates/custodian/src/premark.rs:592-595`), so lease revocation does not prevent that return. This is an additional protocol problem, not merely durable settlement. Explicitly decide its scope/prerequisite in the brief and require an overlapping return-move test under `Reclaim`; the sequential return case and current `Defer` simulation cannot establish the stated guarantee.
- [ ] size backstop — this slice is behaving oversized: production logic is 165 KB, tests 98 KB (threshold 150 KB of logic); patch touches 16 production file(s), 7 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): The settlement-record design is right: keep it. Everything #1282 needs must be done in this change, so the first item cannot be deferred. Close these; 1 and 2 were reproduced at sign-off. 1. Mark AND standing settlement record both refused by the store: HOLD THE MOVE (human's decision). Today `Debt::owe` (`crates/custodian/src/vacated.rs:163-170`) adds neither a precondition nor a record, and `adopt` (`crates/custodian/src/premark.rs:592-665`) still commits. With the mark replaced by an old one and the record cleared just before the move lands, both movers, under both policies, lose the fragment 1 ms after the move. - When the vacated mark is unreadable and the store refuses the record standing at that position, do not commit the adoption. The placement, the mark and the record stay as they are, the record is named to the operator as NEEDS-HUMAN, and the pass does not answer `Satisfied`. Precedent: the staged re-place withholds over an unreadable vacated mark (`reconstruction/staged.rs:342-363`). - Nothing else changes: a move over a refused mark with no record, or with a readable one, still lands (#1281). A record that is returned but does not decode is pinned by its bytes, and that case is already safe. Never rewrite either value (ADR-0045 decision 3). - Test both movers and both policies: mark and record refused, both changed just before the move would land; the fragment is never lost inside its grace. Once an operator has cleared the record, a later pass makes the move. Leg (h) now expects the move to land over a refused record: change that case only. - Update the comments and design docs that say the move lands and leaves such a record (`MarkLeft::Unrecorded`, the module docs, the operator texts). 2. GC settles a leftover record while a removal is still pending (`settle_all`, `crates/custodian/src/vacated.rs:298-304`). With a stale record at a position (left through a custodian rollback), the object's root gone and `retire:bytes:g:<inode>:<version>` installed but not drained, one GC pass writes the old stamp and deletes the fragment at once. Without the record the fragment is kept. - Leave the record waiting (`Partial`) while `retirement_owed` is true. A trial at sign-off did this and passed every wyrd-custodian test. Read `retirement_owed` after both reference classes, and only once a record that could be settled is found: an unconditional read breaks `d_a_draining_retirement_protects_by_keyed_lookup` and `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation`. - Say in `build-notes.md` what a long run of pending removals does to settling, and why it still ends. - Add this case as a test. Correct the claims at `orphan_identity.rs:160-161` and `vacated.rs:28`. 3. No test covers the staged class in `settle_all` (`vacated.rs:300`): with that check disabled, every wyrd-custodian test passes. Add the case: a `part:` record still names the position, the mark is cleared, and GC writes no mark and answers `Partial`. Out of scope, for a follow-up issue: an adoption over `MAX_BATCH_OPS` (`premark.rs:640`). Ordinary moves already pass the limit at 125 fragments on the base, and #1282 does not need it. Do not add a limit check here.
- By / date: Eduard Ralph / 2026-12-25

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
