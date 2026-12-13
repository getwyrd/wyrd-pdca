# Result — issue 1194 / multipart-upload-part

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #668 a client can open and abort an upload but cannot put a byte in it or see
  its parts: UploadPart and ListParts answer #667's `501 NotImplemented` (the unserved arm of
  `served`, `crates/gateway-s3/src/multipart.rs:134-142`), their composition-root bodies are
  placeholders (`crates/server/src/lib.rs:859-876`, `:901-912`), and core's composed UploadPart has
  no production caller (`crates/core/src/multipart/commit.rs:1700-1704`).
- Success criterion: the existing suites Scope lists pass with these two verbs' rows migrated,
  and the NEW file `crates/server/tests/s3_multipart_parts.rs` passes, with the gateway served
  in-process through `wyrd_server::cli::serve_s3` (`crates/server/src/cli/s3_role.rs:413`) over
  `RedbMetadataStore::in_memory`, a retained store handle and a lowered `with_chunk_size`
  (`crates/server/src/lib.rs:238`) so multi-chunk parts appear at test sizes. Every answer is
  **exact status + exact S3 code**:
  - **(A) UploadPart.** Parts uploaded **out of order** with aws-sdk-s3, at least one not a whole
    multiple of the chunk size (e.g. 5 MiB + 7 B), each answer `200` with an ETag that is **that
    part's lowercase-hex SHA-256**, quoted: never the composed multipart form, never MD5.
    Re-uploading a part number replaces it (last writer wins). A part number outside `1..=10000` →
    `400 InvalidArgument`. A part whose chunk count exceeds `MAX_PART_CHUNKS`
    (`crates/core/src/multipart/knobs.rs:115`) → `400 EntityTooLarge`, and a following valid part
    succeeds. UploadPart after Abort → `404 NoSuchUpload`.
  - **(B) Payload integrity.** A signed request whose body does not match its `x-amz-content-sha256`
    is refused as plain PutObject refuses it, and **no part is committed or replaced**: ListParts is
    unchanged (a part already staged under that number keeps its ETag and size), and a following
    valid part succeeds. Use a body several chunks long at the lowered chunk size, so chunks are
    written before the digest is known. The chunks such an attempt wrote are residue under its own
    ownership records, reclaimed by the existing staged-residue path; the leg does not assert there
    are none.
  - **(C) Every payload form commits the bytes the client sent.** A signed `aws-chunked` part
    (several frames spanning several chunks) → ETag is the SHA-256 of the **de-framed** bytes, and
    ListParts sizes it at their length. An `UNSIGNED-PAYLOAD` part likewise. A tampered chunk
    signature → `403 SignatureDoesNotMatch`, ListParts unchanged. On the aws-chunked path, bytes after
    the terminating chunk → `400 InvalidRequest`, and a `Content-Length` 10 bytes past the framing
    with the client's write half closed → `400 IncompleteBody`; both leave the part unchanged. (#669
    v1's mutant that stored the raw framing as the part passed every test; this leg must catch it.)
  - **(D) UploadPartCopy is refused before anything is staged.** With part 1 staged, `PUT
    /b/k?partNumber=1&uploadId=U` carrying `x-amz-copy-source` → `501 NotImplemented` naming the
    operation; ListParts still shows part 1 with its original ETag and size; and **no
    metadata-store commit since a mark taken before the request** (H's oracle). Core's staging
    commits a reservation before it reads a body byte or writes a chunk
    (`crates/core/src/multipart/stage.rs:1521`), so no commit also means nothing was staged; an
    arm that stages and then refuses fails here. #668's route has no
    copy-source refusal (`crates/gateway-s3/src/multipart.rs:153-154`); #508 v6 stored the copy as
    a 0-byte part.
  - **(E) Quiet and slow clients.** A part body that sends part of its bytes and then nothing →
    `400 RequestTimeout` once the gateway's quiet-client bound passes, logged as a client fault (not
    at `error`), with no part committed and part 1 unchanged. A body that keeps sending, one
    aws-chunked chunk arriving in small pieces over longer than that bound, is not cut off and
    answers `200` with the right ETag.
  - **(F) ListParts.** Reflects the staged parts (number, size, per-part ETag). Pagination is
    computed: with more parts than `max-parts`, `IsTruncated` is true and `NextPartNumberMarker`
    resumes without loss or repetition; a constant `IsTruncated=false` fails. ListParts after Abort →
    `404 NoSuchUpload`. On a session with staged parts **planted `Completing`** (canonical bytes;
    `0016:978`): ListParts → `200` with the frozen part set (same numbers, sizes and ETags), and
    UploadPart → `404 NoSuchUpload` (`0016:975`) with the part set unchanged. **A session that moves
    while it is listed.** ListParts answers a part set only if a session read taken **after** its
    part scan still shows `Open` or `Completing`; that read is the answer's observation point. Test:
    a store wrapper that intercepts reads commits the session's move to `Aborting` while the
    request's `psum:` scan runs (after ListParts' first session read has returned, before its
    second) → `404 NoSuchUpload`, never a part set. An abort that commits after that second read is
    not this leg's: the answer is a snapshot as of the read, and nothing holds the session until
    the response is sent. (#669 v2's adversary deleted this re-read and every test still passed.)
  - **(G) Target and alias.** With a live upload `U` on `/b/k` and a second bucket `b2`: UploadPart
    and ListParts naming `U` on `/b/other` and on `/b2/k` → `404 NoSuchUpload`, and ListParts on
    `/b/k` then shows the parts unchanged. With a live upload on `/b/a/k`, both verbs on `/b%2Fa/k`
    → `400 InvalidBucketName` (hand-signed raw requests), parts unchanged. Each refused UploadPart
    here also leaves **no metadata-store commit since a mark taken before it** (D's oracle): the
    target is checked before staging reserves anything. Compare with
    `SessionRecord::parent()` / `object()` (`crates/core/src/multipart/session.rs:441`, `:446`)
    before calling core.
  - **(H) Clock ownership.** On a session planted with a `clock_source` other than
    `WALL_CLOCK_SOURCE` (`crates/core/src/multipart/session.rs:209`): if it is `Open`, UploadPart →
    `503 ServiceUnavailable` with the alarm `0016:1975-1976` requires (a counter and an audit event
    naming both sources) and nothing reserved (no store commit since the mark); if it is `Aborting`,
    `Completing` or `Completed`, UploadPart → `404 NoSuchUpload` and no alarm (the state answer,
    `crates/core/src/multipart/answers.rs:523`, comes first: nothing would be stamped). Restored to
    `wall`, the same request commits. (#669 v2 answered `500` because no `MultipartRefusal` arm
    fits; an error the S3 layer answers `503` needs no new arm.)
  - **(I) Behind the gate.** UploadPart and ListParts answer `503 ServiceUnavailable` (code
    `ServiceUnavailable`, `<Message>` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`) on a gateway served
    with the variable unset, and serve with it `true`. Every gateway start in this file goes through
    one helper that holds a file-local lock across `set_var` and the `serve_s3` start.
  - **(J) The part commit is never dropped once sent.** The adapter call into core's part commit
    runs to its end after the request is gone; no timeout wraps it; its in-doubt error answers `500
    InternalError`, logged with the upload id. At the adapter boundary, through
    `MultipartGateway::upload_part`, with a held-commit store wrapper (#668's `crates/server/tests/s3_multipart_sessions.rs:124-170` has one; copy it):
    drop the future once the part commit is held, release the commit by applying its batch and
    returning `CommitUnknownResult { may_still_commit: false }`, and assert the commit future ran to
    its return and the batch took effect (ListParts shows the part); core then settles with reads
    (`crates/core/src/multipart/commit.rs:131-133`), so also assert a read of the `part:` key is
    logged after the release. **Over the wire**, the wrapper lets setup, reservation, intent and
    renewal batches through and answers only each **part-commit batch** (the one that puts the
    `part:` key) `CommitUnknownResult { may_still_commit: true }`, unapplied: UploadPart answers `500
    InternalError`, and the test asserts the wrapper saw at least one such batch. (Injecting into
    every commit would end in `SlowDown` at the reservation, a `503`, not this leg.)
  The file sets `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` for every gateway except (I)'s undeclared
  one.
  **Known limit, not asserted:** each refused or failed part body keeps its `slot:` record until the
  reaper clears it (`crates/core/src/multipart/stage.rs:619-620`; `0016:2581`, X41), so after
  `MAX_INFLIGHT_PARTS` (16, `crates/core/src/multipart/knobs.rs:175`) refused bodies a live upload
  answers `503 SlowDown`. `0016:2860` expects the owner's compensation batch to release the slot
  while `Open`; that core fix is #1188. This child claims only that **one** refused
  part leaves the session usable, and documents the limit and the issue in `06-runtime-view.md`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the UploadPart and ListParts bodies of the composition-root impl
  (`crates/server/src/lib.rs:859-876`, `:901-912`) with calls into core's composed UploadPart
  (`crates/core/src/multipart/commit.rs:1704`) and a part listing judged by `list_parts_answer`
  (`crates/core/src/multipart/answers.rs:582`). Stream the part: the seam's `upload_part` takes a
  stream (`crates/gateway-core/src/lib.rs:775`); never buffer a whole part. Also: the target check,
  the clock check after the state answer, the in-doubt answer, cancellation ownership of the commit,
  and a quiet-client bound measured on transport progress. Staging bounds each decoded read
  (`body_idle_millis`, `crates/core/src/multipart/stage.rs:295`), and one aws-chunked chunk is
  yielded only once all of it has arrived (`crates/gateway-s3/src/streaming.rs:387-392` on `main`),
  so a bound on decoded reads cuts off a slow chunk. In `crates/gateway-s3/src/multipart.rs`: move
  UploadPart and ListParts into `served` (`:116-143`) behind #668's reaper gate (`:183-184`); the
  `x-amz-content-sha256` check on this path; the copy-source refusal before the body is read; the
  `ListPartsResult` XML and its pagination (`max-parts`, `part-number-marker`), beside the uploads
  listing the sibling child adds. Docs: the two operations in
  `docs/design/architecture/06-runtime-view.md` (with the slot limit and its issue), the stale "no
  production caller" lines in `docs/design/architecture/05-building-block-view.md` and core's doc at
  `crates/core/src/multipart/commit.rs:1703`. Capability matrix: move the UploadPart and ListParts
  rows (`crates/validate/src/matrix.rs:312`, `:319`) to `Row::not_checked(…, 750, …)` as #668 moved
  its two (`:311`, `:318`), and update the exact-row assertions
  (`crates/validate/tests/capability_matrix.rs:300`, `:303`, `:328`, `:330`). **Existing assertions this
  change contradicts, migrated here**, on the assembled base (do not assume a sibling touched these
  rows). Only these two verbs' expected answers change: none of these suites declares the reaper,
  so the gate refuses them `503 ServiceUnavailable` naming the variable. Every protection stays:
  the malformed-query `400`s, the encoded selectors, no fall-through to an object or listing verb.
  Complete keeps #667's `501` (it is #670's).
  - `crates/server/tests/s3_multipart_routing.rs`: the UploadPart and ListParts rows of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:713`, `:715`).
  - `crates/server/tests/multipart_gateway_seam.rs`: in
    `the_composition_root_answers_every_multipart_verb_typed`, `upload_part` (`:170-180`) and
    `list_parts` (`:201-207`) with the malformed id `u` answer `Refused(NoSuchUpload)`; the UploadPart
    and ListParts rows of `MULTIPART_FORMS` (`:89-95`, `:110-115`) are `Refused::Gated`, and both
    counters of `every_multipart_form_still_answers_501_without_entering_the_seam` (`:494-520`) stay
    `0`.
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `UploadPart` and `ListParts` probe cases
    (`:1107`, `:1143`) and their names in the operation list (`:1209-1212`).
  / out of scope: ListMultipartUploads (the sibling child); Complete, EntityTooSmall and the
  restored-image gate (#670); the decoder's end-of-body and reader ownership (the decoder child,
  already on your base); staging, slots, renewal and the part commit themselves, including releasing
  a failed attempt's slot (#1188); the trait and `MultipartRefusal` (no new arm);
  the placement topology staging is given, drain records included (#1189); a part
  cap for erasure schemes wider than RS(6,3) (#1190); a request-body deadline for
  ListParts' body check (#1191); single-PUT behaviour.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (21 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): unverifiable — gate exceeded its 7200s timeout

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.14s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1194 streamed UploadPart and paginated ListParts implementation meets the scoped brief; deployment and release fitness still require human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The exact status/code, no-write and interleaving criteria are falsifiable and agree with the existing verb/state contract (`brief.md:18`; `crates/core/src/multipart/answers.rs:523`; `crates/core/src/multipart/answers.rs:582`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new integration test produced 21 assertion failures, including the former 501 responses, with no compilation failure (`pdca-reviewer-1194-evidence/red.log:262`; `pdca-reviewer-1194-evidence/red.log:451`). |
| C3 Change | PASS | The two requested verbs reach the existing core protocol, retain refusal boundaries and update living architecture; Complete remains outside this slice (`crates/server/src/multipart.rs:347`; `crates/gateway-s3/src/multipart.rs:271`; `docs/design/architecture/06-runtime-view.md:104`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch independently yields 21/21 passing tests; frozen full CI is green, while the local full-CI rerun has the snapshot-only RustSec gitlink caveat detailed below (`pdca-reviewer-1194-evidence/green.log:32`; `gate-logs/C4-ci.log:5710`). |
| C5 Causal adequacy | PASS | The exercised boundaries prevent publication of failed payloads, stale-state listings and abandoned sent commits; no optional-capability probe masks a load-time cause (`crates/server/tests/s3_multipart_parts.rs:1763`; `crates/server/tests/s3_multipart_parts.rs:2322`; `crates/server/tests/s3_multipart_parts.rs:2631`). |
| T1 Structure | PASS | Wire policy stays behind the narrow multipart seam, with core composition and shared store ownership in the server; no backend dependency inversion is introduced (`crates/gateway-core/src/lib.rs:745`; `crates/server/src/lib.rs:897`; `crates/server/src/multipart.rs:397`). |
| T2 Shape | PASS | Shared parsing/paging and bounded stream wrappers fit the existing modules, and the chunk-id sequence remains shared across detached uploads and ordinary PUTs (`crates/gateway-s3/src/multipart_listing.rs:165`; `crates/gateway-s3/src/multipart_body.rs:82`; `crates/server/src/lib.rs:385`). |
| T3 Runtime | PASS | Transport inactivity, late-ready data/EOF, clock ownership and commit survival are exercised; the commit task keeps backend-owned deadlines rather than introducing cancellation of sent batches (`crates/gateway-s3/src/multipart_body.rs:154`; `crates/server/src/multipart.rs:389`; `crates/server/tests/s3_multipart_parts.rs:2060`; `crates/server/tests/s3_multipart_parts.rs:2631`). |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check; their substantive audit is deferred to the mandatory publish rerun, not a missing verification finding (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Affected-path history and closed/unmerged work were checked; no new in-scope defect was found, and tracked deferrals remain settled (`pdca-reviewer-1194-evidence/prior-art.json:2`; `crates/server/src/multipart.rs:611`; `crates/gateway-s3/src/multipart.rs:300`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm release/deployment fitness and discharge the #625/#633 merge obligation—#625 remains open, and these tests declare the reaper without exercising a deployed reaper over the production store (`brief.md:191`; `crates/server/tests/s3_multipart_parts.rs:720`; `docs/design/architecture/06-runtime-view.md:108`). |

No new in-scope implementation finding needs a builder iteration. Source citations above are relative to `$PDCA_TARGET`; evidence paths are relative to this review directory. All 27 patched files match the patch's blob hashes, and the tracked diff was identical before and after the stash/pop rerun (`pdca-reviewer-1194-evidence/target-check.json:168`). The synthetic base identifies the assembled pre-fix source as `f7a42d45160996682fdffdd1275b54adc9dfa554`; no other checkout was used for grounding.

The independent execution supports the implementation verdict:

- `cargo test --offline --locked -p wyrd-server --test s3_multipart_parts` compiled on both trees: 0 passed/21 failed before the fix, then 21 passed/0 failed in 39.07 seconds afterward. The tests drive the production router, signature verifier, decoder, adapter and chunk writes, including the abort-during-scan and held-commit interleavings.
- `cargo xtask ci` independently passed spelling, docs lint/render/link audit, formatting, clippy, the full build, repository guards, conformance and deterministic simulation. It exited 1 because the disposable snapshot has no `.github/advisory-db` gitlink in either HEAD or the index: the pin assertion failed and the dependency audit could not run. The patch touches neither that entry nor `.gitmodules`. This is a target-state caveat, not a patch defect (`xtask/tests/advisory_db.rs:65`; `pdca-reviewer-1194-evidence/ci.log:4559`; `pdca-reviewer-1194-evidence/ci.log:4578`). The frozen log actually shows the pinned dependency audits and complete CI passing (`gate-logs/C4-ci.log:4999`; `gate-logs/C4-ci.log:5046`; `gate-logs/C4-ci.log:5710`); I do not claim a clean independent full-CI result.
- Both feature checks independently passed: `cargo clippy -p wyrd-metadata-tikv --features tikv --tests` and `cargo clippy -p wyrd-server --features tikv,etcd --tests`, with `WYRD_TIKV_TOOLCHAIN=1` (`pdca-reviewer-1194-evidence/host-tikv.log:103`; `pdca-reviewer-1194-evidence/host-tikv.log:203`).

The remaining evidence limits do not establish an in-scope defect:

- Diff coverage was **not measured**: its instance-scoped wrapper could not apply the assembled patch to `origin/main` (`gate-logs/C4-diff-cov.log:10`). The supplied assembled target compiled and passed the independent test; the remote-base mismatch is not evidence that this patch cannot apply or compile on its prerequisites.
- Mutation testing is **partial**, not green: the log reports 108 candidates, a passing baseline, two survivors and interruption at 7,200 seconds (`gate-logs/C5-mutants.log:7`). The `ChunkIds::mint` OR-to-XOR survivor is equivalent because its two operands occupy disjoint 64-bit halves (`crates/server/src/lib.rs:403`). The topology arithmetic survivor does not establish coverage of a finite deployed fleet: the local store's default placement supplies synthetic identities, and fleet/drain topology is expressly deferred to #1189 (`crates/traits/src/lib.rs:1208`; `crates/server/src/multipart.rs:611`). No completed mutation score is claimed.
- The frozen batched review reports three clean passes (`gate-logs/T4-batch-review.log:10`). The prior-round SDK timeout and direct-body stall coverage are present; the late-ready data/EOF regressions also passed locally (`crates/server/tests/s3_multipart_parts.rs:823`; `crates/gateway-s3/src/multipart_body.rs:359`; `pdca-reviewer-1194-evidence/ci.log:2710`). The #1188–#1191 scope deferrals and existing #660/#665 DST deferrals are not reopened.

Prior-art checks used the affected gateway multipart and server adapter/root paths against merged `main` history and closed/unmerged PR searches, then checked changed-file lists for merged #1033/#896, unmerged #647 and prerequisite #1187. No existing serving implementation of these two verbs was found. The live lookup found #1187 still open/unmerged, #625 open and #633 closed; those statuses do not themselves discharge the brief's release obligation. The human decision is whether the assembled slice is fit for its intended deployment once the required merges and a custodian over the same store are established. The green in-process tests do not certify deployed reclamation (`pdca-reviewer-1194-evidence/prior-art.json`; `brief.md:188`; `docs/design/architecture/06-runtime-view.md:108`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1194, UploadPart and ListParts

**Verdict: I could not refute the fix.** I re-ran both legs of the red→green proof myself, tried the edge cases below, and ran three targeted mutants. Two mutants were caught. The third survived, and it exposes one test gap (first bullet). I found no production defect.

## What I re-ran (scratch copy of `$PDCA_TARGET`, cargo available)

- **Green:** `cargo test -p wyrd-server --test s3_multipart_parts` on the patched tree passes 21/21 in 39 s.
- **Red:** I put every production file back to `HEAD` (the pre-fix base `f7a42d4`), deleted `multipart_body.rs`, and kept the new test file. Result: 0/21 pass. Every failure is an assertion (`crates/server/tests/s3_multipart_parts.rs:930`, `:868`, `:1687`, `:2648`) and none is a build error. This matches `gate-logs/C4-verify.log`.
- **Production path:** every gateway starts through `serve` (`crates/server/tests/s3_multipart_parts.rs:720-769`), which calls the real `wyrd_server::cli::serve_s3` over a real `Gateway`. The only wrapper is the forwarding metadata store. Nothing re-implements production.
- **Mutant 1** (part task gets its own chunk-id sequence starting at 0, `crates/server/src/lib.rs:903`): caught, 2 tests fail.
- **Mutant 2** (ListParts' second session read deleted, `crates/server/src/multipart.rs:487`): caught by `an_upload_aborted_while_its_parts_are_read_lists_no_part_set`.
- **Mutant 3** (ListParts skips its foreign-clock check at `crates/server/src/multipart.rs:454` and silently skips an undecodable summary at `:477`): **survives**. All 21 tests in `s3_multipart_parts`, 7 in `multipart_gateway_seam` and 11 in `s3_multipart_routing` pass.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:477` and `:454`: two ListParts guards have no test, so a silent-skip regression ships green. Concrete case: plant a `psum:<id>:00002` value that `decode_part_summary` rejects on an `Open` upload holding parts 1 to 3. Today ListParts answers an error (500). With mutant 3 it answers `200` listing parts 1 and 3, and every suite passes. This is the rubric's *absent entries: never silent skip* class, and the module doc at `crates/server/src/multipart.rs:103` claims the opposite behaviour ("A key or summary that does not decode is an error, never skipped"). Likewise, ListParts on a foreign-clocked session (`:454-460`) is never exercised: the (H) test (`s3_multipart_parts.rs:2473`) drives only UploadPart. Fix: add two ListParts tests, one with a torn `psum:` value and one with a `clock_source` other than `wall`. Each should assert `500 InternalError` and that no part set is shown.

## Attacks that failed (stated so the next reader need not repeat them)

- **Quiet-client bound counting server time.** Staging keeps polling the body while a lease renewal commits (`crates/core/src/multipart/stage.rs:105-108`). So the bound `PartBody` arms on a pending read (`crates/gateway-s3/src/multipart_body.rs:154-160`) only spans a real wait on the client.
- **Bound measured on de-framed chunks.** `PartBody` wraps the raw transport under the decoder (`crates/gateway-s3/src/multipart.rs`, `upload_part_response`). `a_slow_part_body_that_keeps_sending_is_not_cut_off` (`s3_multipart_parts.rs:2151`) sends one chunk over about 39 s and gets `200`.
- **A quiet `aws-chunked` client answered as the wrong error.** `part_body_error` (`crates/gateway-s3/src/error.rs:340`) finds the `PartBodyError` behind the decoder's `IncompleteBody` wrapper. Leg E covers all three payload forms.
- **Declared length on `aws-chunked`.** The decoder enforces `x-amz-decoded-content-length` itself (`crates/gateway-s3/src/streaming.rs:415-421`, `:641-648`), so UploadPart does not need the PUT arm's declared-length wrapper.
- **Copy-source stored as a part.** It is refused before the gate and before any store call (`crates/gateway-s3/src/multipart.rs:277`). The test asserts no store call at all (`s3_multipart_parts.rs:1992`).
- **Uppercase `x-amz-content-sha256`.** `PayloadChecked` compares against lowercase hex, but the PUT path does the same (`crates/server/src/lib.rs:496-500`). Parity with existing behaviour, not this diff.
- **Handler dropped mid-body by a server timeout.** The S3 listener has no timeout layer, so nothing drops the handler while its detached part task still reads.
- **Doc contradiction on oversize parts.** The new runtime-view text says an oversize part hands its chunks and slot back in one batch, while the known limit says a failed body keeps its slot. These agree: core compensates a chunk-bound stop, and the limit covers only failed bodies (#1188, settled).
- **Target and alias checks, clock check after the state answer, reaper gate, in-doubt `500`, dropped-future settling.** Each is pinned by a test that fails on the base. I either ran its specific mutant or traced it to a discriminating assertion.

## Notes (no action needed under the brief)

- `alarm_foreign_clock`'s doc (`crates/server/src/multipart.rs:848-851`) calls it "the same alarm the reaper raises". In fact it raises a different counter (`multipart_foreign_clock_refusals`, versus the reaper's `reaper_foreign_clock_sessions` at `crates/custodian/src/reaper.rs:1443`) and a different audit action and target. The brief's leg (H) asks only for "a counter and an audit event naming both sources", which this meets, and `deploy/` has no alert rule on either counter. It would matter only if proposal 0016's "same alarm" is read literally.
- The gate evidence behind `overall: pass` is thinner than it looks. C4 diff coverage was never measured, because `patch.diff` does not apply on `origin/main` (#668 and #1193 are not merged there). C5 mutants are deferred. Mutant 3 above is exactly the kind of gap those gates would have shown.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No actionable findings on either advisory lens: correctness bugs introduced by this diff, or reuse, simplification and efficiency improvements.

Reviewed the upload checks and commit ownership (`crates/server/src/multipart.rs:347`), payload validation (`crates/server/src/multipart.rs:936`), transport timeout (`crates/gateway-s3/src/multipart_body.rs:135`), post-scan session check (`crates/server/src/multipart.rs:487`), pagination (`crates/gateway-s3/src/multipart_listing.rs:223`), and the accompanying regression tests. All source references were checked at `$PDCA_TARGET`.

Validation evidence: frozen CI passed; the new integration suite passed all 21 tests, with all 21 failing on the pre-fix code. Diff coverage was not measured because the patch did not apply to `origin/main`. No tests were rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk integrity, multipart metadata and commit point, lease/GC state, audit events; boundaries: Internet → L1 gateway, gateway → zonal metadata/storage, namespace isolation.

No security findings. The diff exposes UploadPart and ListParts without an identified weakening of the target threat model's defences.

- Payload validation precedes part publication (`crates/server/src/multipart.rs:952`); transport stalls fail closed (`crates/gateway-s3/src/multipart_body.rs:171`). The tests assert tampered or truncated bodies leave existing parts unchanged (`crates/server/tests/s3_multipart_parts.rs:1763`, `crates/server/tests/s3_multipart_parts.rs:1899`). Relevant rubric: §14.4 Gateway tampering; §14.5 Torn write / half-commit observable and Write-path DoS / resource exhaustion; §14.6 abuse cases.
- Target, state and clock checks precede reservation (`crates/server/src/multipart.rs:374`), and ListParts rechecks the session after scanning (`crates/server/src/multipart.rs:487`). Wrong-target and foreign-clock tests assert no writes (`crates/server/tests/s3_multipart_parts.rs:2395`, `crates/server/tests/s3_multipart_parts.rs:2473`). Relevant rubric: §14.5 Cross-tenant read / traversal and Clock skew extends a lease or breaks GC timing; §14.7 isolation/clock tests.
- The reaper gate remains before either new operation (`crates/gateway-s3/src/multipart.rs:287`), and the part task retains commit ownership after request cancellation (`crates/server/src/multipart.rs:397`), exercised by `crates/server/tests/s3_multipart_parts.rs:2631`. Relevant rubric: §14.5 Premature GC and Torn write / half-commit observable; §14.6 interrupted-write abuse case.

Reading-only review. Frozen C4 evidence records all 21 new integration tests green and all 21 red with production changes reverted. Diff coverage was not measured because the patch did not apply to origin/main. Documented deferrals were excluded; no additional missing abuse-case test was identified within this diff's scope.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Confirm release/deployment fitness and discharge the #625/#633 merge obligation—#625 remains open, and these tests declare the reaper without exercising a deployed reaper over the production store (`brief.md:191`; `crates/server/tests/s3_multipart_parts.rs:720`; `docs/design/architecture/06-runtime-view.md:108`).
- [x] `crates/server/src/multipart.rs:477` and `:454`: two ListParts guards have no test, so a silent-skip regression ships green. Concrete case: plant a `psum:<id>:00002` value that `decode_part_summary` rejects on an `Open` upload holding parts 1 to 3. Today ListParts answers an error (500). With mutant 3 it answers `200` listing parts 1 and 3, and every suite passes. This is the rubric's *absent entries: never silent skip* class, and the module doc at `crates/server/src/multipart.rs:103` claims the opposite behaviour ("A key or summary that does not decode is an error, never skipped"). Likewise, ListParts on a foreign-clocked session (`:454-460`) is never exercised: the (H) test (`s3_multipart_parts.rs:2473`) drives only UploadPart. Fix: add two ListParts tests, one with a torn `psum:` value and one with a `clock_source` other than `wall`. Each should assert `500 InternalError` and that no part set is shown.
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) unverifiable — gate exceeded its 7200s timeout
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] **ListParts promises an unachievable response-time state guarantee.** `brief.md:61-63` requires `404` whenever the session becomes `Aborting` after the first read but before the answer. A final re-read still permits an abort between that read and sending the response. The target's `crates/traits/src/lib.rs:1275-1284` guarantees an observation instant for each read/scan, not protection through response delivery; `crates/core/src/multipart/answers.rs:582-589` judges only the supplied state. Revise F to name the observation point and require the test wrapper to commit the abort before the post-scan session read. The literal broader promise would require additional synchronization absent from Scope.
- [x] **The no-staging promises have an oracle that permits staging.** D and G (`brief.md:45-49`, `:64-69`) check the refusal and unchanged ListParts, while the invariant (`:114-116`) requires copy and wrong-target requests to write nothing. Core reserves before consuming the body (`crates/core/src/multipart/stage.rs:1521-1526`), and stopped staging retains its reservations/owned records (`:619-620`), without committing a listed part. An implementation that stages and then refuses can therefore satisfy these prescribed observations. Require zero metadata commits and zero fragment writes after a pre-request mark for these cases, extending H's existing no-commit oracle.
- [x] **Leg C does not prove its claimed reader-lifetime property.** `brief.md:173-175` says C proves that the decoder reader stops when staging does, but C (`:38-44`) observes only HTTP answers, ETags, and listed parts. None observes reader termination after consumer cancellation or early refusal. This distinction exists in the target: `crates/gateway-s3/src/streaming.rs:204-210` spawns a reader that notices receiver loss only after `next_chunk()` returns; staging can stop before consuming the body (`crates/core/src/multipart/stage.rs:2104-2106`). Either add an observable reader-drop/termination assertion through the UploadPart path or explicitly delegate that proof to #1192 and remove the unsupported claim about C.
- [x] **The prescribed salvage inputs do not resolve.** `brief.md:186-194` directs Do to salvage the prior test harness and tests from `results/issue_669/s3_multipart_parts.rs` and references `results/issue_669/iteration-v2/patch.diff`. Neither path exists in the supplied cwd or target. With “Do reads ONLY this file” (`:3`), the plan leaves an unavailable implementation input implicit. Replace these instructions with self-contained requirements, or identify and supply the exact artifacts through the permitted input mechanism; their contents and claimed prior review cannot be assumed from this bundle.
- [x] size backstop — this slice is behaving oversized: production logic is 180 KB, tests 132 KB (threshold 150 KB of logic); patch touches 19 production file(s), 8 test file(s) (threshold 15 production files); the mutation gate ran out its timeout on the bundle diff. Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue (#1194 sign-off): add two ListParts tests — a torn `psum:` summary and a foreign `clock_source` session — each asserting `500 InternalError` and no part set shown (adversary mutant 3 survives today).
