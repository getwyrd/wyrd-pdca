# Adversarial review — issue 1085 (retirement routing for unlink / supersede)

I rebuilt the patched tree in scratch and re-ran `cargo test -p wyrd-custodian --test retirement_routing`: 19/19 green, matching `gate-logs/C4-verify.log`. I then mutated the fix and wrote one probe test. One concrete failing case survives. The rest of the attack did not land.

## Finding

- NEEDS-HUMAN [human] — **One corrupt grace record on a live object's position holds a routed obligation for good. Under `--gc-expired-pending` it then also stops all expired-lease reclaim across the cluster.** The proof `prove_retirable` (`crates/core/src/metadata/retirement.rs:306`) checks only `seg:` rows and placement lengths. The drain has another hold the proof does not cover: an undecodable mark on an owed position stops the step with `Hold::UnreadableMark` (`crates/custodian/src/retirement/marks.rs:481`). The cleanup does not block on such a mark. It leaves it and certifies the marker (`crates/custodian/src/orphan_identity.rs:972`), so routing is on while the mark sits there. On the base, the inline `unlink` put overwrote the corrupt value and the object reclaimed normally. The routed path never writes that key. **Reproduced** (probe test added to a scratch copy of the test file, using the file's own `Rig`):
  - Setup: a flat 100-chunk RS(6,3) object, with `orphan:` for position 450 set to `b"garbage"`, then `certify()`.
  - The marker certifies with the bad mark present (`fence=none certified_at=10000000`).
  - The routed `unlink` commits and installs `retire:bytes:g:91:1`.
  - After 12 `reconcile_step` passes the obligation is still there. 449/900 owed positions are still unmarked, and every pass answers `Blocked`.
  - Under `Reclaim`, far past every lease, an unrelated expired fragment is also kept, because of the new hold at `crates/custodian/src/gc.rs:793`.
  - Control: the same bad mark on a 30-chunk object (inline path) is overwritten, and every fragment is reclaimed.

  This also makes a brief claim unwarranted: `brief.md:143-144` says (S) and (L) "now keep this child's obligations out of" the drain's `Held`. They don't cover this hold. Complete's supersede already has this exposure on the base. This diff extends it to every delete and overwrite above one batch, and to every segmented one. Tagged [human] because each fix crosses a scope line:
  - (a) the drain overwrites an undecodable mark on a position its own obligation owes (drain code, #1062's);
  - (b) the proof reads every owed mark (this undoes the point of batching);
  - (c) accept it as an operator-named hold, and correct the brief's claim and the `06-runtime-view.md` paragraph to say so.

## Evidence and verdict notes (no action needed)

- **The red-leg count is overstated.** `check-gates.json` C4-verify says "19 test(s) ran red". The log shows `5 passed; 14 failed` on the red leg. The five that passed are the brief's by-design controls (Gt no-marker, Gt restore-invalidated, A1, B1, E1), so the claim is loose wording, not a false red.
- **Mutations I ran myself.** Each one turned tests red as the brief predicts:
  - GC hold removed (`gc.rs:793`): both E2 tests and E4 fail.
  - Hold kept even with no obligation present: E1, both E2 tests and E4 fail.
  - Per-row placement check removed: the segmented (L) test fails.
  - Complete's new proof removed: both (S) tests and both (L) tests fail.
  - Route taken one operation early (`<=` changed to `<` at `retirement.rs:415`): B3 fails.

  The E2-after-routed-delete red on the base trips at its setup ("the delete routed"). The GC hold itself goes red on the base through the Complete-supersede E2 test (`FragmentId { chunk: 83000, .. } was reclaimed`), so the tests do have teeth.
- **Two survivors, neither a defect.**
  - The byte half of `within_budget` (`retirement.rs:415`) can't be reached by any inline batch: at most 500 small marks plus at most two 100 KB inode values is far below 5,000,000 bytes. No test can fail on it.
  - Dropping the marker pin (`retirement.rs:196`) fails tests only through exact operation counts, not through behaviour. It is redundant with the fence pin, because the marker is only ever replaced under the same fence generation.
- **The other two gate rows are thin.** T4 "0 blocking" comes from three review passes of about 3–4k reasoning tokens each over a ~190 KB patch. C4-diff-cov measured nothing (the patch does not apply on `origin/main`, as expected for a bundle stacked on #1176/#1084). Neither row adds evidence beyond the tests above.

## Attacks that did not land

- **GC race.** The pass reads the reference set, then checks for an obligation (`gc.rs`, `reconcile`), then reads the window. A removal after the reference read is still in the set. One before it either leaves its obligation present, or it drained, which wrote its marks before the window read. Only GC deletes fragments (`gc.rs:830`, `:927`).
- **Routing without a drain (#636).** `reap(None)` returns true, and the cleanup that writes the marker runs on the same reconstruction input as the drain. Only the reaper-refusal case splits them, and the brief settles that one (E4).
- **Key collisions.** Both superseding commits bump `version` (`ops.rs:293`, `:499`), and the install requires the key to be absent.
- **Restore race.** The fence pin makes the commit lose. A commit landing between the image swap and the fence bump is caught by the cleanup's re-walk once the fence moves.
- **Complete refusal path.** It releases to `Open@E+2` and installs nothing.
- **Lease guards.** They are counted in the budget (B3).
<!-- pdca:leaf-complete -->
