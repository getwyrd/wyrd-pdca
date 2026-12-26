# Adversarial review: issue 1311

The core fix held. I found one real data-loss case, which is the T4 gate's blocking finding, now reproduced. I also found one policy question for a human and one gap in the tests. Every probe and mutation ran in a scratch copy of the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/vacated.rs:377`: **GC can delete a live fragment that the base keeps.** This is the T4-batch-review blocking finding, and it is real, so do not reject it as noise.
  - **Case:** `Defer` policy. A move left a settlement record stamped `T0`, the mark is cleared, and the grace has passed. A GC pass reads the placements. An older custodian then moves the fragment back: it pre-marks, copies, adopts and deletes its pre-mark, but does not know about `vacated:`.
  - **Failure:** `settle_all` finds the record present and the mark absent. It writes a mark stamped `T0` on a position the placement now names. The same pass reads that mark in its window, finds it past its grace, and deletes the fragment.
  - **Evidence:** I landed the older move before each of the pass's store calls in turn. With the patch, 4 of 11 landing points lost the live fragment (before calls 4 to 7). On base production code, none of 7 did.
  - **Unwarranted claim:** `vacated.rs:306-310` ("A mark is never written on a position a placement names") holds only if every mover deletes the record. `docs/design/architecture/08-crosscutting-concepts.md` says the same of an older custodian's leftover record, and the brief's §5 says an older custodian "behaves as today".
  - **A fix that worked in a trial:** a pass does not start reclaiming under a mark it settled itself. It holds that fragment (`Partial`), and the next pass reads the placements again. The live fragment then survived all 11 landing points, and every wyrd-custodian test still passed. The stale mark does stay on the named position; see the next finding.

- NEEDS-HUMAN [human] — `crates/custodian/src/vacated.rs:35-47`: **decide whether old and new custodians may alternate or overlap, as in a rolling upgrade or a rollback.** The module says a leftover record "never costs the fragment its grace". Two cases break that, and the fix above closes neither:
  - **An older custodian makes the next move off the position.** `:44-45` assumes the next mover knows about records. Take a leftover record stamped `T0`, and an older custodian that vacates the position ten graces later over a mark that does not decode. An operator then clears the mark. GC settles on `T0` and deletes the fragment 1 ms after the move. Under `Defer` the base keeps it, so this turns a leak into an early delete.
  - **The stale mark left on a named position** in the first finding breaks what the orphan-identity marker relies on (`crates/custodian/src/orphan_identity.rs`, "What the certification rests on"). By reading, not reproduced: a later Complete supersede would be judged on that old stamp.
  - **Options:** declare in the PR that custodian versions must not alternate or overlap once a record exists (ADR-0050 decision 7), or have GC stamp the settled mark with its own clock. The second contradicts Design §3 ("write the mark the record carries") and keeps some fragments longer than leg (b) allows.

- NEEDS-HUMAN [impl] — `crates/custodian/src/vacated.rs:176`: **several preconditions this patch depends on have no test.** I removed each one alone, and all 889 wyrd-custodian tests still passed. The first three also passed both `unreadable_vacated_mark` simulation legs at 50 seeds; I did not run the simulation for the last.
  - **`require_absent(vacated:<P>)` in `Debt::owe` (`:176`).** Without it, a refused record that lands between the adoption's read and its commit is overwritten, which the sign-off forbids ("Never rewrite either value"). `h_a_refused_record_changes_under_a_move` does create that schedule, but `crates/custodian/tests/vacated_mark_settlement.rs:1291-1293` leaves the loop without an assertion when the move has landed. Assert there that the move did not land over the refused record.
  - **The pin on a mark as young as the move, in `Debt::settling` (`:203-207`).** Without it, a mark cleared between the read and the commit leaves neither record nor mark, so the fragment is never reclaimed.
  - **The pin on a `reclaiming` mark (`:211`).** It has the same gap.
  - **Deleting the record at a fragment rebuilt in place** (`crates/custodian/src/premark.rs:568`, `crates/custodian/src/reconstruction/staged.rs:582`). Skipping that delete for in-place destinations fails nothing, although `premark.rs:539-541` says it matters.

## Tried to refute, could not

- **Red→green evidence.** I re-ran the new test file with the fix: 16 of 16 pass, through the real `reconcile_step`. For the red leg I relied on `gate-logs/C4-verify.log`, where 12 of 16 fail for the stated reasons. The four that pass on the base are leg (c) and the three (d) tests, so (d) guards against regressions and is not red→green proof.
- **Simulation arms.** Both legs pass with the patch and fail on base production code. The GC-overlap arm now detects something of its own: with the record check removed from GC's swap (`crates/custodian/src/gc.rs:781`), the coverage leg fails on an overlap schedule. The 50-seed campaign leg does not.
- **Order of reads in the expired-lease delete (`gc.rs:976-984`).** Reading the mark before the record fails `f_the_mark_changes_during_a_gc_pass`.
- **The mover's own second commit.** Dropping its placement precondition fails four existing tests. Ignoring a record that has already gone fails both simulation legs.
- **Position named again by custodians that all have this patch.** Every mover I found that repoints a placement deletes the record in its pre-mark, so I found no failing order there.
- **Slow settling under constant removals.** With one obligation always present, a record was still unsettled after 199 graces. No bytes are lost, the sign-off asked for this hold, and `06-runtime-view.md` documents it, so I do not raise it.
- **Not checked:** the C5 mutation sweep is deferred to the settled round. The mutations above were made by hand, one at a time.

<!-- pdca:leaf-complete -->
