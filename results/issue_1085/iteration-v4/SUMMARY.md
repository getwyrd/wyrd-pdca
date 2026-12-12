# Result — issue 1085 / retirement-routing-unlink-supersede

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `unlink` writes every orphan mark inline in its delete batch and refuses a segmented
  object (`crates/core/src/metadata.rs:2143-2195`, refusal `:2174-2179`);
  `commit_chunk_map_superseding{,_leased}` do the same for the prior map (`:2263-2308`,
  `:2462-…`). Past 55 chunks at RS(6,3) that batch exceeds the protocol's `MAX_BATCH_OPS` (500,
  `crates/core/src/multipart.rs:5926`): a 100-chunk object's unlink is 904 operations, a maximal
  object's marks exceed the transaction envelope (`0016:1091-1096`), and a segmented object
  cannot be deleted or overwritten at all. 0016 moves this fan-out to one
  `retire:bytes:g:<inode>:<version>` obligation the drain marks (`0016:1081-1106`), as multipart
  Complete already does for the prior it supersedes (`crates/core/src/multipart/complete.rs:1904-1911`).
  Round 3 of #1014 found three ways such an obligation goes wrong, all also live in Complete's
  path today: a segmented generation retired by its group alone, with a `seg:` row missing,
  drains "complete" across the hole and leaks that row's fragments for good; a flat chunk with a
  wrong-length placement becomes an obligation the drain refuses for ever
  (`Rule::Committed`, `crates/custodian/src/retirement/marks.rs:940-945`), after the inode that exposed it
  is gone; and GC's expired-lease arm reclaims a fragment that is unreferenced and not yet marked
  at once, with no grace, when its chunk holds an expired `pending:` entry
  (`crates/custodian/src/gc.rs:713-739`, under `ExpiredPendingPolicy::Reclaim`, `:367-375`).
- Success criterion: A NEW test file `crates/custodian/tests/retirement_routing.rs`, over
  `RedbMetadataStore::in_memory()` and a placement-aware chunk-store double, driving the cleanup,
  the drain and GC **through `reconcile_step`** with the deployed contexts
  (`crates/server/src/custodian.rs:397`); deletes and overwrites through the production
  `metadata::unlink` and `write::commit_overwrite`; the marker made valid by running child-1's
  cleanup to completion, never by writing it by hand. It shows all of:
  **(Gt) The gate.** Without a valid marker, `unlink` and overwrite behave exactly as on the base
  (inline marks; segmented refused). A restore's new fence generation (or anything else that
  invalidates the marker) landing between the routing's gate read and its commit makes the commit
  fail with `Conflict` and remove nothing (a wrapper forces the interleaving).
  **(A) Positive reclamation, marker valid.** (A1) A committed 30-chunk RS(6,3) object (274
  operations inline, which fits one batch) deleted with `unlink`: after passes past grace, all 270
  fragments are gone. (A2) A committed flat 100-chunk RS(6,3) object deleted with `unlink`:
  **before any pass**, its batch installed exactly one `retire:bytes:g:<inode>:<version>` and no
  `orphan:` mark; after passes past the drain's grace, all 900 fragments are gone and no
  `retire:` or `orphan:` record of it remains. **Boundary, preconditions counted:** an 83-chunk
  RS(4,2) object (498 marks + 2 deletes + 2 preconditions = 502; 500 if preconditions were
  ignored) also takes the obligation path. (A3) The same as A2 for an overwrite
  (`commit_overwrite`, and `commit_chunk_map_superseding` direct), for the prior's fragments; and
  for `unlink` and overwrite of a **segmented** object published by the production Complete.
  **(B) The whole batch is counted, lease guards included.** The in-memory redb store enforces
  neither budget (`crates/metadata-redb/src/lib.rs:298-324`), so a store wrapper records every
  batch `unlink` and the superseding commits send, and the file asserts that each one stays
  within `MAX_BATCH_OPS` operations and `MAX_BATCH_BYTES` bytes. Count as production charges a
  batch: each precondition, put and delete is one operation; keys, values and expected values all
  count as bytes. Each boundary is tested from both sides:
  - (B1) `unlink`: the 83-chunk RS(4,2) object above routes; an 82-chunk one (492 marks + 4 = 496)
    stays inline.
  - (B2) Unleased overwrite (`commit_chunk_map_superseding` direct) of a 55-chunk RS(6,3) prior:
    495 marks + inode CAS + inode put = 497. It stays inline.
  - (B3) **Crosses only because of lease guards.** The same 55-chunk prior overwritten through
    `write::commit_overwrite`, which adds one `require` per new chunk (`ops.rs:501-503`): with 3
    new chunks the batch is 500 and stays inline; with 4 it is 501 and must take the obligation
    path.
  - The counts are today's batch shape. If Do's inline batch carries any further precondition,
    shift each pair so it still straddles the limit, and state the counts in `build-notes.md`.
  - Every routed batch in these fixtures is within both budgets too.
  **And present while they must be:** in A2 and A3, GC-only passes between the unreference and
  the drain's marks reclaim none of the object's fragments, and passes inside the drain's grace
  reclaim none; only later passes leave them gone.
  **(S) A segmented object missing a `seg:` row** (the middle one; the last one): `unlink` and
  overwrite each refuse with a typed error and change nothing. A production Complete over it
  refuses with a typed error and publishes nothing: the prior's inode, dirent and `seg:` records
  stay byte-identical, the session is not `Completed`, and no `retire:bytes:g:<inode>:<version>`
  is installed. Complete's own fence-and-release protocol still runs as for any refusal (the
  session released to `Open@E+2`, with its `retire:records:` cleanup obligation if a segment
  batch of the attempt landed, `crates/core/src/multipart/complete.rs:1306-1320`); state in
  `build-notes.md` which state the session ends in and why. GC still reports the hole as before.
  **(L) A wrong-length placement**, in two fixtures: a flat object large enough to route, and a
  segmented object with **every** `seg:` row present, one of which holds a chunk with a
  wrong-length placement (`SegmentRecord::checked` does not check placements,
  `crates/core/src/metadata.rs:1397-1419`; `ChunkRef::checked_fragments` does, `:469-480`):
  `unlink` and overwrite refuse with a typed error before removing the inode (or retire it in a
  way the drain finishes — Do's choice, stated); a Complete superseding it refuses as in (S).
  **(E) Expired lease**, GC under `ExpiredPendingPolicy::Reclaim` (the operator's
  `--gc-expired-pending`; the deployed default is `Defer`,
  `crates/server/src/cli/custodian_role.rs:184-188`). Each store holds two things: an **owed**
  object, whose `pending:` lease was never released (release omitted), and an **unrelated**
  expired fragment (a chunk with an expired `pending:` entry, no reference and no mark, as a
  crashed write leaves it).
  - (E1) **No retirement pending:** GC reclaims the unrelated fragment on its first pass, as on
    the base.
  - (E2) **A retirement pending:** after a routed delete of the owed object, and separately
    after a Complete supersede of it, GC reclaims none of the owed object's fragments before the
    drain's marks and their grace. The unrelated fragment is either reclaimed as in (E1) or
    waits, and only while a `retire:bytes:` obligation is present. `build-notes.md` says which,
    and the test asserts that one.
  - (E3) **Reclamation resumes:** once the drain has finished and no `retire:bytes:` obligation
    is left, the next GC pass reclaims the unrelated fragment.
  - (E4) **A held obligation:** under a refusing reaper (the store's `mpuctl` names another
    profile, so `reconcile_step` holds the marking drain; on `be363db` it holds the whole
    retirement leg, `crates/custodian/src/reconciliation.rs:186-196`), the obligation stays. Run
    GC passes well past every lease's expiry: no owed fragment is reclaimed, and the unrelated
    fragment follows (E2)'s rule. Then end the refusal: (E3) holds.
  - **Settled: a permanently held obligation.** The expired-lease arm may wait on unrelated
    garbage only while a `retire:bytes:` obligation is present. That presence is checked again
    each pass, never through a timer, a sticky flag or a stored state, and nothing else may stop
    the arm. So an obligation held for good holds that garbage for as long as it is held, and no
    longer. This is accepted because:
    - the cost falls only on the opt-in, since under the deployed `Defer` that garbage is never
      reclaimed at all;
    - the ways an obligation is held for good on the base are already named for an operator: the
      reaper's profile refusal (`profile_mismatch_signals_and_mutates_nothing`,
      `crates/server/tests/multipart_reaper.rs:809`), and the drain's `Held` on a record it cannot
      read or trust (`crates/custodian/src/retirement/marks.rs:1063-1080`), which (S) and (L)
      now keep this child's obligations out of.

    The docs state this cost and name the held obligation as what the operator clears.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: with a valid marker, `unlink` and `commit_chunk_map_superseding{,_leased}` retire a
  removed map through one generation obligation whenever the inline batch would exceed one batch's
  budget, and always for a segmented map; every generation obligation (theirs and Complete's)
  names exactly what the removed map named or the operation refuses; no GC arm reclaims an owed
  fragment before the drain's mark and grace; the docs. / out of scope:
  - the cleanup, the marker and GC's mark gate (child-1); move destination marks (child-2); the
    drain (#1062);
  - bulk `DeleteObjects` batching (#509, inside `0016:1107-1122`); the S3 verbs (#668–#670);
  - a new plan whose own lease guards alone exceed one batch (the write path's fan-out, as in
    `create_leased`, `ops.rs:42-67`): (B)'s fixtures keep new plans small;
  - seeded DST (#660); any edit to 0016 or an ADR (ADR-0045's refinement is #811); `Cargo.lock`
    and `deny*.toml`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (22 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.62s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1085: large and segmented deletes/overwrites must retire through bounded obligations behind the cleanup marker; no implementation defect was confirmed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted scope defines observable reclamation, grace, corruption-refusal and transaction-budget outcomes; its prerequisite drain and cleanup are present in this target (`brief.md:59`, `brief.md:181`, `crates/custodian/src/reconciliation.rs:209`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked production changes while retaining the new test reproduced assertion failures: 17 failed and 5 passed, with successful compilation (`reviewer-red.log:149`). |
| C3 Change | PASS | The change addresses the stated cross-module reclamation invariant and updates the living runtime description; the shared marker extraction preserves the existing cleanup boundary (`crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/multipart/complete.rs:1979`, `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | Restoring the patch produced 22/22 passing routing tests; the broader instrumented run passed 310 tests and independently measured changed-line coverage, while the frozen full CI completed successfully (`reviewer-green-restored.log:31`, `reviewer-coverage.log:292`, `reviewer-diff-coverage.log:17`, `gate-logs/C4-ci.log:5585`). |
| C5 Causal adequacy | PASS | Completeness and placement proofs prevent unfinishable obligations; the GC hold preserves grace until marking, and nine targeted mutants were caught. The marker check is the specified migration precondition, not an optional-capability workaround (`crates/core/src/metadata/retirement.rs:352`, `crates/custodian/src/gc.rs:789`, `reviewer-mutants.log:13`). |
| T1 Structure | PASS | Sharing the codec in core preserves dependency direction; routing uses the existing resolver, obligation type and batch accounting instead of duplicating their contracts (`crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/metadata/resolve.rs:393`, `crates/core/src/metadata/retirement.rs:6`). |
| T2 Shape | PASS | Small-map compatibility and both routed transaction limits are preserved, including the 494/495 replacement-chunk boundary for flat and segmented overwrites (`crates/core/src/metadata/retirement.rs:320`, `crates/core/src/metadata/retirement.rs:520`, `crates/custodian/tests/retirement_routing.rs:1546`). |
| T3 Runtime | PASS | Routing counts candidate marks before allocating them, and GC checks one obligation row afresh per relevant pass; held-obligation tests demonstrate protection and subsequent reclamation without a sticky hold (`crates/core/src/metadata/retirement.rs:468`, `crates/custodian/src/gc.rs:1982`, `crates/custodian/tests/retirement_routing.rs:1936`). |
| T4 Contribution | N/A | Contribution prose is deliberately absent at Check and must receive its substantive audit at publish; the frozen multi-pass review passed and the affected-path prior-art check was independently performed (`gate-logs/T4-contribution.log:10`, `gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.log:2`). |
| T5 Judgment | NEEDS-HUMAN | Review the settled-round mutation results before accepting the remaining test-sensitivity uncertainty — the full C5-mutants row is pending with no log; the nine independent targeted mutations do not establish the full sweep or every bespoke counterfactual required by the brief (`check-gates.json:66`, `brief.md:203`, `reviewer-mutants.log:13`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the deployment's retention and recovery behavior — the prescribed in-process fleet demonstrates preservation, eventual reclamation and recovery after a held obligation, but operational fitness remains a sign-off decision (`crates/custodian/tests/retirement_routing.rs:1041`, `crates/custodian/tests/retirement_routing.rs:1936`, `docs/design/architecture/06-runtime-view.md:94`). |

Source citations above are relative to `$PDCA_TARGET`; evidence citations are relative to this review directory. All 13 target file postimages matched `patch.diff` after restoration (`reviewer-integrity.log:14`). The target is a usable prerequisite-bearing base, not an independently discovered checkout. No target `INTEGRATION.md` was supplied (`reviewer-integrity.log:15`).

Independent verification supports the behavior under review:

- `cargo test --offline --locked -p wyrd-custodian --test retirement_routing` compiled and ran on both sides of `git stash` / `git stash pop`: 17 assertion failures before the fix, then 22 passes. The target's production changes were restored.
- Formatting, core/custodian clippy with warnings denied, spelling, docs lint and rendering all passed. Both named external dependencies were exercised, including rendering 100 pages and a successful link audit (`reviewer-fmt.log:2`, `reviewer-clippy.log:185`, `reviewer-typos.log:2`, `reviewer-docs-lint.log:2`, `reviewer-docs-render.log:4`).
- Instrumented core and custodian library tests, cleanup tests and routing tests passed: 84 + 128 + 76 + 22. LCOV recorded hits on 529/561 changed executable source lines (94.30%, including colocated unit tests); comments and lines without LCOV entries are outside this denominator. Uncovered lines are listed per file in `reviewer-diff-coverage.log:5`.
- The final targeted mutation run compiled and caught all nine selected mutations: marker-generation comparison, gate-pin construction, completeness proof, placement proof, always-inline/always-routed selection, final-budget conjunction, and always-held/never-held expired-lease reclamation (`reviewer-mutants.log:4`). The initial attempt left seven mutations unviable because lints remained enabled; it is not counted as test-sensitivity evidence. The final run used cargo-mutants' lint capping.

The frozen coverage failure is a base-state caveat, not a verification defect in this patch. Its wrapper stopped before measuring because the patch did not apply to `origin/main` (`gate-logs/C4-diff-cov.log:10`); the independent measurement above used the supplied compatible target. It does not change the frozen row's result or assert that the instance-scoped wrapper passed. The frozen full CI log shows actual spelling, docs, workspace build/test, dependency checks and DST execution ending successfully. The separate TiKV log shows both requested feature compilations completing (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). The contribution audit remains **N/A**, owed at publish, rather than a missing-evidence finding.

Prior-art checking covered all 13 affected paths through GitHub main-history queries and closed/unmerged PR searches, supplemented by related closed-PR searches and the #636/#1014 tracker records (`reviewer-prior-art.log:2`). Published predecessors include Complete publication, the retirement drain, destination marking and the metadata split; closed/unmerged #647 and discontinued #636 were identified. No already-implemented equivalent was found in the supplied base, which independently reproduced the failures. The searches inspected up to five recent main commits per path; unpublished abandoned attempts are known from `brief.md:230`, not independently reconstructed. Raw result summaries and canonical links are retained in `reviewer-prior-art.json`.

The standing rubric's seeded-DST deferral is settled under #660 (`crates/core/src/metadata/retirement.rs:48`), and the brief already accepts temporary withholding of unrelated opt-in expired-lease garbage while an obligation remains. Neither is re-raised as an implementation finding. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would complement rollout confidence for this custodian change, as the standing guidance recommends (`AGENTS.md:78`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1085 (route unlink and supersede through one retirement obligation)

I re-ran the proof on a scratch copy of `$PDCA_TARGET` (`cargo test -p wyrd-custodian --test retirement_routing`): 22/22 green. The frozen red leg (`gate-logs/C4-verify.log`) shows 17/22 failing on the base for the right reasons: A2 installs no obligation (`left: []`), S/L/A3 hit `SegmentedMapUnsupported`, E2 reclaims an owed fragment, Gt commits where it should get `Conflict`. The other 5 are the inline/no-marker/E1 controls, which are meant to pass on the base. Then I ran seven mutations to see which ones the tests catch. One real gap came out of it.

## Finding

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:521`: whether the expired-lease hold is safe under concurrency depends only on the order of reads: reference set (`:487`), then the `retire:bytes:` presence read (`:521`), then the ledger window (`:526`). The comment at `:517-520` and the paragraph at `:814-828` argue this order. No test pins it. I tried both wrong orders and **all 22 tests stayed green**:
  (a) presence read moved before `staged_fragments`/`referenced_fragments` (`:472`);
  (b) presence read moved after `OrphanWindow::read` (`:526`).
  Concrete failing case for (a), under `--gc-expired-pending`: an object has an expired `pending:` lease that was never released. GC reads "no obligation". A routed `unlink` of that object then commits (inode gone, obligation installed, no marks). GC's reference-set read now misses the object, and the window has no mark. The arm at `:837` deletes the owed fragment at once, with no grace — exactly the C-1 break this hold exists to stop.
  Concrete failing case for (b): the drain writes its marks and deletes the obligation between the window read and the presence read. The window saw no mark and the presence read sees no obligation, so the fragment is reclaimed at once.
  The test file already has the tool for this: Gt forces a restore between two reads with a store-wrapper hook (`crates/custodian/tests/retirement_routing.rs:440`, `restore_before_routed`). Add the same kind of hook:
  - after GC's `scan_page(b"retire:bytes:", None, 1)` returns, commit a routed unlink of an owed-lease object, then assert every owed fragment is kept (this catches (a));
  - after the window's `orphan:` page read, commit the drain's marks plus the obligation delete through the inner store, then assert they are kept (this catches (b)).
  The in-code `deferred: #660` marker (`crates/core/src/metadata/retirement.rs:48-51`) covers only the routed removal and its gate pin, not GC's read order. So this is not a settled deferral.

## Attempted refutations that did not land

- Gate pin (`crates/core/src/metadata/retirement.rs:224-230`): dropping only the fence pin makes `gt_a_restore_between_the_gate_read_and_the_commit_makes_the_routed_commit_lose` fail (plus the op-count tests). Making `RoutingGate::read` (`:218`) ignore the fence generation fails both Gt marker tests. The marker pin alone is close to redundant with the fence pin (a valid marker only changes after a fence change, or when re-certified under the same fence), but dropping it is not unsafe. No finding.
- Complete's proof (`crates/core/src/multipart/complete.rs:1979`): ignoring its result fails all four S/L tests. So the Complete half of (S)/(L) really is exercised, not hidden behind the unlink assertion that fails first on the base.
- Routing one operation early (`retirement.rs:470`, `<=` → `<`) fails B3's 500-op inline side. Not setting `retirement_held` (`gc.rs:798`) fails all four E2/E4 tests.
- Count drift between `marks_ops` (counts each chunk's `fragment_count`) and `inline_marks` (builds from `fragments()`): `fragments()` always yields exactly `fragment_count()` entries (`crates/core/src/metadata/chunk_map.rs:94-96`), even for a damaged placement. So the counted batch can't differ from the built one.
- `Unretirable::OverBudget` (`retirement.rs:521`) refuses a leased overwrite with ≥495 new chunks that the base would have sent inline (over budget). `ValueOverCeiling` (`:416`) would refuse a sound but huge flat map as "needs repair". Neither is reachable from the gateway: a single PUT is capped at `MAX_MAP_CHUNKS` = 158 chunks (`crates/core/src/multipart/knobs.rs:100`, enforced at `crates/server/src/lib.rs:291`). That caps lease guards at 158, and a flat obligation at about 158 × 315 B ≈ 50 KB, under the 99,931 B ceiling.
- A segmented generation retired while the proof is reading it: `read_retiring_segments` turns `Superseded`/`Gone` into `Ok(None)`, so the result is `Conflict`, a retry rather than a false refusal (`retirement.rs:366-368`). A Complete in the same spot returns the target as read and loses its flip.
- Other fragment deleters that could get around the hold: only `gc.rs:837` (the expired-lease arm, now held) and `gc.rs:934` (mark-based reclaim behind grace, the orphan-identity gate and `retirement_draining`) call `delete_fragment`. `write::sweep_expired_leases` deletes `pending:` keys only, and only tests call it.
- Routing trusts the marker the moment it is certified, while GC's gate waits one grace window after certification (`retirement.rs:191-194`). That is safe: until GC's gate opens, it holds every stamped mark past grace, including the drain's (`gc.rs:749-771`).

## Note (not a refutation)

C4 diff coverage has not been measured in any of the four rounds ("patch.diff does not apply on origin/main" — the bundle sits on a stacked base). C5 mutants is deferred. So the mutation runs above are the only mutation evidence for this round, and they found the gap above.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed the diff against the target source, brief, and frozen gate evidence. Full CI passed; the routing suite passed all 22 tests and failed 17 on the pre-fix leg. Tests were not rerun here. Diff coverage was not measured because the patch did not apply to that gate's base.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, metadata/namespace, commit point, leases and restore fencing; boundaries: gateway/core → metadata/coordination (L4/L5), fenced custodian → D servers (§14.1–§14.2).

- No diff-scoped security findings. The patch strengthens retirement safety without a detected weakening of §14.5 “Premature GC” or “Torn write / half-commit observable”: routed removals pin the marker and restore fence (`crates/core/src/metadata/retirement.rs:224`), reject incomplete maps and malformed placements (`crates/core/src/metadata/retirement.rs:352`), and enforce the final transaction budget (`crates/core/src/metadata/retirement.rs:520`). GC checks retirement presence after references and before orphan marks (`crates/custodian/src/gc.rs:517`), then holds unmarked expired-lease fragments while retirement is owed (`crates/custodian/src/gc.rs:793`).
- The relevant §14.6–§14.7 abuse-case assertions remain substantive: restore races leave metadata unchanged (`crates/custodian/tests/retirement_routing.rs:1157`); damaged-map removals write nothing (`crates/custodian/tests/retirement_routing.rs:1621`); fragments survive before the drain and throughout grace, with reclamation resuming afterward (`crates/custodian/tests/retirement_routing.rs:1855`). Seeded DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:48`), so it is not re-raised. The documented hold on unrelated expired-lease garbage is an accepted scope decision.

Read-only review against the target threat model, SECURITY.md and applicable ADRs. Frozen gate evidence reports full CI passing and all 22 retirement-routing tests passing; reverting production changes yields 17 failures and five passing controls. Diff coverage was not measured because the patch did not apply to the coverage job's base. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Review the settled-round mutation results before accepting the remaining test-sensitivity uncertainty — the full C5-mutants row is pending with no log; the nine independent targeted mutations do not establish the full sweep or every bespoke counterfactual required by the brief (`check-gates.json:66`, `brief.md:203`, `reviewer-mutants.log:13`).
- [ ] Validation — fitness-to-purpose — Approve the deployment's retention and recovery behavior — the prescribed in-process fleet demonstrates preservation, eventual reclamation and recovery after a held obligation, but operational fitness remains a sign-off decision (`crates/custodian/tests/retirement_routing.rs:1041`, `crates/custodian/tests/retirement_routing.rs:1936`, `docs/design/architecture/06-runtime-view.md:94`).
- [ ] `crates/custodian/src/gc.rs:521`: whether the expired-lease hold is safe under concurrency depends only on the order of reads: reference set (`:487`), then the `retire:bytes:` presence read (`:521`), then the ledger window (`:526`). The comment at `:517-520` and the paragraph at `:814-828` argue this order. No test pins it. I tried both wrong orders and **all 22 tests stayed green**: (a) presence read moved before `staged_fragments`/`referenced_fragments` (`:472`); (b) presence read moved after `OrphanWindow::read` (`:526`). Concrete failing case for (a), under `--gc-expired-pending`: an object has an expired `pending:` lease that was never released. GC reads "no obligation". A routed `unlink` of that object then commits (inode gone, obligation installed, no marks). GC's reference-set read now misses the object, and the window has no mark. The arm at `:837` deletes the owed fragment at once, with no grace — exactly the C-1 break this hold exists to stop. Concrete failing case for (b): the drain writes its marks and deletes the obligation between the window read and the presence read. The window saw no mark and the presence read sees no obligation, so the fragment is reclaimed at once. The test file already has the tool for this: Gt forces a restore between two reads with a store-wrapper hook (`crates/custodian/tests/retirement_routing.rs:440`, `restore_before_routed`). Add the same kind of hook:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] external dependency.
- [ ] **The budget tests can pass while leased overwrites still exceed the envelope.** `brief.md:64-67` specifies the 83-chunk unlink boundary and large-object overwrites, but no boundary where the replacement's lease guards alone force routing. The target's `crates/core/src/metadata/ops.rs:486-503` adds one precondition per replacement chunk after the inode CAS and old-fragment marks. For example, 55 old RS(6,3) chunks cost 495 marks + 2 inode operations = 497; four replacement lease guards make at least 501, before any new marker pins. An implementation ignoring these guards still routes the prescribed 100-chunk overwrites and passes the unlink boundary. Redb applies the batch without enforcing the 500-operation budget (`crates/metadata-redb/src/lib.rs:298-324`), so eventual reclamation would not reveal this. Revise the criterion to capture/count the complete production batch and test leased and unleased overwrite boundaries, including a case that crosses the limit only because of lease guards.
- [ ] **The expired-lease criterion proves retention but permits disabling unrelated garbage collection indefinitely.** `brief.md:86-89` requires only that owed fragments survive; `brief.md:192-197` leaves the mechanism and the cost of a permanently held obligation to Do, with documentation as the only required check. Setting expired-pending collection to `Defer` everywhere would satisfy that retention assertion: the target makes the expired set empty (`crates/custodian/src/gc.rs:483-485`), while A2/A3 could still reclaim through the separate orphan-mark arm (`:693-715`). That silently broadens a retirement protection fix into a change to collection of unrelated crashed-write garbage. Revise (E) to include an unrelated expired, unmarked fragment: require reclamation when no retirement is pending, specify and verify its permitted deferral while one is pending, and require reclamation to resume after drainage. Explicitly settle the allowed behavior for a permanently held obligation instead of accepting any documented outcome.
- [ ] **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
- [ ] **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/custodian/src/gc.rs:521`: whether the expired-lease hold is safe under concurrency depends only on the order of reads: reference set (`:487`), then the `retire:bytes:` presence read (`:521`), then the ledger window (`:526`). The comment at `:517-520` and the paragraph at `:814-828` argue this order. No test pins it. I tried both wrong orders and **all 22 tests stayed green**: (a) presence read moved before `staged_fragments`/`referenced_fragments` (`:472`); (b) presence read moved after `OrphanWindow::read` (`:526`). Concrete failing case for (a), under `--gc-expired-pending`: an object has an expired `pending:` lease that was never released. GC reads "no obligation". A routed `unlink` of that object then commits (inode gone, obligation installed, no marks). GC's reference-set read now misses the object, and the window has no mark. The arm at `:837` deletes the owed fragment at once, with no grace — exactly the C-1 break this hold exists to stop. Concrete failing case for (b): the drain writes its marks and deletes the obligation between the window read and the presence read. The window saw no mark and the presence read sees no obligation, so the fragment is reclaimed at once. The test file already has the tool for this: Gt forces a restore between two reads with a store-wrapper hook (`crates/custodian/tests/retirement_routing.rs:440`, `restore_before_routed`). Add the same kind of hook:. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
