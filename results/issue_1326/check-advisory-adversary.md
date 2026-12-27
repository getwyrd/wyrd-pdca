# Adversarial review: issue 1326

**Result: attempted to refute the fix within the brief's scope; could not.** One scope question for the human, one comment nit. All runs were in a scratch copy of `$PDCA_TARGET`.

## Findings

- NEEDS-HUMAN [human] — **The same operator repair, made before the move instead of after it, still costs the fragment its whole grace.** Failing case, run on the patched code: the `reclaiming` mark is put over the damaged one while the placement still names the position, then the move runs, then one GC pass at the same instant. For both movers and both policies the move wrote no settlement record, and that GC pass deleted the fragment at +0 ms.
  - Cause: the adoption treats any `reclaiming` mark as GC's own decision and records no debt (`crates/custodian/src/premark.rs:684-697`, the `Vacated::Reclaiming` arm and `if unreadable`). This patch rests on the opposite fact, that such a mark can come from another writer (`crates/custodian/src/vacated.rs:29-35`).
  - This is existing behaviour, and the brief rules it out of scope ("a position that never had one"), so it is not a defect of this patch. But the brief's own invariant ("from the commit that stops naming a position … whatever another writer makes of the mark") does not hold there, and the brief names no tracking issue.
  - The patch also makes the loss a requirement in the simulation: when the move met the restored mark (`decided`), the property asserts that the fragment is **gone** after the first GC pass (`crates/dst/tests/custodian.rs:9876-9879`, `:9936`). A later fix would turn that property red.
  - Decision needed: accept this as out of bounds, or open a follow-up issue.

- **Comment nit, no action required for sign-off:** the patch shifts lines that `crates/custodian/src/orphan_identity.rs:152-166` cites as evidence, and those citations were exact on the base. `settle_all` was cited as `vacated.rs:340-408` and now starts at `:371`; `settle` was `premark.rs:749` and is now `:753`; `record_intents` was `gc.rs:1063` and is now `:1074`. Only the first is far enough off to mislead: it now opens in the doc comment and stops partway through the function.

## What I tried, and what held

- **Red and green evidence: reproduced.** `restored_reclaiming_mark.rs` passes 4 of 4 with the fix. On the base sources (a), (b) and (c) fail for the stated reasons ("reclaimed 0 ms in", "the move settled over it", "reclaimed once it was cleared") and (d) passes, as the brief says. The tests drive the real `reconcile_step` over redb, not a copy of the logic.
- **Simulation red: reproduced.** With the base custodian sources, both the campaign leg and the coverage leg fail. With the fix the campaign leg passed 5,000 seeds, against 50 in CI.
- **Coverage leg: not trivially true.** `gc_met_restored` is computed from a log copied before the property's own closing GC passes run, so only an overlapping pass can satisfy it (`crates/dst/tests/custodian.rs:9980`).
- **Test strength: eight hand-made mutations, all caught.** C5-mutants is still pending, so I checked these directly:
  - the grace boundary, `>=` changed to `>` (`vacated.rs:213`);
  - the grace never ending;
  - the move treating the grace as over (`premark.rs:768`);
  - the pin on the `reclaiming` mark dropped (`vacated.rs:242`), caught by one test only, `f_a_reclaiming_mark_is_cleared_as_gc_settles_past_the_grace`;
  - GC's resume arm skipping its read of the record;
  - GC's resume arm skipping its read of the mark (`gc.rs:890-900`);
  - a record inside its grace not counted as waiting;
  - a `reclaiming` record made to wait for a removal, caught by one unit test only.
- **Deadlock with a removal's drain: not found.** Inside the grace the wait ends with time. After it, `settle_all` skips the wait for a removal over a `reclaiming` mark (`vacated.rs:416`).
- **Fragment already missing from the server: ends cleanly.** GC sweeps the old `reclaiming` mark, the next pass settles the record with the owed mark, and that mark is later swept too. No mark or record is left.
- **Clock and window: consistent.** The record's grace uses the same pass time, window and saturating comparison as GC's test on a stamped mark (`vacated.rs:211-214`, `gc.rs:905-909`).

<!-- pdca:leaf-complete -->
