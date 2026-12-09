# Result — issue 1175 / staged-in-place-no-premark

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: A staged re-place that rebuilds a fragment **in place** still pre-marks that
  position. "In place" means on the server the part record already names for the fragment.
  Only the move's adoption removes that mark, so any move that ends without adopting leaves a
  mark on a position the part record still names. GC later judges the fragment by that mark's
  old stamp and reclaims it inside a reader's grace.
  - **The write.** `repair` pre-marks every destination, in place or not: `orphan:<P> = {t,
    "replace:<chunk>:<t>"}` (`crates/custodian/src/reconstruction/staged.rs:509-531`, the stamp
    at `:514`). Only the adoption deletes that mark (`:598-632`). For an in-place destination it
    skips only the vacated-position mark (`:613-616`).
  - **The leftover.** Every outcome after the pre-mark batch that does not adopt leaves the mark
    on a position the part record names:
    - the session fenced between the write and the adoption by a Complete, an Abort or the
      reaper;
    - the part record rewritten;
    - a store fault on the adoption commit, or a custodian stopped there;
    - a write the D server answered may-have-landed (`:569-583`).
  - **Nothing removes it later, after a publication, a fault or a stop.** After a Complete that
    publishes the part, a store fault on the adoption commit, a stopped custodian or a
    may-have-landed write, the next pass finds the chunk whole and drains the repair obligation
    as a duplicate finding (`staged.rs:287-295`; a chunk published in the meantime is judged by
    the same rule on the committed side, `Gathered::settle`,
    `crates/custodian/src/reconstruction.rs:991-998`). Nothing touches the mark.
  - **An Abort, a reaper fence or a re-upload does replace it.** Each installs a `retire:bytes:`
    obligation that owes the position: Abort's and the reaper's teardown `{session, all}`, and a
    re-upload's `{chunks}` for the prior part (`crates/core/src/multipart/commit.rs:1550-1552`).
    That drain reads the pre-mark as another event's mark and overwrites it with its own
    (`crates/custodian/src/retirement/marks.rs:300-310`, `:455-461`) before the record naming
    the position goes. On those outcomes the stale mark is short-lived and does not lead to the
    reclaim below. The rule still applies to them, and S1(b) checks it before the drain runs.
  - **The reclaim.** Complete publishes the part, and the records drain retires its `part:`
    records. The committed map then names the position, under a mark whose event names no
    retirement (`crates/core/src/metadata/orphan.rs:119-135`: a repoint pre-mark's nonce is not
    a token). A later Complete supersedes the object and writes no mark
    (`crates/core/src/multipart/complete.rs:1903-1915`). GC finds the stamp aged past grace and
    no retirement to wait for (`crates/custodian/src/gc.rs:693-715`, `retirement_draining`
    `:768-774`). It reclaims the fragment before the retirement drain marks it, inside the
    superseded generation's reader grace. This is C-1's forbidden outcome, reached on `main`
    with no restore and no older custodian.
  - **The committed path already keeps this rule.** "A position the placement already names is
    never marked" (`crates/custodian/src/premark.rs:34-49`; the in-place arm at `:478-484`;
    #1084, `a5f076a`, whose round 2 hit the same regression on the committed path). #1084 moved
    the staged re-place onto the shared destination choice (`premark::choose`) but left its
    in-place pre-mark as it was.
  - **Why #1083 needs it.** #1083's orphan-identity marker certifies once and is not re-checked,
    so it rests on no writer leaving a mark on a position a placement still names. #1083's
    iteration-9 review reproduced the reclaim through this writer after certification: two
    in-place rebuilds of one RS(2,1) chunk lost their adoptions, and after the supersede GC left
    1 of 3 fragments of a k=2 chunk (`results/issue_1083/iteration-v9/SUMMARY.md` §5).
- Success criterion: A NEW test file, `crates/custodian/tests/staged_in_place_marks.rs`.
  - **Setup.** Every step goes through `reconcile_step`. A reconstruction step carries the
    reconstruction context and no reaper, as `staged_repair.rs`'s fixture does (`:633-663`). With
    no reaper the retirement leg runs after reconstruction (`reconciliation.rs:264-269`), so
    such a step also runs both drains. A GC-only step carries the GC context alone, as the
    deployed loop builds it (`crates/server/src/custodian.rs:917`), so no drain runs.
  - **Stores.** Use `RedbMetadataStore::in_memory()` and a placement-aware chunk-store double.
    Mirror `crates/custodian/tests/staged_repair.rs`'s `Fixture` for the staged part, its
    `when_a_write_is_stored` hook, and its store wrapper. Test files share no module, so copy
    what you need.
  - **Production paths.** Uploads, publications and supersedes go through production functions:
    `stage_part`/`commit_part`, `complete_upload`
    (`crates/core/src/multipart/complete.rs:1527`) and `abort_session`
    (`crates/core/src/multipart/abort.rs:302`).

  The file shows all of the following.
  - **(S1) No mark outlives an interrupted in-place rebuild.** Set up an `Open` upload's
    committed part that loses one fragment from a server that is still up, so reconstruction
    rebuilds it in place (mirror `a_fragment_lost_from_a_live_server_is_rebuilt_in_place`,
    `staged_repair.rs:2383`). The move stops after the write lands and before the adoption
    commits. One case each:
    - (a) a production Complete publishing the part lands between the write and the adoption
      (the hook of `a_session_fenced_between_the_write_and_the_adoption_strands_nothing`,
      `staged_repair.rs:943`);
    - (b) a production Abort in the same place;
    - (c) the adoption commit fails, through a store fault in the test's store wrapper;
    - (d) the step stops at the adoption, dropped while held there, as
      `move_destination_marks.rs`'s `Interrupt::Crash` does (`:2183-2193`);
    - (e) a stale mark is planted on the in-place position first, then (c) runs: one run with a
      legacy mark, one with another move's structured mark.

    In every case:
    - **before any drain runs**, the in-place position holds no `orphan:` key. Read it inside
      the `when_a_write_is_stored` hook, which is synchronous, through the test's store wrapper
      (as `staged_repair.rs:947-953` applies the fence there). The move's batch has committed and
      the write has landed,
      and in (a) and (b) the hook has not yet committed the Complete or Abort. In (e) this means
      the planted stale mark is already gone. This is the observation (b)'s red rests on (see
      Falsifiability);
    - the rebuilt fragment is on its server;
    - **no position of the chunk's placement holds this move's pre-mark or the planted stale
      mark**. In (a), (c), (d) and (e) no position holds any mark. In (b) the only marks are
      the ones Abort's teardown drain writes, naming its own obligation;
    - a step whose adoption lost does not report `Changed` (a store fault returns its error);
    - within the next steps the repair obligation drains, and no position of the placement
      gains any mark other than (b)'s teardown marks.
  - **(S2) The live gap, end to end.**
    1. Start from S1(a), and separately from S1(c) followed by a production Complete that
       publishes the part.
    2. Run reconstruction steps until the records drain has retired the part's `part:`/`psum:`
       records.
    3. Advance the clock past twice the grace window.
    4. Supersede the object with a production Complete.
    5. Run GC-only steps with the clock inside the supersede's grace: **no fragment of the
       superseded generation is reclaimed**.
    6. Run reconstruction steps, so the drain marks the superseded generation, then GC. Each
       fragment goes no earlier than the grace of its drain mark.

    Also run it with two in-place rebuilds of one chunk whose adoptions were lost one after the
    other (the #1083 iteration-9 probe).
  - **(S3) A mixed move.** A chunk missing two fragments: one is rebuilt in place, one is moved
    to a new server, and the adoption is lost. The new position holds the move's pre-mark, and GC
    reclaims what landed there after grace, as on the base. The in-place position holds no mark.
  - **(S4) What must not change.**
    - (a) A move to a new position still pre-marks it before the write, and its adoption
      consumes the mark.
    - (b) **A Complete landing before the batch of an all-in-place move** makes the batch lose,
      and nothing is written. The batch still commits the move's pins before any write, even
      when it marks nothing.
    - (c) A mark at the in-place position that changes after the move read it makes the batch
      lose, and nothing is written.
    - (d) An in-place write still carries the deadline `stamp + W_write`, fixed at the batch's
      own stamp (`staged_repair.rs:2383`'s `arrivals()` assertion).
    - The existing `staged_repair.rs` legs for new destinations, fences, GC racing the adoption
      and deadlines stay green **with their assertions unchanged**.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: the staged re-place keeps, for a fragment rebuilt in place, the rule the committed
  movers keep:
  - whatever mark the position held goes before any write, conditional on that mark's exact
    bytes and on the batch's existing pins (session, part record, drain key);
  - no mark is written there, so the adoption has none to consume;
  - positions the move newly takes or vacates keep today's rule;
  - the move's batch still commits before any write and anchors the write deadline.

  Docs currency (`AGENTS.md:169-172`):
  - the module doc's sequence and its "no outcome strands a fragment" list (`staged.rs:12-46`);
  - `repair`'s doc and comments (`:454-466`, `:509-513`, `:585-595`);
  - `staged_repair.rs:2380-2382`'s doc comment ("the pre-mark goes on the fragment's own
    position"), with its assertions unchanged;
  - `docs/design/architecture/06-runtime-view.md:40`, which states the in-place rule for
    committed repair: one clause saying a staged part's re-place keeps it too.

  Out of scope:
  - **#1100** (an unreference stamped before the in-place batch and committed after it). Do
    states in `build-notes.md` whether it can reach the staged path. If it can, carry
    `deferred: #1100` as `premark.rs:51-58` does.
  - **#825** (settling aborted pre-marks).
  - **#1083's cleanup, marker and gate** (child-2).
  - **Any edit to proposal 0016** (the human's amendment); unlink and supersede routing (#1085);
    `Cargo.lock` and `deny*.toml`.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (14 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 12 of 12 instrumentable changed lines executed (floor 80%); 12 of 82 changed lines were instrumen
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.69s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1175 fix prevents premature GC after interrupted staged in-place rebuilds in reproduced cases; required seeded Tier-0 coverage remains missing.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Reader-grace safety has falsifiable interrupted-write, supersede/GC, mixed-placement and fence/deadline criteria, with explicit exclusions (`brief.md:75`, `brief.md:105`, `brief.md:119`, `brief.md:184`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new test produced 10 assertion failures and 4 passing controls, including actual premature fragment reclamation (`reviewer-red.log:244`; `crates/custodian/tests/staged_in_place_marks.rs:1139`). |
| C3 Change | PASS | The four-file scope restores the established mover invariant without changing existing test assertions or public APIs; living architecture documentation is current (`crates/custodian/src/reconstruction/staged.rs:565`, `crates/custodian/src/premark.rs:478`, `docs/design/architecture/06-runtime-view.md:40`). |
| C4 Verification (red→green) | PASS | Restoring the patch passed all 14 regressions; all 30 existing staged-repair tests and targeted compiler/scanner checks also passed independently (`reviewer-green.log:21`, `reviewer-staged-repair.log:39`, `reviewer-clippy.log:127`). |
| C5 Causal adequacy | PASS | Removing the premature mark at its writer eliminates the reproduced stale-stamp reclaim; the fix preserves exact-byte fences and new-position evidence and adds no optional-capability probe (`crates/custodian/src/reconstruction/staged.rs:565`, `crates/custodian/tests/staged_in_place_marks.rs:1092`, `crates/custodian/tests/staged_in_place_marks.rs:1207`). |
| T1 Structure | PASS | The existing trait boundaries and shared destination selection remain intact; the private placement predicate introduces no dependency or API expansion (`crates/custodian/src/reconstruction/staged.rs:207`, `crates/custodian/src/reconstruction/staged.rs:355`). |
| T2 Shape | PASS | Changes stay within the specified staged-mover surface, retain existing assertions, and document the settled #1100 exception (`crates/custodian/src/reconstruction/staged.rs:49`, `crates/custodian/tests/staged_repair.rs:2379`, `patch.diff:1`). |
| T3 Runtime | PASS | Batch commitment still precedes every write, deadlines use the context clock, and a lost adoption retains its obligation; no new external await or task lifecycle is introduced (`crates/custodian/src/reconstruction/staged.rs:558`, `crates/custodian/src/reconstruction/staged.rs:579`, `crates/custodian/src/reconstruction/staged.rs:610`, `crates/custodian/src/reconstruction/staged.rs:679`). |
| T4 Contribution | FAIL | The required deep-review disposition remains incomplete because the seeded-coverage finding is unresolved; contribution-artifact auditing itself is N/A until publish (`AGENTS.md:221`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Add a seeded Tier-0 regression reaching in-place mark deletion and lost adoption through supersede/GC—current scripted coverage leaves this destructive concurrent branch outside the mandatory simulation proof (`AGENTS.md:203`, `crates/custodian/src/reconstruction/staged.rs:574`, `crates/dst/tests/custodian.rs:4621`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether this scoped reader-grace repair satisfies #1083's prerequisite and what deployment follow-up is warranted; passing in-process checks do not settle operational fitness (`brief.md:54`, `crates/custodian/tests/staged_in_place_marks.rs:1092`, `AGENTS.md:78`, `AGENTS.md:81`). |

**One implementation finding remains: seeded simulation coverage.** The three entries in the frozen batch-review log describe the same gap, so this report counts it once. The new mark deletion at `crates/custodian/src/reconstruction/staged.rs:574` and adoption bypass at `crates/custodian/src/reconstruction/staged.rs:660` are exercised by ordinary Tokio/redb tests (`crates/custodian/tests/staged_in_place_marks.rs:1043`). The existing seeded staged scenario starts with placement `[0, 1, 3]` (`crates/dst/tests/custodian.rs:4621`), targets fragment 2 on server 2 (`crates/dst/tests/custodian.rs:4663`), and asserts adoption produces `[0, 1, 2]` (`crates/dst/tests/custodian.rs:5059`). Its seed changes fence timing, not that topology (`crates/dst/tests/custodian.rs:5097`). It therefore cannot exercise the in-place branch. Add a seeded regression with a live original destination and explicit reachability assertions for stale-mark removal and lost adoption, then check preservation through publication, supersede and GC. This is a test defect under `AGENTS.md:203`, not evidence that the present production fix loses data. The tracked #1100 and #825 deferrals are settled and are not raised again.

**Independent execution confirms the regression and its fix.** The disposable target's base identifies `be363dbddca08ec8317ca83706f9438941e78adb`; its patch matches the supplied bundle. I ran `git stash push`, retained the untracked regression file, ran `cargo test --offline -p wyrd-custodian --test staged_in_place_marks`, restored with `git stash pop`, and repeated the same test. The base compiled successfully: failures were behavioral assertions, including all three S2 GC-loss cases. The restored patch passed all 14 tests. The 30 unchanged `staged_repair` tests, `cargo fmt --all -- --check`, `cargo clippy --offline -p wyrd-custodian --all-targets -- -D warnings`, `typos`, docs lint and `git diff --check` also passed. Final `git apply --reverse --check ../patch.diff` succeeded, and no stash remains.

The independent diff mutation scan generated four mutants. Three valid mutations of `Destination::in_place` were caught after capping mutation-induced unused-variable lints (`reviewer-mutants-capped.log:6`); the fourth cannot compile because `RepairOutcome` has no `Default` (`reviewer-mutants.log:9`). This limited generated scan does not establish all six bespoke mutations listed in `brief.md:212`; their builder notes are intentionally outside this review's inputs.

The remaining gate judgments use the frozen captured output; I do not claim a fresh full workspace CI, coverage, or TiKV replay:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | The log runs spelling, docs rendering/link audit, formatting, Clippy, build, tests, dependency checks and the madsim tier, ending with all checks passed (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:16`, `gate-logs/C4-ci.log:5421`). |
| C4-verify | PASS | The frozen 10-failure/14-pass transition agrees with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:111`). |
| C4-diff-cov | PASS | The log reports all 12 instrumentable changed lines executed; 70 other changed lines are unscored, not claimed covered (`gate-logs/C4-diff-cov.log:54`). |
| C5-mutants | N/A | The configured row is pending the settled round; the separate limited reviewer scan above supplements it and does not change its scheduling (`check-gates.json:66`, `reviewer-mutants-capped.log:9`). |
| T4-batch-review | FAIL | Its three reported findings reduce to the one independently grounded Tier-0 coverage gap above (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Both configured feature-enabled Clippy invocations finish successfully in the captured output (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). |

The declared external dependencies have successful gate evidence: `typos` and the renderer actually ran, and the TiKV compile completed. No missing-tool, shim, or unmet dependency is evidenced. The new regression topology can exhibit the forbidden failure, as its independent red run demonstrates. There is no stale-target caveat.

**Prior art is checked by affected file path.** GitHub commit queries at the stated base covered all four affected paths. The most recent staged implementation change is [a5f076a](https://github.com/getwyrd/wyrd/commit/a5f076ae18a32f22d7e1b60bc5009ee134fe66d1), and the new test path has no history. I enumerated all 26 results of the closed/unmerged PR query and inspected their changed-file lists; none touches either staged Rust path or the new test. The only overlap is [closed PR #647](https://github.com/getwyrd/wyrd/pull/647), whose runtime-view patch concerns segmented-map publication/read sections 6.1–6.2, not this section 6.3 rule. There are no open PRs. Query results and dispositions are retained in `reviewer-prior-art.json`.

Human sign-off still owes fitness-to-purpose. For this custodian durability change, observing the non-gating Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns is warranted (`AGENTS.md:78`, `AGENTS.md:81`); the seeded regression remains the concrete builder action above. Repository citations refer to the inspected `$PDCA_TARGET`; bundle and reviewer-log citations refer to this report's directory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue #1175 (staged in-place re-place leaves no mark)

**Verdict: I could not refute the fix itself.** The production change at
`crates/custodian/src/reconstruction/staged.rs:563-582` and `:658-664` mirrors the committed
path's rule (`crates/custodian/src/premark.rs:478-484`, `:538`) and closes the defect in the
brief. I re-ran the red→green proof in a scratch copy of the target. Patched: 14/14 pass.
Production reverted: 10 fail, 4 pass (S4a–d stay green on the base by design). The reds fire on
the production path (`reconcile_step` → `staged::repair`), on the hook observation at
`crates/custodian/tests/staged_in_place_marks.rs:1015`, the S2 GC check at `:1139` and the S3
check at `:1241`. The findings below are test gaps, not defects in the fix.

## Findings

- NEEDS-HUMAN [impl] — **The new `in_place` check is wrong-index blind in tests: a mutant
  survives every test.** `crates/custodian/src/reconstruction/staged.rs:210-212` compares the
  destination with `placement[self.index]`. I swapped it for `placement.contains(&self.dserver)`
  ("the server is named for *any* fragment"). All 14 tests in `staged_in_place_marks.rs` and all
  30 in `staged_repair.rs` still pass. The case this misses can happen:
  `premark::choose` gives fragment `i` the selector's `i`-th pick
  (`crates/custodian/src/premark.rs:282`). The selector orders free domains by
  (utilization, label) (`crates/core/src/placement.rs:293`) and has no preference for in place.
  Take RS(2,2) with placement `[0,1,2,3]`, where fragments 0 and 1 are lost from live servers
  0 and 1, and server 1 is less used than server 0. Fragment 0 then goes to server 1 and fragment
  1 to server 0. Both are **new** positions, and the correct code pre-marks them. Under the
  mutant neither is pre-marked, and the adoption pins and marks nothing for them. So a lost
  adoption leaves two written fragments that no record names and no mark covers, which is the
  stranding the module doc (`staged.rs:56-59`) says cannot happen. The existing swap leg
  (`staged_repair.rs:1200-1260`) uses dead servers 2/3 → new servers 4/5, so it never covers a
  destination the placement names for a different index. Fix: add a leg where two fragments
  lost from live servers swap servers, and assert the move's pre-mark stands at both positions
  when each write lands.

- NEEDS-HUMAN [impl] — **The gating T4 DST (deterministic simulation) finding is real; don't
  wave it off as "mirrors the committed path".** The rubric's *Test fidelity* class asks that a
  new destructive or concurrent path land with seeded Tier-0 DST coverage. This diff adds an
  `orphan:` delete to the staged pre-mark batch (`staged.rs:574`). It also drops the only
  per-position mark pin from the in-place adoption (`staged.rs:660-664`): the adoption used to
  require the pre-mark bytes there. The one seeded staged re-place scenario, property 17, can
  never reach either arm. It is fixed at `REPLACE_PLACEMENT = [0, 1, 3]`, with fragment 2 lost
  from server 3 (out of the fleet) and always re-placed on server 2
  (`crates/dst/tests/custodian.rs:4612-4621`, `:4663`). An in-place variant (fragment 2 lost
  from a live server 3 still in the fleet, with the fence at a seed-chosen point) plus an
  end-state check that "no position the part record names carries a mark" would cover it. If
  the human would rather decline it, that needs a tracking issue (rubric: *Out of scope*), not
  silence.

- NEEDS-HUMAN [impl] — (nit) **A stale assertion message.**
  `crates/custodian/tests/staged_repair.rs:2406` still says "the pre-mark is consumed and nothing
  is marked vacated". There is no pre-mark on that in-place position any more. The doc comment
  above it (`:2378-2381`) was updated; the message was not. Changing the message text leaves the
  assertion itself unchanged, so the brief's "assertions unchanged" rule still holds.

- **A claim in `check-gates.json` is overstated (harness, not builder).** The C4-verify row says
  "14 test(s) ran red". Its own log (`gate-logs/C4-verify.log`) and my re-run show 10 red and 4
  green in the red leg (S4a–d are base-green by design, as the brief says). The PASS verdict is
  still right, but the count is wrong.

## Attacks I tried that did not land

- **Mutants from the brief's list.** I ran three of them myself, and each goes red as claimed.
  Leaving the stale mark in place fails S1(e) (2 tests, `:1015`). Making the delete
  unconditional fails S4(c) (`:1382`). Skipping the batch when it writes nothing fails S4(b)
  (`:1344`).
- **A batch with preconditions but no writes** (all destinations in place with no mark, a new
  shape on this path). TiKV (`crates/metadata-tikv/src/lib.rs:1377-1404`, which checks each
  precondition with a locking read) and FDB (FoundationDB; `crates/metadata-fdb/src/lib.rs:1743`,
  which routes it to the conditional path) both still check every pin and return `Conflict`. The
  committed path (#1084) already commits this shape.
- **Something marking the in-place position between the batch and the adoption, now that the
  adoption pins no mark there.** Abort and the reaper fence the session, a re-upload rewrites
  the part record, and Complete fences the session. The adoption pins all of these
  (`staged.rs:649-651`), and their drains stamp after the fence. A write that lands late is
  bounded by `t + W_write`, which is earlier than any drain stamp plus grace.
- **The scope of the #1100 deferral.** Every staged-path unreference other than a competing
  re-place marks through a drain stamped after its fence, so `staged.rs:40-45` is accurate. A
  deferral is settled under the rubric, so I am not re-raising it.
- **Mutant left alone:** moving `require_absent(desired_key)` after the in-place `continue`
  (`staged.rs:659`) also survives every test. The patch keeps that pin exactly as the base had
  it, and the base had no test for it either. That is existing debt this diff did not create,
  so it is not filed.
- **Marks left behind by older custodians** (in-place pre-marks written before this fix) are not
  cleaned up. That is #1083's cleanup (child-2), which the brief puts out of scope.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/custodian/src/reconstruction/staged.rs:574`: Add seeded Tier-0 coverage for the new in-place mark deletion and adoption behavior. The added regressions use scripted Tokio/redb interleavings (`crates/custodian/tests/staged_in_place_marks.rs:1043`); the existing seeded staged-replace scenario loses fragment 2 from server 3 and adopts it on server 2 (`crates/dst/tests/custodian.rs:4901`, `crates/dst/tests/custodian.rs:5059`), so it never exercises this branch. Extend that campaign with an in-place destination, a stale mark, and racing fences/GC, asserting that a position still named has no stale mark and survives reader grace. The rubric requires seeded coverage for a new destructive/concurrent path. This consolidates the three duplicate findings in the frozen T4 batch-review log.

No additional introduced runtime correctness bugs or actionable reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; no tests were rerun. The recorded regression run passes all 14 tests with the fix and fails 10 without it.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments and metadata (part placements/orphan ledger); boundaries: custodian ↔ zonal metadata and custodian ↔ D servers (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **Missing seeded abuse-case coverage for in-place mark deletion.** `crates/custodian/src/reconstruction/staged.rs:574` adds conditional deletion of GC evidence, and `crates/custodian/src/reconstruction/staged.rs:660` skips the in-place adoption's mark guard. The new stale-mark and reader-grace regressions are scripted Tokio/redb tests (`crates/custodian/tests/staged_in_place_marks.rs:1063`, `crates/custodian/tests/staged_in_place_marks.rs:1187`). The existing seeded staged-replace campaign starts with placement `[0, 1, 3]` and adopts `[0, 1, 2]`, so it never exercises these in-place branches (`crates/dst/tests/custodian.rs:4621`, `crates/dst/tests/custodian.rs:5059`). Add a seeded Tier-0 case that demonstrably reaches an in-place rebuild over a stale mark, varies fencing/adoption interruption, then publishes, supersedes and runs GC; assert the named position loses its stale mark and every fragment survives the reader-safe grace. This is the missing verification for **§14.5 Premature GC of a still-referenced fragment**, **§14.6 old-version reader protection**, and **§14.7 Premature GC**, also required by the standing test-fidelity rubric.

No additional weakening found. The implementation retains exact-byte, session, part-record and drain-key guards before writing, commits even an all-in-place batch, and preserves pre-marks for new positions and the existing write deadline. It strengthens the orphan-ledger mitigation without introducing another trust boundary or disclosure surface.

Review was read-only; no builds or tests were run. Frozen C4 evidence reports all 14 new tests passing and 10 failing with production reverted; the frozen T4 review independently flags the same DST gap.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Add a seeded Tier-0 regression reaching in-place mark deletion and lost adoption through supersede/GC—current scripted coverage leaves this destructive concurrent branch outside the mandatory simulation proof (`AGENTS.md:203`, `crates/custodian/src/reconstruction/staged.rs:574`, `crates/dst/tests/custodian.rs:4621`).
- [ ] Validation — fitness-to-purpose — Decide whether this scoped reader-grace repair satisfies #1083's prerequisite and what deployment follow-up is warranted; passing in-process checks do not settle operational fitness (`brief.md:54`, `crates/custodian/tests/staged_in_place_marks.rs:1092`, `AGENTS.md:78`, `AGENTS.md:81`).
- [ ] **The new `in_place` check is wrong-index blind in tests: a mutant survives every test.** `crates/custodian/src/reconstruction/staged.rs:210-212` compares the destination with `placement[self.index]`. I swapped it for `placement.contains(&self.dserver)` ("the server is named for *any* fragment"). All 14 tests in `staged_in_place_marks.rs` and all 30 in `staged_repair.rs` still pass. The case this misses can happen: `premark::choose` gives fragment `i` the selector's `i`-th pick (`crates/custodian/src/premark.rs:282`). The selector orders free domains by (utilization, label) (`crates/core/src/placement.rs:293`) and has no preference for in place. Take RS(2,2) with placement `[0,1,2,3]`, where fragments 0 and 1 are lost from live servers 0 and 1, and server 1 is less used than server 0. Fragment 0 then goes to server 1 and fragment 1 to server 0. Both are **new** positions, and the correct code pre-marks them. Under the mutant neither is pre-marked, and the adoption pins and marks nothing for them. So a lost adoption leaves two written fragments that no record names and no mark covers, which is the stranding the module doc (`staged.rs:56-59`) says cannot happen. The existing swap leg (`staged_repair.rs:1200-1260`) uses dead servers 2/3 → new servers 4/5, so it never covers a destination the placement names for a different index. Fix: add a leg where two fragments lost from live servers swap servers, and assert the move's pre-mark stands at both positions when each write lands.
- [ ] **The gating T4 DST (deterministic simulation) finding is real; don't wave it off as "mirrors the committed path".** The rubric's *Test fidelity* class asks that a new destructive or concurrent path land with seeded Tier-0 DST coverage. This diff adds an `orphan:` delete to the staged pre-mark batch (`staged.rs:574`). It also drops the only per-position mark pin from the in-place adoption (`staged.rs:660-664`): the adoption used to require the pre-mark bytes there. The one seeded staged re-place scenario, property 17, can never reach either arm. It is fixed at `REPLACE_PLACEMENT = [0, 1, 3]`, with fragment 2 lost from server 3 (out of the fleet) and always re-placed on server 2 (`crates/dst/tests/custodian.rs:4612-4621`, `:4663`). An in-place variant (fragment 2 lost from a live server 3 still in the fleet, with the fence at a seed-chosen point) plus an end-state check that "no position the part record names carries a mark" would cover it. If the human would rather decline it, that needs a tracking issue (rubric: *Out of scope*), not silence.
- [ ] (nit) **A stale assertion message.** `crates/custodian/tests/staged_repair.rs:2406` still says "the pre-mark is consumed and nothing is marked vacated". There is no pre-mark on that in-place position any more. The doc comment above it (`:2378-2381`) was updated; the message was not. Changing the message text leaves the assertion itself unchanged, so the brief's "assertions unchanged" rule still holds.
- [ ] `crates/custodian/src/reconstruction/staged.rs:574`: Add seeded Tier-0 coverage for the new in-place mark deletion and adoption behavior. The added regressions use scripted Tokio/redb interleavings (`crates/custodian/tests/staged_in_place_marks.rs:1043`); the existing seeded staged-replace scenario loses fragment 2 from server 3 and adopts it on server 2 (`crates/dst/tests/custodian.rs:4901`, `crates/dst/tests/custodian.rs:5059`), so it never exercises this branch. Extend that campaign with an in-place destination, a stale mark, and racing fences/GC, asserting that a position still named has no stale mark and survives reader grace. The rubric requires seeded coverage for a new destructive/concurrent path. This consolidates the three duplicate findings in the frozen T4 batch-review log.
- [ ] **Missing seeded abuse-case coverage for in-place mark deletion.** `crates/custodian/src/reconstruction/staged.rs:574` adds conditional deletion of GC evidence, and `crates/custodian/src/reconstruction/staged.rs:660` skips the in-place adoption's mark guard. The new stale-mark and reader-grace regressions are scripted Tokio/redb tests (`crates/custodian/tests/staged_in_place_marks.rs:1063`, `crates/custodian/tests/staged_in_place_marks.rs:1187`). The existing seeded staged-replace campaign starts with placement `[0, 1, 3]` and adopts `[0, 1, 2]`, so it never exercises these in-place branches (`crates/dst/tests/custodian.rs:4621`, `crates/dst/tests/custodian.rs:5059`). Add a seeded Tier-0 case that demonstrably reaches an in-place rebuild over a stale mark, varies fencing/adoption interruption, then publishes, supersedes and runs GC; assert the named position loses its stale mark and every fragment survives the reader-safe grace. This is the missing verification for **§14.5 Premature GC of a still-referenced fragment**, **§14.6 old-version reader protection**, and **§14.7 Premature GC**, also required by the standing test-fidelity rubric.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-
- [ ] **The Abort test's promised base-red is masked by its own drain.** `brief.md:120` says “S1 is red in every case,” but S1(b) uses production Abort (`brief.md:74`), runs retirement in the same reconstruction step (`brief.md:51-55`), and permits only teardown marks afterward (`brief.md:83-88`). On the target, `crates/core/src/multipart/abort.rs:321-327` installs the teardown obligation; `crates/custodian/src/reconciliation.rs:188-199` runs retirement after reconstruction, including a lost adoption. The drain classifies the existing `replace:` pre-mark as another event (`crates/custodian/src/retirement/marks.rs:300-310`), queues its replacement (`:459-461`), and commits the obligation's fresh mark (`crates/custodian/src/retirement.rs:839-848`). Consequently, the specified final-state assertions can pass on the unfixed base: teardown erases the evidence under test. Either classify S1(b) as a base-green compatibility control, or require an additional observation after the write/adoption loss but before retirement overwrites the mark. Also qualify “Nothing removes it later” (`brief.md:27-30`) for the Abort/reaper outcomes listed at `brief.md:22-23`; the persistent-mark failure remains supported for the publication/fault/crash paths.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T5 Judgment — Add a seeded Tier-0 regression reaching in-place mark deletion and lost adoption through supersede/GC—current scripted coverage leaves this destructive concurrent branch outside the mandatory simulation proof (`AGENTS.md:203`, `crates/custodian/src/reconstruction/staged.rs:574`, `crates/dst/tests/custodian.rs:4621`).; **The new `in_place` check is wrong-index blind in tests: a mutant survives every test.** `crates/custodian/src/reconstruction/staged.rs:210-212` compares the destination with `placement[self.index]`. I swapped it for `placement.contains(&self.dserver)` ("the server is named for *any* fragment"). All 14 tests in `staged_in_place_marks.rs` and all 30 in `staged_repair.rs` still pass. The case this misses can happen: `premark::choose` gives fragment `i` the selector's `i`-th pick (`crates/custodian/src/premark.rs:282`). The selector orders free domains by (utilization, label) (`crates/core/src/placement.rs:293`) and has no preference for in place. Take RS(2,2) with placement `[0,1,2,3]`, where fragments 0 and 1 are lost from live servers 0 and 1, and server 1 is less used than server 0. Fragment 0 then goes to server 1 and fragment 1 to server 0. Both are **new** positions, and the correct code pre-marks them. Under the mutant neither is pre-marked, and the adoption pins and marks nothing for them. So a lost adoption leaves two written fragments that no record names and no mark covers, which is the stranding the module doc (`staged.rs:56-59`) says cannot happen. The existing swap leg (`staged_repair.rs:1200-1260`) uses dead servers 2/3 → new servers 4/5, so it never covers a destination the placement names for a different index. Fix: add a leg where two fragments lost from live servers swap servers, and assert the move's pre-mark stands at both positions when each write lands.; **The gating T4 DST (deterministic simulation) finding is real; don't wave it off as "mirrors the committed path".** The rubric's *Test fidelity* class asks that a new destructive or concurrent path land with seeded Tier-0 DST coverage. This diff adds an `orphan:` delete to the staged pre-mark batch (`staged.rs:574`). It also drops the only per-position mark pin from the in-place adoption (`staged.rs:660-664`): the adoption used to require the pre-mark bytes there. The one seeded staged re-place scenario, property 17, can never reach either arm. It is fixed at `REPLACE_PLACEMENT = [0, 1, 3]`, with fragment 2 lost from server 3 (out of the fleet) and always re-placed on server 2 (`crates/dst/tests/custodian.rs:4612-4621`, `:4663`). An in-place variant (fragment 2 lost from a live server 3 still in the fleet, with the fence at a seed-chosen point) plus an end-state check that "no position the part record names carries a mark" would cover it. If the human would rather decline it, that needs a tracking issue (rubric: *Out of scope*), not silence.; (nit) **A stale assertion message.** `crates/custodian/tests/staged_repair.rs:2406` still says "the pre-mark is consumed and nothing is marked vacated". There is no pre-mark on that in-place position any more. The doc comment above it (`:2378-2381`) was updated; the message was not. Changing the message text leaves the assertion itself unchanged, so the brief's "assertions unchanged" rule still holds.; `crates/custodian/src/reconstruction/staged.rs:574`: Add seeded Tier-0 coverage for the new in-place mark deletion and adoption behavior. The added regressions use scripted Tokio/redb interleavings (`crates/custodian/tests/staged_in_place_marks.rs:1043`); the existing seeded staged-replace scenario loses fragment 2 from server 3 and adopts it on server 2 (`crates/dst/tests/custodian.rs:4901`, `crates/dst/tests/custodian.rs:5059`), so it never exercises this branch. Extend that campaign with an in-place destination, a stale mark, and racing fences/GC, asserting that a position still named has no stale mark and survives reader grace. The rubric requires seeded coverage for a new destructive/concurrent path. This consolidates the three duplicate findings in the frozen T4 batch-review log.; **Missing seeded abuse-case coverage for in-place mark deletion.** `crates/custodian/src/reconstruction/staged.rs:574` adds conditional deletion of GC evidence, and `crates/custodian/src/reconstruction/staged.rs:660` skips the in-place adoption's mark guard. The new stale-mark and reader-grace regressions are scripted Tokio/redb tests (`crates/custodian/tests/staged_in_place_marks.rs:1063`, `crates/custodian/tests/staged_in_place_marks.rs:1187`). The existing seeded staged-replace campaign starts with placement `[0, 1, 3]` and adopts `[0, 1, 2]`, so it never exercises these in-place branches (`crates/dst/tests/custodian.rs:4621`, `crates/dst/tests/custodian.rs:5059`). Add a seeded Tier-0 case that demonstrably reaches an in-place rebuild over a stale mark, varies fencing/adoption interruption, then publishes, supersedes and runs GC; assert the named position loses its stale mark and every fragment survives the reader-safe grace. This is the missing verification for **§14.5 Premature GC of a still-referenced fragment**, **§14.6 old-version reader protection**, and **§14.7 Premature GC**, also required by the standing test-fidelity rubric.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1175/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-08

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
