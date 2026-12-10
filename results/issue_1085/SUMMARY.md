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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (25 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — ERROR cargo test failed in an unmutated tree, so no mutants were tested

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.71s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No implementation defect found in #1085’s marker-gated retirement routing for large and segmented deletes/overwrites, including damaged-map refusal and expired-lease GC protection; release fitness remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Acceptance is falsifiable: bounded batches, complete reclamation evidence, reader grace, corruption refusal and no-marker compatibility are specified, with explicit exclusions; brief.md:62, brief.md:182. |
| C2 Reproduction (red pre-fix) | PASS | The retained regression file compiles against the stashed production base and exposes the intended failures: 20 fail, 5 controls pass; reviewer-red.log:312. |
| C3 Change | PASS | Removed generations retain atomic reclamation evidence, and oversized routed commits refuse before submission; marker/fence pins and the final budget check close the specified races and envelope breach; target/crates/core/src/metadata/retirement.rs:224, target/crates/core/src/metadata/retirement.rs:515. |
| C4 Verification (red→green) | PASS | Independently restored patch passes 25/25 focused tests, 95 core unit tests and 76 cleanup regressions; the frozen full-CI log also completes successfully; reviewer-green-restored.log:34, reviewer-core.log:199, reviewer-cleanup.log:84, gate-logs/C4-ci.log:5599. |
| C5 Causal adequacy | PASS | Tests establish preservation before marking/grace and reclamation afterward, including both forced GC read-order races; the marker is a required lifecycle gate, not a probe masking a load-time cause; target/crates/custodian/tests/retirement_routing.rs:1137, target/crates/custodian/tests/retirement_routing.rs:2203, target/crates/custodian/tests/retirement_routing.rs:2238. |
| T1 Structure | PASS | Shared marker encoding preserves dependency direction, and retirement reuses the existing resolver and batch accounting instead of introducing competing rules; target/crates/core/src/metadata/identity_marker.rs:6, target/crates/core/src/metadata/resolve.rs:393, target/crates/core/src/metadata/retirement.rs:6. |
| T2 Shape | PASS | Request work avoids constructing discarded per-fragment marks; the completed routed batch is checked against both budgets, with exact boundary tests; target/crates/core/src/metadata/retirement.rs:468, target/crates/core/src/metadata/retirement.rs:520, target/crates/core/src/metadata/retirement/tests.rs:219. |
| T3 Runtime | PASS | The production reconciliation entry point dispatches the existing drain, and real-redb tests assert individual fragments survive until grace and then disappear with their ledger records; target/crates/custodian/src/reconciliation.rs:211, target/crates/custodian/tests/retirement_routing.rs:1137, reviewer-green-restored.log:34. |
| T4 Contribution | PASS | Affected-path merged history and closed/rejected work were independently checked through GitHub; the earlier missing-dispatch regression is covered, and living architecture documentation matches the changed behavior; reviewer-prior-art.log:2, reviewer-prior-art.log:660, reviewer-prior-art.log:716, target/docs/design/architecture/06-runtime-view.md:92. |
| T5 Judgment | PASS | No additional scope or contested-root-cause decision was identified; the accepted opt-in garbage delay and tracked #660 DST deferral remain settled; brief.md:124, brief.md:191, target/crates/custodian/src/gc.rs:522. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide release fitness with diff coverage and mutation adequacy still unmeasured — the successful functional checks support correctness, but neither advisory run supplied its intended evidence; gate-logs/C4-diff-cov.log:10, gate-logs/C5-mutants.log:12, gate-logs/C5-mutants.log:3620. |

The independent checks support the implementation; the remaining qualifications concern evidence and deployment fitness.

- **Independent execution:** `cargo test -p wyrd-custodian --test retirement_routing` passed with the patch, failed behaviorally with production changes stashed and the test retained, then passed again after restoration. The red leg includes the missing obligation, segmented refusal, oversized batches, unsafe expired-lease reclamation and lost gate-pin protection. Formatting, clippy for core/custodian with all targets, spelling, docs lint and the 100-page render/link audit also passed. Both named external dependencies were exercised, not substituted: reviewer-typos.log:1 and reviewer-docs-render.log:2. The patch was restored, the stash is empty, and reverse application of the supplied diff checks cleanly: reviewer-target-state.log:4.
- **Frozen gate adjudication:** C4-ci is supported by its completed workspace build/test, dependency checks and DST output, ending at gate-logs/C4-ci.log:5599. C4-verify agrees with the independent rerun (gate-logs/C4-verify.log:10). T4-batch-review records three clean passes (gate-logs/T4-batch-review.log:10); host-tikv records successful feature compilation, not a live TiKV exercise (gate-logs/host-tikv.log:210). **T4-contribution: N/A** — the PR description is intentionally absent at Check; the substantive artifact audit must rerun at publish (gate-logs/T4-contribution.log:10). No missing oracle or unreadable-log finding applies.
- **Evidence limits:** C4-diff-cov never measured coverage because its `origin/main` could not accept this stacked patch. This is a base-state limitation, not a defect in the supplied target, which compiles and passes independently. C5-mutants discovered 116 candidates but tested none: its unmutated baseline timed out after 300 seconds in server request-capacity tests (gate-logs/C5-mutants.log:11, gate-logs/C5-mutants.log:3607). That is not evidence of surviving mutants or a confirmed patch defect. The brief’s individual mutation demonstrations are not established by these supplied logs, and no mutation-kill claim is made here.
- **Prior art and operational context:** GitHub commit histories were queried for all 15 affected paths, including empty histories for newly introduced or stacked files; closed/unmerged PR searches were separate. [The recorded #636 rejection](https://github.com/getwyrd/wyrd/issues/636#issuecomment-5137419805) explicitly identifies routing without production drain dispatch; [closed PR #647](https://github.com/getwyrd/wyrd/pull/647) was checked by its changed files. The unpublished #1014 attempts remain known through brief.md:230, not independently recovered artifacts. Their named missing-row, placement and gate-pin cases are exercised here. Seeded DST remains deferred to #660 under the standing protocol. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this custodian durability change; this review’s runtime evidence is in-process redb with a placement-aware fragment-store double, as specified by the brief.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1085 (retirement routing for unlink and supersede)

Bottom line: I could not break the fix. The red→green proof holds up, five mutations of the production code were all caught, and the one concrete failing input I found is only reachable with flat maps larger than the gateway has written since #671. Details below.

## Evidence

- **Red→green reproduced (not refuted).** On a scratch copy of the patched tree, `cargo test -p wyrd-custodian --test retirement_routing` passes 25/25. The red leg in `gate-logs/C4-verify.log:179` shows 20 failed and 5 passed with production reverted. The 5 that pass are the controls the brief says are green on the base by design: A1, B1, E1, the no-marker Gt test, and the restore-invalidated Gt test. One wording problem: `check-gates.json:48` (copied from `gate-logs/C4-verify.log:182`) says "25 test(s) ran red". Only 20 went red. The harness wrote that sentence, not the builder, and it changes no verdict, but a reader could take it to mean every test failed before the fix.
- **The tests use the real production code, not copies.** The marker is made valid by running child-1's real cleanup through `reconcile_step` (`crates/custodian/tests/retirement_routing.rs:822-839`), never written by hand. Segmented objects are published by the production Complete (`:1012-1047`). The drain and GC run through `reconcile_step` on separate contexts, which is how the deployed loop runs them (`crates/custodian/src/reconciliation.rs:180`: the retirement leg runs on the reconstruction input, never on GC's).
- **Mutations I ran; every one was caught:**
  - Complete's `prove_retirable` call removed from `read_target` (`crates/core/src/multipart/complete.rs:1979`): both S tests and both L tests fail.
  - Marker pin dropped from `RoutingGate::pin` (`crates/core/src/metadata/retirement.rs:225`): 6 routing tests and 2 core unit tests fail.
  - Gate pins dropped on the segmented arm only (`retirement.rs:308-316`), with or without the budget check: `b4_a_routed_overwrite_of_a_segmented_prior_counts_its_lease_guards_too` and the unit test `under_a_valid_marker_a_removal_past_one_batch_installs_one_pinned_obligation` fail.
  - Mark-value bytes left out of the inline budget (`retirement.rs:497`): the unit test `the_counted_inline_marks_are_the_built_ones` fails. The custodian test file alone stays green here, so the byte edge rests on the core unit test.

## Findings

- NEEDS-HUMAN [human] — `crates/core/src/metadata/retirement.rs:413-422` together with `:171`: **a sound flat object can be refused as "needs repair" and become undeletable.** Concrete case: a flat RS(6,3) map of 757 chunks with 39-digit chunk ids encodes to a 99,989-byte inode, inside `MAX_VALUE_BYTES` (100,000). Its obligation value is 99,973 bytes, over `RETIRE_VALUE_CEILING` (99,931). I measured this with a probe test against the patched `generation_obligation`. With a valid marker, `unlink` and both overwrites therefore refuse it with `Unretirable::ValueOverCeiling`, and the error text ends "the object needs repair before it can be removed". No repair exists for a sound object, and the marker stays valid for good, so the key can never be deleted or overwritten. On the base, and with no marker, the same delete goes inline. The gateway cannot write such a map today: a single PUT is capped at `MAX_MAP_CHUNKS` = 158 chunks (`crates/core/src/multipart/knobs.rs:100`, `crates/server/src/lib.rs:82-93`). So this only hits maps written before #671, or on redb, which has no value ceiling. A human needs to decide whether those legacy objects matter. If they do, two cheap fixes: fall back to inline marks when a sound flat map's obligation will not fit, or at minimum stop telling the operator to repair a sound object.
- NEEDS-HUMAN [human] — `crates/core/src/metadata/identity_marker.rs` (new) and `crates/custodian/src/orphan_identity.rs:242`: the patch moves child-1's marker codec (`Marker`, `MARKER_KEY` and the field parsers) from the custodian into core. The brief says "Do not write … the marker … yourself". Moving it rather than rewriting it is the reasonable answer to ADR-0010 (core cannot depend on custodian), and the re-export keeps the custodian's public path working. Still, this PR now edits #1176's files. Together with `gate-logs/C4-diff-cov.log:10` ("patch.diff does not apply on origin/main"), that means diff coverage has never been measured in any of the five rounds, and the merge order with #1176 needs a human call. This is not evidence of a defect: the mutation results above partly fill the coverage gap.
- Note, no action needed: `crates/custodian/tests/retirement_routing.rs:1253` (Gt race) drives only flat objects. The segmented arm reads the gate earliest (`retirement.rs:265`, before a `seg:` read of up to 512 rows at `:268`), so its race window is the widest. A dropped pin there is still caught, but by exact-batch-shape tests rather than by a forced restore. A segmented restore race would be a cheap addition, but its absence does not hide a defect.

## What I tried and could not refute

- **GC hold read order** (`crates/custodian/src/gc.rs:487`, `:527`, `:532`): reference set, then the `retire:bytes:` presence read, then the ledger window. A removal committing after the presence read is still in the reference set. An obligation that drains before the presence read has its marks visible to the window, which is read later, across every page.
- **Other paths that delete fragments:** only GC deletes fragments (`gc.rs:843`, `:940`). `write::sweep_expired_leases` (`crates/core/src/write.rs:655`) deletes only `pending:` keys, so nothing goes around the hold.
- **Marker validity:** routing's test (the marker decodes exactly and its fence generation matches) is the same as child-1's own definition of valid (`orphan_identity.rs:569-586`: "The marker stays valid meanwhile; only its instant is ahead"). No clock is read on the routing path.
- **Obligation key reuse:** inode ids come from a monotonic counter (`crates/server/src/cli/store.rs:86`) and every supersede bumps the version (`ops.rs:232`, `:293`, `:504`), so `retire:bytes:g:<inode>:<version>` is never legitimately present already. Concurrent unlink, overwrite and Complete on one prior are settled by the root CAS plus `require_absent`.
- **Damaged versus moving segmented roots:** any `seg:` anomaly is settled by re-reading the root (`crates/core/src/metadata/resolve.rs:350-381`). A root that moved on answers `Conflict`, never a false `Unretirable`.
- **Operation count:** `fragments()` always yields `fragment_count()` entries (`crates/core/src/metadata/chunk_map.rs:94-96`), so the ops count in `inline_fits` matches the marks that `inline_marks` builds, even for a malformed placement.
- **Complete's later-round target re-read** (`complete.rs:1767`) also goes through `read_target`, so the proof is never skipped on a retry round.
- **Over-budget leased overwrite** (`Unretirable::OverBudget`): needs about 495 new chunks, and the gateway caps a plan at 158, so it is unreachable in practice. The brief also puts it out of scope.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

Reviewed against the target source and frozen gate evidence. CI and all 25 retirement-routing tests passed in those logs. Diff coverage was not measured because the patch did not apply to the coverage gate's origin/main base; tests were not rerun in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries touched: fragment integrity/availability; namespace and chunk-map metadata; the commit point; leases and restore fencing; metadata/coordination (L4/L5) and the custodian's delete authority over D servers (§14.1–§14.2).

No security findings. This diff changes reclamation safety, but no weakened defence was identified.

- Atomic removal and retirement remain one commit, with exact marker/fence preconditions and a final transaction-budget check (`crates/core/src/metadata/ops.rs:168`, `crates/core/src/metadata/retirement.rs:224`, `crates/core/src/metadata/retirement.rs:515`). This preserves §14.5 **Torn write / half-commit observable** and **Premature GC** protections.
- Missing segments and malformed placements refuse retirement before removal, including multipart Complete (`crates/core/src/metadata/retirement.rs:366`, `crates/core/src/metadata/retirement.rs:392`, `crates/core/src/multipart/complete.rs:1979`). The new expired-lease hold checks retirement presence between the reference-set and orphan-window reads and propagates read errors (`crates/custodian/src/gc.rs:527`, `crates/custodian/src/gc.rs:799`, `crates/custodian/src/gc.rs:1988`), strengthening §14.5 **Premature GC** protection.
- The tests assert fragment survival before marking and during grace, restore-race rollback, and both GC read-order interleavings (`crates/custodian/tests/retirement_routing.rs:1137`, `crates/custodian/tests/retirement_routing.rs:1253`, `crates/custodian/tests/retirement_routing.rs:2203`, `crates/custodian/tests/retirement_routing.rs:2238`; §14.6–§14.7 **Premature GC / atomicity**). Seeded DST remains explicitly deferred to #660, not a new finding.

Reading-only review; no builds or tests run. Frozen C4 evidence reports full CI passing and all 25 retirement-routing tests passing, with 20 failing on the reverted production code. Diff coverage was not measured because the patch did not apply to the gate's origin/main base.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Decide release fitness with diff coverage and mutation adequacy still unmeasured — the successful functional checks support correctness, but neither advisory run supplied its intended evidence; gate-logs/C4-diff-cov.log:10, gate-logs/C5-mutants.log:12, gate-logs/C5-mutants.log:3620.
- [x] `crates/core/src/metadata/retirement.rs:413-422` together with `:171`: **a sound flat object can be refused as "needs repair" and become undeletable.** Concrete case: a flat RS(6,3) map of 757 chunks with 39-digit chunk ids encodes to a 99,989-byte inode, inside `MAX_VALUE_BYTES` (100,000). Its obligation value is 99,973 bytes, over `RETIRE_VALUE_CEILING` (99,931). I measured this with a probe test against the patched `generation_obligation`. With a valid marker, `unlink` and both overwrites therefore refuse it with `Unretirable::ValueOverCeiling`, and the error text ends "the object needs repair before it can be removed". No repair exists for a sound object, and the marker stays valid for good, so the key can never be deleted or overwritten. On the base, and with no marker, the same delete goes inline. The gateway cannot write such a map today: a single PUT is capped at `MAX_MAP_CHUNKS` = 158 chunks (`crates/core/src/multipart/knobs.rs:100`, `crates/server/src/lib.rs:82-93`). So this only hits maps written before #671, or on redb, which has no value ceiling. A human needs to decide whether those legacy objects matter. If they do, two cheap fixes: fall back to inline marks when a sound flat map's obligation will not fit, or at minimum stop telling the operator to repair a sound object.
- [x] `crates/core/src/metadata/identity_marker.rs` (new) and `crates/custodian/src/orphan_identity.rs:242`: the patch moves child-1's marker codec (`Marker`, `MARKER_KEY` and the field parsers) from the custodian into core. The brief says "Do not write … the marker … yourself". Moving it rather than rewriting it is the reasonable answer to ADR-0010 (core cannot depend on custodian), and the re-export keeps the custodian's public path working. Still, this PR now edits #1176's files. Together with `gate-logs/C4-diff-cov.log:10` ("patch.diff does not apply on origin/main"), that means diff coverage has never been measured in any of the five rounds, and the merge order with #1176 needs a human call. This is not evidence of a defect: the mutation results above partly fill the coverage gap.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **The budget tests can pass while leased overwrites still exceed the envelope.** `brief.md:64-67` specifies the 83-chunk unlink boundary and large-object overwrites, but no boundary where the replacement's lease guards alone force routing. The target's `crates/core/src/metadata/ops.rs:486-503` adds one precondition per replacement chunk after the inode CAS and old-fragment marks. For example, 55 old RS(6,3) chunks cost 495 marks + 2 inode operations = 497; four replacement lease guards make at least 501, before any new marker pins. An implementation ignoring these guards still routes the prescribed 100-chunk overwrites and passes the unlink boundary. Redb applies the batch without enforcing the 500-operation budget (`crates/metadata-redb/src/lib.rs:298-324`), so eventual reclamation would not reveal this. Revise the criterion to capture/count the complete production batch and test leased and unleased overwrite boundaries, including a case that crosses the limit only because of lease guards.
- [x] **The expired-lease criterion proves retention but permits disabling unrelated garbage collection indefinitely.** `brief.md:86-89` requires only that owed fragments survive; `brief.md:192-197` leaves the mechanism and the cost of a permanently held obligation to Do, with documentation as the only required check. Setting expired-pending collection to `Defer` everywhere would satisfy that retention assertion: the target makes the expired set empty (`crates/custodian/src/gc.rs:483-485`), while A2/A3 could still reclaim through the separate orphan-mark arm (`:693-715`). That silently broadens a retirement protection fix into a change to collection of unrelated crashed-write garbage. Revise (E) to include an unrelated expired, unmarked fragment: require reclamation when no retirement is pending, specify and verify its permitted deferral while one is pending, and require reclamation to resume after drainage. Explicitly settle the allowed behavior for a permanently held obligation instead of accepting any documented outcome.
- [x] **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
- [x] **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.
- [x] T5 Judgment — Review the settled-round mutation results before accepting the remaining test-sensitivity uncertainty — the full C5-mutants row is pending with no log; the nine independent targeted mutations do not establish the full sweep or every bespoke counterfactual required by the brief (`check-gates.json:66`, `brief.md:203`, `reviewer-mutants.log:13`).
- [x] external dependency.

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
- By / date: Eduard Ralph / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- issue_1085 follow-up bug: a sound flat map whose retirement obligation exceeds RETIRE_VALUE_CEILING is refused with "needs repair" and becomes undeletable under a valid marker; fix the error text and decide a removal path for legacy oversized flat maps (§6 L233/L239).
- issue_1085 follow-up bug: a corrupt grace mark on an owed position holds a routed obligation forever (drain Hold::UnreadableMark), and under --gc-expired-pending stalls expired-lease reclaim; extend prove_retirable or the cleanup to catch unreadable marks (§6 L238).
