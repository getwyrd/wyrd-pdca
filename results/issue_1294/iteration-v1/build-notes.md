# Build notes: issue 1294, refuse unserved write conditions

## What changed (path:line in the patched tree, base 117e94b)

- `crates/gateway-s3/src/write_condition.rs` (new): the one definition of the three common
  conditions, the two DELETE-only ones, the lookup, and the `501`. `// deferred: #1300` is at both
  lists. Presence alone decides; no value is read.
- `crates/gateway-s3/src/dispatch.rs:331`: object PUT, after the copy branch, before the length
  check and the body.
- `crates/gateway-s3/src/dispatch.rs:450`: DeleteObject, before `delete_object`.
- `crates/gateway-s3/src/multipart.rs`, the `Served::Complete(_)` arm of `multipart_response`:
  beside the UploadPartCopy refusal, before the gates, the body and any seam call.
- `crates/gateway-s3/src/copy.rs:107`: uses the shared list; its own list is gone (base `:65`).
  Its answer, message included, is unchanged.
- `docs/design/architecture/05-building-block-view.md`: a paragraph after the CopyObject one.

## Choices to know at sign-off

- **Complete is refused before the reaper and restore gates.** On a deployment with multipart
  undeclared, a Complete with a condition answers `501`, not `503`. This is what UploadPartCopy
  does (the peer the brief cites).
- **Two message wordings.** CopyObject still says "is not supported on CopyObject", because the
  brief says its answer must not change. The other three say "is not served yet on ...", because
  the brief says not to imply the gap is by design.
- **Order against other PUT refusals.** The copy-header `403`, `InvalidBucketName` and
  `KeyTooLongError` still win over the `501`; `411` for a missing length does not. All of them
  refuse before anything is stored.
- **Clients that send these headers today get an error where they got a `200`.** That is the point
  of the issue, but it is visible to users.

## Ruled out

- Refusing inside `complete_response`: it would need `headers` as a new parameter, and would sit
  after the gates.
- One check ahead of the method table: it would also hit GET and HEAD, which evaluate these
  headers, and CopyObject, whose message must stay.
- Honouring the conditions (`412`): out of scope, #1300.

## Refuting the test

Run through `engine/scripts/run-verify.sh`, pointed at a scratch clone at the base commit.

- **(a) Genuine red? Yes.** With production reverted the test compiles, and 6 of 7 tests fail on
  assertions: PUT and Complete answer `200`, DELETE `204`, the SDK's PUT succeeds, and the PUT that
  withholds its body gets no answer in 15 s. The 7th is the control (g), green on both sides by
  design. On the base the Complete test fails at its first case (body sent), so its withheld-body
  cases were not seen red separately.
- **(b) Production path? Yes.** Loopback HTTP, the real SigV4 check, the real dispatch, and a
  `Gateway` over redb (in memory) and the fs chunk store. Nothing is mocked.
- **(c) Fixture includes the fault? Yes.** An object is really there to be overwritten or deleted,
  an upload is really open, and each condition is sent with values that hold and values that do not.

With the fix the test also passed 25 runs in a row, a check for connection-reset flakes.

## Checks run

- `run-verify.sh`: PASS (red without the fix, green with it), on the final patch.
- `cargo xtask ci`: every check passed but two that need the network, which the sandbox blocked.
  - `render_site.py --check`: rerun with its host allowed, link audit OK.
  - The advisory database fetch (`cargo deny fetch db`): **not run**. The patch changes no
    dependency. Check's C4-ci covers it.
- After that run only a doc comment in `multipart.rs` was rewrapped; fmt, clippy and typos
  were rerun on `gateway-s3`.
- The repo's pre-commit hooks (gitleaks, machine-local files) were not run. The test holds only
  AWS's published example key pair, as `s3_copy_object.rs` does.
