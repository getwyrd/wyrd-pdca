# Brief — issue 1181 / unreadable-mark-holds-only-its-position

- **Slug:** unreadable-mark-holds-only-its-position
- **Track:** alpha
- **Defect:** one damaged record can stop reclamation for a whole cluster. When a large object is deleted
  or overwritten, the custodian drains a *retirement obligation* by writing a grace mark (`orphan:`) at
  every position the object used. If the mark already at one position cannot be read, the drain stops
  there and holds the whole obligation as `unreadable-mark`, on every pass
  (`crates/custodian/src/retirement/marks.rs:483-492`). The object's other fragments are never reclaimed.
  And while any such obligation exists, GC reclaims no garbage from expired write leases anywhere, under
  `--gc-expired-pending` (`crates/custodian/src/gc.rs:613`).
- **Success criterion:** an unreadable mark holds back its own fragment and nothing else. A new test,
  `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`, works through the production writers
  and `reconcile_step`, with the orphan-identity marker made valid by the production cleanup. It runs
  once with a mark that does not decode and once with one over 100,000 bytes, which the store refuses to
  return:
  (a) after a routed delete, a routed overwrite, and a Complete replacing the object, for a flat and a
  segmented object, with such a mark on one owed position, the drain finishes the obligation in a
  bounded number of passes. Every other fragment is kept to one millisecond before its grace ends and
  gone after it;
  (b) under `ExpiredPendingPolicy::Reclaim`, unrelated expired-lease garbage waits while the obligation
  is being drained and is reclaimed once it is gone;
  (c) the damaged mark stays byte for byte as it was, its fragment is kept however long that lasts, and
  every GC pass names the mark to the operator;
  (d) once the operator clears the mark, or replaces it with an old one, the fragment is kept for a whole
  grace counted from the drain and is then reclaimed; no `retire:`, `orphan:` or other leftover row
  remains. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner, on in-memory redb: on the base the obligation in (a)
  is held on every pass, so its fragments stay and (b) never reclaims. The issue's reviewer reproduced it
  with a probe test.
- **Invariant to restore:** every durable byte is at every instant protected by a record that names it or
  evidenced for reclamation, every state has an actor that exits it, and one damaged record limits only
  what it describes. A mark nobody can read is never overwritten. Sources: `docs/principles.md` §5 C-1 and
  §6, storage lifecycle; ADR-0045 decision 3; the rule #1311 set for moves (`crates/custodian/src/vacated.rs:1-24`).
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1180, 1274
- **Ordering note:** 1180 changes the same retirement section of
  `docs/design/architecture/06-runtime-view.md`, and 1274 another section of that file. None needs another. Intake cap: the human overrode
  the cap for this id on 2026-12-28; it is bundle 7 of 6 in track alpha.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:** what the drain does at an owed position whose mark nobody can read, when no record the drain
  keeps still names that position (`retained` false, `marks.rs:327-329`): the obligations of a removed
  generation and of a chunk list. **Decided at Plan, among the issue's three options:** the drain gets
  past the mark. Refusing the delete up front would leave a user unable to delete an object, and not
  certifying the cleanup would stop all marked reclamation over one record. Docs in the same PR: the hold
  lists in `crates/custodian/src/retirement.rs:154-163` and `marks.rs:51`, and the paragraph of
  `06-runtime-view.md` that says an operator must clear such a drain hold. Also correct one sentence in
  the same crate, which #1182 needs before it can close: `crates/custodian/src/orphan_identity.rs:171-172`
  calls an older custodian's marks a one-time population. It must name the rollback case, by pointing at
  the rule that exists and no wider: until the first production release, no custodian older than the
  settlement record (`vacated:`, #1311) may run on a store once one may exist (architecture section 8.7,
  `08-crosscutting-concepts.md:95`; `crates/custodian/src/vacated.rs:43-49`). It is a comment only, and
  makes no new rule. / out of scope: a session's own staged records, whose hold stays
  (`retirement/sessions.rs:553-564`, and a `part:` record in `marks.rs`); reclaiming the fragment under a
  mark that stays unreadable without an operator (#811); a `reclaiming` mark under a retained record; GC's
  rule that expired-lease garbage waits while an obligation is owed.
- **Repro instruction:** in the rig of `crates/custodian/tests/retirement_routing.rs`, plant
  `b"not a mark"` at one `orphan:` key of a 100-chunk RS(6,3) object, delete the object and run passes far
  past the grace. The obligation is held as `unreadable-mark` every time.
- **External dependencies:** none
- **Test file:** `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs` (NEW). It must be the only
  file the patch adds under a `tests/` directory and must not name a symbol the patch adds. The existing
  test `c_a_mark_of_none_of_the_three_shapes_is_held_and_never_restamped`
  (`crates/custodian/tests/multipart_retirement_marks.rs:1280`) pins today's hold for a chunk-list
  obligation and changes with this fix. Its other half, the mark never being written over, must keep holding.
- **Citations expected:** path:line on the target branch for every change. Peer Do may open: how a move
  leaves a position whose mark nobody can read, in one commit and without touching that mark,
  `crates/custodian/src/premark.rs:624-700`, and how GC settles it later,
  `crates/custodian/src/vacated.rs` (`Debt`, `settle_all`). Check its rule that GC settles nothing while an
  obligation is present against this use. Where the review rubric asks for seeded simulation of the routed
  removal, put `// deferred: #660` at the site, as `crates/core/src/metadata/retirement.rs:48` does.
- **Prior-art check (triage cycles):** by path. #1085 (PR #1179) introduced the routing; #1311 solved the
  same problem for moves. No commit on `main` names #1181, no open PR touches these files, and no rejected
  attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): half accepted. The wording was too wide: the rule is about custodians older than the settlement
record, before the first production release, and the brief now says exactly that. The correction itself
stays here. It is one sentence in a crate this fix already edits, #1182 cannot close without it, and a
cycle of its own would cost far more than the sentence. This fix does not depend on it.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix the permanent wait after a damaged settlement record is preserved and its orphan mark becomes reclaiming — GC cannot discharge that record, so healthy later positions and the retirement remain stranded (`patch.diff:535`, `review-deadlock-probe.log:150`).; **New leak: the drain gives up its obligation over a settlement record that states no grace** (`crates/custodian/src/retirement/marks.rs:566-570`). Where the mark is unreadable and the record under `vacated:` does not decode, the step counts the position as answered for and finishes the obligation.; **The T4 blocking finding is real, and wider than reported** (`crates/custodian/src/retirement/marks.rs:552-555`). Under a `reclaiming` mark, every record but the drain's own is treated as "GC will finish this". GC cannot settle a record it cannot read (`crates/custodian/src/vacated.rs:399-404`) and will not finish the reclaim while one stands (`crates/custodian/src/gc.rs:892`), so each waits for the other for good.; `crates/custodian/src/retirement/marks.rs:480`: The diff's replacement `Arm::Reclaiming` branch advances only for `Recorded::Own`, although the new unreadable-mark branch also accepts `Recorded::Damaged` as protection. With two segments, the first step can preserve a damaged settlement record in the second segment while leaving that segment to be revisited. If the operator replaces its orphan mark with `reclaiming` before that revisit, every subsequent step waits for GC. GC cannot finish this: `settle_all` skips undecodable settlement records (`crates/custodian/src/vacated.rs:387`), and resumed reclamation keeps fragments while any settlement record stands (`crates/custodian/src/gc.rs:891`). The obligation therefore remains indefinitely, holding its healthy fragments and unrelated expired-lease garbage. Preserve progress under the damaged record's exact-byte precondition here too, and add the damaged-record → reclaiming-mark transition to the segmented revisit regression. This independently confirms the frozen T4 finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 76.2% — 77 of 101 instrumentable changed lines executed (below the 80% floor); 101 of 310 changed lines we
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — **The threat model claims seeded simulation coverage that does not exist** (`docs/design/architecture/14-threat-model.md:154`). The patch adds "a fragment of a removed object under such a mark keeps the same grace, counted from the drain" to a row whose evidence ends "seeded in `wyrd-dst` `custodian`". The unreadable-mark property there covers moves only (`crates/dst/tests/custodian.rs:10541` onward), and the drain race there starts from a readable mark (`crates/dst/tests/custodian.rs:8754` onward). The patch's own comment on `Walk::owe` defers this coverage to #660. The deferral is settled; the row should say the drain case is covered by the deterministic test only.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — **The new test claims criterion (d) for a case where it fails, and its case table leaves that case out.** The header of `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:22-27` says (a)–(d) also hold when the drain's settlement record is damaged between two steps, for a position that a later step reads again. The table at `:1051-1054` runs only two combinations: `LongAfter`/`Clear` and `InsideTheDrain`/`OldReclaiming`.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replaced unreadable-mark branch): **The new path rewrites malformed settlement records.** `recorded()` maps decoding failures and refused values to `Recorded::Other`, and `Debt::supersede()` unconditionally replaces their `vacated:` rows. This conflicts with the standing requirement to classify, skip, and emit NEEDS-HUMAN without rewriting malformed records (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which the existing `Debt::owe()` preserves (`crates/custodian/src/vacated.rs:196`). The new helper's comment acknowledges the rewrite; its post-commit `replaced-vacated-record` warning does not satisfy that requirement. Preserve malformed rows while retaining durable grace evidence and drain progress. This independently confirms the frozen T4 convention finding.; **The drain now overwrites quarantined settlement metadata.** At the changed mark guard (`crates/custodian/src/retirement/marks.rs:480`), the patch's new `recorded`/`Debt::supersede` path replaces undecodable and oversized `vacated:` values with an unconditional put. The target's existing writer preserves decode failures (`crates/custodian/src/vacated.rs:196`), and GC skips and reports them (`crates/custodian/src/vacated.rs:387`). Beside a `reclaiming` mark, replacement removes that operator-repair hold: GC can subsequently settle the replacement and delete the fragment after its fresh grace. This relaxes the malformed-metadata quarantine protecting **§14.5 Premature GC** and contradicts ADR-0045 decision 3 (`docs/design/adr/0045-metadata-validation-boundaries.md:55`), which forbids maintenance from rewriting malformed records. Preserve that boundary when transferring retirement debt; the added replacement tests currently assert the opposite policy. Fresh grace is tested, so this is a defence-policy regression, not a demonstrated premature deletion. The frozen T4 log independently flags the same convention breach.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Make the settlement handoff exclude an already-authorized reclaim — both reviewer cases lose the fragment at 0 of 60,000 ms despite committed fresh grace evidence (`patch.diff:451`, `patch.diff:808`, `reviewer-race.log:7`).; T5 Judgment — Add the operator-repair → GC-intent → settlement-commit interleaving to the regression — the supplied before/after hook runs GC later and therefore misses the C5 defect (`patch.diff:2052`, `patch.diff:2690`, `reviewer-race.log:33`).; **Any unrelated stuck obligation now holds the fragment forever, even after the operator repairs its mark. The base reclaimed it** (`crates/custodian/src/vacated.rs:413-424`; new dependency introduced at `crates/custodian/src/retirement/marks.rs:484`).; **The patch claims more than that interleaving allows** (`docs/design/architecture/14-threat-model.md:154`, and the header of the new `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`).; **Fresh settlement can commit after GC has authorized deletion.** `crates/custodian/src/retirement/marks.rs:484` (target-source anchor for the replacement unreadable-mark branch) and `crates/custodian/src/retirement.rs:1025` (batch assembly): the new `Walk::owe` / `owed.record.write` path conditions its write on the settlement key, but not on the orphan mark. After the drain reads an unreadable mark, an operator can replace it with an expired legacy mark; overlapping GC can then commit its reclaim intent while both settlement keys are absent. The drain can still commit its fresh settlement, after which that GC deletes the fragment without rechecking the debt (`crates/custodian/src/gc.rs:1082`), inside the newly recorded grace. The outstanding obligation does not protect a legacy mark (`crates/custodian/src/gc.rs:1057`). The new test's `AsTheStepLands` hook injects the operator write but never runs GC between that write and the settlement commit, so its passing grace assertions miss this ordering. Make the settlement handoff conflict with intervening reclaim authorization, including for oversized marks, and add a deterministic regression that pauses GC after authorization and resumes deletion after the drain commits. The two frozen T4 findings describe this same defect.; **The new settlement write can acknowledge fresh grace after GC has authorized deletion.** At `crates/custodian/src/retirement/marks.rs:484` (target anchor for the replaced unreadable-mark arm), the added `Walk::owe` queues a settlement write that conditions only its settlement key, besides the obligation condition in `crates/custodian/src/retirement.rs:1024`. If an operator restores an old readable mark after the drain reads the damaged mark, an overlapping GC pass can commit its reclaim intent while both settlement keys are absent. The drain's debt batch can then commit too; GC proceeds directly from its successful intent to deletion (`crates/custodian/src/gc.rs:1082`), without observing the new debt. Thus a fragment can be deleted inside the grace now recorded for it, weakening **§14.5 Premature GC**. The deployed loop currently serializes these passes, so this finding concerns overlapping passes, an interleaving already tested for readable marks (`crates/dst/tests/custodian.rs:8754`). Serialize the debt handoff with reclaim authorization and add a deterministic regression covering repair and GC authorization before the debt commit, asserting that a successfully established grace protects the fragment. The new test's before-commit repair hook does not interleave GC there; this is the missing case for **§14.6–14.7**, not a request to reopen seeded coverage deferred to #660. The two frozen T4 findings describe this same race.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1181/review-
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
