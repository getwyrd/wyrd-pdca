# Adversarial review: issue 1311 (advisory)

Tests, mutations and simulation runs were done in throwaway clones of `$PDCA_TARGET`: one with the patch, one with base production code.

**Outcome:** the main guarantee held against every attack on a normal deployment. One new premature reclaim reproduces after a custodian rollback and roll-forward. The base does not have it. One brief-mandated safety check has no test.

## Findings

- NEEDS-HUMAN [impl] — **GC's settling can delete a fragment 0 ms after its object was removed; the base keeps it.** `crates/custodian/src/vacated.rs:298-304`, called at `crates/custodian/src/gc.rs:606`.
  - **Cause:** `settle_all` treats a position as unnamed when neither the committed nor the staged class names it. It does not consult the third naming class, a pending `retire:bytes:` obligation. It then writes a mark with the record's old stamp, and the same pass reclaims on that stamp.
  - **Failing case (reproduced, `Defer` and `Reclaim`):**
    1. A move leaves `vacated:<P>`, and the custodian is rolled back.
    2. The older custodian moves the fragment back to P and leaves the record. The patch documents this (`docs/design/architecture/08-crosscutting-concepts.md:93`) and tests for it (`crates/custodian/tests/vacated_mark_settlement.rs:1111`).
    3. The custodian is rolled forward. The object is then removed by a routed delete or a multipart Complete's supersede: the root goes, `retire:bytes:g:10:1` is installed, and the drain has not marked P yet.
    4. One GC pass answers `Changed`, and P's fragment is gone. Its two sibling fragments are kept.
  - **Controls:** the same sequence on base production code keeps the fragment and answers `Satisfied`. With the patch, an inline delete that marks in its own commit also keeps it.
  - **Test method:** I seeded the stale record and the obligation directly. I did not run an older binary or the real removal verb.
  - **Unwarranted claims:** `crates/custodian/src/orphan_identity.rs:160-161` says the GC pass settles only a position "its own reading found unnamed". That module's own rules count a pending obligation as a namer (`:52`). `crates/custodian/src/vacated.rs:28` states "A record names a position no placement names" without the rollback exception. Brief §5's "it misreads nothing" holds for the older custodian, not for the newer one that follows it.
  - **Possible fix (not tried):** leave the record waiting while `retirement_owed` is true, read after both classes, as the expired-lease arm does (`crates/custodian/src/gc.rs:912`). Add this case as a test.

- NEEDS-HUMAN [impl] — **Nothing tests that a staged-class position is never settled.** `crates/custodian/src/vacated.rs:300`.
  - I disabled the `staged.protection` check in `settle_all`, and the whole `wyrd-custodian` suite still passed (882 tests).
  - Brief §3 requires this check ("If the reference set or the staged class protects the position"). `a_position_that_is_named_or_may_be_is_never_marked` (`crates/custodian/src/vacated.rs:666`) covers only the committed class.
  - **Case to add:** a `part:` record still names P after Complete, a committed move has left P under an unreadable mark, and the mark is then cleared. GC must write no mark and answer `Partial`.

- NEEDS-HUMAN [human] — **T4 blocking findings 1-3 are real, share one cause, and are very hard to reach.** `crates/custodian/src/vacated.rs:162-170`.
  - **Cause:** when the store also refuses the *standing settlement record*, `owe` neither requires it nor writes its own.
  - **Reproduced for both movers:** the mark and the record are both refused, and between the adoption's reads and its commit the mark is replaced by an old one and the record is deleted. The move lands with no debt recorded, and the fragment is gone 1 ms later.
  - **Reach:** it needs a rollback that left a record on a named position, that record and the mark both oversized, and both changed inside one commit window. No shipped store refuses values yet.
  - **Decision:** accept or defer it with a tracking issue, or withhold the move when the *record* is refused. Overwriting the record breaks ADR-0045 decision 3. Withholding is what #1281 rejected for the mark, so this should not be left to the builder.

## Attempted and not refuted

- **T4 blocking finding 4** (operation budget, `crates/custodian/src/premark.rs:640`) looks overstated as a defect of this diff. By my count the ordinary path already sends 4 operations per moved fragment plus 3, so the base passes 500 at 125 fragments. The patch adds a fifth for an undecodable mark, which lowers that to 100. No mover checked `MAX_BATCH_OPS` before. Reaching it needs one chunk that moves 100 fragments at once.
- **Red to green.** I re-ran the new test file with the patch: 10 of 10 pass. The frozen `C4-verify` log shows 6 of 10 red on base, on grace, leftover-row and answer assertions rather than build errors. The tests drive the real `reconcile_step`.
- **Carry-forward 1 (undecodable marks).** Closed. Treating an undecodable mark as readable again fails 8 tests.
- **Carry-forward 2 (the GC-overlap simulation arm).** Closed. On base production code, with the mark replaced, 133 of 768 GC-overlap runs go red where the same run without GC is green. With the mark cleared, the arm finds nothing beyond what the run without GC finds. With the patch, the grace property passed 200 seeds. The coverage leg did not finish in my time limit at 200 seeds, but it passed in `C4-ci`.
- **Carry-forward 3 (GC's answers).** Closed. Removing `settled.any`, `settlement_held` or `settled.waiting` each fails leg (g).
- **The three GC delete paths.** Removing any of these fails a test: `require_absent` on the reclaim swap, the record check on a resumed reclaim, or either keyed read on the expired-lease path.
- **Moves back to the position.** Removing the record's delete from the committed or the staged pre-mark fails a test. So does removing the placement or record precondition from settling.
- **Remaining survivors.** Dropping the `stands` re-check in `settle` passes the custodian tests I ran against it, but the simulation catches it. Dropping `require_absent` in `owe` (`crates/custodian/src/vacated.rs:159`) also survives those tests. I found no writer that could exploit it.
- **By reading only:** the paged walk's cursor and termination, a stalled GC pass acting on an old window, a position vacated twice with identical record bytes, and a restored image that carries a record. I found no failure beyond what a restored mark already does today.

<!-- pdca:leaf-complete -->
