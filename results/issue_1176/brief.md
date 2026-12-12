# custodian: orphan-identity cleanup pass, completion marker and GC's closed gate (636.6c-1, re-planned after #1083's split)

> Child 2 of 2 of #1083's split (2026-12-09). #1083 is child-1 of #1014's split, which is
> child-3 of #659 and slice 6 of #636. Do reads ONLY this file, plus the archived patch it names.
> Keep the `- **Label:** value` lines. The design is normative in proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`: decision 4's keyed protection
> and migration gate (`0016:1228-1282`), and X111 (`0016:2650`).
>
> **Base.** This child builds on the wave-1 line: `origin/main` @ `be363db` plus child-1 (the
> staged in-place rule: `crates/custodian/src/reconstruction/staged.rs`,
> `crates/custodian/tests/staged_repair.rs`, a new test file, and one clause at
> `docs/design/architecture/06-runtime-view.md:40`). Citations are verified on `be363db`.
> Child-1 moves no anchor outside `staged.rs`. Re-locate every anchor on the base you are given.
>
> **Start from #1083's iteration-9 patch:** `results/issue_1083/iteration-v9/patch.diff` (from
> this bundle, `../issue_1083/iteration-v9/patch.diff`). It passed `cargo xtask ci`, the per-fix
> red→green (74 tests) and diff coverage. Its sign-off found it sound except one design gap: a
> current writer, the staged in-place rebuild, left marks after certification. Child-1 closes
> that gap outside this file set. Keep iteration 9's design, its tests and the three fixes its
> round settled: the records drain under a refusal (D4), the ended-upload reclassification
> (D4b/J3d), and the certification instant read after the lap's last reading (J5a). Do not
> reopen them. Change only these five things:
> 1. add legs V1 and V2 (the proof after certification);
> 2. rebase J3a and D4b, and any other leg that used the staged in-place rebuild as a mark
>    writer, onto a planted stale mark;
> 3. drop the `Open`-upload residual and iteration 9's test that pins it (on its tree,
>    `crates/custodian/tests/orphan_identity_cleanup.rs:2686`); V2 replaces it;
> 4. correct the docs and doc comments (Design, *Docs currency*);
> 5. reconcile iteration 9's `staged_repair.rs` hunks with child-1's edits to that file.
>
> The full rationale of every settled rule (Design, Alternatives considered, Re-plan record) is
> in `results/issue_1083/iteration-v9/brief.md`. This brief keeps the rules and drops the history.

- **Slug:** orphan-identity-cleanup-gate
- **Track:** alpha
- **Kind:** enhancement (design proposal 0016, decision 4)
- **Size budget:** accepted. This is one outcome that cannot ship in parts: a gate without the
  cleanup stops marked GC for good, and a cleanup without the gate protects nothing. A split was
  declined at #1083's iteration-2 and iteration-8 sign-offs; the iteration-9 split moves only
  the out-of-scope writer fix (child-1). The sizer's last estimate is 130 KB of logic in 6 files
  against 150 KB. This re-plan adds legs and doc edits, and no new logic.
- **Defect:** GC trusts a fragment's `orphan:` mark to name the event that last unreferenced it.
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
- **Success criterion:** A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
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
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian`, over the
  in-memory redb store. `wyrd-metadata-redb` is already a dev-dependency
  (`crates/custodian/Cargo.toml:65`).
  - **(G1) and (G2) are red on the base** through existing APIs: GC reclaims the stale-marked
    fragment (`gc.rs:702`, `:768-774`). Iteration 9's C4-verify showed 72 of 74 tests red with
    the production change reverted.
  - **(V1) and (V2) on the base are red only because the base has no cleanup.** V1's step 1 and
    V2's step 3 wait for a marker that the base never writes. That red shows the cleanup exists,
    not that the writer premise holds.
  - **Their writer-premise red is a demonstrated mutation on the assembled candidate.** That is
    the folded base (with child-1) plus this child's patch, where V1 and V2 are green. On a
    scratch copy of it, revert **only** child-1's production change in
    `crates/custodian/src/reconstruction/staged.rs` (the in-place pre-mark restored), and run
    both legs. These are the iteration-9 reviewer's and adversary's probes.
    - **V1** must pass step 1 (the marker is written) and fail at step 4 (this move's `replace:`
      pre-mark stands at the in-place position). With step 4's assertion disabled on the scratch
      copy, it must fail at step 7 (GC reclaims inside the supersede's grace).
    - **V2** must fail on certification progress: no marker within the stated steps, and the lap
      reports **blocked**, naming the upload's part record.
    - A failure anywhere else, such as V1 never certifying, is not this red. `build-notes.md`
      records the step each leg failed at.
  - **(D4), (D4b) and J5a step 7** are red on the designs iteration 8 replaced, and iteration
    9's patch carries them green. Keep them.
  - Every other leg is red on the mutation named for it in Verification posture.
  - **The gate's dry run:** `engine/scripts/run-verify.sh --classify` on this child's file set
    (added: `orphan_identity.rs`, `orphan_identity/tests.rs`, the test; modified: `gc.rs`,
    `reconciliation.rs`, `retirement.rs`, `reaper.rs`, `lib.rs`, `crates/custodian/tests/gc.rs`,
    `crates/server/tests/custodian_gc.rs`, `06-runtime-view.md`) returned `ADDED_TEST
    crates/custodian/tests/orphan_identity_cleanup.rs`, `CRATE crates/custodian`, `CRATE
    crates/server` (2026-12-09). C4-verify is advisory in `pdca.toml`. `C4-ci`, `T4-batch-review`
    and `T4-contribution` gate, as does the `host-tikv` host row.
  - **Base for C4-verify.** This child builds in a later wave than child-1, so the driver
    exports `$PDCA_VERIFY_BASE` (the folded line carrying child-1), which `run-verify.sh` takes
    before `origin/main`.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5 C-1, and its §6 row *Storage
  lifecycle / reclamation*). Every durable fragment is, at every instant, named by a record or
  evidenced for reclamation by a mark whose grace a reader can rely on, and every state has an
  actor that exits it in bounded time.
  - **Here:** no fragment is reclaimed on the stamp of an event older than the one that last
    unreferenced it. GC's keyed lookup may judge a mark by its own stamp only while the marker is
    valid, and only from one grace window after the marker's lap certified.
  - **When the marker is valid.** Only after a lap that judged every mark against a complete,
    current reference set; that left no mark on a position anything still names (except where
    the rules leave it and say why); and that ran under the restore-fence generation still
    current.
  - **After certification:** the marker stays true only while no writer leaves a mark on a
    position a placement still names (Design, *What the certification rests on*). This child
    states that premise and tests it (V1). It does not re-walk the ledger to enforce it.
  - **Bounded exit:** "marked reclamation stopped, marker not yet written" is a state. Its exit
    is a lap that finishes in a number of passes bounded by the ledger's size, not the
    namespace's, **while new marks land ahead of the lap's position at fewer than `W` per pass**
    (the walk's window). At or above that rate the lap does not reach the ledger's end until the
    rate drops. That is an operational limit the docs name, not a state a human must clear.
    Nothing outside the cleanup's own inputs can hold it: not a reaper refusal,
    either directly or through a record whose only remover the refusal pauses. A block names a
    record for a human; it is the only exit that needs one.
  - **Sources:** the maintainer's rule of 2026-07-25 (C-1); 0016's refutation standard
    (`0016:2530-2535`); decision 4 (`0016:1228-1282`) and X111 (`0016:2650`); the profile rule
    (`0016:2063-2072`, X99 `0016:2638`); `crates/core/src/metadata/orphan.rs:41-55` (no writer
    replaces a `reclaiming` mark); #1083's iteration-9 sign-off (the writer premise).
  - **SELF-TEST:** the invariant binds GC's judgement, the cleanup, the deployed dispatch of the
    cleanup and the records drain, the restore pass and every mark writer. No single module can
    satisfy it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1175
- **Conflicts with:** 1098
- **Ordering note:** wave 2 of #1083's split, built on child-1's accepted result by the wave fold.
  - **Intake cap:** the human's override of 2026-12-09 for #1083's split (top of
    `results/issue_1083/split-proposal.md`); `plan-cap --track alpha --need 2` read `room for 0`.
  - **Added after acceptance (2026-12-09):** `Conflicts with: 1098`, carried from #1083. Both edit
    `crates/custodian/src/gc.rs`, `reaper.rs`, `retirement.rs` and
    `crates/custodian/tests/gc.rs`, and 1098 builds after this child and reads its marker and
    grace delay. #1085 (`Depends on`) and #1098 (`Conflicts with`) are re-pointed from #1083 to
    this child, because #1083 closes as a split parent with no patch.
  - **Downstream:** #1085 gates unlink and supersede routing on this child's marker, and owns
    the expired-lease arm. 668, 669 and 670 wait on #1085.
  - **Plan review (2026-12-09):** #1098 now `Depends on: 1176`. The driver orders a conflict pair
    by name, lower first, which would have built `issue_1098` before this child. The dependency
    keeps the order this note describes, and the `Conflicts with: 1098` line only records the
    shared files.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:**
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
- **Repro instruction:** on `be363db`:
  1. Commit a flat RS(2,1) object with `write::commit_overwrite`.
  2. Put the legacy value `1000` at `orphan_key(d, frag)` (`crates/core/src/metadata.rs:89`) for
     one of its fragments.
  3. Supersede the object with the production multipart Complete.
  4. Run `reconcile_step` with only a GC context, and the clock past `1000 + grace`.

  GC reclaims that fragment: the mark is legacy, so `retirement_draining` answers false
  (`gc.rs:768-771`), while the `retire:bytes:g:<inode>:<version>` obligation that owes it a
  fresh mark is still pending.

  **The re-plan's repro** is V1, on iteration 9's patch over `be363db` (child-1 absent):
  `results/issue_1083/iteration-v9/SUMMARY.md` §5, the adversary's probe.
- **External dependencies:** `typos`, `docs-renderer`, `cmake (tikv-client build dep)`
  - The criterion needs only the base toolchain.
  - `typos` and `docs-renderer` cover the docs edits inside `cargo xtask ci`.
  - `cmake` is needed by the gating `host-tikv` row, which compiles the tikv tree on every Check
    and publish.
- **Test file:** `crates/custodian/tests/orphan_identity_cleanup.rs`, a **NEW** file, not
  `#![cfg]`-gated. C4-verify treats an added `crates/*/tests/*.rs` as the per-fix discriminator,
  and the `--classify` dry run gives `ADDED_TEST` for it.
- **Verification posture:** default (a flippable test), with one condition: **the file must
  compile against the base's public API.**
  - Use nothing this child adds. Reach its records by their key bytes, and its behaviour through
    `reconcile_step`. Unit tests that need its types go inline in its modules. If a leg cannot be
    written that way, move it inline and say so in `build-notes.md`.
  - **Holding the drains.** A refusing reaper holds the session leg and the marking drain only.
    A leg that needs a published part's `part:`/`psum:` records left in place holds the records
    drain another way (J3b).
  - **Demonstrated reds** (required; one mutation each, recorded in `build-notes.md`):
    - **child-1's `staged.rs` change reverted on a scratch copy of the assembled candidate (the
      folded base plus this child's patch) → (V1) past its step 1, at step 4 and then step 7;
      (V2) on certification progress (Falsifiability);**
    - the gate read as open with no marker → (G1);
    - the cleanup dispatched only when `reap()` answers true → (D1);
    - the cleanup, or the records drain under a refusal, run on the no-fleet arm → (D2);
    - the records drain run only when `reap()` answers true → (D4);
    - the whole retirement leg run on a refusal → (D4)'s session-record assertion, and
      `deployed_step_with_reconstruction_and_reaper_refuses_or_drains_in_one_step`
      (`crates/custodian/tests/gc.rs:1550`);
    - a staged-named stale mark dropped, or a committed drop allowed over a staged namer → (J3a),
      (J3b);
    - an ended upload's teardown-owed part record kept in the staged class → (D4b), (J3d); that
      reclassification widened to an `Open` upload's record, a published part's record or a
      `reclaiming` mark → (J3d)'s controls;
    - a whole-chunk namer allowed to drop, on the committed and the obligation side → (J4);
    - a `reclaiming` mark under a committed reference not blocking → (J5);
    - the gate opened on the marker alone, without its grace window → (J5a); the certification
      instant taken from the step's `now_millis` → (J5a) step 7;
    - the "another obligation" block removed → (J6); the own-obligation exemption widened to the
      same upload's other records or another upload's → (J6a);
    - a drop without the judged records' bytes → (R1)/(R3); the committed maps read before the
      staged class → (R2);
    - the marker written after a lap met an unreadable record → (K1); the committed maps read
      without the resolver's extents check → (K1, bounds case);
    - the lap forgetting an earlier block → (K2); one class reading per window rather than per
      pass → (K3)/(P3); the block counter incremented only inside the name cap → (K4);
    - any `orphan:`-prefixed position accepted → (W1); the position not advancing past a
      malformed key → (W2); an auxiliary index left uncapped → (P2);
    - the marker read without its generation → (T1); the marker commit not pinned to the fence
      record's bytes, or a lap identity rebuilt from (generation, clock) alone → (T2).
  - **Existing tests.** The closed gate changes what GC does on a store with marks and no
    marker. Every existing test that expects a marked fragment reclaimed after grace stays green
    by getting a valid marker first and advancing the clock one grace window past its
    certification, as (G3) does. Never weaken the gate for them, and name each test touched in
    `build-notes.md`. Iteration 9's patch is the map (its 17 existing test files). Two refusal
    tests stay green **with their assertions unchanged**: `crates/custodian/tests/gc.rs:1550`
    and `crates/server/tests/multipart_reaper.rs:809`, `:858`.
  - **T4 findings this brief declines** are recorded-rejected in `$PDCA_BUNDLE/review-rejected.md`,
    citing this brief's Scope: the expired-lease arm (#1085) and seeded DST (#660). Iteration 9's
    `results/issue_1083/review-rejected.md` holds the lines to carry over, re-anchored to this
    child's tree.
- **Production reach:** the live path traverses all of it at Check (`reconcile_step` as deployed).
  - (a) **On deploy, marked reclamation stops until the cleanup certifies, and for one grace
    window after.** It is stopped, not delayed per mark, and the docs say so, with the cost in
    terms of store size.
    - A lap that meets no block certifies within ⌈L / (W − a)⌉ passes plus Do's constant: L marks
      in the ledger, a window of W (65,536 if GC's), and a marks added ahead of the position per
      pass. **The bound needs `a < W`.** When deletes and overwrites put `W` or more marks ahead
      of the position every pass, the lap does not finish, and marked reclamation stays stopped
      until that rate falls below `W`. Completion then needs nothing else, and no human. The docs
      state this limit with the window's value. A finite lap boundary would remove the limit, but
      it changes iteration 9's walk, so it is not this child's.
    - While a lap runs, each repair-loop step reads every reference class once more (about one GC
      pass's reads). Once the marker is valid, the cleanup reads two keys.
  - (b) **After a restore**, marked reclamation stops again until the cleanup has walked the
    restored ledger, plus one grace window. This relies on the post-restore pass, as the runbook
    requires (`crates/server/src/cli.rs:243-246`).
  - (c) **What keeps the marker unwritten**, each named on the audit seam: a `reclaiming` mark
    under a live reference; a mark, fresh or stale, on a position a staged record still names
    (an ended upload's teardown-owed record is not one); an unreadable reference record. The
    common staged block is a mark under a published upload's leftover `part:` record. It clears
    without a human once the records drain retires that record, whatever the reaper answers.
  - (d) **A reaper refusal holds nothing for good.** It pauses the reaper, the terminal deletes
    and the marking drain, as on the base. The records drain keeps running on a fleet step, and
    an ended upload's leftover records hold no lap. A mark on a position that only an `sidx:`
    entry or an `Open` upload's `part:` record names has no in-tree writer: child-1 removed the
    last one (V2). Only a restored or pre-0016 mark leaves one there, and the block names the
    record for a human. **Settled; Do does not re-check it.**
  - (e) **Under `--gc-expired-pending`** (opt-in; the deployed default is `Defer`,
    `crates/server/src/cli/custodian_role.rs:184-188`), a dropped mark leaves its fragment where
    its unmarked siblings already are. The docs name this and #1085.
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  Iteration 9's patch cites the rest; re-locate those anchors on this child's base.
  - **The text to correct, on iteration 9's tree:** the module doc of
    `crates/custodian/src/orphan_identity.rs` (`:106-111`: "One writer leaves a mark under one: a
    staged in-place rebuild … That mark blocks until the session ends"); and
    `docs/design/architecture/06-runtime-view.md:94` (the paragraph "How long a staged record
    holds the marker…", its "still-open upload's records" sentence). Also correct every doc
    comment or test doc that describes the in-place pre-mark as a writer:
    `crates/custodian/tests/orphan_identity_cleanup.rs:2162` (D4b) and `:2670-2686` ("J3a, by an
    in-tree writer").
  - **The writers the premise covers** (Design, *What the certification rests on*):
    - inline `unlink` and supersede (`crates/core/src/metadata/ops.rs:133-185`, `:253-298`);
    - Complete's supersede (`complete.rs:1903-1915`);
    - the marking drain (`crates/custodian/src/retirement/marks.rs:34-62`);
    - committed moves (`crates/custodian/src/premark.rs:27-49`, `:478-484`) and the staged
      re-place (child-1);
    - a vacated position's legacy mark (`premark.rs:546-560`, `staged.rs:596-628`);
    - GC's `reclaiming` swap (`record_intents`, `gc.rs:776` onward);
    - the aliased-chunk exception, an inconsistent record flagged for a human
      (`staged.rs:122-128`).
  - **GC's judgement:** `judge` (`gc.rs:659`), its safety gate (`:666-681`), the resume arm
    (`:685-691`), and the stamped arm (`:693-715`).
  - **Peers:** GC's pass shape (`gc.rs:433-495`); `StagedSet` (`gc.rs:1373-1398`); the shared
    resolver (`crates/core/src/metadata/resolve.rs:436`); the ledger cursor
    (`gc.rs:2041-2049`); `REAPER_CURSOR_KEY` (`crates/custodian/src/reaper.rs:280`) for a new
    record's precedent.
  - **Dispatch:** `reconcile_step` (`crates/custodian/src/reconciliation.rs:140-224`); the
    records drain (`crates/custodian/src/retirement.rs:632-825`).
  - **Restore:** `MPUFENCE_KEY` (`crates/core/src/multipart/keys.rs:355`); `open_generation`
    (`crates/custodian/src/restore.rs:918-934`).
- **Prior-art check (triage cycles):** searched by path on `be363db`, and in open and closed PRs
  (2026-12-09).
  - **Merged history:** no cleanup, marker or gate exists. `git grep -i 'orphan.identity'` under
    `crates/` and `docs/` finds only 0016's own text. GC's keyed lookup came with #662, its
    reclaim intent with #812, and its fragment-less sweep with #821/#823. The records drain came
    with #1066, and the `if reap(...)` gate with the reaper (#625).
  - **Open PRs:** none on these paths.
  - **Closed or rejected:** #1083's nine unpublished attempts (2026-12-04..09,
    `results/issue_1083/iteration-v1` to `-v9`). Iteration 9 was sound except for the in-place
    writer, which child-1 fixes. Also #1014's three attempts, #636's single-slice attempt, and
    #637's first attempt.
  - The new test file does not exist on `main`.
- **Disposition hint:** new-feature

## Design

The rules below are iteration 9's, which its patch implements. The one new section is *What
the certification rests on*. The rationale for each rule is in
`results/issue_1083/iteration-v9/brief.md`.

**The gate.** Until a valid marker is observed, GC treats every mark as protecting, `reclaiming`
marks included. With a valid marker, it judges as on the base, but only from **one grace window
after the instant the marker's lap certified**.
- **Where.** In `judge`, after the committed and staged protection and before the mark arms.
  `Stamped` and `Reclaiming` marks are held; `Unreadable` is held as today. The expired-lease
  arm is unchanged.
- **Why the delay.** A `reclaiming` mark under only a pending obligation is left, and GC resumes
  it with no grace (`gc.rs:685-691`). A supersede during the cleanup reaches that state (J5a).
- **The clock.** The certification instant is read from the loop's clock (the reconstruction
  context's `clock`) **after** the certifying lap's last class reading. It is never the step's
  `now_millis` alone, which the deployed caller samples before the step
  (`crates/server/src/custodian.rs:534`). Peer: the drain's stamp (`retirement.rs:820-823`).

**The walk.** A lap walks the `orphan:` ledger from its head to its end in windows of up to `W`
marks (GC's `ORPHAN_WINDOW`, `gc.rs:120-135`, unless Do states a smaller one).
- Each pass reads one window, then **one reading of every reference class**, whole and in pages
  (`scan_page`, never a whole-prefix `scan`). It keeps only the evidence for the window's
  positions, with every auxiliary index bounded (P2).
- Nothing of a class reading crosses a pass. Between passes the lap keeps its position, the
  fence generation and an incarnation a repeated clock cannot recreate (T2), and whether it is
  still clean.
- Do states the bounds in `build-notes.md` and the docs: ⌈L / (W − a)⌉ passes per clean lap
  plus a constant, valid while `a < W` (Production reach a), and reads per pass linear in the
  reference records plus W, plus a constant per drop. Neither may multiply the namespace by the
  ledger.

**Reading order: source before destination.** First staged records (`sidx:`, then `part:`), then
committed maps, each root through `metadata::resolve_chunk_map`, then pending `retire:bytes:`
obligations. Each class is read whole before the next begins (`gc.rs:434-442`;
`0016:782-800`).

**Committed maps through the shared resolver.** Any `ChunkMapError` makes that object
unreadable. The lap is then not clean, and the object is named (K1).

**Precedence.** The verdict is the most conservative any class gives: **block > leave > drop**.
- An undecodable mark is left (ADR-0045 decision 3).
- A `reclaiming` mark is left. It **blocks** when the committed or staged class, or a
  whole-chunk namer, names the position. Otherwise it does not block.
- A structured mark whose own event's obligation is present is left. It **blocks** when the
  committed class, the staged class or another obligation also names the position. Only the
  staged records its own payload owes are exempt (J6a).
- Any other mark (legacy, or structured with its obligation gone):
  - named by a committed map or a pending obligation through a trusted placement ⇒ **drop**;
  - named by any staged record, or by any whole-chunk namer ⇒ **block**;
  - named by nothing ⇒ leave.
- **An ended upload's part records are its teardown's namers**, not the staged class. That
  means a `part:` record a present `retire:bytes:` obligation owes by its payload (`{parts}`
  holding its number, or `all`, under its own upload's token), for every mark but `reclaiming`.
  Only a session's end installs such an obligation (`retire.rs:1178-1190`, `:1271-1273`), and
  the marking drain marks before it deletes the record (`marks.rs:53-62`).

**No re-stamping.** A re-stamped mark would be the stale mark with a fresher date.

**Every drop is conditional.** Its batch requires the mark's exact bytes, the lap record's
exact bytes, and the exact bytes of every record the verdict read (R1, R3).

**Expired leases** are declined to #1085. The drop carries `// deferred: #1085`, and the docs
carry one sentence (Production reach e).

**Completion.** The marker is written only by a lap that covered the whole ledger from its head;
judged every mark against a complete reference set; blocked on nothing; and saw every drop it
attempted settle. Lap-state and marker writes are conditional on the lap state and the fence
record they read (K2, T2).

**The marker** names the restore-fence generation current when its lap began (`MPUFENCE_KEY`;
an absent record is a value too) and the instant its lap certified. Its write requires the fence
record's bytes. It is valid only while that generation is current. Every post-restore pass
opens a new generation first (`restore.rs:598-607`).

**Dispatch.** On the reconstruction input, two legs run **whatever `reap()` answered**:
1. **The records drain** (the ledger walk's `retire:records:` steps). When the reaper runs, they
   run inside the whole retirement leg, as on the base. When it refuses, they run alone from a
   position of their own, and the step still answers `Blocked`. A records step builds no
   reference set and writes no mark (`retirement.rs:9-13`, `:930-976`), so it needs no profile
   (`0016:2063-2072`).
2. **The cleanup**, after the retirement leg, joined through `least_certified`.

A fault in either leg costs the step nothing else (`reconstruction_first`,
`reconciliation.rs:226-247`). Neither runs differently on the no-fleet arm (D2).

**What the certification rests on** (new; the iteration-9 sign-off). The marker proves once that
no stale mark sits on a position anything names, and nothing re-checks it.
- **The premise.** After certification, no writer leaves a mark on a position a placement still
  names, except a mark whose own retirement obligation is present (the marking drain marks
  before it deletes the record it owes).
- **What keeps it true.** It holds today because every in-tree mark writer keeps that rule.
  Child-1 brought the last one, the staged in-place rebuild, into line.
- **What this child does.** It states the premise in the module doc and the runtime view, and
  lists the writers it covers, each with `path:line` (*Citations expected*). V1 tests it on the
  writer that broke it.
- **Exceptions.** An aliased staged chunk is an inconsistent record that is already flagged for
  a human (`staged.rs:122-128`). The docs name it with the one-time populations (restore, older
  custodians), which the cleanup's own lap handles.
- **What it does not do.** It does not re-walk after certification. If Do finds another writer
  that breaks the premise, that is a §6 item for the human, not something this child fixes.
  0016's normative writer rule is the human's amendment, not this child's.

**Docs currency** (`AGENTS.md:169-172`): `docs/design/architecture/06-runtime-view.md`, §6.7
item 2 only, as iteration 9 edited it, plus `orphan_identity.rs`'s module doc. Cover:
- the marker, what it gates, and that marked reclamation stops until the cleanup certifies, and
  for one grace window after;
- the lap's cost against store size, and its rate limit: a lap finishes only while fewer than
  `W` marks per pass land ahead of its position (Production reach a);
- that a restore stops it again until the cleanup has re-walked;
- that the cleanup and the records drain run on every repair-loop pass with a fleet, whatever
  the reaper answered;
- that a mark on a position a staged record still names holds the marker until that record is
  retired; an ended upload's teardown-owed records do not;
- **the certification's premise and the writers it covers** (above);
- **corrected:** no in-tree writer leaves a mark under an `Open` upload's records. Remove
  iteration 9's claim that a staged in-place rebuild does, and that such a mark "goes once the
  upload is completed, aborted or reaped". Only a restored or pre-0016 mark sits there, and the
  block names it for a human;
- the certification instant, read after the lap's last class reading;
- the expired-lease caveat under `--gc-expired-pending`, naming #1085;
- that a canonical-but-wrong stored position is not detected.

The doc comments that state what a refusal stops (`reaper.rs:16-24`,
`reconciliation.rs:120-130`, `:249-263`) and the retirement module's *One leg* paragraph
(`retirement.rs:22-30`) keep iteration 9's corrections.

## Settled decisions (do not reopen)

- Split the gate from the cleanup: declined (human, iteration-2 and iteration-8 sign-offs).
- The cleanup and the records drain run whatever the reaper answers (human, 2026-12-04 and
  2026-12-08). The session leg and the marking drain do not.
- The ended-upload reclassification (plan review, 2026-12-09), and the certification instant
  read after the lap's last reading.
- The expired-lease arm goes to #1085. Seeded DST goes to #660.
- No re-stamping; one class reading per pass; the grace delay after certification.
- No continuous post-certification sweep (iteration-9 sign-off). The writer rule goes in 0016
  through the human's amendment, and the staged writer is fixed by child-1.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response (2026-12-09, revision pass; both findings hold and are fixed in place). (1) V1 and V2 are no longer called green on the base. They are red there only because the base has no cleanup. Their writer-premise red is now defined on the assembled candidate (folded base plus this child's patch) with **only** child-1's `staged.rs` change reverted. V1 must certify (step 1) and then fail at step 4, or at step 7 with step 4's assertion disabled. V2 must fail on certification progress, with the lap blocked on the part record. Falsifiability, both legs' red lines and the Verification posture item now say this. (2) The lap bound ⌈L / (W − a)⌉ now carries its condition `a < W` in K3's workload (fixed `a`, stated in build-notes), the invariant's bounded-exit clause, Production reach (a), the Design's walk and the docs list. At or above `W` marks per pass ahead of the position, the lap waits for the rate to drop, and the docs name that limit. A finite lap boundary was considered and left out, because it would change iteration 9's settled walk. The Ordering note now records that #1098 depends on this child.
