# Adversarial review — issue 1180 (advisory)

**Result: I could not refute the fix.** The red→green is real and goes through the production path. Two smaller items remain: one false comment, and one success-criterion claim that is wider than what holds. Neither shows a case where the new routing loses or strands a fragment.

## Findings

- NEEDS-HUMAN [impl] — `crates/custodian/src/retirement.rs:151-156`: **the patch adds a false statement, which its own other comment contradicts.** (Comment only, minor.)
  - This comment says every installer is held to `RETIRE_VALUE_CEILING`. The patch adds that the ceiling hold is only for an obligation installed "by an earlier build".
  - `crates/core/src/multipart/retire.rs:689-691`, also written by this patch, says the `{chunks}` installer "does not measure a wider scheme's list".
  - The code agrees with the second. `obligation_for` (`crates/core/src/multipart/commit.rs:1209`) and `part_chunks` (`crates/core/src/multipart/retire.rs:1241`) check the scheme and never the length.
  - Concrete case, by arithmetic and not run: RS(20,5), 20-digit D-server ids and 16 MiB chunks. A part of 156 chunks, 47 of them with 38-digit ids and the rest with 39, gives a `{chunks}` value of 99,961 bytes. The store takes that, but the drain's shortest position does not fit, so this build can install an obligation that is held.
  - Someone looking at a `value-past-ceiling` hold would be told this build cannot have caused it. Fix: except the `{chunks}` list at `:151-156`. The missing check itself is older and outside this brief.

- NEEDS-HUMAN [human] — `crates/core/src/metadata/ops.rs:329`, `:660` and `crates/core/src/staged_publication.rs:1080`: **"every sound flat object the store can hold can be deleted, overwritten and replaced by a Complete" is still false for records written before placement was recorded, at any length.**
  - All three sites require `encode(prior)`. That adds `"placement":[]`, so it never equals the stored bytes.
  - I ran it on the patched tree under a valid marker with records of 246, 3,838 and 56,759 bytes. `unlink` commits. Both overwrites answer `Conflict`, and Complete answers `Refused(OperationAborted)`. A retry reads the same record and re-encodes it the same way, so it cannot succeed.
  - The patch did not cause this and its size routing is not involved. It is disclosed only in a test comment (`crates/custodian/tests/over_ceiling_flat_retirement.rs:1464-1468`), with no tracking issue named.
  - To decide: accept the criterion as covering only records this build encodes, and file an issue for the rest, or widen the scope.

## What I tried and could not break

- **The evidence.** I re-ran both legs in a scratch copy. With the fix, 15 of 15 pass. With `crates/core` and `crates/custodian/src` reverted and the test kept, 9 of 15 fail, the same nine as in `gate-logs/C4-verify.log`. The reasons are the right ones: `ValueOverCeiling` for the unlink and overwrites, and for Complete the hold the brief asked for ("the advanced value is 100023 bytes, past 100000"). The (d) and (e) tests are green on both sides, as the brief says they should be.
- **A test that passes for the wrong reason.**
  - Naming the group by `(inode, version)` alone (`crates/core/src/metadata/retirement.rs:463`) fails test (g).
  - Writing the `seg:` rows without `require_absent` (`:417`) fails seven tests.
  - A narrow `cargo mutants` run over the new helpers gave 12 mutants: 2 caught, 0 missed, 10 that do not compile. The caught ones include the `Stop::Record` arm at `crates/core/src/multipart/complete.rs:2019`, which survived in round 2. The whole-diff `C5-mutants` gate is still pending.
- **Other readers of `seg:` records.** The drain (`crates/custodian/src/retirement/marks.rs:1013`), the orphan-identity cleanup (`crates/custodian/src/orphan_identity.rs:1608`) and the restore fence (`crates/custodian/src/restore.rs:1281`) all reach a group through the obligation, root or session that names it. I found none that assumes a `seggrp:` reservation or a session behind every group.
- **The "at most twenty records" bound** (`crates/core/src/metadata/retirement/tests.rs`). It holds by my arithmetic for mixed lists too: a segment closed by count uses at least 158 × 33 stored bytes, and one closed by size uses far more.
- **Leased overwrites near the operation budget.** The `seg:` rows cost room. Over an 800-chunk prior, an overwrite of up to 494 new chunks commits when the obligation is 99,931 bytes, but only up to 482 when it would be 99,967. From 483 it is refused as `OverBudget`, with a message that calls the object sound. This is documented at `crates/core/src/metadata/ops.rs:500-506`, and the brief puts `OverBudget` out of scope, so I do not count it as a refutation. The new test's leased overwrite publishes only one chunk (`over_ceiling_flat_retirement.rs:823`), so it does not show this limit.
- **Not exercised:** FoundationDB and TiKV. Under a valid marker no removal takes the large-batch route the brief worried about; the largest routed batch I saw was 500 operations and about 260 KB.

<!-- pdca:leaf-complete -->
