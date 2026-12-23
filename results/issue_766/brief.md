# Brief — issue 766 / s3-copy-object

> The Plan artifact (docs 02 §PLAN). Do reads ONLY this file. Line numbers are `origin/main`
> `00f4f49`.

- **Slug:** s3-copy-object
- **Track:** alpha
- **Defect:** the S3 gateway cannot copy an object. A `PUT /bucket/key` carrying `x-amz-copy-source` is
  refused `501 NotImplemented` (`crates/gateway-s3/src/dispatch.rs:272-279`). S3 has no rename, so
  `aws s3 mv` between keys is a copy then a delete, and it fails; so does `aws s3 cp s3://… s3://…`.
  #504 added the refusal because the header used to be ignored and the destination was overwritten
  with an empty body. The feature itself was never built.
- **Success criterion:** `crates/server/tests/s3_copy_object.rs` passes over the real HTTP path, RED on
  the base by assertion (every copy answers 501 there):
  (a) a copy to another key, and to another bucket, answers 200 with a `<CopyObjectResult>`, and a
  GET of the destination returns the source's bytes, for an empty object, one of several chunks, and
  one published by CompleteMultipartUpload; the source is unchanged;
  (b) `ETag` and `LastModified` in the answer are those a HEAD of the destination then shows, and the
  time is the one the commit stored, also when an overwrite moved it past the prior's (§3; pinned
  below the wire, see Test file);
  (c) with no directive or `COPY` the destination keeps the source's `Content-Type`, even when the
  request carries another; with `REPLACE` it takes the request's; any other directive is
  `400 InvalidArgument`;
  (d) a copy onto itself is `400 InvalidRequest`, however the source is spelled, and succeeds with
  `REPLACE`, bytes unchanged;
  (e) a missing source key is `404 NoSuchKey`; a missing source or destination bucket is
  `404 NoSuchBucket`; a source with `?versionId=` is refused `501`; a malformed source is `400`;
  (f) each of the four `x-amz-copy-source-if-*` headers is honoured, a failed one answering
  `412 PreconditionFailed`, never 304;
  (g) a source over the single-PUT ceiling is `400 EntityTooLarge`;
  (h) **every refusal, and a copy whose source bytes fail partway, leaves the destination's earlier
  content and metadata exactly as they were**, or absent if it was absent. The partial failure
  answers `500 InternalError`, asserted before the destination is checked.
  Recorded in `build-notes.md`, with the commands: real `aws s3 mv` and `aws s3 cp` between two keys
  and two buckets against a running gateway, for an object under 8 MiB.
- **Falsifiability:** RED on the plain cargo runner. The gateway, redb and the fs chunk store run in
  process, as in `s3_copy_object_guard.rs`. That file already pins the 501 this changes.
- **Invariant to restore:** a request that asks for an operation gets that operation or an error, never
  another one under a 200; and a destination key changes only by one atomic publication of complete
  bytes. Source: #504; proposal 0017 `:99` ("Unimplemented is not the same as safe"); ADR-0047 for
  the metadata a publication carries.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** no scheduling field needed: no other brief in this batch edits `gateway-s3`,
  `gateway-core`, `server/src/lib.rs` or `validate`. 1282 also edits `05-building-block-view.md`, near
  `:262`; this one edits it near `:137`.
  **Intake cap override:** the human overrode the cap for this id by name in the Plan session of
  2026-12-22 (690 and 766, the two items left over). Alpha stood at 6 of 6; with 690 the 7th, this
  is the 8th.
- **Surfaces:** data
- **Difficulty:** medium (one verb across the S3 crate, perhaps one seam method, and a wide but
  mechanical ripple through the validator's tests)
- **Do model:** opus
- **Scope:** serve CopyObject by reading the source and writing the destination through the ordinary
  write path, then move its capability-matrix row.

  **§1. The copy rewrites the bytes; it never shares chunks (decided at Plan).** GC and every delete
  path assume one owner per chunk, so two objects naming one chunk would let deleting either destroy
  both. The comment at `dispatch.rs:269-271` still suggests sharing the chunk map: replace it. Going
  through the ordinary PUT path also brings the leases, the size ceiling, the bucket-deletion fence
  and the compare-and-set commit with it, so proposal 0016's staging machinery is not needed: no
  staged state outlives the request.

  **§2. One generation of the source.** Bytes, size, `ETag`, content type and conditionals all come from
  the single resolve that `get_object_streaming` does (`crates/server/src/lib.rs:703`), never from a
  HEAD followed by a read. `serve_get` gives the reason (`object.rs:41-48`). Pin it in the S3 crate's
  unit tests with a gateway double whose `head_object` fails the test.

  **§3. The answer describes what this copy committed.** `put_object_streaming` returns only the ETag.
  The time it stamps (`crates/server/src/lib.rs:687-692`) is only a proposal: on an overwrite the
  commit stores `max(proposed, prior.modified + 1 ms)` (`overwrite_modified`,
  `crates/core/src/metadata/ops.rs:425`, applied at `:611`), and neither `CommitOutcome` nor
  `commit_written` (`lib.rs:393`) hands that back. So the answer must carry the **stored** time: for
  an overwrite, the rule applied to the exact prior record the winning commit required; for a
  create, the proposed time. Returning the proposed time is wrong, and so is reading it back after
  the commit, which could show another writer's object. Do chooses between carrying the time out of
  the commit and deriving it in `commit_written` from the `prior` it passed. If it derives, mind
  that `overwrite_modified` logs a warning for a prior over a day ahead, which must not appear
  twice. The stored rule itself does not change. If the seam grows a method, give it a
  default body, as `delete_objects` has (`gateway-core/src/lib.rs:486`), so the test gateways
  need no edits. Render times with `shown_modified` and `iso8601`, and quote the ETag as PUT does.
  The ETag of a copy is that of a single PUT, so it differs from a multipart source's.

  **§4. Only signed copy headers count.** `sigv4::verify` does not require every `x-amz-*` header to be
  signed, which was harmless while this header only led to a refusal. Once it is served, someone on
  the path could add it to a signed PUT and change what the request does. So a request whose
  `x-amz-copy-source`, `x-amz-copy-source-if-*` or `x-amz-metadata-directive` is not in
  `SignedHeaders` is refused `403 AccessDenied`, as S3 does, with nothing written.
  `s3_copy_object_guard.rs:191` sends exactly that request: keep the test, change its expected answer
  from 501 to 403, and keep its check that the destination survives.

  **§5. The destination is held to the PUT rules**, in the PUT's order: bucket name (`:295`), key length
  (`:301`). The request body must be empty and must match its signature; a non-empty one is refused
  `400 InvalidRequest`, never stored and never silently dropped. An absent `Content-Length` is fine.
  Reading that body waits on the client: put `// deferred: #1191` there, as CreateBucket does
  (`bucket.rs:352-355`).

  **§6. The source header.** `/bucket/key` or `bucket/key`, percent-encoded. Take off a `?versionId=`
  suffix before decoding, decode once, then split on the first `/`. "Onto itself" compares the
  decoded names. An encoded `?` is part of the key. `+` is a literal plus, as in the request path.

  **§7. Conditionals.** Reuse `evaluate_conditionals` (`object.rs:530`) over the source headers. Its
  `NotModified` verdict becomes 412 here. Its precedence rules are the ones S3 documents for copy.

  **§8. The capability matrix.** Move `CopyObject` to `supported, not checked (#735)`
  (`crates/validate/src/matrix.rs:302`), as every newly served verb did; `218dd48`, `07e20ca` and
  `263dbf0` are the precedents. The issue asks for `required`; that needs a check inside the tool
  that performs a copy and reads it back, which is #735's work. Say so in the PR.
  **This was the last `unsupported` row**, so tests that loop over the shipped profile's refusals
  would now loop over nothing and pass. Move them to a test-local profile, and keep one simulated
  smoke run (`smoke/sim.rs`) that probes a test-local unsupported row and sees `unexpected-support`.
  The `smoke_loopback.rs` legs that need the real binary to probe a refused CopyObject cannot survive;
  remove them, as `218dd48` did for DeleteBucket, and fix the `probed >= 1` assertion (`:1849`).
  Files: `src/smoke/sim.rs`, `tests/capability_matrix.rs`, `tests/capability_matrix_required.rs`,
  `tests/smoke_loopback.rs`, `tests/s3_client_smoke_verbs.rs`.

  **§9. Docs, same PR.** `docs/design/architecture/05-building-block-view.md`: a short CopyObject
  paragraph beside the S3 gateway text (`:137`), stating the rewrite, the ceiling and the 8 MiB limit
  below. Proposal 0017 `:215`, `:231`, `:236`: CopyObject is served, `mv` is no longer blocked.
- **Out of scope:** UploadPartCopy, owned by #1284 and still refused 501 (`crates/gateway-s3/src/multipart.rs:288-299`; leave
  it and its tests alone). **Consequence to state in the PR, naming #1284:** aws-cli copies an object of 8 MiB or
  more with UploadPartCopy, so `mv` and s3-to-s3 `cp` still fail there until it exists, or until the
  user raises aws-cli's `multipart_threshold` (which then works up to the ceiling, 158 MiB at the
  default chunk size). The source is not lost: `mv` deletes it only after the copy succeeds.
  Also out: copying past the ceiling (S3 allows 5 GB); headers the ordinary PUT ignores today
  (`x-amz-meta-*`, tagging, ACL, storage class), ignored the same way here; destination `If-Match` /
  `If-None-Match`, which PUT does not read either; a keep-alive for a long copy (the ceiling bounds
  it); the `mv` workflow in the validator.
- **Repro instruction:** start the gateway in process, create a bucket, PUT `/b/src`, then send a signed
  `PUT /b/dst` with `x-amz-copy-source: /b/src` and an empty body. It answers 501.
- **External dependencies:** `aws cli (S3 gateway round-trip)` for the recorded runs only; the binding test
  needs nothing beyond the base toolchain.
- **Test file:** `crates/server/tests/s3_copy_object.rs` (NEW, `#![forbid(unsafe_code)]`). It must compile
  on the base, so it drives HTTP only and names nothing this fix adds (C4-verify's red leg reverts
  production and keeps only added `*/tests/*.rs` files). Sign extra headers with
  `sigv4::sign_with_payload_hash_and_headers` (`sigv4.rs:691`), or use the `aws_sdk_s3` client as
  `s3_http_wire.rs` does.
  *Partial failure in (h).* Chunks are RS(6,3) by default, so losing up to three of a chunk's nine
  fragments is repaired on the fly and the copy would succeed. Make one **later** chunk of the
  source unreadable and keep the earlier ones: PUT the destination first, then a source of several
  chunks, and remove the whole directory of the source's last chunk. The fs store keeps one
  directory per chunk (`<32-hex chunk id>/`, `crates/chunkstore-fs/src/lib.rs:597`), and one gateway
  mints ids in rising order, so it is the last name, sorted, among those the source PUT added. Show
  the fixture works: a plain GET of the source delivers its first chunk and then ends short.
  *The stored time in (b)* cannot be pinned over HTTP: a stored time in the future is shown as the
  current time (`shown_modified`, `crates/gateway-s3/src/dates.rs:94`), in whole seconds. Pin it in the
  unit tests of `crates/server/src/lib.rs` (`mod tests`, `:1477`), where naming new symbols is fine:
  seed a prior stamped an hour ahead, run the copy's write over it, and require the returned time to
  equal both `prior + 1` and the stored record's `modified`. Add a create, where it is the stored time
  too. Peer for the seeding: `crates/server/tests/last_modified_monotonic.rs` (`seed_file`, `gateway_over`).
- **Citations expected:** path:line on the target branch for every change. Peers: the PUT arm
  (`dispatch.rs:258-412`) for checks and error mapping; `serve_get` (`object.rs:26`) for conditionals on
  the resolved generation; `bucket::create_bucket` with `read_intact_body` (`multipart.rs:544`) for a
  small signed body; `put_object_streaming` (`crates/server/src/lib.rs:639`) for the write.
- **Prior-art check (triage cycles):** #504 (merged) added the refusal; #513 lists copy under "reject
  now, implement after". No open or closed PR implements it. UploadPartCopy is
  tracked by #1284, filed from this Plan session, and depends on this one.
- **Disposition hint:** likely-fix

Plan-review response: both findings hold on `00f4f49` and are addressed above.
1. *Fault injection.* Removing one fragment is repaired by RS(6,3). The fixture now removes every
   fragment of the source's last chunk, proves the source reads partway, and requires the copy's 500
   (the base's 501 does not satisfy it).
2. *Timestamp.* §3 now requires the time the commit stored, not the proposed one, with no read after
   the commit; a unit test forces the adjustment, since the wire cannot show it.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: The design is right: keep the rewrite through the ordinary PUT, the single source resolve, the stored-time handling and the signed-header rule. Fix only the list below. 1. Date conditions that cannot be checked must refuse the copy (human decision). At `crates/gateway-s3/src/copy.rs:138`, `evaluate_conditionals` ignores an unparsable date, so a guarded copy answers 200 and overwrites the destination. Confirmed over the wire: `x-amz-copy-source-if-unmodified-since: 1994-11-06T08:49:37Z` gives 200, while the same instant as an IMF-fixdate gives 412. - Either date header present but not parsed by `parse_http_date`, or not readable as text: `400 InvalidArgument`. - A source with no stored `modified` and a date condition that would be consulted: `412 PreconditionFailed`. The existing precedence stays: a matching ETag condition still outranks the date beside it. - Nothing is written in either case. GET and HEAD keep ignoring unparsable dates, so do this in the copy path, not in the shared evaluator. 2. Test that over the wire (`crates/server/tests/s3_copy_object.rs:756`): malformed dates for both headers, and a date whose whitespace is changed after signing (doubled space, tab). Each asserts the refusal and an unchanged destination. Cover the source without a stored time in the unit tests. 3. `a_copy_outlives_its_source` (`s3_copy_object.rs:572`): counting directories does not prove independence. After the DELETE, remove the source's chunk directories from disk (or run real reclamation), then read the copy back whole. 4. `dechunk` (`s3_copy_object.rs:441`): check the CRLF after every data chunk and the final CRLF after the zero chunk before calling a response whole. Pin both negative cases. 5. Add a unit test for `shown_modified` at `copy.rs:134`: a source stamped in the future, with an `if-modified-since` between now and that stamp, answers 412. It must go red if the raw `read.modified` is used. 6. `copy_result` (`copy.rs:344`): leave out an ETag that cannot appear in XML 1.0 (U+FFFE, U+FFFF), reusing `xml10_text` in `crates/gateway-s3/src/multipart.rs`. Cover it with a gateway double. Out of scope for this round, left to follow-up issues: destination `If-Match` / `If-None-Match`, server-side-encryption headers, and seeded DST of the gateway's copy path (the copy adds no commit path of its own). Do not widen the patch for them. The C4-verify and C4-diff-cov failures are a fault in the gate script, not in the patch.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  The design is right: keep the rewrite through the ordinary PUT, the single source resolve, the stored-time handling and the signed-header rule. Fix only the list below.

  1. Date conditions that cannot be checked must refuse the copy (human decision). At `crates/gateway-s3/src/copy.rs:138`, `evaluate_conditionals` ignores an unparsable date, so a guarded copy answers 200 and overwrites the destination. Confirmed over the wire: `x-amz-copy-source-if-unmodified-since: 1994-11-06T08:49:37Z` gives 200, while the same instant as an IMF-fixdate gives 412.
     - Either date header present but not parsed by `parse_http_date`, or not readable as text: `400 InvalidArgument`.
     - A source with no stored `modified` and a date condition that would be consulted: `412 PreconditionFailed`. The existing precedence stays: a matching ETag condition still outranks the date beside it.
     - Nothing is written in either case. GET and HEAD keep ignoring unparsable dates, so do this in the copy path, not in the shared evaluator.
  2. Test that over the wire (`crates/server/tests/s3_copy_object.rs:756`): malformed dates for both headers, and a date whose whitespace is changed after signing (doubled space, tab). Each asserts the refusal and an unchanged destination. Cover the source without a stored time in the unit tests.
  3. `a_copy_outlives_its_source` (`s3_copy_object.rs:572`): counting directories does not prove independence. After the DELETE, remove the source's chunk directories from disk (or run real reclamation), then read the copy back whole.
  4. `dechunk` (`s3_copy_object.rs:441`): check the CRLF after every data chunk and the final CRLF after the zero chunk before calling a response whole. Pin both negative cases.
  5. Add a unit test for `shown_modified` at `copy.rs:134`: a source stamped in the future, with an `if-modified-since` between now and that stamp, answers 412. It must go red if the raw `read.modified` is used.
  6. `copy_result` (`copy.rs:344`): leave out an ETag that cannot appear in XML 1.0 (U+FFFE, U+FFFF), reusing `xml10_text` in `crates/gateway-s3/src/multipart.rs`. Cover it with a gateway double.

  Out of scope for this round, left to follow-up issues: destination `If-Match` / `If-None-Match`, server-side-encryption headers, and seeded DST of the gateway's copy path (the copy adds no commit path of its own). Do not widen the patch for them. The C4-verify and C4-diff-cov failures are a fault in the gate script, not in the patch.
- Failing gate: C4 per-fix red->green: this patch's test red pre-fix, green post-fix (advisory) —                build, or it ran and failed).
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_766/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
