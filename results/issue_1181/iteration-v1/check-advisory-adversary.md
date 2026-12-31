# Adversarial review — issue 1181

**How this was checked.** `$PDCA_TARGET` does not hold this patch: it is at `40298bb` with another bundle's uncommitted edits, and `patch.diff` does not apply there (two docs files conflict). I applied it in a scratch clone at `6c64510f`, the commit whose blobs match the patch's `index` lines. Line numbers below are of that patched tree. Each case was run with temporary probe tests through the real `reconcile_step` drain and GC passes, on the patched code and, unless a bullet says otherwise, with `crates/*/src` reverted to the base.

**Result.** The fix holds for the case the issue describes, one damaged mark. It fails where the settlement record at the same position is damaged as well: one new permanent leak and one permanent stall.

## Findings

- NEEDS-HUMAN [impl] — **New leak: the drain gives up its obligation over a settlement record that states no grace** (`crates/custodian/src/retirement/marks.rs:566-570`). Where the mark is unreadable and the record under `vacated:` does not decode, the step counts the position as answered for and finishes the obligation.
  - Failing case: a `{chunks}` obligation over one RS(2,1) chunk, with `b"no mark"` under both `orphan:` and `vacated:` at one position. The drain finishes. The operator then clears both rows, as the new audit message says to ("repaired or cleared", `crates/custodian/src/retirement.rs:1443-1445`).
  - Observed, clearing the rows in either order: after 50 more graces the fragment is still on disk, with zero `orphan:`, `vacated:` and `retire:` rows. Nothing names it, so nothing will ever reclaim it.
  - On the base the same steps reclaim the fragment, because the obligation is still there to mark it. This is a regression, and it breaks the brief's invariant that every byte is protected or evidenced for reclamation. The new sentence in `docs/design/architecture/06-runtime-view.md:96` (once "repaired or cleared it goes when its grace … is over") is also false here.
  - The neighbouring arm for a record the store refuses to return (`marks.rs:571-584`) holds the obligation and avoids this. `u_a_record_standing_at_the_position_is_replaced_left_or_held_on` (`crates/custodian/tests/multipart_retirement_marks.rs:1404`) stops before the operator acts, so it passes over the leak.

- NEEDS-HUMAN [impl] — **The T4 blocking finding is real, and wider than reported** (`crates/custodian/src/retirement/marks.rs:552-555`). Under a `reclaiming` mark, every record but the drain's own is treated as "GC will finish this". GC cannot settle a record it cannot read (`crates/custodian/src/vacated.rs:399-404`) and will not finish the reclaim while one stands (`crates/custodian/src/gc.rs:892`), so each waits for the other for good.
  - Failing case: a two-segment generation with an unreadable mark and an undecodable record in the second segment. One step runs, then the operator puts a `reclaiming` mark there.
  - Observed after 50 graces: the obligation is present, one `seg:` row is left, and all 6 fragments are on disk, 5 of them healthy. The drain raised 0 holds and 49 `awaiting-gc` waits, so it never names the obligation to an operator. GC does name the record.
  - The same happens when the record is over 100,000 bytes, which T4 did not mention. There the first step stops before the position, so no earlier step past it is needed.
  - The base ends in the same state, so this is a gap in the new arm and not a regression. It still contradicts `crates/custodian/src/retirement.rs:174`, which says the drain "holds there only if" the store refuses the record.
  - No test in the patch covers a `reclaiming` mark beside a record that is undecodable or refused.

- NEEDS-HUMAN [human] — **Success criterion (d) is proven only for an operator who acts after the drain has met the mark.** The earliest case tested is "straight after the drain's step that met the mark" (`crates/custodian/tests/unreadable_mark_on_an_owed_position.rs:193-194`).
  - Failing case, using that file's own rig: a routed overwrite with the damaged mark at position 310, and one drain step (positions 0 to 232). The operator then replaces the mark with an old legacy, old structured or old `reclaiming` one, and one GC pass runs.
  - Observed for flat and segmented objects alike: the fragment is deleted 0 ms after the removal, with the obligation still in the ledger. Clearing the mark instead is safe.
  - Cause: GC checks only the obligation named by the mark's own event (`crates/custodian/src/gc.rs:915`), not one that still owes the position.
  - This is existing GC behaviour. A `{chunks}` variant of the probe loses the fragment on the base too, so the patch did not cause it. But (d) says "replaces it with an old one" with no such limit. Decide whether to narrow (d) and tell operators to clear rather than replace a mark while its obligation is owed, or to open a follow-up issue.

## Attempted and not refuted

- **Red→green evidence.** Reproduced: with production reverted all 4 tests fail at `unreadable_mark_on_an_owed_position.rs:838` ("the drain never finishes"), and with the patch all 4 pass. They use the production writers, the production cleanup marker and `reconcile_step`, and fail for the stated reason. The 30 tests in `multipart_retirement_marks.rs` also pass.
- **One damaged mark, no other damage.** By reading, I found no way to lose the grace or strand the fragment. The drain's own record is matched by event, so its stamp is not renewed at each step. GC's `reclaiming` swap requires the record absent, and `settle_all` settles nothing over a cleared or stamped mark while any obligation is present.
- **Step bounds.** The extra read, two operations and record bytes are charged to the step's budget (`marks.rs:722-767`). I found no batch over its limit and no step that repeats without progress.
- **The diff-coverage failure (76.2%)** is not itself a defect. It scores only the new test file, and most of the missed arms run in `multipart_retirement_marks.rs`. The missed lines do include both arms in the first two findings (`marks.rs:553-554` and `566-569`).
- **Not checked.** `C5-mutants` is still pending and I ran no sweep of my own. Seeded DST of the new commit is deferred to #660 in the code and was not raised.

<!-- pdca:leaf-complete -->
