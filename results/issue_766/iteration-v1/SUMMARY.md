# Result — issue 766 / s3-copy-object

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: the S3 gateway cannot copy an object. A `PUT /bucket/key` carrying `x-amz-copy-source` is
  refused `501 NotImplemented` (`crates/gateway-s3/src/dispatch.rs:272-279`). S3 has no rename, so
  `aws s3 mv` between keys is a copy then a delete, and it fails; so does `aws s3 cp s3://… s3://…`.
  #504 added the refusal because the header used to be ignored and the destination was overwritten
  with an empty body. The feature itself was never built.
- Success criterion: `crates/server/tests/s3_copy_object.rs` passes over the real HTTP path, RED on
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: serve CopyObject by reading the source and writing the destination through the ordinary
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: fail —                build, or it ran and failed).
- C4 diff coverage: changed lines executed by the patch's tests: unverifiable — the -p wyrd-gateway-s3 --test copy target executed 0 tests, so diff coverage was not measured
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_766/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.51s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #766: implement S3 CopyObject so small-object `aws s3 cp` and `mv` work, with complete-byte publication and unchanged destinations on refusal.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract is falsifiable and explicitly bounds compatibility, failure preservation and exclusions; `brief.md:13`, `brief.md:119`. |
| C2 Reproduction (red pre-fix) | PASS | The exact brief base compiled with the new HTTP test and all 13 cases failed on the existing 501 response, not a build/environment error; `reviewer-red.log:263`, `reviewer-red.log:281`, `reviewer-red.log:389`. |
| C3 Change | PASS | The change stays within the planned copy, publication-time, validator and documentation scope; the new operation uses the granted object seam and preserves UploadPartCopy's refusal; `patch.diff:86`, `patch.diff:577`, `patch.diff:626`, `patch.diff:4182`. |
| C4 Verification (red→green) | PASS | Independent replay establishes 13 red→green cases plus two passing guard tests; the frozen wrapper failure selected a nonexistent test target and does not establish a patch defect; coverage remains unmeasured; `reviewer-green.log:28`, `reviewer-green.log:36`, `gate-logs/C4-verify.log:10`, `gate-logs/C4-diff-cov.log:13`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Add seeded copy/retirement/publication interleavings and prove destination ownership after source reclamation—the current sequential fixture cannot establish the safety property that motivated rewriting chunks; `AGENTS.md:203`, `patch.diff:2111`, `patch.diff:2122`. |
| T1 Structure | PASS | The protocol/backend boundary remains narrow, and publication metadata comes from the winning commit's inputs without a racy read-back; `patch.diff:86`, `patch.diff:1266`, `reviewer-stored-time.log:8`. |
| T2 Shape | FAIL | CopyObject must omit publication ETags that cannot appear in XML; HTTP-valid U+FFFE/U+FFFF currently produce an unreadable success document through an alternate gateway implementation; `patch.diff:473`, `crates/gateway-s3/src/object.rs:672`, `reviewer-helper-probe.log:6`. |
| T3 Runtime | PASS | Executed wire tests cover multichunk/multipart sources, conditionals, ceilings and partial source failure without destination replacement; real CLI copies and moves also preserve expected bytes; `reviewer-green.log:14`, `reviewer-green.log:24`, `reviewer-aws.log:49`. |
| T4 Contribution | FAIL | Four distinct in-scope concerns from the completed batch review remain unresolved; prior art was checked by all affected paths, while contribution-document auditing is correctly deferred until publish; `gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.log:1`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the HTTP test's completeness oracle—accepting a missing terminal CRLF or an invalid data-chunk terminator can certify a malformed response as whole; `patch.diff:1990`, `patch.diff:1998`, `reviewer-helper-probe.log:4`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented compatibility limits for the intended workflows—real CLI cp/mv passed below 8 MiB, but default multipart copies remain outside this fix (#1284), the single-PUT ceiling remains, and validator copy coverage is deferred to #735; `brief.md:103`, `brief.md:119`, `reviewer-aws.log:49`. |

The functional fix independently passes red→green, but four grounded concerns still need resolution. The principal gaps concern proof of copy safety and the test oracle; the XML issue affects alternate gateway implementations, not the current server's hex-digest publication path. This report is advisory and does not change the frozen gate results.

**Grounding and replay.** `$PDCA_TARGET` is `/home/eddie/wyrd/wyrd.pdca-wt`, a clean shared worktree at `6f1e868`, not the described self-contained disposable patched tree. Its server source predates the patch preimage, so applying this bundle there fails at `crates/server/src/lib.rs`. That is a target-state caveat, not a C4 failure. The exact brief base, `00f4f49c1c493c35dbd97f4e799259c616246c55`, exists in that target's Git database. I archived that commit into `pdca-reviewer-766-replay/` inside this review directory, ran the base with only the added wire test, then applied the remaining patch and reran. All 23 resulting file hashes match the patch's postimages. The supplied target was never modified. Changed-source citations therefore use `patch.diff`; unchanged-source and rubric citations were checked at `$PDCA_TARGET`. See `reviewer-evidence.log:1`.

**Concerns requiring builder action.**

1. **Seeded coverage does not exercise the new copy lifecycle.** The patch adds no Tier-0 test of CopyObject racing source overwrite/delete/reclamation or destination publication. Searching the target's `crates/dst` for the copy operation and its new seam found none. The new server timestamp test exercises a deliberately overtaking writer, which is valuable, but does not schedule those copy interleavings. The changed validator simulation tests the client-side refusal lifecycle, not gateway publication. Add seeded coverage that asserts a coherent source generation or a closed failure, and preservation of the destination on failed publication. Grounding: `AGENTS.md:203`, `patch.diff:264`, `patch.diff:1466`, `patch.diff:2941`.
2. **The ownership test does not prove survival after reclamation.** `a_copy_outlives_its_source` counts three new chunk directories, deletes the source name, and immediately reads the destination. It neither inspects which chunk IDs the destination actually references nor runs reclamation. A copy that allocated unused chunks but published source references could satisfy that count and the immediate read. Assert disjoint committed references and survival after source fragments are actually reclaimed. This is a test gap, not evidence that the current implementation shares chunks. Grounding: `patch.diff:2122`, `patch.diff:2128`; the target documents deferred retirement at `crates/server/src/lib.rs:907`.
3. **The new response decoder falsely reports complete framing.** Its zero-size branch returns success before requiring the terminal CRLF, and the data branch skips two bytes without checking them. Executing the exact extracted helper confirmed `whole=true` for both a truncated final terminator and a malformed data terminator. Validate framing completely, preferably through an existing strict decoder, and pin both negative cases. Grounding: `patch.diff:1979`, `patch.diff:1990`, `patch.diff:1998`, `reviewer-helper-probe.log:3`.
4. **HTTP ETag validity is insufficient for XML validity.** The new result renderer checks only `etag_header` before XML escaping. Both U+FFFE and U+FFFF pass that HTTP check and survive `xml_escape`; a real XML parser rejected each resulting document. Apply an XML-character check before emitting this optional field. The scope is an alternate `ObjectGateway` returning an opaque ETag through the new/default publication seam: the concrete server generates hex digests and does not produce these values. Grounding: `patch.diff:473`, `crates/gateway-s3/src/object.rs:631`, `crates/gateway-s3/src/error.rs:23`, `reviewer-helper-probe.log:6`.

**Verification evidence.** The replay used Rust 1.96.0, the locked dependencies, real redb/filesystem storage and real loopback HTTP. It used no compiler or service shim. Commands ran with build and temporary directories confined to this leaf.

- Base: `cargo test --offline --locked -p wyrd-server --test s3_copy_object` — compiled, then 13 failures on 501; `reviewer-red.log:263`.
- Patched: the same command plus `--test s3_copy_object_guard` — 13 + 2 passed; `reviewer-green.log:28`.
- Copy unit tests: `cargo test --offline --locked -p wyrd-gateway-s3 --lib tests::copy::` — 7 passed; `reviewer-gateway-copy.log:36`.
- Publication timestamp and overwrite-rule tests — 1 + 5 passed, including the future prior and overtaking writer; `reviewer-stored-time.log:10`, `reviewer-overwrite-rule.log:94`.
- Validator: `capability_matrix`, `capability_matrix_required`, `s3_client_smoke_verbs`, `smoke_loopback` — 30 + 43 + 58 + 45 passed; the separate `smoke::sim::` run passed 9 tests; `reviewer-validator.log:77`, `reviewer-validator.log:241`, `reviewer-validator-sim.log:18`.
- `cargo fmt --all -- --check` and the documentation linter passed; `reviewer-format.log:4`, `reviewer-docs.log:5`.
- AWS CLI 2.31.35 copied and moved a 2,097,169-byte object within and across two buckets against the patched binary. Downloaded originals and destinations were byte-identical; both moved-from keys answered 404. Exact commands and outcomes are recorded at `reviewer-aws.log:3`. This satisfies the brief's external CLI dependency for these runs; it does not claim GC or distributed-topology coverage.

**Frozen gates and batch-review disposition.**

- **C4-ci / host-tikv — PASS from captured evidence.** The full CI log records formatting, Clippy, workspace tests, dependency checks, conformance, statics and DST, ending with all checks passed (`gate-logs/C4-ci.log:6048`). The TiKV log records the requested feature builds finishing (`gate-logs/host-tikv.log:213`). These full suites were not independently repeated; the targeted runs above were.
- **C4-verify — wrapper configuration fault, independently superseded for the red→green claim.** `--test copy` names no integration target: the file is a co-located unit module under `src/tests/`. The captured failure is target selection, not compilation of this patch (`gate-logs/C4-verify.log:10`).
- **C4-diff-cov — unmeasured.** The same wrong target prevented measurement; the log supports no coverage percentage (`gate-logs/C4-diff-cov.log:13`). Correct discovery of co-located unit tests before rerunning this wrapper. The successful direct tests do not supply a substitute coverage number.
- **C5-mutants — pending the settled round.** The input schedules this scan for that round; no mutation result is claimed here.
- **T4-batch-review — four distinct concerns retained.** Its ten entries include three reports of missing DST coverage and two reports of the decoder gap. These are deduplicated above. Both destination-precondition reports are declined under #766's explicit exclusion (`brief.md:125`). The destination-encryption-header report is declined for this #766 patch under the planned ordinary-PUT header-policy scope (`brief.md:124`); broader encryption support is not established by this review. The body-read deadline already carries `deferred: #1191` (`patch.diff:256`), so it is settled rather than re-raised. No DCO finding was made.
- **T4-contribution — N/A for Check.** Its artifacts are absent by design and the substantive audit reruns at publish; `gate-logs/T4-contribution.log:10`. No human clearance is requested for this deferred row.

**Prior art is checked by path.** `reviewer-prior-art.log` records merged history for all 23 affected paths and a full-history search for CopyObject changes. GitHub returned 28 closed/unmerged PRs; all 28 changed-file lists were intersected with these paths. Only [PR #647](https://github.com/getwyrd/wyrd/pull/647) overlaps, in the server file, and its subject is segmented chunk maps, not CopyObject. The closed CopyObject search returned seven merged PRs: [#597](https://github.com/getwyrd/wyrd/pull/597) is the #504 refusal predecessor; the others concern bucket operations or validator work. No competing implementation or rejected CopyObject design was found. This supports, rather than merely repeats, `brief.md:154`.

**Human decision remaining.** Approve fitness for the intended small-object copy/move workflows with the stated ceiling, #1284 multipart-copy exclusion and #735 validator limitation. The CLI workflow was exercised successfully; this is a product-scope sign-off, not a request to investigate whether the workflow runs. No load-time capability probe was introduced, so the C5 symptom-guard trigger does not apply. No `INTEGRATION.md` was supplied or found in the target; no additional human-only checklist has been inferred.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 766 / s3-copy-object

Line numbers are the patched tree: `patch.diff` applied to `00f4f49` in a scratch clone.
`$PDCA_TARGET` itself is at `6f1e868`, without the patch. Everything below was run there unless
it says "by reading".

**Result: one refutation holds (the first bullet).** The red→green evidence holds, although its
gate is red.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/copy.rs:138`: **a date precondition the gateway
  cannot parse is dropped, and the copy overwrites the destination under a `200`.**
  `evaluate_conditionals` (`crates/gateway-s3/src/object.rs:546`, dates at `:561` and `:576`) ignores
  an unparsable date. That is right for a GET, but here it turns a guarded overwrite into an
  unguarded one. It breaks criterion (f), the brief's invariant ("that operation or an error, never
  another one under a 200") and the module's own claim at `copy.rs:17` ("served or refused, never
  ignored"). Two cases, each run over the wire with a destination holding `EARLIER`:
  1. *Signed, malformed.* `x-amz-copy-source-if-unmodified-since: Sun, 06 Nov 1994 08:49:37 GMT`
     answers `412`. The same instant as `1994-11-06T08:49:37Z`, `Sun, 6 Nov 1994 08:49:37 GMT`,
     `… +0000`, `… UTC` or `784111777` answers `200`, and the destination becomes the source's bytes.
     `x-amz-copy-source-if-modified-since: 2100-12-31T23:59:59Z` does the same.
  2. *Tampered on the path, signature still valid.* The client signs `Sun, 06 Nov 1994 08:49:37 GMT`,
     and someone on the path doubles the space after the comma, or makes it a tab. SigV4 folding
     (`sigv4.rs:220`) keeps the signature valid, the date no longer parses, and the `412` becomes a
     `200` with the destination overwritten. Both date headers are affected. This is the attack §4
     exists to stop. The patch closes this same folding hole for the source name
     (`copy.rs:199-201`, `:219`) but not for the conditions.

  Suggested fix: in `copy_object`, refuse with `400 InvalidArgument` when either date header is
  present and `parse_http_date` returns `None`. That closes both cases and leaves GET and HEAD alone.
  By reading only: a source with no stored `modified` skips its date conditions in the same way, so
  decide that case too.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_copy_object.rs:756`: **the conditions test cannot see
  the defect above.** Every date it sends is a well-formed IMF-fixdate, and the unit test at
  `crates/gateway-s3/src/tests/copy.rs` (`a_failed_condition_is_412_from_the_resolve_and_writes_nothing`)
  does the same. Add a malformed date and a date whose whitespace is changed after signing, each
  asserting a refusal and an unchanged destination.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/copy.rs:134`: **a stated rule has no test.** The comment
  says the conditionals judge the time a HEAD of the source would show. Replacing
  `shown_modified(read.modified, now_secs)` with the raw `read.modified` leaves all 8 `copy` unit
  tests and all 13 wire tests green. A unit case with a source stamped in the future and an
  `if-modified-since` between now and that stamp separates the two (`412` as written, a copy if raw).

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/tests/copy.rs:1`: **C4-verify's `fail` is a gate fault,
  so sign-off rests on a hand run.** The gate treats any added `*/tests/*.rs` file as an integration
  target. It ran `-p wyrd-gateway-s3 --test copy` for what is a `src/tests/` unit-test module, and
  cargo found no such target, so neither leg was tested. C4-diff-cov is `unverifiable` for the same
  reason, so the diff's coverage is unmeasured. Rebuilding will not clear either row while the file
  has that path. My run of the binding test: **base 0 of 13 pass, all failing by assertion on the old
  `501`; patched 13 of 13 pass**. Decide whether to accept that or fix the gate first.

- NEEDS-HUMAN [human] — `crates/gateway-s3/src/copy.rs:149`: **does the rubric's "seeded Tier-0 DST
  coverage" rule apply to this verb?** T4 raises it three times as blocking, and the brief does not ask
  for it. The copy adds no commit shape: it joins the existing streaming GET and streaming PUT.
  Neither of those is driven from `crates/dst` today, so the gap is older than this diff. Either
  record it as deferred to an issue or widen the scope; iterating on this patch will not settle it.

## T4 findings I would not send back

- Destination `If-Match` / `If-None-Match` (`copy.rs:160`): the brief rules these out, and an ordinary
  PUT ignores them too (`PUT` with `If-None-Match: *` over an existing key answered `200` in my run).
- Destination encryption headers (`copy.rs:180`): the ordinary PUT ignores these as well (no code
  in `gateway-s3` reads them), and the brief treats headers PUT ignores the same way here, though its
  list does not name encryption.
- ETags holding U+FFFE or U+FFFF (`copy.rs:344`): not reachable in production. The only production
  implementation answers a hex SHA-256 (`crates/server/src/lib.rs:719`).
- Distinct chunks (`s3_copy_object.rs:572`): a copy that shared the source's chunks would add no chunk
  directories, and the test requires three, so it would fail.
- The response parser accepting `0\r\n` without the final CRLF (`s3_copy_object.rs:440`) is real, but
  it is a test-helper nit.

## Attempted and could not refute

- **§3, the stored time.** Answering the proposed time instead makes
  `a_published_object_answers_the_time_its_own_commit_stored` fail, so that test has teeth.
- **Re-chunking.** A multipart source whose parts do not align with the chunk size copies
  byte-identical, and `stream_write_data` re-buffers pieces of any size (by reading).
- **Signature coverage.** By reading, a non-ASCII signed value is refused in `verify`, and a repeated
  or unlisted copy header is refused `403`. Only the whitespace folding above gets through.
- **Real aws-cli 2.31.35** against the in-process gateway. `s3 cp` and `s3 mv` worked within a bucket
  and between two, including keys with a space, `+`, `?` and `é`, and so did a copy onto itself with
  `REPLACE`. A 9 MiB `mv` failed on `GetObjectTagging` with the source still in place, as the docs say.
  I could not check the brief's required record of such runs, because `build-notes.md` is withheld.

<!-- pdca:leaf-complete -->

### Advisory — code-review

Source-grounding limitation: `$PDCA_TARGET` is at `6f1e868`, still contains the old CopyObject refusal (`crates/gateway-s3/src/dispatch.rs:272`), and lacks the added copy implementation and tests. The findings below concern additions in `patch.diff`; their citations identify supporting code verified in the target, not invented line numbers for the missing files.

- NEEDS-HUMAN [impl] — **Validate the new XML ETag with the existing XML helper.** In the added `copy.rs::copy_result`, `etag_header` followed by `xml_escape` admits U+FFFE/U+FFFF: the HTTP validator permits their UTF-8 bytes (`crates/gateway-s3/src/object.rs:673`), and escaping leaves these characters unchanged (`crates/gateway-s3/src/error.rs:33`). An alternate `ObjectGateway` returning such an opaque ETag therefore produces an unparsable success document after publication. The production digest writer emits only hex, so this is a seam edge case. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and omit an unrenderable ETag; cover that response with a gateway double.

- NEEDS-HUMAN [impl] — **The added wire-test decoder can certify an incomplete response.** `s3_copy_object.rs::dechunk` repeats the early zero-chunk exit and unchecked data terminator seen at `crates/server/tests/s3_copy_object_guard.rs:178`, but now returns `whole = true`. It accepts a terminal size line without the final blank line and skips two bytes after each data chunk without checking CRLF. Thus `Served::send` can pass its whole-response assertion on malformed or truncated framing. Validate both terminators before marking the response whole, or use an HTTP body decoder. This finding concerns the newly added completeness check, not the existing guard helper.

- NEEDS-HUMAN [impl] — **The new ownership test does not establish survival after reclamation.** `s3_copy_object.rs::a_copy_outlives_its_source` counts three new directories, deletes the source, then immediately reads the destination. DELETE only records retirement; reclamation requires the custodian and grace period (`crates/server/src/lib.rs:904`). Creating unused chunks while accidentally publishing source chunk references would still pass both assertions. Assert that the committed source and destination chunk IDs are disjoint, or reclaim the source's chunks before checking the destination bytes.

Frozen evidence: `C4-ci.log` records all 13 new wire tests passing, along with the copy unit tests. Verification and diff coverage failed to select the co-located unit module because they requested the nonexistent integration target `--test copy`; those logs do not establish failing test assertions. No tests were rerun against the mismatched target.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk chunk data, metadata/namespace, commit point, write leases and external credentials; boundaries: Internet → S3 gateway (L1), gateway → storage/metadata, and custodian GC.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/dispatch.rs:272` (the CopyObject refusal replaced by this diff), `crates/server/src/lib.rs:904`: **Missing copy/GC abuse-case coverage.** The added `a_copy_outlives_its_source` counts new chunk directories, deletes the source, then reads the destination without running GC. DELETE only records retirement for later reclamation, so this does not prove that the committed destination owns independent chunks or survives source reclamation. The new copy tests also lack seeded source-retirement/destination-publication interleavings; the validator's simulation exercises refusal handling, not the storage copy lifecycle. Add a seeded regression that checks disjoint committed chunk references, actually reclaims the source after the grace window, and verifies that the copy remains readable. Exercise concurrent source retirement and destination publication with faults, asserting a complete generation or an error without partial publication. Threat model: **§14.5 Premature GC of a still-referenced fragment; §14.5 Torn write / half-commit observable; §14.6–§14.7 abuse-case tests** (ADR-0011, ADR-0015, ADR-0009).

No additional diff-scoped security findings. The patch preserves the existing bounded streaming, name/bucket fencing and atomic commit paths, and adds signed-copy-header enforcement. No dependencies, build scripts, CI actions or unsafe code are introduced.

Read-only review of the patch, target guidance/source and frozen gate evidence; no builds or tests run. The recorded CI run passed the copy tests. The separate red/green and coverage commands did not execute their intended tests because they selected a nonexistent integration-test target named `copy`. Citations above use the source present at `$PDCA_TARGET`, where the new copy files do not yet exist.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 7 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red with 10 unchecked blocking findings. | — | T4-batch-review |
| IMPL | P1 | An unparsable x-amz-copy-source-if-\(un\)modified-since date is silently ignored, so a guarded copy overwrites the destination under a 200, including when an on-path party re-spaces a signed date. | crates/gateway-s3/src/copy.rs:138 | advisory-adversary |
| IMPL | P2 | The conditions tests send only well-formed IMF-fixdates, so neither the wire test nor the unit test can detect the dropped-precondition defect. | crates/server/tests/s3\_copy\_object.rs:756 | advisory-adversary |
| IMPL | P2 | The rule that copy conditionals judge the shown \(HEAD-visible\) modified time has no test: replacing shown\_modified with the raw stamp leaves every copy unit and wire test green. | crates/gateway-s3/src/copy.rs:134 | advisory-adversary |
| IMPL | P2 | The ownership test only counts new chunk directories and reads the destination right after DELETE, so it proves neither disjoint committed chunk references nor survival after the source is actually reclaimed. | crates/server/tests/s3\_copy\_object.rs:572 | check-review \(C5, concern 2\); T4-batch-review; advisory-code-review; advisory-security-review |
| IMPL | P2 | The new test helper dechunk marks a chunked response whole when the terminal CRLF is missing, and it skips data-chunk terminators without checking them. | crates/server/tests/s3\_copy\_object.rs:441 | check-review \(T5, concern 3\); T4-batch-review \(2 passes\); advisory-code-review |
| IMPL | P2 | copy\_result checks the ETag only with etag\_header before xml\_escape, so an ETag containing U+FFFE or U+FFFF yields an unparsable CopyObjectResult; it should use xml10\_text and omit an unrenderable ETag. | crates/gateway-s3/src/copy.rs:344 | check-review \(T2 FAIL, concern 4\); T4-batch-review; advisory-code-review |
| HUMAN | P2 | Neither the brief nor the patch provides seeded Tier-0 DST coverage of copy racing source overwrite, delete or reclamation and destination publication, which T4 \(3 passes\), C5 and the security review all flag as rubric-required. | crates/gateway-s3/src/copy.rs:149 | check-review \(C5, concern 1\); T4-batch-review \(3 passes\); advisory-security-review; advisory-adversary |
| HUMAN | P2 | C4-verify failed and C4-diff-cov is unverifiable because the wrapper ran the nonexistent integration target \`--test copy\` for the unit module src/tests/copy.rs, so red→green rests on the reviewers' hand runs \(base 0/13, patched 13/13\) and diff coverage is unmeasured. | crates/gateway-s3/src/tests/copy.rs:1 | C4-verify; C4-diff-cov; advisory-adversary |
| HUMAN | P2 | Size backstop: the patch touches 15 production files and 8 test files, at the 15-file threshold, and the engine recommends iterate-plan with a split. | — | size backstop |
| IMPL | P3 | Destination If-Match / If-None-Match headers on a copy are silently ignored, so If-None-Match: \* can overwrite an existing object. | crates/gateway-s3/src/copy.rs:160 | T4-batch-review \(2 passes\) |
| IMPL | P3 | Destination encryption headers such as x-amz-server-side-encryption: aws:kms are silently ignored on a copy. | crates/gateway-s3/src/copy.rs:180 | T4-batch-review |

Proposed follow-up issues (IMPL P3):

* S3 PUT/CopyObject: honour or refuse destination If-Match / If-None-Match
* S3 gateway: refuse unsupported server-side-encryption headers on PUT and CopyObject instead of ignoring them

Notes: The binding wire test is independently red→green \(13/13\), and real aws-cli cp/mv runs passed below 8 MiB. The adversary's refutation still stands: malformed or on-path re-spaced copy-source date conditions are dropped, which breaks criterion \(f\) and the invariant. That is why criterion\_met is false. Two \[human\] items in §6 were left out on purpose. The RS\(6,3\) fault-injection fixture and the overwrite timestamp derivation are the earlier plan-review findings, which the current brief already addresses \(whole-chunk-directory removal; the stored time pinned by a unit test\). The build notes and reviewers confirm both are implemented and tested. The build notes raise items the human should see: - aws s3 mv at 8 MiB and above first fails on GetObjectTagging \(501\), not only on UploadPartCopy, and no issue tracks it. #1284 needs widening or a sibling issue, and the PR's stated consequence needs that addition. - The builder made these choices the brief does not spell out: - A lone unsigned x-amz-metadata-directive on an ordinary PUT is now 403. - Duplicated copy headers are 403. - Other x-amz-copy-source-\* headers are 501. - The validator sim sweep doubled from about 7.5 s to 15 s. The T4 gate stays red until the destination-precondition, encryption and DST findings are recorded-rejected, so the DST scope decision gates it.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Add seeded copy/retirement/publication interleavings and prove destination ownership after source reclamation—the current sequential fixture cannot establish the safety property that motivated rewriting chunks; `AGENTS.md:203`, `patch.diff:2111`, `patch.diff:2122`.
- [ ] T5 Judgment — Repair the HTTP test's completeness oracle—accepting a missing terminal CRLF or an invalid data-chunk terminator can certify a malformed response as whole; `patch.diff:1990`, `patch.diff:1998`, `reviewer-helper-probe.log:4`.
- [ ] Validation — fitness-to-purpose — Accept the documented compatibility limits for the intended workflows—real CLI cp/mv passed below 8 MiB, but default multipart copies remain outside this fix (#1284), the single-PUT ceiling remains, and validator copy coverage is deferred to #735; `brief.md:103`, `brief.md:119`, `reviewer-aws.log:49`.
- [ ] `crates/gateway-s3/src/copy.rs:138`: **a date precondition the gateway cannot parse is dropped, and the copy overwrites the destination under a `200`.** `evaluate_conditionals` (`crates/gateway-s3/src/object.rs:546`, dates at `:561` and `:576`) ignores an unparsable date. That is right for a GET, but here it turns a guarded overwrite into an unguarded one. It breaks criterion (f), the brief's invariant ("that operation or an error, never another one under a 200") and the module's own claim at `copy.rs:17` ("served or refused, never ignored"). Two cases, each run over the wire with a destination holding `EARLIER`:
- [ ] `crates/server/tests/s3_copy_object.rs:756`: **the conditions test cannot see the defect above.** Every date it sends is a well-formed IMF-fixdate, and the unit test at `crates/gateway-s3/src/tests/copy.rs` (`a_failed_condition_is_412_from_the_resolve_and_writes_nothing`) does the same. Add a malformed date and a date whose whitespace is changed after signing, each asserting a refusal and an unchanged destination.
- [ ] `crates/gateway-s3/src/copy.rs:134`: **a stated rule has no test.** The comment says the conditionals judge the time a HEAD of the source would show. Replacing `shown_modified(read.modified, now_secs)` with the raw `read.modified` leaves all 8 `copy` unit tests and all 13 wire tests green. A unit case with a source stamped in the future and an `if-modified-since` between now and that stamp separates the two (`412` as written, a copy if raw).
- [ ] `crates/gateway-s3/src/tests/copy.rs:1`: **C4-verify's `fail` is a gate fault, so sign-off rests on a hand run.** The gate treats any added `*/tests/*.rs` file as an integration target. It ran `-p wyrd-gateway-s3 --test copy` for what is a `src/tests/` unit-test module, and cargo found no such target, so neither leg was tested. C4-diff-cov is `unverifiable` for the same reason, so the diff's coverage is unmeasured. Rebuilding will not clear either row while the file has that path. My run of the binding test: **base 0 of 13 pass, all failing by assertion on the old `501`; patched 13 of 13 pass**. Decide whether to accept that or fix the gate first.
- [ ] `crates/gateway-s3/src/copy.rs:149`: **does the rubric's "seeded Tier-0 DST coverage" rule apply to this verb?** T4 raises it three times as blocking, and the brief does not ask for it. The copy adds no commit shape: it joins the existing streaming GET and streaming PUT. Neither of those is driven from `crates/dst` today, so the gap is older than this diff. Either record it as deferred to an issue or widen the scope; iterating on this patch will not settle it.
- [ ] **Validate the new XML ETag with the existing XML helper.** In the added `copy.rs::copy_result`, `etag_header` followed by `xml_escape` admits U+FFFE/U+FFFF: the HTTP validator permits their UTF-8 bytes (`crates/gateway-s3/src/object.rs:673`), and escaping leaves these characters unchanged (`crates/gateway-s3/src/error.rs:33`). An alternate `ObjectGateway` returning such an opaque ETag therefore produces an unparsable success document after publication. The production digest writer emits only hex, so this is a seam edge case. Reuse `xml10_text` (`crates/gateway-s3/src/multipart.rs:653`) and omit an unrenderable ETag; cover that response with a gateway double.
- [ ] **The added wire-test decoder can certify an incomplete response.** `s3_copy_object.rs::dechunk` repeats the early zero-chunk exit and unchecked data terminator seen at `crates/server/tests/s3_copy_object_guard.rs:178`, but now returns `whole = true`. It accepts a terminal size line without the final blank line and skips two bytes after each data chunk without checking CRLF. Thus `Served::send` can pass its whole-response assertion on malformed or truncated framing. Validate both terminators before marking the response whole, or use an HTTP body decoder. This finding concerns the newly added completeness check, not the existing guard helper.
- [ ] **The new ownership test does not establish survival after reclamation.** `s3_copy_object.rs::a_copy_outlives_its_source` counts three new directories, deletes the source, then immediately reads the destination. DELETE only records retirement; reclamation requires the custodian and grace period (`crates/server/src/lib.rs:904`). Creating unused chunks while accidentally publishing source chunk references would still pass both assertions. Assert that the committed source and destination chunk IDs are disjoint, or reclaim the source's chunks before checking the destination bytes.
- [ ] `crates/gateway-s3/src/dispatch.rs:272` (the CopyObject refusal replaced by this diff), `crates/server/src/lib.rs:904`: **Missing copy/GC abuse-case coverage.** The added `a_copy_outlives_its_source` counts new chunk directories, deletes the source, then reads the destination without running GC. DELETE only records retirement for later reclamation, so this does not prove that the committed destination owns independent chunks or survives source reclamation. The new copy tests also lack seeded source-retirement/destination-publication interleavings; the validator's simulation exercises refusal handling, not the storage copy lifecycle. Add a seeded regression that checks disjoint committed chunk references, actually reclaims the source after the grace window, and verifies that the copy remains readable. Exercise concurrent source retirement and destination publication with faults, asserting a complete generation or an error without partial publication. Threat model: **§14.5 Premature GC of a still-referenced fragment; §14.5 Torn write / half-commit observable; §14.6–§14.7 abuse-case tests** (ADR-0011, ADR-0015, ADR-0009).
- [ ] C4 diff coverage: changed lines executed by the patch's tests unverifiable — the -p wyrd-gateway-s3 --test copy target executed 0 tests, so diff coverage was not measured
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 10 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_766/review-
- [ ] **The proposed fault injection does not exercise the promised mid-copy failure.** `brief.md:125-126` says to “damage or remove one of the source's fragment files” to verify criterion (h), destination preservation after a partial source read (`brief.md:29-30`). The referenced harness keeps the default durability (`crates/server/tests/s3_copy_object_guard.rs:49-56`), which is RS(6,3) (`crates/server/src/lib.rs:57-58`). The reader skips missing/corrupt fragments and reconstructs whenever six survive (`crates/core/src/read.rs:431-447`, `:487-509`); losing one leaves eight. The existing regression explicitly needs four missing fragments to fail (`crates/server/tests/erasure_path.rs:297-318`). Revise the fixture to make a later source chunk unreconstructable while keeping earlier chunks readable, and assert that the copy actually fails before checking the destination's bytes and metadata. Otherwise the specified fixture produces a successful copy rather than testing (h).
- [ ] **The timestamp design overlooks the overwrite adjustment at the actual commit boundary.** `brief.md:65-69` locates the timestamp inside `put_object_streaming` and leaves getting it out to Do. That method sets only the proposed stamp (`crates/server/src/lib.rs:687-692`): the overwrite batch replaces it with `max(proposed, prior.modified + 1)` (`crates/core/src/metadata/ops.rs:425-453`, `:611-625`). The commit helper returns only `CommitOutcome` (`:551-577`), and `commit_written` returns `Result<()>` (`crates/server/src/lib.rs:393-398`). Simply returning the write plan's timestamp therefore does not return what the copy committed, despite §3's promise; an ordinary sequential HTTP copy/HEAD check need not expose the difference, especially with whole-second rendering. Revise §3 to require carrying or deriving the effective timestamp from the exact prior used by the winning commit, without a post-commit HEAD, and add deterministic coverage of an overwrite that forces this adjustment. This is an omitted requirement in the proposed metadata-return change, not merely a response-formatting detail.
- [ ] size backstop — this slice is behaving oversized: patch touches 15 production file(s), 8 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): The design is right: keep the rewrite through the ordinary PUT, the single source resolve, the stored-time handling and the signed-header rule. Fix only the list below. 1. Date conditions that cannot be checked must refuse the copy (human decision). At `crates/gateway-s3/src/copy.rs:138`, `evaluate_conditionals` ignores an unparsable date, so a guarded copy answers 200 and overwrites the destination. Confirmed over the wire: `x-amz-copy-source-if-unmodified-since: 1994-11-06T08:49:37Z` gives 200, while the same instant as an IMF-fixdate gives 412. - Either date header present but not parsed by `parse_http_date`, or not readable as text: `400 InvalidArgument`. - A source with no stored `modified` and a date condition that would be consulted: `412 PreconditionFailed`. The existing precedence stays: a matching ETag condition still outranks the date beside it. - Nothing is written in either case. GET and HEAD keep ignoring unparsable dates, so do this in the copy path, not in the shared evaluator. 2. Test that over the wire (`crates/server/tests/s3_copy_object.rs:756`): malformed dates for both headers, and a date whose whitespace is changed after signing (doubled space, tab). Each asserts the refusal and an unchanged destination. Cover the source without a stored time in the unit tests. 3. `a_copy_outlives_its_source` (`s3_copy_object.rs:572`): counting directories does not prove independence. After the DELETE, remove the source's chunk directories from disk (or run real reclamation), then read the copy back whole. 4. `dechunk` (`s3_copy_object.rs:441`): check the CRLF after every data chunk and the final CRLF after the zero chunk before calling a response whole. Pin both negative cases. 5. Add a unit test for `shown_modified` at `copy.rs:134`: a source stamped in the future, with an `if-modified-since` between now and that stamp, answers 412. It must go red if the raw `read.modified` is used. 6. `copy_result` (`copy.rs:344`): leave out an ETag that cannot appear in XML 1.0 (U+FFFE, U+FFFF), reusing `xml10_text` in `crates/gateway-s3/src/multipart.rs`. Cover it with a gateway double. Out of scope for this round, left to follow-up issues: destination `If-Match` / `If-None-Match`, server-side-encryption headers, and seeded DST of the gateway's copy path (the copy adds no commit path of its own). Do not widen the patch for them. The C4-verify and C4-diff-cov failures are a fault in the gate script, not in the patch.
- By / date: Eduard Ralph / 2026-12-22

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: destination `If-Match` / `If-None-Match` are silently ignored on PUT and CopyObject, so `If-None-Match: *` overwrites an existing object. Honour or refuse them.
- Follow-up issue: `x-amz-server-side-encryption*` headers are silently ignored on PUT and CopyObject. Refuse what is not served.
- Follow-up issue: `crates/dst` drives no gateway path (PUT, GET, copy). Decide whether the "seeded Tier-0 DST" rule covers a verb that reuses an existing commit path.
- Gate fault: `_is_test_file` in `engine/scripts/run-verify.sh:144` takes an added `src/tests/*.rs` unit module for an integration target, so C4-verify and C4-diff-cov test nothing. Exclude files under `src/`, before the next round of 766.
- Follow-up issue or addition to #1284: aws-cli `mv` / `cp` of 8 MiB or more first calls `GetObjectTagging`, which the gateway answers 501, before it reaches UploadPartCopy.
