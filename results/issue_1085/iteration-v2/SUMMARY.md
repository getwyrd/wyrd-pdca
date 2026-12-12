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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (19 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1085’s marker-gated unlink/overwrite retirement routing and GC grace protection: one reproducible batch-budget defect remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required reclamation, refusal, restore-race and budget boundaries are falsifiable, with explicit controls and exclusions (`brief.md:59`, `brief.md:181`). |
| C2 Reproduction (red pre-fix) | PASS | The pre-fix tree compiles with the new regression file retained: 14 assertion failures and five passing controls reproduce the missing behavior (`reviewer-red.log:268`). |
| C3 Change | PASS | The change addresses the declared lifecycle and documents its operational effect; the previous round’s discarded per-fragment allocations are removed from routed removals (`crates/core/src/metadata/retirement.rs:425`, `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | Independent stash/restore runs on Rust 1.96.0 give 14 failures → 19 passes; broader core/custodian tests and clippy pass; the separate final-batch counterexample is recorded below (`reviewer-red.log:268`, `reviewer-green.log:28`, `reviewer-clippy.log:201`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Final routed batches still violate the transaction envelope: 495 replacement lease guards become 501 operations, so checking only the inline candidate does not establish bounded commits (`crates/core/src/metadata/retirement.rs:280`, `crates/core/src/metadata/retirement.rs:293`, `reviewer-budget.log:16`). |
| T1 Structure | PASS | Shared marker decoding and segment validation preserve dependency direction, and the production reconciliation path already dispatches the drain (`crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/metadata/resolve.rs:393`, `crates/custodian/src/reconciliation.rs:211`). |
| T2 Shape | PASS | Marker encoding remains canonical, the change adds no clock source or mutable global, and formatting, spelling, docs rendering and clippy checks pass (`crates/core/src/metadata/identity_marker.rs:71`, `crates/core/src/metadata/retirement.rs:163`, `reviewer-clippy.log:201`). |
| T3 Runtime | FAIL | Both flat and segmented leased overwrites dispatch an over-budget batch; 494 guards produce 500 operations, while 495 produce 501, exceeding the protocol’s safety margin (`reviewer-budget.log:14`, `reviewer-budget.log:22`, `crates/core/src/multipart/knobs.rs:238`). |
| T4 Contribution | FAIL | The frozen batch review’s one unresolved concern is independently confirmed; the contribution-artifact subgate is N/A until its mandatory publish rerun (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `reviewer-budget.log:34`). |
| T5 Judgment | PASS | The agreed opt-in expired-lease hold and tracked DST deferral remain settled; no redundant capability probe or load-time symptom guard was introduced (`brief.md:133`, `crates/custodian/src/gc.rs:521`, `crates/core/src/metadata/retirement.rs:44`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept production fitness after the batch-budget defect is corrected — in-process reclamation evidence is strong, but rollout acceptance and appropriate Tier-1/Tier-2 follow-up remain human decisions (`brief.md:210`, `AGENTS.md:78`). |

**One implementation finding, reflected in C5, T3 and T4: validate the completed routed batch before committing it.** At `crates/core/src/metadata/ops.rs:509`, a leased overwrite carries one inode precondition, one inode put and one precondition per replacement chunk. `install` adds two gate preconditions, the obligation’s absence precondition and its put (`crates/core/src/metadata/retirement.rs:461`). With 495 replacement chunks, the otherwise fitting 497-operation batch becomes 501. Both routed return paths send it without checking the final operation or byte budget; `crates/core/src/metadata/ops.rs:526` commits it.

Independent probes used the delivered fixture in a separate scratch test crate, the production `write::commit_overwrite`, real in-memory redb, and a marker obtained through cleanup. Both prior-map shapes committed at 501 operations; their 494-chunk controls committed at exactly 500. The complete batches were under 78 KB, isolating the operation limit (`reviewer-budget.log:14`). This is within the stated scope: 495 lease guards alone fit one batch; the exclusion at `brief.md:189` concerns guards that alone exceed it. The existing B3 test checks the inline-to-routed transition with three/four replacement chunks, not the routed batch’s own limit (`crates/custodian/tests/retirement_routing.rs:1494`).

Require the final routed batch to satisfy both limits, returning a typed refusal before dispatch when it cannot; cover the 494/495 boundary for both shapes and assert no mutation on refusal. This establishes an envelope violation, **not a measured backend timeout**: 500 is the margin below the assumed deadline, as `crates/core/src/multipart/knobs.rs:238` states. Reproduce from this review directory:

```sh
CARGO_HOME="$PWD/pdca-reviewer-1085-cargo" \
CARGO_TARGET_DIR="$PWD/pdca-reviewer-1085-build" \
TMPDIR="$PWD/pdca-reviewer-1085-tmp" \
cargo +1.96.0 test --offline \
  --manifest-path pdca-reviewer-1085-harness/Cargo.toml \
  --test budget_probe reviewer_ -- --nocapture
```

**The asserted behavior is independently reproduced, with explicit limits on broader gate evidence.** Production changes were stashed while retaining the added regression file, then restored before the green run (`reviewer-rerun.log:1`). The full core/custodian test command passed 1,408 tests across 71 suites, with one ignored example (`reviewer-tests.log`); clippy with warnings denied passed. `cargo fmt --all -- --check`, `typos`, docs lint, and the actual docs renderer/link audit also passed. Thus both external dependencies named at `brief.md:198` were exercised. The source tree still matches `patch.diff`: reverse-apply checking and `git diff --check` pass. Source citations above resolve under `$PDCA_TARGET`; evidence citations resolve in the review directory.

- **C4-ci:** the frozen log shows the full workspace gate, conformance, statics and DST completing successfully (`gate-logs/C4-ci.log:4919`, `gate-logs/C4-ci.log:5581`). I reran the affected crates and scanners, not the entire workspace gate.
- **C4-verify:** independently confirmed; the log’s “19 test(s) ran red” means 19 executed, of which 14 failed (`gate-logs/C4-verify.log:135`).
- **C4-diff-cov:** not measured. Its failure is against `origin/main`, not this supplied stacked base (`gate-logs/C4-diff-cov.log:10`). The supplied target is readable, compiles and matches the patch; this is a base-alignment caveat, not a C4 patch defect or a coverage pass.
- **C5-mutants:** pending for the settled round, with no result/log supplied; no surviving-mutant verdict or claimed mutation runs are inferred (`check-gates.json:65`).
- **T4-batch-review:** the reported finding is reproduced above; no additional reviewers were spawned.
- **T4-contribution: N/A.** Publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **host-tikv:** the frozen log shows actual feature-enabled crate and server compilation finishing successfully, not a code-read substitute (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:210`). It does not show a live TiKV service test.

**Prior-art checks corroborate the relevant merged and rejected work.** Closed-PR searches ran for every affected path and the pre-split metadata path; queries/results are retained in `reviewer-prior-art.json`. File lists corroborate the [metadata split](https://github.com/getwyrd/wyrd/pull/1148), [Complete publication](https://github.com/getwyrd/wyrd/commit/10f03fd540f197eaa5dd528dc75ff24f6f7a55ef), and [retirement drain/GC changes](https://github.com/getwyrd/wyrd/commit/3a392c8feab6d2ed8a36ab6fbac7d6257d248304). The [recorded rejection of #636](https://github.com/getwyrd/wyrd/issues/636#issuecomment-5137419805) explicitly identifies routing without production dispatch; this target dispatches the drain and the passing tests exercise it. The brief records #1014’s unpublished attempts; their patches were not available, so no independent comparison with those patches is claimed. The corresponding missing-row, placement and gate-pin regression cases were exercised here.

Seeded DST remains deferred to #660, as explicitly recorded in source; it is not re-raised. Observing the existing Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns is warranted for this custodian change, without turning those non-gating campaigns into acceptance gates (`AGENTS.md:78`). This report is advisory and does not change any gate or accept decision.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1085 (retirement routing for unlink / supersede)

I could not break the main claims: the gate pin, the row and placement proofs, Complete's refusal, and the GC expired-lease hold all hold up. Two edge cases do break, both at budget limits.

## Refutation attempts that landed

- NEEDS-HUMAN [impl] — **A routed batch is never checked against `MAX_BATCH_OPS`, in either arm.** `crates/core/src/metadata/retirement.rs:279-281` (segmented) and `:287-293` (flat) both call `install` (`:461-466`), which adds 4 operations (two pins, a `require_absent` and a put) with no count. I added a probe test to a scratch copy of `retirement_routing.rs`, using the rig's production `commit_overwrite` with a valid marker certified by the cleanup:
  - a 1-chunk RS(6,3) **flat** prior overwritten by a 495-chunk leased plan: inline would be 506, so it routes, and it sends **501** operations;
  - a **segmented** prior overwritten by the same plan also sends **501**. On the base that overwrite was refused.

  The scope note in the brief does not excuse this. It excludes only plans "whose own lease guards alone exceed one batch", and this plan does not: `create_leased` sends it as 4 + 495 = 499 operations (`crates/core/src/metadata/ops.rs:42-67`). So the object can be written within budget, but it cannot be overwritten within budget. The T4 batch review raised only the segmented arm. The flat arm has the same gap, so a fix must cover `install` (or both callers), not just the segmented branch. Fix options: count `batch_ops(batch) + 4` (and the bytes) before installing and refuse with a typed error, or record a deferral. Also add a (B)-style fixture at 495/496 new chunks.

- NEEDS-HUMAN [human] — **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.
  - Probe, run as a unit test in a scratch copy: a 999-chunk RS(6,3) flat record with no etag and `modified` set encodes to **99,975 bytes** (storable), and its obligation to **99,944 bytes**, over the ceiling. Three of the shapes tried land in that gap.
  - The gap is narrow. An etag on the inode closes it, because the inode then carries about 40 more bytes than the obligation. Large objects with no etag, such as older records, can still hit it.
  - `crates/core/src/multipart/retire.rs:678` says installer values are "a chunk list one value already carried, at most half of `MAX_VALUE_BYTES`". That is not true for a flat inode, and this patch adds a new installer that relies on it.
  - Needs a decision: either fall back to inline marks for an undamaged object (what the base did, though over the ops budget), or keep refusing with an error that does not call the object damaged.

## Evidence re-run

- I rebuilt the patched tree in scratch and ran `cargo test -p wyrd-custodian --test retirement_routing`: 19/19 pass. Then I broke the code on purpose, one change at a time, to see which tests go red:
  - gate pin dropped in `install` (`retirement.rs:463`) → `gt_a_restore_between…` red, plus a2 ×2, a3 flat and b3;
  - GC hold off (`crates/custodian/src/gc.rs:521` forced false) → e2 ×2 and e4 red;
  - hold forced on whenever leases expire (blanket switch-off) → e1, e2 ×2 and e4 red;
  - budget test `<=` changed to `<` (`retirement.rs:427`) → b3 (the inline 500 side) red;
  - flat placement proof removed (`retirement.rs:290`) → `l_…routed_flat…` red;
  - Complete's `prove_retirable` removed (`crates/core/src/multipart/complete.rs:1979`) → s ×2 and l ×2 red.

  The tests run the production path (`md::unlink`, `commit_overwrite`, `complete_upload`, `reconcile_step`). The marker is written by the cleanup itself, never planted. The deployed loop also runs GC as its own pass (`crates/server/src/custodian.rs:917-933`), so the rig's split between GC-only passes and drain passes matches production.
- The C4-verify summary line overstates the evidence. `gate-logs/C4-verify.log:138` says "19 test(s) ran red", but the same log shows 14 failed and 5 passed on the base: a1, b1, e1 and the two "no marker" / "restore invalidated" gt tests. Those 5 are meant to pass on the base: the brief uses them as controls. The probes above show they do go red when the matching code is broken. This is a wording problem in the harness, not a problem with the patch.
- C4 diff-cov was not measured because the patch does not apply to `origin/main`: it is built on the #1176/#1175 integration line. That is a base mismatch, not evidence against the fix.

## Attacks that did not land

- **GC hold race** (`gc.rs:517-521`, `:789-800`). The obligation check runs after the reference-set read and before the window read. A removal that commits after the reference-set read is still protected by that set. If a drain finishes before the obligation check, its marks were committed before it deleted the obligation, and the window (read later) sees them. A chunk that is held also keeps its `pending:` entry (`still_held`). No deployed caller waits for GC to report `Satisfied`, so the steady `Partial` under a held obligation costs only what the brief already accepts.
- **Segment anomalies.** An undecodable row, a missing row, a row past the table and a bounds mismatch all come back as `ChunkMapError` (`crates/core/src/metadata/resolve.rs:316-370`). So they become the typed `Unretirable::Segments` error, not `Stop::Store`, in both unlink and Complete.
- **Gate scope.** Validity is the marker's bytes plus the fence generation. Both are pinned (`retirement.rs:196-202`), so a restore or a re-certification makes the routed commit lose. Routing does not wait for GC's grace after certification. That is safe because the drain's marks carry the obligation's event, and GC holds them while its own gate is closed.
- Side note, not for §6: the patch moves child-1's `Marker`/`MARKER_KEY` into `crates/core/src/metadata/identity_marker.rs` and makes the helpers `canonical`, `fields`, `fence_text` and `parse_fence` (`:80-108`) public in wyrd-core, so the custodian can import them (`crates/custodian/src/orphan_identity.rs:212`). ADR-0010 requires the move. If #1176 changes the marker before it merges, this copy has to be rebased with it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/retirement.rs:280`: The newly supported segmented-overwrite path returns the installed retirement batch without checking its final budget. With 495 live replacement-chunk leases, the inode CAS/put plus lease guards total 497 operations (`crates/core/src/metadata/ops.rs:509`); `install` adds two gate preconditions, the obligation precondition and its put (`crates/core/src/metadata/retirement.rs:461`), yielding 501 against `MAX_BATCH_OPS = 500`. The replacement's guards alone fit, so this is within the brief's scope. Validate the completed routed batch against both budgets and refuse an oversized batch before committing; add a segmented-overwrite boundary test with 494/495 replacement chunks. This confirms the frozen T4 review finding; exceeding the budget erodes the intended backend transaction margin.

No additional correctness or reuse/simplification findings. Reviewed the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, commit integrity and fencing state; boundaries: metadata/coordination (L4/L5) and the custodian's D-server delete authority (§14.1–§14.2).

No security findings. This diff changes reclamation safeguards; I found no weakening of the threat model's defences.

- Commit atomicity and restore fencing are preserved: the routed obligation shares the removal batch, requires absence, and pins both the marker and restore-fence bytes (`crates/core/src/metadata/retirement.rs:196`, `crates/core/src/metadata/retirement.rs:461`). Missing segments and malformed placements refuse retirement before publication or removal (`crates/core/src/metadata/retirement.rs:309`, `crates/core/src/multipart/complete.rs:1979`). These support §14.5 Torn write / half-commit and Premature GC.
- Reader-safe grace is preserved: GC reads retirement presence after references and before orphan marks, holds unmarked expired-lease fragments while retirement is owed, and retains the existing mark/grace checks (`crates/custodian/src/gc.rs:521`, `crates/custodian/src/gc.rs:759`, `crates/custodian/src/gc.rs:793`; §14.5 Premature GC). The new assertions check retained fragments before and inside grace, restore-race refusal, unchanged metadata on malformed input, and reclamation resuming after drainage (`crates/custodian/tests/retirement_routing.rs:1034`, `crates/custodian/tests/retirement_routing.rs:1150`, `crates/custodian/tests/retirement_routing.rs:1546`, `crates/custodian/tests/retirement_routing.rs:1780`; §14.6–§14.7).

Reading-only review. Frozen C4 evidence reports all 19 retirement-routing tests passing and existing referenced-fragment/grace tests passing; no builds or tests were run here. Seeded DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:44`), so that settled deferral is not re-raised. This advisory does not override the separate gate results.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Final routed batches still violate the transaction envelope: 495 replacement lease guards become 501 operations, so checking only the inline candidate does not establish bounded commits (`crates/core/src/metadata/retirement.rs:280`, `crates/core/src/metadata/retirement.rs:293`, `reviewer-budget.log:16`).
- [ ] Validation — fitness-to-purpose — Accept production fitness after the batch-budget defect is corrected — in-process reclamation evidence is strong, but rollout acceptance and appropriate Tier-1/Tier-2 follow-up remain human decisions (`brief.md:210`, `AGENTS.md:78`).
- [ ] **A routed batch is never checked against `MAX_BATCH_OPS`, in either arm.** `crates/core/src/metadata/retirement.rs:279-281` (segmented) and `:287-293` (flat) both call `install` (`:461-466`), which adds 4 operations (two pins, a `require_absent` and a put) with no count. I added a probe test to a scratch copy of `retirement_routing.rs`, using the rig's production `commit_overwrite` with a valid marker certified by the cleanup:
- [ ] **A healthy flat object near the value ceiling becomes impossible to delete or overwrite once the marker is valid.** The flat route builds the obligation (`retirement.rs:291-292`) and refuses with `Unretirable::ValueOverCeiling` (`:373-379`). The error text says "the object needs repair before it can be removed" (`:145`). It does not fall back to the inline marks the base would have written. A flat inode may be as large as the full `MAX_VALUE_BYTES` (`crates/core/src/metadata.rs:235-249`), but the obligation must fit `RETIRE_VALUE_CEILING` = 99,931.
- [ ] `crates/core/src/metadata/retirement.rs:280`: The newly supported segmented-overwrite path returns the installed retirement batch without checking its final budget. With 495 live replacement-chunk leases, the inode CAS/put plus lease guards total 497 operations (`crates/core/src/metadata/ops.rs:509`); `install` adds two gate preconditions, the obligation precondition and its put (`crates/core/src/metadata/retirement.rs:461`), yielding 501 against `MAX_BATCH_OPS = 500`. The replacement's guards alone fit, so this is within the brief's scope. Validate the completed routed batch against both budgets and refuse an oversized batch before committing; add a segmented-overwrite boundary test with 494/495 replacement chunks. This confirms the frozen T4 review finding; exceeding the budget erodes the intended backend transaction margin.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- [ ] **The budget tests can pass while leased overwrites still exceed the envelope.** `brief.md:64-67` specifies the 83-chunk unlink boundary and large-object overwrites, but no boundary where the replacement's lease guards alone force routing. The target's `crates/core/src/metadata/ops.rs:486-503` adds one precondition per replacement chunk after the inode CAS and old-fragment marks. For example, 55 old RS(6,3) chunks cost 495 marks + 2 inode operations = 497; four replacement lease guards make at least 501, before any new marker pins. An implementation ignoring these guards still routes the prescribed 100-chunk overwrites and passes the unlink boundary. Redb applies the batch without enforcing the 500-operation budget (`crates/metadata-redb/src/lib.rs:298-324`), so eventual reclamation would not reveal this. Revise the criterion to capture/count the complete production batch and test leased and unleased overwrite boundaries, including a case that crosses the limit only because of lease guards.
- [ ] **The expired-lease criterion proves retention but permits disabling unrelated garbage collection indefinitely.** `brief.md:86-89` requires only that owed fragments survive; `brief.md:192-197` leaves the mechanism and the cost of a permanently held obligation to Do, with documentation as the only required check. Setting expired-pending collection to `Defer` everywhere would satisfy that retention assertion: the target makes the expired set empty (`crates/custodian/src/gc.rs:483-485`), while A2/A3 could still reclaim through the separate orphan-mark arm (`:693-715`). That silently broadens a retirement protection fix into a change to collection of unrelated crashed-write garbage. Revise (E) to include an unrelated expired, unmarked fragment: require reclamation when no retirement is pending, specify and verify its permitted deferral while one is pending, and require reclamation to resume after drainage. Explicitly settle the allowed behavior for a permanently held obligation instead of accepting any documented outcome.
- [ ] **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Final routed batches still violate the transaction envelope: 495 replacement lease guards become 501 operations, so checking only the inline candidate does not establish bounded commits (`crates/core/src/metadata/retirement.rs:280`, `crates/core/src/metadata/retirement.rs:293`, `reviewer-budget.log:16`).; **A routed batch is never checked against `MAX_BATCH_OPS`, in either arm.** `crates/core/src/metadata/retirement.rs:279-281` (segmented) and `:287-293` (flat) both call `install` (`:461-466`), which adds 4 operations (two pins, a `require_absent` and a put) with no count. I added a probe test to a scratch copy of `retirement_routing.rs`, using the rig's production `commit_overwrite` with a valid marker certified by the cleanup:; `crates/core/src/metadata/retirement.rs:280`: The newly supported segmented-overwrite path returns the installed retirement batch without checking its final budget. With 495 live replacement-chunk leases, the inode CAS/put plus lease guards total 497 operations (`crates/core/src/metadata/ops.rs:509`); `install` adds two gate preconditions, the obligation precondition and its put (`crates/core/src/metadata/retirement.rs:461`), yielding 501 against `MAX_BATCH_OPS = 500`. The replacement's guards alone fit, so this is within the brief's scope. Validate the completed routed batch against both budgets and refuse an oversized batch before committing; add a segmented-overwrite boundary test with 494/495 replacement chunks. This confirms the frozen T4 review finding; exceeding the budget erodes the intended backend transaction margin.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
