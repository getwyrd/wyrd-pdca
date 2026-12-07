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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (43 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 89.3% — 858 of 961 instrumentable changed lines executed (floor 80%); 961 of 2538 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 5 blocking, 2 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.77s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1083's orphan-identity cleanup and GC gate: the safety regression reproduces red→green, but two unbounded-memory defects need builder iteration.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader-safe reclamation and ledger-bounded completion have explicit, falsifiable acceptance criteria; the required O(window) memory bound is unambiguous (`brief.md:282`, `brief.md:555`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix leaves a compiling suite with 42 failures/1 pass; G1 and both G2 cases observe premature fragment deletion (`reviewer-red.log:244`, `reviewer-red.log:367`, `reviewer-red.log:382`, `reviewer-red.log:476`). |
| C3 Change | PASS | The change stays within cleanup, GC gating, dispatch, compatible test setup and living documentation; deferred routing remains outside this child (`crates/custodian/src/reconciliation.rs:200`, `docs/design/architecture/06-runtime-view.md:92`, `brief.md:328`). |
| C4 Verification (red→green) | PASS | Restoring the exact patch gives 43/43 discriminator tests passing; the custodian suite, server GC suite and relevant checks also pass independently (`reviewer-green-restored.log:51`, `reviewer-roundtrip.log:39`, `reviewer-checks.log:1`); frozen full-CI/coverage evidence is qualified below. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Bound the entire pass state and test that bound—retaining every generation group and every staged occurrence can exhaust memory before certification, preventing the promised exit from stopped marked GC (`crates/custodian/src/orphan_identity.rs:1354`, `crates/custodian/src/orphan_identity.rs:1080`); F1/F2 below. |
| T1 Structure | PASS | Cleanup remains on the traits/core seams and uses the shared segmented-map resolver, preserving backend independence and existing corruption checks (`crates/custodian/src/orphan_identity.rs:117`, `crates/custodian/src/orphan_identity.rs:1138`); repository guards pass (`reviewer-guards.log:17`). |
| T2 Shape | PASS | Canonical marker/lap decoding and exact-byte conditions protect persisted-state interpretation and concurrent writes; corresponding codec/race tests pass (`crates/custodian/src/orphan_identity.rs:231`, `crates/custodian/src/orphan_identity.rs:282`, `crates/custodian/src/orphan_identity.rs:554`, `crates/custodian/src/orphan_identity.rs:1527`). |
| T3 Runtime | FAIL | Memory depends on retirement-backlog size even with zero marks, and on repeated staged references with one mark, violating the fixed-window runtime contract (`crates/custodian/src/orphan_identity.rs:839`, `crates/custodian/src/orphan_identity.rs:1354`, `brief.md:559`). |
| T4 Contribution | FAIL | The frozen batch review remains red on independently grounded memory defects; its duplicate reports reduce to F1/F2, while its DST objection is already deferred to #660 (`gate-logs/T4-batch-review.log:13`, `brief.md:407`); contribution-artifact auditing is N/A until publish. |
| T5 Judgment | PASS | The protocol gate addresses unproven mark identity, rather than probing an assumed capability; certification and grace use the lifecycle clock, and the explicit #1085/#660 deferrals remain settled (`crates/custodian/src/orphan_identity.rs:384`, `crates/custodian/src/orphan_identity.rs:562`, `brief.md:407`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment/restore cost of suspending all marked reclamation until certification plus one grace window, repeated full reference scans, and operator repair for blocking records—these affect capacity and recovery operations beyond the passing fixtures (`docs/design/architecture/06-runtime-view.md:92`). |

Source citations resolve inside `$PDCA_TARGET`; evidence citations resolve in this review directory. The supplied target is usable: the three added source/test files match `patch.diff` exactly, and the pinned Rust 1.96.0 red→green run compiled both states. The stash round trip restored the tracked diff, status and untracked input bytes exactly (`reviewer-roundtrip.log:39`). No implementation changes were made.

1. **F1 — Bound retained segment-group identities across the pass.** `Reading.groups` retains one owned `SegmentGroup` for every distinct segmented retirement obligation (`crates/custodian/src/orphan_identity.rs:841`, `crates/custodian/src/orphan_identity.rs:1354`). The pass reads obligations even when its mark window is empty (`crates/custodian/src/orphan_identity.rs:512`), and insertion precedes any check that the group's chunks intersect that window (`crates/custodian/src/orphan_identity.rs:1399`). Consequently N distinct pending groups retain N entries with W = 0. A large legitimate retirement backlog therefore defeats the promised O(W) memory bound and can stop the custodian before it opens the GC gate. Replace the unbounded history with a bounded strategy that preserves conservative handling and the read bound; add a regression measuring total retained pass state with increasing distinct groups and an empty or fixed-size window.

2. **F2 — Stop indexing staged occurrences after their evidence is capped.** `Evidence::add_staged` retains two namers plus one overflow key (`crates/custodian/src/orphan_identity.rs:702`), but `name_staged` unconditionally appends the position to `by_upload` afterward (`crates/custodian/src/orphan_identity.rs:1073`). N independently encountered staged records naming one marked position therefore retain N positions; different uploads also grow the map after overflow already makes the verdict blocking. Session obligations additionally clone and traverse those entries (`crates/custodian/src/orphan_identity.rs:1275`). Index only bounded retained evidence, including a bound across uploads. The current P2 assertion counts only `judged.evidence.retained()` and cannot detect either F1 or F2 (`crates/custodian/src/orphan_identity/tests.rs:569`); extend it to include the indexes and repeated staged namers.

These are source-grounded retention defects, not measured out-of-memory incidents. The batch log reports the same defects multiple times; they are two issues, not four. The seeded-DST objection is not renewed: the brief explicitly settles it through #660, as required by the standing reviewer protocol. The expired-lease interaction likewise remains the tracked #1085 deferral (`brief.md:407`, `crates/custodian/src/orphan_identity.rs:1537`).

Independent verification passed: 583 custodian tests, zero failures, one ignored test; 17 server GC tests; formatting; custodian all-target clippy; spelling; documentation lint/render/link audit; repository hygiene guards; the mutable-statics scanner; and 11 conformance vectors. Both TiKV feature-check commands also completed successfully. Commands and outputs are preserved in `reviewer-checks.log:1`, `reviewer-tests.log:1`, `reviewer-server-gc.log:196`, `reviewer-prose-checks.log:1`, `reviewer-tikv.log:132` and `reviewer-tikv.log:287`. `ci-dry-run` executed its repository guards only; its printed workspace build/test commands are not claimed as independent runs.

| Frozen gate | Verdict | Evidence and limits |
|-------------|---------|---------------------|
| C4-ci | PASS | Full captured CI runs prose checks, fmt/clippy/build/tests, dependency checks, conformance and DST, ending successfully (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4645`, `gate-logs/C4-ci.log:5357`); full workspace CI was not independently repeated. |
| C4-verify | PASS | The frozen 43-test green and 42-failure red match the independent stash/reapply run (`gate-logs/C4-verify.log:10`, `gate-logs/C4-verify.log:344`, `reviewer-green-restored.log:51`). |
| C4-diff-cov | PASS | Captured measurement reports 858/961 instrumentable changed lines, 89.3%; 1,577 changed lines are unscored and the log describes generous scoring of some existing suites (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1697`). Coverage was not independently remeasured and does not establish the missing memory bound. |
| C5-mutants | N/A | Scheduled for the settled round, currently pending; no mutation result is supplied or claimed (`check-gates.json:65`). |
| T4-batch-review | FAIL | Captured findings include F1/F2, duplicates, and the already-deferred #660 objection; only F1/F2 survive this independent adjudication (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | The artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both required feature compilations finish in the frozen log and independently (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`, `reviewer-tikv.log:132`, `reviewer-tikv.log:287`). |

The brief's external dependencies are discharged for the stated checks: spelling and docs rendering ran independently, and actual TiKV feature compilation ran. No missing-tool, shim, or substitute-topology result is being passed off as verification. These results establish the in-process criterion, not a live-service recovery campaign. Tier-1/Tier-2 custodian recovery observation is a warranted non-gating follow-up under `AGENTS.md:78`.

The prior-art check ran by affected path. Independent GitHub history queries covered `crates/custodian/src/gc.rs`, `crates/custodian/src/reconciliation.rs` and the new `crates/custodian/src/orphan_identity.rs` (no merged history for the new file). Closed/unmerged searches by the first two paths found [PR #647](https://github.com/getwyrd/wyrd/pull/647); its changed-file list confirms both paths and its metadata confirms it closed unmerged. Results are saved in `reviewer-prior-art.json:1`, `reviewer-prior-art.json:196` and `reviewer-prior-art.json:207`. The brief separately records the unpublished rejected attempts and their dispositions (`brief.md:495`); their withheld builder notes were not accessed.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 / orphan-identity-cleanup-gate

Advisory only. Grounded on the target at `$PDCA_TARGET` (patch applied in its working tree). I
re-ran the proof in a scratch copy: green is 43/43 in `tests/orphan_identity_cleanup.rs` and 9/9
in the inline `orphan_identity::tests`. On the base, the frozen C4-verify log shows 42 of 43
legs red. I also ran two probes of my own, both red on this patch. Each is quoted below.

## Findings

- NEEDS-HUMAN [impl] — **T2 does not hold when the fence generation repeats: restoring the same backup twice lets an in-flight certification land.**
  - Where: `crates/custodian/src/orphan_identity.rs:554-557` (every lap-state and marker write requires only the fence record's bytes, the lap record and the marker as read) and `:567-572` (the marker commit). The fence record is just `{generation, complete}` (`crates/core/src/multipart/fence.rs:35-38`). `FenceGeneration::next` derives the new generation from the image's own record with no nonce (`fence.rs:44-55`, called by `crates/custodian/src/restore.rs:918-934`). So any two restores from backups taken at the same generation write byte-identical fence records. The common case is restoring the same old backup twice.
  - Failing case (probe run on this patch):
    1. A backup has a committed object, a legacy mark `1000` on one of its fragments, no fence record, no marker and no lap record.
    2. Restore #1 of that backup, then the production post-restore pass: the fence is `{"generation":1,"complete":true}`.
    3. The cleanup's one-pass lap reads that fence, an absent lap record and an absent marker. It drops the stale mark.
    4. Restore #2 of the same backup, plus the post-restore pass, lands just before the marker commit (the rig's `When::Certify` hook). The fence is `{"generation":1,"complete":true}` again, and the lap record and marker are still absent.
    5. The commit is not refused. The marker `fence=1 certified_at=10000000` is written, and the backup's stale mark `1000` is back.
    6. After one grace window, a production Complete supersedes the object. A GC-only pass at supersede + 0 then reclaims fragment `(0, chunk 70000, index 0)` before the drain. This is G2's bug, back again.
    7. The control (one restore, same steps) keeps the fragment.
  - The lap-record write (`:587-597`) has the same hole. If the first pass of a multi-pass lap is in flight across restore #2, it commits `after=P`, and the next pass skips the head of the restored ledger it never judged.
  - The T2 leg (`tests/orphan_identity_cleanup.rs:2682-2703`) only covers a fence going from absent to generation 1, so it cannot see this.
  - Reach: TiKV and FoundationDB. On redb the role holds an exclusive lock, so the restore one-shot cannot run beside it.
  - Fix within scope: have every lap write a lap-unique record at its start, even a one-pass lap (for example the loop clock's instant plus the fence bytes). Require that record on every drop, lap-state and marker commit. A restored image cannot carry it, because the image predates the generation the lap began under. The other option is a restore nonce in the fence record (#508's "restore-scoped signal"); that one is a human call. Add a same-generation case to T2 either way.

- NEEDS-HUMAN [impl] — **A forward jump of the loop clock pins the gate shut, and nothing re-walks.**
  - Where: `orphan_identity.rs:487-496` treats a marker as valid on decode plus a generation match, and never compares `certified_at` with now. The gate (`:398-404`) stays closed until `now >= certified_at + grace`.
  - Failing case (probe run on this patch):
    1. Certify with the clock at T0 + 1000·grace, so `certified_at = 70000000`.
    2. Correct the clock back to T0, then unlink an object.
    3. Ten grace windows later, after five full steps plus GC, the fragments are still held. The marker is unchanged, and every step returns `Satisfied` without walking.
  - Impact: the deployed grace is 60 s (`crates/server/src/custodian.rs:115`), so a jump of Δ stops all marked reclamation for about Δ. The only signal is GC's per-fragment `orphan-identity-unproven`, which is now false. On the base, only marks stamped during the jump were held.
  - This is liveness, not data loss. Fix: treat a marker whose `certified_at` is ahead of now by more than a skew budget (the reaper already has one) as needing a new lap, and name it on the audit seam.

- Test-fidelity note (no tag; for whoever signs off): the brief's Verification posture says existing tests should get a valid marker "as (G3) does". Instead, the existing stores are born holding a planted marker certified at 0 (`crates/custodian/tests/gc.rs:66-82`, `staged_protection.rs:186` and `:545-562`, and 13 more custodian test files). So no pre-existing fixture ever runs a lap. `staged_protection.rs:545-562` says outright that it plants the marker because some fixtures "seed the damage that would rightly keep a real lap from certifying". That is a fair reason. But it leaves Production reach (c)'s claim unexercised by those fixtures: that a repair's staged block in `staged_protection.rs`/`staged_repair.rs` clears once the records drain runs. Only J3c covers that rule, on the new file's own fixture. I don't repeat the DST point: T4 already raised it, and seeded DST is declined with #660.

- Weak leg (no tag): R3 does not test the inode guard it names. If I remove every guard record from `drop_batch` (`orphan_identity.rs:1532-1536`), only `r1_a_complete_before_the_drop_commits_wins` goes red. The overwrite in `r1_r3_an_overwrite_before_the_drop_commits_wins` rewrites the mark, so the drop fails on the mark's own precondition anyway. The guard is still covered by the R1 Complete leg, which is the case that matters, since Complete writes no mark.

- Unwarranted claim in `check-gates.json`: the C4-verify row says "43 test(s) ran red", but its own log ends `1 passed; 42 failed`. The green one is `d2_the_no_fleet_step_runs_no_cleanup`, which passes on a base with no cleanup by construction. I checked its red myself: running the cleanup on the no-fleet arm (`reconciliation.rs:219-232`) turns D2 red. This is a harness wording nit, not a patch defect.

## What I tried and could not break

- **The evidence.** Most base reds die in `certify` (`tests/orphan_identity_cleanup.rs:935`, "no marker within N steps"), so the base red alone does not separate the rules. To check that, I applied 14 of the brief's named mutations to the production code. Each turned at least one leg red:
  - G1: the gate read as open.
  - J3: a staged-named stale mark not blocking.
  - J4: a whole-chunk namer allowed to drop.
  - J5: a `reclaiming` mark under a committed reference not blocking.
  - J5a: the gate opening with no grace after certification.
  - J6: the "another obligation" block removed.
  - J6a: the own-obligation exemption widened to the whole upload.
  - R1: drops without guard records.
  - R2: committed maps read before the staged class.
  - K1: the marker written after an unreadable record.
  - T1: the generation ignored in the cleanup's marker check.
  - T1: the generation ignored in `gate_open`.
  - T2: the fence precondition removed.
  - D2: the cleanup run on the no-fleet arm.

  The legs drive `reconcile_step` with the deployed contexts and the production write, unlink, Complete and restore functions over redb. They are not a parallel copy.
- **Dispatch** (`reconciliation.rs:200-218`): the cleanup runs outside `if reap(...)`, after the retirement leg. Its error is joined last by `reconstruction_first`.
- **The resolver through `Observed`** (`orphan_identity.rs:1599-1665`): `metadata/resolve.rs` never commits, so the read-only wrapper cannot fail a pass.
- **Drop batch size** (`:1549-1595`): one drop is at most about 200 KB (mark, inode and `seg:` record), against a 5 MB `MAX_BATCH_BYTES`. The lap precondition fits in the envelope's other half.
- **The T4 memory findings** (`groups` and `by_upload` growth) are already blocking in T4, so I did not re-file them.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:1354`: `groups` retains every segmented retirement group's identity until the pass ends, including groups unrelated to the orphan window. Even an empty window therefore consumes memory proportional to the entire retirement backlog, rather than O(window). A sufficiently large backlog can exhaust the custodian's memory before certification, leaving marked GC disabled on each retry. Replace the unbounded group history with bounded bookkeeping; cover many distinct segmented obligations with a fixed or empty mark window in the memory-bound regression.

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:1080`: `name_staged` unconditionally appends to `by_upload` after `add_staged` has reached its evidence cap. Damaged staged records repeatedly naming one marked position therefore retain an entry per occurrence; records from additional uploads also grow the map after overflow already guarantees a block. Each matching session obligation then clones and traverses that oversized vector at `crates/custodian/src/orphan_identity.rs:1275`. Bound and deduplicate the index using the retained staged namers. The existing P2 assertion only counts `Evidence::retained()`, so it misses this growth; include the auxiliary indexes in that check.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace and fencing state; boundaries: custodian (L4), metadata/coordination (L4/L5), and D-server deletion authority (§14.1–14.2).

- NEEDS-HUMAN [impl] — **Cleanup can exhaust custodian memory despite its fixed mark window.** `crates/custodian/src/orphan_identity.rs:1354` retains every segmented obligation's group for the entire pass, including groups unrelated to an empty orphan window. The retirement backlog grows with overwrites and is not session-bounded. Separately, `crates/custodian/src/orphan_identity.rs:1080` appends every staged occurrence to `by_upload`, even after the position's staged evidence has overflowed its cap; damaged/restored records repeatedly naming one position therefore also defeat the memory bound. These new accumulators let a sufficiently large backlog or damaged namespace crash maintenance before certification, keeping marked reclamation disabled. This affects **§14.4 Denial of service (metadata/coordination/custodian)** and **§14.5 Write-path DoS / resource exhaustion**. Bound the auxiliary indexes as well as the per-mark evidence. The test at `crates/custodian/src/orphan_identity/tests.rs:568` counts only `judged.evidence`, missing both accumulators. Add cases with a fixed tiny window and increasing unrelated segmented obligations, and increasing staged namers for one position; total retained state should remain bounded, whereas the current implementation grows with those populations.

No other in-scope weakening found. The gate fails closed on invalid markers/fences, and the reviewed grace, conditional-drop and restore-race assertions retain their protection. The expired-lease interaction (#1085) and seeded DST coverage (#660) are explicitly deferred in the brief and are not re-raised. No builds or tests were run; review used target source and frozen gate evidence.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Bound the entire pass state and test that bound—retaining every generation group and every staged occurrence can exhaust memory before certification, preventing the promised exit from stopped marked GC (`crates/custodian/src/orphan_identity.rs:1354`, `crates/custodian/src/orphan_identity.rs:1080`); F1/F2 below.
- [ ] Validation — fitness-to-purpose — Accept the deployment/restore cost of suspending all marked reclamation until certification plus one grace window, repeated full reference scans, and operator repair for blocking records—these affect capacity and recovery operations beyond the passing fixtures (`docs/design/architecture/06-runtime-view.md:92`).
- [ ] **T2 does not hold when the fence generation repeats: restoring the same backup twice lets an in-flight certification land.**
- [ ] **A forward jump of the loop clock pins the gate shut, and nothing re-walks.**
- [ ] `crates/custodian/src/orphan_identity.rs:1354`: `groups` retains every segmented retirement group's identity until the pass ends, including groups unrelated to the orphan window. Even an empty window therefore consumes memory proportional to the entire retirement backlog, rather than O(window). A sufficiently large backlog can exhaust the custodian's memory before certification, leaving marked GC disabled on each retry. Replace the unbounded group history with bounded bookkeeping; cover many distinct segmented obligations with a fixed or empty mark window in the memory-bound regression.
- [ ] `crates/custodian/src/orphan_identity.rs:1080`: `name_staged` unconditionally appends to `by_upload` after `add_staged` has reached its evidence cap. Damaged staged records repeatedly naming one marked position therefore retain an entry per occurrence; records from additional uploads also grow the map after overflow already guarantees a block. Each matching session obligation then clones and traverses that oversized vector at `crates/custodian/src/orphan_identity.rs:1275`. Bound and deduplicate the index using the retained staged namers. The existing P2 assertion only counts `Evidence::retained()`, so it misses this growth; include the auxiliary indexes in that check.
- [ ] **Cleanup can exhaust custodian memory despite its fixed mark window.** `crates/custodian/src/orphan_identity.rs:1354` retains every segmented obligation's group for the entire pass, including groups unrelated to an empty orphan window. The retirement backlog grows with overwrites and is not session-bounded. Separately, `crates/custodian/src/orphan_identity.rs:1080` appends every staged occurrence to `by_upload`, even after the position's staged evidence has overflowed its cap; damaged/restored records repeatedly naming one position therefore also defeat the memory bound. These new accumulators let a sufficiently large backlog or damaged namespace crash maintenance before certification, keeping marked reclamation disabled. This affects **§14.4 Denial of service (metadata/coordination/custodian)** and **§14.5 Write-path DoS / resource exhaustion**. Bound the auxiliary indexes as well as the per-mark evidence. The test at `crates/custodian/src/orphan_identity/tests.rs:568` counts only `judged.evidence`, missing both accumulators. Add cases with a fixed tiny window and increasing unrelated segmented obligations, and increasing staged namers for one position; total retained state should remain bounded, whereas the current implementation grows with those populations.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 5 blocking, 2 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Bound the entire pass state and test that bound—retaining every generation group and every staged occurrence can exhaust memory before certification, preventing the promised exit from stopped marked GC (`crates/custodian/src/orphan_identity.rs:1354`, `crates/custodian/src/orphan_identity.rs:1080`); F1/F2 below.; **T2 does not hold when the fence generation repeats: restoring the same backup twice lets an in-flight certification land.**; **A forward jump of the loop clock pins the gate shut, and nothing re-walks.**; `crates/custodian/src/orphan_identity.rs:1354`: `groups` retains every segmented retirement group's identity until the pass ends, including groups unrelated to the orphan window. Even an empty window therefore consumes memory proportional to the entire retirement backlog, rather than O(window). A sufficiently large backlog can exhaust the custodian's memory before certification, leaving marked GC disabled on each retry. Replace the unbounded group history with bounded bookkeeping; cover many distinct segmented obligations with a fixed or empty mark window in the memory-bound regression.; `crates/custodian/src/orphan_identity.rs:1080`: `name_staged` unconditionally appends to `by_upload` after `add_staged` has reached its evidence cap. Damaged staged records repeatedly naming one marked position therefore retain an entry per occurrence; records from additional uploads also grow the map after overflow already guarantees a block. Each matching session obligation then clones and traverses that oversized vector at `crates/custodian/src/orphan_identity.rs:1275`. Bound and deduplicate the index using the retained staged namers. The existing P2 assertion only counts `Evidence::retained()`, so it misses this growth; include the auxiliary indexes in that check.; **Cleanup can exhaust custodian memory despite its fixed mark window.** `crates/custodian/src/orphan_identity.rs:1354` retains every segmented obligation's group for the entire pass, including groups unrelated to an empty orphan window. The retirement backlog grows with overwrites and is not session-bounded. Separately, `crates/custodian/src/orphan_identity.rs:1080` appends every staged occurrence to `by_upload`, even after the position's staged evidence has overflowed its cap; damaged/restored records repeatedly naming one position therefore also defeat the memory bound. These new accumulators let a sufficiently large backlog or damaged namespace crash maintenance before certification, keeping marked reclamation disabled. This affects **§14.4 Denial of service (metadata/coordination/custodian)** and **§14.5 Write-path DoS / resource exhaustion**. Bound the auxiliary indexes as well as the per-mark evidence. The test at `crates/custodian/src/orphan_identity/tests.rs:568` counts only `judged.evidence`, missing both accumulators. Add cases with a fixed tiny window and increasing unrelated segmented obligations, and increasing staged namers for one position; total retained state should remain bounded, whereas the current implementation grows with those populations.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 5 blocking, 2 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
