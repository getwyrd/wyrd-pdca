# Adversarial review: issue 1271

**Verdict: attempted to refute the evidence, the fix and the gate verdicts; could not.** Nothing here needs a human decision or another build round. I re-ran everything below on scratch copies of `$PDCA_TARGET`; the forced delay was temporary code in those copies only.

## The evidence

- **Forced red→green reproduces.** I delayed only the bulk task's reads after its first by 300 ms, inside the store wrapper's `get` (`crates/server/tests/s3_bucket_delete.rs:412`). The unfixed failures are the reported one: `photos/absent-0` answers `NoSuchContainer` where `Ok(false)` is expected.

  | Read delayed | Unfixed, failed | Fixed, failed |
  |---|---|---|
  | `bucket:photos` | 20/20 | 0/20 |
  | `bucket-creation:photos` | 20/20 | 0/20 |
  | `bucket-deleting:photos`, before the read | 0/20 | 0/20 |
  | `bucket-deleting:photos`, after the read | 0/20 | 0/20 |

  The last two rows show no red on the unfixed test, so they are not proof of the fix. They only show the wait does not break when the fence read is slow.
- **Natural runs agree.** Whole test binary, two CPUs: unfixed 13 of 150 failed (`taskset -c 2,3`), fixed 0 of 300 failed (`taskset -c 0,1`).
- **The C4-verify `pass` is not evidence of the fix.** `gate-logs/C4-verify.log` says `PASS (green-only)`, as the brief predicted for a test-only change. The evidence is the forced runs above. `gate-logs/C4-ci.log:3924` shows the edited test ran and passed, and `:6030` shows `xtask ci: all checks passed`.

## The fix

- **Tried: the count of 16 is reached by some other read, so the wait returns early. Could not.** The count is one read up front plus 15 absent keys (`crates/server/tests/s3_bucket_delete.rs:2169`). `unlink` makes no bucket read before its commit (`crates/core/src/metadata/ops.rs:162`), and the held first key keeps the last two keys from starting. I read the count when the wait returned and again 500 ms later: exactly 16 both times, in 20 of 20 runs on two CPUs.
- **Tried: the count moves before an absent key's answer is settled. Could not.** The fence is the last of `read_name`'s three reads (`crates/core/src/metadata.rs:243-246`), and the counter moves only after the inner read returns.
- **Tried: the new wait hides a real gateway regression. Could not, for two mutants.**
  - Removing under no pin (`crates/server/src/lib.rs:985`) still fails, on `photos/last`: `Ok(true)` instead of `NoSuchContainer`.
  - Skipping the absent key's second read (`crates/server/src/lib.rs:989`) fails after 30 s with `1 of 16 reads of bucket-deleting:photos finished, and no more within 30s`. That also exercises the deadline message.
- **Not exercised: the "it ended first" branch** of `until_fence_reads` (`crates/server/tests/s3_bucket_delete.rs:278-296`). By reading, it is sound: the held first removal means the bulk delete can end there only by panicking, and the branch then prints the join error.
- **Scope and assertions hold.** The diff touches one test file, removes or loosens no assertion, and adds no sleep, retry, `#[ignore]` or smaller `FANOUT`.

## Notes, no action needed

- The wait counts fence reads in total, not per key. If the gateway later reads the fence once more before the held commit, the wait could return one absent key early and the rare failure could come back. The comment above the wait states the assumption, and it is true of today's code.
- The `fence_reads` field doc (`crates/server/tests/s3_bucket_delete.rs:218-221`) says each counted read is a whole read of the bucket. That holds for a gateway pinning `photos`, which is all this test counts. DeleteBucket also reads the fence directly (`crates/server/src/container_delete.rs:130`), so a future user of the counter should not rely on that sentence across a delete.

## Not checked

- `build-notes.md` is withheld from this review, so I did not confirm that it records the brief's three runs, or names any sibling test with the same gap.

<!-- pdca:leaf-complete -->
