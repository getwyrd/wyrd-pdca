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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (24 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.58s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1085’s routing of large or segmented deletes and overwrites through a cleanup-marker-gated retirement obligation while preserving GC’s reader grace.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract makes routing, whole-batch budgets, damaged-map refusals and grace preservation falsifiable; the opt-in reclamation delay and scope exclusions are explicitly settled (`brief.md:59`, `brief.md:133`, `brief.md:181`). |
| C2 Reproduction (red pre-fix) | PASS | The pre-fix production tree compiled with the regression test retained: 19 tests failed and five controls passed, including premature reclamation and a 501-operation leased overwrite (`reviewer-red.log:179`, `reviewer-red.log:261`, `reviewer-red.log:304`). |
| C3 Change | PASS | Removal retains atomic reclamation evidence, restore races lose the commit, and Complete shares the damaged-generation proof; the living runtime description covers the resulting behavior (`crates/core/src/metadata/retirement.rs:224`, `crates/core/src/metadata/ops.rs:519`, `crates/core/src/multipart/complete.rs:1979`, `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | Restoring the fix independently changes 19 failures to 24 passes; frozen full CI is green, while the independent full run has the snapshot-only failure detailed below, not a confirmed patch defect (`reviewer-green.log:32`, `gate-logs/C4-ci.log:5587`, `reviewer-ci.log:5043`). |
| C5 Causal adequacy | PASS | The evidence covers both GC handoffs that could bypass grace and the final routed transaction limit, with preservation and reclamation assertions rather than counts alone (`crates/custodian/tests/retirement_routing.rs:2098`, `crates/custodian/tests/retirement_routing.rs:2131`, `crates/custodian/tests/retirement_routing.rs:1620`, `crates/core/src/metadata/retirement.rs:520`). |
| T1 Structure | PASS | Sharing the marker codec through core preserves dependency direction, and retirement reuses the established segment resolver rather than introducing a competing completeness rule (`crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/metadata/resolve.rs:393`). |
| T2 Shape | PASS | Candidate and final batches use the existing operation/byte accounting; exact-limit acceptance and over-limit refusal are exercised, including replacement lease guards (`crates/core/src/metadata/retirement.rs:468`, `crates/core/src/metadata/retirement.rs:507`, `crates/core/src/metadata/retirement.rs:653`, `reviewer-ci.log:794`). |
| T3 Runtime | PASS | Large removals avoid constructing discarded per-fragment marks, and the expired-lease hold requires at most one obligation row per pass without expanding the ledger; no new clock source enters the lifecycle (`crates/core/src/metadata/retirement.rs:468`, `crates/custodian/src/gc.rs:527`, `crates/custodian/src/gc.rs:1988`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art check — this snapshot has one synthetic commit and no remote, so the brief’s historical check cannot be independently confirmed (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:45`, `brief.md:230`). |
| T5 Judgment | PASS | The marker is a required persisted safety condition, not a capability probe hiding an eager side effect; the accepted opt-in hold and tracked #660 DST deferral remain settled (`crates/core/src/metadata/retirement.rs:23`, `crates/core/src/metadata/retirement.rs:48`, `brief.md:133`, `crates/custodian/src/gc.rs:522`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve suitability for the intended deployment — production lifecycle paths pass over redb and a placement-aware fleet double, while fitness for the actual fleet and operational workload remains a human judgment (`crates/custodian/tests/retirement_routing.rs:719`, `crates/custodian/tests/retirement_routing.rs:1115`, `docs/design/architecture/06-runtime-view.md:92`). |

Source citations above are relative to `$PDCA_TARGET`; evidence and brief citations are relative to this report. The supplied patch matches the restored target: `git apply --reverse --check patch.diff` succeeds. No implementation changes were made.

The independent red→green run used `git stash push` to remove the tracked production changes, retained the new regression test, ran `cargo test --offline -p wyrd-custodian --test retirement_routing`, restored the stash, and repeated that command. The failures were behavioral assertions, not a compile failure. Both GC interleaving tests pass after restoration (`reviewer-green.log:24`, `reviewer-green.log:26`). The full rerun also passes all 76 orphan-identity cleanup tests and the routed byte/operation budget test (`reviewer-ci.log:2165`, `reviewer-ci.log:794`).

The full local CI result is a **host/snapshot caveat**. `cargo xtask ci` ran formatting, clippy, builds, tests, conformance, repository scanners and DST, but exited 1 because the disposable index has no `.github/advisory-db` gitlink. That causes one index-integrity test failure and prevents the pinned dependency audit; the final summary names exactly those two failed checks (`reviewer-ci.log:4361`, `reviewer-ci.log:5043`). The frozen log actually shows the pin fetched, all three dependency walls passing, and full CI completing successfully (`gate-logs/C4-ci.log:4878`, `gate-logs/C4-ci.log:4902`, `gate-logs/C4-ci.log:4921`, `gate-logs/C4-ci.log:4924`, `gate-logs/C4-ci.log:5587`). I did not substitute a pin or shim the audit. The independent TiKV crate and server feature clippy commands both finish successfully (`reviewer-tikv.log:201`).

The brief’s external dependencies were exercised: `typos`, docs lint, and the real renderer/link audit pass in the independent run (`reviewer-ci.log:2`, `reviewer-ci.log:5`, `reviewer-ci.log:10`). The frozen batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`). `git diff --check` passes (`reviewer-diff-check.log:1`).

The remaining evidence limits do not establish implementation defects:

- **Diff coverage: unmeasured.** Its log shows failure to apply the patch to the gate’s `origin/main` base, not a compilation or runtime failure. The supplied integrated target applies correctly and runs the regression suite. Coverage needs a compatible integrated base before a percentage can be claimed (`gate-logs/C4-diff-cov.log:10`).
- **T4 contribution artifacts: N/A.** The PR description is absent by design; the substantive artifact audit runs at publish (`gate-logs/T4-contribution.log:10`). This is separate from the prior-art decision in the table.
- **C5 mutants: pending, not verified.** This gate is scheduled for the settled round and supplies no completed mutation result; no survivor verdict is claimed here (`check-gates.json:66`).
- **Operational follow-up:** watching the Tier-2 kill/reconstruct campaign is warranted for this custodian lifecycle change. No new disk adapter behavior calls for a dedicated Tier-1 fault run. The new path’s seeded Tier-0 coverage remains deferred to #660 as recorded, without reopening that deferral (`AGENTS.md:78`, `AGENTS.md:81`, `crates/core/src/metadata/retirement.rs:48`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1085 (retirement routing for unlink / supersede)

**Verdict: I tried to refute the fix and could not.** I found no input that breaks the routing, the gate, the (S)/(L) proof or the GC expired-lease hold. I re-ran the evidence myself in a scratch copy of `$PDCA_TARGET` with the toolchain available; it was not taken on trust. Nothing below needs a human or a rebuild. The last three bullets are minor notes only.

## Evidence re-run

- `crates/custodian/tests/retirement_routing.rs:1` — **Green:** 24/24 pass on the patched tree. **Red:** with the production files reverted to base and the test file kept, 19 fail and 5 pass, which matches `gate-logs/C4-verify.log`. The 5 that pass on base are the controls the brief expects to be green there: `gt_with_no_marker…`, `gt_a_marker_a_restore_invalidated…`, `a1_…`, `b1_…`, `e1_…`. The tests go through the production path: `metadata::unlink`, `write::commit_overwrite`, `complete_upload`, and `reconcile_step` with the deployed context shape. The marker is certified by the real cleanup (`:800` `certify`), never planted. The batch counter (`:210-224`) counts preconditions, puts and deletes, plus every key, value and expected value, the same way production does. I found no tautology and no mocked-away defect.
- **Mutations I ran (all caught):**
  - GC reads for an obligation *before* its reference set (`crates/custodian/src/gc.rs:527` moved above `:472`): caught by `e_gc_reads_its_reference_set_before_it_reads_for_an_obligation` (`retirement_routing.rs:2098`).
  - GC reads for an obligation *after* its ledger window (`gc.rs:527` moved below `OrphanWindow::read`): caught by `e_gc_reads_for_an_obligation_before_it_reads_its_ledger_window` (`:2131`).
  - The hold only checks `retire:bytes:g:` (`gc.rs:1988`): caught by `e2_a_session_obligation_alone…` (`:2060`) and the read-order test.
  - The fence pin is dropped from the routed batch (`crates/core/src/metadata/retirement.rs:224-230`): caught by the Gt race test (`:1231`, a `Committed` result where `Conflict` was expected).
  - Complete ignores its proof (`crates/core/src/multipart/complete.rs:1979`): caught by both (S) tests and both (L) tests.
  - The marker pin is dropped (`retirement.rs:225`): caught only by the exact op-count asserts, not by any behaviour test. That is acceptable: the marker is only ever replaced by another valid certification and is never deleted. A restore always changes the fence record, so the fence pin alone decides whether a routed commit loses.

## Refutation attempts that failed

- **Read-order hole in the GC hold** (`gc.rs:517-527`, `:799`). A routed delete landing right after GC's presence read is covered: GC read its reference set first. A drain finishing right after GC read its window is also covered: the drain marks before it deletes the obligation. Both orders are now pinned by tests (see the mutations above).
- **An obligation too large to install makes a flat object undeletable** (`retirement.rs:415-421`). I probed flat maps of 600 to 1400 RS(6,3) chunks, with and without etag and content-type. No map was found whose inode fits `MAX_VALUE_BYTES` while its obligation exceeds `RETIRE_VALUE_CEILING`. Gateway PUTs are also capped at 158 chunks (`crates/server/src/lib.rs:93`), so this case cannot be reached.
- **The budget refusal (`OverBudget`) breaks real overwrites** (`retirement.rs:520-528`). It only triggers when a plan has 495 or more chunks, and a single PUT is capped at 158 chunks (`lib.rs:93`). The gateway cannot reach it.
- **A segment row changes between the proof and the commit** (the routed batch does not pin `seg:` rows). Nothing deletes a live generation's rows. The routed batch's inode compare-and-swap (CAS) fails if the generation moves on, and the drain re-reads placements when it runs. I found no failing interleaving.
- **The new `.expect` in the cleanup** (`crates/custodian/src/orphan_identity.rs:678`, `Marker::new(...).expect(...)`). The fence generation is a `NonZeroU64` (`crates/core/src/multipart/fence.rs:64-65`), so this cannot panic.

## Minor notes (no action needed)

- `retirement.rs:320-328`: an **empty** flat prior whose own batch is over the operation budget still takes the routed path. It is then refused with `Unretirable::Obligation(RetireObligationOwesNothing)` and the text "the object needs repair before it can be removed", although the object is healthy. I confirmed this in scratch: a zero-byte object overwritten through `commit_overwrite` with a 499-chunk plan. With no marker it commits inline (501 ops); with a valid marker it gets that refusal. The gateway cannot produce a plan that size (158-chunk cap), so this is only an error-wording issue for direct core callers. A `chunks.is_empty()` check, or answering `OverBudget` instead, would fix it if anyone touches this code again.
- `docs/design/architecture/06-runtime-view.md:82`: still says, with no exception, that the bytes of an interrupted write "are reclaimed on their expired lease as before". The patch put the new exception at `:94` and in the code doc at `gc.rs:44`. A reader of `:82` alone misses it. This is a wording nit; the rule itself is documented.
- `check-gates.json`, C4-verify row: "24 test(s) ran red" overstates it. On base 19 fail and 5 are controls that pass by design. C4-diff-cov was "not measured" because the bundle sits on unmerged parent branches, not because of a defect. The mutations above partly fill that gap for the new branches.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings: the reviewed diff introduces no identified correctness bugs or test-fidelity defects, and no actionable reuse, simplification, or efficiency issues were found.

Reviewed against the read-only target source. Validation relied on frozen evidence: full CI passed; retirement-routing tests passed 24/24 with the patch and failed 19/24 with production changes reverted. Diff coverage was not measured because the patch did not apply to the gate's `origin/main`. No tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, metadata/namespace, the commit point, leases and fencing state; boundaries: gateway-to-metadata operations and the custodian's delete authority over D servers (§14.1–§14.2).

No security findings: this diff preserves or strengthens the affected defences.

- Atomic retirement retains the namespace/inode preconditions and installs its obligation in the same commit (`crates/core/src/metadata/ops.rs:168`). Routed batches pin the cleanup marker and restore fence, require an absent obligation, and reject an oversized final batch (`crates/core/src/metadata/retirement.rs:224`, `crates/core/src/metadata/retirement.rs:515`). Missing segment rows and malformed placements refuse retirement, including Complete's superseded target (`crates/core/src/metadata/retirement.rs:352`, `crates/core/src/multipart/complete.rs:1979`). These preserve §14.5 **Torn write / half-commit observable** and **Premature GC** mitigations.
- GC reads retirement presence after references and before orphan marks, propagates lookup failures, and holds unmarked expired-lease fragments while retirement is owed (`crates/custodian/src/gc.rs:527`, `crates/custodian/src/gc.rs:799`). Regression assertions cover reader grace, restore invalidation, and both read-order races (`crates/custodian/tests/retirement_routing.rs:1115`, `crates/custodian/tests/retirement_routing.rs:1231`, `crates/custodian/tests/retirement_routing.rs:2098`, `crates/custodian/tests/retirement_routing.rs:2131`). The adjusted corruption fixtures retain their blocked-reclamation assertions (`crates/custodian/tests/orphan_identity_cleanup.rs:3084`). These support §14.5 **Premature GC** and §14.6–§14.7's corresponding abuse cases.

Read-only review; no builds or tests run. Frozen evidence reports full CI passing and all 24 retirement-routing tests passing. Diff coverage was not measured because that gate could not apply the patch to origin/main. The explicit #660 seeded-DST deferral is not re-raised.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — this snapshot has one synthetic commit and no remote, so the brief’s historical check cannot be independently confirmed (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:45`, `brief.md:230`).
- [ ] Validation — fitness-to-purpose — Approve suitability for the intended deployment — production lifecycle paths pass over redb and a placement-aware fleet double, while fitness for the actual fleet and operational workload remains a human judgment (`crates/custodian/tests/retirement_routing.rs:719`, `crates/custodian/tests/retirement_routing.rs:1115`, `docs/design/architecture/06-runtime-view.md:92`).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The budget tests can pass while leased overwrites still exceed the envelope.** `brief.md:64-67` specifies the 83-chunk unlink boundary and large-object overwrites, but no boundary where the replacement's lease guards alone force routing. The target's `crates/core/src/metadata/ops.rs:486-503` adds one precondition per replacement chunk after the inode CAS and old-fragment marks. For example, 55 old RS(6,3) chunks cost 495 marks + 2 inode operations = 497; four replacement lease guards make at least 501, before any new marker pins. An implementation ignoring these guards still routes the prescribed 100-chunk overwrites and passes the unlink boundary. Redb applies the batch without enforcing the 500-operation budget (`crates/metadata-redb/src/lib.rs:298-324`), so eventual reclamation would not reveal this. Revise the criterion to capture/count the complete production batch and test leased and unleased overwrite boundaries, including a case that crosses the limit only because of lease guards.
- [ ] **The expired-lease criterion proves retention but permits disabling unrelated garbage collection indefinitely.** `brief.md:86-89` requires only that owed fragments survive; `brief.md:192-197` leaves the mechanism and the cost of a permanently held obligation to Do, with documentation as the only required check. Setting expired-pending collection to `Defer` everywhere would satisfy that retention assertion: the target makes the expired set empty (`crates/custodian/src/gc.rs:483-485`), while A2/A3 could still reclaim through the separate orphan-mark arm (`:693-715`). That silently broadens a retirement protection fix into a change to collection of unrelated crashed-write garbage. Revise (E) to include an unrelated expired, unmarked fragment: require reclamation when no retirement is pending, specify and verify its permitted deferral while one is pending, and require reclamation to resume after drainage. Explicitly settle the allowed behavior for a permanently held obligation instead of accepting any documented outcome.
- [ ] **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
- [ ] **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.
- [ ] T5 Judgment — Review the settled-round mutation results before accepting the remaining test-sensitivity uncertainty — the full C5-mutants row is pending with no log; the nine independent targeted mutations do not establish the full sweep or every bespoke counterfactual required by the brief (`check-gates.json:66`, `brief.md:203`, `reviewer-mutants.log:13`).
- [ ] external dependency.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — this snapshot has one synthetic commit and no remote, so the brief’s historical check cannot be independently confirmed (`reviewer-prior-art.log:1`, `reviewer-prior-art.log:45`, `brief.md:230`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
