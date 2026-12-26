# Adversarial review: issue 1281

**Verdict: the core change holds. One safety claim in it is false, and one new destructive path has a guard that no test covers.**

**What I judged.** `$PDCA_TARGET` is checked out at `478d125`, which predates #1280, so `patch.diff` does not apply there. The patch's base is `117e94b`, the commit the gates' worktree is on. I built that commit plus the patch in a scratch clone made from the target's own object store. `crates/custodian` is identical at both commits. Line numbers below are from the patched tree unless marked "(target)".

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/premark.rs:93-95` says leaving out the vacated mark's pin "costs … no safety … whatever lands on it meanwhile". **That is false, and I reproduced two failures.** A refused mark gets no precondition (`premark.rs:574`), while an undecodable one is still pinned (`:573`; `:560` (target)). I landed another writer's batch on that key between adopt's read (`:554`) and its commit, using rebalance to move a fragment off server 1:
  - **An old stamp lands** (an operator repairing the mark). With an undecodable value the move conflicts, retries and re-stamps, and GC keeps the fragment. With a refused value the move lands, the old stamp stays, and a GC pass at the same clock instant deletes the vacated fragment. Readers of the old placement lose their whole grace window.
  - **The mark is cleared.** With an undecodable value the position is re-marked and reclaimed after grace. With a refused value nothing marks it, and the fragment was still on disk 102 grace windows later.
  - Both break success criterion (a), equivalence. The window is narrow (one read to one commit), but the patch's own event asks an operator to repair this mark, and `inline_marks` (`crates/core/src/metadata/retirement.rs:448`) also writes marks there with no precondition.
  - The brief settles that the move goes on without the pin, and I am not disputing that. A small addition closes both cases: after the commit lands, re-read each mark left behind, re-stamp it under its exact bytes if it is now readable, or write one under `require_absent` if it is gone. I prototyped this; both cases then match the undecodable outcome and all 110 shipped tests still pass. A crash between the two commits would still leave the gap, so the paragraph needs correcting either way.
  - `a_committed_move_leaves_a_vacated_mark` (`crates/custodian/tests/oversized_value_readers.rs:1599`) is sequential, so it cannot see this. This confirms T4's two `premark.rs:574` rows with a concrete case.

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement/sessions.rs:600`: **the only guard on the new delete of a refused owned entry is untested.** That delete no longer requires the entry's bytes, only the session record. I removed `self.pins_session = true` and every `wyrd-custodian` test still passed.
  - The guard does work. When the upload's session record goes back to `Open` just before the commit (as a restore could do), the refused entry survives with the guard and is deleted without it. In that state the entry protects a live upload's staged bytes.
  - `the_owned_walk_retires_an_entry_by_its_chunk` (`oversized_value_readers.rs:2434`) never changes the session under the delete. The file's existing `raced` hook can do it in a few lines.
  - The simulation suite does not cover it either: only `lap_rows` (`crates/dst/tests/custodian.rs:8782`) refuses values. The rubric asks for seeded Tier-0 coverage of a new destructive path, so T4's `sessions.rs:600` row stands.

- NEEDS-HUMAN [human] — `crates/custodian/src/desired_state.rs:173`: **three of T4's six blocking rows ask for something the brief rules out**, so sending them back to Do cannot clear the gate. They object that a refused drain record is skipped silently. The brief says `draining_servers` "skips silently today and keeps doing so" and puts reporting it out of scope.
  - The effect is real: with server 2's drain record refused, the second rebalance pass answers `Satisfied`, where the base fails the pass. An undecodable record already behaves this way, and `reconciliation_status` still counts the refused record as a drain request (`:247`).
  - Decision needed: record the three rows as rejected, with a tracking issue (the brief names none), or widen the scope.

## Tried to refute, and could not

- **Red→green evidence.** The green leg reproduces at 110 of 110. I did not re-run the red leg as a whole; its log shows the 55 refusing-store tests failing because the store's error ends the pass, which is the right reason. The gate's "110 test(s) ran red" overstates it: 55 failed, and the other 55 (plain redb) pass before and after, as the brief says they should.
- **A missed or untested reader** (the brief's main risk). No direct `get`, `scan` or `scan_page` on the store remains in `crates/custodian/src` outside the `Observed` pass-through and test code. I put each of the 46 converted read sites back to its old behaviour, one at a time, and every one turned at least one refusing-store test red.
- **Page boundaries.** With the store limited to 1, 2 and 3 rows a page, no equivalence assertion failed at 1 or 2, where I checked every failure. Those were fixed expectations that failed the same way on both stores. At 3, the same single case failed on both stores.
- **The lap-record argument** (brief §4). The new simulation legs pass, and they fail when the lap's later writes pin whichever lap record is standing instead of the lap's own bytes. I found no schedule that certifies over evidence read before the begin.
- **Fence pin at the begin** (`crates/custodian/src/orphan_identity.rs:637`). Removing it also leaves every `wyrd-custodian` test green, but I found no input where that costs more than one extra lap. Not raised as a finding.

<!-- pdca:leaf-complete -->
