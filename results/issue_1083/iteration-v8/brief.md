# Design proposal — issue 1083 / orphan-identity-cleanup-gate

> Child 1 of 3 of #1014's split (#1014 is #659's child-3, slice 6 of #636). Do reads ONLY this
> file. Keep the `- **Label:** value` lines. The design is normative in proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`. Before writing code, read
> **decision 4**'s keyed protection and its migration gate (`0016:1228-1282`) and X111
> (`0016:2650`).
>
> **Citations are verified on `739c67f`** (2026-12-04): the tip of
> `pdca-integration/main-rb6a656e6a329`, which is `origin/main` @ `48057b1` plus #1019's fold
> (draft PR #1138). This bundle builds on that line (`Depends on: 1019`). #1019 moved anchors in
> `reconciliation.rs`, `retirement.rs`, `multipart.rs` and `cli.rs`; every other cited file is
> byte-identical to `48057b1`. Re-locate every anchor on the base this bundle is given.
>
> **This is the second re-plan of #1083** (fifth design round counting #1014's three). Iteration 2
> (2026-12-04) passed `cargo xtask ci` and the per-fix red→green, but its sign-off returned it to
> Plan with five design questions. They are settled below (*Re-plan record*). The largest change
> is the **walk**: one reading of every reference class per pass, judged against a large window of
> marks, with no class reading carried across passes. Do not port `iteration-v2/`'s walk or its
> lap checkpoint; build to this brief.

- **Slug:** orphan-identity-cleanup-gate
- **Track:** alpha
- **Kind:** enhancement (design proposal 0016, decision 4)
- **Size budget:** accepted — one outcome that can't ship in parts: a gate without the cleanup stops marked GC on main for good, and a cleanup without the gate protects nothing (declined at the iteration-2 sign-off; sizing.json finds no seam). The estimate sits exactly at the limit only after the x2 calibration; the sizer's own estimate is 75 KB.
- **Goal:** GC stops trusting a fragment's `orphan:` mark to name the event that last
  unreferenced it until a one-time cleanup has proved that every mark does, and records that
  proof durably. The cleanup finishes in a number of passes bounded by the ledger's size, not
  the namespace's, and no unrelated refusal stops it.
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
    (`crates/core/src/multipart/complete.rs:1904-1912`, called at `:1821`). That unreference
    writes no marks itself. Take a fragment of that prior that carries a stale mark (from a
    restored image, an older custodian, or a move). GC reclaims it on the stale stamp before the
    drain marks it, inside the grace a reader of the prior generation relies on.
- **Success criterion:** A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
  - **Setup.** The store is `RedbMetadataStore::in_memory()` (`crates/metadata-redb/src/lib.rs:159`),
    with `.with_scan_cap(n)` (`:173`) where a leg says so, beside a placement-aware chunk-store
    double.
  - **Every pass goes through `reconcile_step`**, with the contexts the deployed loop passes: the
    reconstruction context at `crates/server/src/custodian.rs:790` and the GC context at `:915`,
    both through `reconcile_pass` `:400`.
  - **Objects are made by production functions.** They are written, superseded and published by
    `wyrd_core::write::commit_overwrite` (`crates/core/src/write.rs:323`),
    `wyrd_core::metadata::unlink` (`crates/core/src/metadata.rs:2143`) and the production
    multipart Complete, `complete_upload` (`crates/core/src/multipart/complete.rs:1516`).
    Restores go through `reconcile_after_restore` (`crates/custodian/src/restore.rs:598`).
  - **"Stale mark"** means a legacy mark stamped long before the test's clock, planted the way a
    restored image or an older custodian leaves one.
  - **"Before the drain"** means GC-only passes (no reconstruction context, so no drain and no
    cleanup) with the clock past the stale stamp's grace.
  - **"Full pass"** means one step with the reconstruction context (cleanup, reaper, drain) and
    one with the GC context, as the deployed loop runs them.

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

  **(D) Dispatch** (re-plan, 2026-12-04: the cleanup no longer depends on the reaper).
  - (D1) **A reaper refusal does not stop the cleanup.** The store's `mpuctl` record
    (`crates/core/src/multipart.rs:1304`) names a profile other than the reaper's, so every step's
    reaper answers `Reaped::Refused` and the retirement leg does not run
    (`crates/custodian/src/reconciliation.rs:189`, `:279-282`).
    - Full passes still write the marker.
    - Then a production `unlink` marks an object's fragments, and GC reclaims them once their
      grace and the marker's grace delay have both passed.
    - Red on the base (no cleanup at all) and under iteration 2's dispatch (the cleanup inside
      the retirement leg): no marker is ever written.
  - (D2) **The no-fleet step runs no cleanup.** A step with the reaper and no reconstruction
    context (the arm at `reconciliation.rs:200-215`, which the operator one-shot and the
    no-fleet loop run, `crates/server/src/custodian.rs:751-768`) writes no record of this child
    and answers as on the base. GC does not run without a fleet either.
  - (D3) **A cleanup fault costs the step nothing else.** A store fault injected on the cleanup's
    own record read (through the test's store wrapper) leaves that step's reconstruction,
    reaper and retirement work done. The step returns the error, and the next step's cleanup
    resumes from what was last stored.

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
      never a drop.
    - (J3c) The same object after the records drain has retired those records
      (`parts_step`, `crates/custodian/src/retirement.rs:942-974`; `member_keys` `:976-981`). It deletes
      `part:`/`psum:` keys only, so the published inode still names the position. Committed alone
      through a trusted placement means the stale mark is **dropped** (J1's rule), and the lap can
      write the marker.
    - At no step is a fragment reclaimed before the grace of the evidence it then has.
    - "Named by nothing ⇒ leave" is J8's verdict, not this sequence's.
  - (J4) A placement the walk cannot trust names the chunk whole: a committed map with a
    wrong-length placement, or an undecodable `sidx:` entry. The result is blocked, never dropped.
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
         (`complete.rs:1821`, `:1904-1912`).
      4. Full passes run until the marker is written at instant `C`, and `C` is after the
         supersede.
      5. Every GC pass with the clock before `C + grace` leaves the fragment. A pass at or after
         `C + grace` finishes it. The drain then completes and the obligation goes.
      6. Assert the fragment is never reclaimed before `supersede + grace`.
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
      names it, or **another** obligation names it. Those are three cases, and each is then run
      through a Complete supersede and GC before the drain, to show no reclaim.
    - (J6a) **The own-obligation exemption is exact** (iteration-1 sign-off). A session-scoped
      obligation names positions through that session's staged records. Only the staged records
      its own payload owes are exempt (Design, *Precedence*):
      - the residue through `{session}`;
      - part `n` through `{parts}` holding `n`, or through `all`.
      A staged record of the **same** upload that the payload does not owe still blocks. Case: a
      `{parts: {1}}` obligation's mark on a position part 2's record also names. The lap blocks,
      writes no marker, and GC before the drain reclaims nothing.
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
      cleanup's own lap-record read.) Then, at the
      first page read of **each** reference class's key prefix in turn (`sidx:`/`part:`,
      `inode:`, `retire:bytes:`; one run per class), it runs:
      1. the production Complete that publishes the part;
      2. the records drain's deletes of that part's `part:`/`psum:` keys (the drain itself, or its
         exact deletes, `parts_step`, `retirement.rs:942-974`);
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
      `crates/core/src/metadata.rs:3172-3179`);
    - a segmented map with a `seg:` index gap (`SegmentAbsent`, `:3164-3171`);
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
    second pass ran between its read of the lap state and its commit) writes nothing.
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
    named (unit test).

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

  **(P) Bounded reads.**
  - (P1) The lap completes on a store whose `inode:` count, staged-record count and `retire:` count
    each exceed the backend's scan cap (`with_scan_cap`).
  - (P2) Many obligations naming one marked position: the evidence the pass keeps for that
    position does not grow with their number (assert through a test-visible count or a unit test).
  - (P3) **One reading per class per pass.** A counting store wrapper counts the **cleanup's own**
    reads in one pass. In a step, the reconstruction leg, the reaper and the drain read some of the
    same prefixes. So count either through an inline unit test that drives the cleanup's pass
    function over the counting store, or in a step whose other legs' reads the wrapper tells apart.
    Do says which in `build-notes.md`.
    - No key under a reference-class prefix (`sidx:`, `part:`, `inode:`, `seg:`, `retire:bytes:`)
      is handed out more than once in the pass. The shared resolver's own re-read of a root is the
      exception, and only as it documents it (`metadata.rs:3180-3190`).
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
    written for the old generation (iteration-1 sign-off).
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian`, over the
  in-memory redb store. The custodian crate already has `wyrd-metadata-redb` as a dev-dependency
  (`crates/custodian/Cargo.toml:65`), so no `Cargo.toml` change is needed for the test.
  - **(G1) and (G2) are red on the base** through existing APIs only: GC reclaims the
    stale-marked fragment (`gc.rs:702`, `:768-774`). Iteration 2's frozen C4-verify log shows
    exactly that panic on this base (`iteration-v2/gate-logs/C4-verify.log`).
  - So the test file earns a real C4-verify red, provided it compiles against the base (see
    Verification posture).
  - Every other leg is red on the mutation named for it in Verification posture.
  - **(D1) and (K3) are the reds the iteration-2 design fails**: D1 under the reaper-coupled
    dispatch, K3 under a per-window re-read of the classes. They are the regressions this re-plan
    exists to prevent.
  - The gate's dry run: `engine/scripts/run-verify.sh --classify` on this child's expected file
    set (`orphan_identity.rs` and the test added; `gc.rs`, `reconciliation.rs`, `lib.rs`, existing
    custodian and server tests, `06-runtime-view.md` modified) returns
    `ADDED_TEST crates/custodian/tests/orphan_identity_cleanup.rs`. The RED leg reverts every
    modified file and keeps the added test. C4-verify is advisory in `pdca.toml`; `C4-ci` and
    `T4-batch-review` gate.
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
    and that nothing outside the cleanup's own inputs (a reaper refusal) can hold. A block names a
    record for a human; it is the only exit that needs one.
  - **Sources:** the maintainer's rule of 2026-07-25 (C-1); 0016's refutation standard
    (`0016:2530-2535`, outcome (b), "a state nothing can exit"); decision 4 (`0016:1228-1282`) and
    X111 (`0016:2650`); and `crates/core/src/metadata.rs:154-169` (no writer replaces a
    `reclaiming` mark).
  - **SELF-TEST:** the invariant binds GC's judgement, the cleanup, the deployed dispatch and the
    restore pass. No single module can satisfy it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1019
- **Conflicts with:** 1098
- **Ordering note:** **Intake cap:** no override needed this time.
  `scripts/plan-cap --track alpha --need 1` read `planned 5/6 (cap, track alpha) — room for 1,
  need 1: Plan intake open` (2026-12-04). This re-brief takes alpha to 6/6. The batch's earlier
  override (Eduard Ralph, 2026-12-03, "ignore the cap", for 1083, 1098 and 1019) is unchanged.

  **Scheduling.** The order is unchanged from the plan review: 1019, then 1083, then 1098.
  - **`Depends on: 1019`** (was `Conflicts with: 1019`). This brief is written against #1019's
    fold, and the cleanup's new dispatch sits in the code #1019 rewrote: both arms of
    `reconcile_step`'s retirement dispatch, `crates/custodian/src/reconciliation.rs:168-215`.
    Iteration 2 was already built on that fold (`stack-base` =
    `pdca-integration/main-rb6a656e6a329`). The plain `Depends on` keeps it there. In a run that
    does not carry #1019's line, the bundle is held until #1138 merges, rather than built on a
    `main` that lacks it (`flow.py` clears a stale `stack-base` in a run that does not integrate
    the target).
  - **`Conflicts with: 1098`.** Both edit `crates/custodian/src/gc.rs` (this child: GC's judgement
    and gate; 1098: `G_ORPHAN`'s definition) and `crates/custodian/tests/gc.rs`. 1098 builds last
    and reads this child's marker and grace delay. Neither changed in this re-plan.
  - **Downstream, out of batch:** #1085 (child-3) gates unlink/supersede routing on this child's
    marker, and owns the expired-lease arm (*Re-plan record*, item 3).
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:**
  - a one-time cleanup of stale `orphan:` marks, with the walk and per-mark rules in Design;
  - its durable completion marker, and the marker's validity (completion, restore);
  - GC's conservative behaviour until a valid marker is observed;
  - the deployed dispatch of the cleanup: its own leg of `reconcile_step` on the reconstruction
    input, independent of the reaper's verdict;
  - the docs: `docs/design/architecture/06-runtime-view.md`, the GC paragraphs (`:78-90`) only.

  Out of scope:
  - any change to `unlink`, supersede or Complete's routing (child-3, #1085); repair and
    evacuation destination marks (child-2, merged);
  - **the expired-lease arm** (`gc.rs:721-748`). It is declined here, with a reference to #1085,
    whose *Expired leases* rule is "a fragment an obligation owes and the drain has not marked yet
    is not reclaimed by the expired-lease arm". See Design, *Expired leases*. The drop site carries
    a `// deferred: #1085` marker.
  - the reaper, its profile check and the operator one-shot's behaviour (unchanged; D2);
  - GC cancelling a `reclaiming` mark under a live reference. That would be a GC protocol change;
    such a mark blocks the marker and is named for a human (J5);
  - a canonical-but-wrong stored position (a valid key past real marks). Grammar cannot detect
    it. Say so in the docs; do not build integrity for it;
  - the fragment-less sweep (`gc.rs:903-960`, its keyed lookup at `:934`). It deletes marks with
    no fragment beneath them, never bytes, so it reclaims nothing early and is not gated here;
  - making GC's own `inode:` read page-wise (`gc.rs:1241`);
  - seeded DST (#660); any edit to proposal 0016 or an ADR; `Cargo.lock` and `deny*.toml`.
- **Repro instruction:** on `739c67f` (or `origin/main` @ `48057b1`; the cited files are the same):
  1. Commit a flat RS(2,1) object with `write::commit_overwrite`.
  2. Put the legacy value `1000` at `orphan_key(d, frag)` for one of its fragments.
  3. Supersede the object with the production multipart Complete.
  4. Run `reconcile_step` with only a GC context, and the clock past `1000 + grace`.

  GC reclaims that fragment, because its mark is legacy and so `retirement_draining` answers
  false (`gc.rs:768-771`). Meanwhile the `retire:bytes:g:<inode>:<version>` obligation that owes
  it a fresh mark is still pending.
- **External dependencies:** `typos`, `docs-renderer`, `cmake (tikv-client build dep)`
  - The criterion needs only the base toolchain.
  - `typos` and `docs-renderer` cover the docs edit inside `cargo xtask ci`.
  - `cmake` is needed by the gating `host-tikv` host_ci row, which compiles the tikv tree on
    every Check and publish (iteration 2's "T4 tikv feature compiles" row passed on this host).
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
  - **Demonstrated reds** (required; one mutation each, recorded in `build-notes.md`):
    - the gate read as open with no marker → (G1);
    - the cleanup dispatched only when `reap()` answers true → (D1);
    - the cleanup run on the no-fleet arm → (D2);
    - a staged-named stale mark dropped → (J3);
    - a whole-chunk namer allowed to drop → (J4);
    - a `reclaiming` mark under a committed reference not blocking → (J5);
    - the gate opened on the marker alone, without its grace window → (J5a);
    - the "another obligation" block removed → (J6);
    - the own-obligation exemption widened to every staged record of the same upload → (J6a);
    - a drop without the judged records' bytes → (R1)/(R3);
    - the committed maps read before the staged class → (R2);
    - the marker written at the end of a lap that met an unreadable record → (K1);
    - the committed maps read without the shared resolver's extents check → (K1, bounds case);
    - each window re-reading the classes (one class reading per window rather than per pass)
      → (K3)/(P3);
    - any `orphan:`-prefixed position accepted → (W1);
    - the resume position not advancing past a malformed key → (W2);
    - the marker read without its generation → (T1);
    - the marker commit not pinned to the fence record's bytes → (T2);
    - a committed drop allowed over a staged namer → (J3b).
  - **Existing GC tests.** The closed gate changes what GC does on a store with marks and no
    marker. Every existing test that expects a marked fragment reclaimed after grace
    (`crates/custodian/tests/gc.rs` and its peers, `crates/server/tests/custodian_gc.rs`, the DST
    rows) must stay green. Make it so by getting a valid marker first and advancing the clock one
    grace window past its certification, as (G3) does. Never weaken the gate for them. Name each
    test touched in `build-notes.md`. (Iteration 2 touched 20 such files: see
    `iteration-v2/patch.diff`. That list is a map of what the gate breaks; do not copy its marker
    spelling unless this build's marker is the same.)
  - **T4 findings this brief declines.** A batch-review finding about the expired-lease arm (a
    drop leaving a fragment the lease arm can reach) is recorded-rejected in
    `$PDCA_BUNDLE/review-rejected.md`, citing this brief's Scope and #1085. Seeded DST stays
    declined with #660, as iteration 2 recorded.
- **Production reach:** the live path traverses all of it at Check (`reconcile_step` as deployed).
  - (a) **On deploy, marked reclamation stops until the cleanup certifies, and for one grace
    window after.** It is stopped, not delayed per mark. The docs say so plainly, and state the
    cost in terms of store size, never "a few passes":
    - A lap that meets no block certifies within ⌈L / (W − a)⌉ passes plus Do's stated constant.
      L is the ledger's marks, W the window (65,536 if GC's), and a the marks added ahead of the
      position per pass. The iteration-2 adversary's 131,072-inode store with a 36,900-mark
      ledger is one window; iteration 2 had not certified after 400 passes there.
    - While a lap is under way, each repair-loop step reads every reference class once more:
      about one GC pass's reads, linear in the store's reference records. Once the marker is
      valid, the cleanup reads only the marker and the fence record.
  - (b) **After a restore**, marked reclamation stops again until the cleanup has walked the
    restored ledger and one grace window has passed. This relies on the post-restore pass
    running, as the runbook requires (`crates/server/src/cli.rs:499-502`: run
    `--reconcile-after-restore` after restoring metadata, with the writers stopped).
  - (c) **What keeps the marker unwritten.** Each of these is named on the audit seam:
    - a `reclaiming` mark under a live reference;
    - a staged-named stale mark;
    - an unreadable reference record.

    A repair's mark on the position it moved a published fragment from, while a leftover `part:`
    record still names that position, is such a staged block. It clears without a human once the
    records drain retires the part records. Iteration 2's builder met it in
    `staged_protection.rs` and `staged_repair.rs`.
  - (d) **The reaper's refusal no longer touches it** (D1). A profile mismatch pauses multipart
    retirement as on the base, and nothing else.
  - (e) **Under `--gc-expired-pending`** (opt-in; the deployed default is `Defer`,
    `cli.rs:1125-1129`), a dropped mark leaves its fragment where its unmarked siblings already
    are. The docs name this and #1085 (Design, *Expired leases*).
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
      way: `wyrd_core::metadata::resolve_chunk_map` (`crates/core/src/metadata.rs:3246`), whose
      segment checks (`:3150-3191`) the walk must not re-implement.
    - The staged `StagedSet` (`gc.rs:1373-1398`), built by `staged_fragments` (`:1548`).
    - Apply their rules (trusted vs untrusted placement, whole-chunk holds, unreadable records).
  - **GC's own refusal to certify on an unreadable record:** `gc.rs:535-547`.
  - **Peer for the walk's position:** GC's ledger cursor rule, `is_resumable_cursor`
    (`gc.rs:2047-2049`) with `ORPHAN_KEY_MAX_LEN` (`:2041`). Its rule is too weak for this walk
    (W1).
  - **Marks:** `orphan_key` (`crates/core/src/metadata.rs:73`); the three shapes and the
    `reclaiming` rule (`:128-169`, table `:137-141`); `encode_orphan_mark` `:285`;
    `decode_orphan_mark` `:305`.
  - **Obligations:** `retire_key` (`crates/core/src/multipart.rs:1652`); the payload table
    (`:4250-4261`); `RetiredMap` (`:3827`).
  - **The unreference batches the drop must not race:** inline `unlink`
    (`crates/core/src/metadata.rs:2143-2195`) and supersede (`:2263-2308`), each deleting or
    replacing the inode and putting its mark in one batch.
  - **Dispatch:** `reconcile_step` (`crates/custodian/src/reconciliation.rs:140-224`).
    - The reconstruction arm: `:168-199`. Its retirement leg runs only `if reap(...)`, at `:189`.
    - The no-fleet arm: `:200-215`.
    - `reap` and its refusal: `:249-284`, refusal at `:279-282`.
    - How a fault there is joined without costing reconstruction: `reconstruction_first`,
      `:226-247`.
    - Why the reaper gates the retirement leg: `crates/custodian/src/reaper.rs:16-24`. The
      cleanup writes no multipart record, and reads the staged class as GC does without the
      reaper.
  - **The clock:** the deployed loop's one `LoopClock` feeds both the steps' `now_millis` and
    `ReconstructionContext::clock` (`crates/server/src/custodian.rs:135-141`, `:718-723`).
  - **Restore:** `MPUFENCE_KEY` (`crates/core/src/multipart.rs:1313`). The post-restore pass opens a
    new fence generation as its first write (`crates/custodian/src/restore.rs:598-607`;
    `open_generation` `:918-934`).
  - **Expired leases, for the docs line and the `deferred: #1085` marker:**
    - `ExpiredPendingPolicy` (`gc.rs:356-384`);
    - the deployed choice (`crates/server/src/cli.rs:1125-1129`; `custodian.rs:915-922`);
    - #1085's *Expired leases* rule.
  - **New records.** The marker, the walk position and any lap-state record are new.
    - State each one's key shape, writer, deleter and which scans see it.
    - A record under a new disjoint prefix must be invisible to the custodian's reference-set
      scans (`inode:`, `pending:`, `orphan:`; ADR-0046 `:58-62`).
    - Follow the precedent of the reaper's position record, `REAPER_CURSOR_KEY`
      (`crates/custodian/src/reaper.rs:234`).
- **Prior-art check (triage cycles):** searched by path on `739c67f`, and in open and closed PRs.
  - **Merged history:** no cleanup, marker or gate exists. `git grep -i 'orphan.identity'` under
    `crates/` finds nothing on `739c67f`. GC's keyed lookup came with #662; its reclaim intent
    with #812; its fragment-less sweep with #821/#823. `gc.rs` is unchanged from `48057b1`.
  - **Open PRs:** only #1138 (#1019, draft), which this bundle depends on.
  - **Closed or rejected:**
    - **#1083's two unpublished attempts** (2026-12-04, `results/issue_1083/iteration-v1`, `-v2`).
      - v1: same-upload exemption too broad; lap checkpoint decode accepted impossible states;
        surviving mutants. Its fixes are J6a, W1, R3, T2 and K1's segment cases.
      - v2: lap cost of ledger × namespace, reaper coupling, an expired-lease interaction, no
        segment extents check. Settled in the *Re-plan record*.
    - #1014's three unpublished attempts (2026-11-10..18, `results/issue_1014/iteration-v1..v3`);
    - #636's single-slice attempt;
    - #637's first attempt, which dropped a lapsed legacy mark whenever any `part:` record named
      the fragment.
  - The new test file does not exist.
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
for good". Iteration 2 showed both on probes (*Re-plan record*).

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
  that supersede happened before the lap certified. Opening the gate one grace window after
  certification therefore covers it.
- **Why not distinguish the cases instead.** The delay keeps convergence for a restored,
  legacy-origin `reclaiming` mark under a generation obligation. That state's data is identical
  to J5a's; only its history differs, and no record keeps the history.
- **What it costs.** One more grace window of held marks after each certification.
- **Scope of the change.** This is a property of the gate this child adds. GC's resume arm
  (`gc.rs:685-691`) is unchanged, and so is the drain's arm (0)
  (`crates/custodian/src/retirement/marks.rs:34-44`).
- **The clock.** The certification instant is the certifying step's `now_millis`. That is the
  loop's one clock (ADR-0009), the one GC's passes read (`custodian.rs:135-141`, `:718-723`).
- **Alternatives.** Do may choose another mechanism with the same property: no GC pass reclaims
  a marked fragment with the clock before *that lap's certification + grace*. Do says why in
  `build-notes.md`.

**The walk** (re-plan, 2026-12-04: settles the lap cost). A lap walks the `orphan:` ledger from
its head to its end in **windows**. A window is up to `W` marks, read in pages from the stored
position. Each pass judges **one window** against **one reading of every reference class taken
in that same pass**.
- **One reading per class per pass.** After reading its window, the pass reads each class once,
  whole, in pages (`scan_page`, never a whole-prefix `scan`), in the order below. As it reads, it
  keeps only the evidence for the window's positions (memory O(W), as GC's window is).
- **Nothing of a class reading crosses a pass.** Between passes the lap keeps only:
  - its position (the last mark judged);
  - the restore-fence generation it began under;
  - whether it is still clean: no block, no unreadable record, and no unsettled drop so far.

  Iteration 2's resumable class phases, page cursors and segment walks have no successor here.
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
- a supersede or unlink moves it from committed to pending in one batch (`metadata.rs:2143-2195`,
  `:2263-2308`; `complete.rs:1821`).

Reading a destination before its source can miss a reference that moves in between, and see it
in neither class. That is how a stale mark on a now-committed fragment would pass as "named by
nothing" and be certified (R2). Each class is read whole before the next begins. Leave verdicts,
and so the marker, rest on that ordered reading. The exact-byte guard on drops (below) does not
protect a leave.

**Committed maps through the shared resolver** (re-plan: settles the segment extents defect).
Every committed root is resolved by `resolve_chunk_map`, as `referenced_fragments` does. The
resolver checks each `seg:` record against the root's `SegmentRef` table and rejects an absent
segment or a bounds mismatch (`metadata.rs:3150-3191`). Any `ChunkMapError` makes that object
unreadable: its positions are unknown, the lap is not clean, and the object is named (K1). The
walk never decodes `seg:` records of a committed map on its own.

**Precedence.** When classes overlap, the verdict is the most conservative any of them gives:
**block > leave > drop**. A drop needs every class that names the position to allow it.

For each position it keeps only the evidence that decides the verdict. The rules:

- undecodable ⇒ leave (ADR-0045 decision 3);
- `reclaiming` ⇒ leave (no writer replaces one, `metadata.rs:154-169`):
  - **block** when the committed or staged class, or a whole-chunk namer, names the position;
  - otherwise not blocking: GC finishes it once the gate opens, one grace window after
    certification, and the drain then completes (J5, J5a);
- structured, with its own event's `retire:bytes:` obligation present ⇒ leave:
  - **block** when the committed class, the staged class, or another obligation also names the
    position (J6);
  - **its own obligation's staged records are not "the staged class"**. Exempt are exactly the
    records the mark's own payload owes: the residue through `{session}`, and part `n` through
    `{parts}` holding `n` or `all`. Every other staged record, of the same upload or not, still
    blocks (J6a);
- any other mark (legacy, or structured with its obligation gone):
  - named by a committed map or a pending obligation through a trusted placement ⇒ **drop**;
  - named by any staged record, or by any whole-chunk namer (an untrusted placement) ⇒ **block**,
    whatever else also names it;
  - named by nothing ⇒ leave.

**No re-stamping.** A re-stamped mark would be the stale mark with a fresher date. No identity it
could carry is sure to be the event that next unreferences the fragment (plan review,
2026-11-11).

**Every drop is conditional.** Its batch requires the mark's exact bytes and the exact bytes of
every record the verdict read: the inode, the root's `seg:` records as resolved, the obligation.
The inline `unlink` and supersede delete or replace the inode and put their mark in one batch
(`crates/core/src/metadata.rs:2143-2195`, `:2263-2308`). So a drop and an unreference cannot both
commit on the same reading (R1, R3).

**Expired leases** (re-plan: declined, #1085). A dropped mark leaves its fragment unmarked until
the drain marks it. Under `ExpiredPendingPolicy::Reclaim`, GC's expired-lease arm (`gc.rs:721-748`)
reclaims an unmarked, unreferenced fragment whose chunk holds an expired `pending:` entry.
- **Why decline here:**
  - That arm already reaches every unmarked fragment of a superseded generation on the base,
    because Complete's supersede writes no marks.
  - The `pending:` entry is chunk-wide, so a drop only puts one fragment where its siblings
    already are.
  - On the base the same fragment was reclaimed early through its stale stamp anyway.
  - `Reclaim` is opt-in (`--gc-expired-pending`); the deployed default is `Defer`
    (`cli.rs:1125-1129`).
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

**Dispatch** (re-plan, 2026-12-04: settles the reaper coupling). The cleanup is its own leg of
`reconcile_step`, on the **reconstruction input**: the deployed loop runs that input every
interval, whatever the fleet's state.
- It runs whatever `reap()` answered. It is not inside the `if reap(...)` block
  (`reconciliation.rs:189`).
- **Why that is sound.** The reaper's profile check gates the retirement leg because that leg
  writes multipart records sized by the profile (`reaper.rs:16-24`). The cleanup writes no
  multipart record. It reads the staged class exactly as GC does, and GC reads it every pass
  without the reaper.
- **Faults.** A store fault in the cleanup never costs the step its reconstruction, reaper or
  retirement work. It is joined the way `reconstruction_first` joins the retirement leg's
  (`reconciliation.rs:226-247`), and the step returns it (D3).
- **Not on the no-fleet arm.** The cleanup does not run on `:200-215` (the operator one-shot and
  the no-fleet loop). GC does not run there either, so a marker written there would gate
  nothing. That arm's behaviour and the one-shot's exit status stay as on the base (D2).
- **Its outcome** joins the step's through `least_certified`, like every leg's. A blocked lap
  answers `Blocked`; a lap under way answers `Partial`. Once the marker is valid, the cleanup
  reads the marker and the fence record and answers `Satisfied`.

**Docs currency** (`AGENTS.md:169-172`): `docs/design/architecture/06-runtime-view.md`, the GC
paragraphs (`:78-90`) only. Add a paragraph rather than rewriting a long one. Cover:
- the marker, and what it gates;
- that marked reclamation stops until the cleanup has completed, and for one grace window after;
- the lap's cost against store size (Production reach a), not "a few passes";
- that a restore stops marked reclamation again until the cleanup has walked the restored ledger;
- that the cleanup runs on every repair-loop pass with a fleet, whatever the reaper answered;
- the expired-lease caveat under `--gc-expired-pending`, naming #1085;
- that a canonical-but-wrong stored position is not detected (out of scope).

## Alternatives considered

- **Iteration 2's walk: per-window class reads, resumable across passes under a 256-read budget.**
  Each 32-mark window re-read every class from its head, so a lap cost the ledger's size times the
  namespace's. The adversary measured 168 passes at 32k inodes, and no marker after 400 passes at
  131k while deletes grew the ledger. Its cross-pass checkpoint (class phases, page cursors, a
  hand-written segment walk) was also where iterations 1 and 2 found their decode, resume and
  extents defects. Rejected for one reading per pass.
- **One class reading per lap, carried across passes.** It reads less per pass, but needs the same
  cross-pass checkpoint, and evidence for the whole ledger rather than one window. Rejected: GC
  already pays one class reading per pass, and the lap then takes ⌈L/W⌉ passes.
- **Keep the cleanup inside the retirement leg** (behind `reap()`). Then a profile mismatch, an
  operator matter about multipart admission, stops all marked GC, plain unlink and overwrite
  marks included. Rejected (human, 2026-12-04).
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
- **Split this child** (gate apart from cleanup). Considered at the iteration-2 sign-off and
  declined (human, 2026-12-04): the new walk removes most of iteration 2's production code, and a
  gate-only child would stop marked GC on `main` with nothing to reopen it.

## Impact & compatibility

- On deploy, marked reclamation stops until the first cleanup certifies and one grace window has
  passed. It stops again after every restore, until the cleanup has re-walked the ledger and one
  more grace window has passed (Production reach a, b). Unmarked inputs (expired pending leases)
  are untouched.
- While a lap is under way, each repair-loop step spends about one more GC pass's reads. After
  certification, two keys per step.
- Every existing GC test that relies on marked reclamation needs a valid marker first, with the
  clock one grace window past it (see Verification posture).
- The new records are under their own key prefix and are never read by the reference-set scans.

## Open questions

- None open for Plan. The bounds the brief asks Do to state are Do's to choose and justify in
  `build-notes.md`: passes per lap, reads per pass, names per diagnostic, and the window if
  smaller than GC's.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

## Re-plan record (iteration-2 sign-off, Eduard Ralph, 2026-12-03; settled 2026-12-04)

The sign-off returned this bundle to Plan with five questions. Each was answered in this Plan
session, and each is now a requirement with a leg:

1. **Lap cost** → *The walk*: one reading per class per pass against a window of up to
   `ORPHAN_WINDOW` marks. The bound is stated against ledger size and is independent of the
   namespace (K3, P3). The docs state the cost, not "a few passes".
2. **Reaper coupling** → *Dispatch*: decoupled. The cleanup is its own leg on the reconstruction
   input and runs whatever `reap()` answered (D1–D3).
3. **Expired-lease interaction** → *Expired leases*: declined here with a reference to #1085.
   The code carries a `deferred: #1085` marker, the docs carry a caveat line, and T4 findings on
   it are recorded-rejected citing this brief.
4. **Segment extents** → *Committed maps through the shared resolver*: `resolve_chunk_map`'s
   checks, with a bounds-mismatch fixture and its repair and supersede sequence (K1).
5. **Split** → not split. Iteration 2's production code shrinks with the walk, and a gate-only
   child would stop marked GC on `main`.

Iteration 1's sign-off items stay as requirements:
- the same-upload exemption narrowed to the exact payload (J6a);
- damaged lap state restarts the lap without panic (W1);
- a namer moving before the drop's commit (R3);
- a restore between certification's reads and commit (T2);
- `seg:` gap and extents through the resolver (K1).

Its page re-fetch item has no successor: there are no cross-pass segment walks.

The full previous attempts are preserved in `iteration-v1/` and `iteration-v2/` (patch.diff,
build-notes.md, SUMMARY.md, check-*).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Bound the entire pass state and test that bound—retaining every generation group and every staged occurrence can exhaust memory before certification, preventing the promised exit from stopped marked GC (`crates/custodian/src/orphan_identity.rs:1354`, `crates/custodian/src/orphan_identity.rs:1080`); F1/F2 below.; **T2 does not hold when the fence generation repeats: restoring the same backup twice lets an in-flight certification land.**; **A forward jump of the loop clock pins the gate shut, and nothing re-walks.**; `crates/custodian/src/orphan_identity.rs:1354`: `groups` retains every segmented retirement group's identity until the pass ends, including groups unrelated to the orphan window. Even an empty window therefore consumes memory proportional to the entire retirement backlog, rather than O(window). A sufficiently large backlog can exhaust the custodian's memory before certification, leaving marked GC disabled on each retry. Replace the unbounded group history with bounded bookkeeping; cover many distinct segmented obligations with a fixed or empty mark window in the memory-bound regression.; `crates/custodian/src/orphan_identity.rs:1080`: `name_staged` unconditionally appends to `by_upload` after `add_staged` has reached its evidence cap. Damaged staged records repeatedly naming one marked position therefore retain an entry per occurrence; records from additional uploads also grow the map after overflow already guarantees a block. Each matching session obligation then clones and traverses that oversized vector at `crates/custodian/src/orphan_identity.rs:1275`. Bound and deduplicate the index using the retained staged namers. The existing P2 assertion only counts `Evidence::retained()`, so it misses this growth; include the auxiliary indexes in that check.; **Cleanup can exhaust custodian memory despite its fixed mark window.** `crates/custodian/src/orphan_identity.rs:1354` retains every segmented obligation's group for the entire pass, including groups unrelated to an empty orphan window. The retirement backlog grows with overwrites and is not session-bounded. Separately, `crates/custodian/src/orphan_identity.rs:1080` appends every staged occurrence to `by_upload`, even after the position's staged evidence has overflowed its cap; damaged/restored records repeatedly naming one position therefore also defeat the memory bound. These new accumulators let a sufficiently large backlog or damaged namespace crash maintenance before certification, keeping marked reclamation disabled. This affects **§14.4 Denial of service (metadata/coordination/custodian)** and **§14.5 Write-path DoS / resource exhaustion**. Bound the auxiliary indexes as well as the per-mark evidence. The test at `crates/custodian/src/orphan_identity/tests.rs:568` counts only `judged.evidence`, missing both accumulators. Add cases with a fixed tiny window and increasing unrelated segmented obligations, and increasing staged namers for one position; total retained state should remain bounded, whereas the current implementation grows with those populations.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 5 blocking, 2 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 5 blocking, 2 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent an obsolete pass from certifying a replacement lap when the clock repeats — the reproduced ABA race reopens GC over unjudged restored marks and violates reader grace; fix F1 (crates/custodian/src/orphan_identity.rs:581, crates/custodian/src/orphan_identity.rs:643).; **Confirmed with a reproduction: the batch review's blocking finding is real.** A lap's identity is only (fence generation, start millisecond) (`crates/custodian/src/orphan_identity.rs:581`). A second lap begun in the same millisecond writes byte-identical `LAP_KEY` bytes, so an older in-flight pass's guards pass again.; **The "another obligation names it through a staged record" block has no test.** The path at `crates/custodian/src/orphan_identity.rs:1418-1438` (the set at `:1434`) blocks a structured mark when another session obligation of the same upload owes a staged record naming the position. I disabled that `if` in scratch, and all 13 `orphan_identity::tests` and all 45 `tests/orphan_identity_cleanup.rs` tests still passed.; `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value recreates a lap identity and permits stale certification.** `Lap::begin(generation, now_millis)` can produce byte-identical lap records for different laps. Pause pass A after dropping a stale mark but before its marker commit; restore the same backup again, then let pass B begin at the same `now_millis` and pause before reading its window. The restore reproduces the fence and absent marker, and B reproduces A's lap bytes, so A's guards at `crates/custodian/src/orphan_identity.rs:642` and `crates/custodian/src/orphan_identity.rs:654` succeed even though the restored stale mark remains. After the gate's grace delay, a subsequent Complete supersede can expose that mark to premature reclamation before the drain. Give each new lap an incarnation that cannot repeat merely because the clock repeats, and test this interleaving. The restore test at `crates/custodian/tests/orphan_identity_cleanup.rs:2796` currently leaves the lap absent until A resumes, so it misses the recreation. This is one root cause shared by the two frozen batch-review findings.; `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value can bypass the cleanup's restore fence.** A new lap's identity is its fence generation and `now_millis`; neither distinguishes repeated restores of the same backup with a repeated clock reading. Pause pass A before its marker commit, after it dropped a committed object's stale mark. Restore the same backup again, then let pass B begin at the same `now_millis` and pause or fault it before scanning. B recreates A's exact lap bytes. A's fence, lap and marker preconditions (`crates/custodian/src/orphan_identity.rs:641`, `crates/custodian/src/orphan_identity.rs:654`) now all match, so A certifies although the restored stale mark was never cleaned. After the marker's grace delay, a multipart Complete can supersede that object and GC can reclaim the stale-marked fragment before the new retirement drains, violating reader-safe grace. Use a lap incarnation that cannot be reused across this restart/restore sequence. Extend `crates/custodian/tests/orphan_identity_cleanup.rs:2780` with B's intervening begin and a fixed clock: A must fail certification, and subsequent supersede/GC must retain the fragment. The existing test leaves the lap absent after restore and misses this schedule. Threat model: **§14.5 Premature GC of a still-referenced fragment**, **§14.6–§14.7 Premature GC abuse-case coverage** (ADR-0011).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-file search across merged history and closed/rejected work in the real repository — the brief records that search, but this target has one synthetic commit and no remotes, so its result cannot be independently substantiated here (brief.md:496, reviewer-target-state.log:1).; `crates/custodian/src/orphan_identity.rs:686`: **no test checks that a block early in a lap stops the marker at the lap's end.** Mutating `let clean = lap.clean && …` to `let clean = true && …` (the lap no longer remembers an earlier block) passes every test. The integration legs (J3a, J4, K1, …) all run with the 65,536 window, so none of them crosses a window boundary after a block. Concrete failing case, as a unit test over `run` with window 2:; `crates/custodian/src/orphan_identity.rs:951` and `:1637`: **the "whole-chunk namer ⇒ block" rule has no test for the obligation side.** Two mutants survive every test: dropping `.or(ev.obligation_whole.as_ref())` (M34), and never recording `obligation_whole` (M39). Concrete failing case, through the production `Reading`:; **smaller guards that are implemented but untested** (each mutant survives every test; all are damage-only paths, so low priority):. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 6 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T5 Judgment — Count every block independently of the audit-name cap and test the exported counter beyond sixteen records — the current counter understates maintenance damage and omits later causes (`crates/custodian/src/orphan_identity.rs:1886`, `crates/custodian/src/orphan_identity.rs:1910`; F1).; **The T4 blocking finding is real.** In `crates/custodian/src/orphan_identity.rs:1884-1890`, the `orphan_identity_blocks` counter is incremented inside `emit_noted` (`:1908-1912`), which only runs while `named.len() < NAMED_PER_PASS` (16). `emit_unnamed` (`:1922`) only logs and counts nothing.; **Two block rules the brief requires have no test behind them.** Each mutant below passes all 85 tests (52 integration + 33 unit).; **The audit-name cap also truncates the exported block counter.** At `crates/custodian/src/orphan_identity.rs:1886`, `emit_noted` runs only for the first 16 diagnostics, but it also increments `orphan_identity_blocks` (`crates/custodian/src/orphan_identity.rs:1910`). A pass encountering 40 unreadable records therefore exports only 16 increments; causes first encountered after the cap receive none. This confirms the frozen batch-review finding. Emit the metric independently of the name cap, retaining the bounded audit output. Extend the test at `crates/custodian/src/orphan_identity/tests.rs:657` to check exported counts, including a cause encountered after the cap; its current internal-map assertion misses this defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- Full previous attempt preserved in `iteration-v6/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 7 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — **The J6a exemption's "other upload" boundary has no test.** `owes()` exempts a staged record only if it belongs to the mark's own upload (`crates/custodian/src/orphan_identity.rs:1663-1665`). I removed that check, so every upload's part `n` counts as owed by a `{parts: {n}}` or `{parts: all}` payload. All 42 `orphan_identity::tests` unit tests and all 60 `tests/orphan_identity_cleanup.rs` tests still pass. The brief requires "every other staged record, of the same upload **or not**, still blocks" (Design, *Precedence*). `j6a_the_own_obligation_exemption_is_exact` (`orphan_identity_cleanup.rs:2390`) covers only the same-upload, other-part case. Under the mutant: a structured mark whose own obligation is upload B's `{parts: {1}}`, on a position that upload A's part 1 also names, is **left** instead of blocked. The lap certifies, and once A's object is later superseded by a Complete, GC judges that mark by its old stamp after B's obligation is gone (the G2 defect class). Reaching it needs two uploads' records naming one chunk, which is damage-only, so this is low priority. Add one case: A's `part:…:1` and B's `{parts: {1}}` own obligation on the same position, expect `SharedWithOwnObligation` naming A's part record, and no marker.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v7/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 8 — carry-forward (from the previous attempt)
- Sign-off rationale: The rest of the patch is sound, but one design bug is still open: a reaper refusal stops all marked GC. Fix it in the brief, not by rebuilding. It has come back every round since iteration 4 and was never sent to the builder, because it was held for a human. - The bug: the cleanup runs whatever reap() answers, but the records drain that retires a published upload's leftover part:/psum: records still runs only inside `if reap(...)`. While the reaper refuses, a production unlink or overwrite of a just-completed multipart object puts a fresh mark under a leftover part: record. J3b's "any staged namer blocks" then blocks every lap, so the marker is never written and GC reclaims no marked fragment anywhere. The adversary reproduced this with production paths only. - The brief contradicts itself here: D1 / Production reach (d) say "a refusal pauses multipart retirement and nothing else", while J3b says any staged namer blocks. The docs line the patch adds (06-runtime-view.md:92) repeats the false claim. - Plan must pick one fix and write it into Dispatch or J3b: (a) run the retire:records: parts drain whatever the reaper answers (keeps J3b as settled; confirm the drain needs no profile-sized walk), or (b) exempt part records that a pending retire:records: obligation owes when the committed map names the same position through the same placement (reopens the iteration-3 staged rule). The sign-off review favoured (a). - Add a test leg: D1's refusing reaper, a production complete_upload, then a production unlink of that object and of an unrelated plain object. The marker is written, and the plain object's fragments are reclaimed after grace. Correct the docs line to match. - Not the reason for this iterate: size. No split is wanted; the size budget stays accepted, logic is steady at about 129 KB and the growth is tests. - These planning-time items are out of date and should not come back as requirements: child-2 (#1084) has landed (premark, a5f076a); J5a, J3a/b/c and the retirement-drain prerequisite are all in place; C5 found no surviving mutant (its 5 timeouts are never-ending loops in commit_drops).
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The rest of the patch is sound, but one design bug is still open: a reaper refusal stops all marked GC. Fix it in the brief, not by rebuilding. It has come back every round since iteration 4 and was never sent to the builder, because it was held for a human.
  - The bug: the cleanup runs whatever reap() answers, but the records drain that retires a published upload's leftover part:/psum: records still runs only inside `if reap(...)`. While the reaper refuses, a production unlink or overwrite of a just-completed multipart object puts a fresh mark under a leftover part: record. J3b's "any staged namer blocks" then blocks every lap, so the marker is never written and GC reclaims no marked fragment anywhere. The adversary reproduced this with production paths only.
  - The brief contradicts itself here: D1 / Production reach (d) say "a refusal pauses multipart retirement and nothing else", while J3b says any staged namer blocks. The docs line the patch adds (06-runtime-view.md:92) repeats the false claim.
  - Plan must pick one fix and write it into Dispatch or J3b: (a) run the retire:records: parts drain whatever the reaper answers (keeps J3b as settled; confirm the drain needs no profile-sized walk), or (b) exempt part records that a pending retire:records: obligation owes when the committed map names the same position through the same placement (reopens the iteration-3 staged rule). The sign-off review favoured (a).
  - Add a test leg: D1's refusing reaper, a production complete_upload, then a production unlink of that object and of an unrelated plain object. The marker is written, and the plain object's fragments are reclaimed after grace. Correct the docs line to match.
  - Not the reason for this iterate: size. No split is wanted; the size budget stays accepted, logic is steady at about 129 KB and the growth is tests.
  - These planning-time items are out of date and should not come back as requirements: child-2 (#1084) has landed (premark, a5f076a); J5a, J3a/b/c and the retirement-drain prerequisite are all in place; C5 found no surviving mutant (its 5 timeouts are never-ending loops in commit_drops).
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 261 mutants tested in 56m: 240 caught, 16 unviable, 5 timeouts
- Full previous attempt preserved in `iteration-v8/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
