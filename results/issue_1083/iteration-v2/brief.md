# Design proposal — issue 1083 / orphan-identity-cleanup-gate

> Child 1 of 3 of #1014's split (#1014 is #659's child-3, slice 6 of #636). Do reads ONLY this
> file. Keep the `- **Label:** value` lines. The design is normative in proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`. Before writing code, read
> **decision 4**'s keyed protection and its migration gate (`0016:1228-1282`) and X111
> (`0016:2650`).
>
> **Citations are re-verified on `origin/main` @ `48057b1`** (2026-12-03). That base carries
> #1013, #1061, #1062 and #1084 (child-2, merged as PR #1104). Re-locate every anchor on the
> base this bundle is given.
>
> **This is a re-plan.** #1014 was built three times with the routing, and each Check reproduced
> new defects in the cleanup. Every one of them is a requirement below, with a leg that tests it.
> Do not port a previous attempt; build to this brief.

- **Slug:** orphan-identity-cleanup-gate
- **Track:** alpha
- **Kind:** enhancement (design proposal 0016, decision 4)
- **Goal:** GC stops trusting a fragment's `orphan:` mark to name the event that last
  unreferenced it until a one-time cleanup has proved that every mark does, and records that
  proof durably.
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
    (`crates/core/src/multipart/complete.rs:1904-1911`, called at `:1821`). That unreference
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

  **(J) The per-mark rules** (see Design). One case each, every one on the real fixture.
  - (J1) A committed reference with a trusted placement: the stale mark is dropped, on a flat and
    on a segmented committed object.
  - (J2) A pending `retire:bytes:` obligation names the position through a trusted placement.
    Use a flat and a segmented generation from the production Complete, with the drain held off.
    The stale mark is dropped. The drain then marks the position, and GC reclaims nothing before
    those marks' grace.
  - (J3) Staged namers. There is one fixture per state, because publication does not end the
    staged reference: `StagedSet` keeps every surviving part, whatever its session's phase
    (`gc.rs:1441-1447`, `:1542-1544`).
    - (J3a) Only the staged class names the position: an `sidx:` entry, or an unpublished part's
      `part:` record. The mark is left, and the lap reports **blocked**, naming the record.
    - (J3b) The part is published by the production Complete, and its `part:`/`psum:` records
      await the records drain. The committed map **and** the staged class both name the position.
      Staged outranks (Design, *Precedence*): the result is **blocked**, naming the part record,
      never a drop.
    - (J3c) The same object after the records drain has retired those records
      (`retirement.rs:940-949`). It deletes `part:`/`psum:` keys only, so the published inode still
      names the position. Committed alone through a trusted placement means the stale mark is
      **dropped** (J1's rule), and the lap can write the marker.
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
    - (J5a) **Committed, then superseded, before the cleanup finishes** (plan review, 2026-12-03).
      1. A committed flat object has a `reclaiming` mark on one of its fragments, planted as a
         restored image leaves one.
      2. A lap blocks, naming it.
      3. A production Complete supersedes the object. The mark is now named by the generation
         obligation only: Complete installs that obligation and leaves the mark alone
         (`complete.rs:1821`, `:1904-1910`).
      4. Full passes run until the marker is written at instant `C`, and `C` is after the
         supersede.
      5. Every GC pass with the clock before `C + grace` leaves the fragment. A pass at or after
         `C + grace` finishes it. The drain then completes and the obligation goes.
      6. Assert the fragment is never reclaimed before `supersede + grace`.
      The same sequence for a segmented object.
    - The iteration-2 cycle completes within a stated number of passes, counting the clock's
      advance of one grace window past the marker:
      1. a production Complete's generation obligation;
      2. a `reclaiming` mark on one of its fragments, legacy-origin (no event) as iteration 3's
         test planted it;
      3. the production post-restore pass;
      4. alternating passes until the marker is written;
      5. GC finishes the reclaim, the drain completes, and the obligation is gone.
  - (J6) A structured mark whose own obligation is present.
    - It is left byte-identical, and does not block on its own obligation's position.
    - It is **blocked** when, besides, the committed class names the position, the staged class
      names it, or **another** obligation names it. Those are three cases, and each is then run
      through a Complete supersede and GC before the drain, to show no reclaim.
  - (J7) An undecodable mark is left and never acted on.
  - (J8) An unnamed mark is left (it is GC's ordinary input).

  **(R) Races.** Each drop requires the bytes it judged by.
  - A wrapper pauses the cleanup between its reading and its drop commit, runs a production inline
    `unlink` of the object (gate closed), then lets the drop commit.
  - Expected: the drop fails, the unlink's mark survives, and the fragments go only after its
    grace.
  - Repeat with an overwrite in place of the unlink, and again with a production Complete
    superseding the object.
  - (R2) **A leave verdict never rests on a torn reading** (plan review, 2026-12-03). Exact-byte
    guards protect drops, not leaves, so this race needs its own leg.
    - Fixture: a stale legacy mark on a fragment of an unpublished part.
    - The test's store wrapper waits until the cleanup has read the window's marks. Then, at the
      first scan of **each** reference class's key prefix in turn (`sidx:`/`part:`, `inode:`,
      `retire:bytes:`; one run per class), it runs:
      1. the production Complete that publishes the part;
      2. the records drain's deletes of that part's `part:`/`psum:` keys (the drain itself, or its
         exact deletes, `retirement.rs:940-949`);
      and then lets the cleanup's scan proceed.
    - In every run the stale mark ends **dropped** (seen as committed) or the lap reports
      **blocked** (seen as staged). The marker is never written with that mark still in place.
      Then a production Complete supersede and GC-only passes before the drain reclaim nothing.
    - Repeat with `with_scan_cap` small enough that each class's reading spans passes. Run the
      interleaving **between** passes, at each class boundary in turn.

  **(K) Completion.**
  - (K1) A lap meets one unreadable record. Use one fixture each for an inode, a `seg:` record, a
    `part:` record, an `sidx:` entry and a `retire:bytes:` obligation.
    - The lap reaches the end and writes **no** marker.
    - It reports a typed blocked outcome naming the record.
    - After repair, a later lap completes.
  - (K2) A lap interrupted mid-way writes no marker.
  - (K3) With a steady stream of inline deletes and overwrites under way (gate closed), the marker
    is still written within a stated, asserted number of passes.
  - (K4) Diagnostics are bounded: 40 unreadable records, all counted, at most a stated number
    named (unit test).

  **(W) The walk's position.**
  - (W1) A stored position that is not a canonical `orphan_key` the walk could have judged
    restarts the lap, and never writes the marker. Cases: `{"after":"ff"}`, `orphan:~`
    (`6f727068616e3a7e`), `orphan:\xff`, and a truncated or over-long key. Each is then run
    through a Complete supersede and GC before the drain: nothing is reclaimed.
  - (W2) More than one window of malformed ledger keys sharing a long prefix. Successive passes
    advance past them, or report blocked naming them. No pass re-reads the same window for ever
    (assert progress across passes).

  **(P) Bounded reads.**
  - (P1) The lap completes on a store whose `inode:` count, staged-record count and `retire:` count
    each exceed the backend's scan cap (`with_scan_cap`).
  - (P2) Many obligations naming one marked position: the evidence the pass keeps for that
    position does not grow with their number (assert through a test-visible count or a unit test).
  - (P3) The pass's store reads are counted through the test's store wrapper and never exceed the
    stated per-pass bound. That includes a pass in which two drops lose their commit at the bound.

  **(T) Restore.**
  - Write a marker, then run the production post-restore pass with stale marks planted the way a
    restored image carries them.
  - The marker reads as **not** valid, and GC holds every mark.
  - The cleanup walks again and writes a marker valid for the new fence generation.
- **Falsifiability:** RED is reachable in-process on `cargo test -p wyrd-custodian`, over the
  in-memory redb store. The custodian crate already has `wyrd-metadata-redb` as a dev-dependency
  (`crates/custodian/Cargo.toml:65`), so no `Cargo.toml` change is needed for the test.
  - **(G1) and (G2) are red on the base** through existing APIs only: GC reclaims the
    stale-marked fragment (`gc.rs:702`, `:768-774`).
  - So the test file earns a real C4-verify red, provided it compiles against the base (see
    Verification posture).
  - Every other leg is red on the mutation named for it in Verification posture.
  - The gate's dry run: `engine/scripts/run-verify.sh --classify` on this child's expected file
    set returns `ADDED_TEST crates/custodian/tests/orphan_identity_cleanup.rs`. The RED leg
    reverts every modified file and keeps the added test.
- **Invariant to restore:** **C-1** (`docs/principles.md` §5 C-1, and its §6 row *Storage
  lifecycle / reclamation*). Every durable fragment is, at every instant, named by a record or
  evidenced for reclamation by a mark whose grace a reader can rely on.
  - **Here:** no fragment is reclaimed on the stamp of an event older than the one that last
    unreferenced it.
  - GC's keyed lookup may judge a mark by its own stamp only while the marker is valid, and only
    from one grace window after the marker's lap certified.
  - The marker is valid only after a lap that judged every mark against a complete, current
    reference set; that left no mark on a position anything still names (except where the rules
    leave it and say why); and that ran under the restore-fence generation still current.
  - **Sources:** the maintainer's rule of 2026-07-25 (C-1); 0016's refutation standard
    (`0016:2530-2535`); decision 4 (`0016:1228-1282`) and X111 (`0016:2650`); and
    `crates/core/src/metadata.rs:154-169` (no writer replaces a `reclaiming` mark).
  - **SELF-TEST:** the invariant binds GC's judgement, the cleanup, the deployed dispatch and the
    restore pass. No single module can satisfy it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:**
- **Conflicts with:** 1098, 1019
- **Ordering note:** **Intake-cap override (wyrd-pdca-P1).** Eduard Ralph, in this Plan session
  (2026-12-03), for this batch of 1083, 1098 and 1019: "ignore the cap".
  `scripts/plan-cap --track alpha --need 3` read `planned 4/6 (cap, track alpha) — room for 2,
  need 3`, so writing the three takes alpha to 7. (The earlier override for #1014's split, dated
  2026-11-18, is at the top of `results/issue_1014/split-proposal.md`.)

  **Scheduling.** The batch runs in three waves: 1083 and 1019 in either order, then 1098.
  Before the plan review this child sat in wave 0 beside 1019.
  - **No `Depends on`.** The prerequisites the notes named (#1013 for the retirement leg, which
    the cleanup runs beside; #1061/#1062's drain) are merged on `main` (`48057b1`).
  - **`Conflicts with: 1098`.** Both edit `crates/custodian/src/gc.rs` (this child: GC's
    judgement and gate; 1098: `G_ORPHAN`'s definition) and `crates/custodian/tests/gc.rs`.
  - **`Conflicts with: 1019`** (added at plan review, 2026-12-03). 1019 now passes the
    consuming reaper's `clock_source` into the retirement leg. It edits both arms of
    `reconcile_step`'s retirement dispatch (`crates/custodian/src/reconciliation.rs:184-209`) and
    the leg's entry points and `Drain` (`crates/custodian/src/retirement.rs:548-583`). This
    child's cleanup is dispatched from that same leg. The doc edits stay disjoint
    (`06-runtime-view.md:78-90` against 1019's `:92`/`:96`).
  - **Downstream, out of batch:** #1085 (child-3) gates unlink/supersede routing on this child's
    marker, so it runs after this lands.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:**
  - a one-time, page-wise cleanup of stale `orphan:` marks, with the per-mark rules in Design;
  - its durable completion marker, and the marker's validity (completion, restore);
  - GC's conservative behaviour until a valid marker is observed;
  - the deployed dispatch of the cleanup;
  - the docs: `docs/design/architecture/06-runtime-view.md`, the GC paragraphs (`:78-90`) only.

  Out of scope:
  - any change to `unlink`, supersede or Complete's routing (child-3, #1085); repair and
    evacuation destination marks (child-2, merged); the expired-lease arm (child-3);
  - GC cancelling a `reclaiming` mark under a live reference. That would be a GC protocol change;
    such a mark blocks the marker and is named for a human (J5);
  - a canonical-but-wrong stored position (a valid key past real marks). Grammar cannot detect
    it. Say so in the docs; do not build integrity for it;
  - the fragment-less sweep (`gc.rs:839-960`). It deletes marks with no fragment beneath them,
    never bytes, so it reclaims nothing early and is not gated here;
  - seeded DST (#660); any edit to proposal 0016 or an ADR; `Cargo.lock` and `deny*.toml`.
- **Repro instruction:** on `origin/main` @ `48057b1`:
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
    every Check and publish. It was not installed on this host on 2026-12-03.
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
    - a staged-named stale mark dropped → (J3);
    - a whole-chunk namer allowed to drop → (J4);
    - a `reclaiming` mark under a committed reference not blocking → (J5);
    - the "another obligation" block removed → (J6);
    - a drop without the judged records' bytes → (R);
    - the marker written at the end of a lap that met an unreadable record → (K1);
    - any `orphan:`-prefixed position accepted → (W1);
    - the resume position not advancing past a malformed key → (W2);
    - the read bound unchecked → (P3);
    - the marker read without its generation → (T);
    - the gate opened on the marker alone, without its grace window → (J5a);
    - the committed maps read before the staged class → (R2);
    - a committed drop allowed over a staged namer → (J3b).
  - **Existing GC tests.** The closed gate changes what GC does on a store with marks and no
    marker. Every existing test that expects a marked fragment reclaimed after grace
    (`crates/custodian/tests/gc.rs` and its peers, `crates/server/tests/custodian_gc.rs`, the DST
    rows) must stay green. Make it so by getting a valid marker first and advancing the clock one
    grace window past its certification, as (G3) does. Never weaken
    the gate for them. Name each test touched in `build-notes.md`.
- **Production reach:** the live path traverses all of it at Check (`reconcile_step` as deployed).
  - (a) Production behaviour changes on deploy. Until the cleanup has completed, and for one
    grace window after it certifies, GC reclaims **no** marked fragment. Marked reclamation
    stops; it is not merely delayed, and the docs say so plainly. On a store with no stale marks
    the cleanup completes in a few passes.
  - (b) After a restore, marked reclamation stops again until the cleanup has walked the restored
    ledger and one grace window has passed. This relies on the post-restore pass running, as the runbook requires
    (`crates/server/src/cli.rs:497-501`: run `--reconcile-after-restore` after restoring metadata,
    with the writers stopped).
  - (c) A `reclaiming` mark under a live reference, or a staged-named stale mark, keeps the marker
    unwritten until it is resolved. Both are named on the audit seam.
- **Citations expected:** Do must cite `path:line` on the target branch for every change.
  - **GC's judgement, to gate:** `judge` (`crates/custodian/src/gc.rs:659`); its safety gate
    (`:666-681`); the stamped arm and keyed lookup (`:693-715`; `retirement_draining` `:768-774`).
    The fragment-less sweep is a second caller of the keyed lookup (`:934`), out of scope.
  - **Peer for "what names a position":** GC's two classes.
    - The committed `ReferenceSet` (`gc.rs:1141`, `protection` `:1182`), built through the shared
      resolver by `referenced_fragments` (`gc.rs:1236`). Note its whole-prefix read of `inode:`
      at `:1241`, which this child must not copy.
    - The staged `StagedSet` (`gc.rs:1373-1398`), built by `staged_fragments` (`:1548`), whose
      paged, source-first reads are documented at `:1522-1547`.
    - Apply their rules (trusted vs untrusted placement, whole-chunk holds, unreadable records),
      reading in pages.
  - **GC's own refusal to certify on an unreadable record:** `gc.rs:535-547`.
  - **Peer for the walk's position:** GC's ledger cursor rule, `is_resumable_cursor`
    (`gc.rs:2043-2049`) with `ORPHAN_KEY_MAX_LEN` (`:2038-2041`). Its rule is too weak for this
    walk (W1), and its comment explains why a malformed key can end a window (W2).
  - **Marks:** `orphan_key` (`crates/core/src/metadata.rs:73`); the three shapes and the
    `reclaiming` rule (`:128-169`, table `:137-141`); `encode_orphan_mark` `:285`;
    `decode_orphan_mark` `:305`.
  - **Obligations:** `retire_key` (`crates/core/src/multipart.rs:1651`); the payload table
    (`:4154-4165`); `RetiredMap` (`:3731`).
  - **The unreference batches the drop must not race:** inline `unlink`
    (`crates/core/src/metadata.rs:2143-2195`) and supersede (`:2263-2308`), each deleting or
    replacing the inode and putting its mark in one batch.
  - **Dispatch:** `reconcile_step`'s retirement leg (`crates/custodian/src/reconciliation.rs:167-210`;
    the fleet arm at `:184-195`, the record-only arm at `:196-209`).
  - **Restore:** `MPUFENCE_KEY` (`crates/core/src/multipart.rs:1312`). The post-restore pass opens a
    new fence generation as its first write (`crates/custodian/src/restore.rs:598-606`;
    `open_generation` `:918-934`).
  - **New record.** The marker (and any walk-position record) is new. State its key shape, its
    writer, its deleter and which scans see it. A record under a new disjoint prefix must be
    invisible to the custodian's reference-set scans (`inode:`, `pending:`, `orphan:`; ADR-0046
    `:58-62`). Follow the precedent of the reaper's position record, `REAPER_CURSOR_KEY`
    (`crates/custodian/src/reaper.rs:224-234`).
- **Prior-art check (triage cycles):** searched by path on `origin/main` @ `48057b1`, and in
  open and closed PRs.
  - **Merged history:** no cleanup, marker or gate exists. `git grep -i 'orphan.identity'` under
    `crates/` finds nothing. GC's keyed lookup came with #662; its reclaim intent with #812; its
    fragment-less sweep with #821/#823. Since #1014's notes, `gc.rs` changed only through
    `a5f076a` (#1084, destination marks) and `427e5ec` (#1015).
  - **Open PRs:** none (`gh pr list --state open`: empty).
  - **Closed or rejected:**
    - #1014's three unpublished attempts (2026-11-10..18, `results/issue_1014/iteration-v1..v3`),
      whose findings are this brief's legs;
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

## Design

**The gate.** Until a valid marker is observed, GC treats every mark as protecting, `reclaiming`
marks included (its existing conservative arm). With a valid marker, it judges as on the base,
but only from **one grace window after the instant the marker's lap certified**. Before that, it
holds every mark as it does with no marker.
- **Why the delay.** A `reclaiming` mark under only a pending obligation is left (J5). GC resumes
  such a mark with no grace and no obligation check (`gc.rs:685-691`). The pending-only state can
  be reached by a supersede *during* the cleanup (J5a), and a reader of the generation it
  superseded is owed a grace window from that supersede. The lap saw the pending-only state, so
  that supersede happened before the lap certified. Opening the gate one grace window after
  certification therefore covers it.
- **Why not distinguish the cases instead.** The delay keeps iteration 2's convergence for a
  restored, legacy-origin `reclaiming` mark under a generation obligation. That state's data is
  identical to J5a's; only its history differs, and no record keeps the history.
- **What it costs.** One more grace window of held marks after each certification.
- **Scope of the change.** This is a property of the gate this child adds. GC's resume arm
  (`gc.rs:685-691`) is unchanged, and so is the drain's arm (0) (`retirement/marks.rs:30-45`).
- **The clock.** The instant comes from the pass's one clock (ADR-0009): the clock the retirement
  leg stamps from, which is the clock GC's `now_millis` reads in the deployed loop.
- **Alternatives.** Do may choose another mechanism with the same property: no GC pass reclaims
  a marked fragment with the clock before *that lap's certification + grace*. Do says why in
  `build-notes.md`.

**Per mark, in key order.** The lap reads a bounded window of marks. It then reads the references
that name those positions, **source before destination**, in this order:
1. staged records, by `StagedSet`'s rules: owned `sidx:` entries, then `part:` records, as
   `staged_fragments` does;
2. committed maps, through the shared resolver;
3. pending `retire:bytes:` obligations.

**Why this order.** It is GC's own rule, and the protection (`gc.rs:428-442`, `:1522-1531`;
`0016:782-800`). Each move a reference makes runs along that order:
- a part commit moves it from `sidx:` to `part:`;
- publication moves it from staged to committed;
- a supersede or unlink moves it from committed to pending in one batch (`metadata.rs:2143-2195`,
  `:2263-2308`; `complete.rs:1904-1910`).

Reading a destination before its source can miss a reference that moves in between, and see it
in neither class. That is how a stale mark on a now-committed fragment would pass as "named by
nothing" and be certified (R2).

**Reading across passes.** Each class is read whole for the window before the next class
begins. When a reading spans passes (paged under the scan cap, P1), the resumed reading keeps the
order: no pass begins a destination class for a window whose source class it has not finished.
Leave verdicts, and so the marker, rest on that ordered reading. The exact-byte guard on drops
(below) does not protect a leave.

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
- any other mark (legacy, or structured with its obligation gone):
  - named by a committed map or a pending obligation through a trusted placement ⇒ **drop**;
  - named by any staged record, or by any whole-chunk namer (an untrusted placement) ⇒ **block**,
    whatever else also names it;
  - named by nothing ⇒ leave.

**No re-stamping.** A re-stamped mark would be the stale mark with a fresher date. No identity it
could carry is sure to be the event that next unreferences the fragment (plan review,
2026-11-11).

**Every drop is conditional.** Its batch requires the mark's exact bytes and the exact bytes of
every record the verdict read (the inode, the `seg:` record, the obligation). The inline `unlink`
and supersede delete or replace the inode and put their mark in one batch
(`crates/core/src/metadata.rs:2143-2195`, `:2263-2308`). So a drop and an unreference cannot both
commit on the same reading.

**Completion.** The marker is written only by a lap that did all of the following:
- covered the whole ledger from its head;
- judged every mark against a complete reference set (no unreadable record; GC's own refusal is
  at `gc.rs:535-547`);
- blocked on nothing;
- saw every drop it attempted settle (committed, or re-read and found moot).

Anything else ends the lap with a typed outcome naming why, and a later lap starts again from the
head.

**The marker** names the restore-fence generation current when its lap began (`MPUFENCE_KEY`; an
absent record is a value too). It also records the instant its lap certified, which the gate's
delay reads. Its write requires that record's bytes, and it is valid only while
that generation is still current. Every post-restore pass opens a new generation first
(`restore.rs:598-606`), so a marker an image brings back is invalid. Do may choose another
mechanism with the same property, and says why in `build-notes.md`.

**Docs currency** (`AGENTS.md:169-172`): `docs/design/architecture/06-runtime-view.md`, the GC
paragraphs (`:78-90`) only. Cover:
- the marker, and what it gates;
- that marked reclamation stops until the cleanup has completed, and for one grace window
  after;
- that a restore stops it again until the cleanup has walked the restored ledger.

Add a paragraph rather than rewriting a long one. 1019 edits `:92` and `:96` in the adjacent
wave.

## Alternatives considered

- **Iteration 3's staged rules** (drop for an unpublished part; keep byte-identical for a
  published part awaiting its records drain). They needed the session phase, the `{parts}` ledger
  and rules for undecodable sessions, which is where most defects of rounds 1–3 sat. Rejected in
  favour of blocking (above).
- **Re-stamp a mark on a still-referenced fragment** (0016's "re-stamps or drops"). Rejected: no
  sure identity (plan review, 2026-11-11).
- **A marker valid for ever once written.** A restore brings back an old marker together with the
  stale marks 0016 says a restore produces (`0016:1251-1259`). Rejected.
- **Block a `reclaiming` mark under any obligation other than its own event's** (plan review,
  2026-12-03). It would fix J5a, but a restored, legacy-origin `reclaiming` mark under a generation
  obligation is in the same state, so iteration 2's deadlock would come back. Rejected in favour of
  the gate's grace delay.
- **Reuse GC's committed reference set as read.** It reads `inode:` whole (`gc.rs:1241`) and fails
  past the scan cap; the iteration-3 sign-off requires paging (P1). Rejected.

## Impact & compatibility

- On deploy, marked reclamation stops until the first cleanup completes and one grace window has
  passed. It stops again after every restore, until the cleanup has re-walked the ledger and one
  more grace window has passed (Production reach a, b). Unmarked inputs
  (expired pending leases) are untouched.
- Every existing GC test that relies on marked reclamation needs a valid marker first, with the
  clock one grace window past it (see Verification posture).
- The new records are under their own key prefix and are never read by the reference-set scans.

## Open questions

- None open for Plan. The bounds the brief asks Do to state (passes to completion, names per
  diagnostic, reads per pass) are Do's to choose and justify in `build-notes.md`.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response: all three findings were accepted and fixed in place on 2026-12-03, each
re-verified on `48057b1`.
- **(1) J5.** The gate now opens only one grace window after the marker's lap certified. The
  certifying lap saw the pending-only state, so any supersede that produced it came earlier, and
  its readers keep their grace. GC's resume arm is untouched. The new J5a leg covers committed →
  Complete → pending-only, with a negation run. The rejected own-event-only alternative would
  have brought back iteration 2's deadlock.
- **(2) J3.** J3 is now split into three fixtures. Only staged ⇒ block; published and awaiting
  the records drain ⇒ block, because staged outranks committed; drained ⇒ drop as committed. The
  precedence block > leave > drop is stated, and any whole-chunk namer blocks.
- **(3) Read order.** Reads are now source-first (staged, then committed, then pending), and the
  order holds across passes. The new R2 leg interleaves publication and the records drain at each
  class boundary, within a pass and between passes, with a negation run.

What needs the human: 1019's plumbing now shares `reconciliation.rs`/`retirement.rs` with this
child, so `Conflicts with` names 1019 and the batch runs in three waves.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Do not split: production logic is ~83 KB (orphan_identity.rs ~80 KB + gc/retirement/lib ~3.5 KB), under the 150 KB split threshold; the 242 KB / 26-file size is mostly tests and marker-seeding edits. Keep the brief; fix these: 1. Same-upload exemption (orphan_identity.rs:1150, :1509) is too broad — reproduced early reclaim at the supersede instant, 60 s before grace (review-probe.log:3). Exempt only staged records covered by the mark's exact obligation payload; keep staged-over-pending precedence otherwise. Add a J6 same-upload/different-payload case asserting no certification and no premature reclaim. 2. Lap checkpoint decode (:731, :749) accepts impossible phases: Judge.next > positions.len() certifies over unjudged marks; a staged range with no/invalid session panics at :1104 every pass. Validate phase/session/cursor/range invariants at decode and restart the lap on invalid state. Test damaged checkpoints through the production resume path (no panic, no certificate). 3. Close surviving-mutant gaps: a leg where a concurrent pass / open_generation lands between certify/persist reads and commit (loser writes nothing — `pinned` mutant :1694); `{parts}`-only / session-only obligation with missing mpu: record (:1368); seg: index gap in a committed segmented root (:1282); resume mid-sidx range and mid pending seg walk (:735, :621); namer moving between class reading and drop re-read (:1753). 4. Stop re-fetching the page after each segmented root in the committed and pending walks (:1245, :1415). Design questions (store-size lap cost, reaper one-shot exit status, marker validity across custodian rollback) left to the builder; keep behaviour, but pin the reaper one-shot's new exit behaviour with a test and a docs line.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Do not split: production logic is ~83 KB (orphan_identity.rs ~80 KB + gc/retirement/lib ~3.5 KB), under the 150 KB split threshold; the 242 KB / 26-file size is mostly tests and marker-seeding edits. Keep the brief; fix these:
  1. Same-upload exemption (orphan_identity.rs:1150, :1509) is too broad — reproduced early reclaim at the supersede instant, 60 s before grace (review-probe.log:3). Exempt only staged records covered by the mark's exact obligation payload; keep staged-over-pending precedence otherwise. Add a J6 same-upload/different-payload case asserting no certification and no premature reclaim.
  2. Lap checkpoint decode (:731, :749) accepts impossible phases: Judge.next > positions.len() certifies over unjudged marks; a staged range with no/invalid session panics at :1104 every pass. Validate phase/session/cursor/range invariants at decode and restart the lap on invalid state. Test damaged checkpoints through the production resume path (no panic, no certificate).
  3. Close surviving-mutant gaps: a leg where a concurrent pass / open_generation lands between certify/persist reads and commit (loser writes nothing — `pinned` mutant :1694); `{parts}`-only / session-only obligation with missing mpu: record (:1368); seg: index gap in a committed segmented root (:1282); resume mid-sidx range and mid pending seg walk (:735, :621); namer moving between class reading and drop re-read (:1753).
  4. Stop re-fetching the page after each segmented root in the committed and pending walks (:1245, :1415).
  Design questions (store-size lap cost, reaper one-shot exit status, marker validity across custodian rollback) left to the builder; keep behaviour, but pin the reaper one-shot's new exit behaviour with a test and a docs line.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 333 mutants tested in 2h: 40 missed, 244 caught, 49 unviable
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: The brief must settle these design questions; a rebuild against the unchanged brief would repeat them: 1. Lap cost decides whether the gate ever opens. Each 32-mark window re-reads every class from its head (orphan_identity.rs:1151-1155), so one lap costs about ledger size x inode: namespace size. While the gate is closed, ordinary deletes add marks faster than the lap judges them. Adversary probe: 168 passes at 32k inodes; no marker after 400 passes at 131k. Specify a walk that reads each class once per lap (or per large batch of windows), or another way to bound the ledger, with a stated pass bound against store size. K3 needs a leg big enough that one window costs more than one pass's reads. Fix the "a few passes" docs claim (06-runtime-view.md:84). 2. Reaper coupling. The cleanup runs only when reap() returns true (reconciliation.rs:189, :279-282). A reaper refusal (mpuctl profile mismatch) therefore halts all marked GC, including plain unlink/overwrite marks. Decide whether to dispatch the cleanup independently of the reaper, or accept this and document it. 3. Expired-lease interaction (code-review + security-review): after a drop, GC can reclaim the fragment early through gc.rs:746 under ExpiredPendingPolicy::Reclaim. The brief puts the lease arm out of scope (child-3, #1085). Rule explicitly: handle it here, or decline it with a reference to #1085. 4. Implementation defect to carry into the next build: the paged segmented walk (orphan_identity.rs:1409) must check segment extents against the root's SegmentRef table, as the shared resolver does (metadata.rs:3172), and block certification on a mismatch (T4 #1/#3). 5. Consider splitting (pdca split): the patch is 305 KB across 27 files, and orphan_identity.rs grew from about 80 KB to about 109 KB since the last round.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The brief must settle these design questions; a rebuild against the unchanged brief would repeat them:
  1. Lap cost decides whether the gate ever opens. Each 32-mark window re-reads every class from its head (orphan_identity.rs:1151-1155), so one lap costs about ledger size x inode: namespace size. While the gate is closed, ordinary deletes add marks faster than the lap judges them. Adversary probe: 168 passes at 32k inodes; no marker after 400 passes at 131k. Specify a walk that reads each class once per lap (or per large batch of windows), or another way to bound the ledger, with a stated pass bound against store size. K3 needs a leg big enough that one window costs more than one pass's reads. Fix the "a few passes" docs claim (06-runtime-view.md:84).
  2. Reaper coupling. The cleanup runs only when reap() returns true (reconciliation.rs:189, :279-282). A reaper refusal (mpuctl profile mismatch) therefore halts all marked GC, including plain unlink/overwrite marks. Decide whether to dispatch the cleanup independently of the reaper, or accept this and document it.
  3. Expired-lease interaction (code-review + security-review): after a drop, GC can reclaim the fragment early through gc.rs:746 under ExpiredPendingPolicy::Reclaim. The brief puts the lease arm out of scope (child-3, #1085). Rule explicitly: handle it here, or decline it with a reference to #1085.
  4. Implementation defect to carry into the next build: the paged segmented walk (orphan_identity.rs:1409) must check segment extents against the root's SegmentRef table, as the shared resolver does (metadata.rs:3172), and block certification on a mismatch (T4 #1/#3).
  5. Consider splitting (pdca split): the patch is 305 KB across 27 files, and orphan_identity.rs grew from about 80 KB to about 109 KB since the last round.
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
