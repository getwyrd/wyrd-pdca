# Build notes — issue 1191 / s3-request-body-idle-bound (iteration 4)

**Result: every S3 route that reads a body answers a client that goes quiet for 30 s with
`400 RequestTimeout`, and the request changes nothing.** With the fix reverted, the new test fails
on all ten operations; with the fix it passes. `engine/xtask.sh ci` (the project's own runner)
passes on the final tree, with no step skipped.

This round closes round 3's one open finding: the tests now fail if the bound is too long, not only
if it is too short. The production code is unchanged, apart from one doc comment.

**For your decision:** a signed or unsigned single-shot PutObject whose connection breaks off
answers `500 InternalError` today. I kept that, because the brief says a torn body keeps the
answer each route gives today. It is a client fault answered as the gateway's own, so you may want
`400 IncompleteBody` instead. To change it, delete `torn_put` *(new)* `dispatch.rs:565` and its one
call at `:428`, and change `torn_put` in the test to `(400, "IncompleteBody")`.

Line numbers are `origin/main @ e343dac` unless marked *(new)*.

## What this round changed

- **An upper limit over the wire.** Every quiet client must be answered between 30 s and 45 s after
  its last byte (`LATEST` *(new)* `crates/server/tests/s3_request_body_idle.rs:69`, checked in
  `Leg::fault` at `:559`). Before, anything up to the 60 s cap passed. The 15 s of slack is what the
  finding suggested; a tighter limit could fail on a busy machine.
- **The exact value, on a virtual clock.** That slack would still let a 40 s bound pass. So the unit
  test for buffered bodies now also requires 30 s, to within 1 ms (*(new)*
  `crates/gateway-s3/src/tests.rs:490`, the check at `:521`). It goes through `RequestBody::of`, the
  wrap every route gets, so it covers UploadPart too without touching UploadPart's own tests.
- **Two doc sentences made exact.** They said the bound never cuts off a client that "keeps
  sending". Round 3 showed this holds for body bytes only: a client that spends 30 s sending just
  HTTP chunk-size lines or trailers is timed out. `multipart_body.rs:13-22` *(new)* and
  `06-runtime-view.md:26` now say "body bytes". The behaviour is the rule UploadPart already had.

## The production change (as in rounds 2 and 3)

- **One wrap, before routing.** `dispatch` wraps the body once as `RequestBody`
  (`crates/gateway-s3/src/dispatch.rs:52`, *(new)* `:54`). Each route's parameter type is now
  `RequestBody` instead of axum's `Body`: `bucket.rs:281`, `:438`; `bulk_delete.rs:81`, `:167`;
  `copy.rs:99`, `:398`; `multipart.rs:436`, `:527`, `:555`; `multipart_complete.rs:159`, `:200`,
  `:234`; `dispatch.rs:548`. A route never gets the raw body, so it cannot forget the bound.
- **One rule.** UploadPart's `PartBody` is that type, renamed (`multipart_body.rs`). UploadPart's
  own wrap (`multipart.rs:447-455`) is gone, because `dispatch` did it already. The timer logic is
  unchanged.
- **The answer.** `buffer_capped` gained a third refusal, `BufferError::Stalled`. Its four callers
  answer it as `RequestTimeout`: `bulk_delete.rs:175`, `copy.rs:408`, `multipart.rs:558`,
  `multipart_complete.rs:239`. They match with no wildcard, so a later caller has to decide too.
  PutObject already reaches `error::classify` (`error.rs:264`, `:348-354`), which still looks inside
  the decoder's wrapper.
- **Markers.** All the `deferred: #1191` markers the brief lists are gone, each with its sentence.
- **Living docs.** `06-runtime-view.md:26` states the bound and says it does not promise that a
  slow upload succeeds (#1363). `:106` points to it.

## Refute your own test

- **(a) Genuine red? Yes.** I reverted `crates/gateway-s3`, kept the test and ran it. The main test
  failed by assertion, naming all 13 legs as "not answered and closed within 60s of its last byte".
  The stored-chunk test failed the same way. The two controls pass on the base, as intended.
- **(b) Production path? Yes.** Loopback sockets drive the real router, SigV4 check, decoder,
  gateway and write path, over redb in memory and `FsChunkStore`. The only test type in the path
  forwards every metadata call, so that the test can read the store.
- **(c) Fixture includes the fault? Yes.** Each client really sends part of its body, stops, and
  keeps its socket open. "Changes nothing" compares every metadata record before and after. The
  same requests are then sent whole and succeed, so only the silence refused them.

I also changed the constant by hand, to show the new checks catch it:

| `REQUEST_BODY_IDLE` | Over the wire | Virtual clock |
|---|---|---|
| 55 s (the reviewer's case, which passed everything in round 3) | both quiet-client tests fail: "answered 55.0…s after its last byte, not from 30s to 45s" | fails: "quiet after 55s, not 30s" |
| 31 s | not run; inside the slack | fails: "quiet after 31s, not 30s" |

## Sources beyond `brief.md`

The carry-forward block points to `iteration-v3/`, so I read its patch, notes and Check findings
and built on that patch.

## Left out

- **The threat model.** The security advisory suggested naming the bound in
  `14-threat-model.md:113` (§14.5) and §14.7. The brief's scope lists only `06-runtime-view.md`, and
  round 3's triage proposes this as a follow-up issue.
- **The deferred lease finding** (`deferred-findings.json`). The brief now says a slow PUT can still
  fail on its lease (#1363), and the slow control stays under one storage chunk. It needs your tick
  in §6, not code.
- **An upper limit in UploadPart's own test** (`s3_multipart_parts.rs:2115`). The brief says
  UploadPart's tests stay as they are, and the virtual-clock check covers the shared bound.

## Ruled out

- **Wrapping at each route.** Six wrap sites (PutObject, UploadPart and four buffered reads)
  instead of one, and the next route can leave it out.
- **Wrapping inside `buffer_capped` plus the PutObject arm.** Three sites with UploadPart, and it
  still depends on each new reader remembering.
- **A tower or axum timeout layer.** It bounds the whole request, which is the total deadline
  `e6a7b0a` reverted, and it could cut a commit already sent.
- **Lowering the test's 60 s cap to 45 s instead of adding a limit.** One constant fewer, but a
  bound that is too long would then be reported as no bound at all.
- **Renaming `multipart_body.rs`.** The name is now too narrow. But the red leg of C4-verify reverts
  the patch file by file, and round 2 found it cannot undo a rename. The module doc says why the
  name stays.

## Small things to know

- The log text for a quiet or torn body now says "the request body", not "the part body",
  UploadPart included.
- `s3_multipart_parts.rs:138` changed in one comment only, the constant's new name.
- The new test file takes about 36 s, since its waits overlap.
- The stored-chunk test leaves leased chunks behind, as any PutObject that fails partway does. The
  custodian collects them.
- `x-amz-trailer` uploads have no leg of their own. They wait in the same decoder function
  (`streaming.rs:626`) over the same bounded body.
- `rustfmt`, `typos`, `gitleaks` and `git diff --check` are clean on every touched file.
- My CI run checked dependency advisories offline, against a cached database older than an entry
  already in `deny.toml:97`. The patch changes no dependency, so only newer advisories against the
  base could differ.
