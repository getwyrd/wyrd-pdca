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
