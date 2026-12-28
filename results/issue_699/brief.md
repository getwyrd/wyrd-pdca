# Brief — issue 699 / restarted-resolve-seeded-coverage

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** restarted-resolve-seeded-coverage
- **Track:** alpha
- **Defect:** the issue asks what a maintenance pass owes when resolving a chunk map **restarts** onto a
  newer version of the object than the one it scanned. The code already follows a rule, but no seeded
  simulation test covers it, and AGENTS.md § *Test fidelity* requires one for a concurrent path (the
  issue's third point). The rule:
  - **A pass that writes** conditions the write on the version the resolve **answered from**. Repair does
    (`Object::prior` is `resolved.record`, `crates/custodian/src/reconstruction.rs:849`), and so does
    the drain (`EvacObject::prior`, `crates/custodian/src/rebalance.rs:487`, from the resolved map's
    `record`). So the chunks and the write's precondition always come from the same version. Backfill
    writes only from a flat scanned record, which never restarts
    (`crates/custodian/src/backfill.rs:105-115`).
  - **A pass that only reads** (GC, restore) records nothing about it. A newer version's chunks are the
    live ones, and the next pass reads again.

  What is tested today: the whole path only by two scripted tests,
  `a_repair_planned_over_a_restarted_resolve_pins_the_root_it_answered_from`
  (`crates/custodian/tests/segmented_map_repoint.rs:1097`) and
  `a_root_superseded_mid_resolve_is_moved_on_the_successor`
  (`crates/custodian/tests/segmented_map_evacuate.rs:960`). In `crates/dst/tests/custodian.rs`,
  property 9 (`:1858`) restarts a **reader**, and property 19 (`:7134-7163`) races only the move's
  commit and says so. No seeded run has a pass write after its resolve restarted.
- **Success criterion:** `crates/dst/tests/custodian.rs` gains one seeded property, registered with
  `dst_campaign_test!` and added to `committed_regression_seeds_stay_green`, that runs the production
  `reconcile_step` while a concurrent writer replaces a segmented object with a new version. The seed
  picks the pass (repair, or drain), whether the new version is flat or segmented, whether the writer
  also deletes one of the old version's `seg:` records, and when it lands. The new version names the
  same chunk on the same servers, as both scripted tests do, so there is a move to make on it.
  - **(P1) On every seed**, judged from what the store recorded and not from the intended timing:
    - *the writer landed before or during the resolve* (the resolve answered from the new version): the
      move lands on the **new** version in this pass. Its placement names the new server, and the
      rebuilt or copied fragment is there and intact;
    - *it landed after the resolve and before the move's commit:* the move loses. Neither version's
      placement is changed by the pass, and the pass does not certify. One more pass completes the move
      on the new version;
    - *it landed after the move:* the move stands on the old version, and the writer's own commit
      behaves as its precondition says.
    - In all of them: a commit of the pass that rewrites a placement requires exactly the root bytes
      the resolve answered from; the old version's root is never written back; and once it is
      replaced, no `seg:` record of the old version is rewritten.
  - **(P2) The restart is shown to be reached.** One leg walks the landing time across the whole pass and
    **fails** unless, for **each** of repair and drain, at least one run had the resolve restart (the
    pass scanned the old root, read an old `seg:` page, then met the new root) **and** its move land,
    and at least one had the move lose. A property that never reaches the restart proves nothing.
  - **(P3) Shown to be able to fail**, recorded in `build-notes.md`. On the builder's machine, one at a
    time: make repair's `Object::prior` the scanned `record` instead of `resolved.record`; make the
    drain's `EvacObject::prior` the scanned `record`. Each must turn P1 red. Paste the seed and the
    failure for each, then undo it. Neither change ships.
  - **(L)** `cargo xtask ci` is green and every existing property asserts what it did before.
- **Falsifiability:** no gate can show a red here: the patch changes no production behaviour, so there is
  nothing for C4-verify to revert. The red is P3's, on the builder's machine, and Check can repeat it.
  The harness is madsim (`--cfg madsim`); `cargo xtask dst` runs 50 seeds.
- **Verification posture:** net-new coverage. C4-verify runs **green-only**: it runs the `wyrd-dst` and
  `wyrd-custodian` tests under `--cfg madsim`. Checked at Plan with `run-verify.sh --classify` on a sample
  patch over these files (`CRATE crates/dst`, `CRATE crates/custodian`, no `ADDED_TEST`), and the
  `wyrd-custodian` tests pass under that flag. **Do not add a new test file:** the gate would keep it on
  the red leg, see it pass, and fail the bundle.
- **Invariant to restore:** a maintenance pass's write and the chunks it was planned from always come from
  the same version of the object, whenever a concurrent writer lands. Otherwise a repair is lost on
  every such race, or lands on a version that is no longer live. This is **C-1**
  (`docs/principles.md` §5, active for *Storage lifecycle / reclamation* in §6): every state has an actor
  that exits it. Coverage rule: AGENTS.md § *Test fidelity*; ADR-0009.
  **Plan-exit gate (lifecycle category).** (1) Scope names no probe, guard or helper. (2) The rule covers
  both passes that write after a resolve, so guarding one module does not meet it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` / `Conflicts with`: no other brief in this batch edits
  `crates/dst/tests/custodian.rs` or `crates/custodian`. **Over the intake cap by the human's explicit
  instruction for this id** (session of 2026-12-27: "add the test to 699"). This was a close-only brief,
  which the rule exempts, and is now a build brief. `scripts/plan-cap --track alpha` showed 12/6 when it
  was changed, with 699 already counted; 9/6 without the three close-only briefs that remain.
- **Surfaces:** data
- **Difficulty:** low (one test file, plus comments in two source files and one test file)
- **Do model:** opus
- **Scope:** the seeded property above, and the comments that point at this issue. Included:
  - The four `deferred: #699` comments state the rule instead of deferring it:
    `crates/custodian/src/backfill.rs:117-119`, `:285-289`, `:369-373`, `crates/custodian/src/rebalance.rs:350`.
    Comments only: no code line in `crates/custodian/src` changes.
  - `crates/custodian/tests/segmented_map_repoint.rs:30-31` still says the seeded property is
    `deferred: #682`. Point it at property 19 and the new one. /
  **out of scope:** any production change. If the property finds a real defect, stop, record the seed and
  the failure in `build-notes.md`, and report it. Also out: a separate "changed under scan" count or log
  line; GC and restore; the resolver itself; `Ok(None)` (#702).
- **Repro instruction:** n/a (new coverage). On `origin/main`, `cargo xtask dst` passes and no property in
  `crates/dst/tests/custodian.rs` has a repair or drain write after a restarted resolve.
- **External dependencies:** none
- **Test file:** `crates/dst/tests/custodian.rs`, an EXISTING file, extended (see *Verification posture*).
- **Production reach:** the passes are the production ones. The store must be the simulated TiKV store
  (`SimTikvMetadataStore`) inside a wrapper that records what each read returned and how each commit was
  answered, and the writer a separate simulator task landing at a seed-drawn time. **Not** bare `MemMeta`:
  its calls never wait, so a separate writer could never land inside the pass. Segmented objects are
  written by hand, as the existing fixtures do.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peers to mirror, all
  in `crates/dst/tests/custodian.rs`: the recording store and the concurrent writer, `RecordingMeta`
  (`:2152`) and `restore_under_a_concurrent_writer`, with `RESTORE_NEMESIS_SPAN` for how the landing time
  is drawn and walked; the segmented fixture and the drain set-up, `respell_as_segment` and
  `prop_drain_repoint_versus_supersede_is_all_or_nothing` (`:7368`); the repair set-up (`:7932`).
- **Prior-art check (triage cycles):** #682, the slice the issue says cannot ship without an answer, is
  closed; its write path merged in PR #850 (2026-10-07), whose text states the same rule. #722 added
  property 19. No later change to `crates/dst/tests/custodian.rs` runs a pass over a restarted resolve.
- **Disposition hint:** likely-fix

**For sign-off:** accepting this also accepts the rule in *Defect* as the answer to the issue, for all
passes. The PR then closes #699.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — **The property cannot tell which version the chunks were planned from.** `crates/dst/tests/custodian.rs:8280-8283` builds both versions from the same `chunk`, behind the same one-byte sibling (`:7948-7953`). Their chunk lists are therefore identical, offset included. The property catches "old root required, new chunks", which is P3. It does not catch the reverse, "new root required, old chunks", although the brief's invariant and the header at `:7839-7841` say the two always come from the same version. **Failing case, run:** I changed `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:488`) so that a complete read of the old `seg:` records is returned with the live root's record. All three new or extended legs stayed green over 50 seeds, and so did `segmented_map_repoint` and `segmented_map_evacuate`. Only core's `segmented_map_resolution` went red. **Fix, also run:** give the new version a different chunk offset. I used `len: version - 1` for the sibling at `:7951`. Both new legs then go red under that mutation and stay green on the real code. The brief's "same chunk on the same servers" still holds.; **The rule is stated wrongly in the comment that answers the issue.** `crates/custodian/src/rebalance.rs:349-351` says a lost CAS means "the pass does not certify, and the next one plans on the newer generation. That is the rule for every maintenance pass that writes a chunk map (#699)". Backfill writes a chunk map and does certify after losing its CAS: `crates/custodian/src/backfill.rs:293` only emits the conflict, and the pass can then answer `Satisfied` (`:310`). `crates/custodian/tests/backfill.rs:298-303` pins that answer, and `backfill.rs:280-286` explains it as deliberate. The brief's rule covers only what the write is conditioned on, as the patch's own wording at `backfill.rs:119-122` does. Limit "does not certify" to the drain and repair, and apply "every maintenance pass" to the precondition alone.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — **The header gives the wrong reason why the two P3 mutations fail.** `crates/dst/tests/custodian.rs:7859-7862` says that taking either pass's `prior` from the scanned record means "the move requires a root the store no longer holds". No such commit is ever sent. This round's fix starts the chunk at a different offset in each version, so the move is planned at the new offset and looked up in the old version. `chunk_at` finds nothing there (`crates/core/src/metadata/resolve.rs:1269`, `:1325`), and `repoint_chunk` answers `Conflict` before it builds a batch (`crates/custodian/src/reconstruction.rs:1411`, `crates/custodian/src/rebalance.rs:705`). **Run:** I counted the pass's placement-rewriting commits at the point of failure. It was 0 in every failing run, for both mutations (repair: seeds 6 and 1; drain: seed 1). **Fix:** say that the old version does not hold the chunk at the planned offset, so the move is never prepared. This is low severity: the test code is right, and only that sentence needs to change.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
