# Brief — issue 1294 / refuse-unserved-write-conditions

- **Slug:** refuse-unserved-write-conditions
- **Track:** alpha
- **Defect:** the S3 gateway ignores a write condition it does not serve. An object PUT carrying
  `If-Match` or `If-None-Match` is stored as if the header were absent, so `If-None-Match: *`
  ("create only, never replace") overwrites an existing object and answers `200`. The PUT arm reads
  the copy source, content type and length from the head and never looks at a condition
  (`crates/gateway-s3/src/dispatch.rs:262-416`). `CompleteMultipartUpload` has the same gap:
  `multipart_response` gets the headers but hands `complete_response` none of them
  (`crates/gateway-s3/src/multipart.rs:318-320`), and neither `multipart.rs` nor
  `multipart_complete.rs` names a condition. `DeleteObject` ignores its conditions too: the DELETE arm
  passes only the key (`dispatch.rs:440`), so a delete meant for one version removes whatever is there.
  Bulk DeleteObjects already refuses its per-object conditions with `501`
  (`crates/gateway-s3/src/bulk_delete.rs:126`, `:234-243`), and CopyObject already refuses these headers with `501`
  (`crates/gateway-s3/src/copy.rs:65`, `:104-117`).
- **Success criterion:** `crates/server/tests/s3_write_conditions.rs` passes, RED on the base and
  GREEN with the change. Over the loopback HTTP listener with signed requests it shows, for each of
  `if-match`, `if-none-match` and `if-unmodified-since` (and for (f) also
  `x-amz-if-match-last-modified-time` and `x-amz-if-match-size`):
  (a) **PUT:** an object PUT carrying the header answers `501` with S3 code `NotImplemented` and a
  message naming the header. On a key that holds an object, a GET afterwards shows the same bytes,
  ETag, content type and `Last-Modified`; on a key that holds none, a GET still answers
  `404 NoSuchKey`. No chunk directory is added;
  (b) **the condition's outcome does not matter:** the answer is the same for a condition that would
  hold (`if-none-match: *` on an absent key, `if-match` with the current ETag) and one that would not;
  (c) **from the head:** a PUT that declares a `Content-Length` and sends no body byte gets its `501`
  within the test's deadline;
  (d) **every form a client sends:** a signed single-shot PUT, a PUT whose condition header is sent
  outside `SignedHeaders`, and a stock `aws-sdk-s3` `put_object().if_none_match("*")` are all refused;
  (e) **Complete:** a `CompleteMultipartUpload` carrying the header answers the same `501`. The key is
  unchanged and the upload is still usable: ListParts answers `200`, and the same Complete without the
  header then publishes the object. A Complete carrying the header that declares a positive
  `Content-Length` and sends no body byte gets the same `501` within the test's deadline, and the
  upload is usable afterwards in the same way;
  (f) **DELETE:** a DeleteObject carrying the header answers the same `501`, and a GET afterwards still
  returns the object. On a key that holds none the answer is also `501`;
  (g) **controls:** a PUT and a Complete with no condition still answer `200`, and a DELETE with none
  answers `204` and removes the object.
- **Falsifiability:** RED on the plain cargo runner, no special topology. On the base, (a), (b), (d)
  and (e) answer `200` and the object is written, (c) and (e)'s withheld-body case wait for the body
  until the deadline (Complete's read has none of its own, `multipart_complete.rs:234-239`), and (f)
  answers `204` and the object is gone. The test uses only API the base already has (the wire, the
  public SigV4 signer, the SDK), so with production reverted it still compiles and fails on
  assertions. (g) is green before and after.
- **Invariant to restore:** a write whose condition the gateway does not evaluate at its commit is
  refused before anything is stored or removed. It is never carried out with the condition ignored. Sources:
  RFC 9110 §13.1.1 and §13.1.2 (the method must not be performed when the condition is false);
  `AGENTS.md:190`, *Absent or unsupported entries* ("an explicit error … never silent success");
  ADR-0042 R3 (`docs/design/adr/0042-production-metadata-backend-reevaluation.md:117-124`), which
  promises "no silent lost update" and "real If-Match/CAS" to developers.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no `Depends on` or `Conflicts with`. 1281 (custodian) and 1298 (core, custodian)
  share no file with this one, as long as the doc change goes where Scope puts it: 1281 edits
  `06-runtime-view.md`.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** object PUT, `CompleteMultipartUpload` and `DeleteObject` carry out a write whose
  `If-Match`, `If-None-Match` or `If-Unmodified-Since` was ignored; they must refuse it. `DeleteObject`
  also refuses the two conditions S3 defines for it alone, `x-amz-if-match-last-modified-time` and
  `x-amz-if-match-size`. (The issue names only PUT and Complete. The maintainer approved adding
  DeleteObject when asked in the Plan session of 2026-12-24, and #1300, filed right after, records it:
  "A plain PUT, CompleteMultipartUpload and DeleteObject ignore it, and #1294 makes them refuse it with
  `501` too." The two DELETE-only headers are Plan's reading of that approval, reported to the
  maintainer in the same session; #1300 does not name them.) The three common headers, the status
  and the S3 code are the ones CopyObject already uses. Presence alone decides: an empty, repeated,
  malformed or unsigned value is refused too, never parsed. The set of common headers has one
  definition that all four verbs share, and CopyObject's answer does not change. State the rule in the living
  architecture doc in the same PR (`AGENTS.md:169`): a short paragraph in
  `docs/design/architecture/05-building-block-view.md` after the CopyObject one (`:139`), covering all
  four verbs. The refusal is a stopgap, not the design: ADR-0042 R3 commits Wyrd to real `If-Match`,
  and ADR-0047:112-114 has conditional requests build on its ETag model. So the paragraph and the code
  comments say a write condition is **not served yet** and name #1300, never that Wyrd does not support
  them by design. Put `// deferred: #1300` at the shared definition. / out of scope: **honouring** a condition at the commit (`412`), which needs the gateway
  seam, core's PUT commit and core's multipart Complete to take a condition, and is tracked in
  #1300; bulk DeleteObjects, which already refuses its conditions; AbortMultipartUpload's (#1208); `UploadPart` and
  `CreateMultipartUpload`, for which S3 defines none of these headers; `If-Modified-Since`, which RFC
  9110 §13.1.3 tells a server to ignore on a method other than GET and HEAD; GET and HEAD, which
  already evaluate their conditions; `06-runtime-view.md`.
- **Repro instruction:** start the in-process gateway as `crates/server/tests/s3_copy_object.rs:83`
  does. PUT `/wyrd-bucket/k` with body `one`, then PUT it with body `two` and `if-none-match: *`. The
  second answers `200` and a GET returns `two`. Then DELETE it with `if-match: "stale"`: it answers
  `204` and the object is gone.
- **External dependencies:** none
- **Test file:** `crates/server/tests/s3_write_conditions.rs` (NEW, `#![forbid(unsafe_code)]`, the
  patch's only added `*/tests/*.rs`). Do not append to an existing suite: the per-fix gate earns its
  red only from an added test file.
- **Citations expected:** path:line on the target branch for every change. Do may open these peers:
  the refusal to mirror, `crates/gateway-s3/src/copy.rs:104-117`; where a multipart verb is refused
  from its head, before the gates and the body, `crates/gateway-s3/src/multipart.rs:293-301`; the test
  rig to mirror, `crates/server/tests/s3_copy_object.rs:60-330` (signed raw requests, `Served`, the
  chunk-directory count) and its peer case at `:1270`. That rig sets
  `config.multipart_reaper_deployed = true`, which leg (e) needs.
- **Prior-art check (triage cycles):** searched by path (`dispatch.rs`, `multipart.rs`,
  `multipart_complete.rs`, `copy.rs`) and by tracker text, open and closed. No earlier attempt and no
  open PR. #766 / PR #1286 added CopyObject's refusal and left PUT and Complete to this issue. #510
  serves the conditions on GET and HEAD only. #1208 is the same class on Abort, open. #1300 (filed at Plan) tracks
  honouring the conditions with `412`.
- **Disposition hint:** likely-fix

## Notes for Do

- PUT: refuse after the copy branch (`dispatch.rs:316`), which answers its own conditions, and before
  the body stream is taken.
- Complete: refuse before its body is read (`multipart_complete.rs:169`) and before any call on the
  gateway seam (`:176`, `:183`), so the upload is not fenced.
- DELETE: refuse before the gateway's `delete_object` is called.
- `501` is chosen over `412` on purpose. `412` says the condition was judged and failed, and a client
  using `If-None-Match: *` as a lock would read it as "someone else holds it".

## Plan review

Plan-review response: both findings are addressed above. (1) Criterion (e) now has a Complete that
withholds its body, so a refusal placed after the body read fails the test. (2) Scope now cites where
the DeleteObject decision is recorded (#1300) and says which part of it is Plan's own reading.

## STOP discipline

Draft only until Check sign-off. A draft PR may be opened for CI. It must not be marked ready.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T5 Judgment — Repair the fixture's task ownership before accepting its lifecycle discipline — retain the server handle and abort it on drop so cleanup is tied to the fixture (`crates/server/tests/s3_write_conditions.rs:100`, `AGENTS.md:197`).; `crates/server/tests/s3_write_conditions.rs:100`: Retain the spawned server's `JoinHandle` in `Served` and abort it in `Drop`. Discarding the handle detaches the task, so dropping the fixture removes its chunk-store directory while the server remains runnable until the per-test Tokio runtime shuts down, including on assertion failures. This violates the standing abort-on-drop convention. The three entries in the frozen batch-review log describe this same issue, counted here once.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1294/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
