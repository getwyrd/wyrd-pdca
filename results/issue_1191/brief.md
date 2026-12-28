# Brief — issue 1191 / s3-request-body-idle-bound

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers: `origin/main @ e343dac`.

- **Slug:** s3-request-body-idle-bound
- **Track:** alpha
- **Defect:** an S3 client that sends a request head and then stops sending its body holds a handler, a
  connection and its buffers until it disconnects. Nothing at the front door bounds that wait
  (`axum::serve`, `crates/gateway-s3/src/lib.rs:347-349`, has no timeout). Only UploadPart has a bound:
  `PartBody` (`crates/gateway-s3/src/multipart_body.rs`) fails a body that sends nothing for 30 s with
  `400 RequestTimeout`. Every other route that reads a body waits forever:
  - **PutObject**, all three payload forms: the raw stream at `crates/gateway-s3/src/dispatch.rs:374-378`.
    An `aws-chunked` PUT that declares more than it sends waits at the end too
    (`streaming.rs:474-479`).
  - **DeleteObjects**: `buffer_capped` at `bulk_delete.rs:175`.
  - **CopyObject**'s empty-body check: `copy.rs:408`.
  - **CreateBucket** and **DeleteBucket**: `read_intact_body` at `bucket.rs:356` and `:449`.
  - **CreateMultipartUpload, AbortMultipartUpload, ListParts, ListMultipartUploads**: `intact_body` at
    `multipart.rs:337`.
  - **CompleteMultipartUpload**: `read_capped` in `multipart_complete.rs:234`.
- **Success criterion:** on each of those ten operations, a signed client that sends the head and part
  of the declared body and then goes silent, keeping its connection open, is answered
  `400 RequestTimeout` once it has sent nothing for 30 s, and the request changes nothing: no object
  published or replaced, no key deleted, no bucket created or removed, no upload created, aborted or
  completed. A client that keeps sending, with gaps shorter than 30 s but a total longer than 30 s,
  is never cut off **by this bound**: shown by a slow PutObject whose body is smaller than one storage
  chunk, and a slow request on one buffered route, both of which succeed.
  RED on `origin/main` for all ten (no answer ever comes), GREEN with the fix.
- **Falsifiability:** RED on the plain cargo runner over a loopback socket, with the in-process gateway
  (redb in memory, `FsChunkStore` in a tempdir). The test caps its own wait (e.g. 60 s) and fails by
  assertion when no answer came. All stalled requests run **at the same time**, so the file costs
  about one 30 s bound, as `a_part_body_that_sends_nothing_is_a_request_timeout` does
  (`crates/server/tests/s3_multipart_parts.rs:2055-2150`). Real time, not a paused clock: real sockets
  under a paused tokio clock fire timers early. The red was derived from the code at Plan, not run.
- **Invariant to restore:** every await on external work is bounded (AGENTS.md § *Await discipline*).
  Here: **no** S3 route waits on a silent client past one stated bound, whichever way it reads its body.
  The bound is measured on the transport, from the moment a read finds nothing until a byte arrives, so
  a slow client that keeps sending is never cut off. A commit already sent is never cut by it: the
  bound covers reads of the request body and nothing else.
  **What this does not promise:** that every slow upload succeeds. PutObject leases each storage chunk
  (1 MiB by default) for 30 s (`DEFAULT_LEASE_TTL_MILLIS`, `crates/server/src/lib.rs:129`) and renews
  only when the next chunk has filled (`crates/core/src/write.rs:806`, `:881`). So a body of more than
  one chunk that takes 30 s or more to fill the next one fails with `LeaseLapsed`, today and after
  this fix, even while bytes keep arriving. That is the lease rule (#490), not this bound; #1363 owns it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Conflicts with:** 1276
- **Ordering note:** 1276 and this brief both edit `docs/design/architecture/06-runtime-view.md` §6.1
  (different paragraphs, lines 22 and 26). Nothing else is shared.
- **Surfaces:** data
- **Difficulty:** medium (one crate, but every body-reading route and its error mapping)
- **Do model:** opus
- **Scope:** bound how long every S3 route other than UploadPart waits on a client that has stopped
  sending its body, by the rule and the 30 s value UploadPart already uses. Included:
  - **One rule, not two.** The routes and UploadPart must not end up with separate idle-timer
    implementations that can drift. UploadPart's behaviour and its tests stay as they are. Types may be
    renamed now that they serve more than parts.
  - **The answer is `400 RequestTimeout` on every route.** Several call sites turn any read error into
    something else: DeleteObjects answers `MalformedXML` for every `buffer_capped` error
    (`bulk_delete.rs:175-178`), and `BufferError::Read` becomes `IncompleteBody` in `multipart.rs`,
    `copy.rs` and `multipart_complete.rs`. A torn body keeps the answer each route gives today. On the
    `aws-chunked` path the decoder wraps the source's error in `IncompleteBody`. `error::classify`
    already looks inside that wrapper for `PartBodyError` (`error.rs:348-354`); keep that working.
  - **Existing caps stay** as they are: byte caps, declared lengths, decoded lengths.
  - Remove every `deferred: #1191` marker and the sentence beside it: `bucket.rs:352-355`, `:447`,
    `copy.rs:164-166`, `multipart.rs:333-336`, `multipart_complete.rs:235-238`,
    `streaming.rs:47-52`, `:474-477`, `:624-625`.
  - Living architecture: `06-runtime-view.md:26` ends by saying the wait has no deadline and is tracked
    in #1191. Also check the mention at `:106`. State the bound instead, and do not write that a slow
    upload always succeeds. /
  **out of scope:** a deadline on the request **head** or on an idle keep-alive connection; a limit on
  concurrent requests (#1332); keeping a PutObject's leases live between two filled chunks (#1363);
  a minimum transfer rate or a total time limit; making the bound
  configurable; bodies on routes that never read one (GET, HEAD, DeleteObject); the general
  typed-error question in #1218; response-side stalls.
- **Repro instruction:** on `origin/main`, start the in-process gateway as
  `crates/server/tests/s3_aws_chunked_body_end.rs:72-119` does, send a signed PutObject head with
  `Content-Length: 100` and 10 body bytes, and keep the socket open: no answer comes. As a test:
  `cargo test -p wyrd-server --test s3_request_body_idle`.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_request_body_idle.rs` (NEW file, `#![forbid(unsafe_code)]`). One
  leg per operation above, plus PutObject in each payload form (signed, `aws-chunked`, unsigned) and an
  `aws-chunked` PUT that sends its terminating chunk but fewer bytes than its `Content-Length`. Plus the
  slow-but-sending control on PutObject and on one buffered route. **Keep the PutObject control's body
  smaller than one storage chunk:** then the first lease is taken only after the body has ended, so
  lease expiry cannot decide the result. Use only API on `origin/main`. The
  multipart legs need the reaper declared on `S3Config`, or they answer `503` before the body is read:
  copy the set-up of `s3_multipart_parts.rs`.
- **Citations expected:** Do must cite path:line on the target branch for every change. Peer callsite to
  mirror: UploadPart wraps its raw body in `PartBody` at `crates/gateway-s3/src/multipart.rs:449`,
  before anything de-frames it.
- **Prior-art check (triage cycles):** searched by path (`crates/gateway-s3/src/**`) over merged history
  and closed PRs. `2b91da2` put a **total** deadline on the multipart body read and `e6a7b0a` reverted
  it, saying the bound belongs to #1191 and must measure transport **inactivity**: do not repeat a
  total deadline. PR #1197 added UploadPart's bound; `c890217` (#1192) ended the decoder where the
  transport ends and deferred the wait here. No PR is open.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a
draft PR MAY happen during the cycle (useful for CI feedback). The PR MUST NOT be
marked ready before sign-off accepts.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T4 Contribution — Confirm the recorded affected-path prior-art search covers merged and closed/rejected work — the brief identifies the reverted total deadline, but the supplied target has one base commit, no remote, and none of the cited historical objects, so independent completeness cannot be established (`brief.md:91`, `reviewer-grounding.log:2`, `reviewer-grounding.log:11`).. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T5 Judgment — Make the fixture own its server task and bound client connect/write waits — otherwise its lifetime and test deadline guarantees do not meet the standing rubric (`AGENTS.md:196`; `crates/server/tests/s3_request_body_idle.rs:108`, `crates/server/tests/s3_request_body_idle.rs:137`, `crates/server/tests/s3_request_body_idle.rs:424`, `crates/server/tests/s3_request_body_idle.rs:475`).; `crates/server/tests/s3_request_body_idle.rs:424`: The new socket helpers leave connection establishment and writes outside any timeout (`send_part` does the same at line 476; shutdown at line 772 is also unbounded). `PROMPT` and `PATIENCE` start only inside `read_reply`, so a stalled setup/write can hang the regression before its bounded response assertion. Bound each exchange or its individual I/O operations, allowing for intentional pacing; the existing `exchange_paced` in `crates/server/tests/s3_multipart_parts.rs:1068` demonstrates the whole-exchange pattern.; `crates/server/tests/s3_request_body_idle.rs:137`: Discarding the serving task's `JoinHandle` detaches the indefinite serve loop. Dropping `Served` removes its chunk directory without stopping the listener/gateway, leaving cleanup dependent on eventual runtime teardown and violating the rubric's abort-on-drop requirement. Retain the handle and abort it when the fixture drops, keeping storage alive for the task's lifetime; the existing fixture at `crates/server/tests/s3_multipart_parts.rs:690` already implements abort-on-drop.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1191/review-
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — `crates/server/tests/s3_request_body_idle.rs:556`: no test holds the bound to 30 s from above. The quiet legs only reject an answer that comes *before* `IDLE` (`waited < IDLE`), and otherwise accept anything within `PATIENCE`, 60 s (`:70`). The UploadPart test is also lower-bound only (`crates/server/tests/s3_multipart_parts.rs:2115`, cap 90 s at `:141`). **Concrete case, run:** I set `REQUEST_BODY_IDLE` (`crates/gateway-s3/src/multipart_body.rs:57`) to 55 s in a scratch copy. Everything still passed: gateway-s3 lib 158, server lib 105, `s3_multipart_parts` 21, `s3_request_body_idle` 4. The brief's criterion is an answer "once it has sent nothing for 30 s", so the green run proves "between 30 s and 60 s". An upper limit on `waited` in `Leg::fault` (for example `IDLE` plus 15 s) closes it. Low severity: the shipped constant is correct.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
