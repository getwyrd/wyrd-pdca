# Brief — issue 702 / resolver-none-means-deleted (close)

> Close brief: the case cannot happen in this build. Line numbers: `origin/main @ e343dac`.

- **Slug:** resolver-none-means-deleted
- **Track:** alpha
- **Defect:** none reachable. The issue fears that `resolve_chunk_map` answers `Ok(None)` for an object
  that is still live, so repair drops the last record saying a chunk is damaged. `Ok(None)` has two
  causes (`crates/core/src/metadata/resolve.rs`, `resolve_chunk_map` and `resolve_current_chunk_map`):
  1. **The object's record is gone.** Then it was deleted, nothing names its chunks (chunk ids are never
     shared), and dropping the repair is right.
  2. **The record exists but is not `Committed`.** This is the harmful case, and no production code writes
     such a record. The full list of places that build one under `crates/*/src` outside tests:
     - **set `Committed`:** `crates/core/src/write.rs:314`, `crates/core/src/staged_publication.rs:1029`,
       `crates/core/src/metadata/ops.rs:252`, `:314`, `:642`, `crates/custodian/src/backfill.rs:246`;
     - **keeps the state it read:** `repoint_chunk`, `crates/core/src/metadata/resolve.rs:1225`. Its
       custodian callers skip every record that is not `Committed` (`reconstruction.rs:771`,
       `rebalance.rs:381`).
     `InodeState::Pending` is built only by `InodeRecord::new_empty` (`metadata/inode.rs:244`) and its
     alias `default()`, which only tests use.
  The issue names #653 and #682 as the changes that would open the case. Both have merged, and neither
  writes a `Pending` record. An overwrite replaces the record in one commit, which the resolver answers by
  restarting onto the new version, not with `Ok(None)`.
- **Answers to the issue's three questions**, for the closing comment:
  1. *Should "gone" and "changed under the read" be told apart?* They already are, for every change this
     build can make: an overwrite restarts onto the new version, endless overwrites end in a typed
     error, and only a deletion gives `Ok(None)`. A separate answer would have no case to report.
  2. *What does each loop owe on it?* Skipping is right for all of them, the repair queue's delete
     included: nothing names a deleted object's chunks.
  3. *Is it a concurrent path that needs seeded coverage?* This close adds no path, so it adds no
     coverage.
- **Success criterion:** in **this build** (`e343dac`), `Ok(None)` for a record the pass saw `Committed`
  means the object was deleted. Either check below can disprove it:
  1. **No writer.** `git grep -nE 'InodeState::Pending|new_empty\(|InodeRecord::default' e343dac -- crates`
     and a read of every `InodeRecord {` under `crates/*/src` find no non-test code that stores a
     record which is not `Committed`. One such writer disproves it. Done at Plan: none.
  2. **The resolver's answers.** `cargo test -p wyrd-core --test segmented_map_resolution` passes. Done at
     Plan: 13 passed, 0 failed. The tests that matter are
     `a_generation_retired_mid_resolve_restarts_onto_the_live_root_or_reads_as_absent` (overwrite gives the
     new version, deletion gives nothing),
     `a_generation_retired_under_every_restart_is_a_typed_refusal_that_terminates`, and
     `a_delete_met_on_the_readers_last_attempt_is_no_such_object`.
  The human then accepts the close and the three answers at sign-off.
- **Repo + branch target:** getwyrd/wyrd @ main (no PR opens from this bundle)
- **Surfaces:** data
- **Difficulty:** low
- **External dependencies:** none
- **Ordering note:** none. A close brief is exempt from the intake cap (INTEGRATION §11).
- **Scope:** record the answer and close the issue / out of scope: code changes. **What this rests on:** no
  test stops a later change from writing a `Pending` record over a live one, so this close says nothing
  about later builds. A change that adds such a writer has to reopen the question. If you want that pinned,
  reject this close and ask for a brief that does it. **Left behind:** the comment `deferred: #702` at
  `crates/custodian/src/reconstruction.rs:719` would point at a closed issue.
- **Prior-art check (triage cycles):** searched every use of `InodeState::` and `new_empty()` under
  `crates/` on `e343dac`. #653 closed 2026-10-23, #682 closed 2026-10-19.
- **Disposition hint:** by-design

## STOP discipline

No code ships from this bundle. The decision is the human's, at sign-off.
