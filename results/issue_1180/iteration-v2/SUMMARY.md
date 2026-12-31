# Result — issue 1180 / sound-flat-map-always-removable

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: some sound objects can be published and then never deleted or overwritten. A flat object
  (its whole chunk list in one record) too large to be retired inside one batch gets one *retirement
  obligation*, a record that tells the custodian which fragments to reclaim. That record must stay within
  `RETIRE_VALUE_CEILING` (99,931 bytes), while the object's own record may be 100,000. In between,
  `generation_obligation` refuses (`crates/core/src/metadata/retirement.rs:412-428`), and delete and both
  overwrites fail with "the object needs repair before it can be removed" (`:171`). There is nothing to
  repair. Reproduced on 2026-12-26 (issue comment): a record of 99,977 bytes was published on redb and its
  delete was then refused.
  Multipart Complete has the opposite fault, found at Plan by reading. When it replaces such an object it
  installs the obligation with no size check (`crates/core/src/multipart/complete.rs:2001-2011`). Being
  over 99,931 bytes only means that the room for the drain's position (at most 69 bytes) is not
  guaranteed. The obligation gets stuck when the record **with that position written in** passes 100,000
  bytes (`crates/custodian/src/retirement.rs:1163-1178`). The shortest position takes 46 bytes, so any
  obligation over 99,954 bytes that needs more than one step is stuck at its first one. The drain then
  holds it as `value-past-ceiling` for good, and the old fragments are never reclaimed.
- Success criterion: every sound flat object the store can hold can be deleted, overwritten and
  replaced by a Complete under a valid orphan-identity marker, and its fragments are then reclaimed. A
  new test, `crates/custodian/tests/over_ceiling_flat_retirement.rs`, works through the production
  writers and `reconcile_step`, with the marker made valid by running the production cleanup:
  (a) for a flat RS(6,3) object whose record fits 100,000 bytes and whose obligation would be over
  99,931, `unlink`, the unleased overwrite and the leased overwrite each commit. One millisecond before
  the grace ends every old fragment is still there; after it every one is gone, and no `retire:` or
  `orphan:` record is left;
  (b) a multipart Complete over such an object publishes, the old fragments go the same way, and no
  obligation is ever held. The object here is one whose obligation would be over 99,954 bytes (the 793
  chunks of the repro give 99,967), so that the base really gets stuck on it;
  (c) a record of exactly 100,000 bytes behaves as in (a), and one whose obligation is exactly 99,931
  bytes still takes the obligation route;
  (d) damaged objects (a wrong-length placement, a missing segment) are still refused. `unlink` and the
  two overwrites write nothing. A Complete does what it does today: the prior object's inode, dirent and
  segments are unchanged, nothing is published, no obligation is added, and its fence is released, which
  moves the session's epoch by two (`crates/custodian/tests/retirement_routing.rs:1846-1885`);
  (e) every other publication past the operation budget is still refused with `BatchOverOps`, and every
  one past the byte budget with `BatchOverBytes`.
  No refusal tells the operator to repair a sound object. `cargo xtask ci` is green.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: retiring a sound flat generation whose obligation would not fit, for every operation that
  removes one (the three in `metadata/retirement.rs` and Complete's supersede).
  **Decided at Plan:** objects already stored must become removable, so tightening what may be published
  is not enough by itself. It is acceptable that such a removal sends one batch past the 500-operation
  budget (about 6,800 operations for 757 chunks): the same removal already does so whenever no marker is
  valid (`retirement.rs:327-329`). A route that stays within the budget is better, and is the first choice
  for all four operations. That precedent covers `unlink` and the two overwrites only. Complete sends its
  flip through the shared committer, which cuts every budget to `MAX_BATCH_OPS`
  (`crates/core/src/staged_publication.rs:604-609`) and refuses a flip past it (`:1076-1082`), so adding
  the marks to the flip and nothing else makes Complete refuse. If no route within the budget is found, an
  exception in that committer is in scope, for one case only: the orphan marks of a sound flat prior whose
  obligation would not fit. The byte budget still holds for it, and (e) pins the rest.
  **What the large batch costs:** proposal 0016 (`:634-645`) says a batch of about 1,000 marks can pass
  the 5-second limit of FoundationDB and TiKV, and then fails every time. A pass on in-memory redb proves
  nothing about that. If Do takes the large batch anywhere, the comment there and `build-notes.md` say it.
  Correct with the fix: the comments at `crates/core/src/metadata/inode.rs:221-226`,
  `crates/core/src/metadata.rs:706-708` and `crates/core/src/multipart/retire.rs:672-678` (the claim
  that the other installers' values are "at most half" of the ceiling), and the retirement paragraph of
  `06-runtime-view.md`. / out of scope: `Unretirable::OverBudget`, a sound refusal with its own words;
  segmented maps, whose obligation is a few fixed fields; obligations that an earlier build installed
  over the ceiling and that are held today; the cursor's format.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (12 test(s) ran, 7 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.8% — 69 of 72 instrumentable changed lines executed (floor 80%); 72 of 401 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 17.51s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1180 fix makes oversized flat generations retire within the batch budget and passes independent red→green verification; legacy replacement scope and prior-art confirmation remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | NEEDS-HUMAN | Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix reproduces seven failures, including Complete's 100,023-byte advanced value being held; five controls pass (`reviewer-red.log:198`; `reviewer-red.log:210`). |
| C3 Change | PASS | The previously stored generation can be removed without an operation-budget exception, while its entire reclamation obligation lands atomically with the removal (`target/crates/core/src/metadata/retirement.rs:410`; `target/crates/core/src/multipart/complete.rs:1950`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 12/12 regression passes; another 113 core unit tests, 25 routing tests, formatting, documentation lint and Clippy pass independently (`reviewer-green.log:20`; `reviewer-regressions.log:217`; `reviewer-regressions.log:250`; `reviewer-regressions.log:420`; `reviewer-static.log:1`). |
| C5 Causal adequacy | PASS | The store-envelope mismatch is removed at obligation construction for all four removal paths, with every chunk retained in readable records; this transforms the cause rather than adding a capability probe (`target/crates/core/src/metadata/retirement.rs:435`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1038`). |
| T1 Structure | PASS | Retirement and publication share the existing segment encoder and drain semantics without introducing a backend dependency or a second record format (`target/crates/core/src/staged_publication.rs:700`; `target/crates/core/src/metadata/retirement.rs:462`). |
| T2 Shape | PASS | The sole added integration-test file uses existing production entry points; living architecture documentation describes the new retirement representation and bounded cost (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:6`; `target/docs/design/architecture/06-runtime-view.md:98`). |
| T3 Runtime | PASS | The measured removals remain within 500 operations and 5,000,000 bytes; the worst stored legacy representation costs at most twenty segment records, so the former large-batch exception is gone (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1034`; `target/crates/core/src/metadata/retirement/tests.rs:153`; `reviewer-regressions.log:208`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path search of merged and closed/rejected work—the brief records its conclusion, but this artifact-only snapshot has one synthetic commit, no remote and no search transcript to independently settle it (`brief.md:88`; `reviewer-history.log:1`). |
| T5 Judgment | PASS | The previous repeated-reference and legacy-expansion defects are addressed with bounded records and regression coverage; the explicit seeded-DST deferral remains settled under #660 (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1349`; `target/crates/core/src/metadata/retirement/tests.rs:153`; `target/crates/core/src/metadata/retirement.rs:59`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational scope of this repair—new oversized retirements drain with grace preserved, while obligations already stuck from earlier builds remain explicitly excluded (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:805`; `brief.md:74`). |

**The reproduced retirement defect is fixed.** The independent red run retained the new integration test while `git stash` restored production to the pre-fix tree. Its seven failures match the frozen evidence: the three ordinary removals refuse the oversized obligation, Complete publishes but its first drain step is held at 100,023 bytes, and the wide, repeated-reference and legacy cases fail. After `git stash pop`, all twelve tests pass. They exercise the production marker cleanup, actual redb commits, production removal paths, `reconcile_step`, grace boundaries, preservation of replacement fragments, and empty retirement/orphan/segment ledgers at completion. The exact-ceiling, damaged-placement, missing-segment and unrelated batch-budget cases also pass (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:896`, `:1013`, `:1097`, `:1112`, `:1240`).

Independent commands, run in `target` with build and temporary output confined to this review directory:

```text
cargo test --offline -p wyrd-custodian --test over_ceiling_flat_retirement
cargo test --offline -p wyrd-core --lib
cargo test --offline -p wyrd-custodian --test retirement_routing
cargo clippy --offline -p wyrd-core -p wyrd-custodian --all-targets -- -D warnings
cargo fmt --all -- --check
python3 docs/publishing/tools/lint_docs.py
git diff --check
```

**Legacy replacement needs a scope decision, not a regression accusation.** A separate scratch harness against the applied patch reproduced `Ok(Conflict)` for both overwrites and `Ok(Refused(OperationAborted))` for Complete over the near-ceiling legacy fixture; the original inode remained byte-identical and no generation obligation was installed (`reviewer-legacy.log:14`). A second probe on the stashed pre-fix tree reproduced the same three outcomes for a legacy record smaller than 200 bytes (`reviewer-legacy-base.log:8`). This establishes an existing serialization/CAS limitation independent of the retirement ceiling: omitted placement decodes to an empty vector, while replacement preconditions re-encode the prior (`target/crates/core/src/metadata/chunk_map.rs:45`; `target/crates/core/src/staged_publication.rs:1080`). The new test explicitly limits the legacy case to unlink. Sign-off must narrow the universal wording and record a separate tracked disposition, or re-enter Plan if legacy replacements belong in #1180; this review requests no unrelated in-PR repair.

**The supplied gate evidence supports its recorded results within its stated limits.** Instance-scoped gate wrappers were adjudicated from their frozen logs; their absence from this target is not a defect. The full workspace CI, coverage calculation, batched review and TiKV feature check below were not independently repeated as whole gates.

| Evidence | Verdict | Basis |
|----------|---------|-------|
| C4-ci | PASS | Captured formatting, lint, build, tests, dependency checks, guards and DST complete successfully; the full run ends with “all checks passed” (`gate-logs/C4-ci.log:6735`). |
| C4-verify | PASS | Its 7-red/12-green account is independently reproduced (`gate-logs/C4-verify.log:14`; `gate-logs/C4-verify.log:78`; `reviewer-green.log:20`). |
| C4-diff-cov | PASS | Recorded coverage is 69/72 instrumentable changed lines, 95.8%; 329 other changed lines are unscored, so this is not 95.8% of the entire diff (`gate-logs/C4-diff-cov.log:1147`; `gate-logs/C4-diff-cov.log:1163`). |
| T4-batch-review | PASS | All three recorded passes report no findings; the combined result has zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The log shows successful compilation/Clippy for TiKV and server selection features; it does not demonstrate live TiKV transaction latency (`gate-logs/host-tikv.log:2`; `gate-logs/host-tikv.log:213`). |

The mutation row is explicitly pending for the settled round and carries no log; no mutation result is credited here. It is not the contribution gate's publish-time `deferred` result. The target's rubric treats mutation testing as non-gating (`target/AGENTS.md:72`). The brief declares no external dependencies, and this iteration does not use the former oversized-batch workaround; redb execution is real, while distributed-backend timing is not claimed. No `INTEGRATION.md` was supplied or found in the target, so no additional human-only rules were inferred (`reviewer-history.log:18`).

All source citations ground on the supplied target. Both stashes were restored, the added integration test remains intact, and `git apply --reverse --check ../patch.diff` succeeds against the final target; there is no target-state caveat. Prior-art inspection was limited to the affected paths in that target, without consulting other checkouts or builder notes. No implementation-fixable concern is raised in this review.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1180 (advisory)

**Verdict: I tried to refute the fix and could not.** The removal behaviour held under every attack
below. What is left is one untested error path and stale docs, both small.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/complete.rs:2018-2020`: **the new refusal path in
  Complete has no test, and a mutant survives in it.** `superseded` now sorts refusals two ways: an
  unsupported scheme becomes `Stop::Record`, everything else `Stop::Unretirable`. I deleted the
  `Unretirable::Obligation(fault) => Stop::Record(fault)` arm (`:2019`) with a narrow `cargo mutants` run,
  and the `wyrd-core` tests still passed. That run did not include the custodian tests, but
  `gate-logs/C4-diff-cov.log` lists exactly these three lines as MISS across all 885 tests it ran.
  Two cases to add, each checking the `Stop` variant, that nothing is published, and that the fence is
  released:
  (1) a Complete over a flat prior naming a chunk of a scheme the coder does not support (for example
  RS(0,3) with a 3-entry placement, which passes the placement proof), expecting `Stop::Record`;
  (2) a Complete over a flat prior past the ceiling that holds a run of zero-byte chunks, expecting
  `Stop::Unretirable` with `ChunkList`. Case 2 is new behaviour: before the patch Complete published
  over such a prior. The `ChunkList` refusal is tested only on the helper with operation `"unlink"`
  (`crates/core/src/metadata/retirement/tests.rs`,
  `a_long_list_of_chunks_of_no_bytes_is_refused_as_damage`).

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:270`: **the living doc still
  states the old rule** (rubric: docs currency). It says a superseded generation is owed "by the chunk
  list a flat root carried, or by the segment group a segmented one named — the two shapes a published
  map has, never both". A flat generation can now be owed by a segment group its root never named. The
  patch corrected `:278` and `06-runtime-view.md`, but not this sentence. Two comments have the same
  problem:
  - `crates/core/src/multipart/retire.rs:277-282` still calls `RetiredMap` "the committed map this
    obligation mirrors", which contradicts the paragraph the patch adds on `Segmented` just below it.
  - `crates/core/src/metadata/retirement.rs:478` says an inode id is issued again "only once no obligation
    of it is left". `crates/core/src/inode_alloc.rs:67-74` documents the exception (#1249). The group name
    is still safe there, because the obligation's `require_absent` makes the second removal lose. The
    comment should rest on that, not on the allocator.

## Attempted and not refuted

- **Red→green evidence: reproduced independently** in a scratch copy. With the production code reverted,
  7 of 12 tests fail; with the fix, 12 of 12 pass. The base failure for Complete is the one the brief
  demands: `value-past-ceiling: the advanced value is 100023 bytes, past 100000`. The test drives the
  production writers and `reconcile_step`, and the marker comes from the real cleanup.
- **Round 1's rejected points are resolved.** No removal now sends a batch over budget, and the shared
  committer has no exemption. The largest batch I could build was 48 operations and about 248 KB, so the
  earlier worry about FoundationDB/TiKV timing out on thousands of marks no longer applies to this route.
  I did not run it on those backends; `host-tikv` only compiles.
- **Inputs the patch's tests skip**, run end to end through the drain and GC, all clean with no holds:
  - `EcScheme::None` maps filled to the ceiling: 1,817 distinct chunks, for all four removals;
  - one chunk named 2,039 times, for all four removals;
  - the same shapes stored without `placement` (2,562 and 3,028 references), for unlink. The last writes
    20 records, which matches the "at most twenty" claim (`crates/core/src/metadata/retirement.rs:27`);
  - a Complete with no valid marker and stale legacy marks already on the old positions.
- **Group-name collision** (`crates/core/src/metadata/retirement.rs:482`): could not produce one. Create
  opens a session at epoch 0 and the Complete fence moves it to `E+1` before any segment is written
  (`crates/core/src/multipart/session.rs`, `complete_fence`), so no upload writes under epoch 0.
- **A single chunk too wide for a segment record:** not reachable. The widest reference, RS(255,255) with
  20-digit server ids, is about 11 KB against a 50,000-byte budget.
- **Mutation check on the new retirement functions** (`owed_generation`, `retired_group`, `installed`,
  `install`): 12 mutants, 8 caught, 4 unviable, none missed. The full `C5-mutants` sweep is still pending.

## Noted, not raised against this diff

- A record stored without the `placement` field can be deleted but never overwritten or replaced by a
  Complete, **at any length**. With a 3-chunk record, the unleased overwrite answers `Conflict` and
  Complete answers `OperationAborted`, and both are the same on the base. The cause is the older
  `require(key, encode(prior))` comparison (`crates/core/src/metadata/ops.rs:329`, `:660`;
  `crates/core/src/staged_publication.rs:1080`), which this patch does not touch. The new test says so
  openly. It does mean the brief's "every sound flat object the store can hold" is not literally met for
  such records, so it may deserve its own issue.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/metadata/retirement.rs:483`: **P2 — Distinguish retirement incarnations when an inode ID is reused.** Deriving the group solely from `(inode, version)` makes different oversized flat objects retired under the same pair produce byte-identical initial obligations. Inode reuse after a counter reset is supported (`crates/core/src/inode_alloc.rs:43`), and gateway/custodian drains can overlap (`crates/custodian/src/retirement.rs:90`). A stale drain can retain the first obligation's initial value, observe its segment range empty after another drain finishes, and prepare to delete the obligation. If the ID is then reused and the replacement retired before that commit, the stale drain's byte comparison succeeds against the replacement obligation (`crates/custodian/src/retirement.rs:1027`), deleting its only retirement evidence while leaving its segments and unmarked fragments behind. Waiting until the previous obligation disappears does not exclude a drain already in flight. Give the obligation/group an incarnation identity that cannot repeat across different objects, and cover stale-drain rejection across ID reuse. This is a static source finding, not runtime-reproduced.

No additional reuse, simplification, or efficiency findings. Validation evidence was read from the frozen gate logs; no builds or tests were rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and commit point, lease/fencing state. Boundaries: publication into the metadata authority; the custodian's GC authority over D servers (§14.1–14.2).

- **No findings; no weakened defence identified.** The retirement obligation and its segment records are installed together under absence preconditions (`crates/core/src/metadata/retirement.rs:410`), including in multipart Complete's flip (`crates/core/src/multipart/complete.rs:1950`). Marker/restore-fence pins and whole-batch operation/byte limits remain enforced (`crates/core/src/metadata/retirement.rs:577`); the shared publication limits remain intact (`crates/core/src/staged_publication.rs:1083`). This preserves **§14.5 Torn write / half-commit observable**, **Premature GC**, and **Write-path DoS / resource exhaustion**. No new dependency, unsafe code, credential exposure, or external trust boundary was introduced.
- **Relevant abuse-case assertions remain present.** The new tests check every old fragment before grace expires and after reclamation, plus preservation of published fragments (`crates/custodian/tests/over_ceiling_flat_retirement.rs:808`), refusal without publication for damaged metadata (`:1112`), and rejection beyond either batch budget (`:1240`). The existing restore-race test still asserts that the routed commit loses (`crates/custodian/tests/retirement_routing.rs:1265`). These support **§14.6–14.7**, particularly premature GC and atomicity. Seeded routed-removal coverage remains explicitly deferred to #660 (`crates/core/src/metadata/retirement.rs:59`), as the brief permits.

Read-only review against the target threat model, SECURITY.md and applicable ADRs. Frozen `C4-ci` evidence reports all checks passed; `C4-verify` reports 12 tests passing with the fix and seven failing without it. No build or test was run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | Naming the retirement segment group only by \(inode, version, epoch 0\) makes obligations for different objects byte-identical when an inode id is reused, so a stale in-flight drain could delete a replacement's obligation and strand its segments and fragments. | crates/core/src/metadata/retirement.rs:483 | advisory code review |
| IMPL | P2 | Complete's new refusal sorting in \`superseded\` \(\`Stop::Record\` vs \`Stop::Unretirable\`\) has no test, and a mutant deleting the Obligation→Record arm survives. | crates/core/src/multipart/complete.rs:2018-2020 | advisory adversarial review |
| HUMAN | P2 | Legacy flat records stored without \`placement\` can be deleted but still cannot be overwritten \(Conflict\) or replaced by Complete \(OperationAborted\), so the criterion's "every sound flat object" is not literally met for them. | target/crates/custodian/tests/over\_ceiling\_flat\_retirement.rs:1358 | reviewer \(C1 Spec\); also adversarial advisory and build-notes |
| IMPL | P3 | The living doc and two comments still state the old rule: 05-building-block-view.md:270 says a flat generation is owed only by its chunk list, retire.rs:277-282 calls RetiredMap a mirror of the committed map, and retirement.rs:478 rests group-name safety on the allocator. | docs/design/architecture/05-building-block-view.md:270 | advisory adversarial review |
| HUMAN | P3 | The prior-art search of merged and closed/rejected work on the affected paths cannot be independently confirmed from this artifact-only snapshot. | brief.md:88 | reviewer \(T4 Contribution\) |

Proposed follow-up issues (IMPL P3):

* Update 05-building-block-view and retirement comments for segmented obligations of flat generations

Notes: Gates are green, and the reviewer and adversary both independently reproduced 7-red/12-green, including the required base hold for Complete \(advanced value 100,023 bytes\). No removal batch exceeds budget and there is no committer exception, so the earlier FoundationDB/TiKV timeout concern no longer applies. The criterion is met except for the pre-existing legacy-no-placement overwrite/Complete limitation, which is a scope call for the human. The three older \[human\] rows in §6 come from the Plan review \(RED size condition, 'nothing written' for Complete, the shared-committer budget exception\). The brief records all three as accepted and revised, and the patch takes the within-budget route, so they appear resolved and can be ticked rather than treated as open. The inode-reuse race is a static finding, not reproduced at runtime, and the adversary disputed group-name collision on different grounds \(require\_absent\), so the human should weigh it before rebuilding. C5 mutants is still pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C1 Spec — Decide whether “every sound flat object” includes legacy records without `placement`—their deletion now works, but both overwrites still conflict and Complete refuses; this pre-existing limitation needs an explicit scope disposition (`brief.md:18`; `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:1358`; `reviewer-legacy.log:14`).
- [ ] T4 Contribution — Confirm the affected-path search of merged and closed/rejected work—the brief records its conclusion, but this artifact-only snapshot has one synthetic commit, no remote and no search transcript to independently settle it (`brief.md:88`; `reviewer-history.log:1`).
- [ ] Validation — fitness-to-purpose — Accept the operational scope of this repair—new oversized retirements drain with grace preserved, while obligations already stuck from earlier builds remain explicitly excluded (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:805`; `brief.md:74`).
- [ ] `crates/core/src/multipart/complete.rs:2018-2020`: **the new refusal path in Complete has no test, and a mutant survives in it.** `superseded` now sorts refusals two ways: an unsupported scheme becomes `Stop::Record`, everything else `Stop::Unretirable`. I deleted the `Unretirable::Obligation(fault) => Stop::Record(fault)` arm (`:2019`) with a narrow `cargo mutants` run, and the `wyrd-core` tests still passed. That run did not include the custodian tests, but `gate-logs/C4-diff-cov.log` lists exactly these three lines as MISS across all 885 tests it ran. Two cases to add, each checking the `Stop` variant, that nothing is published, and that the fence is released: (1) a Complete over a flat prior naming a chunk of a scheme the coder does not support (for example RS(0,3) with a 3-entry placement, which passes the placement proof), expecting `Stop::Record`; (2) a Complete over a flat prior past the ceiling that holds a run of zero-byte chunks, expecting `Stop::Unretirable` with `ChunkList`. Case 2 is new behaviour: before the patch Complete published over such a prior. The `ChunkList` refusal is tested only on the helper with operation `"unlink"` (`crates/core/src/metadata/retirement/tests.rs`, `a_long_list_of_chunks_of_no_bytes_is_refused_as_damage`).
- [ ] `docs/design/architecture/05-building-block-view.md:270`: **the living doc still states the old rule** (rubric: docs currency). It says a superseded generation is owed "by the chunk list a flat root carried, or by the segment group a segmented one named — the two shapes a published map has, never both". A flat generation can now be owed by a segment group its root never named. The patch corrected `:278` and `06-runtime-view.md`, but not this sentence. Two comments have the same problem:
- [ ] `crates/core/src/metadata/retirement.rs:483`: **P2 — Distinguish retirement incarnations when an inode ID is reused.** Deriving the group solely from `(inode, version)` makes different oversized flat objects retired under the same pair produce byte-identical initial obligations. Inode reuse after a counter reset is supported (`crates/core/src/inode_alloc.rs:43`), and gateway/custodian drains can overlap (`crates/custodian/src/retirement.rs:90`). A stale drain can retain the first obligation's initial value, observe its segment range empty after another drain finishes, and prepare to delete the obligation. If the ID is then reused and the replacement retired before that commit, the stale drain's byte comparison succeeds against the replacement obligation (`crates/custodian/src/retirement.rs:1027`), deleting its only retirement evidence while leaving its segments and unmarked fragments behind. Waiting until the previous obligation disappears does not exclude a drain already in flight. Give the obligation/group an incarnation identity that cannot repeat across different objects, and cover stale-drain rejection across ID reuse. This is a static source finding, not runtime-reproduced.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The Complete regression's size condition does not establish its promised RED.** `brief.md:13-16` says an over-ceiling obligation can never advance, and `brief.md:21-33` specifies only an obligation over 99,931 bytes, then permits merely recording that case (b) was not red. The drain actually holds when the **encoded advanced value exceeds 100,000**, not when the initial value exceeds 99,931 (`crates/custodian/src/retirement.rs:1163-1178`). The 69-byte reservation is the widest possible cursor; ordinary cursors are shorter (`crates/core/src/multipart/retire.rs:599-603,656-666`). For example, the encoded cursor suffix for generation entry 792/item 8 is 57 bytes, so a 99,932-byte obligation still fits with it. Revise the defect to distinguish violating the reservation from actually becoming stuck, and require case (b)'s fixture to demonstrate an advanced value over 100,000 and the corresponding hold on the base. A note that it was not red does not validate the added defect claim.
- [ ] **“Damaged objects … refused with nothing written” incorrectly includes Complete.** `brief.md:29` gives this blanket criterion after covering all four removals. Complete acquires its fence before checking the target (`crates/core/src/multipart/complete.rs:1565-1567,1596-1598`), and refusal writes the session back when releasing that fence (`:1333-1346`). The existing regression explicitly expects the session epoch to advance by two while the prior object remains unchanged (`crates/custodian/tests/retirement_routing.rs:1842-1846,1873-1883`). Split the criterion: zero writes for unlink and the two metadata overwrites; for Complete, unchanged prior inode/dirent/segments, no publication or generation obligation, and a released fence. Otherwise satisfying the criterion entails an unrelated change to the Complete protocol.
- [ ] **The permitted oversized fallback hides a change to the shared publication budget.** `brief.md:45-50` includes Complete and accepts roughly 6,800 operations because the no-marker path already sends them. That precedent is only the direct metadata path (`crates/core/src/metadata/retirement.rs:325-333`). Complete calls `staged_publication::publish_stamped` (`crates/core/src/multipart/complete.rs:1677-1681`), whose preparation clamps the operation budget to `MAX_BATCH_OPS` (`crates/core/src/staged_publication.rs:604-609`) and whose flip rejects an oversized contribution with `BatchOverOps` (`:1067-1082`). Simply adding inline marks therefore still refuses Complete. Revise the scope to select a bounded retirement route, or explicitly include and constrain an exception in this shared committer with regression coverage preserving its other budget checks. The existing no-marker fallback is also not a liveness justification: the cited proposal explains that oversized operation counts can time out indefinitely (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:630-648`), which an in-memory redb success does not resolve.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path search of merged and closed/rejected work—the brief records its conclusion, but this artifact-only snapshot has one synthetic commit, no remote and no search transcript to independently settle it (`brief.md:88`; `reviewer-history.log:1`).; `crates/core/src/multipart/complete.rs:2018-2020`: **the new refusal path in Complete has no test, and a mutant survives in it.** `superseded` now sorts refusals two ways: an unsupported scheme becomes `Stop::Record`, everything else `Stop::Unretirable`. I deleted the `Unretirable::Obligation(fault) => Stop::Record(fault)` arm (`:2019`) with a narrow `cargo mutants` run, and the `wyrd-core` tests still passed. That run did not include the custodian tests, but `gate-logs/C4-diff-cov.log` lists exactly these three lines as MISS across all 885 tests it ran. Two cases to add, each checking the `Stop` variant, that nothing is published, and that the fence is released: (1) a Complete over a flat prior naming a chunk of a scheme the coder does not support (for example RS(0,3) with a 3-entry placement, which passes the placement proof), expecting `Stop::Record`; (2) a Complete over a flat prior past the ceiling that holds a run of zero-byte chunks, expecting `Stop::Unretirable` with `ChunkList`. Case 2 is new behaviour: before the patch Complete published over such a prior. The `ChunkList` refusal is tested only on the helper with operation `"unlink"` (`crates/core/src/metadata/retirement/tests.rs`, `a_long_list_of_chunks_of_no_bytes_is_refused_as_damage`).; `docs/design/architecture/05-building-block-view.md:270`: **the living doc still states the old rule** (rubric: docs currency). It says a superseded generation is owed "by the chunk list a flat root carried, or by the segment group a segmented one named — the two shapes a published map has, never both". A flat generation can now be owed by a segment group its root never named. The patch corrected `:278` and `06-runtime-view.md`, but not this sentence. Two comments have the same problem:; `crates/core/src/metadata/retirement.rs:483`: **P2 — Distinguish retirement incarnations when an inode ID is reused.** Deriving the group solely from `(inode, version)` makes different oversized flat objects retired under the same pair produce byte-identical initial obligations. Inode reuse after a counter reset is supported (`crates/core/src/inode_alloc.rs:43`), and gateway/custodian drains can overlap (`crates/custodian/src/retirement.rs:90`). A stale drain can retain the first obligation's initial value, observe its segment range empty after another drain finishes, and prepare to delete the obligation. If the ID is then reused and the replacement retired before that commit, the stale drain's byte comparison succeeds against the replacement obligation (`crates/custodian/src/retirement.rs:1027`), deleting its only retirement evidence while leaving its segments and unmarked fragments behind. Waiting until the previous obligation disappears does not exclude a drain already in flight. Give the obligation/group an incarnation identity that cannot repeat across different objects, and cover stale-drain rejection across ID reuse. This is a static source finding, not runtime-reproduced.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
