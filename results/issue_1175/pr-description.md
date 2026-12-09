## Summary
**User impact:** After a storage server lost a piece of an uploaded part and the
system rebuilt it on that same server, an interrupted rebuild could leave a stale
"safe to delete" note on the rebuilt piece. Later, when the object was replaced by
a newer upload, the cleanup job could delete that piece too early, while readers
of the old version were still protected. Enough early deletions in one chunk
could make the old version unreadable during that protected window.

This change stops the rebuild from leaving that note on a piece that is still in
use.

Reported in #1175 (no tracker URL is configured for this project).

## What to look at
The repair code for multipart uploads, in `staged.rs`. When a lost piece is
rebuilt on the same server, the repair now clears any stale note there instead of
writing a new one. Pieces moved to a new server are marked as before.

To try it, run `cargo test -p wyrd-custodian --test staged_in_place_marks`. Run
it against the old code and the in-place cases fail.

## Root cause
The staged re-place pre-marked every destination, including one the part record
already names, and only the adoption deleted that mark
(`crates/custodian/src/reconstruction/staged.rs:509-531` and `:598-632` on
`main`). If the move ended without adopting, the mark stayed. The next pass found
the chunk whole and drained the repair obligation without touching it
(`staged.rs:287-295`). After a later supersede, which writes no mark of its own
(`crates/core/src/multipart/complete.rs:1903-1915`), GC judged the fragment by the
old stamp and reclaimed it before the retirement drain marked it
(`crates/custodian/src/gc.rs:693-715`). The committed repair path already avoids
this (`crates/custodian/src/premark.rs:34-49`, in-place arm `:478-484`).

## Fix
In `staged.rs`:
- New `Destination::in_place`: the destination is the server the part record
  names for that fragment index. It is the same test as `premark.rs:425-430`.
- The pre-mark batch keeps its pins and its exact-bytes precondition on each
  destination's mark. A new destination is pre-marked as before. An in-place
  destination with a mark gets a delete under that precondition. One with no mark
  gets nothing written. The batch is always committed before any write, so it
  still anchors the `W_repoint` gate and the write deadline.
- The adoption still pins each destination's drain key. For an in-place
  destination it neither requires nor deletes a pre-mark, as
  `PreMarked::adopt` does (`premark.rs:536-538`).
- Docs: the module doc, `repair`'s doc and comments, and one clause in
  `docs/design/architecture/06-runtime-view.md:40`.

`deferred: #1100` applies here. A competing re-place of the same fragment, built
before this batch and committed after it, could mark the position under an
earlier stamp. The result is bytes kept, never bytes lost, as on the committed
path.

## Verification
- **Claim:** No mark stands on an in-place position after an interrupted rebuild
  (Complete, Abort, store fault, or a stopped step, with or without a stale mark
  planted first).
  **Checked:** `crates/custodian/src/reconstruction/staged.rs:558-582` (batch),
  `:656-678` (adoption).
  **Test:** `crates/custodian/tests/staged_in_place_marks.rs`, S1 cases. The
  position is read inside the write's hook, before any drain runs. They fail on
  `main` and pass with the fix.
- **Claim:** GC reclaims nothing of a superseded generation inside its reader
  grace.
  **Checked:** `crates/custodian/src/gc.rs:693-715`, `:768-774`.
  **Test:** the S2 cases in the same file: after a Complete, after a store fault
  then a Complete, and after two in-place rebuilds of one chunk whose adoptions
  were lost.
- **Claim:** New positions are still pre-marked, and the in-place check compares
  against the index's own server. Fragments that swap servers are both
  pre-marked.
  **Checked:** `staged.rs:208-213`.
  **Test:** the S3 mixed-move and swap cases, and S4(a). The swap case catches a
  version of `in_place` that tests "any server in the placement".
- **Claim:** The batch still commits before any write, loses to a concurrent
  change, and fixes the deadline at its own stamp.
  **Test:** S4(b), (c) and (d). They pass on `main` and fail under the matching
  mutation.
- **Claim:** The same holds under concurrent timing.
  **Test:** new property 17b in `crates/dst/tests/custodian.rs`, run over seeded
  simulated metadata with a Complete at a seed-chosen instant or a store fault,
  then supersede and GC. Both campaign tests fail on `main`.
- **Existing tests:** all of `staged_repair.rs` stays green. Only the doc comment
  and an assertion message at `staged_repair.rs:2406` changed; the assertion
  itself is unchanged.

Fixes #1175
