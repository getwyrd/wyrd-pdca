# Adversarial review — issue 1180 (advisory)

**Verdict: I tried to refute the fix and could not.** The removal behaviour held under every attack
below. What is left is one untested error path and stale docs, both small.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/complete.rs:2018-2020`: **the new refusal path in
  Complete has no test, and a mutant survives in it.** `superseded` now sorts refusals two ways: an
  unsupported scheme becomes `Stop::Record`, everything else `Stop::Unretirable`. I deleted the
  `Unretirable::Obligation(fault) => Stop::Record(fault)` arm (`:2019`) with a narrow `cargo mutants` run,
  and the `wyrd-core` tests still passed. That run did not include the custodian tests, but
  `gate-logs/C4-diff-cov.log` lists exactly these three lines as MISS across all 885 tests it ran.
  Two cases to add, each checking the `Stop` variant, that nothing is published, and that the fence is
  released:
  (1) a Complete over a flat prior naming a chunk of a scheme the coder does not support (for example
  RS(0,3) with a 3-entry placement, which passes the placement proof), expecting `Stop::Record`;
  (2) a Complete over a flat prior past the ceiling that holds a run of zero-byte chunks, expecting
  `Stop::Unretirable` with `ChunkList`. Case 2 is new behaviour: before the patch Complete published
  over such a prior. The `ChunkList` refusal is tested only on the helper with operation `"unlink"`
  (`crates/core/src/metadata/retirement/tests.rs`,
  `a_long_list_of_chunks_of_no_bytes_is_refused_as_damage`).

- NEEDS-HUMAN [impl] — `docs/design/architecture/05-building-block-view.md:270`: **the living doc still
  states the old rule** (rubric: docs currency). It says a superseded generation is owed "by the chunk
  list a flat root carried, or by the segment group a segmented one named — the two shapes a published
  map has, never both". A flat generation can now be owed by a segment group its root never named. The
  patch corrected `:278` and `06-runtime-view.md`, but not this sentence. Two comments have the same
  problem:
  - `crates/core/src/multipart/retire.rs:277-282` still calls `RetiredMap` "the committed map this
    obligation mirrors", which contradicts the paragraph the patch adds on `Segmented` just below it.
  - `crates/core/src/metadata/retirement.rs:478` says an inode id is issued again "only once no obligation
    of it is left". `crates/core/src/inode_alloc.rs:67-74` documents the exception (#1249). The group name
    is still safe there, because the obligation's `require_absent` makes the second removal lose. The
    comment should rest on that, not on the allocator.

## Attempted and not refuted

- **Red→green evidence: reproduced independently** in a scratch copy. With the production code reverted,
  7 of 12 tests fail; with the fix, 12 of 12 pass. The base failure for Complete is the one the brief
  demands: `value-past-ceiling: the advanced value is 100023 bytes, past 100000`. The test drives the
  production writers and `reconcile_step`, and the marker comes from the real cleanup.
- **Round 1's rejected points are resolved.** No removal now sends a batch over budget, and the shared
  committer has no exemption. The largest batch I could build was 48 operations and about 248 KB, so the
  earlier worry about FoundationDB/TiKV timing out on thousands of marks no longer applies to this route.
  I did not run it on those backends; `host-tikv` only compiles.
- **Inputs the patch's tests skip**, run end to end through the drain and GC, all clean with no holds:
  - `EcScheme::None` maps filled to the ceiling: 1,817 distinct chunks, for all four removals;
  - one chunk named 2,039 times, for all four removals;
  - the same shapes stored without `placement` (2,562 and 3,028 references), for unlink. The last writes
    20 records, which matches the "at most twenty" claim (`crates/core/src/metadata/retirement.rs:27`);
  - a Complete with no valid marker and stale legacy marks already on the old positions.
- **Group-name collision** (`crates/core/src/metadata/retirement.rs:482`): could not produce one. Create
  opens a session at epoch 0 and the Complete fence moves it to `E+1` before any segment is written
  (`crates/core/src/multipart/session.rs`, `complete_fence`), so no upload writes under epoch 0.
- **A single chunk too wide for a segment record:** not reachable. The widest reference, RS(255,255) with
  20-digit server ids, is about 11 KB against a 50,000-byte budget.
- **Mutation check on the new retirement functions** (`owed_generation`, `retired_group`, `installed`,
  `install`): 12 mutants, 8 caught, 4 unviable, none missed. The full `C5-mutants` sweep is still pending.

## Noted, not raised against this diff

- A record stored without the `placement` field can be deleted but never overwritten or replaced by a
  Complete, **at any length**. With a 3-chunk record, the unleased overwrite answers `Conflict` and
  Complete answers `OperationAborted`, and both are the same on the base. The cause is the older
  `require(key, encode(prior))` comparison (`crates/core/src/metadata/ops.rs:329`, `:660`;
  `crates/core/src/staged_publication.rs:1080`), which this patch does not touch. The new test says so
  openly. It does mean the brief's "every sound flat object the store can hold" is not literally met for
  such records, so it may deserve its own issue.

<!-- pdca:leaf-complete -->
