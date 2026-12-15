# Result — issue 670 / multipart-complete

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: after #669 a client can stage parts but cannot publish them: Complete answers
  #667's `501 NotImplemented` (`crates/server/src/lib.rs:849`). Objects over 5 GB are
  impossible, and `aws s3 cp` / boto3, which switch to multipart above about 8 MB, fail on
  ordinary large uploads (issue #508's headline). Nothing stops a gateway on a restored metadata
  image from publishing over reclaimed bytes while the post-restore pass is incomplete.
- Success criterion: the four existing suites Scope lists pass with Complete's rows migrated,
  and the NEW file `crates/server/tests/s3_multipart_complete.rs` passes, with
  the gateway served in-process through `wyrd_server::cli::serve_s3` over
  `RedbMetadataStore::in_memory`, a retained store handle, a lowered `with_chunk_size`, and
  `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true` except where (G) says. Every answer is **exact status
  + exact S3 code**:
  - **(A) The round trip.** `create_multipart_upload` → `upload_part` × N out of order, at least
    one non-final part not a whole multiple of the chunk size → `complete_multipart_upload`
    succeeds, and a GET returns the object **byte-identical** to the parts concatenated in
    part-number order. The returned ETag is `lowercase_hex( SHA-256( d₁ ‖ … ‖ d_N ) ) + "-" + N`
    over the **raw 32-byte** digests, in ascending part-number order, over exactly the parts
    named, quoted, **never MD5** (ADR-0047). The test computes it from the part bodies.
  - **(B) aws-cli v2's body is accepted.** A Complete body whose `<Part>` elements carry
    `ChecksumCRC32` / `ChecksumCRC32C` / `ChecksumSHA1` / `ChecksumSHA256` children (what
    aws-cli v2's default integrity protections send) completes as (A). The rejected monolith
    answered `400 MalformedXML` here and failed its own 8 GB case.
  - **(C) The answer table for Complete.** An identical Complete retry inside the tombstone
    window → `200` with the recorded ETag. A Complete reusing the upload id with a **different**
    part list → `404 NoSuchUpload` (the `complete_fingerprint` rule). A part list naming an
    unstaged part → `400 InvalidPart`; out of order → `400 InvalidPartOrder`; both **without
    publishing** (GET of the key answers what it answered before). A non-final part under 5 MiB
    → `400 EntityTooSmall`, nothing published, and the upload stays usable (a Complete naming
    parts of legal size then publishes). The check is the S3 layer's alone (Scope); also a part
    replaced by a smaller one after an earlier, valid listing → `400 EntityTooSmall`. Core and
    the seam keep no minimum: the same too-small part list sent straight to the gateway's own
    `complete_multipart_upload` (no S3 request) publishes. A body that is not well-formed XML → `400 MalformedXML`; a body over
    the size cap → `400 MalformedXML` without being read unbounded (*Protocol input*,
    `../wyrd/AGENTS.md`). An `aws-chunked` Complete body whose decoded length differs from its
    `x-amz-decoded-content-length` is refused (the v7 batch found it unchecked). Complete after
    Abort → `404 NoSuchUpload`. **A `Completing` session** (planted as canonical bytes over staged
    parts; `0016:976`): an identical Complete, and a Complete naming a part outside the frozen set,
    each → `409 OperationAborted` (forwarded; core's state answer comes first,
    `crates/core/src/multipart/complete.rs:1084-1086` on `20d7937`). The one cell where the S3
    layer answers before the state: a list that matches the frozen set and names a non-final part
    under 5 MiB → `400 EntityTooSmall`, nothing published, the session still `Completing`. The
    listing carries no state (`MultipartListPartsAnswer::Listed`,
    `crates/gateway-core/src/lib.rs:661`), and the minimum is the S3 layer's request validation,
    which runs before Complete is called, as `MalformedXML` and (C2)'s refusals do. (**For
    sign-off:** 0016's table answers `409` to every Complete on a `Completing` session.)
  - **(C2) The body is authenticated before Complete is called.** The verifier reads no body and
    leaves that to its caller (`crates/gateway-s3/src/sigv4.rs:395-399`), and no prerequisite does
    it for this verb. Match on the payload mode exhaustively, as DeleteObjects does
    (`crates/gateway-s3/src/lib.rs:2426-2459` on f54db83), so no mode can be added that skips
    the check. Unlike DeleteObjects, which refuses every streaming body, this verb accepts
    **signed** `aws-chunked`, whose chunk signatures do prove the body. A swapped part list
    publishes the wrong object, so a body nothing authenticates is refused. Each refused case
    publishes nothing, and GET of the key answers what it answered before. Exact fixtures and
    answers:
    - **Signed** (`x-amz-content-sha256` is the hex digest): a hand-signed request whose XML is
      then replaced by another valid part list → **`400 XAmzContentSHA256Mismatch`**, and the
      session stays `Open`. The original XML then publishes.
    - **Signed `aws-chunked`** (`STREAMING-AWS4-HMAC-SHA256-PAYLOAD`, and its `-TRAILER` form
      with `x-amz-trailer: x-amz-checksum-crc32`): a tampered chunk → `403
      SignatureDoesNotMatch`; a wrong trailer checksum → `400 BadDigest` (`streaming::decode`
      and its mapping, `lib.rs:4012-4038` on f54db83).
    - **Nothing authenticates the body → `400 InvalidRequest` from this verb's own arm, before
      the body is parsed:** (i) `UNSIGNED-PAYLOAD`; (ii) `STREAMING-UNSIGNED-PAYLOAD-TRAILER`
      with `x-amz-trailer: x-amz-checksum-crc32` and a correct trailer (an unsigned checksum
      proves no sender); (iii) the same with the declared trailer never sent. (**For
      sign-off:** real S3 accepts (i) and (ii).)
    - **Not this verb's answer:** `STREAMING-UNSIGNED-PAYLOAD-TRAILER` with **no**
      `x-amz-trailer` header is refused by the shared verifier before dispatch, `403
      AuthorizationHeaderMalformed` (`sigv4.rs:568-571`, answered at `lib.rs:1922-1943`). Assert
      that answer and that nothing publishes; do not change shared authentication to turn it
      into a `400`.
  - **(D) Publication and accounting, by deadline.** After Complete and its bounded drain (poll
    the store through `MetadataStore::scan` to a deadline, never sleep), the session record is
    `Completed` (a tombstone; deleting it is #625's `W_tombstone`), the `part:` / `psum:` records
    of the published parts are gone, and no `orphan:` record exists for any published chunk. A
    Complete over an existing object orphan-marks the **prior** generation's chunks. **Do NOT
    assert that Complete releases admission capacity:** `mpuctl.count` counts tombstones and is
    decremented only in the terminal delete after `W_tombstone` (`0016:348`, `:966-968`,
    `:2029-2031`). A test expecting it would contradict the identical-retry rule in (C).
  - **(E) Target and alias.** With a live upload `U` with staged parts on `/b/k` and a second
    bucket `b2`: Complete naming `U` on `/b/other` and `/b2/k` → `404 NoSuchUpload`, nothing
    published there, and a Complete on `/b/k` then publishes. On a live upload at `/b/a/k`,
    Complete on `/b%2Fa/k` → `400 InvalidBucketName` and nothing published.
  - **(F) The restored image: the guarantee is the deployment order, and the gate is defence in
    depth.** #810's record (`FenceGeneration` under `MPUFENCE_KEY`,
    `crates/core/src/multipart.rs:1178`, `:2016-2060`) cannot tell this restore's completion from
    one the image carried, because a restore rewinds it too, so it cannot be the guarantee. The
    gate: while the record is **present and not complete**, every one of the six multipart verbs
    answers `503 ServiceUnavailable` (code `ServiceUnavailable`, `<Message>` naming the
    condition), and ordinary `PutObject` / GET / DELETE are unaffected. Record **absent**, or
    `complete: true`: the verbs serve. Plant each of the three cases as canonical record bytes
    and assert all six verbs, status and code. Read the record and nothing else: write no
    generation counter, add no restore-scoped signal, and do not infer completion from session
    states.
  - **(G) Complete is behind #668's gate.** With the variable unset, Complete answers `503
    ServiceUnavailable` naming `WYRD_S3_MULTIPART_REAPER_DEPLOYED`. Serialise every gateway start
    in this file behind one file-local lock across `set_var` and the start, or put this leg in a
    second NEW binary and list it in `Test file`; say which.
  - **(H) Complete is never dropped once it may have committed.** The adapter call into #658's
    Complete runs to its end after the request is gone; no timeout wraps it; its in-doubt error,
    **and its stopped error (a fence it holds and could not release; #658's brief)**, answer
    `500 InternalError`, never a protocol answer, logged with the upload id. Test it at the
    adapter boundary through `MultipartGateway::complete_multipart_upload`, with the held-commit
    wrapper #668's test uses (copy it). Hold Complete's fence commit, drop the future, then two runs:
    - **(H1) The whole operation outlives the caller.** Release by applying the batch and answering
      plain `Committed`, with every later commit passing. Within a deadline the session decodes
      `Completed` and GET returns the expected object byte-identical. An adapter that keeps only
      the held commit alive leaves the session `Completing` and fails here.
    - **(H2) An unknown fence stays in doubt.** Release by applying the batch and answering
      `CommitUnknownResult { may_still_commit: false }`. An unknown initial fence never proves
      ownership (#1010, G5), so nothing publishes: assert the drop guard, a read of `mpu:<id>` logged
      after the release, no `seg:` record, no flip, and the session still `Completing@E+1` for the
      reaper. If your base behaves otherwise, report it rather than adjust the test. Over the
    wire, with every commit answered `may_still_commit: true` unapplied, Complete answers `500
    InternalError`.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: replace the Complete body of the composition-root impl
  (`crates/server/src/lib.rs:799-890`) with a call into #658's Complete, spawning the post-Complete
  drain with #659's functions; the target check; the in-doubt and stopped answers and the
  cancellation ownership; the restored-image gate (F), applied at #668's gate point so it covers
  all six verbs. In `crates/gateway-s3/src/lib.rs`: replace #667's Complete `501` arm with
  dispatch; the `CompleteMultipartUpload` request grammar (tolerating `Checksum*` children,
  size-capped, decoded-length enforced, authenticated as (C2) says before Complete is called) and
  the `CompleteMultipartUploadResult` body. Docs:
  Complete in `docs/design/architecture/06-runtime-view.md`, **and the deployment-order
  requirement**: after a metadata restore, the post-restore pass runs before any gateway is
  re-enabled, with the reason the gate cannot replace it. Capability matrix: if
  `crates/validate/src/matrix.rs` is on your base, move the Complete row as #668 moved its rows,
  and update the exact-row assertion. **The minimum part size (`EntityTooSmall`), assigned
  here, to the S3 layer only.** It is an S3 rule, not Wyrd's: 0016 sets no minimum, and core and
  the seam must not learn one. No change to core (`crates/core/src/multipart/complete.rs`,
  `InvalidPart` at `crates/core/src/multipart.rs:5239-5248`) or to the seam's vocabulary
  (`MultipartInvalidPart`, `crates/gateway-core/src/lib.rs:480-487`). The check lives in
  `crates/gateway-s3`, in Complete's own arm, after the body is parsed and before
  `complete_multipart_upload` is called, using the seam call that already reports part sizes:
  `list_parts` (`crates/gateway-core/src/lib.rs:812`, `ListedPart::size` at `:583-593`). Rule:
  if the list the client named is strictly ascending and every named part appears in the
  listing with the ETag the client named, then any named part other than the last whose listed
  size is below 5 MiB (5,242,880 bytes) answers `400 EntityTooSmall` and Complete is not
  called. Any other list (a part missing, a different ETag, out of order) goes to Complete
  unchanged, so core's existing answer stands. If `list_parts` refuses (for example
  `NoSuchUpload` on a `Completed` upload, `crates/core/src/multipart.rs:5633-5641`), skip the
  check and send the Complete as is: an identical retry is then still answered from the
  tombstone with `200`. If `list_parts` fails with an error, answer as the S3 layer answers any
  seam error. **What the rule guarantees, and its one gap.** For a list the check matched, it is
  exact: core publishes only a part whose recorded digest
  equals the ETag the client named (`complete.rs:1136`), and the same ETag means the same bytes,
  so the size read by the S3 layer is the size of any part Complete could publish. A part
  replaced between the listing and Complete changes its ETag, and core refuses it as
  `InvalidPart`. For a list the check did **not** match (a named part missing,
  or listed with another ETag), it is not exact. Core validates against the part set its fence
  froze (`crates/core/src/multipart/complete.rs:1146-1160` on `20d7937`; module doc `:4-16`), so
  an UploadPart of the same upload that commits between the S3 layer's listing and core's fence
  can make the list match, and that Complete publishes with a non-final part under 5 MiB.
  **Accepted here, not fixed:** only a writer of the same upload can do it, racing its own
  Complete with a part whose SHA-256 it named in advance; the result is an object Wyrd's model
  allows (0016 sets no minimum, and (C) shows the seam publishes such a list). Closing it would
  need the S3 layer to refuse every unmatched list itself, which puts `InvalidPart` ahead of the
  state answer for every `Completing` session, or a seam change, which this brief rules out.
  Document the gap in `06-runtime-view.md` beside the rule; no leg asserts it. (**For sign-off.**)
  Cost: one extra part-set read per Complete. **Existing assertions
  this change contradicts, migrated here**, on #669's assembled base (#668 and #669 migrated
  only their own verbs). Each suite must pass afterwards. Only the Complete rows' expected answer
  changes: none of these suites declares the reaper, so the gate refuses Complete with `503
  ServiceUnavailable` naming the variable, before the body is read. Every protection stays.
  Line numbers are f54db83's; re-locate them:
  - `crates/server/tests/s3_multipart_routing.rs`: the CompleteMultipartUpload row of
    `well_formed_multipart_shapes_answer_501_naming_the_operation` (`:703-720`).
  - `crates/server/tests/multipart_gateway_seam.rs`: leg 1's own assertions on the real adapter
    (`:109-111`): `complete_multipart_upload` with the malformed id `u` answers
    `Refused(NoSuchUpload)`. In `every_multipart_form_still_answers_501_without_entering_the_seam`
    (`:389-403`) every form now answers `503`, and both counters stay `0`; rename it to say so.
  - `crates/gateway-s3/src/tests/routing.rs` (on `20d7937`, `:714`; it was in `lib.rs` on f54db83), unit test `the_router_answers_each_query_route_and_reaches_no_write`
    (`:5705-5716`): any Complete row; the "a `501` names its selector" check moves to a
    non-multipart row (no multipart verb answers `501` any more).
  - `crates/validate/tests/s3_client_smoke_verbs.rs`: the `CompleteMultipartUpload` probe case
    (`:1110-1122`).
  / out of scope: the ETag computation, fingerprint,
  tombstone and drain themselves (#658, #659); the reaper and `W_tombstone` (#625); the operator
  exit (#633); leg E's telemetry (#668); a restore-scoped signal (no issue; the human may file
  one); the trait's methods and `MultipartRefusal` arms (no new arm unless #668 added one for a
  gateway-side `503`, in which case reuse it; no seam vocabulary change);
  any part-size rule in core or the seam (the 5 MiB minimum is the S3 layer's alone);
  single-PUT behaviour; any file under `docs/design/adr/` or `docs/design/specs/`; any edit to
  0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (16 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 129 mutants tested in 20m: 29 missed, 60 caught, 40 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.25s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

CompleteMultipartUpload and restored-image gating pass the independent red→green replay; two rubric defects and one clock-test gap still need builder iteration.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Publication, authentication, cancellation, and restore behavior have falsifiable acceptance criteria; the explicitly accepted compatibility departures remain sign-off decisions (`brief.md:24`, `brief.md:52`, `brief.md:68`, `brief.md:166`). |
| C2 Reproduction (red pre-fix) | PASS | With the fix stashed and the new test retained, all 16 tests compiled and failed assertions, principally on the former 501 response; this is behavioral red, not a build failure (`reviewer-evidence/red.log:153`). |
| C3 Change | PASS | The previously unavailable Complete reaches the existing protocol through the composition root, with the S3-only rules kept outside core and the seam; the changed source was restored byte-for-byte after replay (`crates/server/src/lib.rs:927`, `crates/gateway-s3/src/multipart_complete.rs:176`, `reviewer-evidence/red-green.log:35`). |
| C4 Verification (red→green) | PASS | The restored fix independently passes all 16 acceptance tests and the affected supporting suites; the frozen coverage failure concerns its remote base and establishes no patch failure (`reviewer-evidence/green-restored.log:25`, `reviewer-evidence/checks-2.log:199`, `gate-logs/C4-diff-cov.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Prove that retirement stamps preserve the reader grace window — the test checks orphan keys but discards their values, and constant-epoch clock mutations survived (`crates/server/tests/s3_multipart_complete.rs:2116`, `crates/server/src/multipart.rs:1114`, `gate-logs/C5-mutants.log:40`). |
| T1 Structure | PASS | Protocol and backend dependencies remain separated; restore access crosses a narrow composition-installed trait, and the drain reuses existing retirement steps (`crates/gateway-s3/src/lib.rs:166`, `crates/server/src/cli/s3_role.rs:411`, `crates/custodian/src/retirement.rs:824`). |
| T2 Shape | FAIL | Complete can serialize a malformed ETag supplied through its public string-valued seam; XML escaping does not satisfy the required entity-tag validation (`crates/gateway-s3/src/multipart_complete.rs:420`, `crates/gateway-core/src/lib.rs:611`, `AGENTS.md:185`). |
| T3 Runtime | FAIL | Post-publication cleanup has no retained task owner, so dropping the serving gateway cannot cancel this helper as the rubric requires (`crates/server/src/multipart.rs:1082`, `AGENTS.md:196`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the #625 landing obligation and unavailable full #508 v2/v7 dispositions — all 20 affected paths were searched in main history and closed PRs, but #625 remains open and published summaries do not settle the omitted records (`reviewer-evidence/prior-art.json:2`, `brief.md:226`, `brief.md:248`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Give the cleanup helper a service lifetime and validate Complete's response ETag — these are fixable rubric violations; preserve the separately required cancellation immunity of the committing Complete (`crates/server/src/multipart.rs:478`, `crates/server/src/multipart.rs:1082`, `crates/gateway-s3/src/multipart_complete.rs:420`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Eduard Ralph must establish the default-client 8+ GB round trip and accept the documented compatibility/deployment limits — real AWS CLI transfer and restore deployment ordering were not exercised, so current evidence rests on in-process tests (`brief.md:229`, `brief.md:52`, `brief.md:68`, `brief.md:166`, `docs/design/architecture/06-runtime-view.md:69`). |

Three builder-fixable concerns remain. These findings are advisory; the deterministic gate results retain their own authority. Source citations below resolve in the supplied `$PDCA_TARGET`, whose disposable base is `8b7dcf7` (snapshot of `531046abbfa8a0428d51146eb5d6e96c842a99f0`). No implementation changes were made.

1. **Own the post-publication helper through shutdown.** `drain_after` discards the `JoinHandle` at `crates/server/src/multipart.rs:1082`; the task retains metadata and can continue issuing retirement work after the serving future is gone. Its step budget does not provide cancellation on owner drop. Retain ownership at the gateway/service lifetime and cancel the optional cleanup when that owner ends, with an appropriate shutdown test. The durable ledger already leaves unfinished work to the custodian (`crates/server/src/multipart.rs:1067`). This finding does **not** apply to the committing Complete task: its survival after request cancellation is expressly required and independently tested.

2. **Apply the existing entity-tag validator at Complete's response boundary.** `complete_result` quotes and XML-escapes every `MultipartPublication.etag` without validating its grammar (`crates/gateway-s3/src/multipart_complete.rs:420`). The real adapter derives a valid typed core ETag (`crates/server/src/multipart.rs:1055`; `crates/core/src/multipart/answers.rs:64`), so the supplied production adapter's happy path is sound. The public seam nevertheless accepts arbitrary strings. ListParts already handles the same boundary using `etag_header` (`crates/gateway-s3/src/multipart_listing.rs:264`, `crates/gateway-s3/src/object.rs:672`). Reuse that behavior and add a response-boundary test for malformed seam values. This is a static public-seam finding, not a reproduced corruption from the production adapter.

3. **Assert retirement timestamps, not only mark membership.** The strengthened retirement test now correctly names every discarded fragment, but `.map(|(key, _)| key)` drops all mark values (`crates/server/tests/s3_multipart_complete.rs:2121`). The frozen mutation run reports that replacing the new `AccessClock` with either zero or one survives (`gate-logs/C5-mutants.log:40`). Those timestamps start the grace window (`crates/core/src/metadata/orphan.rs:102`); a regression could therefore make newly retired bytes immediately old enough for collection. Decode the marks newly created by Complete and bound their stamps with wall-clock readings around publication/drain. The production clock currently delegates correctly; this is an inadequate regression oracle, not a claim that today's stamps are wrong.

Independent verification exercised **305 tests**, all passing with the patch: 16 new Complete tests; 130 gateway-S3 unit tests; 7 gateway-seam and 11 multipart-routing tests; 30 capability-matrix, 58 client-smoke-verb, and 53 loopback tests. Commands and results are in `reviewer-evidence/checks-0.log:1`, `reviewer-evidence/checks-1.log:1`, and `reviewer-evidence/checks-2.log:1`. The stash replay restored every changed source hash (`reviewer-evidence/red-green.log:35`). Formatting, typos, docs lint, and the 100-page render/link audit passed (`reviewer-evidence/scanners.log:1`). Conformance, the statics scanner, and the real repository guards passed (`reviewer-evidence/checks-3.log:2`, `reviewer-evidence/checks-4.log:4`, `reviewer-evidence/checks-5.log:17`). `ci-dry-run` executes those guards; it does not rerun full workspace clippy/build/tests.

The remaining frozen evidence was read and adjudicated as follows:

- **C4-ci and host-tikv: PASS on the captured evidence.** The full CI log includes actual typos/docs, compilation, tests, conformance, and DST execution, ending successfully (`gate-logs/C4-ci.log:5738`). Both TiKV feature-check commands completed (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`). Those broad runs were not independently repeated; the narrower independent runs above are distinguished from them.
- **C4-diff-cov: measurement unavailable, not a patch defect.** The wrapper failed to apply the patch to its `origin/main` before measuring anything (`gate-logs/C4-diff-cov.log:10`). The supplied assembled target compiles and passes; no coverage percentage or C4 compilation failure can be inferred from that log.
- **C5-mutants: advisory FAIL recorded.** The log reports 129 tested, 29 missed, 60 caught, and 40 unviable (`gate-logs/C5-mutants.log:42`). The mutation campaign was not repeated. The clock gap above is independently grounded in the test source. Other survivors are not automatically separate defects: the independently passing server tests explicitly exercise several wire behaviors whose mutants the campaign missed, and its log does not identify the selected tests.
- **T4-batch-review: two distinct concerns retained, one declined.** The four records include the same detached-drain concern twice; that concern and ETag validation are retained above (`gate-logs/T4-batch-review.log:13`). The checksum complaint is declined against the explicit tolerance requirement (`brief.md:32`) and the published [#508 disposition](https://github.com/getwyrd/wyrd/issues/508#issuecomment-5080780029), which permits tolerance without claiming verification. The parser documents that posture (`crates/gateway-s3/src/multipart_complete.rs:35`). Requiring additional checksum semantics here would reopen that scope decision.
- **T4-contribution: N/A.** The PR description is absent by design at Check; the substantive artifact audit reruns at publish (`gate-logs/T4-contribution.log:10`). No human clearance is needed for this deferred row.

Earlier iteration concerns are discharged where the current source supplies the missing evidence: exact orphan-position membership (`crates/server/tests/s3_multipart_complete.rs:2130`), corrupt/read-failing restore records (`:2306`), segmented H2 input and completed-task observation (`:2461`, `:2595`), state-ordered malformed ETags (`:1883`), and the stale building-block description (`docs/design/architecture/05-building-block-view.md:252`). The explicit #1191 body-deadline and #660 DST deferrals remain settled (`crates/gateway-s3/src/multipart_complete.rs:238`, `crates/custodian/src/retirement.rs:776`). The symptom-guard smell test does not trigger: this patch supplies the missing operation; its restore gate implements the specified deployment condition rather than masking an eager capability failure.

Human sign-off still owes three decisions:

- **Default-client compatibility and deployment fitness.** Run the brief's real transfer against a deployed stack with an operating reaper and `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`. The actual CLI transfer was not exercised; the installed CLI reports 2.31.35, while the brief names 2.36.1. Use the intended version/default settings and an actual file larger than 8 GB. For an existing source file and disposable destination, run:

  ```sh
  aws --version
  aws --endpoint-url "$S3_ENDPOINT" s3 cp "$SOURCE_8GB" "s3://$S3_BUCKET/issue-670-signoff"
  aws --endpoint-url "$S3_ENDPOINT" s3 cp "s3://$S3_BUCKET/issue-670-signoff" "$SIGNOFF_DIR/roundtrip.bin"
  sha256sum "$SOURCE_8GB" "$SIGNOFF_DIR/roundtrip.bin"
  cmp "$SOURCE_8GB" "$SIGNOFF_DIR/roundtrip.bin"
  ```

  Record the commands, matching hashes, and Complete's payload mode without recording credentials. A mode refused by C2 requires a compatibility decision, not a silent relaxation. Also confirm the restore runbook keeps gateways disabled until the post-restore pass finishes: the fence record can itself be rewound by restore (`docs/design/architecture/06-runtime-view.md:69`). Typos and docs-renderer dependencies were exercised successfully here.

- **Accept the explicitly documented protocol departures.** Decide whether refusing unsigned Complete bodies, returning `EntityTooSmall` ahead of `OperationAborted` for the specified matching Completing list, and accepting the same-writer unmatched-list size race are suitable for this release (`brief.md:52`, `brief.md:68`, `brief.md:166`). Tests support the promised cases; they cannot decide compatibility policy.

- **Resolve release sequencing and unpublished prior art.** Path-based main-history and closed-PR searches ran for every changed file; their bounded results are saved in `reviewer-evidence/prior-art.json:17`. The published #508 issue/comments explain the split and tolerance posture, but the full referenced v2/v7 review artifacts are not supplied (`reviewer-evidence/tracker-context.json:2`). [#633](https://github.com/getwyrd/wyrd/issues/633) is closed with its children done; [#625](https://github.com/getwyrd/wyrd/issues/625) remains open. Confirm its landing obligation from the actual release contents before readiness (`brief.md:226`); the open tracker alone is not proof that the reaper code is missing.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #670 CompleteMultipartUpload (advisory)

**What I did.** I re-ran the new suite on a scratch copy of `$PDCA_TARGET`: 16/16 green. I then ran 20 hand-written mutants of the production code against it. A mutant here is one small deliberate bug, used to check whether the tests notice. The frozen red leg (`gate-logs/C4-verify.log`) shows all 16 tests failing at the first Complete call (`501 NotImplemented`). So the red leg only proves "Complete was not served". It says nothing about whether each leg's later assertions can catch a bug. C4 diff coverage was never measured (the patch does not apply on `origin/main`), and C5 mutants are deferred. The mutants below are the only evidence of test strength this round.

**What I tried and could not break.** These mutants were all caught:
- dropping the 5 MiB minimum, checking the last part too, or dropping the ascending-order check (`multipart_complete.rs:367`, `:386`, `:383`);
- answering a refused listing as an error;
- the restore gate failing open on an unreadable record (`gateway-s3/src/multipart.rs:312`);
- skipping the signed-digest check (`multipart_complete.rs:206`);
- accepting unsigned streaming bodies (`:212`);
- removing the post-Complete drain, its superseded-generation row, or its re-stepping (`custodian/src/retirement.rs`);
- `unrecorded_etag` ignoring list order;
- mapping a stopped Complete to `NoSuchUpload`;
- core treating an in-doubt fence as its own (`core/src/multipart/complete.rs:1026-1028`). The (H2) test now catches this one, so that carried-forward finding is fixed.

I also checked and ruled out:
- an EntityTooSmall bypass through uppercase ETags (`Digest::from_hex` takes lowercase only, `core/src/multipart/keys.rs:238-252`);
- a cut-off `list_parts` listing (it scans every `psum:` record, `server/src/multipart.rs:686`);
- a second production S3 front door that skips the restore gate (`serve_s3` is the only one, `server/src/cli/s3_role.rs:481`).

## Findings

- NEEDS-HUMAN [impl] — **None of the three new clock reads is pinned by a test. Each one can be set to `0` and all 16 tests stay green.** The three surviving mutants:
  - `crates/server/src/multipart.rs:504`, `fenced_at_millis: now_millis()` → `0`;
  - `:508`, the flip clock `now_millis` → `|| 0`;
  - `:1112-1114`, `AccessClock::now_millis` → `0`.

  What each would cause in production:
  - A fence stamped at 0 looks past `W_completing` (how long a fence may stand before the reaper rolls it back) to the reaper as soon as it is written, so a running reaper would roll back every Complete still in progress.
  - A flip stamped at 0 publishes an object whose Last-Modified is 1970. The rubric's *Serialization identity* rule forbids that. It also expires the tombstone at once, so a later identical retry gets `404` instead of `200`.
  - Orphan marks stamped at 0 are past their GC grace as soon as they are written. That is the "premature GC" class: an in-flight GET of the replaced object could lose its fragments.

  The rubric's first MUST (one clock per lifecycle) is stated in comments but no test checks it. **Fix:**
  - (H1) already captures the fence batch (`s3_multipart_complete.rs:2511`). Decode its session bytes and assert `fenced_at_millis` falls between wall-clock readings taken before and after the call.
  - In (A), assert the published object's `last_modified` falls in the same kind of window.
  - In (D), assert one orphan mark's stamp falls in that window.

- NEEDS-HUMAN [impl] — **The size check's "same ETag" clause and its duplicate boundary are untested.** `crates/gateway-s3/src/multipart_complete.rs:378`: replacing `Some(part) if part.etag == *etag` with a guard that ignores the ETag survives. Concrete case: an open upload with part 1 (5 MiB), part 3 (900 B) and part 4 (10 B), and a Complete naming `[(3, <part 1's ETag>), (4, e4)]`. The patch answers `400 InvalidPart` (core's answer, as the brief requires for "a different ETag"). The mutant answers `400 EntityTooSmall`. Separately, `:367` with `<=` weakened to `<` survives. Case: `[(3,e3),(3,e3),(4,e4)]` should be `400 InvalidPartOrder` from core, and the mutant answers `EntityTooSmall`. `NamedParts::new` does not reject duplicates (`gateway-core/src/lib.rs:726-732`), so this input does reach the check. **Fix:** add both lists to `complete_refusals_on_an_open_upload_publish_nothing` (`s3_multipart_complete.rs:1714-1750`).

- NEEDS-HUMAN [impl] — **The adapter's own target check is untested, and it guards more than an inode.** `crates/server/src/multipart.rs:461`: replacing `session_on_target` with a plain read of `mpu:<id>` survives, because core re-checks the target for well-formed lists. But the non-hex-ETag branch (`:468`, `unrecorded_etag`) never reaches core. Concrete case: Complete of upload `U` (created on `/b/k`) sent to `/b2/k` with an MD5-shaped ETag. The patch answers `404 NoSuchUpload`. The mutant answers `400 InvalidPart`, which reveals the state of an upload on another target, and it also mints an inode for a wrong-target request. That breaks the module doc's promise that a Complete on another target is answered "before its ETags are judged or an inode is minted for it". (E) (`s3_multipart_complete.rs:2161-2166`) sends only valid ETags and does not check the inode counter. **Fix:** in (E), send one wrong-target Complete with an MD5-shaped ETag through `refused_without_an_inode` and expect `(404, "NoSuchUpload")`.

- NEEDS-HUMAN [impl] — **The checksum allowlist is narrower than the docs claim (low reach).** `crates/gateway-s3/src/multipart_complete.rs:311-314` accepts five `Checksum*` members and answers any other `400 MalformedXML`. The doc at `:99-102` says these are "every checksum member S3 defines". The aws-sdk-s3 version locked in this repo (1.161.0) also writes `ChecksumSHA512`, `ChecksumMD5`, `ChecksumXXHASH64`, `ChecksumXXHASH3` and `ChecksumXXHASH128` inside `<Part>`. A client that sets any of them gets `MalformedXML`, where S3 accepts the body. Reach is small today: stock clients copy these from UploadPart responses, and Wyrd's UploadPart returns none. Also, `:35` says checksums are "read for their form", but no form is checked. `<ChecksumCRC32>not base64</ChecksumCRC32>` is accepted. **Fix:** either accept the five new names, or fix the doc wording. Accepting them raises `WIDEST_PART_BYTES` to about 718, and the compile-time check at `:126-131` (cap ≥ 2 × the widest legal list) then fails at 8 MiB. So also decide between raising the cap and dropping the 2× margin.

- NEEDS-HUMAN [human] — **How I'd judge the four T4 blocking findings in this round's gate (`gate-logs/T4-batch-review.log`).** Under the rubric's protocol, each must be fixed or rejected with a recorded reason.
  - (1) `multipart_complete.rs:422`, "unvalidated ETag": **a false positive.** `publication.etag` is the display form of `MultipartEtag`, a type that can only be built from validated values: 64 lowercase hex characters, `-`, then a plain decimal count (`core/src/multipart/answers.rs:49-100`). It cannot contain a quote or control character, and it is also XML-escaped. Reject it with that reason.
  - (2) `multipart_complete.rs:312`, "checksums silently discarded": the brief's (B) requires these members to be tolerated. Whether the rubric's *Absent or unsupported entries* rule overrides the brief is a scope decision for sign-off. Integrity is still enforced through the SHA-256 ETag.
  - (3)/(4) `server/src/multipart.rs:1082`, the drain task's handle is dropped: this does conflict with the rubric's wording ("spawned helper tasks are aborted on drop"). The comment's defence, that the task is bounded by `STEPS_PER_PASS`, caps the number of steps, but each step's metadata awaits have no timeout, and the task outlives `serve_s3`. Real-world harm is small: steps are conditioned and idempotent, and the custodian's walk finishes whatever is left. The fix is mechanical: hold the handles in a `JoinSet` or `AbortOnDrop` owned by the gateway. Human: fix it, or record the rejection.

- Note, no action proposed: the brief calls `EntityTooSmall` "the one cell where the S3 layer answers before the state". There is a second case. Because `short_part` calls `list_parts` first (`multipart_complete.rs:370`), any `list_parts` error answers `500` before core's state answer. Example: a `Completing` session on a foreign clock (`server/src/multipart.rs:678-683`) with a list of two or more ascending parts gets `500`, where 0016's table says `409 OperationAborted`. The brief allows this ("answer as the S3 layer answers any seam error"), and only a restore or hand edit can produce that session. I mention it so the sign-off list of departures from the table is complete.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_complete.rs:420`: Validate the publication ETag before emitting it. `MultipartPublication.etag` is an unrestricted string; XML escaping preserves control characters and turns embedded quotes into an invalid entity-tag after XML decoding. A different seam implementation can therefore produce malformed XML or an invalid ETag in a successful Complete response. Reuse `etag_header` (`crates/gateway-s3/src/object.rs:672`) and the omission pattern already used by ListParts (`crates/gateway-s3/src/multipart_listing.rs:266`), with response tests for invalid values. The current core produces canonical tags, so this is a wire-seam conformance defect, not an observed happy-path failure.

- NEEDS-HUMAN [impl] — `crates/server/src/multipart.rs:1082`: Give the optional post-publication drain a shutdown owner. Dropping this `JoinHandle` detaches the task, so ending `serve_s3` or dropping the gateway leaves it holding the metadata store and potentially issuing retirement writes. The step budget limits work but does not satisfy the rubric's requirement to abort spawned helpers on owner drop. Retain the drain under gateway/service ownership and stop it at shutdown, while preserving Complete's required protection against request cancellation. Add a lifecycle test with a pending drain; the existing cancellation tests exercise Complete itself.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk-data integrity, metadata/namespace, commit point and fencing state; boundaries: Internet → S3 gateway (L1), gateway → metadata authority, publication → custodian retirement, and operator restore → gateway admission.

No security findings in this diff. It adds security-relevant behaviour, but the reviewed changes do not weaken a defence in the target threat model.

- Complete authenticates its capped body before parsing or publication, rejects unsigned payload modes, and preserves target binding (`crates/gateway-s3/src/multipart_complete.rs:169`, `crates/gateway-s3/src/multipart_complete.rs:202`, `crates/server/src/multipart.rs:461`). The tampering and wrong-target tests assert refusal without publication (`crates/server/tests/s3_multipart_complete.rs:1582`, `crates/server/tests/s3_multipart_complete.rs:2155`). Rubric: §14.4 Gateway tampering; §14.5 External-principal impersonation, Cross-tenant read / traversal, and Write-path DoS / resource exhaustion.
- The restore gate propagates read/decode errors, with all-six-verb tests asserting no session mutation (`crates/server/src/multipart.rs:558`, `crates/server/tests/s3_multipart_complete.rs:2283`). The deployment-order limitation is explicitly accepted in the updated model. Rubric: §14.5 Multipart publication from a restored metadata image; §14.7; §14.8 Restore order is the operator's.
- Publication retirement retains bounded steps and the existing obligation/mark preconditions (`crates/custodian/src/retirement.rs:779`, `crates/custodian/src/retirement.rs:1020`). Tests now identify every discarded fragment and exclude published fragments from orphan marks; the unknown-fence test waits for the terminal outcome before checking non-publication (`crates/server/tests/s3_multipart_complete.rs:2030`, `crates/server/tests/s3_multipart_complete.rs:2593`). Rubric: §14.5 Torn write / half-commit observable and Premature GC; §14.6–§14.7.

Read-only review; no builds or tests run. Frozen CI evidence reports all 16 Complete tests passing. Diff coverage was unavailable and the batch-review gate failed; this advisory does not override those results. Existing explicit deferrals were not reopened. No dependencies, build scripts, CI actions or TLS settings changed.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Prove that retirement stamps preserve the reader grace window — the test checks orphan keys but discards their values, and constant-epoch clock mutations survived (`crates/server/tests/s3_multipart_complete.rs:2116`, `crates/server/src/multipart.rs:1114`, `gate-logs/C5-mutants.log:40`).
- [x] T4 Contribution — Confirm the #625 landing obligation and unavailable full #508 v2/v7 dispositions — all 20 affected paths were searched in main history and closed PRs, but #625 remains open and published summaries do not settle the omitted records (`reviewer-evidence/prior-art.json:2`, `brief.md:226`, `brief.md:248`).
- [x] T5 Judgment — Give the cleanup helper a service lifetime and validate Complete's response ETag — these are fixable rubric violations; preserve the separately required cancellation immunity of the committing Complete (`crates/server/src/multipart.rs:478`, `crates/server/src/multipart.rs:1082`, `crates/gateway-s3/src/multipart_complete.rs:420`).
- [x] Validation — fitness-to-purpose — Eduard Ralph must establish the default-client 8+ GB round trip and accept the documented compatibility/deployment limits — real AWS CLI transfer and restore deployment ordering were not exercised, so current evidence rests on in-process tests (`brief.md:229`, `brief.md:52`, `brief.md:68`, `brief.md:166`, `docs/design/architecture/06-runtime-view.md:69`).
- [x] **None of the three new clock reads is pinned by a test. Each one can be set to `0` and all 16 tests stay green.** The three surviving mutants:
- [x] **The size check's "same ETag" clause and its duplicate boundary are untested.** `crates/gateway-s3/src/multipart_complete.rs:378`: replacing `Some(part) if part.etag == *etag` with a guard that ignores the ETag survives. Concrete case: an open upload with part 1 (5 MiB), part 3 (900 B) and part 4 (10 B), and a Complete naming `[(3, <part 1's ETag>), (4, e4)]`. The patch answers `400 InvalidPart` (core's answer, as the brief requires for "a different ETag"). The mutant answers `400 EntityTooSmall`. Separately, `:367` with `<=` weakened to `<` survives. Case: `[(3,e3),(3,e3),(4,e4)]` should be `400 InvalidPartOrder` from core, and the mutant answers `EntityTooSmall`. `NamedParts::new` does not reject duplicates (`gateway-core/src/lib.rs:726-732`), so this input does reach the check. **Fix:** add both lists to `complete_refusals_on_an_open_upload_publish_nothing` (`s3_multipart_complete.rs:1714-1750`).
- [x] **The adapter's own target check is untested, and it guards more than an inode.** `crates/server/src/multipart.rs:461`: replacing `session_on_target` with a plain read of `mpu:<id>` survives, because core re-checks the target for well-formed lists. But the non-hex-ETag branch (`:468`, `unrecorded_etag`) never reaches core. Concrete case: Complete of upload `U` (created on `/b/k`) sent to `/b2/k` with an MD5-shaped ETag. The patch answers `404 NoSuchUpload`. The mutant answers `400 InvalidPart`, which reveals the state of an upload on another target, and it also mints an inode for a wrong-target request. That breaks the module doc's promise that a Complete on another target is answered "before its ETags are judged or an inode is minted for it". (E) (`s3_multipart_complete.rs:2161-2166`) sends only valid ETags and does not check the inode counter. **Fix:** in (E), send one wrong-target Complete with an MD5-shaped ETag through `refused_without_an_inode` and expect `(404, "NoSuchUpload")`.
- [x] **The checksum allowlist is narrower than the docs claim (low reach).** `crates/gateway-s3/src/multipart_complete.rs:311-314` accepts five `Checksum*` members and answers any other `400 MalformedXML`. The doc at `:99-102` says these are "every checksum member S3 defines". The aws-sdk-s3 version locked in this repo (1.161.0) also writes `ChecksumSHA512`, `ChecksumMD5`, `ChecksumXXHASH64`, `ChecksumXXHASH3` and `ChecksumXXHASH128` inside `<Part>`. A client that sets any of them gets `MalformedXML`, where S3 accepts the body. Reach is small today: stock clients copy these from UploadPart responses, and Wyrd's UploadPart returns none. Also, `:35` says checksums are "read for their form", but no form is checked. `<ChecksumCRC32>not base64</ChecksumCRC32>` is accepted. **Fix:** either accept the five new names, or fix the doc wording. Accepting them raises `WIDEST_PART_BYTES` to about 718, and the compile-time check at `:126-131` (cap ≥ 2 × the widest legal list) then fails at 8 MiB. So also decide between raising the cap and dropping the 2× margin.
- [x] **How I'd judge the four T4 blocking findings in this round's gate (`gate-logs/T4-batch-review.log`).** Under the rubric's protocol, each must be fixed or rejected with a recorded reason.
- [x] `crates/gateway-s3/src/multipart_complete.rs:420`: Validate the publication ETag before emitting it. `MultipartPublication.etag` is an unrestricted string; XML escaping preserves control characters and turns embedded quotes into an invalid entity-tag after XML decoding. A different seam implementation can therefore produce malformed XML or an invalid ETag in a successful Complete response. Reuse `etag_header` (`crates/gateway-s3/src/object.rs:672`) and the omission pattern already used by ListParts (`crates/gateway-s3/src/multipart_listing.rs:266`), with response tests for invalid values. The current core produces canonical tags, so this is a wire-seam conformance defect, not an observed happy-path failure.
- [x] `crates/server/src/multipart.rs:1082`: Give the optional post-publication drain a shutdown owner. Dropping this `JoinHandle` detaches the task, so ending `serve_s3` or dropping the gateway leaves it holding the metadata store and potentially issuing retirement writes. The step budget limits work but does not satisfy the rubric's requirement to abort spawned helpers on owner drop. Retain the drain under gateway/service ownership and stop it at shutdown, while preserving Complete's required protection against request cancellation. Add a lifecycle test with a pending drain; the existing cancellation tests exercise Complete itself.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 4 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b
- [x] external dependency: aws cli (S3 gateway round-trip) — the brief's DEFERRED headline acceptance, `aws s3 cp <8+ GB file> s3://b/k` (auto-multipart, default settings) round-tripping `sha256`-identical against a deploy stack on this host with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, needs a running gateway, real disk and the named confirmer (Eduard Ralph at sign-off; aws-cli 2.36.1). It is not reachable from `cargo xtask ci` and was not faked with a smaller object; record the command and the `sha256` comparison in the sign-off notes.
- [x] builder-declared external dependency `aws cli (S3 gateway round-trip)` was REFUTED deterministically — its detect cmd (`aws --version`) exited 0, so the dependency is present and full Check ran (#341); weigh the builder's claim against the review before accept
- [x] **The minimum-size check's claimed race proof misses its bypass branch.** `brief.md:153-165` forwards a missing/mismatched listing to Complete unchanged, assuming core will refuse it. Core instead reads the current part set (`crates/core/src/multipart/complete.rs:1139-1167`); part commits can insert or replace those records while the session is Open (`crates/core/src/multipart/commit.rs:13`, `:1199-1213`). A listing mismatch can therefore become a match before core validates, allowing publication of a non-final part whose size the S3 layer never validated. The equal-ETag argument only proves safety for entries that actually passed the earlier check. Revise the forwarding rule to require size evidence for every path capable of fresh publication, preserving tombstone retries, and add a deterministic concurrency criterion covering changes from missing/mismatched to matching parts.
- [x] **The same precheck changes the normative answer for an already-Completing session.** `brief.md:153-156` mandates `400 EntityTooSmall` without calling Complete whenever matching listed parts include a short non-final part. But ListParts also returns the frozen set in `Completing` (`crates/core/src/multipart/answers.rs:581-588`), and the seam's `Listed(Vec<ListedPart>)` carries no state discriminator (`crates/gateway-core/src/lib.rs:659-665`). Such a request would receive `400` instead of the required `409 OperationAborted`: core explicitly answers state before list validation (`crates/core/src/multipart/complete.rs:1082-1104`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:976-985`). Criterion (C) omits this cell. Reconcile the S3-only validation constraint with state precedence and require an exact Completing-state assertion; otherwise the proposed tests can all pass while the mandated verb table changes.
- [x] **The split dependency chain no longer supports the all-six-verbs promise.** `brief.md:196` assigns ListMultipartUploads to #1193, excludes it from the stated prerequisite chain, and says Complete needs none of its listing. Yet (F) requires all six verbs to serve when the restore record permits it (`brief.md:92-96`), and the migration instructions assert that “no multipart verb answers `501` any more” (`brief.md:179`). The supplied target still has a separate ListUploads `501` arm (`crates/gateway-s3/src/multipart.rs:55-62`) and an unimplemented adapter (`crates/server/src/lib.rs:893-898`). Either establish #1193 as already landed or add its dependency, or revise the served-state expectations and migrations to retain the unsupported listing response. Leaving both promises intact silently makes implementing another verb part of this Complete-only slice.
- [x] size backstop — this slice is behaving oversized: production logic is 151 KB, tests 126 KB (threshold 150 KB of logic). Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.
- [x] T5 Judgment — Ratify unsigned-body incompatibility and the two minimum-size exceptions — they affect default-client compatibility and Complete's state precedence, and are deliberate choices in the brief, not new implementation findings (`crates/gateway-s3/src/multipart_complete.rs:220`, `docs/design/architecture/06-runtime-view.md:110`, `brief.md:261`).
- [x] **The part-size pre-check turns `409` into `500` for a `Completing` upload stamped under another clock.** In `crates/gateway-s3/src/multipart_complete.rs:350`, the S3 layer calls `list_parts` for any strictly ascending list of 2 or more parts. The adapter's `list_parts` lists a `Completing` session (`FrozenSet`), then fails on a clock other than the wall clock (`crates/server/src/multipart.rs:678`). `:174` answers that failure `500 InternalError`, and Complete is never called. Without the pre-check, core answers the state first: `409 OperationAborted` (`crates/core/src/multipart/complete.rs:1085`). This follows the brief's rule "if `list_parts` fails with an error, answer as any seam error", but it breaks the brief's own (C) promise that core's state answer comes first on a `Completing` session. The case needs damage or a hand edit to reach, so it is low impact. A human should pick which rule wins.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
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
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
