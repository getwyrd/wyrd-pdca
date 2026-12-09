# Design proposal — issue 1083 / orphan-identity-cleanup-gate

> Child 1 of 3 of #1014's split (#1014 is #659's child-3, slice 6 of #636). Do reads ONLY this
> file. Keep the `- **Label:** value` lines. The design is normative in proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`. Before writing code, read
> **decision 4**'s keyed protection and its migration gate (`0016:1228-1282`) and X111
> (`0016:2650`).
>
> **Citations are verified on `be363db`** (2026-12-09), `origin/main`. It already carries #1019
> (`c4644a2`), #1084 (`49651fa`, the destination pre-mark) and #1099 (`a873ea6`, completed-session
> expiry; it changed `complete_upload`'s signature). Since the previous brief's base (`739c67f`),
> `crates/core/src/metadata.rs`, `crates/core/src/multipart.rs` and `crates/server/src/cli.rs`
> were split into submodules; every anchor below is re-located. Iteration 8 was built and checked
> on `be363db`.
>
> **This is the third re-plan of #1083.** Iteration 8 (2026-12-08) passed `cargo xtask ci`, the
> per-fix red→green, diff coverage and a clean three-pass batch review, and its sign-off found the
> patch sound except **one design bug**: a reaper refusal still stops all marked GC, through the
> staged block (*Re-plan record*). **Start from `iteration-v8/patch.diff`.** Keep its design and its
> tests. Change the dispatch (Design, *Dispatch*), add leg D4, extend D2, re-hold the records drain
> where a leg relied on the refusing reaper for it (*Verification posture*), and correct the docs
> and doc comments that say a refusal "pauses multipart retirement and nothing else".
>
> **Plan-review revision (2026-12-09).** The antagonistic plan review found two more design gaps,
> both settled here (*Re-plan record*): an ended upload's leftover `part:` records now count as
> their teardown obligation's namers, not the staged class (Design, *Precedence*; legs D4b, J3d);
> and the certification instant is read from the loop's clock **after** the certifying lap's last
> class reading, never the step's `now_millis` (Design, *The gate*; J5a step 7).

- **Slug:** orphan-identity-cleanup-gate
- **Track:** alpha
- **Kind:** enhancement (design proposal 0016, decision 4)
- **Size budget:** accepted — one outcome that can't ship in parts: a gate without the cleanup stops marked GC on main for good, and a cleanup without the gate protects nothing (declined at the iteration-2 sign-off and again at iteration 8's: "No split is wanted; the size budget stays accepted, logic is steady at about 129 KB and the growth is tests"). This re-plan adds one dispatch rule in `reconciliation.rs` and a records-only entry to the existing ledger walk in `retirement.rs`, and its plan-review revision one classification rule and one clock read in the cleanup; the sizer's last estimate is 130 KB of logic in 6 files against a 150 KB budget.
- **Goal:** GC stops trusting a fragment's `orphan:` mark to name the event that last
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
- **Success criterion:** A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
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
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian`, over the
  in-memory redb store. The custodian crate already has `wyrd-metadata-redb` as a dev-dependency
  (`crates/custodian/Cargo.toml:65`), so no `Cargo.toml` change is needed for the test.
  - **(G1) and (G2) are red on the base** through existing APIs only: GC reclaims the
    stale-marked fragment (`gc.rs:702`, `:768-774`). Iteration 8's frozen C4-verify log shows
    that on `be363db` (`iteration-v8/gate-logs/C4-verify.log`: 61 of 62 tests red with the
    production change reverted).
  - **(D4) is red on iteration 8's dispatch**, which is this re-plan's reason. The iteration-8
    adversary reproduced it with production paths only: 30 full passes, every step `Blocked` on
    the upload's `part:…:1`, no marker, the plain object's fragments never reclaimed
    (`iteration-v8/SUMMARY.md` §5, adversary). The control (no refusal) certifies on step 1.
  - **(D4b) and (J5a) step 7 are red on the pre-revision design** (the plan review's two
    counterexamples; both by reading, and Do records each red's run).
    - D4b is red on iteration 8's patch: its `verdict` blocks any mark of another event under a
      staged namer (`Cause::StagedNamed`), and under a refusal the marking drain that removes the
      ended upload's part record is paused, so every lap blocks.
    - J5a step 7 is red under the brief's previous clock rule (certify at the step's `now_millis`,
      `t0`): GC at `t0 + grace` finishes the fragment, before `t1 + grace`. Iteration 8's patch
      already reads the clock after the class readings, so this leg pins it rather than changing
      it.
  - So the test file earns a real C4-verify red, provided it compiles against the base (see
    Verification posture).
  - Every other leg is red on the mutation named for it in Verification posture.
  - **(D1), (D4), (D4b) and (K3) are the reds earlier designs fail**: D1 under the
    reaper-coupled cleanup, D4 under the reaper-coupled records drain, D4b under the staged class
    holding an ended upload's records, K3 under a per-window re-read of the classes.
  - The gate's dry run: `engine/scripts/run-verify.sh --classify` on a synthetic patch of this
    child's expected file set (added: `orphan_identity.rs`, `orphan_identity/tests.rs` and the
    test; modified: `gc.rs`, `reconciliation.rs`, `retirement.rs`, `reaper.rs`, `lib.rs`,
    `crates/custodian/tests/gc.rs`, `crates/server/tests/custodian_gc.rs`, `06-runtime-view.md`)
    returned `ADDED_TEST crates/custodian/tests/orphan_identity_cleanup.rs`, `CRATE
    crates/custodian`, `CRATE crates/server` (2026-12-09). The RED leg reverts every modified file
    and keeps the added test. C4-verify is advisory in `pdca.toml`; `C4-ci`, `T4-batch-review`,
    `T4-contribution` and `host-tikv` gate.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5 C-1, and its §6 row *Storage
  lifecycle / reclamation*). Every durable fragment is, at every instant, named by a record or
  evidenced for reclamation by a mark whose grace a reader can rely on. Every state has an actor
  that exits it in bounded time.
  - **Here:** no fragment is reclaimed on the stamp of an event older than the one that last
    unreferenced it.
  - GC's keyed lookup may judge a mark by its own stamp only while the marker is valid, and only
    from one grace window after the marker's lap certified.
  - The marker is valid only after a lap that judged every mark against a complete, current
    reference set; that left no mark on a position anything still names (except where the rules
    leave it and say why); and that ran under the restore-fence generation still current.
  - **Bounded exit:** "marked reclamation stopped, marker not yet written" is a state. Its exit is
    a lap that finishes in a number of passes bounded by the ledger's size, not the namespace's,
    and that nothing outside the cleanup's own inputs can hold: **not a reaper refusal, either
    directly or through a record whose only remover the refusal pauses.** A block names a record
    for a human; it is the only exit that needs one.
  - **Sources:** the maintainer's rule of 2026-07-25 (C-1); 0016's refutation standard
    (`0016:2530-2535`, outcome (b), "a state nothing can exit"); decision 4 (`0016:1228-1282`) and
    X111 (`0016:2650`); the custodian's profile rule (`0016:2063-2072`, X99 `0016:2638`); and
    `crates/core/src/metadata/orphan.rs:41-55` (no writer replaces a `reclaiming` mark).
  - **SELF-TEST:** the invariant binds GC's judgement, the cleanup, the deployed dispatch of both
    the cleanup and the records drain, and the restore pass. No single module can satisfy it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1019
- **Conflicts with:** 1098
- **Ordering note:** **Intake cap.** `scripts/plan-cap --track alpha --need 1` read `planned 8/6
  (cap, track alpha) — room for 0, need 1: Plan intake closed` (2026-12-09). This brief is not new
  intake: it repairs bundle 1083, which the iteration-8 sign-off returned to Plan (UNPLANNED), the
  case `wyrd-pdca-P1` allows with no room. No split, no new issue. The batch's earlier override
  (Eduard Ralph, 2026-12-03, "ignore the cap", for 1083, 1098 and 1019) is unchanged.

  **Scheduling.**
  - **`Depends on: 1019`** is satisfied: #1138 merged into `main` as `c4644a2` (2026-12-04) and
    bundle 1019 is COMPLETE. Kept so the record stays continuous; it no longer moves the base,
    which is `main` (iteration 8 was built on `be363db`).
  - **`Conflicts with: 1098`.** Both edit `crates/custodian/src/gc.rs` (this child: GC's judgement
    and gate; 1098: `G_ORPHAN`'s definition) and `crates/custodian/tests/gc.rs`. This re-plan adds
    two more shared files: 1098's brief also edits `crates/custodian/src/reaper.rs` and
    `crates/custodian/src/retirement.rs`. 1098 builds after this child and reads its marker and
    grace delay.
  - **Downstream:** #1085 (child-3, `Depends on: 1083`) gates unlink/supersede routing on this
    child's marker, and owns the expired-lease arm (*Re-plan record*). 668, 669 and 670 wait on
    1085.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:**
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
- **Repro instruction:** on `be363db`:
  1. Commit a flat RS(2,1) object with `write::commit_overwrite`.
  2. Put the legacy value `1000` at `orphan_key(d, frag)` (`crates/core/src/metadata.rs:89`) for
     one of its fragments.
  3. Supersede the object with the production multipart Complete.
  4. Run `reconcile_step` with only a GC context, and the clock past `1000 + grace`.

  GC reclaims that fragment, because its mark is legacy and so `retirement_draining` answers
  false (`gc.rs:768-771`). Meanwhile the `retire:bytes:g:<inode>:<version>` obligation that owes
  it a fresh mark is still pending.

  **The re-plan's repro** (on iteration 8's patch): D4's steps 1–4. Every lap blocks on the
  upload's `part:…:1` record, which only the records drain removes, and that drain runs only
  inside `if reap(...)` (`reconciliation.rs:189`).
- **External dependencies:** `typos`, `docs-renderer`, `cmake (tikv-client build dep)`
  - The criterion needs only the base toolchain.
  - `typos` and `docs-renderer` cover the docs edit inside `cargo xtask ci`.
  - `cmake` is needed by the gating `host-tikv` host_ci row, which compiles the tikv tree on
    every Check and publish (iteration 8's row passed on this host).
- **Test file:** `crates/custodian/tests/orphan_identity_cleanup.rs`, a **NEW** file, not
  `#![cfg]`-gated. C4-verify treats an added `crates/*/tests/*.rs` as the per-fix discriminator;
  the `--classify` dry run on this child's file set gives `ADDED_TEST` for it.
- **Verification posture:** default (a flippable test), with one condition: **the file must
  compile against the base's public API.**
  - No `use` of anything this child adds. Reach this child's records by their key bytes and its
    behaviour through `reconcile_step`. Then C4-verify's red leg runs, and (G1)/(G2) fail on the
    base.
  - Unit tests that need this child's types go inline in its modules.
  - If a leg cannot be written that way, move it inline and say so in `build-notes.md`. If the
    file still cannot compile on the base, C4-verify reports UNVERIFIABLE (exit 77); record a
    base red for (G2) by hand in `build-notes.md`.
  - **The refusing reaper holds less now.** Iteration 8's rig holds "the drain" by making the
    reaper refuse (`hold_drain(true)`, about 28 legs). After this re-plan that holds the session
    leg and the marking drain only. Every leg that needs a published part's `part:`/`psum:`
    records left in place (J3b, and any other) holds the records drain another way (J3b). Every
    leg that holds only the marking drain may keep the refusal. Name the legs changed in
    `build-notes.md`.
  - **Demonstrated reds** (required; one mutation each, recorded in `build-notes.md`):
    - the gate read as open with no marker → (G1);
    - the cleanup dispatched only when `reap()` answers true → (D1);
    - the cleanup run on the no-fleet arm → (D2);
    - **the records drain run on the no-fleet arm under a refusal → (D2);**
    - **the records drain run only when `reap()` answers true (iteration 8's dispatch) → (D4);**
    - **the whole retirement leg run on a refusal → (D4)'s session-record assertion, and
      `deployed_step_with_reconstruction_and_reaper_refuses_or_drains_in_one_step`
      (`crates/custodian/tests/gc.rs:1550`), whose "the store is untouched" holds unchanged;**
    - a staged-named stale mark dropped → (J3);
    - a whole-chunk namer allowed to drop, on the committed and on the obligation side → (J4);
    - a `reclaiming` mark under a committed reference not blocking → (J5);
    - the gate opened on the marker alone, without its grace window → (J5a);
    - **the certification instant taken from the step's `now_millis` → (J5a) step 7;**
    - **an ended upload's teardown-owed part record kept in the staged class → (D4b), (J3d);**
    - **that reclassification widened to an `Open` upload's part record, to a published part's
      (records-owed) record, or to a `reclaiming` mark → (J3d)'s controls;**
    - the "another obligation" block removed → (J6);
    - the own-obligation exemption widened to every staged record of the same upload, or to
      another upload's records → (J6a);
    - a drop without the judged records' bytes → (R1)/(R3);
    - the committed maps read before the staged class → (R2);
    - the marker written at the end of a lap that met an unreadable record → (K1);
    - the committed maps read without the shared resolver's extents check → (K1, bounds case);
    - the lap forgetting an earlier block (`clean = true`) → (K2);
    - each window re-reading the classes (one class reading per window rather than per pass)
      → (K3)/(P3);
    - the block counter incremented only inside the name cap → (K4);
    - any `orphan:`-prefixed position accepted → (W1);
    - the resume position not advancing past a malformed key → (W2);
    - an auxiliary index left uncapped → (P2);
    - the marker read without its generation → (T1);
    - the marker commit not pinned to the fence record's bytes, or a lap identity rebuilt from
      (generation, clock) alone → (T2);
    - a committed drop allowed over a staged namer → (J3b).
  - **Existing tests.** The closed gate changes what GC does on a store with marks and no
    marker. Every existing test that expects a marked fragment reclaimed after grace must stay
    green. Make it so by getting a valid marker first and advancing the clock one grace window
    past its certification, as (G3) does. Never weaken the gate for them. Name each test touched
    in `build-notes.md`. Iteration 8's patch is the map of what the gate breaks (17 existing test files).
    Two existing refusal tests must stay green **with their assertions unchanged**:
    `crates/custodian/tests/gc.rs:1550` (fleet arm; its fixture holds no `retire:records:`
    obligation) and `crates/server/tests/multipart_reaper.rs:809`, `:858` (the one-shot).
  - **T4 findings this brief declines.** A batch-review finding about the expired-lease arm (a
    drop leaving a fragment the lease arm can reach) is recorded-rejected in
    `$PDCA_BUNDLE/review-rejected.md`, citing this brief's Scope and #1085. Seeded DST stays
    declined with #660.
- **Production reach:** the live path traverses all of it at Check (`reconcile_step` as deployed).
  - (a) **On deploy, marked reclamation stops until the cleanup certifies, and for one grace
    window after.** It is stopped, not delayed per mark. The docs say so plainly, and state the
    cost in terms of store size, never "a few passes":
    - A lap that meets no block certifies within ⌈L / (W − a)⌉ passes plus Do's stated constant.
      L is the ledger's marks, W the window (65,536 if GC's), and a the marks added ahead of the
      position per pass.
    - While a lap is under way, each repair-loop step reads every reference class once more:
      about one GC pass's reads, linear in the store's reference records. Once the marker is
      valid, the cleanup reads only the marker and the fence record.
  - (b) **After a restore**, marked reclamation stops again until the cleanup has walked the
    restored ledger and one grace window has passed. This relies on the post-restore pass
    running, as the runbook requires (`crates/server/src/cli.rs:243-246`: run
    `--reconcile-after-restore` after restoring metadata, with the writers stopped).
  - (c) **What keeps the marker unwritten.** Each of these is named on the audit seam:
    - a `reclaiming` mark under a live reference;
    - a mark, **fresh or stale**, on a position a staged record still names (an ended upload's
      teardown-owed `part:` record is not one: Design, *Precedence*);
    - an unreadable reference record.

    The common staged block is a mark under a published upload's leftover `part:` record: an
    unlink or overwrite of a just-completed object, or a repair's mark on the position it moved a
    published fragment from. It clears without a human once the records drain retires those
    records, **whatever the reaper answers** (D4).
  - (d) **A reaper refusal pauses the reaper, the terminal deletes and the marking drain, as on
    the base, and nothing that holds the marker for good.** On a fleet step the records drain
    keeps running. An ended upload's leftover `part:` records, whose only remover is the paused
    marking drain, are their teardown obligation's namers, not the staged class, so they hold no
    lap (Design, *Precedence*; D4b).
    - **Settled in Plan (plan review, 2026-12-09).** The review found an in-tree writer that puts
      a mark there under a refusal: a staged in-place rebuild's pre-mark
      (`crates/custodian/src/reconstruction/staged.rs:509-531`), left on the part's own position
      when the session ends between the fragment write and the adoption (`:628-632`), by an
      Abort's `{session, all}` or a Complete that leaves the part unnamed. Reconstruction runs
      under a refusal, so this needs neither a restore nor a pre-0016 mark.
    - **Residual Do must check, not assume:** a mark on a position that only an `sidx:` entry (the
      session leg's owned walk removes it) or an `Open` upload's `part:` record (the reaper's
      expiry ends that session) names. Plan found no in-tree writer that puts one there under a
      refusal: chunk ids are minted per write (`crates/core/src/write.rs:175`); staged
      reconstruction repoints `part:` records only; and while the session is `Open`, a lost
      adoption leaves its repair queued (`staged.rs:630-632`), and the retry's adoption either
      consumes the old pre-mark (in place again) or repoints the part away from it
      (`staged.rs:606-627`). So it takes a restored or pre-0016 mark, and the docs say so.
      Do confirms this in `build-notes.md`. If Do finds such a writer, that is a §6 item for the
      human, not a silent residual.
  - (e) **Under `--gc-expired-pending`** (opt-in; the deployed default is `Defer`,
    `crates/server/src/cli/custodian_role.rs:184-188`), a dropped mark leaves its fragment where
    its unmarked siblings already are. The docs name this and #1085 (Design, *Expired leases*).
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  - **GC's judgement, to gate:** `judge` (`crates/custodian/src/gc.rs:659`); its safety gate
    (`:666-681`); the resume arm (`:685-691`); the stamped arm and keyed lookup (`:693-715`;
    `retirement_draining` `:768-774`); the expired-lease arm (`:721-748`), which the gate leaves
    as it is.
  - **Peer for the walk's pass shape: GC's own pass** (`gc.rs:433-495`).
    - Staged class first (`staged_fragments`, `:442`; its source-first, paged reads documented at
      `:1522-1547`).
    - Then the committed set (`:457`), then one ledger window of at most `ORPHAN_WINDOW` entries
      (`:491`; the constant and its derivation at `:120-135`).
    - Mirror that shape: every class read once per pass, before the window is judged. Unlike GC,
      read `inode:` in pages (`MetadataStore::scan_page`), never `meta.scan` (`:1241`).
  - **Peer for "what names a position":** GC's two classes.
    - The committed `ReferenceSet` (`gc.rs:1141`, `protection` `:1182`), built through the shared
      resolver by `referenced_fragments` (`gc.rs:1236`). Resolve each committed root the same
      way: `wyrd_core::metadata::resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:436`),
      whose segment checks (`:341-381`) the walk must not re-implement.
    - The staged `StagedSet` (`gc.rs:1373-1398`), built by `staged_fragments` (`:1548`).
    - Apply their rules (trusted vs untrusted placement, whole-chunk holds, unreadable records).
  - **GC's own refusal to certify on an unreadable record:** `gc.rs:535-547`.
  - **Peer for the walk's position:** GC's ledger cursor rule, `is_resumable_cursor`
    (`gc.rs:2047-2049`) with `ORPHAN_KEY_MAX_LEN` (`:2041`). Its rule is too weak for this walk
    (W1).
  - **Marks:** `orphan_key` (`crates/core/src/metadata.rs:89`); the three shapes and the
    `reclaiming` rule (`crates/core/src/metadata/orphan.rs:24-55`, table `:24-28`);
    `encode_orphan_mark` (`orphan.rs:172`); `decode_orphan_mark` (`orphan.rs:192`). An inline
    unlink writes the legacy shape (`crates/core/src/metadata/ops.rs:176-178`).
  - **Obligations:** `retire_key` (`crates/core/src/multipart/keys.rs:694`); the payload table
    (`crates/core/src/multipart/retire.rs:718-729`); `RetiredMap` (`retire.rs:295`). What a
    Complete installs: `complete.rs:158-164`.
  - **The unreference batches the drop must not race:** inline `unlink`
    (`crates/core/src/metadata/ops.rs:133-185`; the inode delete `:151-154`, the marks
    `:176-178`) and supersede (`commit_chunk_map_superseding`, `ops.rs:253-298`), each deleting or
    replacing the inode and putting its mark in one batch.
  - **Dispatch:** `reconcile_step` (`crates/custodian/src/reconciliation.rs:140-224`).
    - The reconstruction arm: `:168-199`. Its retirement leg runs only `if reap(...)`, at `:189`.
    - The no-fleet arm: `:200-215`.
    - `reap` and its refusal: `:264-284` (doc `:249-263`), refusal at `:279-282`.
    - How a fault there is joined without costing reconstruction: `reconstruction_first`,
      `:226-247`.
    - Why the reaper gates the retirement leg: `crates/custodian/src/reaper.rs:16-24`.
  - **The records drain, and why it needs no profile:**
    - the two modes (`crates/custodian/src/retirement.rs:9-19`: records mode "deletes; it never
      writes an `orphan:` mark");
    - the leg's entry points `reconcile` (`:632`) and `reconcile_record_only` (`:653`); `run`
      (`:685-691`: session leg, then ledger walk);
    - the ledger walk `walk_ledger` (`:694-782`), its budgets (`:205-286`), its lap property
      (`:42-45`) and its position `LEDGER_CURSOR_KEY` (`:210`);
    - `visit`, where the mode splits (`:814-825`);
    - a records step: `plan` (`:930-976`, no marks at `:968`), sized only by `Budget::for_step`
      from `MAX_BATCH_OPS`/`MAX_BATCH_BYTES` (`:1004-1023`); `parts_step` (`:1028-1058`, deletes
      derived from the payload's part-number set, no read); `seg_step` (`:1079-1151`, one
      batch-bounded page of the group's `seg:` range);
    - what the profile does size: the reaper's fence (`reaper.rs:16-24`) and the session leg's
      terminal delete (`SLOT_PAGE = MAX_INFLIGHT_PARTS`,
      `crates/custodian/src/retirement/sessions.rs:186-189`);
    - 0016's rule, which binds the custodian "before constructing the staged reference set"
      (`0016:2063-2072`, X99 `0016:2638`).
  - **The clock:** the deployed loop's one `LoopClock` feeds both the steps' `now_millis` and
    `ReconstructionContext::clock` (`crates/server/src/custodian.rs:135-147`, `:718-723`; the
    field, `crates/custodian/src/reconstruction.rs:130-136`).
    - The fleet step samples its `now_millis` **before** the step runs: `reaper_pass`
      (`custodian.rs:508-537`, the sample at `:534`), called with the reconstruction context at
      `:849`. Reconstruction, the reaper and the retirement leg all run before the cleanup, so that
      sample can predate what the cleanup observes.
    - **Peer for reading the clock after an observation:** the marking drain's stamp,
      `crates/custodian/src/retirement.rs:820-823` ("never the pass's `now_millis`, which was read
      before reconstruction ran and could predate an obligation installed since"). Mirror it.
  - **Ended uploads' teardown obligations** (Design, *Precedence*):
    - the only `retire:bytes:` obligations that owe `part:` records: `session_teardown`
      (`{session, all}`, `crates/core/src/multipart/retire.rs:1178-1190`; installed by
      `open_teardown` and `completing_teardown`, `crates/core/src/multipart/session.rs:528`,
      `:552`, which Abort, the reaper and the restore fence commit) and `unnamed_parts`
      (`retire.rs:1271-1273`, installed by Complete at `complete.rs:1192`);
    - the records-mode `published_parts` (`retire.rs:1263-1265`), which is **not** one;
    - the marking drain's arms and its marks-before-deletes order
      (`crates/custodian/src/retirement/marks.rs:34-51`, `:53-62`);
    - GC's staged class outranking every mark (`gc.rs:666-681`);
    - the in-place pre-mark and the lost adoption (`staged.rs:509-531`, `:606-632`); its test
      peer, `crates/custodian/tests/staged_repair.rs:2383`.
  - **Restore:** `MPUFENCE_KEY` (`crates/core/src/multipart/keys.rs:355`). The post-restore pass
    opens a new fence generation as its first write (`crates/custodian/src/restore.rs:598-607`;
    `open_generation` `:918-934`).
  - **Expired leases, for the docs line and the `deferred: #1085` marker:**
    - `ExpiredPendingPolicy` (`gc.rs:356-384`);
    - the deployed choice (`crates/server/src/cli/custodian_role.rs:184-188`;
      `crates/server/src/custodian.rs:917-924`);
    - #1085's *Expired leases* rule.
  - **New records.** The marker, the walk position and any lap-state record are new.
    - State each one's key shape, writer, deleter and which scans see it.
    - A record under a new disjoint prefix must be invisible to the custodian's reference-set
      scans (`inode:`, `pending:`, `orphan:`; ADR-0046 `:58-61`).
    - Follow the precedent of the reaper's position record, `REAPER_CURSOR_KEY`
      (`crates/custodian/src/reaper.rs:280`).
- **Prior-art check (triage cycles):** searched by path on `be363db`, and in open and closed PRs
  (2026-12-09).
  - **Merged history:** no cleanup, marker or gate exists. `git grep -i 'orphan.identity'` under
    `crates/` and `docs/` finds only 0016's own text (`0016:1269`). `git log` for
    `crates/custodian/src/orphan_identity.rs` and the test path is empty. GC's keyed lookup came
    with #662; its reclaim intent with #812; its fragment-less sweep with #821/#823. `gc.rs` is
    unchanged since `739c67f`. The `if reap(...)` gate on the retirement leg came with the
    reaper itself (`427e5ec`, #625); the records drain with #1066 (#1061).
  - **Open PRs:** none on `getwyrd/wyrd`.
  - **Closed or rejected:**
    - **#1083's eight unpublished attempts** (2026-12-04..09, `results/issue_1083/iteration-v1`
      to `-v8`).
      - v1: same-upload exemption too broad; lap checkpoint decode accepted impossible states.
        Its fixes are J6a, W1, R3, T2 and K1's segment cases.
      - v2: lap cost of ledger × namespace, reaper coupling, an expired-lease interaction, no
        segment extents check. Settled in the 2026-12-04 re-plan.
      - v3–v7: implementation findings, each now a leg (P2, T2's repeated clock, K2's early
        block, J4's obligation side, K4's counter, J6a's other upload).
      - v8: sound except the records drain's coupling to the reaper. Settled here.
    - #1014's three unpublished attempts (2026-11-10..18, `results/issue_1014/iteration-v1..v3`);
    - #636's single-slice attempt;
    - #637's first attempt, which dropped a lapsed legacy mark whenever any `part:` record named
      the fragment.
  - The new test file does not exist on `main`.
- **Disposition hint:** new-feature

## Motivation

0016's keyed protection (decision 4) lets GC reclaim a marked fragment once the obligation the
mark names has drained. That is sound only if every mark names the event that last unreferenced
its fragment. Stale marks break that: restored images, older custodians and moves all leave
marks older than the latest unreference. The base already has an unreference that writes no mark
(Complete's generation supersede), so the gap is reachable today without any of child-3's routing
changes (G2). A permanent loss of a reader's bytes is not an acceptable cost (C-1).

The gate this requires stops marked reclamation until the cleanup has run. That makes the
cleanup's **termination** a C-1 property in its own right: a lap that never finishes on a real
store, or that an unrelated refusal can hold, turns "reclamation waits" into "reclamation stops
for good". Iteration 2 showed both on probes. Iteration 8 showed the second again by another
route: the cleanup ran under a refusal, but the records it blocks on were only ever removed by a
drain the refusal paused.

## Design

**The gate.** Until a valid marker is observed, GC treats every mark as protecting, `reclaiming`
marks included (its existing conservative arm). With a valid marker, it judges as on the base,
but only from **one grace window after the instant the marker's lap certified**. Before that, it
holds every mark as it does with no marker.
- **Where.** In `judge`, after the committed and staged protection and before the mark arms.
  `Stamped` and `Reclaiming` marks are held; `Unreadable` is held as today. The expired-lease
  arm, which fires only for a position with no mark, is unchanged.
- **Why the delay.** A `reclaiming` mark under only a pending obligation is left (J5). GC resumes
  such a mark with no grace and no obligation check (`gc.rs:685-691`). The pending-only state can
  be reached by a supersede *during* the cleanup (J5a), and a reader of the generation it
  superseded is owed a grace window from that supersede. The lap saw the pending-only state, so
  that supersede happened before the lap's last class reading, and the certification instant is
  read after that reading (*The clock*, below). Opening the gate one grace window after
  certification therefore covers it.
- **Why not distinguish the cases instead.** The delay keeps convergence for a restored,
  legacy-origin `reclaiming` mark under a generation obligation. That state's data is identical
  to J5a's; only its history differs, and no record keeps the history.
- **What it costs.** One more grace window of held marks after each certification.
- **Scope of the change.** This is a property of the gate this child adds. GC's resume arm
  (`gc.rs:685-691`) is unchanged, and so is the drain's arm (0)
  (`crates/custodian/src/retirement/marks.rs:34-44`).
- **The clock** (revised after the plan review, 2026-12-09). The certification instant is a
  reading of the loop's one clock (ADR-0009, the one GC's passes read, `custodian.rs:135-147`,
  `:718-723`) taken through the reconstruction context's `clock`, **after** the certifying lap's
  last class reading and before the marker commit. It is **never** the step's `now_millis`
  alone: the deployed caller samples that before the step (`custodian.rs:534`), and
  reconstruction, the reaper and the retirement leg run before the cleanup, so a supersede the
  lap observes can land after it. That would open the gate at `now_millis + grace`, before the
  superseded reader's `supersede + grace`, and GC's resume arm finishes a `reclaiming` mark with
  no further check (`gc.rs:685-691`). The drain's stamp follows the same rule for the same reason
  (`retirement.rs:820-823`). **Iteration 8's patch already does this** (`certified_at =
  now_millis.max(clock.now_millis())`, read after every class reading): keep it. The brief's text
  was what was wrong. J5a step 7 is the leg that pins it.
- **Alternatives.** Do may choose another mechanism with the same property: no GC pass reclaims
  a marked fragment with the clock before *that lap's certification + grace*, and the
  certification instant is no earlier than any supersede the lap observed. Do says why in
  `build-notes.md`.

**The walk** (re-plan 2026-12-04: settles the lap cost). A lap walks the `orphan:` ledger from
its head to its end in **windows**. A window is up to `W` marks, read in pages from the stored
position. Each pass judges **one window** against **one reading of every reference class taken
in that same pass**.
- **One reading per class per pass.** After reading its window, the pass reads each class once,
  whole, in pages (`scan_page`, never a whole-prefix `scan`), in the order below. As it reads, it
  keeps only the evidence for the window's positions (memory O(W), as GC's window is), and every
  auxiliary index it keeps is bounded the same way (P2).
- **Nothing of a class reading crosses a pass.** Between passes the lap keeps only:
  - its position (the last mark judged);
  - the restore-fence generation it began under, and an incarnation that a repeated clock
    cannot recreate (T2);
  - whether it is still clean: no block, no unreadable record, and no unsettled drop so far.
- **The window.** `W` is GC's `ORPHAN_WINDOW` (65,536, `gc.rs:120-135`), whose derivation
  already accepts one window beside a pass's class reads. Do may choose a smaller `W` and says
  why.
- **The bound Do states** (in `build-notes.md` and the docs):
  - **passes per clean lap:** ⌈L / (W − a)⌉ plus a constant, for a ledger of L marks and a marks
    added ahead of the position per pass (K3);
  - **reads per pass:** linear in the store's reference records plus W, plus a constant per drop
    (P3).

  Neither may multiply the namespace by the ledger.
- **The lap's end.** At the ledger's end, a clean lap certifies (*Completion*). Any other lap
  starts again from the head on the next pass. A lap need not revisit marks written behind its
  position. Every in-tree writer that writes a mark during a lap writes a fresh one: unlink,
  overwrite, the drain's re-stamp, the repoint pre-mark. Complete's supersede writes no mark; its
  obligation is a pending namer. GC writes no `reclaiming` mark while the gate is closed. The
  post-restore pass opens a new fence generation, which ends the lap.
- **Alternatives.** Do may choose another walk with the same two properties: no class read more
  than once per pass, and passes per lap bounded independently of the namespace's size. Do says
  why in `build-notes.md`.

**Reading order: source before destination**, within the pass:
1. staged records, by `StagedSet`'s rules: owned `sidx:` entries, then `part:` records, as
   `staged_fragments` does;
2. committed maps, each root resolved through the shared resolver,
   `metadata::resolve_chunk_map`;
3. pending `retire:bytes:` obligations, each resolved to the positions it names.

**Why this order.** It is GC's own rule and its protection (`gc.rs:434-442`, `:1522-1531`;
`0016:782-800`). Each move a reference makes runs along that order:
- a part commit moves it from `sidx:` to `part:`;
- publication moves it from staged to committed;
- a supersede or unlink moves it from committed to pending in one batch (`ops.rs:133-185`,
  `:253-298`; `complete.rs:1880`, `:1903-1915`).

Reading a destination before its source can miss a reference that moves in between, and see it
in neither class. That is how a stale mark on a now-committed fragment would pass as "named by
nothing" and be certified (R2). Each class is read whole before the next begins. Leave verdicts,
and so the marker, rest on that ordered reading. The exact-byte guard on drops (below) does not
protect a leave.

**Committed maps through the shared resolver.** Every committed root is resolved by
`resolve_chunk_map`, as `referenced_fragments` does. The resolver checks each `seg:` record
against the root's `SegmentRef` table and rejects an absent segment or a bounds mismatch
(`resolve.rs:341-381`). Any `ChunkMapError` makes that object unreadable: its positions are
unknown, the lap is not clean, and the object is named (K1). The walk never decodes `seg:`
records of a committed map on its own.

**Precedence.** When classes overlap, the verdict is the most conservative any of them gives:
**block > leave > drop**. A drop needs every class that names the position to allow it.

For each position it keeps only the evidence that decides the verdict. The rules:

- undecodable ⇒ leave (ADR-0045 decision 3);
- `reclaiming` ⇒ leave (no writer replaces one, `orphan.rs:41-55`):
  - **block** when the committed or staged class, or a whole-chunk namer, names the position;
  - otherwise not blocking: GC finishes it once the gate opens, one grace window after
    certification, and the drain then completes (J5, J5a);
- structured, with its own event's `retire:bytes:` obligation present ⇒ leave:
  - **block** when the committed class, the staged class, or another obligation also names the
    position (J6);
  - **its own obligation's staged records are not "the staged class"**. Exempt are exactly the
    records the mark's own payload owes: the residue through `{session}`, and part `n` through
    `{parts}` holding `n` or `all`, of the mark's own upload. Every other staged record, of the
    same upload or not, still blocks (J6a);
- any other mark (legacy, or structured with its obligation gone):
  - named by a committed map or a pending obligation through a trusted placement ⇒ **drop**;
  - named by any staged record, or by any whole-chunk namer (an untrusted placement) ⇒ **block**,
    whatever else also names it;
  - named by nothing ⇒ leave.

**An ended upload's part records are its teardown's namers, not the staged class** (plan review,
2026-12-09). A `part:` record that a present `retire:bytes:` obligation owes by its payload
(`{parts}` holding its number, or `all`, under its own upload's token) is judged as a namer of that
obligation, through the record's placement, and not as the staged class. This holds for every
mark except `reclaiming`, which still blocks under it (J5).
- **Why it is sound.**
  - Only a session's end installs such an obligation, in the batch that ends the session: the
    `{session, all}` of an Abort, the reaper or the restore fence (`session_teardown`,
    `retire.rs:1178-1190`), and a Complete's `{parts}` for the parts it left unnamed
    (`unnamed_parts`, `retire.rs:1271-1273`; `complete.rs:1192`). So the record is never
    published. A published part's record is owed by the records-mode `published_parts`
    (`retire.rs:1263-1265`); it stays in the staged class (J3b).
  - Its only remover is that obligation's marking drain. The drain marks every position the
    record names, re-stamping a legacy or other-event mark (`marks.rs:45-46`, arm (b)), in a
    commit **before** the one that deletes the record (`marks.rs:53-62`).
  - Until then GC's staged class holds the fragment, whatever its mark (`gc.rs:666-681`).
- **What it changes.** A legacy or other-event mark there falls under the pending-namer rule:
  **drop** through a trusted placement (J3d). An untrusted placement is still a whole-chunk namer
  (block, J4). The drop's guard pins the part record and the obligation, as it pins every record
  its verdict read.
- **Reading.** The record is read with the staged class (first) and classified once the
  obligation reading (third) has been taken, within P2's bounds. The obligation exists before its
  record goes and is deleted only after its last record, so a reading that misses it keeps the
  record staged (block): conservative.
- **J6/J6a keep their outcome.** For a structured mark of another event, such a record is
  "another obligation's" namer (block); for a mark of the record's own teardown event, it is the
  own obligation's exempt record.
- **Why here.** Under a refusal the marking drain is paused, so in the staged class such a record
  would hold every lap for as long as the refusal lasts (D4b).

**No re-stamping.** A re-stamped mark would be the stale mark with a fresher date. No identity it
could carry is sure to be the event that next unreferences the fragment (plan review,
2026-11-11).

**Every drop is conditional.** Its batch requires the mark's exact bytes, the lap record's exact
bytes, and the exact bytes of every record the verdict read: the inode, the root's `seg:` records
as resolved, the obligation. The inline `unlink` and supersede delete or replace the inode and
put their mark in one batch (`ops.rs:133-185`, `:253-298`). So a drop and an unreference cannot
both commit on the same reading (R1, R3).

**Expired leases** (re-plan 2026-12-04: declined, #1085). A dropped mark leaves its fragment
unmarked until the drain marks it. Under `ExpiredPendingPolicy::Reclaim`, GC's expired-lease arm
(`gc.rs:721-748`) reclaims an unmarked, unreferenced fragment whose chunk holds an expired
`pending:` entry.
- **Why decline here:**
  - That arm already reaches every unmarked fragment of a superseded generation on the base,
    because Complete's supersede writes no marks.
  - The `pending:` entry is chunk-wide, so a drop only puts one fragment where its siblings
    already are.
  - On the base the same fragment was reclaimed early through its stale stamp anyway.
  - `Reclaim` is opt-in (`--gc-expired-pending`); the deployed default is `Defer`
    (`custodian_role.rs:184-188`).
  - #1085 owns the rule that closes it: "a fragment an obligation owes and the drain has not
    marked yet is not reclaimed by the expired-lease arm".
- **What this child does:** put a `// deferred: #1085` marker at the drop, and one docs sentence
  under (e) of Production reach. Nothing in this child changes the arm.

**Completion.** The marker is written only by a lap that did all of the following:
- covered the whole ledger from its head;
- judged every mark against a complete reference set (no unreadable record; GC's own refusal is
  at `gc.rs:535-547`);
- blocked on nothing;
- saw every drop it attempted settle (committed, or re-read and found moot).

Anything else ends the lap with a typed outcome naming why, and a later lap starts again from the
head. A lap-state or marker write is conditional on the lap state and fence record it read, so a
concurrent pass or a restore landing in between makes it write nothing (K2, T2).

**The marker** names the restore-fence generation current when its lap began (`MPUFENCE_KEY`; an
absent record is a value too). It also records the instant its lap certified, which the gate's
delay reads.
- Its write requires the fence record's bytes. It is valid only while that generation is still
  current.
- Every post-restore pass opens a new generation first (`restore.rs:598-607`), so a marker an
  image brings back is invalid.
- Do may choose another mechanism with the same property, and says why in `build-notes.md`.

**Dispatch** (re-plan 2026-12-04: the cleanup; re-plan 2026-12-09: the records drain). On the
**reconstruction input** — which the deployed loop runs every interval, whatever the fleet's
state — two legs run **whatever `reap()` answered**. A refusal skips neither (today the `if
reap(...)` block at `reconciliation.rs:189` skips the whole retirement leg).

1. **The records drain** — the ledger walk's `retire:records:` steps: a publication's published
   parts' `part:`/`psum:` records (`{parts}`) and a rolled-back attempt's `seg:` records
   (`{seg}`).
   - **When the reaper runs** (`Reaped::Ran`), they run inside the whole retirement leg, exactly
     as on the base.
   - **When it refuses**, they run alone: no session leg, no `retire:bytes:` step. The step still
     answers `Blocked` for the refusal, and nothing the reaper would have fenced is touched.
   - **Bounds:** the ledger walk's own per-pass budgets (`retirement.rs:205-286`), and its lap
     property: every `retire:records:` obligation present for a whole lap of refused steps is
     visited once in that lap (`:42-45`). A refused step's walk never answers `Satisfied`: it
     drains only part of the ledger.
   - **Mechanism is Do's.** For example, the ledger walk run with a records-only flag under which
     `visit` passes a `retire:bytes:` obligation by unplanned (`:814-825`), sharing
     `LEDGER_CURSOR_KEY`. Do says in `build-notes.md` what it chose and why the walk position it
     keeps cannot starve either walk.
   - **Why that is sound** (the sign-off asked Plan to confirm the drain needs no profile-sized
     walk; it does not):
     - 0016 makes the custodian fail closed "before constructing the staged reference set"
       (`0016:2063-2072`, X99 `0016:2638`): the memory the profile sizes. A records step builds
       no reference set.
     - A records step is sized only by the store's batch limits (`plan` → `Budget::for_step`,
       `retirement.rs:930-976`, `:1004-1023`). `parts_step` derives its deletes from the
       obligation's part-number set without a read (`:1028-1058`); `seg_step` reads one
       batch-bounded page (`:1079-1151`). Neither reads `mpuctl` or a session record.
     - It writes no mark (`:9-13`, `:968`), and the records it deletes are ones "whose bytes
       something else still protects" (`:9-13`): the published root, or for `{seg}` the session's
       own `part:` records. No byte loses protection by it, under any profile.
     - What the profile does size stays behind the refusal: the reaper's fence
       (`MAX_INFLIGHT_PARTS` slot pins, `reaper.rs:16-24`), the session leg's terminal delete
       (`SLOT_PAGE`, `sessions.rs:186-189`) and its owned walk, and the marking drain's session
       walks.
2. **The cleanup**, after the retirement leg (or the records drain alone), so a record retired
   this step no longer blocks this step's lap.
   - **Why that is sound.** The cleanup writes no multipart record. It reads the staged class
     exactly as GC does, and GC reads it every pass without the reaper.
   - **Its outcome** joins the step's through `least_certified`, like every leg's. A blocked lap
     answers `Blocked`; a lap under way answers `Partial`. Once the marker is valid, the cleanup
     reads the marker and the fence record and answers `Satisfied`.

- **Faults.** A store fault in either leg never costs the step its reconstruction, its reaper or
  the other leg. Faults are joined the way `reconstruction_first` joins the retirement leg's
  (`reconciliation.rs:226-247`), and the step returns the first (D3).
- **Not on the no-fleet arm.** Neither runs differently on `:200-215` (the operator one-shot and
  the no-fleet loop). GC does not run there, so a marker written there would gate nothing, and
  no cleanup there can be held by an undrained record. That arm's behaviour under a refusal —
  nothing written — and the one-shot's exit status stay as on the base (D2).

**Docs currency** (`AGENTS.md:169-172`): `docs/design/architecture/06-runtime-view.md`, §6.7
item 2's paragraphs (`:78-98`) only. Add a paragraph rather than rewriting a long one, and correct
`:94` in place. Cover:
- the marker, and what it gates;
- that marked reclamation stops until the cleanup has completed, and for one grace window after;
- the lap's cost against store size (Production reach a), not "a few passes";
- that a restore stops marked reclamation again until the cleanup has walked the restored ledger;
- that the cleanup runs on every repair-loop pass with a fleet, whatever the reaper answered;
- that a mark, **fresh or stale**, on a position a staged record still names holds the marker
  until that record is retired, and that the records drain retiring a published upload's records
  runs on a fleet pass whatever the reaper answered;
- **`:94`'s refusal sentences**, which today say the terminal deletes and the obligation walk do
  not run under a refusal "so no upload's records change in that pass": on a fleet pass, the
  records-only obligations still drain; the one-shot is unchanged. Never write that a refusal
  "pauses multipart retirement and nothing else" (iteration 8's line, refuted);
- that an ended upload's leftover `part:` records, which its teardown marks before it deletes
  them, hold no lap, under a refusal or not (Design, *Precedence*);
- that the certification instant is read after the lap's last class reading (Design, *The
  clock*);
- the residual of Production reach (d) (restored or pre-0016 marks only), as Do confirmed it;
- the expired-lease caveat under `--gc-expired-pending`, naming #1085;
- that a canonical-but-wrong stored position is not detected (out of scope).

The same correction applies to the doc comments that say a refusal writes no multipart record
that step: `reaper.rs:16-24`, `reconciliation.rs:120-130` and `:249-263`. The retirement
module's *One leg* paragraph (`retirement.rs:22-30`) gains the records-only run.

## Alternatives considered

- **(b) Exempt part records a pending `retire:records:` obligation owes, when the committed map
  names the same position through the same placement** (the iteration-8 sign-off's option b).
  Rejected. It reopens the iteration-3 staged rule this design settled by blocking, and it does
  not fix the reported case: after the `unlink` or overwrite of a just-completed object the
  committed map no longer names the position (`ops.rs:151-154` deletes the inode), so the
  exemption's condition never holds and the leftover `part:` record still blocks.
- **Accept the ended-upload case as an exception to the refusal promise** (plan review,
  2026-12-09, offered with the safe exit). Rejected: under a sustained refusal one in-place
  repair that loses its adoption to a session end would hold the marker for good, which is the
  iteration-8 design bug by a rarer route. The safe exit (*Precedence*) costs one classification
  rule and no new read.
- **Run the marking drain for ended sessions under a refusal.** Rejected: the marking drain's
  session walks are what the profile sizes, which 0016 requires the custodian to refuse
  (`0016:2063-2072`).
- **Certify at the step's `now_millis`** (the brief before the plan review). Rejected: the
  deployed caller samples it before reconstruction, the reaper and the retirement leg run, so it
  can predate a supersede the lap observes (J5a step 7).
- **Accept the limit and document it.** Rejected: under a sustained refusal no marker is ever
  written and GC reclaims no marked fragment anywhere — the outcome the 2026-12-04 decision
  rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks
  included").
- **Run the whole retirement leg whatever the reaper answers.** Rejected: the session leg's
  terminal delete and the marking drain's session walks are what the profile sizes, and 0016
  requires the custodian to fail closed before building them (`0016:2063-2072`).
- **Iteration 2's walk: per-window class reads, resumable across passes under a 256-read budget.**
  Each 32-mark window re-read every class from its head, so a lap cost the ledger's size times the
  namespace's. The adversary measured 168 passes at 32k inodes, and no marker after 400 passes at
  131k while deletes grew the ledger. Rejected for one reading per pass.
- **One class reading per lap, carried across passes.** It reads less per pass, but needs a
  cross-pass checkpoint, and evidence for the whole ledger rather than one window. Rejected: GC
  already pays one class reading per pass, and the lap then takes ⌈L/W⌉ passes.
- **Keep the cleanup inside the retirement leg** (behind `reap()`). Rejected (human, 2026-12-04):
  a profile mismatch, an operator matter about multipart admission, would stop all marked GC.
- **Handle the expired-lease arm here.** Leaving the stale mark in place for a chunk with a
  `pending:` entry does not help: once the gate opens, GC judges that legacy mark by its old stamp
  (G2's bug). Blocking on such a chunk would hold the marker for as long as any lease stays
  unreleased under `Defer`, that is, for ever. Rejected; #1085 owns the arm (human, 2026-12-04).
- **Iteration 3's staged rules (of #1014)**: drop for an unpublished part; keep byte-identical for
  a published part awaiting its records drain. They needed the session phase, the `{parts}`
  ledger and rules for undecodable sessions, which is where most defects of rounds 1–3 sat.
  Rejected in favour of blocking.
- **Re-stamp a mark on a still-referenced fragment** (0016's "re-stamps or drops"). Rejected: no
  sure identity (plan review, 2026-11-11).
- **A marker valid for ever once written.** A restore brings back an old marker together with the
  stale marks 0016 says a restore produces (`0016:1251-1259`). Rejected.
- **Block a `reclaiming` mark under any obligation other than its own event's** (plan review,
  2026-12-03). It would fix J5a, but a restored, legacy-origin `reclaiming` mark under a
  generation obligation is in the same state, so the deadlock would come back. Rejected in favour
  of the gate's grace delay.
- **Reuse GC's committed reference set as built.** It reads `inode:` with one whole-prefix `scan`
  (`gc.rs:1241`) and fails past the scan cap; #1014's iteration-3 sign-off requires paging (P1).
  Rejected. The cleanup mirrors GC's pass *shape*, with paged reads.
- **Split this child** (gate apart from cleanup). Declined at the iteration-2 and iteration-8
  sign-offs (human): a gate-only child would stop marked GC on `main` with nothing to reopen it.

## Impact & compatibility

- On deploy, marked reclamation stops until the first cleanup certifies and one grace window has
  passed. It stops again after every restore, until the cleanup has re-walked the ledger and one
  more grace window has passed (Production reach a, b). Unmarked inputs (expired pending leases)
  are untouched.
- While a lap is under way, each repair-loop step spends about one more GC pass's reads. After
  certification, two keys per step.
- **Under a reaper refusal, a fleet step now drains `retire:records:` obligations** where the base
  drained nothing. It deletes only records whose bytes the published root (or the session's own
  `part:` records) still protect. The one-shot and the no-fleet loop are unchanged.
- Every existing GC test that relies on marked reclamation needs a valid marker first, with the
  clock one grace window past it (see Verification posture).
- The new records are under their own key prefix and are never read by the reference-set scans.

## Open questions

- None open for Plan. Do states, in `build-notes.md`: passes per lap, reads per pass, names per
  diagnostic, the window if smaller than GC's, the records-only walk's mechanism and position,
  and its confirmation of Production reach (d)'s narrowed residual.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

## Re-plan record

**Plan review of this re-plan** (antagonistic plan review, 2026-12-09; settled in the Plan
revision pass the same day). Two NEEDS-HUMAN findings, both verified on `be363db` and both taken:
- **The refusal promise had a current counterexample.** A staged in-place rebuild writes its
  pre-mark on the part's own position (`staged.rs:509-531`); if the session ends (Abort, or a
  Complete leaving the part unnamed) before the adoption, the pre-mark and the part record stay
  (`:628-632`), and only the marking drain, paused under a refusal, removes the record. Every lap
  blocked. **Settled with a safe exit**, not an exception: an ended upload's teardown-owed part
  record is its obligation's namer (Design, *Precedence*), with legs D4b and J3d. Production
  reach (d) is now settled in Plan; only a narrowed residual (restored or pre-0016 marks) is left
  for Do to confirm. The safe exit is Plan's pick; the human may instead accept the exception at
  sign-off (*Alternatives considered*).
- **The certification instant could predate a supersede the lap observed.** The step's
  `now_millis` is sampled before the step (`custodian.rs:534`), so GC could resume a
  `reclaiming` mark at `t0 + grace`, before the superseded reader's `t1 + grace`. **Settled:**
  the instant is read from the loop's clock after the lap's last class reading (Design, *The
  clock*), mirroring `retirement.rs:820-823`; J5a gains step 7. Iteration 8's code already did
  this; only the brief's text prescribed `now_millis`.

**Iteration-8 sign-off** (Eduard Ralph, 2026-12-08; settled in this Plan session, 2026-12-09).
"The rest of the patch is sound, but one design bug is still open: a reaper refusal stops all
marked GC." The cleanup ran whatever `reap()` answered, but the records drain that retires a
published upload's leftover `part:`/`psum:` records ran only inside `if reap(...)`. Under a
refusal, an unlink or overwrite of a just-completed object put a fresh mark under a leftover
`part:` record, J3b's "any staged namer blocks" blocked every lap, and no marker was ever written.
The sign-off asked Plan to pick (a) or (b), favouring (a).

- **Picked (a):** the records drain runs on the fleet arm whatever the reaper answers (Design,
  *Dispatch*). Plan confirmed it needs no profile-sized walk. J3b stays as settled.
- **(b) rejected**: it does not cover the unlink/overwrite case, and it reopens the iteration-3
  staged rule (*Alternatives considered*).
- **New leg D4**, the sign-off's own: refusing reaper, a production `complete_upload`, then a
  production `unlink` of that object and of an unrelated plain object; the marker is written and
  the fragments are reclaimed after grace. Plus an overwrite repeat, D2's no-fleet refusal case,
  and the session record held.
- **The docs line is corrected** (iteration 8's `06-runtime-view.md:92` said "a refused budget
  profile pauses multipart retirement and nothing else"), together with main's `:94` sentence and
  the doc comments that make the same claim.
- **Not a reason for this re-plan: size.** No split; the budget stays accepted.
- **Out of date, not requirements** (the sign-off's own list): child-2 (#1084) has landed
  (`a5f076a`); J5a, J3a/b/c and the retirement-drain prerequisite (#1013) are in place on `main`;
  C5 found no surviving mutant (its 5 timeouts are never-ending loops in `commit_drops` under
  loop-bound mutations).

**Iteration-2 sign-off** (Eduard Ralph, 2026-12-03; settled 2026-12-04). Five questions, each now
a requirement with a leg: lap cost (*The walk*, K3, P3); reaper coupling of the cleanup
(*Dispatch*, D1–D3); the expired-lease interaction (declined, #1085); segment extents (the shared
resolver, K1); split (declined).

**Iteration-1 sign-off** items stay as requirements: J6a's exact exemption, W1's damaged lap
state, R3, T2, and K1's `seg:` cases through the resolver.

**Iterations 3–7** (auto-iterate rounds) each added a leg, now in the criterion: P2's whole-state
bound (v3), T2's repeated clock and J6's staged-record case (v4), K2's early block and J4's obligation side (v5), K4's
exported counter (v6), J6a's other-upload case (v7). Iteration 8's patch has all of them.

The full previous attempts are preserved in `iteration-v1/` to `iteration-v8/` (patch.diff,
build-notes.md, SUMMARY.md, check-*). The previous brief is `iteration-v8/brief.md`.

## Iteration 9 — carry-forward (from the previous attempt)
- Sign-off rationale: Why rejected: after the cleanup certifies, the one-time proof is never re-checked, and a current writer — the staged in-place rebuild that loses its adoption — leaves a `replace:` pre-mark on a still-referenced position. A later Complete supersede then lets GC reclaim the superseded generation inside its reader grace (reproduced by the reviewer and the adversary on production paths; gating T4 batch review red). This breaks 0016 decision 4's premise that stale marks on referenced fragments come only from one-time populations. The fix is outside this brief's file set, so a rebuild under it cannot reach it. Do NOT switch to continuous post-certification sweeping: it only narrows the window and costs every pass for good. What to change next (Plan): 1. Amend proposal 0016 decision 4 (still draft): make the premise a normative writer rule — no writer leaves a mark on a position the placement still names; an in-place rebuild deletes the existing mark instead of writing one (as `crates/custodian/src/premark.rs` already does for committed repair). List the covered writers, state the proof is sound only while the rule holds, and add an X-row for this finding. Goes through the normal design-doc process, not this bundle. 2. New prerequisite slice: bring the staged in-place rebuild (`crates/custodian/src/reconstruction/staged.rs`) in line with the `premark.rs` no-mark rule, with a regression test: in-place write lands, adoption fails, no mark is left. 3. Re-plan 1083 on top of that prerequisite: add the reviewer's post-certification probe (certify, failed in-place adoption, publish, records drain, supersede, GC before drain — previous generation must survive its grace) as a required leg; drop the Open-upload Production reach (d) residual, since no current writer produces it; correct the docs/doc-comment claim that the pre-mark "goes once the upload is completed, aborted or reaped" (`06-runtime-view.md:94`, `orphan_identity.rs:106-111`); rebase legs J3a and D4b onto a planted stale mark (e.g. restored image) instead of the removed writer. Already fixed this round and should not be reopened: records drain under reaper refusal (D4), ended-upload part reclassification (D4b/J3d), certification instant read after the lap's last reading (J5a).
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Why rejected: after the cleanup certifies, the one-time proof is never re-checked, and a current writer — the staged in-place rebuild that loses its adoption — leaves a `replace:` pre-mark on a still-referenced position. A later Complete supersede then lets GC reclaim the superseded generation inside its reader grace (reproduced by the reviewer and the adversary on production paths; gating T4 batch review red). This breaks 0016 decision 4's premise that stale marks on referenced fragments come only from one-time populations. The fix is outside this brief's file set, so a rebuild under it cannot reach it. Do NOT switch to continuous post-certification sweeping: it only narrows the window and costs every pass for good.
  What to change next (Plan):
  1. Amend proposal 0016 decision 4 (still draft): make the premise a normative writer rule — no writer leaves a mark on a position the placement still names; an in-place rebuild deletes the existing mark instead of writing one (as `crates/custodian/src/premark.rs` already does for committed repair). List the covered writers, state the proof is sound only while the rule holds, and add an X-row for this finding. Goes through the normal design-doc process, not this bundle.
  2. New prerequisite slice: bring the staged in-place rebuild (`crates/custodian/src/reconstruction/staged.rs`) in line with the `premark.rs` no-mark rule, with a regression test: in-place write lands, adoption fails, no mark is left.
  3. Re-plan 1083 on top of that prerequisite: add the reviewer's post-certification probe (certify, failed in-place adoption, publish, records drain, supersede, GC before drain — previous generation must survive its grace) as a required leg; drop the Open-upload Production reach (d) residual, since no current writer produces it; correct the docs/doc-comment claim that the pre-mark "goes once the upload is completed, aborted or reaped" (`06-runtime-view.md:94`, `orphan_identity.rs:106-111`); rebase legs J3a and D4b onto a planted stale mark (e.g. restored image) instead of the removed writer.
  Already fixed this round and should not be reopened: records drain under reaper refusal (D4), ended-upload part reclassification (D4b/J3d), certification instant read after the lap's last reading (J5a).
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 309 mutants tested in 71m: 264 caught, 38 unviable, 7 timeouts
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- Full previous attempt preserved in `iteration-v9/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
