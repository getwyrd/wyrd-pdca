# Result — issue 1083 / orphan-identity-cleanup-gate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: GC stops trusting a fragment's `orphan:` mark to name the event that last
  unreferenced it until a one-time cleanup has proved that every mark does, and records that
  proof durably. The cleanup finishes in a number of passes bounded by the ledger's size, not
  the namespace's, and no unrelated refusal stops it — **including through a record the
  refusal leaves undrained**.
  - **The gap.** For a mark whose stamp has aged past grace, GC asks only whether *that mark's*
    event's `retire:bytes:` obligation is still present. See the stamped arm in `judge`
    (`crates/custodian/src/gc.rs:693-715`, keyed lookup at `:702`) and `retirement_draining`
    (`:768-774`). A legacy mark names no event at all.
  - **What 0016 requires.** That keyed lookup is allowed only after a one-time cleanup has removed
    stale marks (marks older than their fragment's latest unreference) and recorded its
    completion durably. Until then GC must treat every mark as protecting (`0016:1251-1282`,
    X111 `0016:2650`). The base has no cleanup, no marker and no gate.
  - **A live gap already on the base.** Multipart Complete supersedes a prior generation by
    installing one `retire:bytes:g:<inode>:<version>` obligation, which the drain marks later
    (`crates/core/src/multipart/complete.rs:1903-1915`; `superseded` called at `:1880`, defined at
    `:1963`). That unreference writes no marks itself. Take a fragment of that prior that carries
    a stale mark (from a restored image, an older custodian, or a move). GC reclaims it on the
    stale stamp before the drain marks it, inside the grace a reader of the prior generation
    relies on.
- Success criterion: A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
  - **Setup.** The store is `RedbMetadataStore::in_memory()` (`crates/metadata-redb/src/lib.rs:159`),
    with `.with_scan_cap(n)` (`:173`) where a leg says so, beside a placement-aware chunk-store
    double.
  - **Every pass goes through `reconcile_step`**, with the contexts the deployed loop passes: the
    reconstruction context at `crates/server/src/custodian.rs:791` and the GC context at `:917`,
    both through `reconcile_pass` `:400`; the reaper as `reaper_pass` (`:508`) passes it.
  - **Objects are made by production functions.** They are written, superseded and published by
    `wyrd_core::write::commit_create` / `commit_overwrite` (`crates/core/src/write.rs:271`,
    `:323`), `wyrd_core::metadata::unlink` (`crates/core/src/metadata/ops.rs:133`) and the
    production multipart Complete, `complete_upload` (`crates/core/src/multipart/complete.rs:1527`).
    Restores go through `reconcile_after_restore` (`crates/custodian/src/restore.rs:598`).
  - **"Stale mark"** means a legacy mark stamped long before the test's clock, planted the way a
    restored image or an older custodian leaves one.
  - **"Before the drain"** means GC-only passes (no reconstruction context, so no drain and no
    cleanup) with the clock past the stale stamp's grace.
  - **"Full pass"** means one step with the reconstruction context (cleanup, reaper, drain) and
    one with the GC context, as the deployed loop runs them.
  - **"Refusing reaper"** means the store's `mpuctl` record (`MPUCTL_KEY`,
    `crates/core/src/multipart/keys.rs:346`) names a profile other than the reaper's, so every
    step's reaper answers `Reaped::Refused` (`crates/custodian/src/reconciliation.rs:279-282`).
    Under this brief a refusing reaper holds the session leg and the marking (`retire:bytes:`)
    drain, **not** the records (`retire:records:`) drain (Design, *Dispatch*).

  The file shows all of the following.

  **(G) The gate.**
  - (G1) With no valid marker, GC reclaims no marked fragment, whatever the mark's age or shape. A
    stale mark on an unreferenced fragment is held.
  - (G2) The base's live gap. A committed flat object, one of whose fragments carries a stale
    mark, is superseded by a production Complete.
    - GC-only passes before the drain reclaim **none** of its fragments.
    - Then full passes run: the cleanup completes and writes the marker, and the drain marks every
      fragment of the prior. GC reclaims each fragment only after the grace those marks start,
      never before. All are gone at the end.
    - The same holds for a segmented prior, published by the production Complete.
  - (G3) With a valid marker present, and the clock one grace window past the instant it
    certified (Design, *The gate*), GC's keyed lookup works as on the base.

  **(D) Dispatch** (re-plan 2026-12-04: the cleanup does not depend on the reaper; re-plan
  2026-12-09: nor does the records drain).
  - (D1) **A reaper refusal does not stop the cleanup.** Refusing reaper.
    - Full passes still write the marker.
    - Then a production `unlink` marks an object's fragments, and GC reclaims them once their
      grace and the marker's grace delay have both passed.
    - Red on the base (no cleanup at all) and under iteration 2's dispatch (the cleanup inside
      the retirement leg): no marker is ever written.
  - (D2) **The no-fleet step is as on the base.** A step with the reaper and no reconstruction
    context (the arm at `reconciliation.rs:200-215`, which the operator one-shot and the no-fleet
    loop run, `crates/server/src/custodian.rs:752-771`):
    - runs no cleanup, writes no record of this child, and answers as on the base. GC does not run
      without a fleet either;
    - **under a refusal, with a `retire:records:` obligation present, leaves the store
      byte-identical**, as the one-shot's refusal does on the base
      (`profile_mismatch_signals_and_mutates_nothing` and `lost_ledger_signals_and_mutates_nothing`,
      `crates/server/tests/multipart_reaper.rs:809`, `:858`, which stay green unchanged).
  - (D3) **A cleanup fault costs the step nothing else.** A store fault injected on the cleanup's
    own record read (through the test's store wrapper) leaves that step's reconstruction,
    reaper and retirement work done. The step returns the error, and the next step's cleanup
    resumes from what was last stored.
  - (D4) **A reaper refusal does not hold the marker through a published upload's leftover
    records** (iteration-8 sign-off). No mark is planted; production paths only.
    1. Commit a plain object with `commit_create`. Publish a one-part flat upload under a new key
       with the production `complete_upload`, naming every part. That Complete installs only its
       `retire:records:s:<id>:<E>` `{parts}` obligation (`complete.rs:162`; no unnamed part, no
       prior).
    2. Refusing reaper from here on.
    3. Delete both objects with the production inline `unlink`.
    4. Run full passes, advancing the clock one grace window after each.

    Expected, all of it:
    - the records drain retires the upload's `part:`/`psum:` records while every step's reaper
      refuses;
    - the marker is written within a stated number of steps;
    - the plain object's fragments **and** the upload's fragments are reclaimed, each no earlier
      than its own unlink mark's grace and the marker's certification plus one grace window;
    - every reconstruction step answers `Blocked` (the refusal);
    - the upload's `mpu:` session record is byte-identical after every step: the refusal still
      holds the session leg.

    Repeat with a production overwrite (`commit_overwrite`) of the published object in place of
    its unlink. Red on the base (no marker) and on iteration 8's dispatch (the records drain only
    inside `if reap(...)`, `reconciliation.rs:189`): every lap blocks on the upload's
    `part:…:1` record and no marker is ever written (the iteration-8 adversary's probe).
  - (D4b) **Nor through an ended upload's leftover records** (plan review, 2026-12-09). No mark
    is planted; production paths only.
    1. An `Open` upload has a committed part one of whose fragments is lost from a live server, so
       a reconstruction step rebuilds it **in place**: the pre-mark goes on the part's own position
       (`crates/custodian/src/reconstruction/staged.rs:509-531`). Mirror the fixture of
       `a_fragment_lost_from_a_live_server_is_rebuilt_in_place`
       (`crates/custodian/tests/staged_repair.rs:2383`).
    2. Refusing reaper from here on.
    3. After the fragment write and before the adoption (a hook in the test's chunk-store double
       on that write, or in its store wrapper after the pre-mark commit), end the session with the
       production Abort, `wyrd_core::multipart::abort::abort_session`
       (`crates/core/src/multipart/abort.rs:302`). The adoption loses (`staged.rs:628-632`): the
       pre-mark and the part record stay, and the only obligation owing the record is Abort's
       `retire:bytes:` `{session, all}`, whose drain the refusal pauses.
    4. Commit and `unlink` a plain object. Run full passes, advancing the clock one grace window
       after each.

    Expected, all of it:
    - the marker is written within a stated number of steps;
    - the plain object's fragments are reclaimed, no earlier than their own mark's grace and the
      marker's certification plus one grace window;
    - the rebuilt fragment, still named by the part record, is never reclaimed while the refusal
      lasts;
    - then the refusal ends: the teardown marks the position before it deletes the record, and GC
      reclaims the fragment no earlier than that fresh mark's grace.

    Repeat with a production Complete that leaves the part **unnamed** in place of the Abort (its
    `retire:bytes:` `{parts}` obligation, `unnamed_parts`,
    `crates/core/src/multipart/retire.rs:1271`, installed at `complete.rs:1192`). Red on the base (no marker) and on iteration 8's patch: every
    lap blocks on the part record, which only the paused marking drain removes.

  **(J) The per-mark rules** (see Design). One case each, every one on the real fixture.
  - (J1) A committed reference with a trusted placement: the stale mark is dropped, on a flat and
    on a segmented committed object.
  - (J2) A pending `retire:bytes:` obligation names the position through a trusted placement.
    Use a flat and a segmented generation from the production Complete, with the drain held off.
    The stale mark is dropped. The drain then marks the position, and GC reclaims nothing before
    those marks' grace.
  - (J3) Staged namers. There is one fixture per state, because publication does not end the
    staged reference: `StagedSet` keeps every surviving part, whatever its session's phase
    (`gc.rs:1436-1450`; the session value is never decoded, `:1543`).
    - (J3a) Only the staged class names the position: an `sidx:` entry, or an unpublished part's
      `part:` record. The mark is left, and the lap reports **blocked**, naming the record.
    - (J3b) The part is published by the production Complete, and its `part:`/`psum:` records
      await the records drain. The committed map **and** the staged class both name the position.
      Staged outranks (Design, *Precedence*): the result is **blocked**, naming the part record,
      never a drop. **Hold the records drain without the reaper**: a refusing reaper no longer
      holds it on a fleet step. Use a test store that fails that obligation's records-step commit
      (held as `commit-failed`, as `h_a_refused_commit_holds_its_obligation_only` does,
      `crates/custodian/tests/multipart_retirement_drain.rs:1728-1746`), or another means Do names
      in `build-notes.md`.
    - (J3c) The same object after the records drain has retired those records
      (`parts_step`, `crates/custodian/src/retirement.rs:1028-1058`; `member_keys` `:1060-1063`).
      It deletes `part:`/`psum:` keys only, so the published inode still names the position.
      Committed alone through a trusted placement means the stale mark is **dropped** (J1's rule),
      and the lap can write the marker.
    - (J3d) **An ended upload's part record is its teardown obligation's namer** (plan review,
      2026-12-09; Design, *Precedence*). A stale legacy mark on a fragment of a part that the
      session's end left owed by a present `retire:bytes:` obligation: Abort's `{session, all}`, or
      a Complete's `{parts}` for a part it left unnamed. One fixture each, the drain held (refusing
      reaper).
      - The mark is **dropped** (a pending namer through a trusted placement), and the lap can
        write the marker.
      - GC reclaims nothing under the part record. Once the drain runs, GC reclaims the fragment no
        earlier than the drain's fresh mark's grace.
      - Controls, each still **blocked**: the same mark under an `Open` upload's part record (J3a);
        under a **published** part's record, which a `retire:records:` obligation owes (J3b); a
        `reclaiming` mark under the ended upload's part record (J5); that record with an untrusted
        placement (J4).
    - At no step is a fragment reclaimed before the grace of the evidence it then has.
    - "Named by nothing ⇒ leave" is J8's verdict, not this sequence's.
  - (J4) A placement the walk cannot trust names the chunk whole: a committed map with a
    wrong-length placement, or an undecodable `sidx:` entry. The result is blocked, never dropped.
    The obligation-side whole-chunk namer blocks too (iteration 5).
  - (J5) A `reclaiming` mark.
    - Under a committed or staged reference, or a whole-chunk namer, it is **blocked** and named
      for a human. The marker is not written while it stands.
    - Under pending obligations only, or under nothing, it is left and does not block. GC finishes
      it once the gate opens, and never with the clock before the marker's certification instant
      plus one grace window (Design, *The gate*).
    - (J5a) **Committed, then superseded, before the cleanup finishes.**
      1. A committed flat object has a `reclaiming` mark on one of its fragments, planted as a
         restored image leaves one.
      2. A lap blocks, naming it.
      3. A production Complete supersedes the object. The mark is now named by the generation
         obligation only: Complete installs that obligation and leaves the mark alone
         (`complete.rs:1880`, `:1903-1915`).
      4. Full passes run until the marker is written at instant `C`, and `C` is after the
         supersede.
      5. Every GC pass with the clock before `C + grace` leaves the fragment. A pass at or after
         `C + grace` finishes it. The drain then completes and the obligation goes.
      6. Assert the fragment is never reclaimed before `supersede + grace`.
      7. **Supersede inside the certifying step** (plan review, 2026-12-09). After step 2's block,
         start the next fleet step with `now_millis = t0`. Inside it, before the cleanup reads its
         classes, advance the loop's clock (the reconstruction context's `ManualClock`) to
         `t1 > t0` and run the production Complete supersede. For example, from the test's store
         wrapper, once, at the step's first read of `MPUCTL_KEY` (the reaper's profile check,
         `crates/custodian/src/reaper.rs:434`), which comes after reconstruction and before the
         cleanup. That step's lap certifies. With the clock not moved again in the step,
         GC passes at `t0 + grace` and at `t1 + grace − 1` leave the fragment, and a pass at
         `t1 + grace` finishes it.
      The same sequence for a segmented object.
    - The iteration-2 cycle (of #1014) completes within a stated number of passes, counting the
      clock's advance of one grace window past the marker:
      1. a production Complete's generation obligation;
      2. a `reclaiming` mark on one of its fragments, legacy-origin (no event);
      3. the production post-restore pass;
      4. alternating passes until the marker is written;
      5. GC finishes the reclaim, the drain completes, and the obligation is gone.
  - (J6) A structured mark whose own obligation is present.
    - It is left byte-identical, and does not block on its own obligation's position.
    - It is **blocked** when, besides, the committed class names the position, the staged class
      names it, or **another** obligation names it, including through that obligation's staged
      records (iteration 4). Those are the cases, and each is then run through a Complete
      supersede and GC before the drain, to show no reclaim.
    - (J6a) **The own-obligation exemption is exact** (iteration-1 sign-off). A session-scoped
      obligation names positions through that session's staged records. Only the staged records
      its own payload owes are exempt (Design, *Precedence*):
      - the residue through `{session}`;
      - part `n` through `{parts}` holding `n`, or through `all`.
      Two cases, each blocking, writing no marker, and followed by GC before the drain reclaiming
      nothing:
      - the **same** upload: a `{parts: {1}}` obligation's mark on a position part 2's record also
        names;
      - **another** upload (iteration 7): upload A's `part:…:1` on the position upload B's
        `{parts: {1}}` own obligation's mark sits on; the block names A's part record.
  - (J7) An undecodable mark is left and never acted on.
  - (J8) An unnamed mark is left (it is GC's ordinary input).

  **(R) Races.** Each drop requires the bytes it judged by.
  - (R1) A wrapper pauses the cleanup between its reading and its drop commit, runs a production
    inline `unlink` of the object (gate closed), then lets the drop commit.
    - Expected: the drop fails, the unlink's mark survives, and the fragments go only after its
      grace.
    - Repeat with an overwrite in place of the unlink, and again with a production Complete
      superseding the object.
  - (R2) **A leave verdict never rests on a torn reading.** Exact-byte guards protect drops, not
    leaves, so this race needs its own leg.
    - Fixture: a stale legacy mark on a fragment of an unpublished part.
    - The test's store wrapper waits until the cleanup has read the window's marks. (In a step,
      it tells the cleanup's reads from the other legs' by the step's leg order or by the
      cleanup's own lap-record read.) Then, at the first page read of **each** reference class's
      key prefix in turn (`sidx:`/`part:`, `inode:`, `retire:bytes:`; one run per class), it runs:
      1. the production Complete that publishes the part;
      2. the records drain's deletes of that part's `part:`/`psum:` keys (the drain itself, or its
         exact deletes, `parts_step`, `retirement.rs:1028-1058`);
      and then lets the cleanup's read proceed.
    - In every run the stale mark ends **dropped** (seen as committed) or the lap reports
      **blocked** (seen as staged). The marker is never written with that mark still in place.
      Then a production Complete supersede and GC-only passes before the drain reclaim nothing.
    - Repeat with `with_scan_cap` small enough that each class is read in several pages, running
      the interleaving at a page boundary **inside** each class in turn.
  - (R3) **A namer moves after the reading, before the drop's commit** (iteration-1 sign-off).
    Between the cleanup's class reading and its drop commit, the wrapper replaces the inode the
    drop judged by (a production overwrite naming other chunks). The drop fails. The fragment is
    then reclaimed only after the grace of the overwrite's mark.

  **(K) Completion and its bound.**
  - (K1) A lap meets one unreadable record. Use one fixture each for:
    - an inode;
    - a `seg:` record that does not decode;
    - **a segmented map whose `seg:` records all decode but whose extents disagree with the root's
      `SegmentRef` table** (`ChunkMapError::SegmentBoundsMismatch`,
      `crates/core/src/metadata/chunk_map.rs:311`, raised at
      `crates/core/src/metadata/resolve.rs:363-368`);
    - a segmented map with a `seg:` index gap (`SegmentAbsent`, `chunk_map.rs:301`, raised at
      `resolve.rs:355-360`);
    - a `part:` record, an `sidx:` entry and a `retire:bytes:` obligation;
    - an obligation whose named positions the pass cannot establish (for example a
      `{generation: {segments}}` obligation whose `seg:` group does not read).

    For each fixture:
    - The lap reaches the end and writes **no** marker.
    - It reports a typed blocked outcome naming the record.
    - After repair, a later lap completes.
    - For the bounds mismatch, also: repair the map, then supersede it with a production
      Complete. GC before the drain reclaims nothing.
  - (K2) A lap interrupted mid-way writes no marker. A pass whose lap state moved under it (a
    second pass ran between its read of the lap state and its commit) writes nothing. A block
    early in a lap stops the marker at that lap's end, across a window boundary (iteration 5).
  - (K3) **The lap finishes in a bounded number of passes, independent of the namespace's size.**
    - Store: committed inodes past the scan cap (`with_scan_cap`), and a ledger of more than one
      window of marks, so the lap spans at least two windows.
    - Every pass, inline deletes and overwrites add marks (gate closed).
    - Assert that the marker is written within the bound Do states (Design, *The walk*).
    - Run the same leg at two namespace sizes, the second at least four times the first, and
      assert the **same** number of passes to the marker.
    - The window may be the production one, pinned in the test by a literal as
      `crates/custodian/tests/gc_ledger_walk.rs:85-87` pins GC's. It may instead be lowered in an
      inline unit test that drives the same pass function; Do says which in `build-notes.md`.
  - (K4) Diagnostics are bounded: 40 unreadable records, all counted, at most a stated number
    named (unit test). The exported block counter counts **every** block, independent of the
    name cap, including a cause first met after the cap (iteration 6).

  **(W) The walk's position and lap state.**
  - (W1) A stored position that is not a canonical `orphan_key` the walk could have judged
    restarts the lap, and never writes the marker.
    - Cases: `{"after":"ff"}`, `orphan:~` (`6f727068616e3a7e`), `orphan:\xff`, and a truncated or
      over-long key.
    - Likewise a stored lap-state record that does not decode exactly, or that names a state the
      walk cannot be in: it restarts the lap, never certifies, and never panics (iteration-1
      sign-off).
    - Each case is then run through a Complete supersede and GC before the drain: nothing is
      reclaimed.
  - (W2) Malformed ledger keys (under `orphan:`, not spelled by `orphan_key`) never pin the walk,
    including one that ends a window. Successive passes advance past them, or report blocked
    naming them. Assert progress across passes.

  **(P) Bounded reads and state.**
  - (P1) The lap completes on a store whose `inode:` count, staged-record count and `retire:` count
    each exceed the backend's scan cap (`with_scan_cap`).
  - (P2) **The pass's whole retained state is bounded** (iteration 3). Many obligations naming one
    marked position, many staged namers of one position, and many unrelated segmented
    obligations beside a fixed (or empty) window: the evidence **and every auxiliary index** the
    pass keeps do not grow with their number (assert through a test-visible count or a unit
    test).
  - (P3) **One reading per class per pass.** A counting store wrapper counts the **cleanup's own**
    reads in one pass. In a step, the reconstruction leg, the reaper and the drain read some of the
    same prefixes. So count either through an inline unit test that drives the cleanup's pass
    function over the counting store, or in a step whose other legs' reads the wrapper tells apart.
    Do says which in `build-notes.md`.
    - No key under a reference-class prefix (`sidx:`, `part:`, `inode:`, `seg:`, `retire:bytes:`)
      is handed out more than once in the pass. The shared resolver's own re-read of a root is the
      exception, and only as it documents it (`resolve.rs:371-380`).
    - At most one window of `orphan:` entries is handed out.
    - The pass's total reads stay within the linear bound Do states (Design, *The walk*). That
      includes a pass in which two drops lose their commit.

  **(T) Restore.**
  - (T1) Write a marker, then run the production post-restore pass with stale marks planted the
    way a restored image carries them.
    - The marker reads as **not** valid, and GC holds every mark.
    - The cleanup walks again and writes a marker valid for the new fence generation.
  - (T2) A restore's `open_generation` (`crates/custodian/src/restore.rs:918-934`) landing between
    the certifying pass's reads and its marker commit makes that commit fail: no marker is
    written for the old generation (iteration-1 sign-off). **Also when the clock repeats**
    (iteration 4): pass A pauses before its marker commit; the same backup is restored again;
    pass B begins a lap at the same `now_millis`. A's commit still fails, and a later Complete
    supersede and GC keep the fragment.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - a one-time cleanup of stale `orphan:` marks, with the walk and per-mark rules in Design;
  - its durable completion marker, and the marker's validity (completion, restore);
  - GC's conservative behaviour until a valid marker is observed;
  - the deployed dispatch, on the reconstruction input, whatever `reap()` answered:
    - the cleanup, as its own leg;
    - **the records drain** (the ledger walk's `retire:records:` steps), so no record it owes
      outlives a refusal. The session leg and the marking (`retire:bytes:`) drain stay behind the
      refusal, and the no-fleet arm is unchanged;
  - the docs: `docs/design/architecture/06-runtime-view.md`, the GC paragraphs of §6.7 item 2
    (`:78-98`) only, including the refusal sentences in `:94`; and the doc comments that state
    what a refusal stops (`crates/custodian/src/reaper.rs:16-24`,
    `crates/custodian/src/reconciliation.rs:120-130` and `:249-263`), plus the records-only run in
    `crates/custodian/src/retirement.rs:22-30`.

  Out of scope:
  - any change to `unlink`, supersede or Complete's routing (child-3, #1085); repair and
    evacuation destination marks (child-2, #1084, merged as `49651fa`);
  - **the expired-lease arm** (`gc.rs:721-748`). It is declined here, with a reference to #1085,
    whose *Expired leases* rule is "a fragment an obligation owes and the drain has not marked yet
    is not reclaimed by the expired-lease arm". See Design, *Expired leases*. The drop site carries
    a `// deferred: #1085` marker.
  - the reaper's pass, its profile check and the operator one-shot's behaviour and exit status
    (unchanged; D2). What changes is only which retirement work a refused **fleet** step still
    runs;
  - running the session leg or the marking drain under a refusal (Design, *Dispatch*: they are
    what the profile sizes);
  - GC cancelling a `reclaiming` mark under a live reference. That would be a GC protocol change;
    such a mark blocks the marker and is named for a human (J5);
  - a canonical-but-wrong stored position (a valid key past real marks). Grammar cannot detect
    it. Say so in the docs; do not build integrity for it;
  - the fragment-less sweep (`gc.rs:903-960`, its keyed lookup at `:934`). It deletes marks with
    no fragment beneath them, never bytes, so it reclaims nothing early and is not gated here;
  - making GC's own `inode:` read page-wise (`gc.rs:1241`);
  - seeded DST (#660); any edit to proposal 0016 or an ADR; `Cargo.lock` and `deny*.toml`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (74 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.7% — 1048 of 1107 instrumentable changed lines executed (floor 80%); 1107 of 5754 changed lines were in
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 309 mutants tested in 71m: 264 caught, 38 unviable, 7 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.62s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1083's durable orphan-identity cleanup and marked-GC gate: the asserted tests reproduce, but one post-certification lifecycle still permits premature reclamation.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, refusal-independent progress, restore validity, and scope are explicit and testable; the one-time premise is adjudicated under C5 (`brief.md:415`, `brief.md:459`). |
| C2 Reproduction (red pre-fix) | PASS | The failure is executable: stashing production changes while retaining the discriminator produces 72 failures and 2 passes, including the stale-mark supersede cases (`reviewer-red-green.log:567`; `crates/custodian/tests/orphan_identity_cleanup.rs:1541`). |
| C3 Change | PASS | The patch stays within the approved cleanup, dispatch, and fixture surfaces; new persisted records have the required living-architecture documentation (`crates/custodian/src/reconciliation.rs:209`; `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | The asserted discriminator returns to 74/74 passing after restoration; the full custodian suite passes 654 tests, and formatting, Clippy, spelling, and docs checks pass independently (`reviewer-red-green.log:691`; `reviewer-checks.log:1`, `reviewer-checks.log:1020`). |
| C5 Causal adequacy | NEEDS-HUMAN | Decide how the one-time proof remains valid under current writers — a failed repair creates a new pre-mark after certification that later licenses premature reclamation; the prescribed fast path and explicit writer exclusions make this a design/ownership decision (`crates/custodian/src/orphan_identity.rs:631`; `brief.md:474`; `reviewer-post-certification.log:8`). |
| T1 Structure | PASS | Production dependencies preserve the core/traits boundary, and observation state belongs to one resolver invocation rather than shared global state (`crates/custodian/Cargo.toml:35`; `crates/custodian/src/orphan_identity.rs:1923`). |
| T2 Shape | PASS | Canonical record decoding, paged readings, and independently bounded records-drain progress fit the approved design; no additional shape defect was established (`crates/custodian/src/orphan_identity.rs:295`, `crates/custodian/src/orphan_identity.rs:373`; `crates/custodian/src/retirement.rs:739`). |
| T3 Runtime | FAIL | The independent production-path probe deletes a fragment at supersede time 10,120,002, before its reader-grace floor 10,180,002, while its generation obligation remains pending (`reviewer-post-certification.log:8`; `crates/custodian/src/gc.rs:731`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the available target has only one synthetic base commit and cannot independently establish that history; the batch-review defect is confirmed below (`brief.md:718`; `reviewer-target-state.log:4`; `gate-logs/T4-batch-review.log:13`). |
| T5 Judgment | PASS | Accepted size and tracked deferrals remain respected; the demonstrated safety gap is raised against the gate's stated invariant, with its scope decision exposed in C5, rather than silently expanding into excluded writer changes (`brief.md:474`; `crates/custodian/src/orphan_identity.rs:121`; `AGENTS.md:215`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the final design preserves superseded readers' grace and provides acceptable operator recovery before rollout — passing migration tests do not discharge the observed post-certification counterexample (`brief.md:415`; `crates/custodian/src/orphan_identity.rs:106`; `reviewer-post-certification.log:8`). |

Source citations above and below resolve within `$PDCA_TARGET`; brief and evidence-log citations resolve in the review directory. The disposable target represents the brief's `be363db` base, and `git apply --reverse --check patch.diff` succeeds. Production changes were restored after the red leg; no implementation was edited (`reviewer-target-state.log:1`, `reviewer-target-state.log:41`).

**One distinct P1 safety finding: certification does not prevent new stale marks.** The current-marker fast path stops further inspection (`crates/custodian/src/orphan_identity.rs:631`). Production staged repair can subsequently write a `replace:…` pre-mark and lose its adoption commit, leaving that mark on an in-place rebuilt fragment (`crates/custodian/src/reconstruction/staged.rs:514`, `crates/custodian/src/reconstruction/staged.rs:628`). The patch itself recognizes that a later full-redundancy repair drains the repair request without consuming this pre-mark (`crates/custodian/src/orphan_identity.rs:106`). Publication and the records drain can then remove staged protection while the mark survives under the committed object. A later Complete installs a generation retirement obligation without refreshing that mark (`crates/core/src/multipart/complete.rs:1903`). GC's keyed check finds no retirement token in the repair event and permits deletion on the old repair stamp (`crates/custodian/src/gc.rs:812`).

The independent reproduction uses the supplied integration fixture, a real in-memory redb backend, production staging/part commit/repair/Complete, and one ManualClock for repair and publication. It plants no orphan mark:

1. Certify the clean store at 10,000,000 and advance beyond its 60,000 ms grace.
2. Stage and commit a part; lose one fragment on a live server; enqueue repair. Inject one adoption-commit failure after the in-place repair writes the fragment and its pre-mark at 10,060,001.
3. Run another reconstruction step, then publish the part and run the records drain. The repair request and part record disappear, while the pre-mark and original marker remain. The reaper refuses throughout these steps, holding the marking drain.
4. Advance past the repair mark's grace and supersede the object through another production Complete at 10,120,002.
5. Run GC before the marking drain. The repaired fragment disappears immediately; the generation obligation is still present. The same sequence without initial certification passes: cleanup removes the pre-mark under the committed reference, and the fragment survives the later supersede.

Run the retained probe from the review directory with `./pdca-reviewer-1083-probe/post_certification reviewer_ --nocapture`. Its source is `pdca-reviewer-1083-probe/post_certification.rs`; compiler arguments are in the adjacent `compile-command.json`. Evidence: `reviewer-post-certification.log:6` records the passing control and `reviewer-post-certification.log:8` records the failing certified case. The three frozen batch-review reports are duplicates of this one independently confirmed defect (`gate-logs/T4-batch-review.log:13`). The existing failed-adoption regression starts without a marker and exits through Abort, so it does not exercise this lifecycle (`crates/custodian/tests/orphan_identity_cleanup.rs:2686`).

C5 is plain `NEEDS-HUMAN`, not `[impl]`, because the fast path follows the brief's explicit one-time design (`brief.md:1001`) while the brief excludes repair destination marks and Complete routing changes (`brief.md:474`). Decide whether to re-enter Plan or assign a prerequisite that preserves mark identity after certification; carry this regression into that decision. This does not reopen the settled expired-lease or seeded-DST deferrals (#1085 and #660). The probe uses `ExpiredPendingPolicy::Defer`.

**Verification evidence supports the stated checks, with the following limits.** The instance wrappers are absent from this target as expected; their frozen logs were read rather than treated as missing evidence.

- **C4-ci: PASS in frozen evidence.** The full workspace/DST gate ends successfully (`gate-logs/C4-ci.log:5527`), including conformance and statics checks (`gate-logs/C4-ci.log:4867`). Independently rerun here: 654 custodian tests passed, one ignored, plus fmt, Clippy with warnings denied, typos, docs lint, and render/link audit (`reviewer-checks.log:1`). This is not a claim that the full workspace/DST gate was independently rerun.
- **C4-verify: PASS independently reproduced.** Production-only stash gives executable red, restoration gives green (`reviewer-red-green.log:567`, `reviewer-red-green.log:691`).
- **C4-diff-cov: PASS in frozen evidence.** 1,048 of 1,107 instrumentable changed lines executed, 94.7%; the log explicitly describes its existing-suite/co-located-test coverage boundary (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1181`). Coverage was not independently recomputed.
- **C5-mutants: recorded FAIL, not evidence of a surviving mutant.** The log reports 264 caught, 38 unviable, and seven 300-second timeouts, exit 3; it reports no survivor and does not establish that the timeout cases were caught (`gate-logs/C5-mutants.log:7`, `gate-logs/C5-mutants.log:13`). The 71-minute campaign was not rerun.
- **T4-batch-review: FAIL confirmed as one distinct safety defect.** All three reports name the same post-certification sequence (`gate-logs/T4-batch-review.log:13`).
- **T4-contribution: N/A.** Publication artifacts are absent by design; the substantive contribution audit is owed to the publish rerun, not a human clearance here (`gate-logs/T4-contribution.log:10`).
- **host-tikv: PASS in frozen evidence.** Both requested feature compilations completed (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:210`). The brief's named tool dependencies were exercised: typos and docs rendering were also rerun here, and the TiKV log shows actual compilation rather than a code-read substitute. No undischarged named external dependency was established.

The prior-art limitation is historical evidence, not target staleness: the brief identifies affected paths and rejected attempts, but a path-filtered history query in the supplied target returns only its synthetic base (`reviewer-target-state.log:7`). Tier-1 disk-fault and Tier-2 kill/reconstruct follow-up are warranted for this custodian durability change after the safety decision; they do not replace the required regression or reopen #660.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup gate)

**Verdict: refuted on its own invariant, not on this re-plan's dispatch fix.** The new dispatch (records drain under a refusal), the J3d reclassification and the certification clock all hold, and their tests catch the mutations the brief names. But once the marker is written it is never re-checked, and an in-tree writer — the staged in-place rebuild — can still leave a mark that later goes stale. GC then reclaims a superseded generation's fragments inside the reader's grace. This is the T4 batch review's blocking finding (3 of 3 passes, `gate-logs/T4-batch-review.log`). I reproduced it with production paths, down to a chunk left with fewer than `k` fragments.

## Findings

- NEEDS-HUMAN [human] — **After certification a staged in-place pre-mark goes stale, and GC reclaims a superseded generation inside its grace.** `crates/custodian/src/orphan_identity.rs:630-634` answers `Satisfied` for good once the marker is valid. The staged repair pre-marks an in-place position (`crates/custodian/src/reconstruction/staged.rs:509-531`; `:614` skips only the vacated mark). If the adoption loses after the write landed, the next pass finds the chunk whole and drains the repair (`staged.rs:240-241`), so the `replace:` pre-mark stays on the part's own position. Complete publishes the part without touching marks, the records drain retires the part records, and a later Complete supersede writes no mark. GC then judges the `replace:` mark by its old stamp: `retirement_draining` answers false because a `replace:` event names no retire token (`crates/custodian/src/gc.rs:731`, `:811-812`), and the gate is open. **Probe** (code below; production `stage_part`/`commit_part`, the rig's own `fail_the_adoption` as J3a uses it, production `complete_upload` twice, `reconcile_step` for every pass): two in-place rebuilds of one RS(2,1) chunk lose their adoptions after certification. After the supersede, the first GC pass before the drain reclaimed both fragments **at the supersede instant**: 1 of 3 fragments left of a k=2 chunk, so a reader of the superseded generation cannot read it. **Control**: the same steps with no marker written first pass — the lap blocks, then drops the mark once the records drain. So the failure comes from the one-time marker plus this writer, not from the probe. The committed repair path already refuses to pre-mark in place for exactly this reason (`crates/custodian/src/premark.rs:34-44`); the staged path was never brought in line, and this patch does not touch either file. The `deferred: #825` at `staged.rs:533` lists other pre-mark residuals, not this one, so the rubric's deferral rule does not settle it. Not a regression against the base (no gate there), but it breaks the brief's invariant ("no fragment is reclaimed on the stamp of an event older than the one that last unreferenced it") in steady state, which is what matters after the single certification on deploy. A human must pick: (a) make the staged in-place path delete instead of pre-mark, as `premark.rs` does — outside this brief's file set and on #1084's surface, and it removes the writer J3a and D4b are built on; (b) drop "one-time" and keep the cleanup walking after certification; or (c) defer to a tracked issue and record the T4 finding as rejected with that reference. The gating T4 row stays red until one is chosen.

- NEEDS-HUMAN [human] — **The brief's Production reach (d) residual has an in-tree writer, which the brief said makes it a §6 item.** The same lost in-place adoption, under an `Open` upload, blocks every lap (`crates/custodian/src/orphan_identity.rs:106-111`; pinned by `crates/custodian/tests/orphan_identity_cleanup.rs:2686`). Under a lasting reaper refusal with an abandoned client, the only exit is an operator abort, and marked GC stays stopped store-wide until then. The brief: "If Do finds such a writer, that is a §6 item for the human, not a silent residual." The patch documents it (module doc, `06-runtime-view.md:94`), but a human must accept this exit or take fix (a) above, which removes this finding and the previous one together.

- NEEDS-HUMAN [impl] — **The docs say the pre-mark goes once the upload completes; after certification it never goes.** `docs/design/architecture/06-runtime-view.md:94` ("That record goes once the upload is completed, aborted or reaped") and `crates/custodian/src/orphan_identity.rs:108-110` ("That mark blocks until the session ends"). Completion neither writes nor removes a mark; only a later cleanup lap drops it, and none runs once the marker is valid (`orphan_identity.rs:630-634`). Whatever the first finding settles, the text must say what actually removes that mark, or stop saying it is removed.

## Refutation attempts that did not land

- **Red→green evidence.** The C4-verify red (72 of 74 red with production reverted) is mostly "no marker written", which alone does not show that each leg tells right from wrong. So I ran three of the brief's required mutations on a scratch copy:
  - records drain only when `reap()` answers true (iteration 8's dispatch, `crates/custodian/src/reconciliation.rs:213`): both D4 legs, the D4 records-cursor leg and D4b's unnamed-parts leg go red;
  - certification instant taken as the step's `now_millis` (`orphan_identity.rs:733`): both J5a step-7 legs go red;
  - teardown-owed part record kept in the staged class (the `owed_by` set in `Reading::obligation`): both J3d legs and both D4b legs go red.
  The re-plan's new legs discriminate.
- **J3d reclassification.** Only `session_teardown` and `unnamed_parts` give a `retire:bytes:` obligation a `{parts}`/`all` scope (`crates/core/src/multipart/retire.rs:1178-1190`, `:1271-1286`), both installed in the batch that ends the session. `owes` checks the upload id (`orphan_identity.rs:1771-1787`); the drop guard pins the part record, the obligation, the mark and the lap record; an unowed or overflow staged namer still blocks (`orphan_identity.rs:927-933`). I found no live record it wrongly drops under.
- **Records drain alone.** Own cursor (`RECORDS_CURSOR_KEY`), plans no `retire:bytes:` step, never answers `Satisfied`; the no-fleet arm is unchanged. A reaper fault still skips the drain that step, as on the base. Nothing found.
- **The gate's `Partial` answer in GC** cannot cause a busy loop: the deployed loop runs on an interval and only reports it (`crates/server/src/cli/custodian_role.rs:274`).

## Probe (appended to `crates/custodian/tests/orphan_identity_cleanup.rs` on a scratch copy; fails on the patch)

```rust
/// ADVERSARY PROBE (not part of the patch). After the marker is certified, a staged in-place
/// rebuild loses its adoption: its `replace:` pre-mark stays on the part's own position. The
/// upload then publishes, its records drain, and a production Complete supersedes the object.
/// GC-only passes before the marking drain (held by a refusal) must reclaim nothing of the
/// superseded generation inside the supersede's grace.
#[tokio::test]
async fn adversary_a_post_certification_in_place_pre_mark_is_judged_by_its_old_stamp() {
    let rig = Rig::new().await;
    rig.with_domains();
    rig.certify(3).await;
    rig.clock.advance(GRACE);

    let object = "photos/adv";
    let id = rig.session(1, object).await;
    let (chunk, digest) = rig.commit_staged_part(&id, 1, 9_800).await;
    let at = positions(std::slice::from_ref(&chunk));
    // The refusal keeps the reaper from ending the Open upload (its stamps are old) and, later,
    // holds the marking drain.
    rig.hold_drain(true);

    // Two in-place rebuilds, each losing its adoption, one fragment at a time.
    let mut premarked = Vec::new();
    for &lost in &[at[2], at[1]] {
        assert!(rig.fleet.take(lost.0, lost.1).is_some());
        enqueue_repair(&*rig.store.inner, chunk.id, "scrub").await.unwrap();
        rig.fail_the_adoption();
        let _ = rig.step().await.expect_err("the adoption's fault");
        assert!(rig.fleet.holds(lost), "the fragment was written in place");
        let premark = rig.mark(lost).await.expect("the pre-mark stands");
        rig.step().await.unwrap(); // whole again: the repair drains, nothing consumes the pre-mark
        assert_eq!(rig.mark(lost).await, Some(premark));
        premarked.push(lost);
        rig.clock.advance(GRACE);
    }
    assert!(rig.marker().await.is_some(), "the marker stays valid throughout");

    // Publish the part; the records drain retires its records under the refusal.
    complete_with(&rig.store.inner, &id, object, &[(1, digest)], 98).await;
    for _ in 0..3 {
        rig.step().await.unwrap();
    }
    assert_eq!(rig.store.value(&part_key(&id, part(1))).await, None, "records retired");
    rig.clock.advance(2 * GRACE);

    // A production Complete supersedes the object: one generation obligation, no marks.
    let superseded_at = rig.now();
    let key = rig.supersede(2, object, 98, 9_900).await;
    assert!(rig.store.value(&key).await.is_some());

    // GC before the drain, well inside the supersede's grace.
    rig.gc_before_the_drain().await;
    assert!(rig.now() < superseded_at + GRACE);
    let reclaimed: Vec<_> = premarked.iter().copied().filter(|&p| !rig.fleet.holds(p)).collect();
    assert!(
        reclaimed.is_empty(),
        "reclaimed {reclaimed:?} at {} inside the supersede's grace (superseded at {superseded_at}); \
         {} of 3 fragments left of a k=2 chunk",
        rig.now(),
        at.iter().filter(|&&p| rig.fleet.holds(p)).count()
    );
}
```

Output: `reclaimed [(2, FragmentId { chunk: 9800, index: 2 }), (1, FragmentId { chunk: 9800, index: 1 })] at 10300000 inside the supersede's grace (superseded at 10300000); 1 of 3 fragments left of a k=2 chunk`. The control (the same test without the first `rig.certify(3)`, asserting no marker yet) passes.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [human] — `crates/custodian/src/orphan_identity.rs:631`: **Certification is not preserved by current writers.** Once a marker is valid, this return skips every subsequent ledger reading. A staged in-place repair can then write its fragment but fail adoption, leaving its `replace:` pre-mark; the next repair drains the now-satisfied repair obligation without consuming that mark (`crates/custodian/tests/orphan_identity_cleanup.rs:2716`). Publish that part, let its records drain, age the pre-mark, then supersede the object through Complete. Complete installs the generation obligation without replacing the pre-mark (`crates/core/src/multipart/complete.rs:1903`), and GC's keyed check finds no retirement token for `replace:` (`crates/custodian/src/gc.rs:811`), permitting reclamation before the supersede's grace. This corroborates the frozen T4 finding, consolidated here once. The one-time proof needs a writer invariant that preserves it; choosing that change requires a scope decision because the brief excludes repair/publication changes. Add coverage with certification preceding the failed repair and publication.

- NEEDS-HUMAN [human] — `crates/custodian/src/orphan_identity.rs:1067`: **A current writer can still hold all marked reclamation indefinitely under a reaper refusal.** Before certification, the same failed in-place adoption leaves a mark under an `Open` upload's part record. Subsequent reconstruction removes the repair obligation, while cleanup repeatedly blocks on the surviving record; the records-only drain cannot remove it. The new test explicitly demonstrates this and obtains progress only by externally aborting the upload (`crates/custodian/tests/orphan_identity_cleanup.rs:2686`, `crates/custodian/tests/orphan_identity_cleanup.rs:2738`). An abandoned client therefore leaves unrelated marked fragments held until operator intervention or the refusal ends. Production reach (d) in the brief explicitly reserves this newly discovered current-writer residual for human adjudication: accept that operational exception or extend scope to provide an automatic exit.

No additional implementation defects or actionable reuse/simplification findings identified. Review used target-source inspection and frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan and retirement ledgers, restore-fence state, audit log. Boundaries: custodian ↔ metadata/coordination and custodian → D-server deletion (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Certification does not remain sound after later repair pre-marks.** `crates/custodian/src/orphan_identity.rs:631` stops inspecting marks once the marker is valid, but current writers can subsequently leave a repair pre-mark on a still-referenced fragment. The new test at `crates/custodian/tests/orphan_identity_cleanup.rs:2686` establishes that a failed in-place staged repair leaves such a mark and that the healthy retry drains the repair without consuming it; it tests this only before certification. If that part is subsequently published, its leftover part records drained, and its generation superseded, Complete installs the new retirement obligation without refreshing the mark (`crates/core/src/multipart/complete.rs:1903`). The open gate then permits GC to judge the aged repair mark (`crates/custodian/src/gc.rs:729`), whose event names no retirement obligation (`crates/custodian/src/gc.rs:811`), before the new drain establishes reader-safe grace. This defeats the new gate's claimed protection against **§14.5 Premature GC of a still-referenced fragment**, including readers retaining the previous version (§14.6–§14.7). Preserve or invalidate certification when later mark lifecycles break its invariant. Add the missing abuse-case regression for repair marks created after certification and surviving publication/supersession; it must assert that the previous generation remains available throughout its new reader-grace window, including before retirement drains.

Source review only; no build or tests run. Frozen CI and per-fix evidence pass, while the frozen batch review independently reports the same certification gap. No additional security findings; the explicit #1085 and #660 deferrals are not reopened.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Decide how the one-time proof remains valid under current writers — a failed repair creates a new pre-mark after certification that later licenses premature reclamation; the prescribed fast path and explicit writer exclusions make this a design/ownership decision (`crates/custodian/src/orphan_identity.rs:631`; `brief.md:474`; `reviewer-post-certification.log:8`).
- [ ] T4 Contribution — Confirm the affected-path merged and closed/rejected prior-art search — the brief records it, but the available target has only one synthetic base commit and cannot independently establish that history; the batch-review defect is confirmed below (`brief.md:718`; `reviewer-target-state.log:4`; `gate-logs/T4-batch-review.log:13`).
- [ ] Validation — fitness-to-purpose — Decide whether the final design preserves superseded readers' grace and provides acceptable operator recovery before rollout — passing migration tests do not discharge the observed post-certification counterexample (`brief.md:415`; `crates/custodian/src/orphan_identity.rs:106`; `reviewer-post-certification.log:8`).
- [ ] **After certification a staged in-place pre-mark goes stale, and GC reclaims a superseded generation inside its grace.** `crates/custodian/src/orphan_identity.rs:630-634` answers `Satisfied` for good once the marker is valid. The staged repair pre-marks an in-place position (`crates/custodian/src/reconstruction/staged.rs:509-531`; `:614` skips only the vacated mark). If the adoption loses after the write landed, the next pass finds the chunk whole and drains the repair (`staged.rs:240-241`), so the `replace:` pre-mark stays on the part's own position. Complete publishes the part without touching marks, the records drain retires the part records, and a later Complete supersede writes no mark. GC then judges the `replace:` mark by its old stamp: `retirement_draining` answers false because a `replace:` event names no retire token (`crates/custodian/src/gc.rs:731`, `:811-812`), and the gate is open. **Probe** (code below; production `stage_part`/`commit_part`, the rig's own `fail_the_adoption` as J3a uses it, production `complete_upload` twice, `reconcile_step` for every pass): two in-place rebuilds of one RS(2,1) chunk lose their adoptions after certification. After the supersede, the first GC pass before the drain reclaimed both fragments **at the supersede instant**: 1 of 3 fragments left of a k=2 chunk, so a reader of the superseded generation cannot read it. **Control**: the same steps with no marker written first pass — the lap blocks, then drops the mark once the records drain. So the failure comes from the one-time marker plus this writer, not from the probe. The committed repair path already refuses to pre-mark in place for exactly this reason (`crates/custodian/src/premark.rs:34-44`); the staged path was never brought in line, and this patch does not touch either file. The `deferred: #825` at `staged.rs:533` lists other pre-mark residuals, not this one, so the rubric's deferral rule does not settle it. Not a regression against the base (no gate there), but it breaks the brief's invariant ("no fragment is reclaimed on the stamp of an event older than the one that last unreferenced it") in steady state, which is what matters after the single certification on deploy. A human must pick: (a) make the staged in-place path delete instead of pre-mark, as `premark.rs` does — outside this brief's file set and on #1084's surface, and it removes the writer J3a and D4b are built on; (b) drop "one-time" and keep the cleanup walking after certification; or (c) defer to a tracked issue and record the T4 finding as rejected with that reference. The gating T4 row stays red until one is chosen.
- [ ] **The brief's Production reach (d) residual has an in-tree writer, which the brief said makes it a §6 item.** The same lost in-place adoption, under an `Open` upload, blocks every lap (`crates/custodian/src/orphan_identity.rs:106-111`; pinned by `crates/custodian/tests/orphan_identity_cleanup.rs:2686`). Under a lasting reaper refusal with an abandoned client, the only exit is an operator abort, and marked GC stays stopped store-wide until then. The brief: "If Do finds such a writer, that is a §6 item for the human, not a silent residual." The patch documents it (module doc, `06-runtime-view.md:94`), but a human must accept this exit or take fix (a) above, which removes this finding and the previous one together.
- [ ] **The docs say the pre-mark goes once the upload completes; after certification it never goes.** `docs/design/architecture/06-runtime-view.md:94` ("That record goes once the upload is completed, aborted or reaped") and `crates/custodian/src/orphan_identity.rs:108-110` ("That mark blocks until the session ends"). Completion neither writes nor removes a mark; only a later cleanup lap drops it, and none runs once the marker is valid (`orphan_identity.rs:630-634`). Whatever the first finding settles, the text must say what actually removes that mark, or stop saying it is removed.
- [ ] `crates/custodian/src/orphan_identity.rs:631`: **Certification is not preserved by current writers.** Once a marker is valid, this return skips every subsequent ledger reading. A staged in-place repair can then write its fragment but fail adoption, leaving its `replace:` pre-mark; the next repair drains the now-satisfied repair obligation without consuming that mark (`crates/custodian/tests/orphan_identity_cleanup.rs:2716`). Publish that part, let its records drain, age the pre-mark, then supersede the object through Complete. Complete installs the generation obligation without replacing the pre-mark (`crates/core/src/multipart/complete.rs:1903`), and GC's keyed check finds no retirement token for `replace:` (`crates/custodian/src/gc.rs:811`), permitting reclamation before the supersede's grace. This corroborates the frozen T4 finding, consolidated here once. The one-time proof needs a writer invariant that preserves it; choosing that change requires a scope decision because the brief excludes repair/publication changes. Add coverage with certification preceding the failed repair and publication.
- [ ] `crates/custodian/src/orphan_identity.rs:1067`: **A current writer can still hold all marked reclamation indefinitely under a reaper refusal.** Before certification, the same failed in-place adoption leaves a mark under an `Open` upload's part record. Subsequent reconstruction removes the repair obligation, while cleanup repeatedly blocks on the surviving record; the records-only drain cannot remove it. The new test explicitly demonstrates this and obtains progress only by externally aborting the upload (`crates/custodian/tests/orphan_identity_cleanup.rs:2686`, `crates/custodian/tests/orphan_identity_cleanup.rs:2738`). An abandoned client therefore leaves unrelated marked fragments held until operator intervention or the refusal ends. Production reach (d) in the brief explicitly reserves this newly discovered current-writer residual for human adjudication: accept that operational exception or extend scope to provide an automatic exit.
- [ ] **Certification does not remain sound after later repair pre-marks.** `crates/custodian/src/orphan_identity.rs:631` stops inspecting marks once the marker is valid, but current writers can subsequently leave a repair pre-mark on a still-referenced fragment. The new test at `crates/custodian/tests/orphan_identity_cleanup.rs:2686` establishes that a failed in-place staged repair leaves such a mark and that the healthy retry drains the repair without consuming it; it tests this only before certification. If that part is subsequently published, its leftover part records drained, and its generation superseded, Complete installs the new retirement obligation without refreshing the mark (`crates/core/src/multipart/complete.rs:1903`). The open gate then permits GC to judge the aged repair mark (`crates/custodian/src/gc.rs:729`), whose event names no retirement obligation (`crates/custodian/src/gc.rs:811`), before the new drain establishes reader-safe grace. This defeats the new gate's claimed protection against **§14.5 Premature GC of a still-referenced fragment**, including readers retaining the previous version (§14.6–§14.7). Preserve or invalidate certification when later mark lifecycles break its invariant. Add the missing abuse-case regression for repair marks created after certification and surviving publication/supersession; it must assert that the previous generation remains available throughout its new reader-grace window, including before retirement drains.
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- [ ] **The refusal-independence promise still has a current-production counterexample.** `brief.md:28-32` promises that no refusal holds cleanup through an undrained record, but `brief.md:530-535` leaves the ended-upload case for Do to investigate. The target already supplies that case: staged reconstruction supports rebuilding a fragment in place (`crates/custodian/tests/staged_repair.rs:2379`), writes a fresh destination pre-mark (`crates/custodian/src/reconstruction/staged.rs:514-528`), and pins adoption to the old session bytes (`:597-610`). Run production Abort after the fragment write but before adoption: Abort installs only the byte-mode teardown obligation (`crates/core/src/multipart/abort.rs:250-255`, `:321-326`), and the failed adoption leaves the pre-mark and original part record (`crates/custodian/src/reconstruction/staged.rs:628-632`). With a refusing reaper, reconstruction will not repair the now-ended upload (`:258-262`), and the proposed dispatch still pauses its byte drain and session teardown (`brief.md:823`). The part still names the marked position, so the cleanup's staged rule blocks certification (`brief.md:760-763`); running records-only obligations cannot clear it. This needs neither a restore nor a pre-0016 mark. Resolve Production reach (d) in Plan: specify a safe exit or obtain an explicit exception to the promised outcome, and add this interleaving to D4. Its completed-upload fixture does not test this path.
- [ ] **The prescribed certification timestamp can open GC before the superseded reader's grace expires.** `brief.md:677-678` sets certification to the certifying step's `now_millis`, although J5a requires certification after the supersede (`brief.md:173-180`). The deployed caller samples that argument before entering the step (`crates/server/src/custodian.rs:526-536`), which awaits reconstruction and retirement before the proposed cleanup (`crates/custodian/src/reconciliation.rs:168-199`; `brief.md:849`). The target explicitly warns that this timestamp can predate an obligation installed during the pass (`crates/custodian/src/retirement.rs:820-823`). Counterexample: start the step at t0; Complete supersedes at t1 > t0 before cleanup reads the reference classes; cleanup sees a `reclaiming` mark under only the new obligation and certifies with C = t0. GC may then resume at t0 + grace, earlier than t1 + grace: its resume arm has no further grace or obligation check (`crates/custodian/src/gc.rs:685-691`). Revise the clock rule to sample the same clock after the certifying observations, and extend J5a to advance time and supersede inside the running step. The existing sequence supersedes before starting full passes and misses this failure.
- [ ] size backstop — this slice is behaving oversized: production logic is 176 KB, tests 400 KB (threshold 150 KB of logic); the mutation gate generated 309 mutants for the bundle diff (threshold 200). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [ ] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
- [ ] **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
- [ ] C5 Causal adequacy — Assess the scheduled settled-round mutation results before accepting mutation coverage — `C5-mutants` remains pending with no log, so surviving mutants cannot be adjudicated from this round's evidence; the independent regression supports the stated cause (`check-gates.json:66`, `reviewer-red-green.log:716`).
- [ ] **A reaper refusal still stops all marked GC. D1's decoupling only holds while no mark sits under a leftover `part:` record.** The cleanup now runs whatever `reap()` answered (`crates/custodian/src/reconciliation.rs:216-217`). But any mark that a staged record names blocks the lap (`crates/custodian/src/orphan_identity.rs:982-984`), and that includes fresh marks, not only stale ones. The records drain is the only thing that removes a published upload's `part:` records, and it runs inside the retirement leg, which is still behind `if reap(...)` (`reconciliation.rs:189-190`). So under a sustained refusal, that block never clears. **Concrete failing case** (production paths only, no planted marks): (1) commit a plain object with `commit_create` and publish a one-chunk upload with the production `complete_upload`; (2) make the reaper refuse, as in D1's `hold_drain(true)`; (3) delete both objects with the production inline `unlink`; (4) run 20 full passes, advancing the clock one grace window after each. **Observed:** no marker is ever written, the plain object's fragment is never reclaimed, and every lap blocks on the completed upload's `part:…:1` record. **Control** (same store, no refusal): the marker is written on step 1 and the plain fragment is reclaimed. This is the outcome the iteration-2 sign-off rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included", brief *Alternatives considered*). It hits whenever the marker is not valid: at first deploy, and after every restore. The existing test `j3b_j3c_a_published_part_blocks_until_its_records_drain` already shows the mechanism: it certifies only after `hold_drain(false)` (`crates/custodian/tests/orphan_identity_cleanup.rs:1725`). Two claims are therefore unwarranted. The docs line "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`; brief Production reach (d)) is not true. The docs' "clears without a human once the drain retires that part record" (same line) is true only while the reaper accepts. The docs also call the blocking case "a stale record an upload's staged parts still name", but a fresh delete mark blocks just the same. The fix needs a design decision, because it bends the brief's "named by any staged record ⇒ block" rule (J3b). Options include: run the `retire:records:` parts drain whatever the reaper answers (it writes no profile-sized multipart records); exempt `part:` records that a pending `retire:records:` obligation owes when the committed map names the same position; or state the dependency plainly in the docs and in D1.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): Why rejected: after the cleanup certifies, the one-time proof is never re-checked, and a current writer — the staged in-place rebuild that loses its adoption — leaves a `replace:` pre-mark on a still-referenced position. A later Complete supersede then lets GC reclaim the superseded generation inside its reader grace (reproduced by the reviewer and the adversary on production paths; gating T4 batch review red). This breaks 0016 decision 4's premise that stale marks on referenced fragments come only from one-time populations. The fix is outside this brief's file set, so a rebuild under it cannot reach it. Do NOT switch to continuous post-certification sweeping: it only narrows the window and costs every pass for good. What to change next (Plan): 1. Amend proposal 0016 decision 4 (still draft): make the premise a normative writer rule — no writer leaves a mark on a position the placement still names; an in-place rebuild deletes the existing mark instead of writing one (as `crates/custodian/src/premark.rs` already does for committed repair). List the covered writers, state the proof is sound only while the rule holds, and add an X-row for this finding. Goes through the normal design-doc process, not this bundle. 2. New prerequisite slice: bring the staged in-place rebuild (`crates/custodian/src/reconstruction/staged.rs`) in line with the `premark.rs` no-mark rule, with a regression test: in-place write lands, adoption fails, no mark is left. 3. Re-plan 1083 on top of that prerequisite: add the reviewer's post-certification probe (certify, failed in-place adoption, publish, records drain, supersede, GC before drain — previous generation must survive its grace) as a required leg; drop the Open-upload Production reach (d) residual, since no current writer produces it; correct the docs/doc-comment claim that the pre-mark "goes once the upload is completed, aborted or reaped" (`06-runtime-view.md:94`, `orphan_identity.rs:106-111`); rebase legs J3a and D4b onto a planted stale mark (e.g. restored image) instead of the removed writer. Already fixed this round and should not be reopened: records drain under reaper refusal (D4), ended-upload part reclassification (D4b/J3d), certification instant read after the lap's last reading (J5a).
- By / date: Eduard Ralph / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
