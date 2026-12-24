# Build notes: issue 1294, refuse unserved write conditions (iteration 2)

## What this iteration changed

The production code is the previous attempt's, unchanged: no finding was against it. I read
`iteration-v1/patch.diff` and `iteration-v1/build-notes.md`, which the carry-forward names, and
started from that patch. I did not open the held-back findings.

- **The finding: the fixture detached its server task.** `Served` now keeps the `JoinHandle` and
  aborts it in `Drop` (`crates/server/tests/s3_write_conditions.rs:80-95`), as
  `s3_multipart_routing.rs:129-136` does.
- **The tests now run on one thread** (`#[tokio::test]`, as most peer suites do). `abort()` alone is
  only a request: on a multi-thread runtime another worker could still be polling the task while the
  directory is removed. On one thread nothing server-side runs once the drop starts.
- **The withheld-body Complete is its own test** (`:584`). Last time it shared a test with the
  body-sent case, which failed first on the base, so its red was never seen. Now it is.
- **One sentence added to the architecture doc**
  (`docs/design/architecture/05-building-block-view.md:141`): a Complete with a condition is refused
  before the two multipart gates. The next paragraph reads as if every multipart verb meets them
  first.

## The whole change (path:line in the patched tree, base 117e94b)

- `crates/gateway-s3/src/write_condition.rs` (new; `mod` line at `lib.rs:81`): the one definition of
  the three common conditions and the two DELETE-only ones, the lookup, and the `501`.
  `// deferred: #1300` is at both lists (`:22`, `:26`). No value is read.
- `crates/gateway-s3/src/dispatch.rs:331` (base `:326`): object PUT, after the copy branch, before
  the length check and the body.
- `crates/gateway-s3/src/dispatch.rs:450` (base `:440`): DeleteObject, before `delete_object`.
- `crates/gateway-s3/src/multipart.rs:306` (base `:301`): Complete, beside the UploadPartCopy
  refusal, before the gates, the body and any seam call.
- `crates/gateway-s3/src/copy.rs:107` (base `:65`, `:107`): uses the shared list. Its answer,
  message included, is unchanged.
- `docs/design/architecture/05-building-block-view.md:141`: the paragraph after CopyObject's.

## Choices to know at sign-off

- **Complete is refused before the reaper and restore gates.** Where multipart is not declared, a
  Complete with a condition answers `501`, not `503`. UploadPartCopy, the peer the brief cites, does
  the same.
- **Two message wordings.** CopyObject still says "is not supported on CopyObject", because the
  brief says its answer must not change. The other three say "is not served yet on ...".
- **Order against other PUT refusals.** The copy-header `403`, `InvalidBucketName` and
  `KeyTooLongError` still win over the `501`; the `411` for a missing length does not. All of them
  refuse before anything is stored.
- **Clients that send these headers today will get an error where they got a `200` or `204`.** That
  is the point of the issue, but users will see it.

## Ruled out

- Refusing inside `complete_response`: it would need `headers` as a new parameter, and would sit
  after the gates.
- One check ahead of the method table: it would also hit GET and HEAD, which evaluate these headers,
  and CopyObject, whose message must stay.
- Honouring the conditions (`412`): out of scope, #1300.

## Refuting the test

Run through `engine/scripts/run-verify.sh`, pointed at a scratch clone at the base commit, because
the sandbox does not allow a worktree under the primary checkout.

- **(a) Genuine red? Yes.** With production reverted the test compiles and 7 of 8 tests fail. PUT and
  Complete answer `200`, DELETE `204`, and the SDK's PUT succeeds. The PUT and the Complete that
  withhold their body each get no answer in 15 s. The 8th is the control (g), green on both sides by
  design. Each test stops at its first failing case, so on the base the later header and value
  combinations were not each seen red.
- **(b) Production path? Yes.** Loopback HTTP, the real SigV4 check, the real dispatch, and a
  `Gateway` over redb (in memory) and the fs chunk store. Nothing is mocked.
- **(c) Fixture includes the fault? Yes.** An object is really there to be overwritten or deleted, an
  upload is really open, and conditions are sent with values that hold and values that do not.

The abort-on-drop itself has no test of its own: it is fixture hygiene, checked by reading.

## Checks run

- `run-verify.sh`: PASS on the final patch, 9 runs out of 9 (both legs each time).
- `engine/xtask.sh ci` (`cargo xtask ci`): all checks passed, the advisory and docs link audits
  included.
- `gitleaks` 8.30.1 on each touched file, with the commit hook's `stdin` arguments: clean. The
  `pre-commit` wrapper itself was not run.
