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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (45 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.3% — 911 of 998 instrumentable changed lines executed (floor 80%); 998 of 3110 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.76s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1083: prevent stale orphan marks from authorizing early garbage collection until a durable, restore-aware cleanup certifies their identity.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, cleanup completion, restore invalidation and reaper-independent dispatch have explicit falsifiable criteria and settled scope (brief.md:44, brief.md:329). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new test produced 44 assertion failures, including premature reclamation after Complete; the test compiled against the base (reviewer-red.log:223, reviewer-red.log:346). |
| C3 Change | PASS | The change reaches the deployed reconciliation path and updates the living description of its persisted records and operational costs (crates/custodian/src/reconciliation.rs:217, docs/design/architecture/06-runtime-view.md:92). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 45/45 integration tests passing; frozen CI and coverage pass, and both TiKV builds pass independently; the local full-CI gitlink caveat is isolated below (reviewer-green.log:52, gate-logs/C4-ci.log:5465, reviewer-tikv.log:201). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Prevent an obsolete pass from certifying a replacement lap when the clock repeats — the reproduced ABA race reopens GC over unjudged restored marks and violates reader grace; fix F1 (crates/custodian/src/orphan_identity.rs:581, crates/custodian/src/orphan_identity.rs:643). |
| T1 Structure | PASS | Cleanup uses the existing metadata, resolver and clock seams; its records are disjoint from reference scans and its errors do not skip earlier maintenance legs (crates/custodian/src/orphan_identity.rs:150, crates/custodian/src/orphan_identity.rs:162, crates/custodian/src/reconciliation.rs:217). |
| T2 Shape | PASS | Canonical record decoding, bounded retained indexes and bounded diagnostics have direct passing unit coverage; the previous unbounded accumulators are removed (crates/custodian/src/orphan_identity.rs:326, crates/custodian/src/orphan_identity/tests.rs:711, crates/custodian/src/orphan_identity/tests.rs:770). |
| T3 Runtime | FAIL | A repeated-clock restore interleaving actually deletes a fragment immediately after a new Complete supersedes it, before the drain or a fresh grace window; this is F1, not a second defect (crates/custodian/src/orphan_identity.rs:654, reviewer-aba.log:3). |
| T4 Contribution | FAIL | The frozen batch review has unresolved findings; its two reports consolidate into independently reproduced F1, while the contribution-artifact audit is N/A until publish (gate-logs/T4-batch-review.log:13, gate-logs/T4-contribution.log:10). |
| T5 Judgment | PASS | Affected-path merged history and closed/unmerged work were checked; the accepted #1085 and #660 deferrals remain settled, and this review adds no scope change (reviewer-prior-art.json:2, brief.md:496, crates/custodian/src/orphan_identity.rs:93). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | After F1 is corrected, accept the rollout cost of stopping marked reclamation until cleanup plus one grace window, with a namespace scan per cleanup pass and the same pause after restore — deployment capacity and recovery expectations determine fitness (docs/design/architecture/06-runtime-view.md:92). |

**One P1 implementation defect remains: F1, repeated timestamps recreate a lap's compare-and-swap identity.** The ordinary red→green suite succeeds, but an additional executable interleaving demonstrates premature reclamation. This is an advisory judgment; the harness owns acceptance.

`Lap::begin(generation, now_millis)` at `crates/custodian/src/orphan_identity.rs:581` can reproduce exactly the bytes an older pass holds. The marker commit requires those lap bytes and the fence bytes (`crates/custodian/src/orphan_identity.rs:641`), both of which can repeat after restoring the same backup. A replacement lap can therefore satisfy an obsolete pass's guard before it has examined any restored marks.

The independent reproduction extends the supplied real-redb fixture in a separate scratch test, leaving submitted source unchanged (`reviewer-aba.rs:2964`):

1. Write a committed object with a stale mark, take a backup, restore it, and pause the first cleanup immediately before certification, after it has dropped the mark.
2. Restore the same backup again. Start another production `reconcile_step` at the same clock reading and interrupt its first orphan-page read, after it has committed its new lap record.
3. Resume the old marker commit. Both laps have `fence=1 started=10000000 clean=yes after=head`; the commit succeeds while the restored stale mark remains.
4. Advance to the marker's grace boundary, supersede the object through production Complete, and run GC before the drain without advancing time again. Fragment `(server 0, chunk 51500, index 0)` is reclaimed, failing the reader-grace assertion (`reviewer-aba.log:3`, `reviewer-aba.log:6`).

Run the retained reproduction with `./reviewer-aba-test --exact reviewer_repeated_clock_restore_preserves_reader_grace --nocapture`. The existing restore test stops after the second restore and never starts a replacement lap before resuming the old commit (`crates/custodian/tests/orphan_identity_cleanup.rs:2793`), so it misses this case. Give each lap an incarnation that cannot be recreated merely by repeating the clock and restored fence; add regressions covering obsolete marker and progress commits. The two batch-review reports at `gate-logs/T4-batch-review.log:13` are this same defect and are counted once.

**The verification caveat belongs to the disposable checkout, not the patch.** `git apply --reverse --check ../patch.diff` succeeded, and the tracked fix was restored after the red run. Independent `cargo xtask ci` passed typos, docs lint/render, formatting, clippy, build, cleanup tests, conformance, statics, deployment checks and DST. It exited 1 because the synthetic checkout has no `.github/advisory-db` gitlink: both the index test and advisory-pin step require it (`reviewer-ci.log:4239`, `reviewer-ci.log:4921`; `xtask/tests/advisory_db.rs:65`). No repair to source or Git metadata was attempted. The frozen full-CI log includes successful pinned advisory checks and ends green (`gate-logs/C4-ci.log:4756`, `gate-logs/C4-ci.log:5465`).

The remaining gate evidence is accounted for:

- **C4-verify — PASS:** independent 44-fail/45-pass red→green agrees with the frozen run (`reviewer-red.log:346`, `reviewer-green.log:52`, `gate-logs/C4-verify.log:10`).
- **C4-diff-cov — PASS from frozen evidence:** 911/998 instrumentable changed lines, 91.3%, over 602 tests; 2,112 changed lines were unscored. The instance-scoped wrapper was unavailable here, so this figure was not independently recomputed (`gate-logs/C4-diff-cov.log:1483`).
- **host-tikv — PASS:** independently ran both declared clippy commands, including server `tikv,etcd` selection arms, with the real compiler/toolchain; no alias or shim substituted for a dependency (`reviewer-tikv.log:201`). The brief's typos, renderer and TiKV build dependencies were exercised.
- **T4-contribution — N/A:** `pr-description.md` is absent by design; the substantive artifact check must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants — pending, not a green:** the configuration schedules this campaign for the settled round; this round supplies no mutation result, and none is claimed (`check-gates.json:66`).

**Prior-art checking found no existing orphan-identity cleanup under the new paths.** GitHub history was queried by `gc.rs`, `reconciliation.rs`, `orphan_identity.rs`, the new integration-test path and the runtime document; closed/unmerged work was searched by affected source paths and `orphan_identity`. Results are retained in `reviewer-prior-art.json:2`; they include the earlier closed, unmerged segmented-map proposal [PR #647](https://github.com/getwyrd/wyrd/pull/647). The unpublished rejected attempts and their dispositions are recorded in the supplied brief (`brief.md:496`, `brief.md:775`). Source citations above were checked against `$PDCA_TARGET`; evidence-file citations refer to this review directory. No `INTEGRATION.md` is present in the supplied target.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup and gate)

Advisory only. I re-read the red→green evidence, tried to break the fix, and ran three probes in a
scratch copy of `$PDCA_TARGET`. The probe tests are saved beside this file as
`adversary-probes.patch`; the production source was unchanged for every result reported below.

**The evidence holds.** `gate-logs/C4-verify.log` shows a real base red: 44 of 45 tests fail with
the production code reverted. G1 and G2 fail because GC reclaims the stale-marked fragment through
`reconcile_step` ("(0, FragmentId { chunk: 1000/2000/3000, .. }) was reclaimed"), which is the
production path, not a copy of it. D2 passes on the base, which is expected: it asserts base
behaviour. Two parts of the fix still fail under concrete inputs, and one rule has no test.

- NEEDS-HUMAN [human] — **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
  - Probe `adversary_a_refusing_reaper_still_pins_the_marker`: `rig.session` → `plant_parts` → production `complete_upload` → `hold_drain(true)` (profile mismatch) → production `md::unlink` → 12 full steps, each advancing the clock one grace window. Result: no marker, the `part:` record is still stored, and the lap is blocked on it.
  - Control `adversary_control_without_refusal_the_marker_is_written`: the same sequence without the refusal certifies within 6 steps.
  - D1 (`crates/custodian/tests/orphan_identity_cleanup.rs:1363`) uses only a plain object, so it cannot see this case.
  - The docs claim that "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`) is false here.
  - Without a refusal, the same block clears only when the records drain catches up. On a store where large just-completed objects are often deleted or overwritten, each such block restarts a lap of ⌈L/W⌉ passes. I did not measure that.
  - This needs a design decision, not a test fix. Options: accept it and document that the marker waits on the operator fixing the profile; let the records drain run under a refusal; or narrow the staged rule for a published part's leftover records, which is what iteration 3 rejected.

- NEEDS-HUMAN [impl] — **Confirmed with a reproduction: the batch review's blocking finding is real.** A lap's identity is only (fence generation, start millisecond) (`crates/custodian/src/orphan_identity.rs:581`). A second lap begun in the same millisecond writes byte-identical `LAP_KEY` bytes, so an older in-flight pass's guards pass again.
  - Probe `adversary_same_millisecond_lap_lets_an_old_pass_certify_over_a_restored_stale_mark` (unit test in `orphan_identity/tests.rs`, all passes at `NOW`):
    1. Restore an image holding a committed object with a stale legacy mark.
    2. Pass A begins a lap, drops the stale mark, and reaches its marker commit.
    3. Before that commit lands: restore the same image again (the mark is back, the lap record is gone, the fence bytes are identical). Pass C then begins a lap at the same `NOW` and stops on a transient `inode:` read fault, which leaves its new lap record exactly as begun.
    4. A's marker commit lands: `Marker { fence_generation: Some(1), certified_at_millis: 50000000 }`, with the restored stale mark `b"1"` still on the committed fragment.
  - From there, G2's bug returns: once that object is superseded and the gate is open, the stale mark is judged by its old stamp.
  - This needs a repeated clock reading, from a clock that was set back (the module already handles that case for the marker) or a test clock, plus a pass in flight across a restore. It is narrow, but it contradicts the docs sentence "a second restore of the same backup included" (`06-runtime-view.md:92`) and the module doc at `orphan_identity.rs:109-114`.
  - Fix direction: give each lap an identity that cannot repeat, for example a counter carried forward in the marker or lap record, or a random nonce. Add this probe as the red test.

- NEEDS-HUMAN [impl] — **The "another obligation names it through a staged record" block has no test.** The path at `crates/custodian/src/orphan_identity.rs:1418-1438` (the set at `:1434`) blocks a structured mark when another session obligation of the same upload owes a staged record naming the position. I disabled that `if` in scratch, and all 13 `orphan_identity::tests` and all 45 `tests/orphan_identity_cleanup.rs` tests still passed.
  - J6's "another obligation" leg (`orphan_identity_cleanup.rs:1881`) only exercises the direct generation-obligation path (`orphan_identity.rs:1573`).
  - P2's staged-namer test (`orphan_identity/tests.rs:770`) uses legacy marks, for which this block never changes the verdict.
  - Missing case: a structured mark of `s:U:0 {parts:{1}}` on a position part 1's record names, plus a second obligation `s:U:1 {session, parts: all}` that also owes part 1. The brief's J6 rule says this blocks; with the path removed, it is left and the lap certifies.
  - C5 mutants are deferred to the settled round and would likely flag this too; adding the case now is cheap.

**Attempted to refute, could not:**
- The drop guards. Unlink and overwrite change the mark's bytes. A Complete changes the inode without touching the mark, and that is reported as unsettled, which restarts the lap (`orphan_identity.rs:1720-1735`).
- The staged → committed → obligations reading order against publish, supersede and records-drain moves.
- The gate's placement in `judge` (`crates/custodian/src/gc.rs:711`, `:729-730`).
- Marker validity across restores by fence generation. Generation 0 is refused both by the fence codec and by `Marker::decode`.
- The lap cursor over decimal (non-fixed-width) `orphan_key`s. Resume and cursor both use byte order, so they agree.
- The two clocks feeding `certified_at`. The deployed loop wires one `LoopClock` to both (`crates/server/src/custodian.rs:718-723`).
- Exact-bytes decode→encode for `Marker` and `Lap`.

I did not raise the seeded-DST gap (`// deferred: #660`) or the expired-lease arm (`// deferred: #1085`). The rubric treats both as settled deferrals.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value recreates a lap identity and permits stale certification.** `Lap::begin(generation, now_millis)` can produce byte-identical lap records for different laps. Pause pass A after dropping a stale mark but before its marker commit; restore the same backup again, then let pass B begin at the same `now_millis` and pause before reading its window. The restore reproduces the fence and absent marker, and B reproduces A's lap bytes, so A's guards at `crates/custodian/src/orphan_identity.rs:642` and `crates/custodian/src/orphan_identity.rs:654` succeed even though the restored stale mark remains. After the gate's grace delay, a subsequent Complete supersede can expose that mark to premature reclamation before the drain. Give each new lap an incarnation that cannot repeat merely because the clock repeats, and test this interleaving. The restore test at `crates/custodian/tests/orphan_identity_cleanup.rs:2796` currently leaves the lap absent until A resumes, so it misses the recreation. This is one root cause shared by the two frozen batch-review findings.

No additional reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no builds were rerun or target files modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, and maintenance fencing state; boundaries: L4 metadata → custodian and custodian → D-server deletion authority.

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value can bypass the cleanup's restore fence.** A new lap's identity is its fence generation and `now_millis`; neither distinguishes repeated restores of the same backup with a repeated clock reading. Pause pass A before its marker commit, after it dropped a committed object's stale mark. Restore the same backup again, then let pass B begin at the same `now_millis` and pause or fault it before scanning. B recreates A's exact lap bytes. A's fence, lap and marker preconditions (`crates/custodian/src/orphan_identity.rs:641`, `crates/custodian/src/orphan_identity.rs:654`) now all match, so A certifies although the restored stale mark was never cleaned. After the marker's grace delay, a multipart Complete can supersede that object and GC can reclaim the stale-marked fragment before the new retirement drains, violating reader-safe grace. Use a lap incarnation that cannot be reused across this restart/restore sequence. Extend `crates/custodian/tests/orphan_identity_cleanup.rs:2780` with B's intervening begin and a fixed clock: A must fail certification, and subsequent supersede/GC must retain the fragment. The existing test leaves the lap absent after restore and misses this schedule. Threat model: **§14.5 Premature GC of a still-referenced fragment**, **§14.6–§14.7 Premature GC abuse-case coverage** (ADR-0011).

Read-only review; no builds or tests run. Frozen evidence records CI and all 45 cleanup integration tests passing. The two T4 review entries describe this same lap-identity defect and are consolidated above. Existing deferrals #1085 and #660 are not re-raised.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Prevent an obsolete pass from certifying a replacement lap when the clock repeats — the reproduced ABA race reopens GC over unjudged restored marks and violates reader grace; fix F1 (crates/custodian/src/orphan_identity.rs:581, crates/custodian/src/orphan_identity.rs:643).
- [ ] Validation — fitness-to-purpose — After F1 is corrected, accept the rollout cost of stopping marked reclamation until cleanup plus one grace window, with a namespace scan per cleanup pass and the same pause after restore — deployment capacity and recovery expectations determine fitness (docs/design/architecture/06-runtime-view.md:92).
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [ ] **Confirmed with a reproduction: the batch review's blocking finding is real.** A lap's identity is only (fence generation, start millisecond) (`crates/custodian/src/orphan_identity.rs:581`). A second lap begun in the same millisecond writes byte-identical `LAP_KEY` bytes, so an older in-flight pass's guards pass again.
- [ ] **The "another obligation names it through a staged record" block has no test.** The path at `crates/custodian/src/orphan_identity.rs:1418-1438` (the set at `:1434`) blocks a structured mark when another session obligation of the same upload owes a staged record naming the position. I disabled that `if` in scratch, and all 13 `orphan_identity::tests` and all 45 `tests/orphan_identity_cleanup.rs` tests still passed.
- [ ] `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value recreates a lap identity and permits stale certification.** `Lap::begin(generation, now_millis)` can produce byte-identical lap records for different laps. Pause pass A after dropping a stale mark but before its marker commit; restore the same backup again, then let pass B begin at the same `now_millis` and pause before reading its window. The restore reproduces the fence and absent marker, and B reproduces A's lap bytes, so A's guards at `crates/custodian/src/orphan_identity.rs:642` and `crates/custodian/src/orphan_identity.rs:654` succeed even though the restored stale mark remains. After the gate's grace delay, a subsequent Complete supersede can expose that mark to premature reclamation before the drain. Give each new lap an incarnation that cannot repeat merely because the clock repeats, and test this interleaving. The restore test at `crates/custodian/tests/orphan_identity_cleanup.rs:2796` currently leaves the lap absent until A resumes, so it misses the recreation. This is one root cause shared by the two frozen batch-review findings.
- [ ] `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value can bypass the cleanup's restore fence.** A new lap's identity is its fence generation and `now_millis`; neither distinguishes repeated restores of the same backup with a repeated clock reading. Pause pass A before its marker commit, after it dropped a committed object's stale mark. Restore the same backup again, then let pass B begin at the same `now_millis` and pause or fault it before scanning. B recreates A's exact lap bytes. A's fence, lap and marker preconditions (`crates/custodian/src/orphan_identity.rs:641`, `crates/custodian/src/orphan_identity.rs:654`) now all match, so A certifies although the restored stale mark was never cleaned. After the marker's grace delay, a multipart Complete can supersede that object and GC can reclaim the stale-marked fragment before the new retirement drains, violating reader-safe grace. Use a lap incarnation that cannot be reused across this restart/restore sequence. Extend `crates/custodian/tests/orphan_identity_cleanup.rs:2780` with B's intervening begin and a fixed clock: A must fail certification, and subsequent supersede/GC must retain the fragment. The existing test leaves the lap absent after restore and misses this schedule. Threat model: **§14.5 Premature GC of a still-referenced fragment**, **§14.6–§14.7 Premature GC abuse-case coverage** (ADR-0011).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — C5 Causal adequacy — Prevent an obsolete pass from certifying a replacement lap when the clock repeats — the reproduced ABA race reopens GC over unjudged restored marks and violates reader grace; fix F1 (crates/custodian/src/orphan_identity.rs:581, crates/custodian/src/orphan_identity.rs:643).; **Confirmed with a reproduction: the batch review's blocking finding is real.** A lap's identity is only (fence generation, start millisecond) (`crates/custodian/src/orphan_identity.rs:581`). A second lap begun in the same millisecond writes byte-identical `LAP_KEY` bytes, so an older in-flight pass's guards pass again.; **The "another obligation names it through a staged record" block has no test.** The path at `crates/custodian/src/orphan_identity.rs:1418-1438` (the set at `:1434`) blocks a structured mark when another session obligation of the same upload owes a staged record naming the position. I disabled that `if` in scratch, and all 13 `orphan_identity::tests` and all 45 `tests/orphan_identity_cleanup.rs` tests still passed.; `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value recreates a lap identity and permits stale certification.** `Lap::begin(generation, now_millis)` can produce byte-identical lap records for different laps. Pause pass A after dropping a stale mark but before its marker commit; restore the same backup again, then let pass B begin at the same `now_millis` and pause before reading its window. The restore reproduces the fence and absent marker, and B reproduces A's lap bytes, so A's guards at `crates/custodian/src/orphan_identity.rs:642` and `crates/custodian/src/orphan_identity.rs:654` succeed even though the restored stale mark remains. After the gate's grace delay, a subsequent Complete supersede can expose that mark to premature reclamation before the drain. Give each new lap an incarnation that cannot repeat merely because the clock repeats, and test this interleaving. The restore test at `crates/custodian/tests/orphan_identity_cleanup.rs:2796` currently leaves the lap absent until A resumes, so it misses the recreation. This is one root cause shared by the two frozen batch-review findings.; `crates/custodian/src/orphan_identity.rs:581`: **A repeated clock value can bypass the cleanup's restore fence.** A new lap's identity is its fence generation and `now_millis`; neither distinguishes repeated restores of the same backup with a repeated clock reading. Pause pass A before its marker commit, after it dropped a committed object's stale mark. Restore the same backup again, then let pass B begin at the same `now_millis` and pause or fault it before scanning. B recreates A's exact lap bytes. A's fence, lap and marker preconditions (`crates/custodian/src/orphan_identity.rs:641`, `crates/custodian/src/orphan_identity.rs:654`) now all match, so A certifies although the restored stale mark was never cleaned. After the marker's grace delay, a multipart Complete can supersede that object and GC can reclaim the stale-marked fragment before the new retirement drains, violating reader-safe grace. Use a lap incarnation that cannot be reused across this restart/restore sequence. Extend `crates/custodian/tests/orphan_identity_cleanup.rs:2780` with B's intervening begin and a fixed clock: A must fail certification, and subsequent supersede/GC must retain the fragment. The existing test leaves the lap absent after restore and misses this schedule. Threat model: **§14.5 Premature GC of a still-referenced fragment**, **§14.6–§14.7 Premature GC abuse-case coverage** (ADR-0011).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
