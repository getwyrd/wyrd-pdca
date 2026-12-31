# Build notes: issue 1288

## Cause and change
Citations are lines on `origin/main` (40298bb). The worktree sits on the integration branch, which
also holds #1274, so the lines in `write.rs` and the docs are lower down there. The patch applies to both.

- `crates/core/src/write.rs:569` and `:641`, and `crates/server/src/lib.rs:480`: each ran
  `release(..).await?` after `Committed`, so a failure of the second commit replaced the answer of
  the first. All three now call `write::release_published`.
- `crates/core/src/write.rs`, new `release_published` after `release`: it returns `()`, so a caller
  cannot pass a failure on. It logs one warning (`wyrd.write.release`: `key`, `attempted`, `error`),
  which says the entries *may* have been left behind. `write::release` is unchanged.
- `docs/design/architecture/06-runtime-view.md`, section 6.1: a paragraph on what happens after the commit.
- `// deferred: #1301` is at the warning and at the three calls. The PR text should name #1301 too.

The buffered PUT, the streaming PUT and CopyObject all share `Gateway::commit_written`, so one call
covers them.

## Choices a reviewer may ask about
- **A removal answered `Conflict` is reported too.** `release` drops that outcome without a word. The
  batch has no precondition, but a backend may still refuse it over a racing write. So the helper
  calls `metadata::sweep_pending` itself. The brief did not name this case; the test covers it.
- **An empty object skips the removal.** It has no entries, so the old code committed an empty batch,
  and a failure of that would have warned about 0 entries. This saves one commit and is not tested
  on its own.
- **A removal that hangs still delays the answer**, as today. The brief is about failures; the
  helper adds no timeout, and any limit is the metadata backend's own.
- **Ruled out:** ignoring the result (hides leftovers, fails (c)); a retry (out of scope); a
  background task (core has no runtime); handling the error at each call (three copies of the warning).

## Red and green
Run with `cargo test -p wyrd-server --test published_write_release_fault`, under `timeout`.
- With the fix: 6 passed.
- With the changes to `crates/core` and `crates/server/src` reverted: 4 failed, 2 passed. The three
  direct tests fail on `the object was published: injected commit fault`; the copy test fails its
  200 assertion. The two that pass are the criterion (e) controls, as the brief expects.

## Refuting the test
- **(a) Genuine red? Yes.** The fix was reverted and the test re-run, with the result above. The red
  run stops at the first fault, the plain error. The unknown-result and `Conflict` rounds were
  therefore seen green, but not each seen red on its own.
- **(b) Production path? Yes.** It drives the real `Gateway`, the S3 server on loopback with signed
  requests for the copy, `write_new_object`, `write_new_object_placed`, and the binary's own JSON log
  subscriber, over redb and the fs chunk store.
- **(c) Fixture includes the fault? Yes.** The wrapper faults the removal batch itself. Each write
  asserts that exactly one batch was faulted, and that the entries are left, or are gone when the
  store applied the batch and then answered the error.

## Gates
- `cargo xtask ci`: all checks passed, rc=0, DST included. A first run failed only on two network fetches the
  sandbox refused (`cdn.jsdelivr.net`, `github.com`); the second run declared those hosts.
- The docs paragraph moved a few lines during the second run, so the patch also applies to plain
  `main`. The docs lint, the site render and `typos` were run again on the final text and pass.
- `gitleaks` found nothing in the new test, which uses the AWS documentation example key as its peers do.

## For sign-off
This is a partial fix, as the brief says. Entries left behind are cleaned up by #1301, and a custodian
without `--gc-expired-pending` never removes them. Closing #1288 accepts that.
