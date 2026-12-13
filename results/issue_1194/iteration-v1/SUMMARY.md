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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 92 mutants tested in 41m: 13 missed, 49 caught, 29 unviable, 1 timeouts

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.07s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1194, serving S3 UploadPart and ListParts: functional verification passes; one SDK test-deadline defect needs iteration, and release fitness remains a human decision.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The requested state answers, integrity guarantees and observation point are explicit and consistent with proposal 0016; `brief.md:18`, `target/docs/design/proposals/draft/0016-multipart-commit-protocol.md:975`, `target/crates/server/src/multipart.rs:487`. |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution compiled and failed all 21 tests by assertions on missing functionality, rather than build failure; `reviewer-red.log:289`, `reviewer-red.log:322`, `reviewer-red.log:451`. |
| C3 Change | PASS | The change stays within the two verbs and their required ownership, wire, documentation and capability surfaces; the documented core follow-ups remain separate; `target/crates/server/src/lib.rs:900`, `target/docs/design/architecture/06-runtime-view.md:104`, `brief.md:167`. |
| C4 Verification (red→green) | PASS | Independently restored the patch and obtained 21/21 green plus 167 supporting tests; formatting, spelling and docs checks passed; frozen full CI also passed, while diff coverage remains unmeasured on the mismatched remote base; `reviewer-green.log:32`, `gate-logs/C4-ci.log:5698`, `gate-logs/C4-diff-cov.log:10`. |
| C5 Causal adequacy | PASS | Tests exercise the actual router and composed commit, including payload rejection without replacement, abort during listing and commit settlement after cancellation; no load-time cause is hidden by a capability probe; `target/crates/server/tests/s3_multipart_parts.rs:1753`, `target/crates/server/tests/s3_multipart_parts.rs:2221`, `target/crates/server/tests/s3_multipart_parts.rs:2530`. |
| T1 Structure | PASS | Protocol translation retains the narrow gateway seam, while core owns staging and commit correctness; shared ownership preserves the existing chunk-ID sequence across detached commits; `target/crates/server/src/multipart.rs:420`, `target/crates/server/src/lib.rs:388`, `target/crates/gateway-s3/src/multipart.rs:420`. |
| T2 Shape | PASS | Living architecture documents and capability expectations match the newly served verbs; local formatting and docs validation pass; `target/docs/design/architecture/06-runtime-view.md:104`, `target/crates/validate/src/matrix.rs:314`, `reviewer-docs-render.log:3`. |
| T3 Runtime | PASS | The exercised runtime preserves state-before-clock refusal, transport-progress timing and commit ownership after request cancellation; `target/crates/server/src/multipart.rs:382`, `reviewer-green.log:29`, `target/crates/server/tests/s3_multipart_parts.rs:2530`. |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted after Check and must receive the substantive publish-time audit; path-based prior-art checks are recorded below; `gate-logs/T4-contribution.log:10`, `brief.md:213`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Bound the SDK test requests and paginator waits so a server response regression fails the suite instead of hanging it; stalled-stream protection is disabled without an operation/read deadline; `target/crates/server/tests/s3_multipart_parts.rs:829`, `target/crates/server/tests/s3_multipart_parts.rs:2153`, `target/AGENTS.md:196`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve fitness of this gated partial feature only after the release dependency is discharged: #625 remains open, and loopback tests do not satisfy the brief's requirement that #625 and #633 be merged before ready/merge; `brief.md:191`, `target/docs/design/architecture/06-runtime-view.md:104`. |

The confirmed finding concerns test termination, not a failing functional assertion. The SDK helper disables stalled-stream protection and supplies no timeout configuration. Its Create, UploadPart and ListParts helpers await requests directly; the paginator likewise awaits each next page without a deadline (`target/crates/server/tests/s3_multipart_parts.rs:835`, `:848`, `:870`, `:2153`). A connection accepted by a server that never responds can therefore prevent the test from finishing. AWS documents that operation, attempt and response-read timeouts have no default bound. Configure an explicit SDK operation deadline or bound the relevant test awaits, preserving sufficient time for the intentional slow-client test. This is the one retained finding from the frozen batch review. [AWS SDK timeout documentation](https://docs.aws.amazon.com/sdk-for-rust/latest/dg/timeouts.html).

Independent evidence supports the claimed functionality. The disposable target's local base is `bfd570c`, representing upstream assembled base `f7a42d45160996682fdffdd1275b54adc9dfa554`. I stashed the tracked fix, retained the added integration test, and ran `cargo test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-server --test s3_multipart_parts`: 0 passed, 21 assertion failures. After `git stash pop`, the same command produced 21 passes in 39.10 seconds. `git apply --reverse --check ../patch.diff` then confirmed the restored target matches the supplied patch. No implementation or test source was edited.

The additional independent runs passed: `multipart_gateway_seam` (7), `s3_multipart_routing` (11), gateway tests filtered by `multipart` (19), `capability_matrix` (30), `capability_matrix_required` (42), and `s3_client_smoke_verbs` (58). Evidence is in `reviewer-server-regressions.log:14`, `:31`, `reviewer-gateway-tests.log:46`, and `reviewer-matrix-tests.log:75`, `:123`, `:187`. `typos`, `cargo fmt --all -- --check`, `git diff --check`, docs lint and the real docs renderer all exited zero; rendering produced 100 pages and passed its link audit (`reviewer-docs-render.log:2`). The brief's named tool dependencies were exercised, with no alias or shim substituted.

Frozen gate evidence has the following limits and dispositions:

- **C4-ci / host-tikv — PASS from captured execution.** The full CI log contains actual compiler, test, dependency and DST output and ends successfully (`gate-logs/C4-ci.log:5698`). Both TiKV feature checks finish successfully (`gate-logs/host-tikv.log:210`). These full invocations were not independently repeated; the targeted runs above were.
- **C4-verify — PASS, independently reproduced.** Its 21-test assertion-red/green result agrees with the local run (`gate-logs/C4-verify.log:10`).
- **C4-diff-cov — not measured, base-state caveat.** The scanner stopped because the patch did not apply to `origin/main`, before collecting coverage (`gate-logs/C4-diff-cov.log:10`). The assembled disposable target compiled on both legs. This is not a patch compilation defect and supplies no coverage percentage.
- **C5-mutants — non-green evidence, not 13 confirmed defects.** The log reports 13 missed, 49 caught, 29 unviable and one timeout (`gate-logs/C5-mutants.log:27`). The chunk-ID OR-to-XOR survivor is equivalent because the two operands occupy disjoint bit ranges (`target/crates/server/src/lib.rs:403`). The topology survivor touches the settled #1189/#1190 scope. Server integration assertions explicitly cover copy refusal, foreign-clock status, timeout classification and part/list responses; the mutation log does not show those tests running for the gateway survivors, so I do not claim those mutants were independently killed. Create key-length boundaries are also asserted in `target/crates/server/tests/s3_multipart_sessions.rs:1008` and `:1026`. Display-text survivors are not evidence of failed part semantics.
- **T4-batch-review — one retained finding, two rejected with reasons.** The SDK deadline finding above stands. The spare-server topology finding is already deferred to #1189 (`brief.md:171`; `target/AGENTS.md:215`). The empty-piece finding identifies an unchecked branch in the generic stream wrapper (`target/crates/gateway-s3/src/multipart_body.rs:114`), but its continuously ready empty source was not grounded in the current transport path. The resolved server feature graph enables Axum `http1` and `tokio`, not `http2` (`reviewer-axum-features.log`; `target/Cargo.toml:114`), and the wrapper receives the raw request body (`target/crates/gateway-s3/src/multipart.rs:409`). I do not promote that hypothetical source into a demonstrated production failure; this does not assert correctness for arbitrary future stream sources.
- **T4-contribution — N/A.** The subject artifacts do not exist yet by design; the substantive audit is owed at publish (`gate-logs/T4-contribution.log:10`).

Prior art was checked by affected path and against closed/rejected work. GitHub commit histories for `crates/gateway-s3/src/multipart.rs`, `crates/server/src/lib.rs`, and `crates/server/src/multipart.rs` were queried, together with closed PR searches naming those paths and a closed/unmerged multipart search. The merged history contains the gateway split and stub seam; the new adapter and listing paths have no merged history yet, consistent with the stacked prerequisites. The closed/unmerged multipart search returned #647, whose changed-file list touches `crates/server/src/lib.rs` but concerns the rejected segmented-map implementation, not a competing implementation of these two verbs. The brief records the unpublished #508/#669 attempts and their already-settled lessons (`brief.md:213`); the independent query summary is `reviewer-prior-art.json`. [Merged gateway split](https://github.com/getwyrd/wyrd/pull/1149), [rejected segmented-map PR](https://github.com/getwyrd/wyrd/pull/647).

Release fitness remains open independently of the test result. The live tracker reports [#625 open](https://github.com/getwyrd/wyrd/issues/625) and [#633 completed](https://github.com/getwyrd/wyrd/issues/633). This review does not discharge the explicit sequencing requirement in `brief.md:191`, claim a production reaper deployment, or reopen the tracked #1188–#1191 deferrals. No `INTEGRATION.md` was supplied or found in the target; the supplied standing rubric was applied.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1194 (S3 UploadPart and ListParts)

**Bottom line:** I tried to break the fix on 15 fronts and could not break the production
path. The red→green evidence holds, and a mutation run shows the new tests check the specific
behaviour each leg asks for, not just "it no longer answers 501". I found one real test gap (a
surviving mutant), and I have notes on the three T4 blockers, one parity question and the stale
diff-coverage gate.

## Evidence I re-ran

- Copied the post-fix tree (`$PDCA_TARGET`) into scratch, built it, and ran
  `cargo test -p wyrd-server --test s3_multipart_parts`: 21/21 green in 39 s, matching
  `gate-logs/C4-verify.log`. That log's RED leg fails by assertion (`501 NotImplemented`), not by
  a build error, as the brief requires.
- The RED leg alone is weak evidence: every test goes red on the base because both verbs answer
  `501` there. So I applied one production mutant at a time and ran the leg that should catch it:

| Mutant (production change) | Caught by |
|---|---|
| m1: ListParts ignores the session read it takes after the scan (`crates/server/src/multipart.rs:487-490`) | F `an_upload_aborted_while_its_parts_are_read_lists_no_part_set` |
| m2: aws-chunked part stores the raw framing (`crates/gateway-s3/src/multipart.rs:419`), i.e. #669 v1's mutant | both C tests |
| m3: signed digest passed as `Unverified` (`crates/gateway-s3/src/multipart.rs:431-441`) | B |
| m4: copy-source refusal switched off (`crates/gateway-s3/src/multipart.rs:277`) | D |
| m5: target check always passes (`crates/server/src/multipart.rs:587`) | G |
| m6: clock check moved before the state check (`crates/server/src/multipart.rs:389`) | H |
| m7: the part task is aborted when the request drops (`crates/server/src/multipart.rs:397`) | J (drop) |
| m8: quiet-client bound raised to 1 day (`crates/gateway-s3/src/multipart.rs:409`) | E (stall) |
| m9: staging's per-read bound cut to 30 s (`crates/server/src/multipart.rs:232`) | E (slow body) |
| m11: the body's own error no longer handed back as itself (`upload_part_outcome`) | B and both C tests |
| **m10: delete the direct `PartBodyError` match (`crates/gateway-s3/src/error.rs:341-343`)** | **nothing: all 21 pass** |

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/error.rs:341-343` is untested. Leg E's stall
  test sends only an aws-chunked body (`crates/server/tests/s3_multipart_parts.rs:2002`). That
  error reaches `classify` wrapped in `streaming::IncompleteBody`, so it takes the branch at
  `:344-345`. A signed single-shot body or an `UNSIGNED-PAYLOAD` body reaches `classify` with
  `PartBodyError` on top, so it needs `:341-343`. If those lines are deleted, a stalled or
  cut-off signed or unsigned part answers `500 InternalError` and is logged at `error`. That is
  #669 v1's defect ("a stalled client answered 500"), and all 21 tests still pass. The production
  code is right today. In a scratch copy I added three probe tests: a signed body half-sent then
  silent, the same with `UNSIGNED-PAYLOAD`, and an `UNSIGNED-PAYLOAD` body cut short with the
  write half closed. On the real fix they answer `400 RequestTimeout`, `400 RequestTimeout` and
  `400 IncompleteBody`, with no part commit. All three fail under m10. Add at least the signed and
  unsigned stall cases. They run in parallel with the existing E test, so the file still takes
  about 40 s. They pin the claim at `error.rs:260-263` that a quiet client gets `RequestTimeout`
  "in every payload mode".
- NEEDS-HUMAN [impl] — T4 blocker 2 (`crates/gateway-s3/src/multipart_body.rs:114-119`: an
  endless run of empty pieces never reaches the idle-timer arm) cannot happen from the wire today.
  The S3 listener is axum built with only the `http1` feature (`Cargo.toml:114`). hyper 1.13's
  HTTP/1 reader never passes an empty data frame to the body (hyper `src/proto/h1/conn.rs:381-392`).
  So `PartBody` sees empty pieces only in its own unit test. The builder should either record the
  finding as rejected for that reason, or add the one-line hardening: poll the armed `stall` timer
  when an empty piece arrives too. That keeps the bound from depending on hyper's framing if
  HTTP/2 is ever turned on.
- NEEDS-HUMAN [impl] — T4 blocker 1 (`crates/server/src/multipart.rs:606`: `store_topology`
  builds the fleet from `placement(k+m)`, so a drained server cannot be replaced by a spare) is
  exactly what the brief puts out of scope: "the placement topology staging is given, drain
  records included (#1189)". Under the rubric's "Deferrals are settled" rule it should be
  recorded as rejected, citing #1189, not fixed here. The T4 gate shows `0 recorded-rejected`, so
  it stays red until someone records that.
- NEEDS-HUMAN [impl] — T4 blocker 3 (`crates/server/tests/s3_multipart_parts.rs:829`): the SDK
  client turns off stalled-stream protection and sets no operation timeout. The finding is real
  but affects only the test. If the gateway hangs, the SDK-driven tests in A and F hang until
  the CI job's timeout instead of failing at a deadline. The raw-socket helpers are already
  bounded (`HTTP_TIMEOUT`, `PACED_TIMEOUT`). Fix: add an operation timeout of `HTTP_TIMEOUT`
  through `timeout_config` on the SDK config.
- NEEDS-HUMAN [human] — UploadPart never reads the request's declared length. The PUT arm answers
  `411 MissingContentLength` when no length is declared, and `400 EntityTooLarge` before reading
  the body when the declared length is past the ceiling (`crates/gateway-s3/src/dispatch.rs:259-298`).
  The UploadPart arm streams straight into staging (`crates/gateway-s3/src/multipart.rs:391-450`).
  Concrete case: `PUT /b/k?partNumber=1&uploadId=U` with `Content-Length: 5368709120` (a legal
  5 GiB part on AWS) is refused `EntityTooLarge` only after staging has written
  `MAX_PART_CHUNKS` (158) chunks. That is 158 MiB at 1 MiB chunks and about 2.47 GiB at 16 MiB,
  plus erasure overhead, and any signed client can trigger it. A chunked body with no length is
  accepted where PUT answers `411`. This is not a correctness defect: staging still refuses, and
  leg A deliberately tests the staged refusal. But it is a gap against #671's PUT behaviour, and
  the brief does not ask for it. Decide whether it gets a follow-up issue.
- NEEDS-HUMAN [human] — C4-diff-cov is red only because `patch.diff` does not apply on
  `origin/main` (`gate-logs/C4-diff-cov.log`). The bundle sits on #668 (PR #1187, still open) and
  on #1192/#1193, and `main` lacks them. That is a merge-order problem, not evidence against the
  fix, but it means changed-line coverage was never measured. Re-run the gate once those land,
  or point it at the bundle's own base.

## Attacks that did not land

- **The detached part task reads a cut-off body as a clean end** (the server drops the
  connection while the task still owns the body): hyper 1.13 sends an `incomplete` error when its
  dispatcher drops (`SenderDropGuard`, hyper `src/proto/h1/dispatch.rs:575-581`), so `PartBody`
  sees `Torn`, not a clean end. Under `UNSIGNED-PAYLOAD` this would otherwise have committed a
  truncated part.
- **Uppercase hex in `x-amz-content-sha256`**: refused as a mismatch, but PUT compares the same
  way (`crates/server/src/lib.rs:496-497`), so this matches PUT and is not a regression.
- **aws-chunked body whose de-framed length is not `x-amz-decoded-content-length`**: the shared
  decoder enforces the declared length (`crates/gateway-s3/src/streaming.rs:415`, `:642`).
- **A 10,000-part ListParts**: one scan of `psum:` is far below `SCAN_CAP` = 2^20
  (`crates/traits/src/lib.rs:286`).
- **ListParts after the move to `Aborting`**: m1 shows the F test depends on what the post-scan
  read returns, not just on that read happening.
- **Bucket alias and cross-bucket ids**: refused before any store call (G; m5 caught).
- **A slow aws-chunked chunk cut off by staging's own bound**: that bound is `W_SESSION_MILLIS`
  (30 days), and m9 shows the test catches a 30 s value.

No claim in `check-gates.json` is wrong. The only overstatement is the C4-verify line "21
test(s) ran red": it is true but trivially so (everything is `501` on the base). The mutation
table above is the evidence that the legs are specific.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_body.rs:114`: Ready empty pieces bypass the idle deadline. This arm returns them without arming or polling `stall`; only `Poll::Pending` checks the timer. A source that stays ready with empty pieces therefore never produces the promised 30-second `RequestTimeout`, even if a previously armed deadline has expired. Core's fallback body deadline is now the much longer session-residency ceiling (`crates/server/src/multipart.rs:232`). Check the idle deadline on empty results too, preserving the rule that only nonempty bytes reset it. Extend the paused-time test at `crates/gateway-s3/src/multipart_body.rs:195` to cover ready empty results past the deadline; its current delayed source reaches `Pending` and misses this case.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_parts.rs:829`: The new SDK client disables stalled-stream protection and configures no read or operation timeout. Its `.send().await` calls and paginator waits (for example `crates/server/tests/s3_multipart_parts.rs:840` and `crates/server/tests/s3_multipart_parts.rs:2153`) have no enclosing deadline, so a gateway regression that stops responding can hang this suite instead of producing a bounded failure. Configure an SDK operation timeout or bound these awaits with the existing `HTTP_TIMEOUT`; the raw TCP helpers already apply that bound.

No additional reuse, simplification, or efficiency findings. The topology limitation at `crates/server/src/multipart.rs:612` is explicitly deferred to #1189 in the brief and is not re-raised.

Reviewed statically against the target source and frozen gate evidence; no tests were rerun. The frozen CI and 21-test red-to-green checks passed; diff coverage was not measured because the patch did not apply on origin/main.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: chunk data, metadata/namespace and commit integrity, leases, and audit events; Internet → S3 gateway (L1) → metadata/chunk storage, upload-target isolation, and the staging/reaper lease handoff (§14.1–§14.2).

- Hardening — `crates/gateway-s3/src/multipart_body.rs:114`: an always-ready stream of empty pieces returns before the idle timer is armed or polled; only `Poll::Pending` reaches that check (`:129`). Thus the wrapper does not enforce its no-byte deadline for every stream it accepts. The empty-piece test at `crates/gateway-s3/src/multipart_body.rs:195` includes pending intervals and misses this case. Arm/check the deadline when empty pieces arrive too, with a regression asserting timeout despite continued empty results. This concerns §14.4 Gateway denial of service and §14.5 Write-path DoS / resource exhaustion; §14.6 calls for the corresponding refusal assertion. Scope: `Cargo.toml:114` configures Axum for HTTP/1 only, so this review has not established Internet reachability of the empty-piece bypass; this is a hardening note, not a demonstrated remote vulnerability.

No other security findings. The reviewed paths preserve target binding, payload verification before part commit, fail-closed reaper/clock checks, and settlement of commits after request cancellation. The new tests assert that refused requests leave committed parts unchanged. No threat-model wording update is required by these changes. The brief's tracked deferrals are not reopened.

Reading review only: no builds or tests run. Frozen evidence reports CI and all 21 multipart integration tests passing; diff coverage was not measured, and the separate batch-review gate remains failed. This advisory does not determine acceptance.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Bound the SDK test requests and paginator waits so a server response regression fails the suite instead of hanging it; stalled-stream protection is disabled without an operation/read deadline; `target/crates/server/tests/s3_multipart_parts.rs:829`, `target/crates/server/tests/s3_multipart_parts.rs:2153`, `target/AGENTS.md:196`.
- [ ] Validation — fitness-to-purpose — Approve fitness of this gated partial feature only after the release dependency is discharged: #625 remains open, and loopback tests do not satisfy the brief's requirement that #625 and #633 be merged before ready/merge; `brief.md:191`, `target/docs/design/architecture/06-runtime-view.md:104`.
- [ ] `crates/gateway-s3/src/error.rs:341-343` is untested. Leg E's stall test sends only an aws-chunked body (`crates/server/tests/s3_multipart_parts.rs:2002`). That error reaches `classify` wrapped in `streaming::IncompleteBody`, so it takes the branch at `:344-345`. A signed single-shot body or an `UNSIGNED-PAYLOAD` body reaches `classify` with `PartBodyError` on top, so it needs `:341-343`. If those lines are deleted, a stalled or cut-off signed or unsigned part answers `500 InternalError` and is logged at `error`. That is
- [ ] T4 blocker 2 (`crates/gateway-s3/src/multipart_body.rs:114-119`: an endless run of empty pieces never reaches the idle-timer arm) cannot happen from the wire today. The S3 listener is axum built with only the `http1` feature (`Cargo.toml:114`). hyper 1.13's HTTP/1 reader never passes an empty data frame to the body (hyper `src/proto/h1/conn.rs:381-392`). So `PartBody` sees empty pieces only in its own unit test. The builder should either record the finding as rejected for that reason, or add the one-line hardening: poll the armed `stall` timer when an empty piece arrives too. That keeps the bound from depending on hyper's framing if HTTP/2 is ever turned on.
- [ ] T4 blocker 1 (`crates/server/src/multipart.rs:606`: `store_topology` builds the fleet from `placement(k+m)`, so a drained server cannot be replaced by a spare) is exactly what the brief puts out of scope: "the placement topology staging is given, drain records included (#1189)". Under the rubric's "Deferrals are settled" rule it should be recorded as rejected, citing #1189, not fixed here. The T4 gate shows `0 recorded-rejected`, so it stays red until someone records that.
- [ ] T4 blocker 3 (`crates/server/tests/s3_multipart_parts.rs:829`): the SDK client turns off stalled-stream protection and sets no operation timeout. The finding is real but affects only the test. If the gateway hangs, the SDK-driven tests in A and F hang until the CI job's timeout instead of failing at a deadline. The raw-socket helpers are already bounded (`HTTP_TIMEOUT`, `PACED_TIMEOUT`). Fix: add an operation timeout of `HTTP_TIMEOUT` through `timeout_config` on the SDK config.
- [ ] UploadPart never reads the request's declared length. The PUT arm answers `411 MissingContentLength` when no length is declared, and `400 EntityTooLarge` before reading the body when the declared length is past the ceiling (`crates/gateway-s3/src/dispatch.rs:259-298`). The UploadPart arm streams straight into staging (`crates/gateway-s3/src/multipart.rs:391-450`). Concrete case: `PUT /b/k?partNumber=1&uploadId=U` with `Content-Length: 5368709120` (a legal 5 GiB part on AWS) is refused `EntityTooLarge` only after staging has written `MAX_PART_CHUNKS` (158) chunks. That is 158 MiB at 1 MiB chunks and about 2.47 GiB at 16 MiB, plus erasure overhead, and any signed client can trigger it. A chunked body with no length is accepted where PUT answers `411`. This is not a correctness defect: staging still refuses, and leg A deliberately tests the staged refusal. But it is a gap against #671's PUT behaviour, and the brief does not ask for it. Decide whether it gets a follow-up issue.
- [ ] C4-diff-cov is red only because `patch.diff` does not apply on `origin/main` (`gate-logs/C4-diff-cov.log`). The bundle sits on #668 (PR #1187, still open) and on #1192/#1193, and `main` lacks them. That is a merge-order problem, not evidence against the fix, but it means changed-line coverage was never measured. Re-run the gate once those land, or point it at the bundle's own base.
- [ ] `crates/gateway-s3/src/multipart_body.rs:114`: Ready empty pieces bypass the idle deadline. This arm returns them without arming or polling `stall`; only `Poll::Pending` checks the timer. A source that stays ready with empty pieces therefore never produces the promised 30-second `RequestTimeout`, even if a previously armed deadline has expired. Core's fallback body deadline is now the much longer session-residency ceiling (`crates/server/src/multipart.rs:232`). Check the idle deadline on empty results too, preserving the rule that only nonempty bytes reset it. Extend the paused-time test at `crates/gateway-s3/src/multipart_body.rs:195` to cover ready empty results past the deadline; its current delayed source reaches `Pending` and misses this case.
- [ ] `crates/server/tests/s3_multipart_parts.rs:829`: The new SDK client disables stalled-stream protection and configures no read or operation timeout. Its `.send().await` calls and paginator waits (for example `crates/server/tests/s3_multipart_parts.rs:840` and `crates/server/tests/s3_multipart_parts.rs:2153`) have no enclosing deadline, so a gateway regression that stops responding can hang this suite instead of producing a bounded failure. Configure an SDK operation timeout or bound these awaits with the existing `HTTP_TIMEOUT`; the raw TCP helpers already apply that bound.
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- [ ] **ListParts promises an unachievable response-time state guarantee.** `brief.md:61-63` requires `404` whenever the session becomes `Aborting` after the first read but before the answer. A final re-read still permits an abort between that read and sending the response. The target's `crates/traits/src/lib.rs:1275-1284` guarantees an observation instant for each read/scan, not protection through response delivery; `crates/core/src/multipart/answers.rs:582-589` judges only the supplied state. Revise F to name the observation point and require the test wrapper to commit the abort before the post-scan session read. The literal broader promise would require additional synchronization absent from Scope.
- [ ] **The no-staging promises have an oracle that permits staging.** D and G (`brief.md:45-49`, `:64-69`) check the refusal and unchanged ListParts, while the invariant (`:114-116`) requires copy and wrong-target requests to write nothing. Core reserves before consuming the body (`crates/core/src/multipart/stage.rs:1521-1526`), and stopped staging retains its reservations/owned records (`:619-620`), without committing a listed part. An implementation that stages and then refuses can therefore satisfy these prescribed observations. Require zero metadata commits and zero fragment writes after a pre-request mark for these cases, extending H's existing no-commit oracle.
- [ ] **Leg C does not prove its claimed reader-lifetime property.** `brief.md:173-175` says C proves that the decoder reader stops when staging does, but C (`:38-44`) observes only HTTP answers, ETags, and listed parts. None observes reader termination after consumer cancellation or early refusal. This distinction exists in the target: `crates/gateway-s3/src/streaming.rs:204-210` spawns a reader that notices receiver loss only after `next_chunk()` returns; staging can stop before consuming the body (`crates/core/src/multipart/stage.rs:2104-2106`). Either add an observable reader-drop/termination assertion through the UploadPart path or explicitly delegate that proof to #1192 and remove the unsupported claim about C.
- [ ] **The prescribed salvage inputs do not resolve.** `brief.md:186-194` directs Do to salvage the prior test harness and tests from `results/issue_669/s3_multipart_parts.rs` and references `results/issue_669/iteration-v2/patch.diff`. Neither path exists in the supplied cwd or target. With “Do reads ONLY this file” (`:3`), the plan leaves an unavailable implementation input implicit. Replace these instructions with self-contained requirements, or identify and supply the exact artifacts through the permitted input mechanism; their contents and claimed prior review cannot be assumed from this bundle.
- [ ] size backstop — this slice is behaving oversized: production logic is 168 KB, tests 116 KB (threshold 150 KB of logic); patch touches 19 production file(s), 6 test file(s) (threshold 15 production files). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): No production bug found; the design fits. Rebuild to clear the red T4 batch-review gate and two test gaps. Keep the slice as is (size backstop is inflated by doc paragraph rewrites; new production code is ~70 KB, inside the brief's guide). - s3_multipart_parts.rs:829: give the SDK client an operation timeout (HTTP_TIMEOUT via timeout_config) so SDK sends and paginator waits fail at a deadline instead of hanging; keep enough room for the slow-body leg E test. - Add leg E stall tests for a signed single-shot body and an UNSIGNED-PAYLOAD body that go silent mid-body -> 400 RequestTimeout, no part committed. They pin gateway-s3 error.rs:341-343 (the direct PartBodyError match); deleting those lines currently passes all 21 tests (#669 v1's "stalled client answered 500"). - multipart_body.rs:114: poll the armed stall timer on ready empty pieces too (only non-empty bytes reset it), with a unit test of ready empty pieces past the deadline. - Record the store_topology / spare-server finding (crates/server/src/multipart.rs:612) as rejected in review-rejected.md, citing #1189 (out of scope per the brief).
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
