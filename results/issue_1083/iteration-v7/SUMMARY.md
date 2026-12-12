# Result — issue 1083 / orphan-identity-cleanup-gate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: GC stops trusting a fragment's `orphan:` mark to name the event that last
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
- Success criterion: A NEW test file, `crates/custodian/tests/orphan_identity_cleanup.rs`.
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (60 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.4% — 970 of 1027 instrumentable changed lines executed (floor 80%); 1027 of 5124 changed lines were ins
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.67s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1083: the orphan-identity cleanup fixes the reproduced premature-GC defect; mutation evidence and deployment fitness remain for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader-grace safety, restore invalidation, convergence bounds and the accepted exclusions are explicit and falsifiable (`brief.md:283`, `brief.md:329`, `brief.md:528`). |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution reclaimed fragments that the flat and segmented Complete cases required retained; 59 of 60 tests failed at runtime, rather than failing to compile (`reviewer-red-green.log:234`, `reviewer-red-green.log:346`, `reviewer-red-green.log:608`). |
| C3 Change | PASS | Marked reclamation now depends on current certification and its grace delay, with cleanup reachable despite reaper refusal; the scoped change addresses the demonstrated loss path (`crates/custodian/src/orphan_identity.rs:501`, `crates/custodian/src/gc.rs:704`, `crates/custodian/src/reconciliation.rs:216`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 60/60 regression passes; all 42 cleanup unit tests and both TiKV feature checks also pass; the full independent CI run has the missing-gitlink target caveat detailed below, while frozen CI passed (`reviewer-red-green.log:716`, `reviewer-ci.log:1725`, `reviewer-tikv.log:205`, `gate-logs/C4-ci.log:5509`). |
| C5 Causal adequacy | NEEDS-HUMAN | Assess the scheduled settled-round mutation results before accepting mutation coverage — `C5-mutants` remains pending with no log, so surviving mutants cannot be adjudicated from this round's evidence; the independent regression supports the stated cause (`check-gates.json:66`, `reviewer-red-green.log:716`). |
| T1 Structure | PASS | The cleanup respects the metadata trait boundary and uses the shared committed-map resolver, preserving the existing validation authority (`crates/custodian/src/orphan_identity.rs:1339`, `crates/custodian/src/orphan_identity.rs:1345`). |
| T2 Shape | PASS | Strict record decoding, exact-byte drop guards and distinct lap incarnations protect persisted progress and certification across replacement laps and restores (`crates/custodian/src/orphan_identity.rs:268`, `crates/custodian/src/orphan_identity.rs:343`, `crates/custodian/src/orphan_identity.rs:696`, `crates/custodian/src/orphan_identity.rs:1736`). |
| T3 Runtime | PASS | Window-bounded retained indexes, paged class reads and budgeted drops support the stated convergence model; the increasing-namespace, backlog and staged-namer tests passed (`crates/custodian/src/orphan_identity.rs:1004`, `crates/custodian/src/orphan_identity.rs:1764`, `reviewer-ci.log:1787`). |
| T4 Contribution | PASS | All 25 affected paths were checked against remote base history and closed/unmerged PRs; no duplicate cleanup was found, and the living runtime description covers the new persisted state and operating cost; contribution drafting is separately N/A until publish (`reviewer-prior-art.log:1`, `docs/design/architecture/06-runtime-view.md:92`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Earlier-window blocks, repeated-restore races and complete exported damage counts have direct passing regressions; no remaining implementation concern was grounded, and the tracked #660/#1085 exclusions remain settled (`crates/custodian/src/orphan_identity/tests.rs:1557`, `crates/custodian/tests/orphan_identity_cleanup.rs:3967`, `crates/custodian/tests/orphan_identity_cleanup.rs:3471`, `brief.md:408`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment-wide pause in marked GC, repeated full reference scans during cleanup and operator intervention for blocking records — the tests establish behavior, not acceptable fleet-scale maintenance cost (`brief.md:412`, `docs/design/architecture/06-runtime-view.md:92`). |

No grounded implementation defect was found. Three evidence groups support that judgment:

- **The production regression distinguishes the fix.** I stashed the tracked changes in the disposable target while retaining the added integration test, ran `cargo test --locked -p wyrd-custodian --test orphan_identity_cleanup`, restored the stash, and reran the same command. The results were 1 passed/59 failed before the fix and 60 passed/0 failed afterward. G1 and both G2 failures explicitly report reclaimed fragments (`reviewer-red-green.log:234`, `reviewer-red-green.log:346`, `reviewer-red-green.log:373`). Reverse-application checking confirms the supplied patch remains intact, and no reviewer stash remains (`reviewer-target-state.log:17`).
- **The safety and convergence cases execute.** The independent CI run passed all 42 cleanup unit tests, including early-window block persistence, bounded auxiliary indexes and repeated-restore lap replacement, plus the 60 integration tests (`reviewer-ci.log:1725`, `reviewer-ci.log:2142`). The existing custodian DST campaign finished with 56 passed and one ignored (`reviewer-ci.log:4887`). Newly seeded cleanup DST remains the explicitly settled #660 deferral, not an additional finding. The C5 symptom-guard rule does not fire: the gate represents the durable migration prerequisite, rather than probing an expected capability to conceal a load-time side effect (`crates/custodian/src/orphan_identity.rs:496`).
- **The outstanding evidence limits are explicit.** Independent `cargo xtask ci` exited 1 because the harness's synthetic repository lacks the `.github/advisory-db` gitlink. This causes both the index-pin test failure and the advisory preparation failure (`reviewer-ci.log:4282`, `reviewer-ci.log:4967`; the unchanged test requires that entry at `xtask/tests/advisory_db.rs:65`). This is a target-copy caveat, not a patch defect or a claimed green rerun. The frozen original-worktree log shows the actual pinned advisory checks passing and the complete CI gate succeeding (`gate-logs/C4-ci.log:4802`, `gate-logs/C4-ci.log:4826`, `gate-logs/C4-ci.log:5509`).

Gate evidence not independently reproduced is adjudicated as follows:

- **C4-diff-cov — PASS from frozen evidence:** 970/1027 instrumentable changed lines executed, 94.4%, with 617 tests; 4097 changed lines were unscored. This is executed-line coverage, not proof of every branch or invariant (`gate-logs/C4-diff-cov.log:1162`). The instance-scoped scoring wrapper is outside the supplied target.
- **T4-batch-review — PASS from frozen evidence:** three completed review passes, zero blocking or rejected findings (`gate-logs/T4-batch-review.log:10`). This report supplies an independent source review; it does not claim to rerun that external orchestration.
- **T4-contribution — N/A:** `pr-description.md` is intentionally drafted after Check; the substantive artifact audit must rerun at publish (`gate-logs/T4-contribution.log:10`). There is no missing-artifact finding.
- **C5-mutants — NEEDS-HUMAN:** the row is pending for the settled round and supplies no `log`; its instance-scoped `scripts/mutants-in-diff` wrapper is not among the inputs. No mutation verdict is claimed, and no implementation defect is inferred (`check-gates.json:66`).

The brief's external-tool requirements are supported by actual execution: independent spelling, docs lint and rendering/link audit completed (`reviewer-ci.log:4`), and both TiKV crate/server feature compilations exited 0 (`reviewer-tikv.log:104`, `reviewer-tikv.log:205`). The frozen log independently records the docs checks too (`gate-logs/C4-ci.log:11`). No service-topology claim is substituted for these build checks.

Prior-art searches used the exact affected paths against source base `be363dbddca08ec8317ca83706f9438941e78adb`, avoiding dependence on the synthetic target's single-commit history. The only closed/unmerged path match was the earlier segmented-map PR [#647](https://github.com/getwyrd/wyrd/pull/647); the merged GC and retirement precedents are recorded in `reviewer-prior-art.log:87`. The unpublished predecessor attempts remain documented in `brief.md:496`. Source citations above are relative to `$PDCA_TARGET`; evidence-file citations are relative to this review directory. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would complement deployment validation for this custodian change, without reopening the accepted scope deferrals.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup and gate)

Lens: refute the red→green evidence, the fix, and the verdict. Two findings hold up. The first is a fitness-to-purpose gap in D1, confirmed by a probe that uses only production paths. The second is a test gap on the J6a exemption, confirmed by a surviving mutant. Probes and mutants ran on a scratch copy of the target (removed afterwards). Nothing was written to `$PDCA_TARGET`.

## Findings

- NEEDS-HUMAN [human] — **A reaper refusal still stops all marked GC. D1's decoupling only holds while no mark sits under a leftover `part:` record.** The cleanup now runs whatever `reap()` answered (`crates/custodian/src/reconciliation.rs:216-217`). But any mark that a staged record names blocks the lap (`crates/custodian/src/orphan_identity.rs:982-984`), and that includes fresh marks, not only stale ones. The records drain is the only thing that removes a published upload's `part:` records, and it runs inside the retirement leg, which is still behind `if reap(...)` (`reconciliation.rs:189-190`). So under a sustained refusal, that block never clears. **Concrete failing case** (production paths only, no planted marks): (1) commit a plain object with `commit_create` and publish a one-chunk upload with the production `complete_upload`; (2) make the reaper refuse, as in D1's `hold_drain(true)`; (3) delete both objects with the production inline `unlink`; (4) run 20 full passes, advancing the clock one grace window after each. **Observed:** no marker is ever written, the plain object's fragment is never reclaimed, and every lap blocks on the completed upload's `part:…:1` record. **Control** (same store, no refusal): the marker is written on step 1 and the plain fragment is reclaimed. This is the outcome the iteration-2 sign-off rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included", brief *Alternatives considered*). It hits whenever the marker is not valid: at first deploy, and after every restore. The existing test `j3b_j3c_a_published_part_blocks_until_its_records_drain` already shows the mechanism: it certifies only after `hold_drain(false)` (`crates/custodian/tests/orphan_identity_cleanup.rs:1725`). Two claims are therefore unwarranted. The docs line "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`; brief Production reach (d)) is not true. The docs' "clears without a human once the drain retires that part record" (same line) is true only while the reaper accepts. The docs also call the blocking case "a stale record an upload's staged parts still name", but a fresh delete mark blocks just the same. The fix needs a design decision, because it bends the brief's "named by any staged record ⇒ block" rule (J3b). Options include: run the `retire:records:` parts drain whatever the reaper answers (it writes no profile-sized multipart records); exempt `part:` records that a pending `retire:records:` obligation owes when the committed map names the same position; or state the dependency plainly in the docs and in D1.

- NEEDS-HUMAN [impl] — **The J6a exemption's "other upload" boundary has no test.** `owes()` exempts a staged record only if it belongs to the mark's own upload (`crates/custodian/src/orphan_identity.rs:1663-1665`). I removed that check, so every upload's part `n` counts as owed by a `{parts: {n}}` or `{parts: all}` payload. All 42 `orphan_identity::tests` unit tests and all 60 `tests/orphan_identity_cleanup.rs` tests still pass. The brief requires "every other staged record, of the same upload **or not**, still blocks" (Design, *Precedence*). `j6a_the_own_obligation_exemption_is_exact` (`orphan_identity_cleanup.rs:2390`) covers only the same-upload, other-part case. Under the mutant: a structured mark whose own obligation is upload B's `{parts: {1}}`, on a position that upload A's part 1 also names, is **left** instead of blocked. The lap certifies, and once A's object is later superseded by a Complete, GC judges that mark by its old stamp after B's obligation is gone (the G2 defect class). Reaching it needs two uploads' records naming one chunk, which is damage-only, so this is low priority. Add one case: A's `part:…:1` and B's `{parts: {1}}` own obligation on the same position, expect `SharedWithOwnObligation` naming A's part record, and no marker.

## Claims checked and not refuted

- **Red→green evidence (C4-verify).** G1 and both G2 legs fail on the base for the right reason ("… was reclaimed", `gate-logs/C4-verify.log`). They drive production `commit_create`/`unlink`/`complete_upload` and `reconcile_step`, not a copy of production code. One caveat on the gate row: "60 test(s) ran red" is really 59 failed and 1 passed (`d2_…`, as D2 intends). Most of the 59 fail on the generic "no marker within N steps" precondition, not on their own property. So per-leg discrimination rests on the mutation reds in `build-notes.md` (withheld from me) and on C5, which is still pending. My four spot mutants back that up for three of them: the whole-chunk "other obligation" flag, the lap's generation filter, and the own-obligation unowed search were each killed.
- **Coverage misses** (`gate-logs/C4-diff-cov.log`: the mid-ledger lap write `orphan_identity.rs:723-729`, staged overflow `:863-864`, NoPosition `:1094-1105`, the `{session}` residue exemption `:1667`). These are artifacts of measuring only the integration file. The unit tests cover them (`windows_of_two`, `p2_many_staged_namers…`, `w2_…`, `j6_another_obligation_owing_only_parts_or_only_the_residue…`).
- **Read order and torn reads** (staged → committed → obligations): I tried part commit, publication, supersede, unlink, the records drain, the bytes drain's re-stamp, repair or evacuation repoints, and the staged re-place. Each either moves along the read order or writes a fresh mark in the same commit. The staged re-place deletes its pre-mark at adoption (`reconstruction/staged.rs:30-31`). Could not refute.
- **Inode-state filter**: same as GC's (`gc.rs:1304`). **Copy aliasing chunks**: refused at the gateway (`gateway-s3/src/dispatch.rs:190-195`). Could not refute.
- **The J5a grace argument across a multi-pass lap.** A `reclaiming` mark judged "pending-only" at pass *k* means the supersede came before pass *k*, which comes before certification. No lap runs while the gate is open (`run` returns `Satisfied` on a valid, not-ahead marker; an ahead marker keeps the gate closed). Could not refute.
- **Marker validity across restores**, including the same image twice. Any marker in an image names a fence generation no newer than the image's own, and `open_generation` always opens a newer one. The lap incarnation covers a pass in flight. Could not refute, assuming a full-store restore and the post-restore pass that the runbook requires.
- **The drop batch envelope.** The lap-record precondition's bytes are not counted (`orphan_identity.rs:1764-1772`), but `MAX_BATCH_BYTES` is half of `E_TX_BYTES` (`core/src/multipart/knobs.rs:210`), so this does not fail.
- **The segmented obligation gap.** A missing middle `seg:` record is not detected, but the obligation names only the group (`core/src/multipart/retire.rs:300-305`), so the drain has the same blind spot. This is on the base, not this diff.
- The expired-lease arm (`deferred: #1085`) and seeded DST (`deferred: #660`) are settled deferrals and are not raised here.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the patch against the read-only target source, the brief, and frozen gate evidence, including cleanup ordering, conditional drops, lap/restore guards, bounded state, and test changes. Gates were not rerun; the supplied evidence reports passing CI, red-to-green verification, and 94.4% instrumentable diff coverage. Explicitly deferred scope was not reopened.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, restore-fencing state and audit telemetry. Boundaries: custodian (L4), metadata/coordination (L4/L5), and D-server deletion authority.

No diff-scoped security findings. The patch strengthens the premature-GC defence.

- `crates/custodian/src/gc.rs:701` and `crates/custodian/src/orphan_identity.rs:496`: marked reclamation fails closed without a valid, current-generation marker and its additional grace period. Conditional mark deletion and certification retain exact-byte guards, including the lap incarnation (`crates/custodian/src/orphan_identity.rs:636`, `:696`, `:1736`). These reinforce **§14.5 Premature GC** and preserve atomic metadata updates under **§14.5 Torn write / half-commit observable**.
- `crates/custodian/tests/orphan_identity_cleanup.rs:1112`, `:2493`, `:3749`, `:3967` and `crates/custodian/src/orphan_identity/tests.rs:1557`: assertions cover reader grace, racing unreference, restore invalidation, repeated-clock lap replacement and blocks carried across windows (**§14.6–§14.7 Premature GC**). Frozen CI evidence records the new integration suite's 60 tests passing. Seeded cleanup DST remains explicitly deferred to #660; expired-pending protection remains deferred to #1085, so neither is re-raised.
- `crates/custodian/Cargo.toml:35`: the dependency change promotes already-used workspace dependencies; it introduces no new package, feature, build script or CI action (**§14.5 Supply-chain compromise**).

Reading-only review of the supplied diff, brief, frozen gate evidence and target source; no build or test suite was run.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Assess the scheduled settled-round mutation results before accepting mutation coverage — `C5-mutants` remains pending with no log, so surviving mutants cannot be adjudicated from this round's evidence; the independent regression supports the stated cause (`check-gates.json:66`, `reviewer-red-green.log:716`).
- [ ] Validation — fitness-to-purpose — Accept the deployment-wide pause in marked GC, repeated full reference scans during cleanup and operator intervention for blocking records — the tests establish behavior, not acceptable fleet-scale maintenance cost (`brief.md:412`, `docs/design/architecture/06-runtime-view.md:92`).
- [ ] **A reaper refusal still stops all marked GC. D1's decoupling only holds while no mark sits under a leftover `part:` record.** The cleanup now runs whatever `reap()` answered (`crates/custodian/src/reconciliation.rs:216-217`). But any mark that a staged record names blocks the lap (`crates/custodian/src/orphan_identity.rs:982-984`), and that includes fresh marks, not only stale ones. The records drain is the only thing that removes a published upload's `part:` records, and it runs inside the retirement leg, which is still behind `if reap(...)` (`reconciliation.rs:189-190`). So under a sustained refusal, that block never clears. **Concrete failing case** (production paths only, no planted marks): (1) commit a plain object with `commit_create` and publish a one-chunk upload with the production `complete_upload`; (2) make the reaper refuse, as in D1's `hold_drain(true)`; (3) delete both objects with the production inline `unlink`; (4) run 20 full passes, advancing the clock one grace window after each. **Observed:** no marker is ever written, the plain object's fragment is never reclaimed, and every lap blocks on the completed upload's `part:…:1` record. **Control** (same store, no refusal): the marker is written on step 1 and the plain fragment is reclaimed. This is the outcome the iteration-2 sign-off rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included", brief *Alternatives considered*). It hits whenever the marker is not valid: at first deploy, and after every restore. The existing test `j3b_j3c_a_published_part_blocks_until_its_records_drain` already shows the mechanism: it certifies only after `hold_drain(false)` (`crates/custodian/tests/orphan_identity_cleanup.rs:1725`). Two claims are therefore unwarranted. The docs line "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`; brief Production reach (d)) is not true. The docs' "clears without a human once the drain retires that part record" (same line) is true only while the reaper accepts. The docs also call the blocking case "a stale record an upload's staged parts still name", but a fresh delete mark blocks just the same. The fix needs a design decision, because it bends the brief's "named by any staged record ⇒ block" rule (J3b). Options include: run the `retire:records:` parts drain whatever the reaper answers (it writes no profile-sized multipart records); exempt `part:` records that a pending `retire:records:` obligation owes when the committed map names the same position; or state the dependency plainly in the docs and in D1.
- [ ] **The J6a exemption's "other upload" boundary has no test.** `owes()` exempts a staged record only if it belongs to the mark's own upload (`crates/custodian/src/orphan_identity.rs:1663-1665`). I removed that check, so every upload's part `n` counts as owed by a `{parts: {n}}` or `{parts: all}` payload. All 42 `orphan_identity::tests` unit tests and all 60 `tests/orphan_identity_cleanup.rs` tests still pass. The brief requires "every other staged record, of the same upload **or not**, still blocks" (Design, *Precedence*). `j6a_the_own_obligation_exemption_is_exact` (`orphan_identity_cleanup.rs:2390`) covers only the same-upload, other-part case. Under the mutant: a structured mark whose own obligation is upload B's `{parts: {1}}`, on a position that upload A's part 1 also names, is **left** instead of blocked. The lap certifies, and once A's object is later superseded by a Complete, GC judges that mark by its old stamp after B's obligation is gone (the G2 defect class). Reaching it needs two uploads' records naming one chunk, which is damage-only, so this is low priority. Add one case: A's `part:…:1` and B's `{parts: {1}}` own obligation on the same position, expect `SharedWithOwnObligation` naming A's part record, and no marker.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [ ] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
- [ ] **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — **The J6a exemption's "other upload" boundary has no test.** `owes()` exempts a staged record only if it belongs to the mark's own upload (`crates/custodian/src/orphan_identity.rs:1663-1665`). I removed that check, so every upload's part `n` counts as owed by a `{parts: {n}}` or `{parts: all}` payload. All 42 `orphan_identity::tests` unit tests and all 60 `tests/orphan_identity_cleanup.rs` tests still pass. The brief requires "every other staged record, of the same upload **or not**, still blocks" (Design, *Precedence*). `j6a_the_own_obligation_exemption_is_exact` (`orphan_identity_cleanup.rs:2390`) covers only the same-upload, other-part case. Under the mutant: a structured mark whose own obligation is upload B's `{parts: {1}}`, on a position that upload A's part 1 also names, is **left** instead of blocked. The lap certifies, and once A's object is later superseded by a Complete, GC judges that mark by its old stamp after B's obligation is gone (the G2 defect class). Reaching it needs two uploads' records naming one chunk, which is damage-only, so this is low priority. Add one case: A's `part:…:1` and B's `{parts: {1}}` own obligation on the same position, expect `SharedWithOwnObligation` naming A's part record, and no marker.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
