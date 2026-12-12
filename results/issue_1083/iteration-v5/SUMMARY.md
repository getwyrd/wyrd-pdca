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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (47 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.7% — 926 of 1010 instrumentable changed lines executed (floor 80%); 1010 of 3351 changed lines were ins
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.53s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1083 prevents stale orphan marks from reclaiming fragments before reader grace expires; no new implementation defect was found, with prior-art confirmation and operational fitness still owed at sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader-safe reclamation and ledger-bounded completion are falsifiable requirements; writer routing, expired leases and seeded DST have explicit scope dispositions (brief.md:283, brief.md:329). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining the added integration test reproduced premature reclamation, including the segmented prior; 46 tests failed and one passed (reviewer-red.log:103, reviewer-red.log:360). |
| C3 Change | PASS | The patch addresses the specified custodian lifecycle and documents the persisted records and deployment effect; the restored target matches patch.diff (crates/custodian/src/reconciliation.rs:216, docs/design/architecture/06-runtime-view.md:92, reviewer-target-state.log:21). |
| C4 Verification (red→green) | PASS | Restoring the patch made all 47 integration tests pass; original-worktree CI also passed, while the independent full-CI rerun failed only on the snapshot's missing advisory gitlink, explained below (reviewer-restored-green.log:54, gate-logs/C4-ci.log:5469, reviewer-ci.log:4245). |
| C5 Causal adequacy | PASS | Certification follows ordered reference reads and guarded drops; fresh lap identities prevent obsolete passes from certifying a replacement lap after a repeated restore at the same clock reading (crates/custodian/src/orphan_identity.rs:635, crates/custodian/src/orphan_identity.rs:656, crates/custodian/tests/orphan_identity_cleanup.rs:2974). |
| T1 Structure | PASS | Cleanup uses the MetadataStore seam and shared chunk-map resolver; reconstruction and retirement finish despite a cleanup fault (crates/custodian/src/orphan_identity.rs:1334, crates/custodian/src/reconciliation.rs:216, crates/custodian/src/reconciliation.rs:256). |
| T2 Shape | PASS | Retained evidence and auxiliary indexes are bounded by the mark window; unrelated segmented obligations retain no pass-wide group history, and malformed records cannot silently certify (crates/custodian/src/orphan_identity.rs:1005, crates/custodian/src/orphan_identity.rs:1263, crates/custodian/src/orphan_identity.rs:1557). |
| T3 Runtime | PASS | Marked GC waits for certification plus grace on the loop clock; cleanup progresses independently of reaper refusal, with bounded-pass and memory regressions passing (crates/custodian/src/orphan_identity.rs:495, crates/custodian/src/orphan_identity.rs:703, crates/custodian/tests/orphan_identity_cleanup.rs:1378, reviewer-ci.log:1762). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-file search across merged history and closed/rejected work in the real repository — the brief records that search, but this target has one synthetic commit and no remotes, so its result cannot be independently substantiated here (brief.md:496, reviewer-target-state.log:1). |
| T5 Judgment | PASS | The prior same-clock restore and staged-other-obligation gaps now have behavioral regressions; no capability probe masks a load-time cause, and tracked deferrals remain settled (crates/custodian/tests/orphan_identity_cleanup.rs:1964, crates/custodian/tests/orphan_identity_cleanup.rs:2974, crates/custodian/src/orphan_identity.rs:93). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the deployment-wide pause of marked reclamation through cleanup plus one grace window, and operator repair of blocking records, for the intended store sizes and restore procedure — functional tests establish safety, not operational suitability (docs/design/architecture/06-runtime-view.md:92, brief.md:412). |

No patch change is requested. Source citations above are relative to `$PDCA_TARGET`; evidence-log and brief citations are relative to this review directory. `git apply --reverse --check ../patch.diff` and `git diff --check` both passed after restoration (reviewer-target-state.log:21). No builder rationale was consulted.

The independent red→green used `cargo test --locked --offline -p wyrd-custodian --test orphan_identity_cleanup`. `git stash push` reverted the tracked production edits and retained the new test; the unexported new implementation files could not affect the base execution. The red leg compiled and failed on assertions, including a fragment actually being reclaimed prematurely, rather than a missing API. `git stash pop` succeeded and the restored green leg passed all 47 tests. These results independently agree with gate-logs/C4-verify.log:10.

The full-CI snapshot caveat is established, not inferred from a missing wrapper. `cargo xtask ci` ran in the supplied target. Its advisory-pin test reports that `.github/advisory-db` is absent from the index (reviewer-ci.log:4245); direct inspection confirms it is absent from both the synthetic base and index despite its declaration in `.gitmodules` (reviewer-target-state.log:9). This path is untouched by patch.diff. The frozen original-worktree run exercised the pinned RustSec database and passed its dependency checks (gate-logs/C4-ci.log:4762, gate-logs/C4-ci.log:4786, gate-logs/C4-ci.log:4808). The snapshot limitation is not a C4 patch defect and does not justify replacing the pinned database or modifying the target's index.

The independent full run completed with exactly two failed checks, both caused by that missing gitlink (reviewer-ci.log:4925). Typos, documentation lint/render, formatting, workspace clippy/build, cargo-machete, conformance, statics and deployment guards passed. All 15 new cleanup unit tests passed (reviewer-ci.log:1668); DST completed, including the 56-pass custodian suite (reviewer-ci.log:4845). The advisory test stopped the workspace test command before later xtask test binaries and workspace doc-tests, so those are supported by the frozen full-CI run, not claimed as independently completed here.

Both host feature checks also passed independently: `cargo clippy -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy -p wyrd-server --features tikv,etcd --tests`, with `WYRD_TIKV_TOOLCHAIN=1` (reviewer-tikv.log:102, reviewer-tikv.log:202). The brief's named build/documentation dependencies were exercised; no shim or code-read substituted for these builds.

Other frozen evidence is adjudicated within its actual scope:

- **PASS — diff coverage:** 926 of 1,010 instrumentable changed lines executed, 91.7%; 2,341 changed lines were unscored. This is coverage evidence, not proof that every requirement was exercised (gate-logs/C4-diff-cov.log:1176).
- **PASS — batch review:** all three recorded passes found no findings; the combined result reports zero blocking or rejected findings (gate-logs/T4-batch-review.log:10).
- **N/A — contribution artifacts:** the PR description was absent by design; the substantive artifact audit must rerun at publish (gate-logs/T4-contribution.log:10). This deferral creates no human clearance item.
- **Mutation evidence pending:** C5-mutants is scheduled for the settled round and has no execution log in this bundle; no surviving-mutant result is claimed (check-gates.json:70).

The prior-art question is limited to evidence completeness: brief.md:496 explicitly records a path-based search of merged history and closed/rejected attempts. The supplied snapshot cannot independently establish that historical result. No duplicate or rejected implementation is alleged. The expired-lease interaction (#1085), seeded cleanup DST (#660), and canonical-but-wrong cursor are explicit dispositions; they are not reopened. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would usefully complement this custodian durability change, but neither is a merge gate under the standing rubric.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1083 orphan-identity cleanup gate

**Short version.** The core fix held up. I could not make GC reclaim a stale-marked fragment early, and I could not land a drop over a moving reference. G1 and G2 go red on the base for the right reason. Three things are still open. Two rules the design requires have no test that goes red without them; for each I wrote a probe that passes on the fix and fails on the mutant, so these are real gaps, not equivalent mutants. And the reaper-refusal decoupling (D1) is narrower than the docs and code comments claim.

All tests and mutations ran in a scratch copy of `$PDCA_TARGET`. Baseline: 47/47 integration tests and 15/15 `orphan_identity::tests` green. I ran 42 one-line mutations: 33 killed, 9 survived (details below).

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:686`: **no test checks that a block early in a lap stops the marker at the lap's end.** Mutating `let clean = lap.clean && …` to `let clean = true && …` (the lap no longer remembers an earlier block) passes every test. The integration legs (J3a, J4, K1, …) all run with the 65,536 window, so none of them crosses a window boundary after a block. Concrete failing case, as a unit test over `run` with window 2:
  - Setup: a legacy mark at `orphan:0:77:0`, named by an unpublished `part:` record of upload 1 (`staged_namer(&meta, 1, 1, 77)`), plus six unnamed legacy marks on D server 1. Then four passes.
  - Real code: no marker.
  - Mutant: `[(Blocked,false),(Partial,false),(Partial,false),(Changed,true)]`. It certifies with the staged-named stale mark still in place. Once that part is published and superseded, that mark is G2's early reclaim again.
  - Fix: add this test, or a variant that uses an unreadable record (K1) instead of a staged namer. The brief's K1 red ("the marker written at the end of a lap that met an unreadable record") is only demonstrated within a single pass.

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:951` and `:1637`: **the "whole-chunk namer ⇒ block" rule has no test for the obligation side.** Two mutants survive every test: dropping `.or(ev.obligation_whole.as_ref())` (M34), and never recording `obligation_whole` (M39). Concrete failing case, through the production `Reading`:
  - Setup: a legacy mark at `(0, 77, 0)`, and a `{chunks}` obligation of another upload whose entry for chunk 77 lists one D server too few.
  - Real code: `Block(UntrustedNamer, …)`, naming the obligation's key.
  - M39: `Leave`.
  - Why it matters: a regression here would let the lap certify. The drain holds that obligation forever because its placement can't be trusted (`retirement/marks.rs`, `Hold::UntrustedPlacement`), so GC would judge the legacy stamp with the obligation still present. That is G2's early reclaim again.
  - The same path is reachable through production: a Complete over J4's wrong-length committed map yields a generation obligation with the same untrusted placement.
  - The brief's J4/J5 rules say "a whole-chunk namer" without limiting it to the committed or staged class. Add an obligation-side case to J4, and a `reclaiming` case to J5.

- NEEDS-HUMAN [human] — **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
  - `j3b_j3c_a_published_part_blocks_until_its_records_drain` holds the reaper refusing (`hold_drain(true)`, `crates/custodian/tests/orphan_identity_cleanup.rs:1618`), and the lap blocks on the part record.
  - The marker is written only after the refusal is lifted (`:1628-1629`). The only exit from J3b is the records drain, and a refusal skips the whole retirement leg (`crates/custodian/src/reconciliation.rs:190`).
  - So under a lasting `mpuctl` profile mismatch, one published part awaiting its records drain stops marked GC indefinitely, on a fresh deploy or after a restore. That part only needs a stale mark on one of its positions; the docs' own example is a repair's mark on a moved published fragment.
  - This contradicts `docs/design/architecture/06-runtime-view.md:92` ("a refused budget profile pauses multipart retirement and nothing else"), `reconciliation.rs:203-207` ("a refusal that recurs must not pin the gate shut") and the brief's Production reach (d).
  - D1's test (`orphan_identity_cleanup.rs:1378`) only covers a store with no staged block.
  - Decision needed: accept this narrower coupling and correct the wording, or let records-mode retirement of *published* parts run under a refusal. That leg writes no profile-sized multipart record.

- NEEDS-HUMAN [impl] — **smaller guards that are implemented but untested** (each mutant survives every test; all are damage-only paths, so low priority):
  - `orphan_identity.rs:1580`: the `ours` group-key check in `name_by_group`. Without it, a non-canonical key under a generation's `seg:` range is decoded and its chunks named (so marks can be dropped), instead of the pass being marked incomplete.
  - `orphan_identity.rs:464`: an undecodable fence record makes the pass `Blocked`. The mutant reads it as "no fence record", so the lap certifies as `fence=none` and `gate_open` accepts that marker.
  - `orphan_identity.rs:965`: the staged overflow key blocks a mark under its own obligation (J6a past `STAGED_NAMERS`).

## What I tried and could not break

- **The evidence.** In the frozen C4-verify log, 46 of 47 tests are red on the base. G1 and both G2 legs panic at `orphan_identity_cleanup.rs:1044` with "…was reclaimed": the stale-marked fragment is really reclaimed on the base. `d2` passes on the base, as it should ("answers as on the base"), and goes red when I run the cleanup on the no-fleet arm. The tests drive production code (`reconcile_step`, `commit_overwrite`, `unlink`, `complete_upload`, `reconcile_after_restore`) over in-memory redb; they don't re-implement it.
- **Mutations killed**: every brief-listed red that fits a one-line edit is killed:
  - gate without its grace window; committed maps read before the staged class;
  - own-obligation exemption widened; the "another obligation" block removed (both the direct and the staged path);
  - drop without guard records; unsettled drop counted as moot; drops committed despite an unreadable record;
  - marker read without its generation; lap/marker commit not pinned to the fence or lap record; constant lap incarnation;
  - ahead-of-clock re-walk removed;
  - D1 cleanup skipped on refusal; D3 error swallowed; D2 cleanup on the no-fleet arm;
  - both GC gate arms off; GC `gate_held` answering `Satisfied`.
- **Equivalent or harmless survivors.**
  - M10 and M48 (dropping the round-trip check in `Lap::decode` and `Marker::decode`) survive, but the field parsers already reject everything the round trip would.
  - M21 (dropping the `seg:` record from a segmented committed drop's guard, `orphan_identity.rs:1387`) survives. I found no in-tree writer that changes a `seg:` record without also rewriting the mark at the vacated position (`premark.rs:552-561` pins and rewrites it), so the mark-bytes guard already covers that race.
- **Races and liveness I attacked without success:**
  - A drop racing an unlink, overwrite, Complete or move: mark bytes, namer bytes and the lap record are all pinned.
  - The J5a grace argument across a multi-pass lap: any supersede the lap saw happened before it certified.
  - The drain: it never moves past a position without marking it (`retirement/marks.rs` header), so a mark dropped under a pending obligation is always re-marked later.
  - A deadlock between the drain's `AWAITING_GC` wait and a staged block: the ledger walk visits every obligation once a lap, so one stuck obligation doesn't stall the rest (`retirement.rs:42-45`).
  - Other reclaim paths: only `gc.rs:779` and `gc.rs:876` delete fragments, and both are behind `judge`.
  - T2 with the same backup restored twice in the same millisecond: the incarnation tells the laps apart.
- **Where the review may have been too easy.** T4 found nothing, and C5 (mutants) is `pending` in `check-gates.json`. So no gate this round checked the module doc's claim that each rule has a red test; the M17 and M34/M39 survivors show it doesn't hold. Separately, the existing GC suites plant `Marker::new(None, 0)` instead of earning it the way G3 does (`staged_protection.rs:186`, re-planted after each restore at `:559-560`). That doesn't weaken production code, but it means none of those legs shows its store could actually reach an open gate.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified.

Reviewed the diff against the target source, including GC gating, cleanup paging and conditional writes, restore races, and test fixtures. Validation evidence comes from the frozen gate logs; builds and tests were not rerun. The documented deferrals to #1085 and #660 were respected.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps/orphan ledger, and restore-fence state (§14.1); boundaries: fenced custodian delete authority ↔ metadata/coordination and D servers (§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence was identified within its scope.

- The gate rejects absent, malformed or wrong-generation certification and holds stamped and reclaiming marks until the certification's grace expires (`crates/custodian/src/orphan_identity.rs:495`, `crates/custodian/src/gc.rs:711`). This strengthens §14.5 **Premature GC** while retaining the existing reference checks.
- Cleanup reads reference classes in source-before-destination order, refuses drops on incomplete readings, conditions drops on exact metadata bytes and lap identity, and fences certification against the restore generation (`crates/custodian/src/orphan_identity.rs:656`, `crates/custodian/src/orphan_identity.rs:682`, `crates/custodian/src/orphan_identity.rs:695`, `crates/custodian/src/orphan_identity.rs:1726`). These preserve the §14.5 **Premature GC** and **Torn write / half-commit** mitigations.
- Abuse-case assertions cover closed-gate retention, reader grace, concurrent unreference, and restore invalidation, including repeated restores (`crates/custodian/tests/orphan_identity_cleanup.rs:1213`, `crates/custodian/tests/orphan_identity_cleanup.rs:1780`, `crates/custodian/tests/orphan_identity_cleanup.rs:2184`, `crates/custodian/tests/orphan_identity_cleanup.rs:2974`; §14.6–§14.7 **Premature GC**). Existing GC assertions remain intact; their fixtures open the gate explicitly.

Reading review only; no builds or tests executed. Frozen gate evidence reports CI passing and all 47 new integration tests passing, with 46 failing without the fix. The settled expired-lease (#1085) and seeded-DST (#660) deferrals are not re-raised.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-file search across merged history and closed/rejected work in the real repository — the brief records that search, but this target has one synthetic commit and no remotes, so its result cannot be independently substantiated here (brief.md:496, reviewer-target-state.log:1).
- [ ] Validation — fitness-to-purpose — Accept the deployment-wide pause of marked reclamation through cleanup plus one grace window, and operator repair of blocking records, for the intended store sizes and restore procedure — functional tests establish safety, not operational suitability (docs/design/architecture/06-runtime-view.md:92, brief.md:412).
- [ ] `crates/custodian/src/orphan_identity.rs:686`: **no test checks that a block early in a lap stops the marker at the lap's end.** Mutating `let clean = lap.clean && …` to `let clean = true && …` (the lap no longer remembers an earlier block) passes every test. The integration legs (J3a, J4, K1, …) all run with the 65,536 window, so none of them crosses a window boundary after a block. Concrete failing case, as a unit test over `run` with window 2:
- [ ] `crates/custodian/src/orphan_identity.rs:951` and `:1637`: **the "whole-chunk namer ⇒ block" rule has no test for the obligation side.** Two mutants survive every test: dropping `.or(ev.obligation_whole.as_ref())` (M34), and never recording `obligation_whole` (M39). Concrete failing case, through the production `Reading`:
- [ ] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:
- [ ] **smaller guards that are implemented but untested** (each mutant survives every test; all are damage-only paths, so low priority):
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-file search across merged history and closed/rejected work in the real repository — the brief records that search, but this target has one synthetic commit and no remotes, so its result cannot be independently substantiated here (brief.md:496, reviewer-target-state.log:1).; `crates/custodian/src/orphan_identity.rs:686`: **no test checks that a block early in a lap stops the marker at the lap's end.** Mutating `let clean = lap.clean && …` to `let clean = true && …` (the lap no longer remembers an earlier block) passes every test. The integration legs (J3a, J4, K1, …) all run with the 65,536 window, so none of them crosses a window boundary after a block. Concrete failing case, as a unit test over `run` with window 2:; `crates/custodian/src/orphan_identity.rs:951` and `:1637`: **the "whole-chunk namer ⇒ block" rule has no test for the obligation side.** Two mutants survive every test: dropping `.or(ev.obligation_whole.as_ref())` (M34), and never recording `obligation_whole` (M39). Concrete failing case, through the production `Reading`:; **smaller guards that are implemented but untested** (each mutant survives every test; all are damage-only paths, so low priority):. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
