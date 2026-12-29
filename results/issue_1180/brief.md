# Brief — issue 1180 / sound-flat-map-always-removable

- **Slug:** sound-flat-map-always-removable
- **Track:** alpha
- **Defect:** some sound objects can be published and then never deleted or overwritten. A flat object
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
- **Success criterion:** every sound flat object the store can hold can be deleted, overwritten and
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
- **Falsifiability:** RED on the plain cargo runner, on in-memory redb: on the base (a) is refused with
  `ValueOverCeiling`, and (b) commits but its obligation is held on every pass. Plan read (b) in the code
  and did not run it. So `build-notes.md` must quote the hold on the base, with the size of the advanced
  value it names (over 100,000). If the base does not hold, the claim about Complete is wrong: stop and
  say so. (d) and (e) are green before and after.
- **Invariant to restore:** whatever the store lets a write publish, it also lets a later write remove,
  and every removal leaves evidence that some actor finishes. Sources: `docs/principles.md` §5 C-1 ("an
  obligation larger than the store's envelope" is named there as a defect, never a cost) and §6, storage
  lifecycle; proposal 0016 decision 4 rule 1.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1181, 1274
- **Ordering note:** 1181 changes the same retirement section of
  `docs/design/architecture/06-runtime-view.md`, and 1274 another section of that file. None needs another.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Scope:** retiring a sound flat generation whose obligation would not fit, for every operation that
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
- **Repro instruction:** `write_new_object` with RS(6,3), chunk size 6 and 793 chunks on redb with a
  valid marker, then `unlink` it: "its retirement obligation would be 99967 bytes, past the 99931-byte
  ceiling".
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/over_ceiling_flat_retirement.rs` (NEW). It must be the only file
  the patch adds under a `tests/` directory and must not name a symbol the patch adds. The unit tests
  that pin the old refusal (`crates/core/src/metadata/retirement/tests.rs:47-124`) change with it.
- **Citations expected:** path:line on the target branch for every change. Peer Do may open: the rig that
  makes the marker valid and drives the drain and GC, `crates/custodian/tests/retirement_routing.rs`.
  Where the review rubric asks for seeded simulation of the routed removal, keep the existing
  `deferred: #660` marker (`retirement.rs:48`) and add it at any new site of the same kind.
- **Prior-art check (triage cycles):** by path. #1085 (PR #1179) added the routing; #1282 added the guard
  against unreadable records and, by the issue's own comment, does not close this. No open PR touches
  these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): all three findings hold; brief revised. (1) Over the ceiling and stuck are now two different
things, and (b) uses an object that is certain to be stuck on the base. (2) "Nothing written" now covers
only `unlink` and the two overwrites; Complete has its own list. (3) The shared committer does refuse the
large flip, so the brief now asks first for a route within the budget, and allows one narrow, tested
exception there. **For the human at sign-off:** if Do used the large batch, the removal may still time out
on FoundationDB or TiKV. The earlier decision at Plan accepted that for `unlink` and the overwrites.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Resolve the reproduced refusal of a sound repeated-reference object—Complete still cannot replace it because its overflow marks collide (`target/crates/core/src/multipart/complete.rs:1961`, `reviewer-probes.log:145`).; T3 Runtime — Decide whether to retain the operation-budget exception after exercising its large batches on supported FoundationDB/TiKV deployments—the evidence exercises redb and compiler checks, leaving transaction completion unproved (`target/crates/core/src/metadata/retirement.rs:589`, `reviewer-probes.log:153`, `gate-logs/host-tikv.log:213`).; T5 Judgment — Correct the legacy-case coverage and universal two-chunk cost claim—an accepted 99,947-byte record spills 344 chunks, while the bound test only measures re-encoded records (`target/crates/core/src/metadata/retirement.rs:412`, `target/crates/core/src/metadata/retirement/tests.rs:158`, `reviewer-probes.log:151`).; **"One chunk is left out, two at most, for any root the store holds" is false** (`crates/core/src/metadata/retirement.rs:412`, and "9 marks, 18 at most" at `:56-57`).; **A route within 500 operations exists, so the budget exception is not justified.** The patch says the marks are ones "which no other batch can carry" (`crates/core/src/metadata/retirement.rs:56`), and its test says a 500-fragment chunk "leaves no route within 500 operations" (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1214`, also `:26`). The brief makes a route within the budget the first choice for all four operations, and allows the committer exception only if none is found.; `crates/core/src/multipart/complete.rs:1961`: Deduplicate the overflow chunks' orphan keys before adding them to the flip. Flat maps permit repeated chunk references, and `owed_generation` removes entries independently. A canonical 100,000-byte committed inode at version 1 and inode ID `u64::MAX`, with two identical one-byte `EcScheme::None` references followed by RS(6,3) references, can have a 100,009-byte whole obligation; both identical references spill, leaving a 99,913-byte obligation. `inline_marks` then emits the same orphan key twice, so `check_contribution` rejects Complete with `DuplicateMutation` (`crates/core/src/staged_publication.rs:896`), preventing publication over this sound object. Deduplicate these marks and add a Complete regression with repeated spill references; the new fixture explicitly requires distinct chunk IDs (`crates/custodian/tests/over_ceiling_flat_retirement.rs:220`). The sizes were checked against the source's JSON representation; this agrees with the duplicate-mutation finding in the frozen T4 review log.; **The spill exemption exceeds its stated bound for accepted legacy metadata.** `crates/core/src/metadata/retirement.rs:589` counts operations before adding every spilled chunk's marks. The claimed two-chunk maximum at `crates/core/src/metadata/retirement.rs:412` assumes the stored inode and retirement obligation encode chunk references identically. However, `crates/core/src/metadata/chunk_map.rs:45` accepts an omitted legacy `placement` field and serializes it back as an empty array. Consequently, a legal near-ceiling stored record can expand substantially when `owed_generation` serializes it, causing its loop at `crates/core/src/metadata/retirement.rs:441` to spill hundreds of chunks and exempt thousands of marks, even with an ordinary RS(6,3) scheme. DELETE preserves the original inode bytes in its precondition (`crates/core/src/metadata/ops.rs:193`), so this batch can reach the backend. TiKV awaits each mark's locking put sequentially (`crates/metadata-tikv/src/lib.rs:1456`): repeated removals can consume backend work and time out rather than encounter the former early refusal. This weakens the resource-exhaustion defence beyond the brief's acknowledged small spill exception (**§14.5 Write-path DoS / resource exhaustion; §14.4 core DoS; ADR-0022**). Bound the retirement work for every accepted encoding while preserving removability, and add a near-ceiling legacy-record regression asserting that bound. The new bound test at `crates/core/src/metadata/retirement/tests.rs:158` sizes only canonical serialization and misses this case. This agrees with the legacy-expansion finding in the frozen `T4-batch-review` log; no runtime reproduction was performed here.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1180/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path search of merged and closed/rejected work—the brief records its conclusion, but this artifact-only snapshot has one synthetic commit, no remote and no search transcript to independently settle it (`brief.md:88`; `reviewer-history.log:1`).; `crates/core/src/multipart/complete.rs:2018-2020`: **the new refusal path in Complete has no test, and a mutant survives in it.** `superseded` now sorts refusals two ways: an unsupported scheme becomes `Stop::Record`, everything else `Stop::Unretirable`. I deleted the `Unretirable::Obligation(fault) => Stop::Record(fault)` arm (`:2019`) with a narrow `cargo mutants` run, and the `wyrd-core` tests still passed. That run did not include the custodian tests, but `gate-logs/C4-diff-cov.log` lists exactly these three lines as MISS across all 885 tests it ran. Two cases to add, each checking the `Stop` variant, that nothing is published, and that the fence is released: (1) a Complete over a flat prior naming a chunk of a scheme the coder does not support (for example RS(0,3) with a 3-entry placement, which passes the placement proof), expecting `Stop::Record`; (2) a Complete over a flat prior past the ceiling that holds a run of zero-byte chunks, expecting `Stop::Unretirable` with `ChunkList`. Case 2 is new behaviour: before the patch Complete published over such a prior. The `ChunkList` refusal is tested only on the helper with operation `"unlink"` (`crates/core/src/metadata/retirement/tests.rs`, `a_long_list_of_chunks_of_no_bytes_is_refused_as_damage`).; `docs/design/architecture/05-building-block-view.md:270`: **the living doc still states the old rule** (rubric: docs currency). It says a superseded generation is owed "by the chunk list a flat root carried, or by the segment group a segmented one named — the two shapes a published map has, never both". A flat generation can now be owed by a segment group its root never named. The patch corrected `:278` and `06-runtime-view.md`, but not this sentence. Two comments have the same problem:; `crates/core/src/metadata/retirement.rs:483`: **P2 — Distinguish retirement incarnations when an inode ID is reused.** Deriving the group solely from `(inode, version)` makes different oversized flat objects retired under the same pair produce byte-identical initial obligations. Inode reuse after a counter reset is supported (`crates/core/src/inode_alloc.rs:43`), and gateway/custodian drains can overlap (`crates/custodian/src/retirement.rs:90`). A stale drain can retain the first obligation's initial value, observe its segment range empty after another drain finishes, and prepare to delete the obligation. If the ID is then reused and the replacement retired before that commit, the stale drain's byte comparison succeeds against the replacement obligation (`crates/custodian/src/retirement.rs:1027`), deleting its only retirement evidence while leaving its segments and unmarked fragments behind. Waiting until the previous obligation disappears does not exclude a drain already in flight. Give the obligation/group an incarnation identity that cannot repeat across different objects, and cover stale-drain rejection across ID reuse. This is a static source finding, not runtime-reproduced.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — the brief records its conclusion, but all 14 local path searches expose only a synthetic base with no remote or search transcript (`brief.md:88`, `reviewer-history.log:1`, `reviewer-history.log:33`).; `crates/custodian/src/retirement.rs:151-156`: **the patch adds a false statement, which its own other comment contradicts.** (Comment only, minor.). Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the affected-path search of merged and closed/rejected work — all 14 local searches expose only a synthetic base with no remote, so the brief's prior-art conclusion remains unverified (`brief.md:88`, `reviewer-history.log:1`).. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T4 Contribution — Corroborate the brief's affected-path prior-art conclusion for merged and closed/rejected work — all 15 local path searches found only the synthetic base or no history, with no remote or search transcript to establish that conclusion (`brief.md:88`; `reviewer-history.log:1`, `reviewer-history.log:33`).; `crates/core/src/multipart/retire.rs:320-324` and `crates/core/src/multipart/error.rs:340-343`: **two comments still state the rule this patch breaks.** (Comments only, minor.) `RetireGeneration`'s doc says "a flat generation retires by its copied `chunks`" and "The obligation mirrors the committed map it retires"; the doc of `RetireGenerationBothSources` repeats the second sentence. Since this patch, a flat generation past the ceiling is owed by a segment group its root never named (`crates/core/src/metadata/retirement.rs:463-469`). The patch corrected `RetiredMap`'s doc 40 lines above (`retire.rs:277-283`), so `retire.rs` now contradicts itself. The conclusion both comments draw, exactly one source and never both, is still true. Only the reason needs the same exception `RetiredMap` got.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
