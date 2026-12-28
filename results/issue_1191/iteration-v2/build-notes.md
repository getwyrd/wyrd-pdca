# Build notes — issue 1191 / s3-request-body-idle-bound (iteration 2)

**Result: every S3 route that reads a body now answers a client that goes quiet for 30 s with
`400 RequestTimeout`, and the request changes nothing.** The new test is red on the base for all
ten operations (13 legs) and green with the fix. `cargo xtask ci` passes on the final tree.

**For your decision:** a signed or unsigned single-shot PutObject whose connection breaks off
answers `500 InternalError` today. I kept that, because the brief says a torn body keeps the
answer each route gives today. It is a client fault answered as the gateway's own, so you may want
`400 IncompleteBody` instead. To change it, delete `torn_put` (`dispatch.rs`, 9 lines plus its
doc) and its one call, and change `torn_put` in the test to `(400, "IncompleteBody")`.

Line numbers are `origin/main @ e343dac` unless marked *(new)*.

## What changed

- **One wrap, before routing.** `dispatch` wraps the body once as `RequestBody`
  (`crates/gateway-s3/src/dispatch.rs:52`, *(new)* `:54`). Each route's parameter type is now
  `RequestBody` instead of axum's `Body`: `bucket.rs:281`, `:438`; `bulk_delete.rs:167`;
  `copy.rs:99`, `:398`; `multipart.rs:436`, `:527`, `:555`; `multipart_complete.rs:159`, `:200`,
  `:234`; `dispatch.rs:548`. A route is never given the raw body, so it cannot forget the bound.
- **One rule.** UploadPart's `PartBody` is that type, renamed (`multipart_body.rs:35-135`).
  UploadPart's own wrap at `multipart.rs:447-455` is gone, because dispatch did it already. The
  timer logic is unchanged.
- **The answer.** `buffer_capped` gained a third refusal, `BufferError::Stalled`
  (`bulk_delete.rs:67-90`). Its four callers answer it through `gateway_error_response`:
  `bulk_delete.rs:175`, `copy.rs:408`, `multipart.rs:558`, `multipart_complete.rs:239`. They match
  the enum with no wildcard, so a later caller has to decide too. PutObject already reaches
  `error::classify` (`error.rs:264`, `:348-354`), which still looks inside the decoder's wrapper.
- **Markers.** All eight `deferred: #1191` markers are gone, each with its sentence.
- **Living docs.** `06-runtime-view.md:26` states the bound and says it does not promise that a
  slow upload succeeds (#1363). `:106` points to it.

## The carry-forward finding (T4, prior art)

It asked for proof that the prior-art search covers merged and closed work. No code change
follows from it. I checked both halves:

- **Merged:** `2b91da2`, `e6a7b0a` and `c890217` are all ancestors of the base. `e6a7b0a`'s message
  says the deadline "belongs to #1191, which bounds every S3 route on transport inactivity". This
  patch has no total deadline.
- **Closed or rejected:** GitHub search on 2026-12-27 found no closed-unmerged PR that mentions
  #1191. Six PRs mention it and all six are merged (#1042, #1187, #1195, #1196, #1197, #1231). The
  only closed-unmerged PRs matching `s3` are three dependency bumps (#525, #526, #1159).

I did not open `iteration-v1/`. My role reads `brief.md` only, so this is a fresh build, not an
edit of the previous patch.

## Refute your own test

- **(a) Genuine red? Yes.** I reverted `crates/gateway-s3` and kept the test. The main test failed
  by assertion, listing all 13 legs as "no answer 60s after its last byte". The two controls pass
  on the base, as intended.
- **(b) Production path? Yes.** Raw loopback sockets drive the real router, SigV4 check, decoder,
  gateway and write path, over redb in memory and `FsChunkStore`. The only test type in the path is
  a wrapper that forwards every metadata call, so the test can read the store.
- **(c) Fixture includes the fault? Yes.** Each client really sends part of its body, stops, and
  keeps its socket open. "Changes nothing" compares every metadata record before and after. The
  same requests are then sent whole and succeed, so only the silence refused them.

Further checks:

- Each quiet client pauses 5 s partway, so a bound on the total time would answer too early and
  fail the test.
- I replaced the `torn_put` call with a plain pass-through and the torn-body control went red. So
  that control does hold the `500` in place.

## Ruled out

- **Wrapping at each route.** Six wrap sites (PutObject, UploadPart and four buffered reads)
  instead of one, and the next route can leave it out.
- **Wrapping inside `buffer_capped` plus the PutObject arm.** Fewer sites (three with UploadPart),
  but it still depends on each new reader remembering.
- **A tower or axum timeout layer.** It bounds the whole request, which is the total deadline
  `e6a7b0a` reverted, and it could cut a commit already sent.
- **Renaming `multipart_body.rs` to `request_body.rs`.** The name is now too narrow. But the
  C4-verify red leg reverts a patch file by file and cannot undo a rename, so it would have failed
  or proved nothing. Only the types are renamed, and the module doc says why it has that name.

## Small things to know

- The logged text for a quiet or torn body now says "the request body", not "the part body",
  UploadPart included. Two unit assertions in `multipart_body.rs` follow it.
- `s3_multipart_parts.rs:138` changed in one comment only, the constant's new name.
- The new test file takes about 36 s, since its waits overlap.
- `x-amz-trailer` uploads have no leg of their own. They wait in the same decoder function
  (`streaming.rs:626`) over the same bounded body.
