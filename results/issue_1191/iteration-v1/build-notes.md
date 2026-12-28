# Build notes — issue 1191 / s3-request-body-idle-bound

Line numbers are the target branch, `origin/main @ e343dac`, unless marked *(new)*.

## For you to look at at sign-off

1. **A torn single-shot PutObject still answers `500 InternalError`.** The brief says a torn body
   keeps today's answer on each route, and this is today's: measured on the base, both the signed
   and the `UNSIGNED-PAYLOAD` form. The shared body type would have turned it into
   `400 IncompleteBody` on its own, so keeping `500` took deliberate code
   (`RequestBodyError::untyped_if_torn`, used in the two single-shot PUT arms). `400` looks like
   the better answer. Getting it means deleting that function with its two uses in `dispatch.rs` and two
   in the unit test, and changing `UNTYPED` in the new test. The in-code comments point at
   #1218. I took that number from the brief and did not open the issue, so check it covers this.
2. **The module is still called `multipart_body.rs`**, though it now serves every route. I renamed
   it first and put it back: `engine/scripts/run-verify.sh` cannot revert a patch that renames a
   source file. As a rename its `git checkout` of the new path fails; as delete + add the old file
   is not restored and the base does not compile, so no red could be measured. The types are
   renamed, as the brief allows, and the module doc says why the name stayed.
3. **`crates/server/tests/s3_multipart_parts.rs:138` changes by one word in a comment**, the name of
   the renamed constant. No UploadPart assertion changed there.

## What changed, and why this shape

UploadPart already had the right rule in `PartBody` (`multipart_body.rs:91`). It was applied at one
call site (`multipart.rs:449`), so every other route could read the bare body.

The rule now sits where the request is taken apart, before any route sees the body
(`dispatch.rs:52`), and the handlers take `RequestBody` where they took `axum::body::Body`. An
unbounded read is therefore not something a route can forget: it has no unbounded body to read.
That is the invariant in the brief, held by the type and not by ten call sites remembering it.

| Where (target branch) | Change |
|---|---|
| `dispatch.rs:52` | `RequestBody::of(body)`, once, for every route |
| `dispatch.rs:374-378`, `:387`, `:406`, `:419` | PutObject streams that body in all three payload forms; the raw adapter is gone |
| `multipart_body.rs:47-129` | `PartBody`/`PartBodyError`/`PART_BODY_IDLE` become `RequestBody`/`RequestBodyError`/`REQUEST_BODY_IDLE`; the poll logic and the 30 s value are untouched |
| `multipart.rs:447-455` | UploadPart's own wrap removed: it is handed the wrapped body |
| `bulk_delete.rs:67-91` | `BufferError::Stalled`, apart from `Read`, so each caller must answer it |
| `bulk_delete.rs:175-178`, `copy.rs:408`, `multipart.rs:558`, `multipart_complete.rs:239` | `Stalled` goes through `gateway_error_response`: `400 RequestTimeout`, logged at `warn`. The other answers are as before |
| `error.rs:260-285`, `:343-354` | same lookup, inside the decoder's wrapper included, on the renamed type |
| `bucket.rs:352-355`, `:447`, `copy.rs:164-166`, `multipart.rs:333-336`, `multipart_complete.rs:235-238`, `streaming.rs:49-52`, `:474-477`, `:624-625` | every `deferred: #1191` marker and its sentence removed |
| `06-runtime-view.md:26`, `:106` | the bound stated, with what it does not promise (#1363) |

The body's log text changed from "the part body ..." to "the request body ...", since it now
appears for a PutObject too. Its unit test's expected string changed with it.

## Ruled out

- **Wrapping at each route**, as UploadPart did. About the same size (one wrap in the PUT arm, one
  in each of the four `buffer_capped` callers), but a route added later could miss it silently.
- **A timeout around `buffer_capped` or the handler.** That is a total deadline, which `2b91da2`
  tried and `e6a7b0a` reverted. Around the handler it would also cut a commit in flight.
- **Keeping one `BufferError::Read` and classifying it at each caller.** DeleteObjects used
  `Err(_)`, which is how a stall would have become `MalformedXML`. With its own variant, and no
  catch-all arm left, forgetting it does not compile.

## Tests

`crates/server/tests/s3_request_body_idle.rs` *(new)*, real sockets and real time, about 32 s:

- 17 clients go silent together: all ten operations, PutObject in each payload form onto a free key
  and over an object, and an `aws-chunked` PUT short of its `Content-Length`. Each must get
  `400 RequestTimeout` no sooner than 30 s after its last byte, its connection closed, and its
  target unchanged.
- Slow control: PutObject (signed, and one `aws-chunked` chunk) and DeleteObjects, three pieces 16 s
  apart. The PutObject bodies are 24,000 bytes under a 64 KiB storage chunk, so no lease can decide
  the result.
- The same requests sent whole are served, and change what they ask to. Without this, "nothing
  changed" could be a request that never could have worked.
- A torn body gets each route's present answer. This passes on the base too, which is the point.

Also one fast unit test in `gateway-s3/src/tests.rs`, on a paused clock, for telling a quiet client
from a torn or oversize body.

## Refuting my own test

- **(a) Genuine red? Yes.** On a clean export of the base with only the test file added: 1 failed,
  3 passed, "17 of 17 silent clients were not refused", each "no answer within 60s of its last
  byte". It fails by assertion, not by a build error. With the patch, 4 passed.
- **(b) Production path? Yes.** Raw bytes over loopback into the real router, SigV4 verifier,
  `aws-chunked` decoder, write path, redb and `FsChunkStore`. Nothing is mocked.
- **(c) Fixture includes the fault? Yes.** The clients really stop mid-body with the socket open,
  and the stalled PutObjects have already had a storage chunk written.

I also broke the fix twice, to see the test notice:

- never resetting the bound on a byte (a total deadline): the slow control failed with
  `RequestTimeout`;
- answering a DeleteObjects stall as `MalformedXML`: that leg alone failed.

## Checks run

- `cargo xtask ci` on the final tree: all checks passed, exit 0. An earlier run had failed only its
  two download steps (a pinned mermaid file, the RustSec database), because I had not declared
  those hosts to the sandbox.
- `cargo fmt --check`, clippy on both crates, `typos` on the touched files, and `gitleaks` with the
  target hook's flags over the patch: clean.
- `s3_multipart_parts` (21 tests) and `s3_aws_chunked_body_end` (7 tests): pass.
- Not run here: the `host-tikv` clippy row. The patch touches no feature-gated code.
