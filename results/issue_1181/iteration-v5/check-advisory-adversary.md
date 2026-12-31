# Adversarial review: issue 1181

**Result:** the red→green evidence holds. The fix does not fully hold: one concrete case regresses against the base.

I ran everything in a scratch clone of the patch's own base, `e4d1b61` (the parent matching every blob in `patch.diff`), with added probe tests. `$PDCA_TARGET` currently sits on a different base with another issue's uncommitted files. The `path:line`s below are the target's, and the cited custodian code is the code the patch changes or relies on.

## Findings

- NEEDS-HUMAN [impl] — **Any unrelated stuck obligation now holds the fragment forever, even after the operator repairs its mark. The base reclaimed it** (`crates/custodian/src/vacated.rs:413-424`; new dependency introduced at `crates/custodian/src/retirement/marks.rs:484`).
  - *Cause:* the drain now leaves a settlement record instead of a mark. `settle_all` settles no record while **any** `retire:bytes:` obligation is in the ledger. An ordinary drain mark waits only for its own obligation (`crates/custodian/src/gc.rs:1057-1063`).
  - *Failing case (run):* flat 170-chunk object with `b"not a mark"` at one position; delete it; plant one unrelated undecodable row at `retire:bytes:g:99:1`; run the drain; the operator clears the mark; run repair and GC passes over 200 graces.

    | | operator clears the mark | operator puts an old mark |
    |---|---|---|
    | base `e4d1b61` | reclaimed | reclaimed |
    | with the patch | **still held**, `vacated:1:1077:1` left | **still held**, same row left |

    In all four runs the object's own obligation had drained. Without the stuck row, both versions reclaim.
  - *Why it matters:* this breaks criterion (d) (reclaimed after a whole grace, no leftover row) and the invariant that one damaged record limits only what it describes. Permanent holds still exist by design, for example an unreadable mark under a `part:` record, or the patch's new `unreadable-settlement-record`. By the same rule, a cluster whose ledger is never seen empty never settles these records either.
  - *The brief asked for this check:* "Check its rule that GC settles nothing while an obligation is present against this use." The patch documents the wait in `06-runtime-view.md` but does not mention that it is worse than the base. `e_either_record_holds_the_fragment_while_none_is_settled` plants an unrelated obligation, but removes it before asserting reclamation, so it never shows the permanent hold.
  - *A bounded fix exists:* a drain's record carries its own retirement token. In scratch I made `settle_all` check only that token's obligation for such records, by one keyed read, and kept the global rule for records without a token (the older-custodian case the rule was written for). The failing case then reclaims, and these stay green: the 8 new tests, the crate's 143 unit tests, `vacated_mark_settlement`, `restored_reclaiming_mark`, `multipart_retirement_marks` and `retirement_routing`. A regression test for the case above is needed too.

- NEEDS-HUMAN [human] — **The two blocking T4 findings are one real interleaving, but no change to the drain's commit can fix it** (`crates/custodian/src/retirement/marks.rs:484`, `crates/custodian/src/gc.rs:1074`). Please adjudicate it rather than send it back for another rebuild.
  - *Reproduced:* the drain reads the unreadable mark, the operator replaces it with an old or `reclaiming` one, a GC pass runs, then the drain commits. The fragment gets no grace.
  - *Why pinning the mark does not help:* the fragment was already deleted **before** the drain's commit reached the store. If GC has only recorded its intent, it goes on to delete regardless. A lost precondition would only avoid a pointless record. A mark the store refuses to return has no known bytes to pin anyway.
  - *Not introduced here:* the same repair and GC pass just before the drain runs also deletes the fragment with no grace, on the base and with the patch. GC takes a readable mark at its word when no settlement record stands.
  - *Aftermath is clean:* the late record settles and no row is left beyond an undamaged run.
  - *Decision needed:* accept this as a stated limit, or open an issue for a GC-side rule covering marks repaired while their position is still owed.

- NEEDS-HUMAN [impl] — **The patch claims more than that interleaving allows** (`docs/design/architecture/14-threat-model.md:154`, and the header of the new `crates/custodian/tests/unreadable_mark_on_an_owed_position.rs`).
  - The threat-model row says the fragment keeps its whole grace "whatever the operator makes of the mark once the drain has reached it". The test header says (d) holds for a repair made "just before the step that reaches the position lands".
  - The probe above falsifies both when a GC pass runs in that window. `AsTheStepLands` lands only the operator's write there, never a GC pass.
  - Say the grace is guaranteed from when the drain's step has **landed**, and list this case among the header's stated limits.

## Attempted and not refuted

- **Red→green.** Reproduced independently: 8 of 8 pass with the patch; 7 of 8 fail with only the production source reverted. The one that passes on the base (`i_a_reclaiming_mark_gc_can_finish_is_waited_for`) pins existing behaviour. The tests drive `unlink`, `commit_overwrite`, a multipart Complete and `reconcile_step`, not a copy of them.
- **Round 4's defect (malformed settlement records rewritten).** Not found again. `Records::room` passes over any record it cannot decode, and the tests check that damaged rows stay byte for byte.
- **Round 1's deadlock (`reclaiming` mark beside a damaged record).** Not found again. The drain writes under the other key and goes on; only two unreadable records hold the obligation, and it is named.
- **The second key.** I looked for a reader or deleter that knows only the first. GC's intent, resumed reclaim, expired-lease delete, the settlement walk, and the committed and staged pre-marks all handle both.
- **Step budgets.** Three reads per unreadable position stay within the step's reads, operations and bytes, including an object made only of such marks.

I did not run a mutation sweep; `C5-mutants` is still pending in `check-gates.json`. Seeded simulation of this path is deferred to #660 and is not raised here.

<!-- pdca:leaf-complete -->
