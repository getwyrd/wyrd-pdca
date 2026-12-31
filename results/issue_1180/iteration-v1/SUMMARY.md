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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (13 test(s) ran, 8 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.7% — 84 of 86 instrumentable changed lines executed (floor 80%); 86 of 413 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.18s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1180, making every sound flat generation removable: the supplied red→green suite passes, but a Complete refusal and an incorrect legacy-size bound require builder follow-up.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Removability, reclamation after grace, corruption refusals, exact ceilings and the narrow budget exception have explicit acceptance criteria (`brief.md:20`, `brief.md:56`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes reproduced eight failures, including Complete's held 100,023-byte advanced obligation; five controls passed (`reviewer-red.log:204`, `reviewer-red.log:217`). |
| C3 Change | PASS | The four removal paths and shared committer exception are within the authorized scope; the patch adds exactly the prescribed integration-test file (`brief.md:66`, `patch.diff:969`). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all 13 supplied tests pass; frozen CI is green, while the independent full CI run encounters the copy’s missing advisory-db gitlink, a host caveat (`reviewer-green.log:21`, `gate-logs/C4-ci.log:6735`, `reviewer-ci.log:5355`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Resolve the reproduced refusal of a sound repeated-reference object—Complete still cannot replace it because its overflow marks collide (`target/crates/core/src/multipart/complete.rs:1961`, `reviewer-probes.log:145`). |
| T1 Structure | PASS | All four removals share one retirement constructor within core; the change preserves the existing clock ownership and trait boundaries (`target/crates/core/src/metadata/retirement.rs:421`, `target/crates/core/src/multipart/complete.rs:2021`). |
| T2 Shape | PASS | The change preserves the obligation format and explicit malformed-record refusals; the supplied boundary and corruption cases pass (`target/crates/custodian/tests/over_ceiling_flat_retirement.rs:973`, `target/crates/custodian/tests/over_ceiling_flat_retirement.rs:988`, `reviewer-green.log:8`). |
| T3 Runtime | NEEDS-HUMAN | Decide whether to retain the operation-budget exception after exercising its large batches on supported FoundationDB/TiKV deployments—the evidence exercises redb and compiler checks, leaving transaction completion unproved (`target/crates/core/src/metadata/retirement.rs:589`, `reviewer-probes.log:153`, `gate-logs/host-tikv.log:213`). |
| T4 Contribution | FAIL | The recorded review still has unresolved concerns, two independently substantiated here; disposition is required by the standing protocol (`gate-logs/T4-batch-review.log:13`, `target/AGENTS.md:221`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Correct the legacy-case coverage and universal two-chunk cost claim—an accepted 99,947-byte record spills 344 chunks, while the bound test only measures re-encoded records (`target/crates/core/src/metadata/retirement.rs:412`, `target/crates/core/src/metadata/retirement/tests.rs:158`, `reviewer-probes.log:151`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the corrected change satisfies removability across the supported stored formats and deployments—the reproduced Complete refusal and unexercised backend timing prevent universal sign-off (`brief.md:20`, `brief.md:69`). |

Source citations use the supplied `target/` copy; evidence citations use this review directory. This is an advisory judgment, not an acceptance gate.

1. **Complete still refuses a valid repeated-reference map.** An independently constructed, decoded 100,000-byte committed inode has an untrimmed obligation of 99,990 bytes. Its first two overflow references name the same fragment. `inline_marks` emits the same orphan key twice (`target/crates/core/src/metadata/retirement.rs:507`), and the publication contribution rejects it as `DuplicateMutation` (`target/crates/core/src/staged_publication.rs:895`). Running production Complete with a marker established by production cleanup returns that error for `orphan:0:0:0`, releases its fence, and publishes nothing (`reviewer-probes.log:144`). Flat-array decoding permits the references (`target/crates/core/src/metadata/chunk_map.rs:592`). The correction needs unique orphan mutations and a regression covering repeated overflow references.

2. **The two-chunk upper bound excludes supported legacy encodings.** Omitted `placement` fields decode to valid empty identity placements but re-encode as `"placement":[]` (`target/crates/core/src/metadata/chunk_map.rs:45`, `target/crates/core/src/metadata/chunk_map.rs:111`). The independently exercised 1,693-chunk RS(6,3) inode occupies 99,947 stored bytes, but re-encodes to 125,342 bytes and initially produces a 125,331-byte obligation. Production unlink commits 3,096 inline marks in a 3,104-operation, 271,207-byte batch (`reviewer-probes.log:151`). Thus the claimed maximum of 18 RS(6,3) marks is false (`target/crates/core/src/metadata/retirement.rs:55`). Add raw legacy-record coverage and correct the bound and cost descriptions. The brief permits an exceptional large batch; this measurement establishes its size, **not an observed backend timeout**. Retaining that exception belongs to T3's human decision.

Both probes live outside the target sources in `pdca-reviewer-1180-probes/`. Re-run them from this directory with:

```sh
CARGO_TARGET_DIR="$PWD/target/pdca-reviewer-1180-build" CARGO_NET_OFFLINE=true cargo test --manifest-path pdca-reviewer-1180-probes/Cargo.toml --test retirement_probes reviewer_ -- --nocapture
```

**Gate evidence and limits.** The independent pre-fix run kept the new test while stashing the tracked patch, then restored that patch before the green run. All changed Rust files and the new supplied test match the patch's blob hashes. `git diff --check` passes. The independent full `cargo xtask ci` run passes formatting, Clippy, build, docs, structural scanners, record conformance and the DST suite, but exits 1 with two check failures from the same missing gitlink (`reviewer-ci.log:6100`), so it cannot certify the full gate: this disposable copy omits the `.github/advisory-db` gitlink. `git ls-files --stage .github/advisory-db` returns no entry; the unchanged advisory-db test and dependency-wall preparation therefore fail (`reviewer-ci.log:5355`, `reviewer-ci.log:5373`, `target/xtask/tests/advisory_db.rs:65`). This is a host/target-state caveat for the human, not a patch defect. The frozen run includes all dependency-wall invocations and ends successfully (`gate-logs/C4-ci.log:5963`, `gate-logs/C4-ci.log:6735`); no replacement pin or shim was introduced.

- **C4-verify — PASS:** independently reproduced 5 passing/8 failing tests before the fix and 13 passing afterward. Complete's baseline hold is also captured in `gate-logs/C4-verify.log:55`.
- **C4-diff-cov — PASS on frozen evidence:** 84 of 86 instrumentable changed lines executed, 97.7%; 327 changed lines were unscored. The instance wrapper is not present here; no independent coverage percentage is claimed (`gate-logs/C4-diff-cov.log:1193`).
- **host-tikv — PASS on frozen compile evidence:** both TiKV feature selections finish Clippy. This does not exercise live transactions (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`).
- **T4-batch-review — FAIL on frozen evidence:** its three reported concerns are present at `gate-logs/T4-batch-review.log:13`. The repeated-key refusal and legacy expansion were independently reproduced. The wide-scheme timeout concern is retained as a runtime caveat, not claimed as a measured failure or a C4 defect.
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — N/A this round:** the input marks this check pending until the settled round; no mutation result is asserted (`check-gates.json:73`). Seeded DST remains the explicitly settled #660 deferral (`target/crates/core/src/metadata/retirement.rs:64`, `target/crates/core/src/multipart/complete.rs:863`).

**Prior art was checked by all 12 affected paths.** The GitHub main-history queries were complete within one page per path, and changed-file lists were inspected for all 31 closed, unmerged PRs. The merged routing predecessor is [938b4b3](https://github.com/getwyrd/wyrd/commit/938b4b3bac9ebb62a90d8dd62f020bfda4db6a78); the value-ceiling work is [2cd6246](https://github.com/getwyrd/wyrd/commit/2cd624616dd3f9bf0364eacbd0c44bb1f9e885b5). The sole rejected PR sharing affected paths, [#647](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571), was closed because the segmented-map change needed splitting, not because this ceiling remedy was rejected. Results and that disposition are saved in `reviewer-prior-art.json:1`. No unresolved prior-art decision was found.

**Target-state caveat:** `05-building-block-view.md` has different surrounding base content, placing the changed paragraph at `target/docs/design/architecture/05-building-block-view.md:258` rather than the patch's line 278. The changed paragraph is present, and all changed Rust blobs match. This documentation offset is not a patch defect. No `INTEGRATION.md` was supplied or found in the target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1180

The fix does what the brief asks for the records today's writers produce. Two of its claims are
false, and I ran a counterexample for each: "two chunks at most", and "no route within the budget".
All probes ran in a scratch copy of `$PDCA_TARGET`, appended to the patch's own test rig.

## Refuted

- NEEDS-HUMAN [impl] — **"One chunk is left out, two at most, for any root the store holds" is
  false** (`crates/core/src/metadata/retirement.rs:412`, and "9 marks, 18 at most" at `:56-57`).
  - **Why:** the proof assumes the obligation spells each chunk as the stored record does. A pre-M3
    record has no `placement` field (`crates/core/src/metadata/chunk_map.rs:44-46`), and the
    obligation re-encodes every chunk with `,"placement":[]`, 15 bytes more each. The patch's own
    `06-runtime-view.md:98` counts such an object as sound.
  - **Failing case:** I planted RS(6,3) records without `placement` and ran `unlink` under a valid
    marker.

    | Stored record | Chunk ids | Chunks | Left out | Marks | Batch operations |
    |---|---|---|---|---|---|
    | 99,981 bytes | 39 digits | 1,063 | 147 | 1,323 | 1,331 |
    | 99,977 bytes | 8 digits | 1,586 | 306 | 2,754 | 2,762 |

  - **Effect:** this is the default scheme, and the batch is past the ~1,000 marks at which the
    patch's own comment says FoundationDB and TiKV can time out every time. On those stores the
    object may still never be removable. The base refused these unlinks, so this is a gap in the fix
    and not a regression.
  - **Why the tests miss it:** `at_most_two_chunks_are_left_out_of_any_storable_root`
    (`crates/core/src/metadata/retirement/tests.rs:142`) sizes the root with `encode`, so it never
    measures a stored record shorter than its re-encoding.
  - **Also wrong for the same reason:** `crates/core/src/metadata/inode.rs:230`,
    `crates/core/src/metadata/ops.rs:140`, `:277` and `:505`,
    `crates/core/src/multipart/retire.rs:682`, and `06-runtime-view.md:98`, which limits the large
    batch to schemes of about 500 fragments.
  - This confirms the third T4 finding.

- NEEDS-HUMAN [impl] — **A route within 500 operations exists, so the budget exception is not
  justified.** The patch says the marks are ones "which no other batch can carry"
  (`crates/core/src/metadata/retirement.rs:56`), and its test says a 500-fragment chunk "leaves no
  route within 500 operations" (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1214`, also
  `:26`). The brief makes a route within the budget the first choice for all four operations, and
  allows the committer exception only if none is found.
  - **The route:** in the removing batch, write the flat prior's chunk list as three `seg:` rows
    under a fresh group. Then install the existing segmented `{generation}` obligation naming that
    group. The drain already walks those rows (`crates/custodian/src/retirement/marks.rs:1009`), and
    the state left behind is the one a deleted segmented object leaves.
  - **What I ran**, on the RS(250,250) object of case (f), whose whole obligation is 99,967 bytes:
    - As a delete batch: 12 operations and 200,509 bytes.
    - As a flip through `staged_publication::publish`: 13 operations, `Committed`.
    - Both then passed the patch's own `Rig::reclaimed`: no hold, every fragment there 1 ms before
      grace ends and gone after it, and no `retire:` or `orphan:` record left.
    - Both also pass with the production changes reverted, so neither the drain nor the committer
      needs a change.
  - **What it would remove:** the exception at `crates/core/src/staged_publication.rs:1093` and
    `:1106`, the uncounted marks in `install`, and the large batch of the first finding.
  - **Not settled by my probe:** where `unlink` and the overwrites get the group's nonce (I used a
    fixed one), and whether it needs a `seggrp:` reservation. If the builder rejects this route, the
    reason should replace the "no route" claims.

## Confirmed, low severity

- **A Complete over a prior that lists one short chunk twice is now refused**
  (`crates/core/src/multipart/complete.rs:1961`; second T4 finding).
  - **Failing case:** a 100,000-byte record of `EcScheme::None` chunks whose two shortest references
    are the same chunk. The flip fails with `the contribution mutates "orphan:0:5:0" twice`. The base
    publishes it, and so does the patch when the two ids differ.
  - **Reach:** I found no production writer that produces it. Two chunks are left out only when a
    reference is under 83 bytes, and minted ids are at least 2^127
    (`crates/core/src/metadata/ops.rs:815`), which makes the shortest one longer than that. Skipping
    a key already marked in `inline_marks` would close it.

## Attempted, could not refute

- **Red to green.** I reran it with the production files reverted and the test kept: the same 8 tests
  fail as in `gate-logs/C4-verify.log`, and all 13 pass with the patch. Case (b) really holds on the
  base ("the advanced value is 100023 bytes, past 100000"), as the brief required. The tests go
  through the production writers, Complete and `reconcile_step`, and name no symbol the patch adds.
- **The stamp on Complete's marks.** I looked for a stamp taken before a long segment phase, which
  would shorten the grace. The clock is read once, immediately before the flip, and it is the same
  wall clock that deletes stamp with.
- **The exception letting other work through.** Test (e) covers a flip carrying real extra entries
  beside one valid chunk's marks, the marks of a chunk the prior does not name, and the whole prior's
  marks. Each is still refused with `BatchOverOps`, and the byte budget still counts everything.
- **Evidence left out or given twice.** For all four removals the marks and the obligation together
  cover every old position exactly once, and the test asserts it on the batch sent.
- **Damaged priors.** Placements are proven before anything is built on all four paths, and case (d)
  covers a prior over the ceiling.

## Not checked

- `C5-mutants` is still pending in `check-gates.json`, and I ran no sweep of my own.
- Nothing here ran on FoundationDB or TiKV. The timeout is the patch's and proposal 0016's own
  claim, not something I measured.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/complete.rs:1961`: Deduplicate the overflow chunks' orphan keys before adding them to the flip. Flat maps permit repeated chunk references, and `owed_generation` removes entries independently. A canonical 100,000-byte committed inode at version 1 and inode ID `u64::MAX`, with two identical one-byte `EcScheme::None` references followed by RS(6,3) references, can have a 100,009-byte whole obligation; both identical references spill, leaving a 99,913-byte obligation. `inline_marks` then emits the same orphan key twice, so `check_contribution` rejects Complete with `DuplicateMutation` (`crates/core/src/staged_publication.rs:896`), preventing publication over this sound object. Deduplicate these marks and add a Complete regression with repeated spill references; the new fixture explicitly requires distinct chunk IDs (`crates/custodian/tests/over_ceiling_flat_retirement.rs:220`). The sizes were checked against the source's JSON representation; this agrees with the duplicate-mutation finding in the frozen T4 review log.

No additional reuse, simplification, or efficiency findings.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, the commit point, stored fragments and reclamation evidence; boundaries: gateway → metadata authority, and custodian → D-server deletion.

- NEEDS-HUMAN [impl] — **The spill exemption exceeds its stated bound for accepted legacy metadata.** `crates/core/src/metadata/retirement.rs:589` counts operations before adding every spilled chunk's marks. The claimed two-chunk maximum at `crates/core/src/metadata/retirement.rs:412` assumes the stored inode and retirement obligation encode chunk references identically. However, `crates/core/src/metadata/chunk_map.rs:45` accepts an omitted legacy `placement` field and serializes it back as an empty array. Consequently, a legal near-ceiling stored record can expand substantially when `owed_generation` serializes it, causing its loop at `crates/core/src/metadata/retirement.rs:441` to spill hundreds of chunks and exempt thousands of marks, even with an ordinary RS(6,3) scheme. DELETE preserves the original inode bytes in its precondition (`crates/core/src/metadata/ops.rs:193`), so this batch can reach the backend. TiKV awaits each mark's locking put sequentially (`crates/metadata-tikv/src/lib.rs:1456`): repeated removals can consume backend work and time out rather than encounter the former early refusal. This weakens the resource-exhaustion defence beyond the brief's acknowledged small spill exception (**§14.5 Write-path DoS / resource exhaustion; §14.4 core DoS; ADR-0022**). Bound the retirement work for every accepted encoding while preserving removability, and add a near-ceiling legacy-record regression asserting that bound. The new bound test at `crates/core/src/metadata/retirement/tests.rs:158` sizes only canonical serialization and misses this case. This agrees with the legacy-expansion finding in the frozen `T4-batch-review` log; no runtime reproduction was performed here.

No additional security findings identified. Atomic retirement evidence, placement validation, restore pins and the publication-time clock remain in place. Frozen `C4-ci` evidence reports the GC/routing checks passing; `C4-verify` reports all 13 new tests passing. The explicit seeded-DST deferral to #660 is not re-raised. Review was read-only; no build or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric review gate is red \(gating\), with 3 blocking findings neither fixed nor recorded-rejected. | — | T4-batch-review \(gate\) |
| IMPL | P1 | Complete refuses a sound flat prior whose spilled overflow chunks repeat a chunk reference: \`inline\_marks\` emits the same orphan key twice and the flip fails with DuplicateMutation. | crates/core/src/multipart/complete.rs:1961 | T4-batch-review; reviewer C5; advisory code-review; advisory adversary |
| IMPL | P1 | The claim "at most two chunks left out" is false for accepted legacy records that omit \`placement\`: they re-encode about 15 bytes longer per chunk, so an RS\(6,3\) unlink spills hundreds of chunks and commits about 1,300–3,100 inline marks uncounted by the operation budget. | crates/core/src/metadata/retirement.rs:412 | T4-batch-review; reviewer T5; advisory adversary; advisory security |
| IMPL | P1 | A retirement route within 500 operations exists \(write the flat prior's chunk list as \`seg:\` rows and install the existing segmented obligation\), so the committer budget exception and the "no route within 500 operations" claims are unjustified; this route would also cover the wide RS\(250,250\) case where two spilled chunks add about 1,000 uncounted puts. | crates/core/src/metadata/retirement.rs:56 | advisory adversary; T4-batch-review \(retirement.rs:590 wide-scheme finding\) |
| HUMAN | P1 | Decide whether to accept the remaining over-budget retirement batches given that transaction completion on FoundationDB/TiKV is unproven \(only redb and compile checks ran\). | crates/core/src/metadata/retirement.rs:589 | reviewer T3 |

Notes: Red→green is genuine: 8 red and 13 green, reproduced by the reviewer and the adversary, and the base hold of 100,023 bytes is quoted as the brief required. Frozen \`cargo xtask ci\` is green. The reviewer's own CI run failed only on the missing advisory-db gitlink in its copy, which is a host caveat, not a patch defect. The three \[human\] items in §6 \(the RED size condition, "nothing written" for Complete, the shared committer budget\) are Plan-review findings the revised brief already addresses, so they are stale and not re-listed. If the builder adopts the within-budget segmented route, it should remove both the legacy-expansion batch and the wide-scheme exception; if not, the T3 risk decision grows. Build-notes sign-off items not raised by reviewers: a leased overwrite can slightly exceed 500 operations, and grace starts at two moments for one object. C5 mutants is pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Resolve the reproduced refusal of a sound repeated-reference object—Complete still cannot replace it because its overflow marks collide (`target/crates/core/src/multipart/complete.rs:1961`, `reviewer-probes.log:145`).
- [ ] T3 Runtime — Decide whether to retain the operation-budget exception after exercising its large batches on supported FoundationDB/TiKV deployments—the evidence exercises redb and compiler checks, leaving transaction completion unproved (`target/crates/core/src/metadata/retirement.rs:589`, `reviewer-probes.log:153`, `gate-logs/host-tikv.log:213`).
- [ ] T5 Judgment — Correct the legacy-case coverage and universal two-chunk cost claim—an accepted 99,947-byte record spills 344 chunks, while the bound test only measures re-encoded records (`target/crates/core/src/metadata/retirement.rs:412`, `target/crates/core/src/metadata/retirement/tests.rs:158`, `reviewer-probes.log:151`).
- [ ] Validation — fitness-to-purpose — Decide whether the corrected change satisfies removability across the supported stored formats and deployments—the reproduced Complete refusal and unexercised backend timing prevent universal sign-off (`brief.md:20`, `brief.md:69`).
- [ ] **"One chunk is left out, two at most, for any root the store holds" is false** (`crates/core/src/metadata/retirement.rs:412`, and "9 marks, 18 at most" at `:56-57`).
- [ ] **A route within 500 operations exists, so the budget exception is not justified.** The patch says the marks are ones "which no other batch can carry" (`crates/core/src/metadata/retirement.rs:56`), and its test says a 500-fragment chunk "leaves no route within 500 operations" (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1214`, also `:26`). The brief makes a route within the budget the first choice for all four operations, and allows the committer exception only if none is found.
- [ ] `crates/core/src/multipart/complete.rs:1961`: Deduplicate the overflow chunks' orphan keys before adding them to the flip. Flat maps permit repeated chunk references, and `owed_generation` removes entries independently. A canonical 100,000-byte committed inode at version 1 and inode ID `u64::MAX`, with two identical one-byte `EcScheme::None` references followed by RS(6,3) references, can have a 100,009-byte whole obligation; both identical references spill, leaving a 99,913-byte obligation. `inline_marks` then emits the same orphan key twice, so `check_contribution` rejects Complete with `DuplicateMutation` (`crates/core/src/staged_publication.rs:896`), preventing publication over this sound object. Deduplicate these marks and add a Complete regression with repeated spill references; the new fixture explicitly requires distinct chunk IDs (`crates/custodian/tests/over_ceiling_flat_retirement.rs:220`). The sizes were checked against the source's JSON representation; this agrees with the duplicate-mutation finding in the frozen T4 review log.
- [ ] **The spill exemption exceeds its stated bound for accepted legacy metadata.** `crates/core/src/metadata/retirement.rs:589` counts operations before adding every spilled chunk's marks. The claimed two-chunk maximum at `crates/core/src/metadata/retirement.rs:412` assumes the stored inode and retirement obligation encode chunk references identically. However, `crates/core/src/metadata/chunk_map.rs:45` accepts an omitted legacy `placement` field and serializes it back as an empty array. Consequently, a legal near-ceiling stored record can expand substantially when `owed_generation` serializes it, causing its loop at `crates/core/src/metadata/retirement.rs:441` to spill hundreds of chunks and exempt thousands of marks, even with an ordinary RS(6,3) scheme. DELETE preserves the original inode bytes in its precondition (`crates/core/src/metadata/ops.rs:193`), so this batch can reach the backend. TiKV awaits each mark's locking put sequentially (`crates/metadata-tikv/src/lib.rs:1456`): repeated removals can consume backend work and time out rather than encounter the former early refusal. This weakens the resource-exhaustion defence beyond the brief's acknowledged small spill exception (**§14.5 Write-path DoS / resource exhaustion; §14.4 core DoS; ADR-0022**). Bound the retirement work for every accepted encoding while preserving removability, and add a near-ceiling legacy-record regression asserting that bound. The new bound test at `crates/core/src/metadata/retirement/tests.rs:158` sizes only canonical serialization and misses this case. This agrees with the legacy-expansion finding in the frozen `T4-batch-review` log; no runtime reproduction was performed here.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- [ ] **The Complete regression's size condition does not establish its promised RED.** `brief.md:13-16` says an over-ceiling obligation can never advance, and `brief.md:21-33` specifies only an obligation over 99,931 bytes, then permits merely recording that case (b) was not red. The drain actually holds when the **encoded advanced value exceeds 100,000**, not when the initial value exceeds 99,931 (`crates/custodian/src/retirement.rs:1163-1178`). The 69-byte reservation is the widest possible cursor; ordinary cursors are shorter (`crates/core/src/multipart/retire.rs:599-603,656-666`). For example, the encoded cursor suffix for generation entry 792/item 8 is 57 bytes, so a 99,932-byte obligation still fits with it. Revise the defect to distinguish violating the reservation from actually becoming stuck, and require case (b)'s fixture to demonstrate an advanced value over 100,000 and the corresponding hold on the base. A note that it was not red does not validate the added defect claim.
- [ ] **“Damaged objects … refused with nothing written” incorrectly includes Complete.** `brief.md:29` gives this blanket criterion after covering all four removals. Complete acquires its fence before checking the target (`crates/core/src/multipart/complete.rs:1565-1567,1596-1598`), and refusal writes the session back when releasing that fence (`:1333-1346`). The existing regression explicitly expects the session epoch to advance by two while the prior object remains unchanged (`crates/custodian/tests/retirement_routing.rs:1842-1846,1873-1883`). Split the criterion: zero writes for unlink and the two metadata overwrites; for Complete, unchanged prior inode/dirent/segments, no publication or generation obligation, and a released fence. Otherwise satisfying the criterion entails an unrelated change to the Complete protocol.
- [ ] **The permitted oversized fallback hides a change to the shared publication budget.** `brief.md:45-50` includes Complete and accepts roughly 6,800 operations because the no-marker path already sends them. That precedent is only the direct metadata path (`crates/core/src/metadata/retirement.rs:325-333`). Complete calls `staged_publication::publish_stamped` (`crates/core/src/multipart/complete.rs:1677-1681`), whose preparation clamps the operation budget to `MAX_BATCH_OPS` (`crates/core/src/staged_publication.rs:604-609`) and whose flip rejects an oversized contribution with `BatchOverOps` (`:1067-1082`). Simply adding inline marks therefore still refuses Complete. Revise the scope to select a bounded retirement route, or explicitly include and constrain an exception in this shared committer with regression coverage preserving its other budget checks. The existing no-marker fallback is also not a liveness justification: the cited proposal explains that oversized operation counts can time out indefinitely (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:630-648`), which an in-memory redb success does not resolve.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Resolve the reproduced refusal of a sound repeated-reference object—Complete still cannot replace it because its overflow marks collide (`target/crates/core/src/multipart/complete.rs:1961`, `reviewer-probes.log:145`).; T3 Runtime — Decide whether to retain the operation-budget exception after exercising its large batches on supported FoundationDB/TiKV deployments—the evidence exercises redb and compiler checks, leaving transaction completion unproved (`target/crates/core/src/metadata/retirement.rs:589`, `reviewer-probes.log:153`, `gate-logs/host-tikv.log:213`).; T5 Judgment — Correct the legacy-case coverage and universal two-chunk cost claim—an accepted 99,947-byte record spills 344 chunks, while the bound test only measures re-encoded records (`target/crates/core/src/metadata/retirement.rs:412`, `target/crates/core/src/metadata/retirement/tests.rs:158`, `reviewer-probes.log:151`).; **"One chunk is left out, two at most, for any root the store holds" is false** (`crates/core/src/metadata/retirement.rs:412`, and "9 marks, 18 at most" at `:56-57`).; **A route within 500 operations exists, so the budget exception is not justified.** The patch says the marks are ones "which no other batch can carry" (`crates/core/src/metadata/retirement.rs:56`), and its test says a 500-fragment chunk "leaves no route within 500 operations" (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1214`, also `:26`). The brief makes a route within the budget the first choice for all four operations, and allows the committer exception only if none is found.; `crates/core/src/multipart/complete.rs:1961`: Deduplicate the overflow chunks' orphan keys before adding them to the flip. Flat maps permit repeated chunk references, and `owed_generation` removes entries independently. A canonical 100,000-byte committed inode at version 1 and inode ID `u64::MAX`, with two identical one-byte `EcScheme::None` references followed by RS(6,3) references, can have a 100,009-byte whole obligation; both identical references spill, leaving a 99,913-byte obligation. `inline_marks` then emits the same orphan key twice, so `check_contribution` rejects Complete with `DuplicateMutation` (`crates/core/src/staged_publication.rs:896`), preventing publication over this sound object. Deduplicate these marks and add a Complete regression with repeated spill references; the new fixture explicitly requires distinct chunk IDs (`crates/custodian/tests/over_ceiling_flat_retirement.rs:220`). The sizes were checked against the source's JSON representation; this agrees with the duplicate-mutation finding in the frozen T4 review log.; **The spill exemption exceeds its stated bound for accepted legacy metadata.** `crates/core/src/metadata/retirement.rs:589` counts operations before adding every spilled chunk's marks. The claimed two-chunk maximum at `crates/core/src/metadata/retirement.rs:412` assumes the stored inode and retirement obligation encode chunk references identically. However, `crates/core/src/metadata/chunk_map.rs:45` accepts an omitted legacy `placement` field and serializes it back as an empty array. Consequently, a legal near-ceiling stored record can expand substantially when `owed_generation` serializes it, causing its loop at `crates/core/src/metadata/retirement.rs:441` to spill hundreds of chunks and exempt thousands of marks, even with an ordinary RS(6,3) scheme. DELETE preserves the original inode bytes in its precondition (`crates/core/src/metadata/ops.rs:193`), so this batch can reach the backend. TiKV awaits each mark's locking put sequentially (`crates/metadata-tikv/src/lib.rs:1456`): repeated removals can consume backend work and time out rather than encounter the former early refusal. This weakens the resource-exhaustion defence beyond the brief's acknowledged small spill exception (**§14.5 Write-path DoS / resource exhaustion; §14.4 core DoS; ADR-0022**). Bound the retirement work for every accepted encoding while preserving removability, and add a near-ceiling legacy-record regression asserting that bound. The new bound test at `crates/core/src/metadata/retirement/tests.rs:158` sizes only canonical serialization and misses this case. This agrees with the legacy-expansion finding in the frozen `T4-batch-review` log; no runtime reproduction was performed here.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
