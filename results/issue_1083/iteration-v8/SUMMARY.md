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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (62 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 94.5% — 971 of 1027 instrumentable changed lines executed (floor 80%); 1027 of 5246 changed lines were ins
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 261 mutants tested in 56m: 240 caught, 16 unviable, 5 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.63s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1083: prevent stale orphan marks from authorizing early fragment reclamation until a restore-aware cleanup certifies the ledger and its grace delay elapses.

No implementation defect found. Independent red→green verification confirms the premature-reclamation failure and its correction; the remaining human decisions concern prior-art substantiation and operational fitness.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader-safe grace, bounded completion, restore invalidation, and explicit exclusions give falsifiable acceptance criteria; brief.md:44, brief.md:283, brief.md:329. |
| C2 Reproduction (red pre-fix) | PASS | The pinned-toolchain pre-fix run compiles and actually reclaims protected fragments in G1 and both G2 cases: 61 failures, one pass; pdca-reviewer-1083-evidence/red-pinned.log:284, pdca-reviewer-1083-evidence/red-pinned.log:426, pdca-reviewer-1083-evidence/red-pinned.log:465. |
| C3 Change | PASS | The patch stays within the approved cleanup/gate/dispatch scope and documents the persisted records and rollout impact; crates/custodian/src/gc.rs:701, crates/custodian/src/reconciliation.rs:200, docs/design/architecture/06-runtime-view.md:92. |
| C4 Verification (red→green) | PASS | After restoring the patch, all 62 discriminator tests pass on Rust 1.96.0; the additional custodian suite has 639 passes and scanners pass, with full CI and TiKV compilation supported by frozen logs; pdca-reviewer-1083-evidence/green-pinned.log:69, pdca-reviewer-1083-evidence/verification-summary.log:4, gate-logs/C4-ci.log:5512, gate-logs/host-tikv.log:210. |
| C5 Causal adequacy | PASS | Certification requires a clean ordered reading and guarded drops; its grace delay protects pending-only reclaim intents, addressing the stale-identity cause without a capability-probe workaround; crates/custodian/src/orphan_identity.rs:496, crates/custodian/src/orphan_identity.rs:653, crates/custodian/src/orphan_identity.rs:687, crates/custodian/src/orphan_identity.rs:1736. |
| T1 Structure | PASS | Cleanup remains behind the metadata/core seams, reuses the committed-map resolver, and cannot be stopped by an unrelated reaper refusal; crates/custodian/src/orphan_identity.rs:1344, crates/custodian/src/reconciliation.rs:200. |
| T2 Shape | PASS | Exact record decoding, conservative unreadable-input handling, and bounded named diagnostics prevent malformed state from silently becoming reclamation authority; crates/custodian/src/orphan_identity.rs:267, crates/custodian/src/orphan_identity.rs:345, crates/custodian/src/orphan_identity.rs:683, crates/custodian/src/orphan_identity.rs:1903. |
| T3 Runtime | PASS | Certification and GC use the lifecycle clock; retained evidence is bounded and the convergence test requires the same pass count at four times the namespace size; crates/custodian/src/orphan_identity.rs:704, crates/custodian/src/orphan_identity.rs:1004, crates/custodian/src/orphan_identity/tests.rs:637, crates/custodian/src/orphan_identity/tests.rs:992. |
| T4 Contribution | NEEDS-HUMAN | Substantiate the recorded affected-path search across merged history and closed/rejected work — all 25 local path histories expose only a synthetic base, so the brief's prior-art conclusion cannot be independently established from this bundle; brief.md:496, pdca-reviewer-1083-evidence/target-state.log:2. |
| T5 Judgment | PASS | Tests check individual fragment survival, grace boundaries, cross-upload exemptions, and exported counters; the explicitly tracked #1085 and #660 exclusions remain settled; crates/custodian/tests/orphan_identity_cleanup.rs:1138, crates/custodian/tests/orphan_identity_cleanup.rs:2580, crates/custodian/tests/orphan_identity_cleanup.rs:3686, crates/custodian/src/reconciliation.rs:210. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment and restore pause through cleanup plus one grace window, and the full-reference scan cost per cleanup pass — correctness tests establish safety, while fleet capacity and operational suitability require the operator's judgment; docs/design/architecture/06-runtime-view.md:92, brief.md:412. |

Source citations resolve under the supplied `$PDCA_TARGET`. The reverse-application check succeeds, so there is no stale-target caveat. Both stash/pop cycles restored all 25 patch files byte-for-byte; see pdca-reviewer-1083-evidence/verification-summary.log:12.

**The independent reruns demonstrate the relevant behavior.** With production changes stashed and the added regression file retained, G1 and flat/segmented G2 fail because fragments were reclaimed, rather than because the test cannot compile. Restoring the patch gives 62/62 passes. The full custodian suite additionally passes 639 tests, including all 43 cleanup unit tests; its sole ignored test requires privileged device-mapper access. Formatting and clippy pass on pinned Rust 1.96.0; spelling, docs lint, and the 100-page render/link audit pass. Commands, toolchain details, and output locations are recorded in pdca-reviewer-1083-evidence/verification-summary.log:2. The broader suite used Rust 1.96.1; the discriminator was independently repeated red→green on the pinned version.

**Frozen gate evidence supports the remaining gate judgments.** The instance-scoped wrappers are not part of this target; the following conclusions come from their captured output:

- **C4-ci: PASS.** The log includes actual format, clippy, build, tests, dependency scans, conformance, statics, and DST execution, ending successfully; gate-logs/C4-ci.log:30, gate-logs/C4-ci.log:4798, gate-logs/C4-ci.log:4850, gate-logs/C4-ci.log:5104, gate-logs/C4-ci.log:5512.
- **C4-verify: PASS.** Its 62 green tests and 61 red failures agree with the independent rerun; gate-logs/C4-verify.log:14, gate-logs/C4-verify.log:487.
- **C4-diff-cov: PASS within its stated boundary.** It reports 971/1,027 instrumentable changed lines executed (94.5%); 4,219 changed lines are unscored. This is coverage evidence, not proof of every branch; gate-logs/C4-diff-cov.log:1163.
- **C5-mutants: recorded FAIL, with no demonstrated surviving mutant.** The campaign ran an unmutated baseline and tested 261 mutants: 240 caught, 16 unviable, five timeouts. Every timeout changes a loop bound or advancement in `commit_drops`; inspection explains nontermination through an empty batch with no progress or an index that never advances. These are failed liveness mutations, not evidence that the submitted loop hangs. The timeout outcomes were not independently rerun or relabeled as assertion failures; gate-logs/C5-mutants.log:12, crates/custodian/src/orphan_identity.rs:1767.
- **T4-batch-review: PASS as logged.** All three recorded passes found no findings; gate-logs/T4-batch-review.log:10.
- **T4-contribution: N/A.** The contribution artifacts are absent by design at Check, and their substantive audit must rerun at publish; gate-logs/T4-contribution.log:10. This deferred row adds no human blocker.
- **host-tikv: PASS as logged.** Both requested feature compilations finish successfully; gate-logs/host-tikv.log:111, gate-logs/host-tikv.log:210. Together with the executed spelling and renderer checks, this discharges the brief's named build-tool dependencies; brief.md:362. No live TiKV service test is claimed or required by this criterion.

**The remaining decisions are human, not builder iterations.** The brief records the prior-art search and rejected approaches, but this artifact-only target has one commit and no remotes; the per-path investigation is recorded in pdca-reviewer-1083-evidence/target-state.log:1. Operational sign-off should account for the documented global pause, repeat scans, and mandatory post-restore procedure. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this custodian durability change under AGENTS.md:78 and AGENTS.md:81; neither campaign was run here. The expired-lease interaction (#1085) and new seeded DST (#660) are tracked exclusions, not reopened findings.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1083 orphan-identity cleanup gate

One refutation landed, and I confirmed it by running it. It is a design interaction, not a coding slip: a reaper refusal still stops all marked GC, by way of the staged-block rule. Everything else I attacked held. I could build and run the tests in a scratch copy, so this verdict is not provisional.

## Findings

- NEEDS-HUMAN [human] — **A reaper refusal still stops marked reclamation store-wide, through the staged block** (`crates/custodian/src/reconciliation.rs:190` vs `:217`; `crates/custodian/src/orphan_identity.rs:982-983`; `crates/core/src/metadata/ops.rs:176-178`). The cleanup now runs whatever `reap()` answers. But the records drain sits inside the refused retirement leg, and it is the only thing that removes a published upload's leftover `part:`/`psum:` records. The "any other mark" rule blocks on any mark that a leftover part record names. An ordinary `unlink` or overwrite writes plain-timestamp marks (`ops.rs:176-178`). So once a multipart object published during a refusal is deleted or overwritten, every lap blocks and no marker is ever written.
  **Concrete failing case.** I ran this through the new test file's own rig, in a scratch copy. Setup: D1's refusing reaper (`hold_drain(true)`); one object published by the production `complete_upload`; then a production `unlink` of that object and of an unrelated plain object. No stale mark was planted.
  - Patched tree, 30 full passes with the clock moving one grace window each: every step answered `Blocked`, with 90 `staged-named` blocks naming `part:00000000000000000000000000000001:000001`. No marker was written, and the plain object's 3 fragments were never reclaimed.
  - Base tree (production files reverted), same probe: the plain object's fragments were reclaimed.
  - Patched tree with a working reaper: marker on step 1, and the plain fragments were reclaimed.

  The 2026-12-04 decision rejected the reaper coupling to avoid exactly this outcome ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included").
  **Claims this refutes:**
  - brief Production reach (d): "A profile mismatch pauses multipart retirement as on the base, and nothing else";
  - `docs/design/architecture/06-runtime-view.md:92`: "a refused budget profile pauses multipart retirement and nothing else", and that the repair-mark staged block "clears without a human once the drain retires that part record" (under a refusal the drain never runs);
  - the comment at `reconciliation.rs:206`: "a refusal that recurs must not pin the gate shut".

  D1 (`crates/custodian/tests/orphan_identity_cleanup.rs:1433-1468`) only deletes a plain object, so it cannot see this.
  **Why this is a human call:** there are two ways out.
  1. Accept the limit. Document it in the docs and code comment, and add a test that pins the behaviour.
  2. Change the design. For example, retire a published upload's leftover records without the reaper, or stop blocking when the committed map names the same position through the same placement. The second option reopens the iteration-3 staged rule that the brief rejected.

## Attempted, could not refute

- **The red→green evidence.** G1 and G2 go red on the base for the right reason: `assert_kept` at `crates/custodian/tests/orphan_identity_cleanup.rs:1100` reports "was reclaimed" (`gate-logs/C4-verify.log`). They do not fail just because no marker exists. Many other legs fail on the base only because the base never writes a marker (for example `:959`, "no marker within 2 steps"). Those legs depend on the mutation reds the brief names, which I did not re-run.
- **Drop guards (R1/R3).** A drop requires all of these to be unchanged: the mark's bytes, the lap record's bytes, and either the inode root plus the `seg:` record that named the position, or the obligation plus its `seg:` record (`orphan_identity.rs:1736-1751`, `:1394-1404`, `:1605-1606`). Every unreference I found (unlink, overwrite, Complete, repoint) changes at least one of them.
- **Restore and repeated laps (T2).** Starting a lap and every later commit require the lap record's exact bytes, which carry a random incarnation (`orphan_identity.rs:394-396`, `:636-641`, `:696-699`). The fence generation cannot be 0 (`NonZeroU64`, `crates/core/src/multipart/fence.rs:36`), so building the marker directly at `orphan_identity.rs:705-708` cannot produce one that fails to decode.
- **Staged and committed reading vs GC.** The cleanup walks sessions first, exactly as GC's `staged_fragments_observing` does (`crates/custodian/src/gc.rs:1617-1662`), including a damaged `sidx:` value naming its whole chunk. Both skip inodes that are not committed (`orphan_identity.rs:1336`, `gc.rs:1304`). I found no record one reader sees and the other misses.
- **A window of malformed keys.** The `NoPosition` exit (`orphan_identity.rs:1093-1100`) needs a full 65,536-key window of malformed ledger keys. It is named for a human, which the brief allows.
- **Existing tests.** The existing GC tests (for example `crates/custodian/tests/gc.rs`) are born with a marker certified at instant 0. That is a valid marker plus one grace window, not a weakened gate.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the diff against the target source and standing rubric, using the brief and frozen gate evidence. CI, red-to-green verification, and diff coverage passed in that evidence; tests were not rerun in this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, restore-fence state and durability audit signals; boundaries: zonal metadata/coordination (L4/L5), fenced custodian maintenance and its D-server delete authority (§14.1–§14.2).

- No new security findings. The diff strengthens **§14.5 Premature GC**: `crates/custodian/src/gc.rs:711` and `crates/custodian/src/gc.rs:729` hold marked fragments behind the new gate, while `crates/custodian/src/orphan_identity.rs:501` requires an exactly decoded, current-generation certificate and elapsed grace. Cleanup drops require the mark, supporting metadata and lap bytes (`crates/custodian/src/orphan_identity.rs:1736`); certification requires the restore fence and lap state (`crates/custodian/src/orphan_identity.rs:696`). No weakened reference protection, fencing, input-validation boundary or disclosure was identified.
- The **§14.6–§14.7 Premature GC** assertions remain meaningful: the existing DST property opens the gate before checking both protected survivors and eligible deletions (`crates/dst/tests/custodian.rs:994`, `crates/dst/tests/custodian.rs:1081`). New tests assert protection during cleanup, publication races and restore invalidation (`crates/custodian/tests/orphan_identity_cleanup.rs:1269`, `crates/custodian/tests/orphan_identity_cleanup.rs:2923`, `crates/custodian/tests/orphan_identity_cleanup.rs:3964`). Seeded cleanup DST (#660) and the opt-in expired-lease interaction (#1085) are explicit, settled deferrals, not new findings.

Reading-only review of the target source, threat model, SECURITY.md, relevant ADRs and supplied inputs. Frozen gate evidence records CI passing and all 62 new integration tests passing; no build or tests were run for this review. The dependency moves reuse existing workspace dependencies without adding packages or CI actions (§14.5 Supply-chain compromise; `crates/custodian/Cargo.toml:35`).
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Substantiate the recorded affected-path search across merged history and closed/rejected work — all 25 local path histories expose only a synthetic base, so the brief's prior-art conclusion cannot be independently established from this bundle; brief.md:496, pdca-reviewer-1083-evidence/target-state.log:2.
- [ ] Validation — fitness-to-purpose — Accept the deployment and restore pause through cleanup plus one grace window, and the full-reference scan cost per cleanup pass — correctness tests establish safety, while fleet capacity and operational suitability require the operator's judgment; docs/design/architecture/06-runtime-view.md:92, brief.md:412.
- [ ] **A reaper refusal still stops marked reclamation store-wide, through the staged block** (`crates/custodian/src/reconciliation.rs:190` vs `:217`; `crates/custodian/src/orphan_identity.rs:982-983`; `crates/core/src/metadata/ops.rs:176-178`). The cleanup now runs whatever `reap()` answers. But the records drain sits inside the refused retirement leg, and it is the only thing that removes a published upload's leftover `part:`/`psum:` records. The "any other mark" rule blocks on any mark that a leftover part record names. An ordinary `unlink` or overwrite writes plain-timestamp marks (`ops.rs:176-178`). So once a multipart object published during a refusal is deleted or overwritten, every lap blocks and no marker is ever written. **Concrete failing case.** I ran this through the new test file's own rig, in a scratch copy. Setup: D1's refusing reaper (`hold_drain(true)`); one object published by the production `complete_upload`; then a production `unlink` of that object and of an unrelated plain object. No stale mark was planted.
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [ ] size backstop — this slice is behaving oversized: the mutation gate generated 261 mutants for the bundle diff (threshold 200). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [ ] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
- [ ] **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
- [ ] C5 Causal adequacy — Assess the scheduled settled-round mutation results before accepting mutation coverage — `C5-mutants` remains pending with no log, so surviving mutants cannot be adjudicated from this round's evidence; the independent regression supports the stated cause (`check-gates.json:66`, `reviewer-red-green.log:716`).
- [ ] **A reaper refusal still stops all marked GC. D1's decoupling only holds while no mark sits under a leftover `part:` record.** The cleanup now runs whatever `reap()` answered (`crates/custodian/src/reconciliation.rs:216-217`). But any mark that a staged record names blocks the lap (`crates/custodian/src/orphan_identity.rs:982-984`), and that includes fresh marks, not only stale ones. The records drain is the only thing that removes a published upload's `part:` records, and it runs inside the retirement leg, which is still behind `if reap(...)` (`reconciliation.rs:189-190`). So under a sustained refusal, that block never clears. **Concrete failing case** (production paths only, no planted marks): (1) commit a plain object with `commit_create` and publish a one-chunk upload with the production `complete_upload`; (2) make the reaper refuse, as in D1's `hold_drain(true)`; (3) delete both objects with the production inline `unlink`; (4) run 20 full passes, advancing the clock one grace window after each. **Observed:** no marker is ever written, the plain object's fragment is never reclaimed, and every lap blocks on the completed upload's `part:…:1` record. **Control** (same store, no refusal): the marker is written on step 1 and the plain fragment is reclaimed. This is the outcome the iteration-2 sign-off rejected ("a profile mismatch … stops all marked GC, plain unlink and overwrite marks included", brief *Alternatives considered*). It hits whenever the marker is not valid: at first deploy, and after every restore. The existing test `j3b_j3c_a_published_part_blocks_until_its_records_drain` already shows the mechanism: it certifies only after `hold_drain(false)` (`crates/custodian/tests/orphan_identity_cleanup.rs:1725`). Two claims are therefore unwarranted. The docs line "a refused budget profile pauses multipart retirement and nothing else" (`docs/design/architecture/06-runtime-view.md:92`; brief Production reach (d)) is not true. The docs' "clears without a human once the drain retires that part record" (same line) is true only while the reaper accepts. The docs also call the blocking case "a stale record an upload's staged parts still name", but a fresh delete mark blocks just the same. The fix needs a design decision, because it bends the brief's "named by any staged record ⇒ block" rule (J3b). Options include: run the `retire:records:` parts drain whatever the reaper answers (it writes no profile-sized multipart records); exempt `part:` records that a pending `retire:records:` obligation owes when the committed map names the same position; or state the dependency plainly in the docs and in D1.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): The rest of the patch is sound, but one design bug is still open: a reaper refusal stops all marked GC. Fix it in the brief, not by rebuilding. It has come back every round since iteration 4 and was never sent to the builder, because it was held for a human. - The bug: the cleanup runs whatever reap() answers, but the records drain that retires a published upload's leftover part:/psum: records still runs only inside `if reap(...)`. While the reaper refuses, a production unlink or overwrite of a just-completed multipart object puts a fresh mark under a leftover part: record. J3b's "any staged namer blocks" then blocks every lap, so the marker is never written and GC reclaims no marked fragment anywhere. The adversary reproduced this with production paths only. - The brief contradicts itself here: D1 / Production reach (d) say "a refusal pauses multipart retirement and nothing else", while J3b says any staged namer blocks. The docs line the patch adds (06-runtime-view.md:92) repeats the false claim. - Plan must pick one fix and write it into Dispatch or J3b: (a) run the retire:records: parts drain whatever the reaper answers (keeps J3b as settled; confirm the drain needs no profile-sized walk), or (b) exempt part records that a pending retire:records: obligation owes when the committed map names the same position through the same placement (reopens the iteration-3 staged rule). The sign-off review favoured (a). - Add a test leg: D1's refusing reaper, a production complete_upload, then a production unlink of that object and of an unrelated plain object. The marker is written, and the plain object's fragments are reclaimed after grace. Correct the docs line to match. - Not the reason for this iterate: size. No split is wanted; the size budget stays accepted, logic is steady at about 129 KB and the growth is tests. - These planning-time items are out of date and should not come back as requirements: child-2 (#1084) has landed (premark, a5f076a); J5a, J3a/b/c and the retirement-drain prerequisite are all in place; C5 found no surviving mutant (its 5 timeouts are never-ending loops in commit_drops).
- By / date: Eduard Ralph / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
