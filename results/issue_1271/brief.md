# Brief — issue 1271 / bulk-delete-test-pins-absent-key-order

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers are `origin/main`
> `00f4f49`.

- **Slug:** bulk-delete-test-pins-absent-key-order
- **Track:** alpha
- **Defect:** `d2_a_bulk_delete_never_removes_from_a_bucket_created_again_while_it_runs`
  (`crates/server/tests/s3_bucket_delete.rs`, assertion `:2139`) fails now and then, and fails CI on
  unrelated PRs: `photos/absent-0` answers `NoSuchContainer` where the test expects `Ok(false)`.
  **The test is wrong, not the gateway.** An absent key makes the gateway read the container again
  before it answers (`Gateway::delete_pinned`, `crates/server/src/lib.rs:1012-1026`): still the pinned
  creation is `Ok(false)`, anything else is `NoSuchContainer`. That is the documented rule
  (`c135fc1`). The test holds only the removal of `photos/first`, then deletes and re-creates the
  bucket. Nothing makes the 15 absent keys finish that second read first, so on a busy machine some
  read the new bucket and correctly answer `NoSuchContainer`.
- **Success criterion:** the test deletes the bucket only once all 15 absent keys have finished
  reading the container again, observed at the store and never assumed from elapsed time. Shown by
  three runs recorded in `build-notes.md`, with commands and counts:
  (1) **forced, before the fix:** a temporary delay on the absent keys' second container read makes
  the unfixed test fail in most of 20 runs;
  (2) **forced, after the fix:** with the same delay, 0 of 20 fail;
  (3) **natural, after the fix, delay removed:** 0 of 300 runs of the whole test binary fail under
  `taskset -c 0,1`.
  Every assertion the test makes today is still made, with the same expected values.
  `cargo xtask ci` is green.
- **Falsifiability:** RED is reachable on the plain cargo runner. The delay makes it easy: at Plan, a
  300 ms delay in the test's store wrapper failed 8 of 10 runs, and with a wait for the 15 reads added
  it failed 0 of 10. The natural race is much rarer: 36 of 300 on 2 CPUs in the issue, 1 of 60 at
  Plan. So run (3) supports the result but does not prove it; runs (1) and (2) do.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no dependency or conflict; no other brief in the run edits this file. The issue
  has no milestone. It is on `alpha` because it tests alpha's DeleteBucket work (#1224, PR #1236).
  Intake at authoring: alpha 5 of 6, this brief is the 6th. No override.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** make this one test control the order its assertions depend on. The wait is bounded by the
  file's `DEADLINE`, and fails with a message naming what was missing, including when the bulk delete
  ends early. Correct the test's doc comment so it says why the absent keys answer `Ok(false)`. /
  out of scope: any production file; accepting either answer for an absent key, retries, `#[ignore]`,
  a fixed sleep, `--test-threads=1` or a smaller `FANOUT` (each hides the race or drops coverage); the
  other tests in the file. If Do finds a sibling test with the same gap, name it in `build-notes.md`
  and leave it.
  If the evidence shows the gateway wrong after all, stop and record it as NEEDS-HUMAN.
- **Repro instruction:** `cargo test -p wyrd-server --test s3_bucket_delete --no-run`, then
  `for i in $(seq 1 300); do taskset -c 0,1 target/debug/deps/s3_bucket_delete-<hash> -q; done`. To
  force it, delay `Gated::get` (`s3_bucket_delete.rs:377`) for `bucket:photos` once the bulk
  delete has made its first read of that bucket, and keep the delay on until the bucket is created
  again.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_bucket_delete.rs` (existing file; edit the test in place)
- **Verification posture:** test-only change, so there is no production change for C4-verify to
  revert, and it will report green-only. That is expected and is not evidence of the fix. The
  evidence is runs (1)–(3) above, made by Do at build time; the reviewer can repeat (1) and (2) in a
  few minutes. Nothing is deferred to after Check.
- **Citations expected:** path:line for every change. Facts to build on, all in the target tree:
  - `BucketPin::read_name` makes three reads in order, `bucket:`, `bucket-creation:`,
    `bucket-deleting:` (`crates/core/src/metadata.rs:243-254`). The second read is over only when the
    last of the three has returned.
  - `delete_objects` reads the bucket once up front (`crates/server/src/lib.rs:967-978`), so that
    first read must not be counted as an absent key's.
  - The held `photos/first` keeps the fan-out window full, so `photos/last` and `photos/never` have
    not started and make no reads yet.
  - The file's own pattern for "wait until it is reached, or fail": `Gate::reached`.
- **Prior-art check (triage cycles):** searched by path. Merged: `218dd48`, `6e45fc3`, `c135fc1` (all
  #1224 / PR #1236), `3333bee`. No open or rejected PR touches the file. #1283 is a closed duplicate.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY happen
during the cycle. The PR MUST NOT be marked ready before sign-off accepts.
