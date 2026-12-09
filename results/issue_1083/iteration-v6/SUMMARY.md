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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (52 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — gate exceeded its 7200s timeout
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.67s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1083: prevent stale orphan marks from authorizing premature GC by requiring a completed, restore-aware identity cleanup and a subsequent grace window.

The reader-safety fix reproduces red→green, but one implementation defect remains: the exported block counter stops counting after sixteen records per pass. The independent full-CI rerun also has a synthetic-target limitation; the frozen original CI evidence is green.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, restore invalidation and bounded cleanup termination are explicit, falsifiable obligations; the migration gate follows decision 4 (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1251`; `brief.md:26`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining the new regression file produced 51 failures among 52 executed tests, including G1 and both G2 premature-reclaim cases (`reviewer-red.log:239`, `reviewer-red.log:256`, `reviewer-red.log:401`). |
| C3 Change | PASS | The patch stays within the approved migration/dispatch/test/doc scope, with the expired-lease and seeded-DST deferrals preserved (`crates/custodian/src/gc.rs:773`; `crates/custodian/src/reconciliation.rs:211`; `docs/design/architecture/06-runtime-view.md:92`). |
| C4 Verification (red→green) | PASS | Restoring the fix yields 52/52 integration and 33/33 cleanup unit tests; both TiKV feature checks pass independently; frozen full CI passes, while local full CI lacks the snapshot's advisory-db gitlink, as detailed below (`reviewer-green.log:59`; `reviewer-unit.log:40`; `reviewer-tikv.log:201`; `gate-logs/C4-ci.log:5492`). |
| C5 Causal adequacy | PASS | Conditional stale-mark removal, remembered blocks across windows and restore/lap guards address the unsafe evidence itself; the requested identity gate protects an intentionally untrusted state, so the capability-probe smell does not apply (`crates/custodian/src/orphan_identity.rs:686`, `crates/custodian/src/orphan_identity.rs:1726`; `crates/custodian/src/orphan_identity/tests.rs:1414`). |
| T1 Structure | PASS | The cleanup keeps the metadata trait seam and shared map resolver, and its failure cannot skip the preceding maintenance legs (`crates/custodian/src/orphan_identity.rs:1335`; `crates/custodian/src/reconciliation.rs:216`). |
| T2 Shape | PASS | Canonical marker/lap decoding rejects malformed or impossible checkpoints, and the new persisted records are documented in the living runtime view (`crates/custodian/src/orphan_identity.rs:266`, `crates/custodian/src/orphan_identity.rs:344`; `docs/design/architecture/06-runtime-view.md:92`). |
| T3 Runtime | PASS | Rerun tests demonstrate bounded retained indexes and equal lap counts at 12 and 48 objects; certification samples the shared loop clock after reference reads (`crates/custodian/src/orphan_identity.rs:703`, `crates/custodian/src/orphan_identity.rs:1005`; `crates/custodian/src/orphan_identity/tests.rs:629`; `reviewer-unit.log:40`). |
| T4 Contribution | FAIL | The required batch review has one unresolved defect, independently reproduced as F1; its red is substantiated, while the contribution-artifact audit is deferred to publish (`gate-logs/T4-batch-review.log:13`; `pdca-reviewer-1083-metrics/run.log:4`; `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Count every block independently of the audit-name cap and test the exported counter beyond sixteen records — the current counter understates maintenance damage and omits later causes (`crates/custodian/src/orphan_identity.rs:1886`, `crates/custodian/src/orphan_identity.rs:1910`; F1). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the deployment/restore reclamation pause and store-wide per-pass work for the intended fleet, and confirm the unpublished rejected-work dispositions — public path history was independently checked, but those local attempts are only summarized in the brief (`docs/design/architecture/06-runtime-view.md:92`; `brief.md:501`; `reviewer-prior-art.json:212`). |

**F1 — Exported block counts are capped with audit names (P2).** With forty unreadable inode records, the real cleanup emits `orphan_identity_blocks_total{cause="unreadable-record",…} 16`, sixteen named audit events and an unnamed count of twenty-four. `Diagnostics::note` increments its internal count for every record, but calls `emit_noted` only inside the sixteen-name limit; that function contains the metric increment. `finish` emits an unnamed audit event without recovering the missing metric increments. Consequently a cause first encountered after the cap has no counter sample at all (`crates/custodian/src/orphan_identity.rs:1884`, `crates/custodian/src/orphan_identity.rs:1900`, `crates/custodian/src/orphan_identity.rs:1908`).

The existing forty-record unit test checks internal counts, and the integration collector retains audit events while discarding metric events, so both remain green despite F1 (`crates/custodian/src/orphan_identity/tests.rs:645`; `crates/custodian/tests/orphan_identity_cleanup.rs:706`). A reviewer-only probe reused the unchanged integration fixture and linked the built production crate to its real Prometheus exporter. Its assertion expected forty and observed sixteen (`pdca-reviewer-1083-metrics/run.log:4`). Reproduce with `./pdca-reviewer-1083-metrics/probe reviewer_exported_counter_counts_all_unreadable_records --exact --nocapture`. Separate counting from naming and add an exporter regression covering overflow and a second cause encountered after the cap. No production source was edited for this probe.

**Verification evidence supports the safety change, with bounded claims.** Independent commands in the disposable target were `cargo test --offline -p wyrd-custodian --test orphan_identity_cleanup` before and after the stash, then `cargo test --offline -p wyrd-custodian --lib orphan_identity::tests`, `cargo xtask ci`, and the two TiKV clippy commands from the gate configuration with `--offline`. The stash was restored; `git apply --reverse --check ../patch.diff` and `git diff --check` both succeed (`reviewer-target-state.log:13`). Source citations above are relative to `$PDCA_TARGET`; review-input and reviewer-evidence citations are relative to this report's directory.

- **Full CI host caveat:** the local rerun reports two failures with one cause: the synthetic repository has no `.github/advisory-db` gitlink, which fails both the index test and the advisory-pin step (`reviewer-ci.log:4268`, `reviewer-ci.log:4948`). The patch does not touch that path. The simulation suite passes, including the long-running drain case (`reviewer-ci.log:4866`). The frozen original CI log shows typos, docs rendering, build/test, dependency checks and simulation completing successfully (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:4790`, `gate-logs/C4-ci.log:5492`). This is a target-metadata caveat for the human, not a C4 patch failure.
- **External build dependencies exercised:** typos and the docs renderer ran in the local CI attempt; both real TiKV feature compiles completed (`reviewer-ci.log:2`; `reviewer-ci.log:7`; `reviewer-tikv.log:102`, `reviewer-tikv.log:201`). No shim or code-read substitute was used to claim compilation.
- **Diff coverage remains unverifiable:** the frozen run timed out after 7,200 seconds and ends while starting the server coverage suite; it supplies no final changed-line coverage result (`gate-logs/C4-diff-cov.log:7`, `gate-logs/C4-diff-cov.log:299`). No coverage percentage or coverage pass is claimed.
- **Mutation gate: N/A this round:** configuration schedules it for the settled round; there is no completed mutation result in this evidence bundle (`check-gates.json:66`).
- **Contribution artifacts: N/A:** the gate found the PR description absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).

**Prior art was checked by affected source path.** Independent GitHub queries retrieved complete first-page main histories for `gc.rs` (31 commits) and `reconciliation.rs` (16 commits), and no history for the new cleanup module or regression file. Closed-PR searches by those paths recover the earlier GC/protection work and #1138; the cleanup-path and closed-unmerged orphan searches return no matches (`reviewer-prior-art.json:5`, `reviewer-prior-art.json:134`, `reviewer-prior-art.json:203`, `reviewer-prior-art.json:212`). The unpublished rejected iterations remain grounded in `brief.md:501`, so their completeness is included in the human validation decision. Accepted deferrals #1085 and #660 are not reopened. Tier-1 disk-fault and Tier-2 kill/reconstruct observation would complement the in-process evidence for deployment, without replacing the existing tracked DST deferral.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup gate)

Bottom line: the gate, the walk and the drop guards held up. I re-ran the tests, ran 42 hand-made mutations and wrote two probe tests. I could not make GC reclaim a fragment early. One design claim does not hold: a persistent reaper refusal can still keep the marker unwritten. There are also two untested block rules, and I confirm the counter defect the T4 gate already blocks on.

## Findings

- NEEDS-HUMAN [human] — **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
  - **Probe** (run in a scratch copy, then deleted): J3b's fixture (a production Complete, then a stale legacy mark on the published fragment) with `hold_drain(true)`.
    - 50 steps, with the clock advanced one grace window each: no marker.
    - Then an unrelated object was unlinked through production `unlink`. After 5 more full passes (step + GC), its fragments were all still kept. Marked GC stopped for good.
  - **How it arises without damage.** The brief's Production reach (c) (`brief.md:432-435`) names a source that comes from normal operation: a repair's mark on a position that a leftover part record still names. Under a refusal, every Complete leaves its part records in place for good, so any repair of a multipart object's fragment produces this block.
  - **Claims this makes false.** The brief's invariant ("nothing outside the cleanup's own inputs (a reaper refusal) can hold", `brief.md:294-297`) and Production reach (d) (`brief.md:436`). The new docs sentences are also wrong in this case (`docs/design/architecture/06-runtime-view.md:92`): "a refused budget profile pauses multipart retirement and nothing else" and "clears without a human once the drain retires that part record". The D1 test (`crates/custodian/tests/orphan_identity_cleanup.rs:1382`) only uses a store with no staged block, so it cannot catch this.
  - **Decision needed.** Accept the coupling and correct the docs and brief wording, or decouple the records drain (or the published-part rule) from the profile check.

- NEEDS-HUMAN [impl] — **The T4 blocking finding is real.** In `crates/custodian/src/orphan_identity.rs:1884-1890`, the `orphan_identity_blocks` counter is incremented inside `emit_noted` (`:1908-1912`), which only runs while `named.len() < NAMED_PER_PASS` (16). `emit_unnamed` (`:1922`) only logs and counts nothing.
  - **Concrete case.** K4's 40 unreadable records add 16 to the metric, not 40. Any cause first met after the cap adds nothing.
  - **Second problem with the same counter.** It is named "blocks" but also counts `MalformedKey`, which the code calls "named, not a block" (`:901-902`), and `NoPosition`.
  - **Fix.** Count every `note` (or add the unnamed remainder per cause in `finish`). Count only real blocks under the "blocks" name, or rename it.

- NEEDS-HUMAN [impl] — **Two block rules the brief requires have no test behind them.** Each mutant below passes all 85 tests (52 integration + 33 unit).
  - **(a) J4, staged side** — `orphan_identity.rs:1242`. Changing `Err(_) => self.positions_of(chunk.id)` to `Err(_) => Vec::new()` survives. J4 only tests an *undecodable* `sidx:` entry, which goes through the other path at `:1203-1206`. Nothing tests a *decodable* `part:` or `sidx:` record whose placement the staged rule refuses.
    - Concrete case, as a probe test: part 1 names chunk 9900 with placement `[0, 1]` (RS(2,1) needs 3), there is a legacy stale mark at `(0, 9900:0)`, and 3 steps run.
    - With the fix: no marker. With the mutant: the marker is written (`fence=none certified_at=10000000`) and the stale mark is still in place.
  - **(b) J6, committed whole-chunk namer** — `orphan_identity.rs:943-947`. Dropping `.or_else(|| ev.committed_whole.clone())` survives. In the own-obligation arm (`:962-970`), that line is the only thing that reaches `committed_whole`.
    - Concrete case: a structured mark whose own `retire:bytes:` obligation is present and owes the position, plus a committed inode naming the same chunk with a wrong-length placement.
    - With the fix: blocked (`own-obligation-shared`). With the mutant: left, and the lap certifies.
  - Both paths are reachable only through damage, so this is low priority. Add one test for each.

## Attempted, could not refute

- **Red→green evidence.**
  - Green: rebuilt in a scratch copy; 52/52 integration and 33/33 unit tests pass.
  - Red: the frozen log fails G1/G2 with `(0, FragmentId { chunk: 3000, index: 0 }) was reclaimed` (`tests/orphan_identity_cleanup.rs:1048`). That is the base defect, reached through production code: `reconcile_step`, `complete_upload`, `commit_create`, `md::unlink`.
  - The other 50 tests fail on the base because no cleanup exists to write a marker. That is expected, not a false red.
- **Mutations killed** (each one breaks at least one test):
  - gate closed for stamped and `reclaiming` marks;
  - grace delay after certification, in the gate and in GC's call to it;
  - fence-generation check, in both the gate and the cleanup;
  - drop guards: inode/`seg:` bytes, lap record, unsettled-vs-moot classification;
  - no drops on an incomplete reading;
  - staged class read before committed (R2);
  - own-obligation exemption: five variants;
  - whole-chunk obligation namers;
  - `lap.clean` carried across windows;
  - `clean=no after=head` refused;
  - ahead-of-clock re-walk and its skew budget;
  - stray key in an obligation's `seg:` range;
  - GC answering `Partial` while the gate holds a mark.
- **Mutations that survived but cannot change behaviour:**
  - the marker precondition on lap begin and on certification (`:638`, `:708`): the lap-record precondition already blocks the same races;
  - the re-encode check in `Marker::decode` (`:269`): `fields`, `canonical` and `parse_fence` already reject every other spelling;
  - certification instant from `now_millis` only (`:703`): one `LoopClock` feeds both views (`crates/server/src/custodian.rs:718-723`).
- **Clock (ADR-0009):** the certification instant, the ahead-of check and GC's gate all read the loop's one clock. No second clock source.
- **Ledger key parsing:** GC (`gc.rs:2108`) and the cleanup (`orphan_identity.rs:1069`) use the same canonical-key filter, so the cleanup never skips a key GC would act on.
- **Read-through store:** `resolve_chunk_map` (`crates/core/src/metadata/resolve.rs:436`) never commits, so the error returned by `Observed::commit` (`orphan_identity.rs:1859-1863`) cannot be reached.
- **Existing tests now plant a marker** (`staged_protection.rs`, `staged_repair.rs`, `server/tests/custodian_gc.rs`, the DST rows) instead of earning one through a lap. This does not weaken the production gate. It runs those GC tests with the gate open, which is GC's less cautious mode, so their assertions are at least as strong as before.
- **Missing evidence:** C4-diff-cov timed out (`unverifiable`), so there is no coverage measure of the changed lines. The mutation run above partly makes up for it.
- **Not re-raised, settled by deferral markers:** the expired-lease arm (`// deferred: #1085`, `gc.rs:773-778`, `orphan_identity.rs:1736-1737`) and seeded DST (`// deferred: #660`, `reconciliation.rs:211-215`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **The audit-name cap also truncates the exported block counter.** At `crates/custodian/src/orphan_identity.rs:1886`, `emit_noted` runs only for the first 16 diagnostics, but it also increments `orphan_identity_blocks` (`crates/custodian/src/orphan_identity.rs:1910`). A pass encountering 40 unreadable records therefore exports only 16 increments; causes first encountered after the cap receive none. This confirms the frozen batch-review finding. Emit the metric independently of the name cap, retaining the bounded audit output. Extend the test at `crates/custodian/src/orphan_identity/tests.rs:657` to check exported counts, including a cause encountered after the cap; its current internal-map assertion misses this defect.

No additional actionable correctness, reuse, simplification, or efficiency findings. Reviewed the target source and frozen gate evidence; no tests were rerun and no target files were changed.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: bulk fragments, metadata/namespace, restore-fence state and durability audit; zonal metadata/coordination, the fenced custodian and its D-server delete authority (§14.1–§14.2).

No security findings in this diff. It strengthens the premature-GC defence; no additional weakening, unchecked trust-boundary crossing, disclosure or supply-chain expansion was identified.

- The gate holds stamped and reclaiming marks until a valid, current-generation marker has aged through grace (`crates/custodian/src/gc.rs:704`, `crates/custodian/src/orphan_identity.rs:495`). Cleanup retains earlier blocks across windows and conditions certification and mark deletion on the records it judged (`crates/custodian/src/orphan_identity.rs:686`, `crates/custodian/src/orphan_identity.rs:1726`). These support §14.5 Premature GC and Clock skew mitigations.
- Abuse-case assertions check actual fragment retention through supersede/grace and repeated-restore races, and prevent an early-window block from being forgotten (`crates/custodian/tests/orphan_identity_cleanup.rs:1252`, `crates/custodian/tests/orphan_identity_cleanup.rs:3312`, `crates/custodian/src/orphan_identity/tests.rs:1414`; §14.6–§14.7 Premature GC). Existing safety assertions remain in place. The explicit expired-lease and seeded-DST deferrals (#1085, #660) are not reopened.

Reading-only review of the target source, SECURITY.md, threat model, relevant ADRs and supplied evidence. Frozen logs report CI success and 52 integration tests passing with the fix; no builds or tests were run here. The frozen batch gate remains failed on its diagnostic-counter finding; this advisory makes no acceptance decision.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Count every block independently of the audit-name cap and test the exported counter beyond sixteen records — the current counter understates maintenance damage and omits later causes (`crates/custodian/src/orphan_identity.rs:1886`, `crates/custodian/src/orphan_identity.rs:1910`; F1).
- [ ] Validation — fitness-to-purpose — Approve the deployment/restore reclamation pause and store-wide per-pass work for the intended fleet, and confirm the unpublished rejected-work dispositions — public path history was independently checked, but those local attempts are only summarized in the brief (`docs/design/architecture/06-runtime-view.md:92`; `brief.md:501`; `reviewer-prior-art.json:212`).
- [ ] **A reaper refusal can still keep the marker unwritten for as long as it lasts, which contradicts D1's purpose.** The cleanup now runs whatever `reap()` answers (`crates/custodian/src/reconciliation.rs:216-224`). But the records drain that clears a published part's leftover `part:` records (`parts_step`, `crates/custodian/src/retirement.rs:946`) is part of the retirement leg, and that leg still runs only `if reap(...)` (`reconciliation.rs:190`). A stale mark that a leftover part record names blocks the lap (`crates/custodian/src/orphan_identity.rs:972-974`; J3b). Under a refusal, that block never clears.
- [ ] **The T4 blocking finding is real.** In `crates/custodian/src/orphan_identity.rs:1884-1890`, the `orphan_identity_blocks` counter is incremented inside `emit_noted` (`:1908-1912`), which only runs while `named.len() < NAMED_PER_PASS` (16). `emit_unnamed` (`:1922`) only logs and counts nothing.
- [ ] **Two block rules the brief requires have no test behind them.** Each mutant below passes all 85 tests (52 integration + 33 unit).
- [ ] **The audit-name cap also truncates the exported block counter.** At `crates/custodian/src/orphan_identity.rs:1886`, `emit_noted` runs only for the first 16 diagnostics, but it also increments `orphan_identity_blocks` (`crates/custodian/src/orphan_identity.rs:1910`). A pass encountering 40 unreadable records therefore exports only 16 increments; causes first encountered after the cap receive none. This confirms the frozen batch-review finding. Emit the metric independently of the name cap, retaining the bounded audit output. Extend the test at `crates/custodian/src/orphan_identity/tests.rs:657` to check exported counts, including a cause encountered after the cap; its current internal-map assertion misses this defect.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — gate exceeded its 7200s timeout
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-
- [ ] **The cleanup is not safely one-time without child-2 active.** `brief.md:24-29,118-129,236-239` acknowledges move-created stale marks but puts child-2 (#1084) alongside this child, outside its scope; marker validity depends only on the restore generation. The target's committed repair writes and adopts a destination without clearing its existing mark (`crates/custodian/src/reconstruction.rs:1212-1226`; the repoint batch pins the root, not destination marks, `crates/core/src/metadata.rs:3577-3596`). A move away and back can therefore recreate a live stale-marked position after cleanup completes. Complete can then supersede it without refreshing that mark (`crates/core/src/multipart/complete.rs:1809-1848`), recreating the stated grace violation while the marker remains valid. Make child-2 a prerequisite for activation, or specify joint deployment and cleanup ordering; parallel development alone does not preserve the marker's invariant.
- [ ] **J5's pending-only exception can release a previously blocked live `reclaiming` mark without fresh grace.** `brief.md:61-66,201-212` requires live/staged `reclaiming` marks to block, but pending-only ones to permit completion, followed by GC behaving as on the base. Start with the live-mark fixture J5 explicitly admits; run production Complete to supersede that inode. Complete installs a generation obligation without changing the mark (`crates/core/src/multipart/complete.rs:1809-1848`). The next lap now sees pending-only evidence and may open the gate. GC's `reclaiming` arm deletes immediately, checking neither grace nor the new obligation (`crates/custodian/src/gc.rs:672-679`). This contradicts J5's “after the marker, never resumed by GC without grace” promise. Add this live → Complete → pending-only transition to J5 and reconcile its safety requirement with the requested drain/GC liveness cycle; a current-reference-only blocker is insufficient.
- [ ] **J3 demands incompatible outcomes for publication and records retirement.** `brief.md:54-58` says a published part awaiting the records drain blocks, then says publication permits dropping its mark, and records retirement leaves it “named by nothing.” Design also says “named by any staged record” blocks (`brief.md:215-218`). Production Complete publishes the root while installing a records-only obligation for the selected parts (`crates/core/src/multipart/complete.rs:149-157,1804-1854`): committed and staged references coexist, and removing part records does not itself remove the committed root. Define which class wins during that overlap and separate published, omitted and superseded-part fixtures. An unnamed outcome needs an explicit operation removing the committed reference; the stated sequence cannot verify all the promised verdicts.
- [ ] **The declared prerequisite resolves, but its code is missing from the supplied target.** `dependency-state.json:2-5` lists #1013 as existing and COMPLETE. Nevertheless, `brief.md:116-121,184` assumes its retirement dispatch on the `main` target, whereas the actual `reconcile_step` dispatches only GC, scrub, reconstruction and rebalance (`crates/custodian/src/reconciliation.rs:138-167`), and the module list contains no retirement implementation (`crates/custodian/src/lib.rs:23-31`). `git merge-base --is-ancestor f54db83 HEAD` returned 1: the cited #1013 head is not in this base. G2/J3/J5 require production drains this checkout does not have. Revise the target/stack declaration to include the prerequisite head, or require its integration before Do; otherwise the promised tests require an undeclared second implementation.
- [ ] **A reaper refusal still stops all marked GC, through an ordinary "complete, then delete" of a multipart object.** The retirement leg, including the records drain that retires a published upload's `part:`/`psum:` records, runs only inside `if reap(...)` (`crates/custodian/src/reconciliation.rs:190`). The cleanup blocks on any mark that a staged record names, whatever the mark's age (`crates/custodian/src/orphan_identity.rs:918-919`). A production `unlink` of a just-completed object writes fresh marks on positions its leftover `part:` records still name. While the reaper refuses, those records are never retired, so every lap blocks and the marker is never written. Because the marker gates the whole store, GC then reclaims no marked fragment anywhere, including plain unlink and overwrite marks. That is the outcome the D1 re-plan rejected ("Rejected (human, 2026-12-04)").
- [ ] **a reaper refusal still keeps the marker from being written whenever a stale mark is staged-named.** The builder's own test shows this:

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T5 Judgment — Count every block independently of the audit-name cap and test the exported counter beyond sixteen records — the current counter understates maintenance damage and omits later causes (`crates/custodian/src/orphan_identity.rs:1886`, `crates/custodian/src/orphan_identity.rs:1910`; F1).; **The T4 blocking finding is real.** In `crates/custodian/src/orphan_identity.rs:1884-1890`, the `orphan_identity_blocks` counter is incremented inside `emit_noted` (`:1908-1912`), which only runs while `named.len() < NAMED_PER_PASS` (16). `emit_unnamed` (`:1922`) only logs and counts nothing.; **Two block rules the brief requires have no test behind them.** Each mutant below passes all 85 tests (52 integration + 33 unit).; **The audit-name cap also truncates the exported block counter.** At `crates/custodian/src/orphan_identity.rs:1886`, `emit_noted` runs only for the first 16 diagnostics, but it also increments `orphan_identity_blocks` (`crates/custodian/src/orphan_identity.rs:1910`). A pass encountering 40 unreadable records therefore exports only 16 increments; causes first encountered after the cap receive none. This confirms the frozen batch-review finding. Emit the metric independently of the name cap, retaining the bounded audit output. Extend the test at `crates/custodian/src/orphan_identity/tests.rs:657` to check exported counts, including a cause encountered after the cap; its current internal-map assertion misses this defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1083/review-. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
