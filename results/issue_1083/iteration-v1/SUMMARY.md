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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (29 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 333 mutants tested in 2h: 40 missed, 244 caught, 49 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 10.78s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1083’s orphan-identity cleanup and GC migration gate: two implementation defects remain, including a reproduced reclaim before the reader’s grace expires.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader grace, restore invalidation, bounded progress and the per-mark rules are explicit and falsifiable; `brief.md:38`, `brief.md:180`, `crates/custodian/tests/orphan_identity_cleanup.rs:1283`. |
| C2 Reproduction (red pre-fix) | PASS | Independent stash run compiled against the base and failed all 29 tests; G1 and both G2 cases actually reclaimed protected fragments, rather than merely failing to compile; `review-red.log:53`, `review-red.log:107`, `review-red.log:168`. |
| C3 Change | FAIL | The same-upload exception violates the required staged-over-pending precedence and can certify a stale mark on a publishable part; `crates/custodian/src/orphan_identity.rs:1150`, `crates/custodian/src/orphan_identity.rs:1509`. |
| C4 Verification (red→green) | NEEDS-HUMAN | Decide whether to accept the unmeasured changed-line coverage or obtain it with cargo-llvm-cov — independent red→green, custodian tests and actual TiKV/server compilation pass, but coverage evidence is absent; `gate-logs/C4-diff-cov.log:10`, `review-green-restored.log:36`, `review-host-server.log:175`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix the same-upload protection exception and reject impossible checkpoint phases before trusting certification — three independent probes demonstrate early reclaim, an unjudged mark certified, and a reconciliation panic; `crates/custodian/src/orphan_identity.rs:1150`, `crates/custodian/src/orphan_identity.rs:731`, `review-probe.log:3`. |
| T1 Structure | PASS | The cleanup retains the existing metadata and clock seams, disjoint bookkeeping keys and deployed retirement dispatch, preserving backend independence and one certification clock; `crates/custodian/src/orphan_identity.rs:106`, `crates/custodian/src/retirement.rs:613`. |
| T2 Shape | FAIL | Persisted phase values violate structural invariants without failing decode, contrary to the repository’s metadata boundary; an out-of-range judgment cursor and a missing staged-session identity both survive decoding; `crates/custodian/src/orphan_identity.rs:731`, `crates/custodian/src/orphan_identity.rs:749`, `AGENTS.md:161`. |
| T3 Runtime | FAIL | A fragment was reclaimed at the supersede instant, 60,000 ms before its required grace floor; a damaged checkpoint also panicked the production reconciliation path; `review-probe.log:4`, `review-probe.log:11`, `crates/custodian/src/orphan_identity.rs:1104`. |
| T4 Contribution | FAIL | Two distinct batch-review defects remain independently reproduced; duplicate checkpoint findings are consolidated and the DST findings are settled by #660; contribution-artifact audit is N/A until its mandatory publish rerun; `gate-logs/T4-batch-review.log:13`, `brief.md:253`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm that the unpublished #1014/#636/#637 rejection history is fully discharged by this brief — path-based merged-history and closed/rejected-PR searches ran, but those local attempts are not supplied and their dispositions cannot be independently compared; `brief.md:346`, `brief.md:354`, `review-prior-art.json:176`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether deployment-wide marked-GC suspension until cleanup plus one grace window, and operator resolution of blocking records after deployment/restore, meet operational needs once the defects are fixed; `docs/design/architecture/06-runtime-view.md:84`, `brief.md:298`. |

**Two defects need implementation changes.** The regression suite demonstrates the intended base bug, but does not establish that every certified marker is safe. Findings below are grounded in the supplied, patched `$PDCA_TARGET`; source paths are relative to that target. Briefs, gate logs and `review-*` evidence paths are relative to this review directory.

1. **[P1] An obligation’s upload ID is insufficient to exempt a staged reference.** At `crates/custodian/src/orphan_identity.rs:1150`, every staged namer sharing the mark token’s upload ID becomes `own_staged`, including records outside that obligation’s payload. At `crates/custodian/src/orphan_identity.rs:1500` and `:1509`, an extant own obligation permits the mark to survive without considering `own_staged` or requiring that the obligation actually name this position. A part-scoped `{chunks}` obligation can therefore protect unrelated retired chunks while suppressing the blocker on a still-publishable part of the same upload.

   The independent probe creates the session through production Create, stages a part, and plants a stale structured mark whose token names an unrelated `{chunks}` obligation of that upload. Cleanup certifies at `10,000,000` with the mark intact. The production drain then discharges that unrelated obligation. After the certification grace, production Complete publishes the part; the fixture applies the records drain’s exact `part:`/`psum:` deletes; another production Complete supersedes it. GC-only passes reclaim its fragment at `10,060,000`, the supersede instant, instead of holding it until at least `10,120,000`. Observations and failing safety assertion: `review-probe.log:3`. The fixture can exhibit the forbidden failure and did so.

   Restore the brief’s staged-block precedence, or prove an exemption against the exact token/payload and the staged record it owns. Add the same-upload case: the submitted J6 staged test uses upload 1 for the part but upload 9 for its obligation, so it never exercises the exception (`crates/custodian/tests/orphan_identity_cleanup.rs:1870`, `:1882`). This is an implementation defect, not an unresolved choice of root cause.

2. **[P1] The checkpoint decoder accepts impossible phases as trusted progress.** `Lap::decode` reads `Phase::Judge { next }` without checking it against `positions.len()` (`crates/custodian/src/orphan_identity.rs:749`). `judge` treats an out-of-range index as completion (`:1478`), and an untainted final window can then certify (`:891`). The independent probe stores one live stale-marked position with `next = 2`; the next production reconciliation writes a marker while leaving that mark untouched (`review-probe.log:14`). This is a structurally impossible state, distinct from the explicitly out-of-scope canonical-but-wrong ledger position.

   The same decode boundary accepts an active staged range with no session (`crates/custodian/src/orphan_identity.rs:732`). The second checkpoint probe reaches the `expect` at `:1104` and panics; the damaged record remains available to break subsequent passes (`review-probe.log:11`). Validate phase-specific invariants at decode and restart invalid laps, including the judgment bound, active session identity and associated cursor/range relationships. Test malformed states through the production resume path, not only encode/decode round trips.

**The independent checks reproduce the claimed improvement and expose its limits.** Only tracked patch changes were stashed, retaining the added regression test; the patch was restored before subsequent checks. `git apply --reverse --check ../patch.diff` succeeds on the final target, and `git diff --check` passes. No implementation or submitted test was edited. The probes copy the submitted fixture into `review-probe.rs` and link the actual compiled target libraries; `review-probe-command.txt` records the build command. Run `./review-probe reviewer_ --nocapture` from this directory to reproduce all three failures.

| Evidence | Result | What it establishes |
|----------|--------|---------------------|
| Independent base run | PASS for reproduction | `cargo test -p wyrd-custodian --test orphan_identity_cleanup --offline`: 29 assertion failures, including premature reclaim; `review-red.log:230`. |
| Independent restored run | PASS | The same command with the patch restored: 29 passed; `review-green-restored.log:36`. |
| Independent custodian suite | PASS | `cargo test -p wyrd-custodian --offline`: 564 passed, 0 failed, 1 ignored across 37 test executables; `review-custodian-tests.log`. The ignored test was not counted as exercised. |
| Independent source/doc checks | PASS | Custodian all-target clippy with warnings denied, workspace format check, typos, docs lint, and rendering/link audit of 102 pages pass; `review-custodian-clippy.log`, `review-fmt.log`, `review-typos.log`, `review-docs-lint.log`, `review-docs-render.log`. |
| Independent host feature checks | PASS | Both actual clippy builds pass with `WYRD_TIKV_TOOLCHAIN=1`: metadata-tikv with `tikv`, and server with `tikv,etcd`; `review-host-tikv.log:146`, `review-host-server.log:175`. No tool alias or shim was introduced. |
| Frozen C4-ci | PASS from captured evidence | Full workspace and DST CI completed with `xtask ci: all checks passed`; `gate-logs/C4-ci.log:5336`. The entire instance-root CI wrapper was not independently rerun. |
| Frozen C4-diff-cov | NEEDS-HUMAN | cargo-llvm-cov was unavailable; no changed-line coverage was measured; `gate-logs/C4-diff-cov.log:10`. This is a verification limitation, not a compilation defect. |
| Frozen C5-mutants | FAIL from captured evidence | 333 tested: 40 missed, 244 caught, 49 unviable; `gate-logs/C5-mutants.log:53`. This two-hour campaign was not independently rerun. A survivor is not automatically a production defect. |
| Frozen T4-batch-review | FAIL, triaged | Seven raw entries reduce to the two defects above, two duplicate checkpoint reports, and three DST reports declined as already deferred; `gate-logs/T4-batch-review.log:13`. |
| Frozen T4-contribution | N/A | PR-description artifacts are absent by design; the substantive contribution audit must rerun at publish; `gate-logs/T4-contribution.log:10`. |

The mutation evidence does identify limits to the tests beyond an aggregate count: replacing `pinned` with an empty batch survived, even though its preconditions protect certification against restore-fence/lap races (`gate-logs/C5-mutants.log:44`; `crates/custodian/src/orphan_identity.rs:1656`, `:1695`). That log supports a missing regression, not a claim that the current preconditions are absent. Conversely, canonical-number helper mutations can be redundant with the marker’s final exact re-encode check (`crates/custodian/src/orphan_identity.rs:260`); the 40 survivors should not be presented as 40 defects.

**The standing rubric settles the DST reports and leaves two human evidence decisions.** Seeded DST is explicitly assigned to #660 outside this child’s scope (`brief.md:253`). Under `AGENTS.md:215`, that tracked deferral is settled; the three batch-review requests for new DST cases are not re-raised. The GC gate is the requested migration precondition, not a capability probe hiding an eager/load-time side effect, so the C5 symptom-guard trigger does not apply. This review makes no DCO finding.

The brief’s named external dependencies were exercised: typos and the docs renderer ran independently, and both real TiKV feature builds passed. The missing coverage tool remains visible in C4. No `INTEGRATION.md` is present in the supplied target or bundle, so this report cannot independently enumerate any additional human-only items from its §4.

Prior-art investigation used affected paths, not just issue titles. At the target’s recorded base `739c67fde6e2adbcb30199e0f214af7bfe4863c0`, GitHub commit queries for `crates/custodian/src/gc.rs` and `crates/custodian/src/retirement.rs` returned the preceding GC/drain changes; the new `orphan_identity.rs` path had no history. Closed-PR searches named those paths and the new test path explicitly. The closed/unmerged GC-path search returned [PR #647](https://github.com/getwyrd/wyrd/pull/647), whose changed-file inventory confirms the affected GC path; the corresponding retirement-path search and the new identity module/test searches returned no matches. Query results and limitations are recorded in `review-prior-art.json`. These searches do not recover the unpublished attempts named in the brief, so their disposition remains the specific T5 decision owed.

Fitness sign-off should consider the documented reclamation pause and blocked-record handling after the two defects are corrected. The existing Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns are appropriate follow-up observation for this custodian change (`AGENTS.md:78`, `AGENTS.md:81`); neither is represented here as an exercised deployment test or a new merge gate.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1083 (orphan-identity cleanup gate)

**What I tried to refute and couldn't.**
- **The red→green evidence holds.** In `gate-logs/C4-verify.log`, G1 and both G2 legs go red on the base for the right reason: "(0, FragmentId …) was reclaimed" at `crates/custodian/tests/orphan_identity_cleanup.rs:1118`. They go green through `reconcile_step` with the deployed contexts (`orphan_identity_cleanup.rs:1006-1063`) and through the production `commit_overwrite`, `unlink` and `complete_upload`.
- **The gate arm is correct.** `crates/custodian/src/gc.rs:700` holds `Stamped` and `Reclaiming` marks while the gate is closed.
- **The read order is sound.** Staged, then committed, then pending is kept across passes (`orphan_identity.rs:1048-1058`). I found no move that runs against that order. There is no chunk-sharing copy (CopyObject is refused).
- **Drops are safe.** Every drop requires the mark's exact bytes and the namer's exact bytes. Unlink and overwrite rewrite the mark, and Complete replaces the root, so a racing drop loses.
- **The J5a grace-delay argument holds.**
- **One clock.** The certification instant and GC's `now_millis` both read `LoopClock` (`crates/server/src/custodian.rs:718-723`).
- **Restore invalidates the marker.** `open_generation` opens a new fence generation, so a marker brought back by an image no longer counts.

**What I could refute** is scale, the record-only side effect, and test coverage.

- NEEDS-HUMAN [human] — **The lap's cost grows with the size of the whole store, not with the number of stale marks, and marked reclamation stays stopped until it finishes.**
  - Every new window starts its class reading over from the beginning (`crates/custodian/src/orphan_identity.rs:1018`, `:1048-1058`). It lists every `mpu:` session one key per read (`:1076-1086`), then reads that session's `sidx:` and `part:` ranges. It also reads all of `inode:` and all of `retire:bytes:` again.
  - A window holds only `WINDOW_MARKS = 32` marks (`:165`), and a pass gets `READS_PER_PASS = 256` reads (`:184`). The deployed loop runs every 30 s (`crates/server/src/cli.rs:947`).
  - **Concrete case: 1M committed inodes.** The committed class alone needs about 3,907 reads per window, which is at least 16 passes (about 8 minutes) per 32 marks. A ledger of 100k marks is about 3,125 windows, so about 17 days with every marked fragment held (`gc.rs:700`).
  - **Sessions make it worse.** 1,000 listed sessions add at least 3,000 reads per window, about 12 more passes.
  - **The backlog grows meanwhile.** Inline unlinks keep writing marks, about half of them ahead of the walk, and GC reclaims none of them while the gate is closed. Deleting one RS(4,2) object a minute already outpaces the roughly 4 marks a minute this case judges.
  - **Claims that don't hold at this scale:**
    - the brief's Production reach (a), "completes in a few passes";
    - the docs line "on a store with no stale records, a few passes" (`docs/design/architecture/06-runtime-view.md:84`);
    - K3's 4-pass bound, which is proven on 30 objects only (`orphan_identity_cleanup.rs:2402-2423`).
  - **Decision needed:** accept this cost, or require a bound that holds at any store size (for example, read the reference classes once for many windows).
- NEEDS-HUMAN [human] — **The operator one-shot's exit status now depends on the cleanup.**
  - The cleanup also runs on the record-only arm (`crates/custodian/src/retirement.rs:603-615`, through `reconcile_record_only` at `:571-583`). That arm is the operator one-shot `wyrd custodian --reap-abandoned-uploads`.
  - **Concrete case:** a store with no marker, nothing to reap, and one `inode:` value that won't decode.
    - On the base, the one-shot exits 0, "satisfied".
    - With this patch, the cleanup marks the inode unreadable (`orphan_identity.rs:1216-1221`). The leg answers `Blocked`, and the one-shot prints "BLOCKED … (NEEDS-HUMAN)" and exits with FAILURE (`cli.rs:1212-1229`).
    - On a large store it prints "partial — re-run" for as many runs as the lap takes (see the scale finding above).
  - **The test edits hide this.** `crates/server/tests/multipart_reaper.rs`, `multipart_operator_abort.rs` and `crates/custodian/src/reaper/tests.rs` plant a marker so the old one-shot assertions stay green. No test pins the new behaviour.
  - **The docs don't cover it.** The new paragraph says only that the cleanup "rides every repair-loop pass" (`06-runtime-view.md:84`), and the doc comment on `reconcile_record_only` doesn't mention it either.
  - **Decision needed:** the brief did ask for both arms. Should the cleanup's blocks fail the reaper one-shot? Either way, the behaviour needs a test and a docs line.
- NEEDS-HUMAN [impl] — **The brief requires the marker write to require the fence record's bytes. No test checks that requirement, or the lap's own compare-and-swap.**
  - The mutant `pinned -> Default::default()` survives (`orphan_identity.rs:1694-1698`; `gate-logs/C5-mutants.log`). Under it, every precondition in `certify` (`:1656-1661`) and `persist` (`:1683-1686`) is gone, and the whole suite still passes.
  - No leg runs a second pass (for example, a deposed leader's pass still in flight) or `open_generation` between a certifying or persisting pass's reads and its commit.
  - **Fix:** add a leg where that interleaving makes the loser write nothing.
- NEEDS-HUMAN [impl] — **Four completeness and resume branches are never exercised (surviving mutants).**
  - **(a) `:1368` (`||` → `&&` survives).** No fixture has a `retire:bytes:` obligation with only a `{parts}` component, or only a `session` component, whose `mpu:` record is gone.
    - Under the mutant, a stale legacy mark that only that unlisted part names is judged "named by nothing" (`:1520-1523`), and the lap certifies.
  - **(b) `:1282` (guard → `true` survives).** No committed segmented root has a gap in its `seg:` indices, such as segments 0 and 2 of a 3-segment table.
    - Under the mutant the walk ends with `next == count` and certifies over the missing segment.
  - **(c) `:735` and `:621` (both decode arms can be deleted).** No test ends a pass partway through an `sidx:` range, or partway through a pending segmented generation's `seg:` walk, and then resumes it.
    - The round-trip unit test (`:2012-2032`) leaves out both phases. So R2's "each class's reading spans passes" is unproven for these two sub-states.
    - Under the mutant, every such pass would restart the lap from the head, and no test would notice.
  - **(d) `:1753` (`names -> true` survives).** The R hook fires at commit time (`orphan_identity_cleanup.rs:421-430`), after `pins` (`orphan_identity.rs:1559-1614`) has already re-read the namer.
    - So no test moves the namer between the class reading and the drop's re-read, and the "namer no longer names it → unsettled" path (`:1530-1532`) is dead in tests.
- NEEDS-HUMAN [human] — **A marker stays valid across a custodian rollback.**
  - Validity depends only on the restore-fence generation (`orphan_identity.rs:301-307`).
  - Suppose the custodian is rolled back to a pre-#1083 build after certification, then rolled forward. The rollback build ignores the gate. On roll-forward, the old marker reopens the gate at once, and nothing re-checks marks written in between.
  - 0016's own list of stale-mark sources includes "older custodians". I can't name a specific shipped build that leaves such a mark, so this is a question about the validity model, not a proven failing case.
- **I agree with the existing T4 blocking findings and add one piece of evidence; I am not re-filing them.**
  - The lap-record decoder does not check that the stored state is consistent. `Lap::decode` (`:699-770`) accepts `Phase::Staged { session: Some(b"mpu:x"), range: Part(..) }`, and the unit test at `:2014-2016` builds exactly this state and asserts that decode accepts it.
  - Resuming that state panics at `:1101-1104` (`expect("a range is begun only for a session key that parses")`). One damaged `custodian:orphan-identity:lap` key therefore crash-loops the whole reconcile step, not just the cleanup.
  - `Phase::Judge { next }` past `positions.len()` (`:749`, `:1478`) certifies without judging any mark.
  - I also agree with T4 that the drop and certification paths have no seeded Tier-0 DST coverage. The changed DST scenarios only seed a marker (`crates/dst/tests/custodian.rs`, `certified(...)`).
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:1150`: Matching only the upload ID puts every staged reference from that upload into `own_staged`, which `judge_one` ignores while the mark's obligation exists (`:1509`). A per-part `{chunks}` obligation can owe unrelated chunks while a publishable part in the same upload carries a stale mark naming that obligation. The cleanup then certifies without dropping or blocking that mark. Once the unrelated obligation drains, publishing and subsequently superseding the part can let GC reclaim on the old stamp before the new generation's drain/grace. Restrict the exemption to staged records actually covered by the exact obligation's payload, preserving other staged/whole-chunk blockers. Extend J6 with the same-upload case; its current staged fixture uses upload 1 versus obligation upload 9 (`crates/custodian/tests/orphan_identity_cleanup.rs:1882`).

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:731`: The checkpoint decoder validates encoding but not phase invariants. `Phase::Judge { next }` accepts values greater than `positions.len()` (`:749`), so `judge` immediately reports completion (`:1478`) and an untainted final window can certify without judging its saved marks. Likewise, an active staged range with no session or an invalid session key decodes successfully, then panics at `:1104` on every resume. Re-encoding does not reject either state. Validate phase-dependent bounds and session/cursor structure during decode, restarting invalid checkpoints; add regression cases that demonstrate no panic and no certification over unjudged marks.

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:1245`: The committed walk fetches up to 256 inode records, breaks at the first segmented root, then fetches the remaining records again after walking that root. The pending walk repeats this pattern at `:1415`. With many consecutive segmented records, each record is fetched up to 256 times per orphan window, inflating metadata traffic despite the read-call bound. Continue consuming the current page after a completed segment walk, discarding its remainder only when the pass budget actually runs out, or otherwise avoid fetching a large page that will mostly be discarded.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/orphan ledger and audit records; boundaries: zonal metadata/coordination → custodian delete authority → D servers (§14.1–§14.2).

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:1150` exempts every staged reference sharing the mark token's upload ID, including references outside that retirement's payload. `crates/custodian/src/orphan_identity.rs:1509` then permits certification merely because that obligation exists. A stale structured mark on an unpublished part can therefore survive cleanup while its token names a same-upload compensation obligation for different chunks. After certification and its grace delay, publish the part, drain its records and the unrelated obligation, then supersede it with Complete: GC can reclaim on the stale stamp before the new generation's drain, violating the reader's grace. This weakens **§14.5 Premature GC** (ADR-0011). Require proof that the exact staged reference belongs to the retirement being exempted; retain unrelated and untrusted references as blockers. Add this same-upload/different-payload case to `crates/custodian/tests/orphan_identity_cleanup.rs:1862`, whose staged case currently uses different upload IDs, asserting no certification and no premature reclaim (§14.6–§14.7).

- NEEDS-HUMAN [impl] — `crates/custodian/src/orphan_identity.rs:731` decodes checkpoint phases without validating their structural relationships. A damaged final-window checkpoint with `Judge.next > positions.len()` passes decoding at `crates/custodian/src/orphan_identity.rs:749`; judgment immediately finishes at `crates/custodian/src/orphan_identity.rs:1478`, allowing certification with unjudged stale marks. A later supersede can then lose its reader-safe grace. An active staged range with an absent or invalid session also decodes and reaches the panic at `crates/custodian/src/orphan_identity.rs:1104`, repeatedly stopping maintenance. These weaken **§14.5 Premature GC** and **§14.4 core denial-of-service resilience**, under the malformed-metadata posture of ADR-0045. Validate phase/session/cursor invariants before accepting the checkpoint and restart invalid laps. Add adversarial checkpoint cases asserting rejection, no panic, and no certificate over unjudged marks (§14.6–§14.7).

Reading review only; no builds or tests run. The broader seeded-DST coverage deferral to #660 in the brief is respected.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C4 Verification (red→green) — Decide whether to accept the unmeasured changed-line coverage or obtain it with cargo-llvm-cov — independent red→green, custodian tests and actual TiKV/server compilation pass, but coverage evidence is absent; `gate-logs/C4-diff-cov.log:10`, `review-green-restored.log:36`, `review-host-server.log:175`.
- [ ] C5 Causal adequacy — Fix the same-upload protection exception and reject impossible checkpoint phases before trusting certification — three independent probes demonstrate early reclaim, an unjudged mark certified, and a reconciliation panic; `crates/custodian/src/orphan_identity.rs:1150`, `crates/custodian/src/orphan_identity.rs:731`, `review-probe.log:3`.
- [ ] T5 Judgment — Confirm that the unpublished #1014/#636/#637 rejection history is fully discharged by this brief — path-based merged-history and closed/rejected-PR searches ran, but those local attempts are not supplied and their dispositions cannot be independently compared; `brief.md:346`, `brief.md:354`, `review-prior-art.json:176`.
- [ ] Validation — fitness-to-purpose — Decide whether deployment-wide marked-GC suspension until cleanup plus one grace window, and operator resolution of blocking records after deployment/restore, meet operational needs once the defects are fixed; `docs/design/architecture/06-runtime-view.md:84`, `brief.md:298`.
- [ ] Frozen C4-diff-cov — cargo-llvm-cov was unavailable; no changed-line coverage was measured; `gate-logs/C4-diff-cov.log:10`. This is a verification limitation, not a compilation defect.
- [ ] **The lap's cost grows with the size of the whole store, not with the number of stale marks, and marked reclamation stays stopped until it finishes.**
- [ ] **The operator one-shot's exit status now depends on the cleanup.**
- [ ] **The brief requires the marker write to require the fence record's bytes. No test checks that requirement, or the lap's own compare-and-swap.**
- [ ] **Four completeness and resume branches are never exercised (surviving mutants).**
- [ ] **A marker stays valid across a custodian rollback.**
- [ ] `crates/custodian/src/orphan_identity.rs:1150`: Matching only the upload ID puts every staged reference from that upload into `own_staged`, which `judge_one` ignores while the mark's obligation exists (`:1509`). A per-part `{chunks}` obligation can owe unrelated chunks while a publishable part in the same upload carries a stale mark naming that obligation. The cleanup then certifies without dropping or blocking that mark. Once the unrelated obligation drains, publishing and subsequently superseding the part can let GC reclaim on the old stamp before the new generation's drain/grace. Restrict the exemption to staged records actually covered by the exact obligation's payload, preserving other staged/whole-chunk blockers. Extend J6 with the same-upload case; its current staged fixture uses upload 1 versus obligation upload 9 (`crates/custodian/tests/orphan_identity_cleanup.rs:1882`).
- [ ] `crates/custodian/src/orphan_identity.rs:731`: The checkpoint decoder validates encoding but not phase invariants. `Phase::Judge { next }` accepts values greater than `positions.len()` (`:749`), so `judge` immediately reports completion (`:1478`) and an untainted final window can certify without judging its saved marks. Likewise, an active staged range with no session or an invalid session key decodes successfully, then panics at `:1104` on every resume. Re-encoding does not reject either state. Validate phase-dependent bounds and session/cursor structure during decode, restarting invalid checkpoints; add regression cases that demonstrate no panic and no certification over unjudged marks.
- [ ] `crates/custodian/src/orphan_identity.rs:1245`: The committed walk fetches up to 256 inode records, breaks at the first segmented root, then fetches the remaining records again after walking that root. The pending walk repeats this pattern at `:1415`. With many consecutive segmented records, each record is fetched up to 256 times per orphan window, inflating metadata traffic despite the read-call bound. Continue consuming the current page after a completed segment walk, discarding its remainder only when the pass budget actually runs out, or otherwise avoid fetching a large page that will mostly be discarded.
- [ ] `crates/custodian/src/orphan_identity.rs:1150` exempts every staged reference sharing the mark token's upload ID, including references outside that retirement's payload. `crates/custodian/src/orphan_identity.rs:1509` then permits certification merely because that obligation exists. A stale structured mark on an unpublished part can therefore survive cleanup while its token names a same-upload compensation obligation for different chunks. After certification and its grace delay, publish the part, drain its records and the unrelated obligation, then supersede it with Complete: GC can reclaim on the stale stamp before the new generation's drain, violating the reader's grace. This weakens **§14.5 Premature GC** (ADR-0011). Require proof that the exact staged reference belongs to the retirement being exempted; retain unrelated and untrusted references as blockers. Add this same-upload/different-payload case to `crates/custodian/tests/orphan_identity_cleanup.rs:1862`, whose staged case currently uses different upload IDs, asserting no certification and no premature reclaim (§14.6–§14.7).
- [ ] `crates/custodian/src/orphan_identity.rs:731` decodes checkpoint phases without validating their structural relationships. A damaged final-window checkpoint with `Judge.next > positions.len()` passes decoding at `crates/custodian/src/orphan_identity.rs:749`; judgment immediately finishes at `crates/custodian/src/orphan_identity.rs:1478`, allowing certification with unjudged stale marks. A later supersede can then lose its reader-safe grace. An active staged range with an absent or invalid session also decodes and reaches the panic at `crates/custodian/src/orphan_identity.rs:1104`, repeatedly stopping maintenance. These weaken **§14.5 Premature GC** and **§14.4 core denial-of-service resilience**, under the malformed-metadata posture of ADR-0045. Validate phase/session/cursor invariants before accepting the checkpoint and restart invalid laps. Add adversarial checkpoint cases asserting rejection, no panic, and no certificate over unjudged marks (§14.6–§14.7).
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — cargo-llvm-cov is not installed, so diff coverage was not measured
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 7 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- [ ] **J5's pending-only exception can reopen the exact grace violation being fixed.** `brief.md:85` admits a `reclaiming` mark under a committed reference and requires blocking, but `brief.md:87` and `brief.md:333-335` stop blocking once only retirement obligations name it. Start with that admitted state on a flat committed object, then run production Complete before cleanup finishes. Complete installs the superseded-generation obligation without replacing the mark (`crates/core/src/multipart/complete.rs:1821`, `:1844-1856`, `:1904-1910`). Cleanup can now certify under J5; the drain waits for GC (`crates/custodian/src/retirement/marks.rs:477-479`), and GC resumes the old intent with **no grace or obligation check** (`crates/custodian/src/gc.rs:685-691`). A reader of the just-superseded generation loses its grace. The existing J5 cycle plants the intent *after* Complete (`brief.md:89-90`), so it does not test this transition. Add the committed → Complete → pending-only regression and specify how stale intents remain blocked or receive valid protection. Resolve this against the prohibition on a GC protocol change (`brief.md:200-201`); the current exception and promised invariant cannot both stand.
- [ ] **J3 assigns incompatible outcomes to publication and omits the operation that would make the fragment unnamed.** `brief.md:75-77` requires a published part awaiting its records drain to block; `brief.md:78` says publication makes a later lap drop the mark. On the target those references coexist: `StagedSet` includes every surviving part regardless of session phase (`crates/custodian/src/gc.rs:1441-1447`, `:1542-1544`). The design also gives both drop and block rules for this overlap (`brief.md:340-341`) without explicit precedence. Further, draining published-part records does not make the fragment “named by nothing” as `brief.md:79-80` requires: that drain deletes `part:` and `psum:` keys (`crates/custodian/src/retirement.rs:947-949`), leaving the published inode. Specify separate fixtures or the missing supersede/unlink, and give one expected verdict for a position named by both committed and staged records. Otherwise a faithful production test cannot establish the stated sequence.
- [ ] **The completion proof omits the read ordering that prevents a false “unnamed” verdict.** `brief.md:324-328` lists committed maps before staged records; although `brief.md:269` cites source-first reads, the design and race criteria never require or test ordering across these classes. The target explicitly warns that reading inodes first, then publishing and draining the part records, can miss the fragment in both sets (`crates/custodian/src/gc.rs:434-438`, `:1525-1531`). Follow that interleaving with a stale mark: cleanup leaves it as unnamed and can write the marker; a later Complete supersede exposes the original early-reclaim bug. Exact-byte guards on **drops** (`brief.md:348-352`) do not protect this **leave** decision, and R only pauses before drop commits (`brief.md:102-108`). Require source-before-destination reads across publication and retirement, including scans resumed across passes, and add a publication/records-drain interleaving that must not certify the stale mark.
- [ ] size backstop — this slice is behaving oversized: patch is 242 KB (threshold 100 KB); patch touches 26 files (threshold 20). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Do not split: production logic is ~83 KB (orphan_identity.rs ~80 KB + gc/retirement/lib ~3.5 KB), under the 150 KB split threshold; the 242 KB / 26-file size is mostly tests and marker-seeding edits. Keep the brief; fix these: 1. Same-upload exemption (orphan_identity.rs:1150, :1509) is too broad — reproduced early reclaim at the supersede instant, 60 s before grace (review-probe.log:3). Exempt only staged records covered by the mark's exact obligation payload; keep staged-over-pending precedence otherwise. Add a J6 same-upload/different-payload case asserting no certification and no premature reclaim. 2. Lap checkpoint decode (:731, :749) accepts impossible phases: Judge.next > positions.len() certifies over unjudged marks; a staged range with no/invalid session panics at :1104 every pass. Validate phase/session/cursor/range invariants at decode and restart the lap on invalid state. Test damaged checkpoints through the production resume path (no panic, no certificate). 3. Close surviving-mutant gaps: a leg where a concurrent pass / open_generation lands between certify/persist reads and commit (loser writes nothing — `pinned` mutant :1694); `{parts}`-only / session-only obligation with missing mpu: record (:1368); seg: index gap in a committed segmented root (:1282); resume mid-sidx range and mid pending seg walk (:735, :621); namer moving between class reading and drop re-read (:1753). 4. Stop re-fetching the page after each segmented root in the committed and pending walks (:1245, :1415). Design questions (store-size lap cost, reaper one-shot exit status, marker validity across custodian rollback) left to the builder; keep behaviour, but pin the reaper one-shot's new exit behaviour with a test and a docs line.
- By / date: Eduard Ralph / 2026-12-03

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
