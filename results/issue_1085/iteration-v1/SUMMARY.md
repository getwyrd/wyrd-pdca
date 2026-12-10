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
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.52s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1085: large and segmented deletes/overwrites must reclaim safely through marker-gated retirement obligations; no patch defect found, with fitness-to-purpose left for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes safe removal, eventual reclamation, corruption refusal and exact batch boundaries, and explicitly settles prerequisites and exclusions; brief.md:59, brief.md:133, brief.md:181. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the regression file reproduced 14 assertion failures and five passing controls; reviewer-red.log:125, crates/custodian/tests/retirement_routing.rs:1281. |
| C3 Change | PASS | All three removal entry points and Complete address the agreed lifecycle without replacing the prerequisite drain or cleanup; crates/core/src/metadata/ops.rs:179, crates/core/src/metadata/ops.rs:307, crates/core/src/metadata/ops.rs:515, crates/core/src/multipart/complete.rs:1979. |
| C4 Verification (red→green) | PASS | Restoring the identical patch makes all 19 regression tests pass; the frozen full CI passed, while the independent broad rerun has the snapshot-only advisory-gitlink limitation detailed below; reviewer-restored-green.log:27, gate-logs/C4-ci.log:5579. |
| C5 Causal adequacy | PASS | Atomic retirement evidence, a pinned cleanup gate, complete-map validation and protection until marking/grace cover the reference-to-reclamation handoff; the marker check is a required migration precondition, not an optional-capability probe; crates/core/src/metadata/retirement.rs:196, crates/core/src/metadata/retirement.rs:306, crates/custodian/src/gc.rs:517. |
| T1 Structure | PASS | Shared record decoding and retirement proof preserve dependency direction and keep all removal callers on the same rules; crates/core/src/metadata/identity_marker.rs:6, crates/core/src/metadata/resolve.rs:393. |
| T2 Shape | PASS | Whole-batch accounting includes expected values and lease guards, with tests on both sides of the operation boundary; shared resolution supplies the segmented completeness check; crates/core/src/staged_publication.rs:827, crates/custodian/tests/retirement_routing.rs:1493. |
| T3 Runtime | PASS | Executed tests preserve owed fragments before marking and during grace, then reclaim them and resume unrelated expired-lease collection; the added retirement lookup retains at most one row; crates/custodian/tests/retirement_routing.rs:1780, crates/custodian/src/gc.rs:1975. |
| T4 Contribution | N/A | Commit/PR artifacts are intentionally absent at Check; their substantive contribution audit must run at publish, as the deferred gate records; gate-logs/T4-contribution.log:10. |
| T5 Judgment | PASS | Path-based merged-history and closed/rejected-work checks support the stated scope; the accepted held-obligation cost and tracked DST deferral remain settled; reviewer-prior-art.json:14, reviewer-prior-art.json:161, brief.md:133, crates/core/src/metadata/retirement.rs:44. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the demonstrated lifecycle and documented delayed space recovery meet the deployment's operational needs — in-process safety and convergence tests cannot decide fitness for its workloads; crates/custodian/tests/retirement_routing.rs:1034, docs/design/architecture/06-runtime-view.md:92. |

The independent red→green run compiled and exercised the production paths. In `$PDCA_TARGET`, I ran `cargo test --offline -p wyrd-custodian --test retirement_routing`, stashed only production changes, repeated the command with the new tests retained, restored the stash, and repeated it again: 19 passed → 14 failed/5 passed → 19 passed. The red includes oversized batches, absent retirement obligations, the lost restore-fence race and premature expired-lease reclamation. `git diff --check` and `git apply --reverse --check ../patch.diff` passed after restoration. Source citations above refer to that supplied target; the patch was not edited.

The independent CI limitation is a harness-state caveat, not a patch defect. `cargo xtask ci` exercised spelling, docs lint/render, formatting, clippy, build, workspace tests, conformance, repository scanners and the 50-seed DST run. It finished with exit 1 and two reported failures, both caused by the missing advisory gitlink. Its advisory-pin test fails because `.github/advisory-db` has no gitlink in either the synthetic base or its index (`reviewer-ci.log:4353`); the advisory audit consequently cannot run (`reviewer-ci.log:4372`). The frozen original-worktree log instead shows the same test passing, the database pinned, and the complete gate passing (`gate-logs/C4-ci.log:4430`, `gate-logs/C4-ci.log:4871`, `gate-logs/C4-ci.log:5579`). The brief's named external dependencies were exercised: real `typos` and the renderer/link audit ran in both the frozen gate and this rerun (`reviewer-ci.log:2`, `reviewer-ci.log:7`).

Other gate evidence was assessed separately:

- TiKV/server feature compilation: **PASS**, independently rerunning both clippy commands from `host-tikv` (`reviewer-tikv.log:102`, `reviewer-tikv.log:201`). This establishes compilation, not a live TiKV deployment test.
- Diff coverage: **not measured**. Its frozen log reports failure to apply the stack on `origin/main` (`gate-logs/C4-diff-cov.log:10`). The supplied stacked target compiles and runs the regressions; the remote path-history check found no cleanup-file history on `main` (`reviewer-prior-art.json:99`). This is a base-state caveat, not evidence that the patch cannot compile or apply to its intended prerequisite base.
- Batched review: the frozen log records three clean passes (`gate-logs/T4-batch-review.log:10`); the verdict here is independently derived.
- `C5-mutants` is pending for the settled round, not an executed green. No mutant results were supplied, and this report does not claim that the brief's selective mutations were reproduced.
- `T4-contribution`: **N/A**, explicitly deferred to the mandatory publish-time audit (`gate-logs/T4-contribution.log:10`).

Prior-art investigation queried merged history for every affected file path, including the former monolithic metadata path, and searched closed/unmerged work by the relevant source paths. It found the withdrawn PR #647 and read rejected #636 plus parent #1014, whose history records the routing-without-drain failure; results and source URLs are preserved in `reviewer-prior-art.json:1`. The regression assertions now exercise actual reclamation through `reconcile_step`, and the prerequisite drain is dispatched at `crates/custodian/src/reconciliation.rs:211`. No unresolved duplicate implementation or conflicting rejection was found. New routed-removal DST coverage remains explicitly tracked in #660; it is not re-raised here.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1085 (retirement routing for unlink / supersede)

I rebuilt the patched tree in scratch and re-ran `cargo test -p wyrd-custodian --test retirement_routing`: 19/19 green, matching `gate-logs/C4-verify.log`. I then mutated the fix and wrote one probe test. One concrete failing case survives. The rest of the attack did not land.

## Finding

- NEEDS-HUMAN [human] — **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
  - Setup: a flat 100-chunk RS(6,3) object, with `orphan:` for position 450 set to `b"garbage"`, then `certify()`.
  - The marker certifies with the bad mark present (`fence=none certified_at=10000000`).
  - The routed `unlink` commits and installs `retire:bytes:g:91:1`.
  - After 12 `reconcile_step` passes the obligation is still there. 449/900 owed positions are still unmarked, and every pass answers `Blocked`.
  - Under `Reclaim`, far past every lease, an unrelated expired fragment is also kept, because of the new hold at `crates/custodian/src/gc.rs:793`.
  - Control: the same bad mark on a 30-chunk object (inline path) is overwritten, and every fragment is reclaimed.

  This also makes a brief claim unwarranted: `brief.md:143-144` says (S) and (L) "now keep this child's obligations out of" the drain's `Held`. They don't cover this hold. Complete's supersede already has this exposure on the base. This diff extends it to every delete and overwrite above one batch, and to every segmented one. Tagged [human] because each fix crosses a scope line:
  - (a) the drain overwrites an undecodable mark on a position its own obligation owes (drain code, #1062's);
  - (b) the proof reads every owed mark (this undoes the point of batching);
  - (c) accept it as an operator-named hold, and correct the brief's claim and the `06-runtime-view.md` paragraph to say so.

## Evidence and verdict notes (no action needed)

- **The red-leg count is overstated.** `check-gates.json` C4-verify says "19 test(s) ran red". The log shows `5 passed; 14 failed` on the red leg. The five that passed are the brief's by-design controls (Gt no-marker, Gt restore-invalidated, A1, B1, E1), so the claim is loose wording, not a false red.
- **Mutations I ran myself.** Each one turned tests red as the brief predicts:
  - GC hold removed (`gc.rs:793`): both E2 tests and E4 fail.
  - Hold kept even with no obligation present: E1, both E2 tests and E4 fail.
  - Per-row placement check removed: the segmented (L) test fails.
  - Complete's new proof removed: both (S) tests and both (L) tests fail.
  - Route taken one operation early (`<=` changed to `<` at `retirement.rs:415`): B3 fails.

  The E2-after-routed-delete red on the base trips at its setup ("the delete routed"). The GC hold itself goes red on the base through the Complete-supersede E2 test (`FragmentId { chunk: 83000, .. } was reclaimed`), so the tests do have teeth.
- **Two survivors, neither a defect.**
  - The byte half of `within_budget` (`retirement.rs:415`) can't be reached by any inline batch: at most 500 small marks plus at most two 100 KB inode values is far below 5,000,000 bytes. No test can fail on it.
  - Dropping the marker pin (`retirement.rs:196`) fails tests only through exact operation counts, not through behaviour. It is redundant with the fence pin, because the marker is only ever replaced under the same fence generation.
- **The other two gate rows are thin.** T4 "0 blocking" comes from three review passes of about 3–4k reasoning tokens each over a ~190 KB patch. C4-diff-cov measured nothing (the patch does not apply on `origin/main`, as expected for a bundle stacked on #1176/#1084). Neither row adds evidence beyond the tests above.

## Attacks that did not land

- **GC race.** The pass reads the reference set, then checks for an obligation (`gc.rs`, `reconcile`), then reads the window. A removal after the reference read is still in the set. One before it either leaves its obligation present, or it drained, which wrote its marks before the window read. Only GC deletes fragments (`gc.rs:830`, `:927`).
- **Routing without a drain (#636).** `reap(None)` returns true, and the cleanup that writes the marker runs on the same reconstruction input as the drain. Only the reaper-refusal case splits them, and the brief settles that one (E4).
- **Key collisions.** Both superseding commits bump `version` (`ops.rs:293`, `:499`), and the install requires the key to be absent.
- **Restore race.** The fence pin makes the commit lose. A commit landing between the image swap and the fence bump is caught by the cleanup's re-walk once the fence moves.
- **Complete refusal path.** It releases to `Open@E+2` and installs nothing.
- **Lease guards.** They are counted in the budget (B3).
<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced correctness defects found in the diff. One low-priority efficiency finding:

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/retirement.rs:280`: The routed flat-map path clones the base batch and materializes every inline orphan mark before checking the budget, then discards those marks when installing the obligation. The 100-chunk RS(6,3) case therefore formats and allocates 900 unused entries on each delete or overwrite; the temporary allocation grows with the full fragment count. Count the candidate operations before expanding marks, or stop expansion when a budget is crossed, and finish constructing the inline batch only when that route is needed (including the no-marker fallback).

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, commit atomicity, leases and fencing state; boundaries: gateway → metadata/coordination (L2/L4/L5), custodian → D-server reclamation (§14.1–§14.2).

No security findings. The diff strengthens retirement validation and premature-GC protection; no weakening of the target threat model's defences was identified.

- Atomic retirement evidence and restore fencing are preserved: `crates/core/src/metadata/retirement.rs:196` pins the marker and fence, `:420` installs the obligation in the removal batch, and `:306` checks segment completeness and placement before retirement. This supports §14.5 **Torn write / half-commit observable** and **Premature GC**.
- Expired-lease reclamation now waits while an obligation exists, with a bounded presence read after references and before the orphan window (`crates/custodian/src/gc.rs:521`, `:793`). Regression assertions cover restore conflicts (`crates/custodian/tests/retirement_routing.rs:1150`), fragment survival before marking and throughout grace (`:1034`), and expired leases with a held obligation (`:1780`, `:1861`), preserving the §14.5 **Premature GC** mitigation and §14.6–§14.7 abuse-case intent. Seeded DST remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:44`), not a new finding.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` reports all 19 routing tests passed. Diff coverage was not measured because the patch did not apply to `origin/main`, as recorded in `gate-logs/C4-diff-cov.log`.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Validation — fitness-to-purpose — Confirm that the demonstrated lifecycle and documented delayed space recovery meet the deployment's operational needs — in-process safety and convergence tests cannot decide fitness for its workloads; crates/custodian/tests/retirement_routing.rs:1034, docs/design/architecture/06-runtime-view.md:92.
- [ ] **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
- [ ] `crates/core/src/metadata/retirement.rs:280`: The routed flat-map path clones the base batch and materializes every inline orphan mark before checking the budget, then discards those marks when installing the obligation. The 100-chunk RS(6,3) case therefore formats and allocates 900 unused entries on each delete or overwrite; the temporary allocation grows with the full fragment count. Count the candidate operations before expanding marks, or stop expansion when a budget is crossed, and finish constructing the inline batch only when that route is needed (including the no-marker fallback).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The budget tests can pass while leased overwrites still exceed the envelope.** `brief.md:64-67` specifies the 83-chunk unlink boundary and large-object overwrites, but no boundary where the replacement's lease guards alone force routing. The target's `crates/core/src/metadata/ops.rs:486-503` adds one precondition per replacement chunk after the inode CAS and old-fragment marks. For example, 55 old RS(6,3) chunks cost 495 marks + 2 inode operations = 497; four replacement lease guards make at least 501, before any new marker pins. An implementation ignoring these guards still routes the prescribed 100-chunk overwrites and passes the unlink boundary. Redb applies the batch without enforcing the 500-operation budget (`crates/metadata-redb/src/lib.rs:298-324`), so eventual reclamation would not reveal this. Revise the criterion to capture/count the complete production batch and test leased and unleased overwrite boundaries, including a case that crosses the limit only because of lease guards.
- [ ] **The expired-lease criterion proves retention but permits disabling unrelated garbage collection indefinitely.** `brief.md:86-89` requires only that owed fragments survive; `brief.md:192-197` leaves the mechanism and the cost of a permanently held obligation to Do, with documentation as the only required check. Setting expired-pending collection to `Defer` everywhere would satisfy that retention assertion: the target makes the expired set empty (`crates/custodian/src/gc.rs:483-485`), while A2/A3 could still reclaim through the separate orphan-mark arm (`:693-715`). That silently broadens a retirement protection fix into a change to collection of unrelated crashed-write garbage. Revise (E) to include an unrelated expired, unmarked fragment: require reclamation when no retirement is pending, specify and verify its permitted deferral while one is pending, and require reclamation to resume after drainage. Explicitly settle the allowed behavior for a permanently held obligation instead of accepting any documented outcome.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/metadata/retirement.rs:280`: The routed flat-map path clones the base batch and materializes every inline orphan mark before checking the budget, then discards those marks when installing the obligation. The 100-chunk RS(6,3) case therefore formats and allocates 900 unused entries on each delete or overwrite; the temporary allocation grows with the full fragment count. Count the candidate operations before expanding marks, or stop expansion when a budget is crossed, and finish constructing the inline batch only when that route is needed (including the no-marker fallback).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
