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
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): unverifiable — gate exceeded its 7200s timeout
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (21 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1085/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.91s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1085: retire large and segmented deletes/overwrites through the cleanup-gated obligation drain, preserving reader grace and refusing damaged generations.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted scope defines observable routing, refusal, reclamation and budget boundaries, including the settled cost of holding unrelated expired-lease garbage; `brief.md:59`, `brief.md:239`, `brief.md:259`. |
| C2 Reproduction (red pre-fix) | PASS | With tracked production changes stashed and the new test retained, the real Rust suite compiled and produced 16 assertion failures with five passing controls; `reviewer-red.log:145`, `reviewer-red.log:283`. |
| C3 Change | PASS | The request paths atomically retain reclamation evidence, and Complete applies the same damaged-generation proof before publishing; the living architecture describes the resulting behavior; `crates/core/src/metadata/ops.rs:178`, `crates/core/src/multipart/complete.rs:1979`, `docs/design/architecture/06-runtime-view.md:92`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Resolve the incomplete full-gate evidence — the independent focused rerun is 21/21 green, but full CI timed out and diff coverage was never measured against a compatible base; neither log establishes a patch defect; `reviewer-green.log:29`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-diff-cov.log:10`. |
| C5 Causal adequacy | PASS | The tests distinguish bounded retirement from inline overflow, refuse incomplete maps before unreference, and protect expired leases until marks and grace exist; the prior allocation and final-batch budget findings are addressed; `crates/core/src/metadata/retirement.rs:468`, `crates/core/src/metadata/retirement.rs:520`, `crates/custodian/tests/retirement_routing.rs:1542`, `crates/custodian/tests/retirement_routing.rs:1851`. |
| T1 Structure | PASS | Shared marker encoding resides below the custodian without reversing dependencies; routing reuses the resolver and existing drain rather than adding a second lifecycle; `crates/core/src/metadata/identity_marker.rs:6`, `crates/core/src/metadata/resolve.rs:393`, `crates/custodian/src/reconciliation.rs:211`. |
| T2 Shape | PASS | Marker/key serialization remains compatible, byte and operation charging share existing helpers, and formatting plus clippy pass; `crates/core/src/metadata/identity_marker.rs:62`, `crates/core/src/metadata.rs:120`, `crates/core/src/staged_publication.rs:827`, `reviewer-checks.log:3`, `reviewer-clippy.log:169`. |
| T3 Runtime | PASS | The new GC lookup retains at most one retirement row per pass, follows reference reads, and precedes mark reads; routing adds no clock source or per-fragment mark allocation on the obligation path; `crates/custodian/src/gc.rs:517`, `crates/custodian/src/gc.rs:1976`, `crates/core/src/metadata/retirement.rs:468`. |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art check — the brief records historical checks, but this snapshot exposes only one synthetic base commit and no remote, so their completeness cannot be independently established; `brief.md:230`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:16`. |
| T5 Judgment | PASS | This iteration fixes the concrete budget defect without reopening the accepted expired-garbage tradeoff or tracked DST deferral; no new implementation concern was established; `brief.md:291`, `crates/core/src/metadata/retirement.rs:48`, `crates/custodian/tests/retirement_routing.rs:1568`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the demonstrated deletion, overwrite and reader-grace behavior for the intended deployment — the in-process lifecycle is exercised, while deployment fitness remains the owner's decision; `crates/custodian/tests/retirement_routing.rs:1037`, `docs/design/architecture/06-runtime-view.md:92`. |

No new builder-fixable defect was established. Independent red→green reproduction supports the fix, the earlier implementation findings are resolved, and the remaining decisions concern incomplete gate evidence, prior-art confirmation and deployment fitness. This report is advisory.

Source citations resolve under `$PDCA_TARGET`; brief, gate and reviewer-log citations resolve in the review sandbox. The supplied target contains the prerequisite cleanup and dispatched drain. `git apply --reverse --check ../patch.diff` succeeds (`reviewer-checks.log:5`), and the patch was restored after the red run. No production edits were made by the reviewer.

The independent checks provide compiled evidence:

- Ran `git stash push`, kept the added integration test, and ran `cargo test --offline -p wyrd-custodian --test retirement_routing`: five passed and 16 failed. After `git stash pop`, the identical command passed all 21 tests (`reviewer-red.log:283`, `reviewer-green.log:29`). This reproduces the frozen verify log's actual counts; “21 tests ran red” means 21 executed, not 21 failed.
- Ran `cargo test --offline -p wyrd-core -p wyrd-custodian --lib`: 84 core and 128 custodian tests passed, including the exact operation/byte budget edges. Ran `cargo test --offline -p wyrd-custodian --test orphan_identity_cleanup`: all 76 passed (`reviewer-lib-tests.log:135`, `reviewer-lib-tests.log:189`, `reviewer-lib-tests.log:323`, `reviewer-cleanup-tests.log:83`).
- Ran `cargo clippy --offline -p wyrd-core -p wyrd-custodian --all-targets -- -D warnings`, `cargo fmt --all -- --check`, `typos`, docs lint, and docs rendering with link audit: all passed. The renderer produced 100 pages. The brief's named external dependencies, typos and docs-renderer, were actually exercised (`reviewer-clippy.log:169`, `reviewer-checks.log:1`, `reviewer-docs-render.log:2`). Builds and rendered files stayed inside this harness sandbox.

The frozen gates have narrower conclusions than an overall green:

- **C4-ci: incomplete.** Its log shows typos, docs lint/render, formatting, clippy, workspace build and many successful tests, then a 7,200-second timeout in `custodian_day_one`; 13 tests were still outstanding. It does not show completion of the full gate or establish why it hung (`gate-logs/C4-ci.log:7`, `gate-logs/C4-ci.log:3317`). A completed full-gate run or a documented diagnosis is still owed; this is not a confirmed C4 patch failure.
- **C4-diff-cov: unmeasured, base-state caveat.** The wrapper rejected the patch against `origin/main` before measuring coverage (`gate-logs/C4-diff-cov.log:10`). This differs from the compatible supplied target on which both test legs compiled. It establishes no coverage percentage and no patch applicability defect on the supplied base.
- **T4-batch-review / host-tikv: recorded passes.** The former reports three clean reviews; the latter records completed clippy runs for the TiKV crate and server feature selection. These are frozen-log conclusions, not independent reruns or live TiKV integration results (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`).
- **T4-contribution: N/A.** Publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This creates no human-clearance finding.
- **C5-mutants: pending.** The scanner is scheduled for the settled round; no current mutation result or log is supplied, so none is claimed (`check-gates.json:66`). The brief's individual mutation demonstrations were not independently reproduced here.

The symptom-guard check found no capability probe hiding an eager/load-time cause. Marker validity and the retirement-presence guard are explicit protocol conditions; the latter is re-evaluated every pass, with tests proving that unrelated expired-lease collection resumes when obligations disappear (`crates/custodian/src/gc.rs:521`, `crates/custodian/tests/retirement_routing.rs:1874`). The seeded DST follow-up remains settled under #660. For deployment follow-up, observe custodian reclamation in the existing Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns; those scheduled checks remain non-gating under `AGENTS.md:78` and `AGENTS.md:81`.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1085 (retirement routing for unlink / supersede)

**Verdict: I tried to refute the fix and could not.** The red→green evidence holds, the tests use the production path, and 12 of 13 targeted mutations were caught. What is left is two doc nits, one test gap that is not a defect, and a note on the CI gate that timed out.

## What I re-ran (scratch copy of `$PDCA_TARGET`, own cargo target dir)

- **Red→green.** `cargo test -p wyrd-custodian --test retirement_routing`: 21/21 green on the patched tree. The frozen red log (`gate-logs/C4-verify.log`) shows 16 tests red on the base. The other 5 pass there by design as controls: `a1_…`, `b1_…`, `e1_…`, `gt_with_no_marker_…`, `gt_a_marker_a_restore_invalidated_…`. The gate's wording "21 test(s) ran red" means 21 tests *ran* in the red leg, not 21 failed.
- **Production path, not a copy.** Deletes and overwrites go through `md::unlink`, `commit_chunk_map_superseding{,_leased}` and the production Complete (`crates/custodian/tests/retirement_routing.rs:822-912`). The marker is certified by running the real cleanup through `reconcile_step` (`:722-740`), never written by hand. Batches are recorded by a wrapper around `RedbMetadataStore` (`:345-447`).
- **Mutation probes, one at a time, against the new test file:**

  | Mutation | Result |
  |---|---|
  | GC hold removed (`gc.rs:521`) | killed: E2 ×2, E4 |
  | Hold made permanent (wait kept after the last obligation drains) | killed: E1, E2, E4 |
  | `retirement_held` never set (`gc.rs:798`) | killed: E2, E4 |
  | Gate ignores the fence generation (`retirement.rs:218`) | killed: both `gt_*` restore tests |
  | Missing marker treated as valid | killed: `gt_with_no_marker_*` |
  | Fence pin dropped (`retirement.rs:226-229`) | killed: `gt_a_restore_between_*`, plus 6 count tests |
  | Marker pin dropped (`retirement.rs:225`) | killed: 6 count tests |
  | Inline budget `<=` → `<` (`retirement.rs:470`) | killed: B3 |
  | Routed-batch budget check off (`retirement.rs:521`) | killed: B4 ×2 |
  | Per-row placement proof off (`retirement.rs:377`) | killed: L segmented |
  | Flat placement proof off (`retirement.rs:326`) | killed: L flat |
  | Complete's proof off (`complete.rs:1979`) | killed: S ×2, L ×2 |
  | GC hold narrowed to `retire:bytes:g:` (`gc.rs:1976`) | **survived** (see the last bullet below) |

- **The gating CI row (`C4-ci`, "unverifiable", 7200 s timeout).** The log stops inside `crates/server/tests/custodian_day_one.rs`, with 13 tests "running for over 60 seconds". On the patched tree that binary passes 15/15 in 0.19 s here. The whole `cargo test -p wyrd-server` run passes too (every suite green, including `s3_delete_objects`, `multipart_reaper*` and `last_modified_monotonic`). `xtask statics` and `cargo machete` are also clean. So the hang was the gate's environment, not this patch. I did not re-run the `conformance` step or the test crates after `wyrd-server` (testkit, traits, validate, xtask); the patch touches none of them.

## Attacks that failed (no finding)

- **The GC check races a removal** (`gc.rs:517-521`). A removal that commits after the reference-set read is still protected by that read. One that commits before it left its obligation visible to the later `retirement_owed` read. If its drain finished in between, its marks are visible to the window read that follows. Sound.
- **A restore lands between the gate read and the commit.** The fence pin makes the commit lose, and the test forces exactly that interleaving (`retirement_routing.rs:434-443`, `:1153-1203`).
- **Routing skips GC's post-certification wait** (`retirement.rs:191-194`). This is safe. While GC's gate is closed it holds every stamped mark past its grace (`gc.rs:768-769`). And the drain's marks are fresh anyway.
- **Production reach of `OverBudget` / `ValueOverCeiling`.** A single PUT is at most `MAX_MAP_CHUNKS` = 158 chunks (`crates/server/src/lib.rs:80-93`). So a routed batch has at most about 164 operations, and a flat obligation is far below `RETIRE_VALUE_CEILING`. No real PUT, overwrite or DELETE of a sound object is newly refused.
- **The stale-mark hazard on shared chunks** (a routed delete writes no fresh mark, so an older stamp on an aliased chunk would be judged instead). Not reachable: CopyObject is refused (`crates/gateway-s3/src/dispatch.rs:187-195`), so no two inodes name the same chunk.
- **A held obligation causing a hot loop.** No: `Partial` does not shorten the interval sleep (`crates/server/src/custodian.rs:728-746`).

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/gc.rs:814-819`: the soundness argument for the expired-lease arm still says "every in-tree writer of a mark that dereferences (unlink, supersede, repoint, evacuation) writes it in the SAME commit that dereferences the fragment". After this patch that is false for routed unlink and supersede: they write no mark at all, and the arm is safe for them only because of the new `retirement-owed` hold above it (`:789-800`). The new paragraph further down (`:824-828`) covers this, but the false sentence is still the premise of the argument. Reword it to name the obligation-routed removals as the exception the hold covers. (Comment only, no behaviour change.)
- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:92`: "every chunk's placement has exactly one server per fragment" overstates the proof. The code also accepts an **empty** placement, the identity fallback: `proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid` (`crates/core/src/metadata/chunk_map.rs:111-113`), and the patch's own module comment says "empty or exactly the fragment count" (`retirement.rs:34-35`). An operator reading the doc would expect a pre-placement (empty) object to be refused, and it is not. Add "or none, for an object written before placement was recorded".
- Note, no action required — `crates/custodian/src/gc.rs:1976`: narrowing the hold to `retire:bytes:g:` passes all 21 tests, so nothing pins the hold's coverage of session obligations (`retire:bytes:s:…`). The module doc (`gc.rs:46-57`) and the drop comment (`crates/custodian/src/orphan_identity.rs`, `drop_batch`) both claim the hold covers *any* `retire:bytes:` obligation. The code does the broader, safer thing, and the brief's (E) only demands generation obligations, so this is a coverage gap, not a defect. A one-case test with only a session obligation present would pin it if the builder iterates for other reasons.
- Note, no action required — `crates/core/src/multipart/complete.rs:1767-1773`: the refusal on a *later* round's `read_target`, after segment batches may have landed, goes through `end_publication` with `ReleaseFor::Fault`. That is the existing fence-and-release path, but no test drives it: (S) and (L) refuse only on the first read, before any segment batch. Reaching it needs the target to be replaced by a damaged object between rounds, which is contrived. Recorded, not raised.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the diff against the target source, including routing and final batch budgets, marker/fence preconditions, segmented-generation validation, Complete refusal handling, GC read ordering, and test assertions.

Validation uses the frozen gate evidence: all 21 retirement-routing tests pass with the patch; 16 fail with production changes reverted. The cleanup suite also passes (76 tests). Full CI remains unverified after its 7,200-second timeout; diff coverage was not measured because the patch did not apply to origin/main. These limitations are not additional code findings or an acceptance verdict.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, metadata/namespace, commit atomicity and lease/fence state (§14.1); boundaries: gateway → metadata/coordination and custodian → D-server deletion authority (§14.2).

- No security findings. The diff preserves atomic retirement and strengthens premature-GC protection: routed commits pin the marker and restore fence, require an absent obligation and enforce the final batch budget (`crates/core/src/metadata/retirement.rs:515`). Segmented retirement checks completeness and placement before removing the root (`crates/core/src/metadata/retirement.rs:366`). GC checks for outstanding retirement after reading references and before reading marks, then withholds unmarked expired-lease reclamation while retirement is owed (`crates/custodian/src/gc.rs:521`, `crates/custodian/src/gc.rs:793`). These preserve §14.5 **Torn write / half-commit observable** and **Premature GC** mitigations.
- The §14.6–§14.7 abuse-case assertions remain meaningful: restore races must leave metadata unchanged (`crates/custodian/tests/retirement_routing.rs:1153`), and retired fragments must survive before marking and throughout grace, including with expired leases and a held drain (`crates/custodian/tests/retirement_routing.rs:1851`, `crates/custodian/tests/retirement_routing.rs:1932`). Seeded coverage of the new route is explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:48`), not raised again here.

Reading-only review. Frozen C4-verify evidence reports 21 passing tests with the fix and 16 failures without it. Full CI timed out; diff coverage was not measured because the patch did not apply to origin/main. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Resolve the incomplete full-gate evidence — the independent focused rerun is 21/21 green, but full CI timed out and diff coverage was never measured against a compatible base; neither log establishes a patch defect; `reviewer-green.log:29`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-diff-cov.log:10`.
- [ ] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — the brief records historical checks, but this snapshot exposes only one synthetic base commit and no remote, so their completeness cannot be independently established; `brief.md:230`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:16`.
- [ ] Validation — fitness-to-purpose — Accept the demonstrated deletion, overwrite and reader-grace behavior for the intended deployment — the in-process lifecycle is exercised, while deployment fitness remains the owner's decision; `crates/custodian/tests/retirement_routing.rs:1037`, `docs/design/architecture/06-runtime-view.md:92`.
- [ ] `crates/custodian/src/gc.rs:814-819`: the soundness argument for the expired-lease arm still says "every in-tree writer of a mark that dereferences (unlink, supersede, repoint, evacuation) writes it in the SAME commit that dereferences the fragment". After this patch that is false for routed unlink and supersede: they write no mark at all, and the arm is safe for them only because of the new `retirement-owed` hold above it (`:789-800`). The new paragraph further down (`:824-828`) covers this, but the false sentence is still the premise of the argument. Reword it to name the obligation-routed removals as the exception the hold covers. (Comment only, no behaviour change.)
- [ ] `docs/design/architecture/06-runtime-view.md:92`: "every chunk's placement has exactly one server per fragment" overstates the proof. The code also accepts an **empty** placement, the identity fallback: `proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid` (`crates/core/src/metadata/chunk_map.rs:111-113`), and the patch's own module comment says "empty or exactly the fragment count" (`retirement.rs:34-35`). An operator reading the doc would expect a pre-placement (empty) object to be refused, and it is not. Add "or none, for an object written before placement was recorded".
- [ ] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — C4 Verification (red→green) — Resolve the incomplete full-gate evidence — the independent focused rerun is 21/21 green, but full CI timed out and diff coverage was never measured against a compatible base; neither log establishes a patch defect; `reviewer-green.log:29`, `gate-logs/C4-ci.log:7`, `gate-logs/C4-diff-cov.log:10`.; T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art check — the brief records historical checks, but this snapshot exposes only one synthetic base commit and no remote, so their completeness cannot be independently established; `brief.md:230`, `reviewer-prior-art.log:1`, `reviewer-prior-art.log:16`.; `crates/custodian/src/gc.rs:814-819`: the soundness argument for the expired-lease arm still says "every in-tree writer of a mark that dereferences (unlink, supersede, repoint, evacuation) writes it in the SAME commit that dereferences the fragment". After this patch that is false for routed unlink and supersede: they write no mark at all, and the arm is safe for them only because of the new `retirement-owed` hold above it (`:789-800`). The new paragraph further down (`:824-828`) covers this, but the false sentence is still the premise of the argument. Reword it to name the obligation-routed removals as the exception the hold covers. (Comment only, no behaviour change.); `docs/design/architecture/06-runtime-view.md:92`: "every chunk's placement has exactly one server per fragment" overstates the proof. The code also accepts an **empty** placement, the identity fallback: `proven_placements` → `ChunkRef::checked_fragments` → `placement_is_valid` (`crates/core/src/metadata/chunk_map.rs:111-113`), and the patch's own module comment says "empty or exactly the fragment count" (`retirement.rs:34-35`). An operator reading the doc would expect a pre-placement (empty) object to be refused, and it is not. Add "or none, for an object written before placement was recorded".. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
