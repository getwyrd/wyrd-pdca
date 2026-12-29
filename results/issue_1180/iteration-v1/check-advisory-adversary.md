# Adversarial review: issue 1180

The fix does what the brief asks for the records today's writers produce. Two of its claims are
false, and I ran a counterexample for each: "two chunks at most", and "no route within the budget".
All probes ran in a scratch copy of `$PDCA_TARGET`, appended to the patch's own test rig.

## Refuted

- NEEDS-HUMAN [impl] — **"One chunk is left out, two at most, for any root the store holds" is
  false** (`crates/core/src/metadata/retirement.rs:412`, and "9 marks, 18 at most" at `:56-57`).
  - **Why:** the proof assumes the obligation spells each chunk as the stored record does. A pre-M3
    record has no `placement` field (`crates/core/src/metadata/chunk_map.rs:44-46`), and the
    obligation re-encodes every chunk with `,"placement":[]`, 15 bytes more each. The patch's own
    `06-runtime-view.md:98` counts such an object as sound.
  - **Failing case:** I planted RS(6,3) records without `placement` and ran `unlink` under a valid
    marker.

    | Stored record | Chunk ids | Chunks | Left out | Marks | Batch operations |
    |---|---|---|---|---|---|
    | 99,981 bytes | 39 digits | 1,063 | 147 | 1,323 | 1,331 |
    | 99,977 bytes | 8 digits | 1,586 | 306 | 2,754 | 2,762 |

  - **Effect:** this is the default scheme, and the batch is past the ~1,000 marks at which the
    patch's own comment says FoundationDB and TiKV can time out every time. On those stores the
    object may still never be removable. The base refused these unlinks, so this is a gap in the fix
    and not a regression.
  - **Why the tests miss it:** `at_most_two_chunks_are_left_out_of_any_storable_root`
    (`crates/core/src/metadata/retirement/tests.rs:142`) sizes the root with `encode`, so it never
    measures a stored record shorter than its re-encoding.
  - **Also wrong for the same reason:** `crates/core/src/metadata/inode.rs:230`,
    `crates/core/src/metadata/ops.rs:140`, `:277` and `:505`,
    `crates/core/src/multipart/retire.rs:682`, and `06-runtime-view.md:98`, which limits the large
    batch to schemes of about 500 fragments.
  - This confirms the third T4 finding.

- NEEDS-HUMAN [impl] — **A route within 500 operations exists, so the budget exception is not
  justified.** The patch says the marks are ones "which no other batch can carry"
  (`crates/core/src/metadata/retirement.rs:56`), and its test says a 500-fragment chunk "leaves no
  route within 500 operations" (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1214`, also
  `:26`). The brief makes a route within the budget the first choice for all four operations, and
  allows the committer exception only if none is found.
  - **The route:** in the removing batch, write the flat prior's chunk list as three `seg:` rows
    under a fresh group. Then install the existing segmented `{generation}` obligation naming that
    group. The drain already walks those rows (`crates/custodian/src/retirement/marks.rs:1009`), and
    the state left behind is the one a deleted segmented object leaves.
  - **What I ran**, on the RS(250,250) object of case (f), whose whole obligation is 99,967 bytes:
    - As a delete batch: 12 operations and 200,509 bytes.
    - As a flip through `staged_publication::publish`: 13 operations, `Committed`.
    - Both then passed the patch's own `Rig::reclaimed`: no hold, every fragment there 1 ms before
      grace ends and gone after it, and no `retire:` or `orphan:` record left.
    - Both also pass with the production changes reverted, so neither the drain nor the committer
      needs a change.
  - **What it would remove:** the exception at `crates/core/src/staged_publication.rs:1093` and
    `:1106`, the uncounted marks in `install`, and the large batch of the first finding.
  - **Not settled by my probe:** where `unlink` and the overwrites get the group's nonce (I used a
    fixed one), and whether it needs a `seggrp:` reservation. If the builder rejects this route, the
    reason should replace the "no route" claims.

## Confirmed, low severity

- **A Complete over a prior that lists one short chunk twice is now refused**
  (`crates/core/src/multipart/complete.rs:1961`; second T4 finding).
  - **Failing case:** a 100,000-byte record of `EcScheme::None` chunks whose two shortest references
    are the same chunk. The flip fails with `the contribution mutates "orphan:0:5:0" twice`. The base
    publishes it, and so does the patch when the two ids differ.
  - **Reach:** I found no production writer that produces it. Two chunks are left out only when a
    reference is under 83 bytes, and minted ids are at least 2^127
    (`crates/core/src/metadata/ops.rs:815`), which makes the shortest one longer than that. Skipping
    a key already marked in `inline_marks` would close it.

## Attempted, could not refute

- **Red to green.** I reran it with the production files reverted and the test kept: the same 8 tests
  fail as in `gate-logs/C4-verify.log`, and all 13 pass with the patch. Case (b) really holds on the
  base ("the advanced value is 100023 bytes, past 100000"), as the brief required. The tests go
  through the production writers, Complete and `reconcile_step`, and name no symbol the patch adds.
- **The stamp on Complete's marks.** I looked for a stamp taken before a long segment phase, which
  would shorten the grace. The clock is read once, immediately before the flip, and it is the same
  wall clock that deletes stamp with.
- **The exception letting other work through.** Test (e) covers a flip carrying real extra entries
  beside one valid chunk's marks, the marks of a chunk the prior does not name, and the whole prior's
  marks. Each is still refused with `BatchOverOps`, and the byte budget still counts everything.
- **Evidence left out or given twice.** For all four removals the marks and the obligation together
  cover every old position exactly once, and the test asserts it on the batch sent.
- **Damaged priors.** Placements are proven before anything is built on all four paths, and case (d)
  covers a prior over the ceiling.

## Not checked

- `C5-mutants` is still pending in `check-gates.json`, and I ran no sweep of my own.
- Nothing here ran on FoundationDB or TiKV. The timeout is the patch's and proposal 0016's own
  claim, not something I measured.

<!-- pdca:leaf-complete -->
