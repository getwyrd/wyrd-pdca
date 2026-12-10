# Result — issue 1176 / orphan-identity-cleanup-gate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: GC trusts a fragment's `orphan:` mark to name the event that last unreferenced it.
  - **The gap.** For a mark whose stamp has aged past grace, GC asks only whether *that mark's*
    event's `retire:bytes:` obligation is still present: the stamped arm of `judge`
    (`crates/custodian/src/gc.rs:693-715`, keyed lookup at `:702`) and `retirement_draining`
    (`:768-774`). A legacy mark names no event at all.
  - **What 0016 requires.** That keyed lookup is allowed only after a one-time cleanup has
    removed stale marks (marks older than their fragment's latest unreference) and recorded its
    completion durably. Until then GC must treat every mark as protecting (`0016:1251-1282`,
    X111 `0016:2650`). The base has no cleanup, no marker and no gate.
  - **A live gap on the base.** Multipart Complete supersedes a prior generation by installing
    one `retire:bytes:g:<inode>:<version>` obligation, which the drain marks later. That
    unreference writes no marks (`crates/core/src/multipart/complete.rs:1903-1915`; `superseded`
    called at `:1880`, defined at `:1963`). A fragment of that prior that carries a stale mark
    (from a restored image, an older custodian, or a move) is reclaimed on the stale stamp before
    the drain marks it, inside the grace a reader of the prior generation relies on.
- Success criterion: A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
  - **Setup.** Use `RedbMetadataStore::in_memory()` (`crates/metadata-redb/src/lib.rs:159`),
    with `.with_scan_cap(n)` (`:173`) where a leg says so, beside a placement-aware chunk-store
    double.
  - **Every pass goes through `reconcile_step`**, with the contexts the deployed loop passes: the
    reconstruction context at `crates/server/src/custodian.rs:791` and the GC context at `:917`,
    both through `reconcile_pass` (`:400`); the reaper as `reaper_pass` (`:508`) passes it.
  - **Production paths.** Objects are written, superseded and published by
    `wyrd_core::write::commit_create`/`commit_overwrite` (`crates/core/src/write.rs:271`,
    `:323`), `wyrd_core::metadata::unlink` (`crates/core/src/metadata/ops.rs:133`), and
    `complete_upload` (`crates/core/src/multipart/complete.rs:1527`). Restores go through
    `reconcile_after_restore` (`crates/custodian/src/restore.rs:598`).
  - **Terms.**
    - "Stale mark": a legacy mark stamped long before the test's clock, planted the way a
      restored image or an older custodian leaves one.
    - "Before the drain": GC-only passes (no reconstruction context, so no drain and no cleanup),
      with the clock past the stale stamp's grace.
    - "Full pass": one step with the reconstruction context (cleanup, reaper, drain), then one
      with the GC context.
    - "Refusing reaper": the store's `mpuctl` record (`MPUCTL_KEY`,
      `crates/core/src/multipart/keys.rs:346`) names another profile, so every step's reaper
      answers `Reaped::Refused` (`crates/custodian/src/reconciliation.rs:279-282`). It holds the
      session leg and the marking (`retire:bytes:`) drain, **not** the records
      (`retire:records:`) drain (Design, *Dispatch*).

  The file shows all of the following.

  **(G) The gate.**
  - (G1) With no valid marker, GC reclaims no marked fragment, whatever the mark's age or shape.
    A stale mark on an unreferenced fragment is held.
  - (G2) The base's live gap. A committed flat object, one of whose fragments carries a stale
    mark, is superseded by a production Complete. GC-only passes before the drain reclaim
    **none** of its fragments. Then full passes run: the cleanup writes the marker, and the drain
    marks every fragment of the prior. GC reclaims each one only after the grace those marks
    start, and all are gone at the end. The same holds for a segmented prior.
  - (G3) With a valid marker, and the clock one grace window past the instant it certified, GC's
    keyed lookup works as on the base.

  **(V) The proof after certification** (#1083's iteration-9 sign-off; child-1 is in the base).
  - (V1) **A lost in-place adoption after certification leaves nothing GC can misjudge.** This
    is the iteration-9 probe, on production paths only, with no mark planted.
    1. Run full passes until the marker is written, then advance the clock one grace window.
    2. Commit a part of an `Open` upload with production `stage_part` and `commit_part`. Lose a
       fragment of its RS(2,1) chunk from a live server. From here on the reaper refuses: that
       keeps the reaper from ending the upload, and later holds the marking drain.
    3. A step's reconstruction rebuilds the fragment in place, and its adoption is lost.
       - Run 1: through the test store's adoption-commit fault, for two fragments of the chunk,
         one after the other (the iteration-9 probe).
       - Run 2: through a production Complete that publishes the part between the write and the
         adoption, for one fragment.
    4. The next step finds the chunk whole and drains the repair. **No `orphan:` key exists at
       any position of the part's placement**, and the marker is still valid.
    5. Publish the part with `complete_upload` (where step 3 did not). Run steps until the
       records drain has retired its `part:`/`psum:` records.
    6. Advance the clock by twice the grace window. Supersede the object with a production
       Complete.
    7. Run GC-only passes before the marking drain, inside the supersede's grace: **no fragment
       of the superseded generation is reclaimed**. Then end the refusal: each fragment is
       reclaimed no earlier than its drain mark's grace.

    Writer-premise red (Falsifiability): on this child's candidate with child-1's `staged.rs`
    change reverted, step 1 passes and step 4 fails (this move's `replace:` pre-mark stands).
    With step 4's assertion disabled there, step 7 fails: GC reclaims both fragments at the
    supersede instant, leaving 1 of 3 fragments of a k=2 chunk
    (`results/issue_1083/iteration-v9/SUMMARY.md` §5).
  - (V2) **A lost in-place adoption holds no lap.** This replaces iteration 9's `Open`-upload
    residual test.
    1. Before certification, under a refusing reaper, an `Open` upload's in-place rebuild loses
       its adoption (store fault). The upload stays `Open`; nothing aborts it.
    2. Commit a plain object and `unlink` it.
    3. Run full passes. Expected: the marker is written within a stated number of steps, and the
       plain object's fragments are reclaimed no earlier than their mark's grace and the
       marker's certification plus one grace window.

    Writer-premise red (Falsifiability): on this child's candidate with child-1's `staged.rs`
    change reverted, step 3 fails on certification progress. No marker is written within the
    stated steps, and every lap reports **blocked**, naming the upload's part record.

  **(D) Dispatch.** The cleanup and the records drain do not depend on the reaper.
  - (D1) **A reaper refusal does not stop the cleanup.** Under a refusing reaper, full passes
    still write the marker. Then a production `unlink` marks an object's fragments, and GC
    reclaims them once their grace and the marker's grace delay have both passed. Red on the base
    (no cleanup) and with the cleanup inside the retirement leg.
  - (D2) **The no-fleet step is as on the base.** A step with the reaper and no reconstruction
    context (the arm at `reconciliation.rs:200-215`, which the operator one-shot and the
    no-fleet loop run, `crates/server/src/custodian.rs:752-771`) does three things as on the
    base:
    - it runs no cleanup, writes no record of this child, and answers as on the base;
    - under a refusal, with a `retire:records:` obligation present, it **leaves the store
      byte-identical**;
    - `profile_mismatch_signals_and_mutates_nothing` and
      `lost_ledger_signals_and_mutates_nothing` (`crates/server/tests/multipart_reaper.rs:809`,
      `:858`) stay green unchanged.
  - (D3) **A cleanup fault costs the step nothing else.** Inject a store fault on the cleanup's
    own record read. That step's reconstruction, reaper and retirement work are still done. The
    step returns the error, and the next step's cleanup resumes from what was last stored.
  - (D4) **A refusal does not hold the marker through a published upload's leftover records.**
    1. Commit a plain object with `commit_create`. Publish a one-part flat upload under a new key
       with `complete_upload`, naming every part. It installs only its
       `retire:records:s:<id>:<E>` `{parts}` obligation (`complete.rs:162`).
    2. The reaper refuses from here on.
    3. `unlink` both objects.
    4. Run full passes, advancing the clock one grace window after each.

    Expected:
    - the records drain retires the upload's `part:`/`psum:` records while every reaper refuses;
    - the marker is written within a stated number of steps;
    - both objects' fragments are reclaimed, each no earlier than its own unlink mark's grace and
      the marker's certification plus one grace window;
    - every reconstruction step answers `Blocked`;
    - the upload's `mpu:` record is byte-identical after every step.

    Repeat it with a production overwrite of the published object instead of its unlink. Red on
    the base, and with the records drain only inside `if reap(...)` (`reconciliation.rs:189`).
  - (D4b) **Nor through an ended upload's leftover records** (rebased: a planted mark, no longer
    the in-place rebuild).
    1. An `Open` upload has a committed part. Plant a stale legacy mark on one of its fragments,
       as a restored image leaves one.
    2. The reaper refuses from here on.
    3. End the session with the production Abort, `abort_session`
       (`crates/core/src/multipart/abort.rs:302`). The part record stays. The only obligation
       owing it is Abort's `retire:bytes:` `{session, all}`, whose drain the refusal pauses.
    4. Commit and `unlink` a plain object. Run full passes, advancing the clock one grace window
       after each.

    Expected:
    - the marker is written within a stated number of steps;
    - the plain object's fragments are reclaimed no earlier than their mark's grace and the
      marker's certification plus one grace window;
    - the part's fragment is never reclaimed while the refusal lasts;
    - when the refusal ends, the teardown marks the position before it deletes the record, and GC
      reclaims the fragment no earlier than that fresh mark's grace.

    Repeat it with a production Complete that leaves the part **unnamed**, instead of the Abort
    (`unnamed_parts`, `crates/core/src/multipart/retire.rs:1271`, installed at
    `complete.rs:1192`). Red on the base, and with the record kept in the staged class.

  **(J) The per-mark rules** (Design, *Precedence*). One case each, every one on the real fixture.
  - (J1) A committed reference with a trusted placement: the stale mark is dropped, on a flat and
    on a segmented committed object.
  - (J2) A pending `retire:bytes:` obligation names the position through a trusted placement (a
    flat and a segmented generation from the production Complete, with the drain held). The
    stale mark is dropped. The drain then marks the position, and GC reclaims nothing before
    those marks' grace.
  - (J3) Staged namers. `StagedSet` keeps every surviving part whatever its session's phase
    (`gc.rs:1436-1450`), so there is one fixture per state.
    - (J3a) Only the staged class names the position: an `sidx:` entry, or an unpublished
      part's `part:` record, each under a **planted** stale mark (rebased: child-1 removed the
      in-tree writer). The mark is left, and the lap reports **blocked**, naming the record.
    - (J3b) The part is published, and its `part:`/`psum:` records await the records drain. The
      committed map and the staged class both name the position. Staged outranks: the lap
      reports **blocked**, naming the part record, never a drop. Hold the records drain **without
      the reaper**: use a store that fails that obligation's records-step commit
      (`crates/custodian/tests/multipart_retirement_drain.rs:1728-1746`), or iteration 9's
      `Rig::hold_records`.
    - (J3c) After the records drain retires those records (`parts_step`,
      `crates/custodian/src/retirement.rs:1028-1058`), only the committed map names the position
      through a trusted placement. The mark is **dropped**, and the lap can write the marker.
    - (J3d) **An ended upload's part record is its teardown obligation's namer.** Put a stale
      legacy mark on a fragment of a part owed by a present `retire:bytes:` obligation: Abort's
      `{session, all}`, or a Complete's `{parts}` for a part it left unnamed. One fixture each,
      with the drain held.
      - The mark is **dropped**, and the lap can write the marker. GC reclaims nothing under the
        part record, and after the drain runs, nothing before the drain's mark's grace.
      - Controls that stay **blocked**: the same mark under an `Open` upload's record (J3a),
        under a published part's record (J3b), a `reclaiming` mark under the ended upload's
        record (J5), and that record with an untrusted placement (J4).
    - At no step is a fragment reclaimed before the grace of the evidence it then has.
  - (J4) A placement the walk cannot trust names the chunk whole: a committed map with a
    wrong-length placement, or an undecodable `sidx:` entry. The lap blocks, never drops. An
    obligation-side whole-chunk namer blocks too.
  - (J5) A `reclaiming` mark.
    - Under a committed or staged reference, or a whole-chunk namer, it is **blocked** and named
      for a human. The marker is not written while it stands.
    - Under pending obligations only, or under nothing, it is left and does not block. GC finishes
      it once the gate opens, and never with the clock before the marker's certification instant
      plus one grace window.
    - (J5a) **Committed, then superseded, before the cleanup finishes.**
      1. Plant a `reclaiming` mark on one fragment of a committed flat object.
      2. A lap blocks, naming it.
      3. A production Complete supersedes the object.
      4. Run full passes until the marker is written at instant `C`, which is after the
         supersede.
      5. Every GC pass before `C + grace` leaves the fragment; a pass at or after `C + grace`
         finishes it. The drain then completes, and the obligation goes.
      6. The fragment is never reclaimed before `supersede + grace`.
      7. **Supersede inside the certifying step.** After step 2's block, start a fleet step with
         `now_millis = t0`. Inside it, before the cleanup reads its classes, advance the
         reconstruction context's `ManualClock` to `t1 > t0` and run the Complete supersede (for
         example at the step's first read of `MPUCTL_KEY`, `crates/custodian/src/reaper.rs:434`).
         That step's lap certifies. GC passes at `t0 + grace` and at `t1 + grace − 1` leave the
         fragment, and a pass at `t1 + grace` finishes it.

      Run the same sequence for a segmented object.
    - The iteration-2 cycle (of #1014) completes within a stated number of passes. It starts
      from a production Complete's generation obligation, a legacy-origin `reclaiming` mark on
      one of its fragments, and the production post-restore pass. Alternating passes write the
      marker, GC finishes the reclaim, the drain completes, and the obligation is gone.
  - (J6) A structured mark whose own obligation is present.
    - It is left byte-identical, and does not block on its own obligation's position.
    - It is **blocked** when the committed class, the staged class, or **another** obligation
      (including through that obligation's staged records) also names the position. Each such
      case is then run through a Complete supersede and GC before the drain, to show no reclaim.
    - (J6a) **The own-obligation exemption is exact.** Only the staged records the mark's own
      payload owes are exempt: the residue through `{session}`, and part `n` through `{parts}`
      holding `n`, or through `all`. Two cases, each blocking and writing no marker, followed by
      GC before the drain reclaiming nothing:
      - the same upload: a `{parts: {1}}` obligation's mark on a position part 2's record also
        names;
      - another upload: upload A's `part:…:1` on the position where upload B's `{parts: {1}}`
        mark sits. The block names A's part record.
  - (J7) An undecodable mark is left and never acted on.
  - (J8) An unnamed mark is left: it is GC's ordinary input.

  **(R) Races.** Each drop requires the bytes it judged by.
  - (R1) A wrapper pauses the cleanup between its reading and its drop commit, and runs a
    production inline `unlink` of the object (gate closed). Then it lets the drop commit. The
    drop fails, the unlink's mark survives, and the fragments go only after its grace. Repeat with
    an overwrite, and with a production Complete superseding the object.
  - (R2) **A leave verdict never rests on a torn reading.**
    - Fixture: a stale legacy mark on a fragment of an unpublished part.
    - Once the cleanup has read the window's marks, at the first page read of **each** class's
      prefix in turn (`sidx:`/`part:`, `inode:`, `retire:bytes:`; one run per class), run the
      production Complete that publishes the part, then the records drain's deletes of its
      `part:`/`psum:` keys. Then let the read proceed.
    - Every run ends with the mark **dropped** (seen as committed) or the lap **blocked** (seen
      as staged). It never ends with a marker written over the mark still in place. A Complete
      supersede and GC before the drain then reclaim nothing.
    - Repeat it with `with_scan_cap` small enough that each class is read in several pages,
      interleaving at a page boundary inside each class.
  - (R3) **A namer moves before the drop's commit.** Between the class reading and the drop
    commit, the wrapper replaces the inode the drop judged by (a production overwrite naming
    other chunks). The drop fails, and the fragment is reclaimed only after the overwrite mark's
    grace.

  **(K) Completion and its bound.**
  - (K1) A lap meets one unreadable record. One fixture each:
    - an inode;
    - a `seg:` record that does not decode;
    - a segmented map whose `seg:` extents disagree with the root
      (`ChunkMapError::SegmentBoundsMismatch`, `crates/core/src/metadata/chunk_map.rs:311`,
      raised at `crates/core/src/metadata/resolve.rs:363-368`);
    - a `seg:` index gap (`SegmentAbsent`, `chunk_map.rs:301`, raised at `resolve.rs:355-360`);
    - a `part:` record, an `sidx:` entry and a `retire:bytes:` obligation;
    - an obligation whose positions cannot be established.

    Each lap reaches the end, writes **no** marker, and reports a typed blocked outcome naming
    the record. After repair, a later lap completes. For the bounds case, also repair the map,
    supersede it with a production Complete, and run GC before the drain: nothing reclaimed.
  - (K2) A lap interrupted mid-way writes no marker. A pass whose lap state moved under it
    writes nothing. A block early in a lap stops the marker at that lap's end, across a window
    boundary.
  - (K3) **The lap finishes in a bounded number of passes, independent of the namespace's
    size.**
    - Store: committed inodes past the scan cap, and a ledger of more than one window.
    - Every pass, inline deletes and overwrites add marks (gate closed) **ahead of the lap's
      position, at a fixed `a` per pass with `a < W`** (for example `a = W/2` under a lowered
      window). `build-notes.md` states `a` and `W`.
    - The marker is written within Do's stated bound, ⌈L / (W − a)⌉ passes plus its constant.
    - Run it at two namespace sizes, the second at least four times the first: the number of
      passes to the marker is the same.
    - The window may be pinned by a literal, as `crates/custodian/tests/gc_ledger_walk.rs:85-87`
      pins GC's, or lowered in an inline unit test; `build-notes.md` says which.
  - (K4) Diagnostics are bounded. Of 40 unreadable records, all are counted, and at most a
    stated number are named (unit test). The exported block counter counts every block,
    regardless of the name cap.

  **(W) The walk's position and lap state.**
  - (W1) A stored position that is not a canonical `orphan_key` the walk could have judged
    restarts the lap and never writes the marker: `{"after":"ff"}`, `orphan:~`
    (`6f727068616e3a7e`), `orphan:\xff`, a truncated key, an over-long key. So does a lap-state
    record that does not decode exactly, or names an impossible state; it never panics. Each case
    is then run through a Complete supersede and GC before the drain: nothing reclaimed.
  - (W2) Malformed ledger keys (under `orphan:`, not spelled by `orphan_key`) never pin the
    walk, including one that ends a window. Successive passes advance past them or report blocked
    naming them. Assert progress across passes.

  **(P) Bounded reads and state.**
  - (P1) The lap completes on a store whose `inode:` count, staged-record count and `retire:`
    count each exceed the scan cap.
  - (P2) **The pass's whole retained state is bounded.** Many obligations naming one marked
    position, many staged namers of one position, and many unrelated segmented obligations beside
    a fixed or empty window: neither the evidence nor any auxiliary index grows with their number
    (a test-visible count or a unit test).
  - (P3) **One reading per class per pass.** Count the cleanup's own reads in one pass (an
    inline unit test over a counting store, or a step whose other legs' reads the wrapper tells
    apart; `build-notes.md` says which).
    - No key under `sidx:`, `part:`, `inode:`, `seg:` or `retire:bytes:` is handed out twice,
      except the shared resolver's documented root re-read (`resolve.rs:371-380`).
    - At most one window of `orphan:` entries is handed out.
    - Total reads stay within Do's stated linear bound, including in a pass where two drops lose
      their commit.

  **(T) Restore.**
  - (T1) Write a marker, then run the production post-restore pass with stale marks planted the
    way a restored image carries them. The marker reads as **not** valid, GC holds every mark,
    and the cleanup walks again and writes a marker valid for the new fence generation.
  - (T2) A restore's `open_generation` (`crates/custodian/src/restore.rs:918-934`) landing
    between the certifying pass's reads and its marker commit makes that commit fail. The same
    holds when the clock repeats: pass A pauses before its marker commit, the same backup is
    restored again, and pass B begins a lap at the same `now_millis`. A's commit still fails, and
    a later Complete supersede and GC keep the fragment.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - a one-time cleanup of stale `orphan:` marks, with the walk and per-mark rules in Design;
  - its durable completion marker, and the marker's validity (completion, restore);
  - GC's conservative behaviour until a valid marker is observed, and for one grace window after;
  - the deployed dispatch, on the reconstruction input, whatever `reap()` answered: the cleanup,
    as its own leg, and **the records drain** (the ledger walk's `retire:records:` steps). The
    session leg and the marking drain stay behind the refusal, and the no-fleet arm is unchanged;
  - the docs and doc comments in Design, *Docs currency*.

  Out of scope:
  - **the staged re-place** (`crates/custodian/src/reconstruction/staged.rs`): child-1;
  - **a continuous post-certification sweep** (the iteration-9 sign-off: it only narrows the
    window and costs every pass for good) and any re-walk triggered after certification other
    than by a restore;
  - **any edit to proposal 0016 or an ADR**: the writer-rule amendment is the human's, through
    the design-doc process;
  - unlink, supersede or Complete routing (#1085); repair and evacuation destination marks
    (#1084, merged);
  - **the expired-lease arm** (`gc.rs:721-748`), declined with #1085. The drop site carries
    `// deferred: #1085`;
  - the reaper's pass, its profile check, and the operator one-shot's behaviour and exit status
    (D2). Running the session leg or the marking drain under a refusal is out of scope too;
  - GC cancelling a `reclaiming` mark under a live reference (such a mark blocks, J5);
  - a canonical-but-wrong stored position (the docs say it is not detected);
  - the fragment-less sweep (`gc.rs:903-960`), and making GC's own `inode:` read page-wise
    (`gc.rs:1241`);
  - seeded DST (#660), `Cargo.lock` and `deny*.toml`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (76 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 309 mutants tested in 71m: 264 caught, 38 unviable, 7 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1176/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.70s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1176 fix for premature GC from stale orphan identities passes technical review; prior-art confirmation and rollout fitness remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The cleanup, certification delay, refusal behavior, and post-certification writer premise have explicit, falsifiable acceptance cases (`brief.md:55`, `brief.md:359`, `brief.md:442`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the production fix while retaining its test produced 74 runtime failures and 2 passes, including premature reclamation in G1/G2 (`reviewer-evidence/red.log:577`; `crates/custodian/tests/orphan_identity_cleanup.rs:1516`). |
| C3 Change | PASS | The changed production paths address stale-mark reclamation and preserve the specified refusal/no-fleet boundaries; all 27 destination blobs still match the patch after restoration (`crates/custodian/src/gc.rs:704`, `crates/custodian/src/reconciliation.rs:209`; `reviewer-evidence/target-integrity.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the fix yields 76/76 regression passes; 46 focused unit tests and the 204-test instrumented selection also pass; the full-CI snapshot caveat is adjudicated below (`reviewer-evidence/restored-green.log:83`, `reviewer-evidence/unit.log:53`, `reviewer-evidence/coverage.log:279`). |
| C5 Causal adequacy | PASS | Conditional drops remove stale evidence, and certification plus grace protects supersedes observed during cleanup; post-certification lost-adoption cases pass against the actual prerequisite writer (`crates/custodian/src/orphan_identity.rs:750`, `crates/custodian/src/orphan_identity.rs:1882`, `crates/custodian/tests/orphan_identity_cleanup.rs:1717`). |
| T1 Structure | PASS | Cleanup depends on trait/core seams and the shared resolver; records-only retirement cannot plan marking work without the required context (`crates/custodian/src/orphan_identity.rs:1469`, `crates/custodian/src/retirement.rs:755`). |
| T2 Shape | PASS | Persisted values require canonical decoding, unreadable reference evidence prevents certification, and the living architecture documents the new records and operational behavior (`crates/custodian/src/orphan_identity.rs:332`, `crates/custodian/src/orphan_identity.rs:750`, `docs/design/architecture/06-runtime-view.md:92`). |
| T3 Runtime | PASS | Executed tests cover paging, retained-state bounds, bounded clean-lap progress, refusal progress, and restore races; the stated progress bound explicitly requires arrivals below the window size (`crates/custodian/src/orphan_identity/tests.rs:637`, `crates/custodian/tests/orphan_identity_cleanup.rs:5104`, `crates/custodian/tests/orphan_identity_cleanup.rs:5505`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged/closed/rejected prior-art disposition — the brief records that search, but this artifact-only target has one synthetic commit and no remotes or closed-work records to independently settle it (`brief.md:601`; `reviewer-evidence/prior-art.log:1`). |
| T5 Judgment | PASS | The implementation stays within the accepted migration scope; the expired-lease and seeded-DST deferrals remain settled, and no new optional-capability probe masks a load-time cause (`brief.md:442`, `crates/custodian/src/orphan_identity.rs:119`, `crates/custodian/src/reconciliation.rs:230`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the rollout's global marked-GC pause and operational prerequisites — reclamation waits for an unblocked lap plus grace, progress requires arrivals below W, and certification relies on conforming writers and the post-restore procedure (`docs/design/architecture/06-runtime-view.md:92`, `brief.md:544`). |

No in-scope implementation defect was found. Source citations above are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory. The supplied target contains child-1's in-place writer change (`crates/custodian/src/reconstruction/staged.rs:569`), and the unchanged candidate passed V1/V2. The target's standing rubric was applied, including its settled-deferral and DCO rules. No `INTEGRATION.md` was present in the supplied target.

The independent regression result is a real runtime red→green, not a compile failure. Commands used `cargo test --offline -p wyrd-custodian --test orphan_identity_cleanup` with the production files stashed, then restored; the source was restored exactly. The focused cleanup units also passed. `cargo llvm-cov test -p wyrd-custodian --lib --test orphan_identity_cleanup` passed all 128 library and 76 integration tests. Their coverage includes 1,139 of 1,153 changed executable custodian production lines (98.79%); this is a scoped measurement, not a replacement claim for every changed crate (`reviewer-evidence/diff-coverage.log:1`).

The frozen gate rows support these dispositions:

- **C4-verify: PASS.** Its log shows 76 green tests, followed by 74 failures and 2 passes with production reverted, independently reproduced here (`gate-logs/C4-verify.log:10`, `reviewer-evidence/red.log:577`).
- **C4-ci: PASS on the frozen evidence; local full rerun has a target-state caveat.** The original run passed on its second attempt, including the pinned dependency audits (`gate-logs/C4-ci.log:7793`, `gate-logs/C4-ci.log:8060`). The independent target lacks the `.github/advisory-db` index gitlink: `git ls-files --stage -- .github/advisory-db` returns nothing, and the unchanged pin test fails for precisely that reason (`reviewer-evidence/ci.log:4401`; `xtask/tests/advisory_db.rs:65`). This also prevents the local dependency audit. It is not a patch defect or evidence of an unmet dependency in the original successful run. Independent spelling, docs lint/render, formatting, clippy, build, conformance, statics, dependency-direction, and DST checks passed. The full command exited 1 solely with the missing-gitlink test failure and the same missing-pin audit failure; the source and build toolchain were usable (`reviewer-evidence/ci.log:5083`).
- **C4-diff-cov: the frozen run is unverifiable, not green.** It records three V1/V2 failures showing the old in-place pre-mark behavior (`gate-logs/C4-diff-cov.log:109`, `gate-logs/C4-diff-cov.log:125`). That is consistent with a coverage checkout missing #1175; the log does not establish its exact base. The supplied target has the prerequisite, and the independent instrumented run above passes. No patch defect is inferred from that divergent checkout.
- **C5-mutants: retain the recorded timeout result.** The 71-minute campaign reports 264 caught, 38 unviable, and 7 timed-out mutants, with no reported survivor (`gate-logs/C5-mutants.log:13`). The timeout sites alter loop advancement/bounds; they do not demonstrate failure of the unmutated candidate. This campaign was not independently repeated, and timeouts are not counted as ordinary test catches.
- **T4-batch-review: PASS on the frozen evidence.** Three completed passes report no findings (`gate-logs/T4-batch-review.log:10`). This review independently examined the changed production paths and exercised their tests.
- **T4-contribution: N/A.** The artifacts are intentionally drafted later; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferral creates no human-clearance item.
- **host-tikv: PASS.** The frozen log compiles both feature selections (`gate-logs/host-tikv.log:210`); the independent TiKV and server clippy commands also completed successfully (`reviewer-evidence/tikv.log:102`, `reviewer-evidence/tikv.log:201`). The brief's named spelling, renderer, and compilation dependencies were exercised, not replaced with shims.

The prior-art investigation was run by affected production path, but only the synthetic base was available (`reviewer-evidence/prior-art.log:3`). The brief identifies merged work and rejected predecessor attempts; confirming their disposition remains the contribution decision above. For rollout fitness, evaluate the documented pause against the deployment's ledger size, mark arrival rate, available capacity, and restore procedure. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is appropriate follow-up for this custodian change (`AGENTS.md:79`); it is not an additional implementation finding.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1176 (orphan-identity cleanup, marker and GC gate)

Short version: I could not break the fix's core. The red→green proof holds, and the writer-premise
red for V1/V2 reproduces exactly as the brief says. The findings below are one design limit the
human should rule on (rollback / mixed versions after certification), three small test/doc fixes
the builder can make, and one gate-evidence gap (diff coverage never measured).

## What I re-ran (on a scratch copy of `$PDCA_TARGET`, toolchain present)

- **Writer-premise red, V1/V2 (reproduced, holds).** I reverted only child-1's in-place rule in
  `crates/custodian/src/reconstruction/staged.rs:567-576` (pre-mark every destination again) and
  `:660-664` (consume the in-place pre-mark in the adoption). Results:
  V1 (both legs) fails at `crates/custodian/tests/orphan_identity_cleanup.rs:1803`, with the
  `replace:…:10060000` pre-mark left at `(2, chunk 11000, index 2)`. With step 4's assertion turned
  off, V1 fails at `:1868` (step 7). The Fault leg reclaims both rebuilt fragments at the supersede
  instant, leaving 1 of 3 fragments of a k=2 chunk; the Publication leg reclaims one. V2 fails at
  `:1956`: no marker within 3 steps, and every lap is blocked naming `part:…:000001`. All three
  match the brief's Falsifiability text. The tests exercise the production paths (`reconcile_step`,
  `stage_part`/`commit_part`, `complete_upload`), not a copy of them.
- **Mutations I added. Each one is caught:**
  - the gate ignores the fence generation (`crates/custodian/src/orphan_identity.rs:568`) → T1 and
    K1 go red;
  - GC resumes `reclaiming` marks while the gate is closed (`crates/custodian/src/gc.rs:711`) →
    7 tests go red (G1, J4/J5, J5, J5a ×4);
  - the records drain runs on the no-fleet arm (`crates/custodian/src/reconciliation.rs:250`) →
    the D2 byte-identical leg goes red;
  - the cleanup runs on the no-fleet arm → both D2 legs go red.
- **CI's flaky first attempt is unrelated to this patch.** Attempt 1 failed in
  `wyrd-gateway-s3` (`a_bodyless_response_is_recorded_complete_not_aborted`,
  `gate-logs/C4-ci.log:2716`), a crate this patch does not touch.

## Findings

- NEEDS-HUMAN [human] — **A rollback or mixed-version leader after certification re-creates the stale marks the lap exists for, and nothing re-walks.**
  - **What the docs claim.** `crates/custodian/src/orphan_identity.rs:159-160` and
    `docs/design/architecture/06-runtime-view.md:92` call an older custodian's marks a
    "one-time population, which its own walk handles".
  - **Why that is not safe.** The architecture promises mixed-version operation across a
    one-version gap (`docs/design/architecture/08-crosscutting-concepts.md:81-83`). It already
    treats a downgraded custodian as a real case (`:87`). The custodian is one elected leader per zone,
    with leadership re-granted by election (`crates/custodian/src/leadership.rs:4-9`), so after a
    restart or failover the leader can be a binary of the previous release.
  - **Concrete failing case.**
    1. A #1176 custodian certifies the marker (`fence=none`).
    2. Leadership passes to a replica one release older. If #1175 and #1176 ship in the same
       release, that replica still has the old in-place pre-mark.
    3. Its staged in-place rebuild loses its adoption and leaves a `replace:` mark on a position
       the part record still names. This is exactly the mark my reverted run left.
    4. Leadership returns to a #1176 custodian. The marker is still valid, because
       `gate_open`/`run` check only the fence generation and the instant
       (`orphan_identity.rs:558-577`, `:655-667`). Nothing re-walks.
    5. A later Complete supersede lets GC reclaim inside the supersede's grace. That is V1's
       step-7 red: 1 of 3 fragments left of a k=2 chunk.

    Separately, while the older binary leads, its GC ignores the gate altogether.
  - **Decision needed.** The brief rules re-walk triggers out of scope, so this needs a human
    call. Options:
    - ship #1175 at least one release before #1176;
    - add a runbook step that deletes `custodian:orphan-identity-marker` after any custodian
      rollback;
    - at minimum, name this limit in the docs, as the restore-runbook dependency is named.

- NEEDS-HUMAN [impl] — **K3 does not keep its stated rate of new marks ahead of the lap, so it never tests the `a < W` bound under a steady load.**
  - **What the test assumes.** `crates/custodian/src/orphan_identity/tests.rs:586`
    (`K3_ADDED = 6`) and the bound at `:614` assume 6 marks land ahead of the lap's position on
    every pass. The brief's K3 asks for exactly that: "ahead of the lap's position, at a fixed `a`
    per pass".
  - **What actually happens.** Ledger keys sort as `orphan:<server>:<chunk>:<index>`
    (`crates/core/src/metadata.rs:89`). The added marks (chunks `1_000_000+n` and `5_000_000+n` on
    servers 0–2) sort before the stale ones (`9_000_000+n`) on each server, so once the lap passes
    a server, they land behind it. I instrumented the test: the marks added ahead of the lap were
    **6, 4, 2, 0** on passes 1–4, at both namespace sizes. The lap certified in 4 passes against a
    bound of 5. The test still passes, but under a falling rate, not the claimed `a = 6`.
  - **Fix.** Give the per-pass objects keys that sort after the lap's position every pass (for
    example, the highest server and chunk ids above the stale range), and assert how many land
    ahead of the stored lap position.

- NEEDS-HUMAN [impl] — **The premise's writer list cites a supersede function production does not use.**
  - **The mismatch.** `crates/custodian/src/orphan_identity.rs:137-139` names
    `commit_chunk_map_superseding` (`crates/core/src/metadata/ops.rs:253-298`) as the inline
    supersede. But the production overwrite, `write::commit_overwrite`
    (`crates/core/src/write.rs:323`, call at `:330`), calls
    `commit_chunk_map_superseding_leased` (`ops.rs:452-503`). In `crates/*/src`, the non-leased
    variant has only test callers.
  - **Impact.** The leased variant keeps the rule: it marks every prior fragment in the same CAS
    batch (`ops.rs:486-498`). So the premise holds. But the list the brief requires ("each with
    `path:line`") leaves out the writer that actually runs. The brief's own citation led the
    builder here.
  - **Optional.** `mark_orphaned` (`crates/custodian/src/gc.rs:390`, re-exported from `lib.rs:42`)
    is a public blind-put legacy-mark writer that is not on the list either. It has no production
    caller; naming it as test-only would close the list.

- NEEDS-HUMAN [impl] — **GC's outcome doc no longer matches its outcome.**
  - **The change.** The diff adds a new `Partial` cause, `sweep.gate_held`
    (`crates/custodian/src/gc.rs:560`).
  - **The stale docs.** `gc::reconcile`'s doc still defines `Satisfied` as "read the ledger to its
    end, lost no intent and no sweep…, reclaimed and swept nothing" (`gc.rs:419-428`).
    `Reconciled::Partial`'s list of GC causes (`crates/custodian/src/reconciliation.rs:49-63`) is
    also unchanged. A reader of either would expect a pass with due marks and no marker to answer
    `Satisfied`.
  - **Fix.** One sentence in each.

- NEEDS-HUMAN [human] — **This patch's diff coverage was never measured, and one gate claim overstates the red count.**
  - **Coverage.** C4-diff-cov is "unverifiable" because its coverage tree did not contain
    child-1. Under llvm-cov, V1 and V2 fail with the same messages as my child-1-reverted run
    (`gate-logs/C4-diff-cov.log:110-127`, the `replace:` pre-mark and "no marker within 3
    steps"). So that row ran on a base without #1175, not on `$PDCA_VERIFY_BASE`. This is not a
    defect in the fix. It does mean the row needs a re-run on the folded base before coverage can
    be cited.
  - **Red count.** `check-gates.json`'s C4-verify line says "76 test(s) ran red". The log shows
    74 failed and 2 passed on the base (`gate-logs/C4-verify.log`, final tally). The two are the
    D2 legs, which are "as on the base" by design. I confirmed both go red under the no-fleet
    mutations above. The red→green verdict stands; only the count is wrong.

## Attempted to refute; could not

- **The certification premise.** I listed every `orphan_key(` writer in `crates/*/src`. Each one
  keeps the rule:
  - inline unlink (`ops.rs:133-185`) and both supersede variants;
  - the committed in-place delete (`crates/custodian/src/premark.rs:478-485`);
  - the staged re-place (`staged.rs:567-576`) and the vacated marks (`staged.rs:665-677`,
    `premark.rs:538-563`);
  - the marking drain and the session leg;
  - restore marks, written only after `open_generation` (`crates/custodian/src/restore.rs:606`).

  No path shares chunks between objects: CopyObject is refused
  (`crates/gateway-s3/src/dispatch.rs:190-195`).
- **One clock (ADR-0009).** The GC gate compares the GC pass's `now_millis` with an instant
  stamped by the same `LoopClock` that `ReconstructionContext::clock` reads
  (`crates/server/src/custodian.rs:135-141`, `:718-723`, `:934`).
- **No busy loop from the new `Partial`.** The deployed loop ignores GC's outcome
  (`crates/server/src/custodian.rs:938`).
- **Restore ordering.** The post-restore pass opens the new generation before it writes anything
  (`restore.rs:606`) and runs no GC of its own, so a restored marker is never trusted inside that
  pass.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings identified in this diff on either advisory lens: introduced correctness bugs (including test fidelity), or actionable reuse, simplification, and efficiency improvements.

Reviewed against the read-only target source and frozen gate evidence. CI and red-to-green verification passed; diff coverage was unavailable because its test run failed. No tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, commit atomicity, restore-fence state and audit events. Boundaries: custodian (L4) maintenance authority over zonal metadata/coordination (L4/L5) and D-server deletion.

- **No security findings identified.** The patch strengthens **§14.5 Premature GC**: live-reference protection retains precedence (`crates/custodian/src/gc.rs:685`), and marked reclamation requires a valid, current-generation marker plus a full grace window (`crates/custodian/src/orphan_identity.rs:558`). Cleanup deletes require the mark, supporting records and lap bytes (`crates/custodian/src/orphan_identity.rs:1882`); certification also requires the restore fence (`crates/custodian/src/orphan_identity.rs:759`). No new fail-open path was found.
- **Abuse-case assertions remain meaningful (§14.6–§14.7).** Existing GC properties run with the gate open and retain their reference/grace assertions (`crates/dst/tests/custodian.rs:994`). New cases assert protection across supersedes during certification and repeated restores (`crates/custodian/tests/orphan_identity_cleanup.rs:3373`, `crates/custodian/tests/orphan_identity_cleanup.rs:5505`). The settled #1085 and #660 deferrals are not reopened.

Reading-only review; no builds or tests run. Frozen evidence reports CI passing and all 76 new integration tests passing, with 74 failing when production changes were reverted. Diff coverage remains unmeasured: its separate run failed V1/V2's three cases. No coverage percentage is claimed.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm the affected-path merged/closed/rejected prior-art disposition — the brief records that search, but this artifact-only target has one synthetic commit and no remotes or closed-work records to independently settle it (`brief.md:601`; `reviewer-evidence/prior-art.log:1`).
- [x] Validation — fitness-to-purpose — Accept the rollout's global marked-GC pause and operational prerequisites — reclamation waits for an unblocked lap plus grace, progress requires arrivals below W, and certification relies on conforming writers and the post-restore procedure (`docs/design/architecture/06-runtime-view.md:92`, `brief.md:544`).
- [x] **A rollback or mixed-version leader after certification re-creates the stale marks the lap exists for, and nothing re-walks.**
- [x] **K3 does not keep its stated rate of new marks ahead of the lap, so it never tests the `a < W` bound under a steady load.**
- [x] **The premise's writer list cites a supersede function production does not use.**
- [x] **GC's outcome doc no longer matches its outcome.**
- [x] **This patch's diff coverage was never measured, and one gate claim overstates the red count.**
- [x] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the shipped test did not pass under llvm-cov, so diff coverage was not measured
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance) FLAKY — first run fail, confirm re-run pass (attempts: fail → pass); recorded pass (both runs in gate-logs/C4-ci.log). Confirm the red sample was environmental, not the patch — xtask ci: all checks passed
- [x] **V1/V2's baseline and mutation instructions cannot establish the claimed regression.** `brief.md:358-361` says these legs are green on the base carrying child-1, and `brief.md:474` requires reverting child-1 “on a scratch copy of the folded base.” But V1 first requires writing the cleanup marker (`brief.md:98`), and V2 requires that marker to appear (`brief.md:124-126`). The brief itself says the base has no cleanup or marker (`brief.md:50`), and child-1's listed changes are the staged writer and its tests/docs (`brief.md:9-13`); the target dispatch likewise has no cleanup (`crates/custodian/src/reconciliation.rs:168-199`). Those tests cannot be green on that base, and a failure there cannot distinguish the writer defect from missing child-2 functionality. Specify the assembled child-2 candidate as the green tree, then revert only child-1's writer change on that candidate. Require V1's certification setup to succeed before the intended later assertion fails, and V2 to fail specifically on certification progress.
- [x] **The bounded-exit promise lacks a necessary workload condition.** K3 promises bounded completion under ongoing deletes/overwrites (`brief.md:304-310`), while Production reach gives `ceil(L / (W - a))` for a lap meeting no block (`brief.md:518-520`). The planned walk consumes at most W marks per pass and certifies only at the ledger's end (`brief.md:603-613`, `brief.md:648-651`). If new marks ahead of its cursor replenish at least W entries per pass, that bound is undefined or negative and reaching the end is not guaranteed—even without a blocked record. The target's advancing-window precedent stops at its budget (`crates/custodian/src/gc.rs:1955-1968`), and ordinary unlink adds marks independently (`crates/core/src/metadata/ops.rs:170-179`). Since marked GC remains stopped until certification, this is a missing operational limit. Qualify the guarantee with an explicit upper bound `a < W`, fix that bound in K3's workload, and state what completion requires when incoming work exceeds it; otherwise specify a finite lap boundary and its safety argument.
- [x] size backstop — this slice is behaving oversized: production logic is 180 KB, tests 410 KB (threshold 150 KB of logic); the mutation gate generated 309 mutants for the bundle diff (threshold 200). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Follow-up (sign-off): rollback/mixed-version leader after certification re-creates stale marks and nothing re-walks — decide release ordering (#1175 a release before #1176) or a runbook step deleting the cleanup marker after a custodian rollback; name the limit in the docs.
- Follow-up (sign-off): K3 does not hold a steady a=6 ahead of the lap (measured 6,4,2,0) — re-key the per-pass marks to sort after the lap position and assert the count ahead.
- Follow-up (sign-off): doc fixes — premise writer list should cite commit_chunk_map_superseding_leased (and name mark_orphaned as test-only); gc::reconcile and Reconciled::Partial docs should cover the new sweep.gate_held cause.
