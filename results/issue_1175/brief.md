# custodian: a staged in-place rebuild leaves no mark on the position its part record names (1083 prerequisite)

> Child 1 of 2 of #1083's split (2026-12-09). This is the prerequisite #1083's iteration-9
> sign-off asked for. Do reads ONLY this file. Keep the `- **Label:** value` lines. Citations
> are verified on `be363db` (`origin/main`, 2026-12-09). Re-locate every anchor on the base you
> are given.

- **Slug:** staged-in-place-no-premark
- **Track:** alpha
- **Kind:** bug (proposal 0016's pre-mark rule, X47; prerequisite of #1083's orphan-identity marker)
- **Defect:** A staged re-place that rebuilds a fragment **in place** still pre-marks that
  position. "In place" means on the server the part record already names for the fragment.
  Only the move's adoption removes that mark, so any move that ends without adopting leaves a
  mark on a position the part record still names. GC later judges the fragment by that mark's
  old stamp and reclaims it inside a reader's grace.
  - **The write.** `repair` pre-marks every destination, in place or not: `orphan:<P> = {t,
    "replace:<chunk>:<t>"}` (`crates/custodian/src/reconstruction/staged.rs:509-531`, the stamp
    at `:514`). Only the adoption deletes that mark (`:598-632`). For an in-place destination it
    skips only the vacated-position mark (`:613-616`).
  - **The leftover.** Every outcome after the pre-mark batch that does not adopt leaves the mark
    on a position the part record names:
    - the session fenced between the write and the adoption by a Complete, an Abort or the
      reaper;
    - the part record rewritten;
    - a store fault on the adoption commit, or a custodian stopped there;
    - a write the D server answered may-have-landed (`:569-583`).
  - **Nothing removes it later, after a publication, a fault or a stop.** After a Complete that
    publishes the part, a store fault on the adoption commit, a stopped custodian or a
    may-have-landed write, the next pass finds the chunk whole and drains the repair obligation
    as a duplicate finding (`staged.rs:287-295`; a chunk published in the meantime is judged by
    the same rule on the committed side, `Gathered::settle`,
    `crates/custodian/src/reconstruction.rs:991-998`). Nothing touches the mark.
  - **An Abort, a reaper fence or a re-upload does replace it.** Each installs a `retire:bytes:`
    obligation that owes the position: Abort's and the reaper's teardown `{session, all}`, and a
    re-upload's `{chunks}` for the prior part (`crates/core/src/multipart/commit.rs:1550-1552`).
    That drain reads the pre-mark as another event's mark and overwrites it with its own
    (`crates/custodian/src/retirement/marks.rs:300-310`, `:455-461`) before the record naming
    the position goes. On those outcomes the stale mark is short-lived and does not lead to the
    reclaim below. The rule still applies to them, and S1(b) checks it before the drain runs.
  - **The reclaim.** Complete publishes the part, and the records drain retires its `part:`
    records. The committed map then names the position, under a mark whose event names no
    retirement (`crates/core/src/metadata/orphan.rs:119-135`: a repoint pre-mark's nonce is not
    a token). A later Complete supersedes the object and writes no mark
    (`crates/core/src/multipart/complete.rs:1903-1915`). GC finds the stamp aged past grace and
    no retirement to wait for (`crates/custodian/src/gc.rs:693-715`, `retirement_draining`
    `:768-774`). It reclaims the fragment before the retirement drain marks it, inside the
    superseded generation's reader grace. This is C-1's forbidden outcome, reached on `main`
    with no restore and no older custodian.
  - **The committed path already keeps this rule.** "A position the placement already names is
    never marked" (`crates/custodian/src/premark.rs:34-49`; the in-place arm at `:478-484`;
    #1084, `a5f076a`, whose round 2 hit the same regression on the committed path). #1084 moved
    the staged re-place onto the shared destination choice (`premark::choose`) but left its
    in-place pre-mark as it was.
  - **Why #1083 needs it.** #1083's orphan-identity marker certifies once and is not re-checked,
    so it rests on no writer leaving a mark on a position a placement still names. #1083's
    iteration-9 review reproduced the reclaim through this writer after certification: two
    in-place rebuilds of one RS(2,1) chunk lost their adoptions, and after the supersede GC left
    1 of 3 fragments of a k=2 chunk (`results/issue_1083/iteration-v9/SUMMARY.md` §5).
- **Success criterion:** A NEW test file, `crates/custodian/tests/staged_in_place_marks.rs`.
  - **Setup.** Every step goes through `reconcile_step`. A reconstruction step carries the
    reconstruction context and no reaper, as `staged_repair.rs`'s fixture does (`:633-663`). With
    no reaper the retirement leg runs after reconstruction (`reconciliation.rs:264-269`), so
    such a step also runs both drains. A GC-only step carries the GC context alone, as the
    deployed loop builds it (`crates/server/src/custodian.rs:917`), so no drain runs.
  - **Stores.** Use `RedbMetadataStore::in_memory()` and a placement-aware chunk-store double.
    Mirror `crates/custodian/tests/staged_repair.rs`'s `Fixture` for the staged part, its
    `when_a_write_is_stored` hook, and its store wrapper. Test files share no module, so copy
    what you need.
  - **Production paths.** Uploads, publications and supersedes go through production functions:
    `stage_part`/`commit_part`, `complete_upload`
    (`crates/core/src/multipart/complete.rs:1527`) and `abort_session`
    (`crates/core/src/multipart/abort.rs:302`).

  The file shows all of the following.
  - **(S1) No mark outlives an interrupted in-place rebuild.** Set up an `Open` upload's
    committed part that loses one fragment from a server that is still up, so reconstruction
    rebuilds it in place (mirror `a_fragment_lost_from_a_live_server_is_rebuilt_in_place`,
    `staged_repair.rs:2383`). The move stops after the write lands and before the adoption
    commits. One case each:
    - (a) a production Complete publishing the part lands between the write and the adoption
      (the hook of `a_session_fenced_between_the_write_and_the_adoption_strands_nothing`,
      `staged_repair.rs:943`);
    - (b) a production Abort in the same place;
    - (c) the adoption commit fails, through a store fault in the test's store wrapper;
    - (d) the step stops at the adoption, dropped while held there, as
      `move_destination_marks.rs`'s `Interrupt::Crash` does (`:2183-2193`);
    - (e) a stale mark is planted on the in-place position first, then (c) runs: one run with a
      legacy mark, one with another move's structured mark.

    In every case:
    - **before any drain runs**, the in-place position holds no `orphan:` key. Read it inside
      the `when_a_write_is_stored` hook, which is synchronous, through the test's store wrapper
      (as `staged_repair.rs:947-953` applies the fence there). The move's batch has committed and
      the write has landed,
      and in (a) and (b) the hook has not yet committed the Complete or Abort. In (e) this means
      the planted stale mark is already gone. This is the observation (b)'s red rests on (see
      Falsifiability);
    - the rebuilt fragment is on its server;
    - **no position of the chunk's placement holds this move's pre-mark or the planted stale
      mark**. In (a), (c), (d) and (e) no position holds any mark. In (b) the only marks are
      the ones Abort's teardown drain writes, naming its own obligation;
    - a step whose adoption lost does not report `Changed` (a store fault returns its error);
    - within the next steps the repair obligation drains, and no position of the placement
      gains any mark other than (b)'s teardown marks.
  - **(S2) The live gap, end to end.**
    1. Start from S1(a), and separately from S1(c) followed by a production Complete that
       publishes the part.
    2. Run reconstruction steps until the records drain has retired the part's `part:`/`psum:`
       records.
    3. Advance the clock past twice the grace window.
    4. Supersede the object with a production Complete.
    5. Run GC-only steps with the clock inside the supersede's grace: **no fragment of the
       superseded generation is reclaimed**.
    6. Run reconstruction steps, so the drain marks the superseded generation, then GC. Each
       fragment goes no earlier than the grace of its drain mark.

    Also run it with two in-place rebuilds of one chunk whose adoptions were lost one after the
    other (the #1083 iteration-9 probe).
  - **(S3) A mixed move.** A chunk missing two fragments: one is rebuilt in place, one is moved
    to a new server, and the adoption is lost. The new position holds the move's pre-mark, and GC
    reclaims what landed there after grace, as on the base. The in-place position holds no mark.
  - **(S4) What must not change.**
    - (a) A move to a new position still pre-marks it before the write, and its adoption
      consumes the mark.
    - (b) **A Complete landing before the batch of an all-in-place move** makes the batch lose,
      and nothing is written. The batch still commits the move's pins before any write, even
      when it marks nothing.
    - (c) A mark at the in-place position that changes after the move read it makes the batch
      lose, and nothing is written.
    - (d) An in-place write still carries the deadline `stamp + W_write`, fixed at the batch's
      own stamp (`staged_repair.rs:2383`'s `arrivals()` assertion).
    - The existing `staged_repair.rs` legs for new destinations, fences, GC racing the adoption
      and deadlines stay green **with their assertions unchanged**.
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian --test
  staged_in_place_marks`, over the in-memory redb store.
  - **On the base:** S1 is red in every case on the hook observation, because the `replace:`
    pre-mark stands on the in-place position from the move's batch onward. (a), (c), (d) and
    (e) are red on their final state too. **(b)'s final state is a base-green control:** with no
    reaper the retirement leg runs in the same step (`crates/custodian/src/reconciliation.rs:186-196`,
    `:268-270`), and Abort's teardown drain overwrites the pre-mark with its own mark
    (`retirement/marks.rs:300-310`, `:455-461`). So (b) is red only on the hook observation. S2 is
    red: GC reclaims at the supersede instant. S3 is red on its in-place assertion.
  - **S4 is green on the base by design.** It goes red under the mutations listed in
    Verification posture.
  - **The gate's dry run:** `engine/scripts/run-verify.sh --classify` on this child's file set
    (added: the test; modified: `staged.rs`, `staged_repair.rs`, `06-runtime-view.md`) returned
    `ADDED_TEST crates/custodian/tests/staged_in_place_marks.rs` and `CRATE crates/custodian`
    (2026-12-09).
- **Invariant to restore:** **C-1** (`docs/principles.md` §5 C-1, and its §6 row *Storage
  lifecycle / reclamation*). Every durable fragment is, at every instant, named by a record or
  evidenced for reclamation by a mark whose grace a reader can rely on.
  - **Here:** no mark outlives its event on a position a placement names, however the move ends
    (the movers' rule, `premark.rs:27-49`).
  - **What it binds:** every mover (committed repair and evacuation through `premark.rs`, and
    the staged re-place) and GC's keyed judgement, which trusts a mark's own stamp once its event
    names no live retirement. On `main`, only the staged re-place breaks it.
  - **Sources:** the maintainer's rule of 2026-07-25 (C-1); 0016 X47 (`0016:2587`) and the
    pre-mark rule (`0016:1285-1358`); decision 4's premise (`0016:1228-1282`); #1084's round 2;
    #1083's iteration-9 sign-off (2026-12-09).
  - **SELF-TEST:** guarding one module cannot satisfy it. GC's judgement, the publish and
    supersede paths and both movers all bear on it, and S2 checks the outcome through GC.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 1 of #1083's split. Child-2 (the rest of #1083) depends on it.
  **Intake-cap override:** the human's override of 2026-12-09 for #1083's split (top of
  `results/issue_1083/split-proposal.md`); `plan-cap --track alpha --need 2` read `room for 0`.
- **Surfaces:** data
- **Difficulty:** medium
- **Scope:** the staged re-place keeps, for a fragment rebuilt in place, the rule the committed
  movers keep:
  - whatever mark the position held goes before any write, conditional on that mark's exact
    bytes and on the batch's existing pins (session, part record, drain key);
  - no mark is written there, so the adoption has none to consume;
  - positions the move newly takes or vacates keep today's rule;
  - the move's batch still commits before any write and anchors the write deadline.

  Docs currency (`AGENTS.md:169-172`):
  - the module doc's sequence and its "no outcome strands a fragment" list (`staged.rs:12-46`);
  - `repair`'s doc and comments (`:454-466`, `:509-513`, `:585-595`);
  - `staged_repair.rs:2380-2382`'s doc comment ("the pre-mark goes on the fragment's own
    position"), with its assertions unchanged;
  - `docs/design/architecture/06-runtime-view.md:40`, which states the in-place rule for
    committed repair: one clause saying a staged part's re-place keeps it too.

  Out of scope:
  - **#1100** (an unreference stamped before the in-place batch and committed after it). Do
    states in `build-notes.md` whether it can reach the staged path. If it can, carry
    `deferred: #1100` as `premark.rs:51-58` does.
  - **#825** (settling aborted pre-marks).
  - **#1083's cleanup, marker and gate** (child-2).
  - **Any edit to proposal 0016** (the human's amendment); unlink and supersede routing (#1085);
    `Cargo.lock` and `deny*.toml`.
- **Repro instruction:** on `be363db`:
  1. Take `staged_repair.rs`'s `Fixture` with `Spec { placement: vec![0, 1, 2], ..}`, as at
     `:2383`: an `Open` upload's committed RS(2,1) part whose fragment 2 is lost from server 2,
     which is still up.
  2. Arm `fx.disk(2).when_a_write_is_stored(..)` to commit a production Complete of the
     upload, as at `:943-953`.
  3. Run the pass. After it, `orphan:2:<chunk>:2` holds `{t, "replace:<chunk>:<t>"}`.
  4. The next pass drains the obligation, and the mark stays.
  5. Then run S2's steps 2–5: GC reclaims the fragment at the supersede instant.
- **External dependencies:** `typos`, `docs-renderer`, `cmake (tikv-client build dep)`
  - The criterion needs only the base toolchain.
  - `typos` and `docs-renderer` cover the doc edits inside `cargo xtask ci`.
  - `cmake` is needed by the gating `host-tikv` row, which compiles the tikv tree on every
    Check.
- **Test file:** `crates/custodian/tests/staged_in_place_marks.rs`, a **NEW** file, not
  `#![cfg]`-gated. C4-verify treats an added `crates/*/tests/*.rs` as the per-fix
  discriminator, and the `--classify` dry run gives `ADDED_TEST` for it.
- **Verification posture:** default (a flippable test).
  - The file must compile against the base's public API: production functions, `reconcile_step`
    and its own doubles. Then C4-verify's red leg runs.
  - **Demonstrated reds** (required; one mutation each, recorded in `build-notes.md`):
    - the in-place pre-mark restored → S1 (the hook observation in every case, and the final
      state in all but (b)), S2;
    - a stale mark at the in-place position left rather than deleted → S1(e);
    - the deletion made unconditional (no exact-bytes precondition) → S4(c);
    - the batch skipped when it marks nothing → S4(b);
    - the rule over-applied, so no pre-mark at a new position → S3, S4(a);
    - the deadline taken from the pass's start → S4(d).
  - **Existing tests.** Name every test touched in `build-notes.md`. Only an assertion that a
    pre-mark stands on an **in-place** position may change, and only to "no mark". Never weaken
    any other assertion.
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  - **The staged re-place:**
    - `repair` (`crates/custodian/src/reconstruction/staged.rs:467`);
    - its pre-mark batch (`:509-531`);
    - the write gate and the refusals (`:533-583`; the `W_repoint` check at `:555`);
    - the adoption (`:596-632`), with the in-place skip at `:613-616`;
    - the full-redundancy drain (`:287-295`).
  - **Peer to mirror: the committed path.**
    - `premark::premark` (`crates/custodian/src/premark.rs:456`), with its in-place arm at
      `:478-484`;
    - `Destination::in_place` (`:425-430`);
    - `PreMarked::adopt`, which skips in-place destinations (`:536-538`);
    - the rule and why (`:27-49`);
    - its caller (`crates/custodian/src/reconstruction.rs:1333-1353`).
  - **Test peers:**
    - `staged_repair.rs:943` (the fence hook) and `:2383` (in place);
    - `crates/custodian/tests/move_destination_marks.rs:2165-2245` (D10a: in place, crashed or
      lost, then supersede and GC).
  - **GC:** the stamped arm (`gc.rs:693-715`) and `retirement_draining` (`:768-774`);
    `OrphanMark::retire_token` (`crates/core/src/metadata/orphan.rs:119-135`).
  - **Supersede:** `complete.rs:1903-1915`.
- **Prior-art check (triage cycles):** searched by path on `be363db` and in open and closed
  PRs (2026-12-09).
  - **Merged history:** the staged re-place came with #814 (`5377850`). #1084 (`a5f076a`,
    2026-11-25) gave the committed movers the in-place no-mark rule and left the staged
    re-place's in-place pre-mark unchanged; its only staged edits route destination choice
    through `premark::choose`. Nothing since touches `staged.rs`.
  - **Open PRs:** none touch `staged.rs`.
  - **Closed or rejected:** none for this path. #1083's iteration 9 found it (unpublished,
    `results/issue_1083/iteration-v9`).
  - **Related, distinct:** #1100 (in-place write behind a late-committing move) and #825.
  - The new test file does not exist on `main`.
- **Disposition hint:** fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response (2026-12-09, revision pass; the finding holds on `be363db` and is fixed in place). S1 now has a hook observation in every case: inside `when_a_write_is_stored`, before any drain runs, the in-place position holds no `orphan:` key. That reading is red on the base in all five cases. S1(b)'s final-state assertions are now labelled a base-green control, because with no reaper the retirement leg runs in the same step and Abort's teardown drain overwrites the pre-mark (`reconciliation.rs:268-270`, `marks.rs:300-310`, `:455-461`). The Defect's "Nothing removes it later" is narrowed to publication, fault, stop and may-have-landed outcomes. An Abort, a reaper fence and a re-upload (whose `{chunks}` obligation, `commit.rs:1550-1552`, re-marks the prior part) each replace the mark through their drain.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T5 Judgment — Add a seeded Tier-0 regression reaching in-place mark deletion and lost adoption through supersede/GC—current scripted coverage leaves this destructive concurrent branch outside the mandatory simulation proof (`AGENTS.md:203`, `crates/custodian/src/reconstruction/staged.rs:574`, `crates/dst/tests/custodian.rs:4621`).; **The new `in_place` check is wrong-index blind in tests: a mutant survives every test.** `crates/custodian/src/reconstruction/staged.rs:210-212` compares the destination with `placement[self.index]`. I swapped it for `placement.contains(&self.dserver)` ("the server is named for *any* fragment"). All 14 tests in `staged_in_place_marks.rs` and all 30 in `staged_repair.rs` still pass. The case this misses can happen: `premark::choose` gives fragment `i` the selector's `i`-th pick (`crates/custodian/src/premark.rs:282`). The selector orders free domains by (utilization, label) (`crates/core/src/placement.rs:293`) and has no preference for in place. Take RS(2,2) with placement `[0,1,2,3]`, where fragments 0 and 1 are lost from live servers 0 and 1, and server 1 is less used than server 0. Fragment 0 then goes to server 1 and fragment 1 to server 0. Both are **new** positions, and the correct code pre-marks them. Under the mutant neither is pre-marked, and the adoption pins and marks nothing for them. So a lost adoption leaves two written fragments that no record names and no mark covers, which is the stranding the module doc (`staged.rs:56-59`) says cannot happen. The existing swap leg (`staged_repair.rs:1200-1260`) uses dead servers 2/3 → new servers 4/5, so it never covers a destination the placement names for a different index. Fix: add a leg where two fragments lost from live servers swap servers, and assert the move's pre-mark stands at both positions when each write lands.; **The gating T4 DST (deterministic simulation) finding is real; don't wave it off as "mirrors the committed path".** The rubric's *Test fidelity* class asks that a new destructive or concurrent path land with seeded Tier-0 DST coverage. This diff adds an `orphan:` delete to the staged pre-mark batch (`staged.rs:574`). It also drops the only per-position mark pin from the in-place adoption (`staged.rs:660-664`): the adoption used to require the pre-mark bytes there. The one seeded staged re-place scenario, property 17, can never reach either arm. It is fixed at `REPLACE_PLACEMENT = [0, 1, 3]`, with fragment 2 lost from server 3 (out of the fleet) and always re-placed on server 2 (`crates/dst/tests/custodian.rs:4612-4621`, `:4663`). An in-place variant (fragment 2 lost from a live server 3 still in the fleet, with the fence at a seed-chosen point) plus an end-state check that "no position the part record names carries a mark" would cover it. If the human would rather decline it, that needs a tracking issue (rubric: *Out of scope*), not silence.; (nit) **A stale assertion message.** `crates/custodian/tests/staged_repair.rs:2406` still says "the pre-mark is consumed and nothing is marked vacated". There is no pre-mark on that in-place position any more. The doc comment above it (`:2378-2381`) was updated; the message was not. Changing the message text leaves the assertion itself unchanged, so the brief's "assertions unchanged" rule still holds.; `crates/custodian/src/reconstruction/staged.rs:574`: Add seeded Tier-0 coverage for the new in-place mark deletion and adoption behavior. The added regressions use scripted Tokio/redb interleavings (`crates/custodian/tests/staged_in_place_marks.rs:1043`); the existing seeded staged-replace scenario loses fragment 2 from server 3 and adopts it on server 2 (`crates/dst/tests/custodian.rs:4901`, `crates/dst/tests/custodian.rs:5059`), so it never exercises this branch. Extend that campaign with an in-place destination, a stale mark, and racing fences/GC, asserting that a position still named has no stale mark and survives reader grace. The rubric requires seeded coverage for a new destructive/concurrent path. This consolidates the three duplicate findings in the frozen T4 batch-review log.; **Missing seeded abuse-case coverage for in-place mark deletion.** `crates/custodian/src/reconstruction/staged.rs:574` adds conditional deletion of GC evidence, and `crates/custodian/src/reconstruction/staged.rs:660` skips the in-place adoption's mark guard. The new stale-mark and reader-grace regressions are scripted Tokio/redb tests (`crates/custodian/tests/staged_in_place_marks.rs:1063`, `crates/custodian/tests/staged_in_place_marks.rs:1187`). The existing seeded staged-replace campaign starts with placement `[0, 1, 3]` and adopts `[0, 1, 2]`, so it never exercises these in-place branches (`crates/dst/tests/custodian.rs:4621`, `crates/dst/tests/custodian.rs:5059`). Add a seeded Tier-0 case that demonstrably reaches an in-place rebuild over a stale mark, varies fencing/adoption interruption, then publishes, supersedes and runs GC; assert the named position loses its stale mark and every fragment survives the reader-safe grace. This is the missing verification for **§14.5 Premature GC of a still-referenced fragment**, **§14.6 old-version reader protection**, and **§14.7 Premature GC**, also required by the standing test-fidelity rubric.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
