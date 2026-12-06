# Result — issue 1083 / orphan-identity-cleanup-gate

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: GC stops trusting a fragment's `orphan:` mark to name the event that last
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (41 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): unverifiable — gate exceeded its 7200s timeout

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.95s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — NOT COMPLETED

The reviewer did not produce a verdict table (reviewer leaf failed: Command '['systemd-run', '--user', '--scope', '--quiet', '--collect', '--property', 'MemoryMax=16G', '--property', 'MemorySwapMax=0', '--property', 'ManagedOOMMemoryPressure=kill', '--', 'codex', 'exec', '--sandbox', 'workspace-write', '--skip-git-repo-check', '-m', 'gpt-6-astra', '-c', 'model_reasoning_effort=xhigh', '-c', 'sandbox_workspace_write.network_access=true', '--json']' returned non-zero exit status 1.).

<!-- pdca:leaf-status human-empty -->

Failure class: **substantive — needs a human.** The leaf ran but did not yield a usable verdict; do not assume an infra blip. See `check-review.error.log` in this bundle for the captured error.

- NEEDS-HUMAN — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup gate)

## The evidence

- I re-ran the green leg on a scratch copy of `$PDCA_TARGET`: `cargo test -p wyrd-custodian --test orphan_identity_cleanup` gives **41 passed**.
- The red leg comes from the frozen `gate-logs/C4-verify.log` and is real for G1/G2. On the base, `g1_…`, `g2_…flat` and `g2_…segmented` panic with "`(0, FragmentId { chunk: 1000000, index: 0 })` was reclaimed" (`tests/orphan_identity_cleanup.rs:1222`). That is the exact defect the brief names.
- Most other legs fail on the base only with "no marker within N passes" (`:1206`). They show that the cleanup exists, not that each rule holds. Per-rule discrimination rests on the mutation reds recorded in `build-notes.md`, which I was not given, so I could not check them.
- The gate's summary line "41 test(s) ran red" contradicts its own log ("1 passed; 40 failed"). The one test that passes on the base is `w1_a_position_the_walk_could_have_ended_a_window_on_resumes_the_lap` (`tests/orphan_identity_cleanup.rs:3079-3118`). It asserts only that some events are absent.
  - I mutated `resume` (`orphan_identity.rs:1052`) to restart silently from a canonical stored position. That test still passed; `k2_*` and `g2_…segmented` caught the mutation.
  - So the suite covers the property even though this test does not. This is a reporting nit, not a refutation.

## Refutations

- NEEDS-HUMAN [human] — **One lap costs roughly (ledger size × `inode:` namespace size), so on a modest store under ordinary delete traffic the marker is never written and marked reclamation stops for good.** Production reach (a) and the docs promise the opposite.
  - **Why.** Each 32-mark window re-reads every class from its head. `advance` resets the committed cursor to `after: None` for every window (`crates/custodian/src/orphan_identity.rs:1151-1155`).
    - The constants are `WINDOW_MARKS = 32` (`:169`), `CLASS_PAGE = 256` (`:174`) and `READS_PER_PASS = 256` (`:188`).
    - Sessions are listed one per read (`:1182-1188`).
    - While no marker exists, GC holds every marked fragment (`crates/custodian/src/gc.rs:700-709`). Every unlink or overwrite therefore adds marks that nothing removes, and new chunk ids sort ahead of the cursor.
  - **Probe** (scratch copy, real `Rig`, production `write`/`unlink`; no mark stale; one 30-chunk RS(2,1) object unlinked before each full pass, i.e. 90 marks per pass):
    - Empty namespace: certified on pass 6.
    - 32,768 committed inodes: certified only on pass 168. The ledger grew from 900 to over 15,000 marks, and GC reclaimed none of them.
    - 131,072 inodes: **no marker after 400 passes.** The backlog ahead of the stored position grew from 4,696 to 31,076 marks. The lap judges about 15 marks per pass and loses about 75 per pass. The ledger reached 36,900 marks after 3.3 hours of passes at the default 30 s interval (`crates/server/src/cli.rs:947`).
  - **Extrapolated to 1M objects.** Each window costs about 3,900 inode pages, about 16 passes, so about 2 marks are judged per pass. A 100k-mark ledger then needs about 50k passes, about 17 days, before counting new marks.
  - **Restarts make it worse.** A single block anywhere sends a tainted lap back to the head (`:995-998`). The builder's own test edits record that production repair marks under leftover `part:` records block the lap (`crates/custodian/tests/staged_protection.rs:2862-2863`, `crates/custodian/tests/staged_repair.rs:2340`).
  - Iteration 1 left "store-size lap cost" as a design question for the builder. These numbers say it decides whether the gate ever opens, so a human should choose:
    - accept the cost;
    - restructure the walk so each class is read once per lap, or once per larger batch of windows;
    - bound the ledger in some other way.
- NEEDS-HUMAN [impl] — **The claim of "a few passes" is unwarranted, and K3 cannot catch the problem.**
  - `docs/design/architecture/06-runtime-view.md:84` says marked reclamation resumes "(on a store with no stale records, a few passes)". The probe above has zero stale marks and needs 168 passes at 32k inodes and never finishes at 131k. Restate it as a cost in terms of ledger and namespace size.
  - K3 (`crates/custodian/tests/orphan_identity_cleanup.rs:2969-2994`) uses 30 objects: the whole ledger is three windows and every class is one page. It passes for any per-window cost. It needs a leg whose `inode:` count makes one window cost more than one pass's reads, with the stated bound expressed against store size.
- NEEDS-HUMAN [human] — **The cleanup runs only on steps where the multipart reaper ran, so a reaper refusal now holds all marked GC.**
  - `reconcile_step` dispatches the retirement leg, and so the cleanup, only `if reap(...)` (`crates/custodian/src/reconciliation.rs:189`, `:203`). `reap` answers `false` on `Reaped::Refused` (`:279-282`).
  - The reaper refuses whenever the stored `mpuctl` profile differs from the custodian's own or does not decode (`crates/custodian/src/reaper.rs:16-20`).
  - On the base a refusal paused only multipart retirement. Now, until the first certification and again after every restore, it keeps the marker unwritten. GC then reclaims **no** marked fragment, including plain unlink and overwrite marks that have nothing to do with multipart.
  - The docs line "The cleanup rides every repair-loop pass" (`06-runtime-view.md:84`) is false on a refused step.
  - Decide whether to accept and document this, or to dispatch the cleanup independently of the reaper's verdict.

## The verdict (where the gates and the review may mis-weight)

- NEEDS-HUMAN [human] — **T4 finding #2 (a drop under a pending obligation exposes the fragment to the expired-lease arm) looks out of scope, not a blocker for this diff.**
  - The lease arm (`crates/custodian/src/gc.rs:746-772`) already reclaims every *unmarked* fragment of a superseded generation whose chunk holds an expired `pending:` entry. That applies only under `ExpiredPendingPolicy::Reclaim`, which is not the deployed default.
  - The entry is chunk-wide, so a dropped stale mark only puts that fragment where its unmarked siblings already are.
  - On the base the same fragment was reclaimed early through its stale stamp anyway.
  - The brief lists the expired-lease arm as child-3's. Consider declining it with an issue reference rather than counting it as blocking.
- I agree with T4 findings #1 and #3. `segments` (`orphan_identity.rs:1385-1447`) checks only segment indices and the table count, never the root's `SegmentRef` extents. So it treats a map the shared resolver rejects as readable, which breaks K1's "an unreadable record keeps the marker unwritten" rule. I did not re-derive it; it is already gating.

## Attacks I tried and could not refute

- **The gate arm.** It sits after the committed and staged protection and holds both `Stamped` and `Reclaiming` marks; `Unreadable` stays held. The only fragment deletes are `gc.rs:769` and `:858`.
- **Ledger keys.** GC and the cleanup accept the same canonical keys (`gc.rs` `classify_ledger_entry`; `orphan_identity.rs:869-871`). No mark is reachable by GC but skipped by the lap.
- **The marker.** Its decode is exact-spelling. Certification pins the fence bytes and the stored lap and position, so a concurrent pass, or the one-shot run beside the loop, writes nothing.
- **Restore.** `open_generation` (`crates/custodian/src/restore.rs:918-950`) invalidates both a restored marker and a restored lap.
- **The J5a argument.** GC creates no `reclaiming` mark while no valid marker exists. The lap's pending reading comes before `C`, so the supersede happened before `C`, and the grace delay covers it.
- **The "changed since the window read it" skip.** Every in-tree writer that can change a mark during a lap writes a fresh mark: unlink, overwrite, the drain's re-stamp, the repoint pre-mark.
- **The judgment read budget.** `READS_PER_JUDGMENT = 5` exactly covers the worst path (mark, own obligation, namer, `seg:`, re-read after a lost drop). `Reads::spend` cannot panic.
- **An obligation that owes a session's records with no session record.** This cannot happen in normal operation: the terminal session delete waits for session-scoped obligations to go (`crates/custodian/src/retirement/sessions.rs`, *The terminal delete*).
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **Preserve reader grace when dropping a mark over an expired lease.** `crates/custodian/src/orphan_identity.rs:1677` deletes only the orphan mark. A committed write interrupted before its separate lease release can retain an expired `pending:` entry; after Complete supersedes it, cleanup can drop its stale mark under the pending generation obligation before the drain marks it afresh. With `ExpiredPendingPolicy::Reclaim`, GC then deletes the now-unmarked fragment through `crates/custodian/src/gc.rs:746`, bypassing both the closed migration gate and the latest supersede's reader grace. Make the drop safe against this lease path, including concurrent GC reads. Add a regression retaining an expired lease, holding the drain, and running GC immediately after the drop; the new fixture always selects `Defer` (`crates/custodian/tests/orphan_identity_cleanup.rs:1147`), so it cannot expose this failure.

- NEEDS-HUMAN [impl] — **Validate segment extents against the committed root before certifying.** `crates/custodian/src/orphan_identity.rs:1409` accepts each decoded segment after checking its index, but `SegWalk` retains only the root's segment count (`crates/custodian/src/orphan_identity.rs:1361`). It never compares segment byte offsets and lengths with the root's `SegmentRef` entries, unlike the shared resolver (`crates/core/src/metadata.rs:3172`). Thus individually decodable records with inconsistent extents can produce a completion marker even though normal GC considers the committed reference set unreadable. Repairing that map later leaves the certification valid without another cleanup. Reuse shared segment-validation logic through a bounded, resumable reader, and add an all-decodable bounds-mismatch case that blocks certification until repaired.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger, restore-fence and certification state, durability audit; boundaries: metadata/coordination → fenced custodian → D-server deletion, plus admin maintenance dispatch (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Deleting a mark can bypass reader grace through the expired-lease input.** `crates/custodian/src/orphan_identity.rs:1679` removes the mark without addressing a surviving `pending:<chunk>` lease. Such a lease can remain after a writer commits but fails before its separate release (`crates/core/src/write.rs:346`). Let cleanup drop a legacy mark under a committed object, then supersede that object through Complete and run GC with `ExpiredPendingPolicy::Reclaim` before the retirement drain. The now-unmarked fragment takes the direct deletion arm at `crates/custodian/src/gc.rs:746`, bypassing both the closed migration gate and the superseded reader's grace. Preserve that protection when dropping marks. Add this interleaving with an expired lease and assert no deletion before reader grace; the new fixture always selects `Defer` (`crates/custodian/tests/orphan_identity_cleanup.rs:1147`), so it cannot detect this bypass. Threat model: **§14.5 Premature GC of a still-referenced fragment; §14.6–§14.7 Premature GC** (ADR-0011).

- NEEDS-HUMAN [impl] — **Certification accepts a segmented reference set that the shared resolver rejects.** `crates/custodian/src/orphan_identity.rs:1409` decodes segments and checks their indices/count, but never compares their byte offsets and lengths with the root's `SegmentRef` table. The shared resolver rejects those mismatches at `crates/core/src/metadata.rs:3172`. An internally decodable, shortened segment can therefore hide an original chunk from cleanup, leaving its stale mark while certifying the lap. Repairing the segment does not invalidate that certificate; a subsequent Complete supersede can expose the stale mark to reclamation before the new reader grace expires. Preserve the resolver's bounds validation in the paged walk and block certification on mismatch. Extend the malformed-record cases at `crates/custodian/tests/orphan_identity_cleanup.rs:2623` to assert that a bounds mismatch prevents the marker, including the repair/supersede sequence. Threat model: **§14.5 Premature GC; §14.6–§14.7 Premature GC**, with ADR-0045's strict-maintenance rule.

Reading-only review; no builds or tests run. Frozen evidence reports C4-ci and C4-verify passing; T4-batch-review independently identifies these two defects. Findings are advisory.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] leaf produced no usable verdict (needs a human) — re-run the Check reviewer; this bundle has no advisory review and must not be accepted until one exists.
- [ ] **One lap costs roughly (ledger size × `inode:` namespace size), so on a modest store under ordinary delete traffic the marker is never written and marked reclamation stops for good.** Production reach (a) and the docs promise the opposite.
- [ ] **The claim of "a few passes" is unwarranted, and K3 cannot catch the problem.**
- [ ] **The cleanup runs only on steps where the multipart reaper ran, so a reaper refusal now holds all marked GC.**
- [ ] **T4 finding #2 (a drop under a pending obligation exposes the fragment to the expired-lease arm) looks out of scope, not a blocker for this diff.**
- [ ] **Preserve reader grace when dropping a mark over an expired lease.** `crates/custodian/src/orphan_identity.rs:1677` deletes only the orphan mark. A committed write interrupted before its separate lease release can retain an expired `pending:` entry; after Complete supersedes it, cleanup can drop its stale mark under the pending generation obligation before the drain marks it afresh. With `ExpiredPendingPolicy::Reclaim`, GC then deletes the now-unmarked fragment through `crates/custodian/src/gc.rs:746`, bypassing both the closed migration gate and the latest supersede's reader grace. Make the drop safe against this lease path, including concurrent GC reads. Add a regression retaining an expired lease, holding the drain, and running GC immediately after the drop; the new fixture always selects `Defer` (`crates/custodian/tests/orphan_identity_cleanup.rs:1147`), so it cannot expose this failure.
- [ ] **Validate segment extents against the committed root before certifying.** `crates/custodian/src/orphan_identity.rs:1409` accepts each decoded segment after checking its index, but `SegWalk` retains only the root's segment count (`crates/custodian/src/orphan_identity.rs:1361`). It never compares segment byte offsets and lengths with the root's `SegmentRef` entries, unlike the shared resolver (`crates/core/src/metadata.rs:3172`). Thus individually decodable records with inconsistent extents can produce a completion marker even though normal GC considers the committed reference set unreadable. Repairing that map later leaves the certification valid without another cleanup. Reuse shared segment-validation logic through a bounded, resumable reader, and add an all-decodable bounds-mismatch case that blocks certification until repaired.
- [ ] **Deleting a mark can bypass reader grace through the expired-lease input.** `crates/custodian/src/orphan_identity.rs:1679` removes the mark without addressing a surviving `pending:<chunk>` lease. Such a lease can remain after a writer commits but fails before its separate release (`crates/core/src/write.rs:346`). Let cleanup drop a legacy mark under a committed object, then supersede that object through Complete and run GC with `ExpiredPendingPolicy::Reclaim` before the retirement drain. The now-unmarked fragment takes the direct deletion arm at `crates/custodian/src/gc.rs:746`, bypassing both the closed migration gate and the superseded reader's grace. Preserve that protection when dropping marks. Add this interleaving with an expired lease and assert no deletion before reader grace; the new fixture always selects `Defer` (`crates/custodian/tests/orphan_identity_cleanup.rs:1147`), so it cannot detect this bypass. Threat model: **§14.5 Premature GC of a still-referenced fragment; §14.6–§14.7 Premature GC** (ADR-0011).
- [ ] **Certification accepts a segmented reference set that the shared resolver rejects.** `crates/custodian/src/orphan_identity.rs:1409` decodes segments and checks their indices/count, but never compares their byte offsets and lengths with the root's `SegmentRef` table. The shared resolver rejects those mismatches at `crates/core/src/metadata.rs:3172`. An internally decodable, shortened segment can therefore hide an original chunk from cleanup, leaving its stale mark while certifying the lap. Repairing the segment does not invalidate that certificate; a subsequent Complete supersede can expose the stale mark to reclamation before the new reader grace expires. Preserve the resolver's bounds validation in the paged walk and block certification on mismatch. Extend the malformed-record cases at `crates/custodian/tests/orphan_identity_cleanup.rs:2623` to assert that a bounds mismatch prevents the marker, including the repair/supersede sequence. Threat model: **§14.5 Premature GC; §14.6–§14.7 Premature GC**, with ADR-0045's strict-maintenance rule.
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) unverifiable — gate exceeded its 7200s timeout
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- [ ] **J5's pending-only exception can reopen the exact grace violation being fixed.** `brief.md:85` admits a `reclaiming` mark under a committed reference and requires blocking, but `brief.md:87` and `brief.md:333-335` stop blocking once only retirement obligations name it. Start with that admitted state on a flat committed object, then run production Complete before cleanup finishes. Complete installs the superseded-generation obligation without replacing the mark (`crates/core/src/multipart/complete.rs:1821`, `:1844-1856`, `:1904-1910`). Cleanup can now certify under J5; the drain waits for GC (`crates/custodian/src/retirement/marks.rs:477-479`), and GC resumes the old intent with **no grace or obligation check** (`crates/custodian/src/gc.rs:685-691`). A reader of the just-superseded generation loses its grace. The existing J5 cycle plants the intent *after* Complete (`brief.md:89-90`), so it does not test this transition. Add the committed → Complete → pending-only regression and specify how stale intents remain blocked or receive valid protection. Resolve this against the prohibition on a GC protocol change (`brief.md:200-201`); the current exception and promised invariant cannot both stand.
- [ ] **J3 assigns incompatible outcomes to publication and omits the operation that would make the fragment unnamed.** `brief.md:75-77` requires a published part awaiting its records drain to block; `brief.md:78` says publication makes a later lap drop the mark. On the target those references coexist: `StagedSet` includes every surviving part regardless of session phase (`crates/custodian/src/gc.rs:1441-1447`, `:1542-1544`). The design also gives both drop and block rules for this overlap (`brief.md:340-341`) without explicit precedence. Further, draining published-part records does not make the fragment “named by nothing” as `brief.md:79-80` requires: that drain deletes `part:` and `psum:` keys (`crates/custodian/src/retirement.rs:947-949`), leaving the published inode. Specify separate fixtures or the missing supersede/unlink, and give one expected verdict for a position named by both committed and staged records. Otherwise a faithful production test cannot establish the stated sequence.
- [ ] **The completion proof omits the read ordering that prevents a false “unnamed” verdict.** `brief.md:324-328` lists committed maps before staged records; although `brief.md:269` cites source-first reads, the design and race criteria never require or test ordering across these classes. The target explicitly warns that reading inodes first, then publishing and draining the part records, can miss the fragment in both sets (`crates/custodian/src/gc.rs:434-438`, `:1525-1531`). Follow that interleaving with a stale mark: cleanup leaves it as unnamed and can write the marker; a later Complete supersede exposes the original early-reclaim bug. Exact-byte guards on **drops** (`brief.md:348-352`) do not protect this **leave** decision, and R only pauses before drop commits (`brief.md:102-108`). Require source-before-destination reads across publication and retirement, including scans resumed across passes, and add a publication/records-drain interleaving that must not certify the stale mark.
- [ ] size backstop — this slice is behaving oversized: patch is 305 KB (threshold 100 KB); patch touches 27 files (threshold 20). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Plan
- Iteration delta (if iterating): The brief must settle these design questions; a rebuild against the unchanged brief would repeat them: 1. Lap cost decides whether the gate ever opens. Each 32-mark window re-reads every class from its head (orphan_identity.rs:1151-1155), so one lap costs about ledger size x inode: namespace size. While the gate is closed, ordinary deletes add marks faster than the lap judges them. Adversary probe: 168 passes at 32k inodes; no marker after 400 passes at 131k. Specify a walk that reads each class once per lap (or per large batch of windows), or another way to bound the ledger, with a stated pass bound against store size. K3 needs a leg big enough that one window costs more than one pass's reads. Fix the "a few passes" docs claim (06-runtime-view.md:84). 2. Reaper coupling. The cleanup runs only when reap() returns true (reconciliation.rs:189, :279-282). A reaper refusal (mpuctl profile mismatch) therefore halts all marked GC, including plain unlink/overwrite marks. Decide whether to dispatch the cleanup independently of the reaper, or accept this and document it. 3. Expired-lease interaction (code-review + security-review): after a drop, GC can reclaim the fragment early through gc.rs:746 under ExpiredPendingPolicy::Reclaim. The brief puts the lease arm out of scope (child-3, #1085). Rule explicitly: handle it here, or decline it with a reference to #1085. 4. Implementation defect to carry into the next build: the paged segmented walk (orphan_identity.rs:1409) must check segment extents against the root's SegmentRef table, as the shared resolver does (metadata.rs:3172), and block certification on a mismatch (T4 #1/#3). 5. Consider splitting (pdca split): the patch is 305 KB across 27 files, and orphan_identity.rs grew from about 80 KB to about 109 KB since the last round.
- By / date: Eduard Ralph / 2026-12-03

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
