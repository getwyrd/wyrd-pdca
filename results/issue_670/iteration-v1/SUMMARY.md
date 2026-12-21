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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (15 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage not measured — patch.diff does not apply on origin/main
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.11s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #670: enable end-to-end S3 CompleteMultipartUpload and the restored-image gate; one builder-fixable retirement-test gap remains despite independently passing execution checks.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The required wire answers, publication effects, cancellation behavior, and restore cases are falsifiable; the explicitly accepted compatibility choices remain sign-off decisions (`brief.md:21`, `brief.md:228`). |
| C2 Reproduction (red pre-fix) | PASS | The unchanged new suite compiles against the stashed base and fails all 15 tests by assertion, including the old 501 response; this establishes missing behavior rather than a build failure (`reviewer-evidence/red.log:28`, `reviewer-evidence/red.log:144`). |
| C3 Change | PASS | The change stays within Complete, restore gating, publication-drain orchestration, and their migrations; core's protocol and the neutral multipart vocabulary remain unchanged (`crates/server/src/multipart.rs:438`, `crates/gateway-s3/src/multipart.rs:307`, `crates/custodian/src/retirement.rs:779`). |
| C4 Verification (red→green) | PASS | Restoring the patch makes all 15 tests pass; the migrated suites and local checks also pass, with full CI and TiKV compilation supported by frozen logs; changed-line coverage remains unmeasured because its gate used a different base (`reviewer-evidence/green-restored.log:37`, `gate-logs/C4-diff-cov.log:10`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Strengthen the discarded-fragment oracle — earlier part-2 marks can satisfy the count while the latest unnamed replacement has no marks, leaving a retirement regression undetected (`crates/server/tests/s3_multipart_complete.rs:1930`, `crates/server/tests/s3_multipart_complete.rs:2010`; `AGENTS.md:190`). |
| T1 Structure | PASS | Dependency direction and lifecycle ownership remain explicit: the front door has a narrow restore-read interface, the composition root owns Complete, and retirement reuses the conditioned drain step (`crates/gateway-s3/src/lib.rs:166`, `crates/server/src/cli/s3_role.rs:412`, `crates/custodian/src/retirement.rs:824`). |
| T2 Shape | PASS | The request has bounded buffering, exhaustive payload-mode handling, shared XML helpers, and current architecture documentation; format and lint checks pass (`crates/gateway-s3/src/multipart_complete.rs:124`, `crates/gateway-s3/src/multipart_complete.rs:197`, `docs/design/architecture/06-runtime-view.md:108`). |
| T3 Runtime | PASS | The cancellation tests observe publication or the unresolved fence after caller drop; the drain has a finite step budget and publication/GC timestamps share the deployment clock (`crates/server/tests/s3_multipart_complete.rs:2297`, `crates/server/tests/s3_multipart_complete.rs:2344`, `crates/server/src/multipart.rs:253`, `crates/custodian/src/retirement.rs:806`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the unpublished #508 v2/v7 dispositions and #625 landing obligation — path-based history searches ran, but cannot establish the omitted rejection records, and #625's tracker remains open despite reaper code being present (`brief.md:226`, `brief.md:248`, `reviewer-evidence/prior-art.json:1`). |
| T5 Judgment | NEEDS-HUMAN | Ratify unsigned-body incompatibility and the two minimum-size exceptions — they affect default-client compatibility and Complete's state precedence, and are deliberate choices in the brief, not new implementation findings (`crates/gateway-s3/src/multipart_complete.rs:220`, `docs/design/architecture/06-runtime-view.md:110`, `brief.md:261`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Eduard Ralph must confirm the real 8+ GB default-settings AWS CLI round trip and restore deployment order — that topology and aws-cli 2.36.1 were not exercised; evidence is loopback tests and a checksum-XML fixture, with only CLI 2.31.35 installed here (`brief.md:229`, `crates/server/tests/s3_multipart_complete.rs:1417`, `docs/design/architecture/06-runtime-view.md:69`, `reviewer-evidence/run-summary.txt:8`). |

Source paths above refer to the supplied `$PDCA_TARGET`, `target/` under this report's directory. Evidence paths refer to this directory. The disposable target's single base commit is `6e13d23` (`pre-fix base 531046abbfa8a0428d51146eb5d6e96c842a99f0`). All 19 affected files were restored byte-for-byte after the stash exercise; no implementation edits were made.

**One distinct implementation finding: the retirement test does not identify every discarded fragment.** The fixture uploads part 2 twice, then completes using parts 1 and 3. It checks every replaced-object fragment and excludes every published-object fragment, but covers the discarded part versions only with `marks.len() > wanted.len()`. Marks for either discarded version can satisfy that condition without marks for the other. Empty retirement/part-record ranges do not prove the missing fragments were marked before those records disappeared. Capture the chunk placements of both part-2 versions before their records are replaced or drained, then require each corresponding orphan key. Keep the existing assertions protecting published fragments. This is a test defect, not evidence that production currently loses or leaks these bytes (`crates/server/tests/s3_multipart_complete.rs:1924`, `crates/server/tests/s3_multipart_complete.rs:1960`, `crates/server/tests/s3_multipart_complete.rs:1999`). All three reports in the frozen batch identify this same defect; they are not three separate findings (`gate-logs/T4-batch-review.log:13`).

**Independent execution confirms the functionality covered by the tests.** With the new test retained, `git stash push --include-untracked` of the other patch paths produced 0 passed / 15 failed; `git stash pop` restored 15 passed / 0 failed. Both legs compiled and ran `cargo test --offline --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-server --test s3_multipart_complete`. Build output and temporary data stayed inside `reviewer-evidence/`.

- The restored server run passed 7 seam tests, 15 Complete tests, and 11 routing tests (`reviewer-evidence/green-restored.log:16`, `:37`, `:54`).
- The gateway library passed 128 tests; validator suites passed 30 capability-matrix, 58 client-smoke, and 53 loopback tests (`reviewer-evidence/gateway-tests.log:215`; `reviewer-evidence/validate-tests.log:237`, `:301`, `:360`). These include the fourth migration suite required by the brief.
- Clippy with warnings denied passed for server, gateway-s3, custodian, and validate across all targets. Formatting, typos, docs lint, the 100-page render/link audit, the statics scanner, the validator dependency guard, and `git diff --check` passed (`reviewer-evidence/clippy.log:227`, `reviewer-evidence/run-summary.txt:7`).

The remaining frozen gate evidence has the following limits; no instance-root wrapper was assumed runnable from the target.

| Gate | Assessment | Evidence |
|------|------------|----------|
| C4-ci | PASS from captured execution | The log includes typos, docs rendering, fmt, clippy, build, workspace tests, dependency checks and DST, ending with all checks passed; the complete CI orchestration was not independently repeated (`gate-logs/C4-ci.log:11`, `:5019`, `:5081`, `:5735`). |
| C4-verify | PASS, independently reproduced | Frozen 15 assertion failures and 15 passes agree with the independent stash exercise (`gate-logs/C4-verify.log:14`, `:154`; `reviewer-evidence/red.log:144`). |
| C4-diff-cov | N/A — base-state caveat | The wrapper could not apply the patch to its `origin/main`, so no coverage was measured. The supplied target compiles and passes; this is not a patch compilation defect (`gate-logs/C4-diff-cov.log:10`). |
| C5-mutants | N/A for this round | The row is pending until the settled round; no mutation result is asserted or inferred from the missing log (`check-gates.json`, rule `C5-mutants`). |
| T4-batch-review | FAIL, one confirmed distinct concern | Three passes report the same count-oracle defect, routed to C5 above; the log records no rejection of it (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A — deferred by design | `pr-description.md` is not drafted at Check. The substantive contribution-artifact audit must run at publish; its absence creates no human action here (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS from captured compilation | Both feature clippy invocations finish successfully; this proves compilation, not a live TiKV deployment exercise (`gate-logs/host-tikv.log:2`, `:210`). |

**The remaining human decisions concern acceptance and readiness.** The guard smell-test does not identify an eager/load-time capability workaround: the restore check is the explicitly requested per-request deployment gate. The tracked request-body deadline deferral (#1191) and two-drainer DST deferral (#660) are settled under the standing protocol and are not re-raised (`crates/gateway-s3/src/multipart_complete.rs:231`, `crates/custodian/src/retirement.rs:776`, `AGENTS.md:215`).

- **Prior art and prerequisite readiness:** recent `main` history was queried by all 19 affected file paths, with closed/unmerged PR searches by exact path mentions. Relevant merged history includes the multipart seam, router protections, and retirement work; the closed/unmerged path hit was [PR #647](https://github.com/getwyrd/wyrd/pull/647), whose [closure comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) requires smaller changes. [Issue #508](https://github.com/getwyrd/wyrd/issues/508) confirms the rejected monolith and the split. These searches do not enumerate every unpublished rejected round or every PR's changed-file list; reconcile the brief's v2/v7 records before sign-off. The current [#625 tracker](https://github.com/getwyrd/wyrd/issues/625) is open and [#633](https://github.com/getwyrd/wyrd/issues/633) is completed. This status discrepancy needs landing evidence, not an inferred missing-code defect. The queries and results are saved in `reviewer-evidence/prior-art.json` and `reviewer-evidence/history-context.json`.
- **Compatibility:** accept or revisit the specified refusal of `UNSIGNED-PAYLOAD` and unsigned trailer bodies, `EntityTooSmall` preceding the Completing-state answer for a matching list, and the accepted unmatched-list race. No new remediation is requested for choices already assigned to sign-off (`brief.md:255`, `brief.md:261`).
- **Fitness and external dependency:** the in-process SDK run and hand-built checksum XML do not discharge the deferred real CLI/deployment test. Typos and the docs renderer were actually exercised; the 8+ GB CLI workflow was not. Confirm that the reaper is deployed, the gateway starts with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, and any metadata restore has completed `wyrd custodian --reconcile-after-restore` before the gateway is re-enabled. The launch configuration is in `docs/design/architecture/m4-first-deployment-blueprint.md:1145`. `INTEGRATION.md` is absent from both supplied inputs and target, so any additional §4 human-only items must be reconciled at this sign-off (`reviewer-evidence/run-summary.txt:9`).

For Eduard's deferred CLI check, use the configured deployment and a real existing file larger than 8 GiB. Set `S3_ENDPOINT`, `S3_BUCKET`, `SOURCE_8G_PLUS`, a fresh `S3_TEST_KEY`, and a fresh `ROUNDTRIP_FILE` on disk; use the deployment's normal credentials and the brief's requested CLI version. Run without overriding multipart or payload-signing defaults:

```sh
aws --version
stat -c '%s' "$SOURCE_8G_PLUS"
aws --endpoint-url "$S3_ENDPOINT" s3 cp "$SOURCE_8G_PLUS" "s3://$S3_BUCKET/$S3_TEST_KEY"
aws --endpoint-url "$S3_ENDPOINT" s3 cp "s3://$S3_BUCKET/$S3_TEST_KEY" "$ROUNDTRIP_FILE"
sha256sum "$SOURCE_8G_PLUS" "$ROUNDTRIP_FILE"
cmp "$SOURCE_8G_PLUS" "$ROUNDTRIP_FILE"
```

Record the commands, client version, Complete payload mode, and equal hashes. A default client selecting a refused payload mode leaves the stated compatibility decision open; a smaller fixture does not establish this acceptance criterion (`brief.md:229`, `brief.md:238`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #670 CompleteMultipartUpload (advisory)

**Verdict: the fix holds up; some of the tests are weaker than they look.** I found no input that makes the production path publish the wrong bytes, publish twice, or skip the restore gate. Three assertions or gate arms that the brief and docs rely on are untested, or are tested by an assertion that cannot fail, and one doc paragraph is now false.

**Evidence I did not re-run.** I judged red→green from the frozen `gate-logs/C4-verify.log`. All 15 tests go red on the reverted base, and the real code is there, so this is not a missing-toolchain case. But every test goes red for the same reason: Complete answers `501`, or Create answers `200` where `503` is expected. So the red leg shows the verb was missing. It does not show that each assertion can fail on its own (see the first bullet).

## Findings

- NEEDS-HUMAN [impl] — **One (H2) negative assertion can never fail, and the others are checked before the task is known to have finished.** `crates/server/tests/s3_multipart_complete.rs:2256-2262` (`ready`) stages 5 MiB + 1,000 B. At the test's 64 KiB chunk size that is 81 chunks. 81 is under `MAX_MAP_CHUNKS` (158), so the object would be published flat, and no `seg:` record is ever written whether core behaves or not. That makes the "no segment record" check at `:2387-2390` always pass. The other two negative checks (`Completing@1` at `:2381-2386`, no dirent at `:2391-2394`) run as soon as the poll at `:2359-2373` sees the read after release. Nothing waits for the detached Complete task to end. If core wrongly took the in-doubt fence as its own (the #1010 G5 bug this leg guards against), it would flip a few milliseconds later, and the test could still pass. The red leg never ran these lines: the test panicked earlier, at `:2281` (`Refused(NotImplemented)`). **Fix:** stage more than 158 chunks, as leg (A) does with 162. Then wait for the adapter's in-doubt log (`capture().errors_naming(&upload_id)`, emitted at `crates/server/src/multipart.rs:1038`) before the negative checks.
- NEEDS-HUMAN [impl] — **The restore gate's fail-closed arm has no test.** `crates/gateway-s3/src/multipart.rs:312` answers an unreadable record as an error. `crates/server/src/multipart.rs:561` turns a record that fails to decode into `Err`. `docs/design/architecture/06-runtime-view.md:69` promises "a record it cannot decode refuses them `500 InternalError`, never read as absent or complete". Leg (F) plants only canonical bytes (`s3_multipart_complete.rs:2134-2160`). A mutant that maps the decode error to `Ok(None)` would pass all 15 tests, and that turns the gate from fail-closed into fail-open. **Concrete case:** plant `mpufence` = `{"generation":0,"complete":false}` (generation 0 is refused at decode) or non-JSON bytes, then assert `500 InternalError` on all six verbs with nothing published.
- NEEDS-HUMAN [impl] — **`unrecorded_etag` has no test.** `crates/server/src/multipart.rs:468`, `:523-546`. This is a hand-written copy of core's answer order (state first, then list order, then `InvalidPart`) for an ETag that is not 64 lowercase hex characters. No test in `s3_multipart_complete.rs` or the adapter's unit tests (`multipart.rs:1333`) sends one. A wrong arm would pass everything. **Concrete cases to pin:** a `Completing` session plus a Complete naming a part by an MD5-shaped ETag such as `"d41d8cd98f00b204e9800998ecf8427e"` should answer `409 OperationAborted`, not `400 InvalidPart`. An `Open` upload plus a staged part's ETag in uppercase hex should answer `400 InvalidPart`, with nothing published and no inode spent. A `Completed` upload plus a bad ETag should answer `404 NoSuchUpload`.
- NEEDS-HUMAN [impl] — **Stale architecture doc (the rubric's docs-currency MUST).** `docs/design/architecture/05-building-block-view.md:256` still says "No gateway reads it yet. The gateway gate (#508) needs a restore-scoped signal beside it…" about the `mpufence` record. This patch makes the S3 front door read that record before every multipart verb. The patch updates section 6.5 and the building-block paragraph at `:137`, but not this sentence.
- NEEDS-HUMAN [human] — **The part-size pre-check turns `409` into `500` for a `Completing` upload stamped under another clock.** In `crates/gateway-s3/src/multipart_complete.rs:350`, the S3 layer calls `list_parts` for any strictly ascending list of 2 or more parts. The adapter's `list_parts` lists a `Completing` session (`FrozenSet`), then fails on a clock other than the wall clock (`crates/server/src/multipart.rs:678`). `:174` answers that failure `500 InternalError`, and Complete is never called. Without the pre-check, core answers the state first: `409 OperationAborted` (`crates/core/src/multipart/complete.rs:1085`). This follows the brief's rule "if `list_parts` fails with an error, answer as any seam error", but it breaks the brief's own (C) promise that core's state answer comes first on a `Completing` session. The case needs damage or a hand edit to reach, so it is low impact. A human should pick which rule wins.

## Notes (not routed)

- **I agree with the T4 batch-review finding** at `s3_multipart_complete.rs:2009-2014`: marks from part 2's first upload can satisfy the count `marks.len() > wanted.len()`. The impact is limited, because the wait at `:1960-1984` requires `retire:bytes:s:<id>:` to be empty, so an unnamed-part obligation that was never drained still fails the test. The fix is still cheap: assert the exact `orphan:` positions of both versions of part 2. T4 already blocks on this, so I have not filed it again.
- **Diff coverage was not measured.** `C4-diff-cov` reports that `patch.diff` does not apply on `origin/main`. That is how the second and third findings got through. The bundle needs rebasing onto its prerequisites before publish.

## Attempts to refute that failed

- **Getting past `EntityTooSmall` with an uppercase or otherwise re-spelled ETag.** This fails. `Digest::from_hex` accepts only lowercase (`crates/core/src/multipart/keys.rs:238`), and the adapter refuses any other spelling before core (`crates/server/src/multipart.rs:468`). So the S3 layer's exact string match against the listing cannot be dodged by a spelling that core would still accept.
- **A truncated listing hiding a short part.** This fails. The adapter's `list_parts` returns the whole part set, sorted, with no paging (`crates/server/src/multipart.rs:655-725`).
- **The post-Complete drain looking for the wrong superseded-generation key.** This fails. `drain_after` uses `(inode, version - 1)`, and core's flip writes `version = prior.version + 1` on the same inode, with the obligation keyed by `(id, prior.version)` (`crates/core/src/multipart/complete.rs:1894-1897`, `:1998`).
- **A production front door built without the restore gate.** This fails. `serve_s3` is the only place an `S3Gateway` is built, and it always installs the gate (`crates/server/src/cli/s3_role.rs:481`).
- **Body attacks.** None worked. A swapped signed body, tampered `aws-chunked`, a wrong trailer, a decoded length that does not match, both unsigned modes, an oversize body (refused while it is read), a DTD, duplicate members, and a non-canonical part number are each refused before the seam is called, and each case is asserted with "nothing published".
- **Dropping the request cancels Complete.** It does not. Core runs on a `tokio::spawn` task (`crates/server/src/multipart.rs`, `complete`), and (H1) shows that the held fence's future runs to its return and the object is published.
- **Not re-raised.** Two-drainer DST coverage (`deferred: #660`) and the Complete body read with no deadline (`deferred: #1191`) are deferred with tracked issues, so the rubric treats them as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_complete.rs:2010`: The retirement assertion can pass without marking the latest unnamed part. Part 2 is uploaded twice at lines 1930–1931, so marks for its superseded version alone can make `marks.len() > wanted.len()` true even if its current version remains entirely unmarked. Capture each version's chunk references before replacement/completion and use the existing `positions` helper to assert every expected orphan key. This confirms the frozen batch review's test-gap finding.

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_complete.rs:210`: Feeding the entire buffered body to `streaming::decode` as one item introduces unnecessary repeated copying. The decoder copies that item into its buffer (`crates/gateway-s3/src/streaming.rs:358`), then removes each chunk's header and data with prefix `Vec::drain` calls (`crates/gateway-s3/src/streaming.rs:390`, `crates/gateway-s3/src/streaming.rs:442`). Each removal shifts the remaining body, making copying grow with body size times chunk count. Feed bounded slices of the buffered `Bytes` to the existing decoder, preserving the body cap and authentication checks, so multi-chunk Complete requests retain incremental decoding costs.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored bytes, metadata/namespace, commit integrity and fencing state; boundaries: Internet → S3 gateway → metadata, gateway retirement → custodian GC, and operator restore → gateway admission.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_complete.rs:2010`: the orphan-count assertion does not prove that the latest unnamed part was retired. Marks from its earlier replacement can satisfy `marks.len() > wanted.len()` even if the latest part's retirement obligation disappears without its fragments being marked. Capture both versions' fragment positions before replacement/publication and assert every expected orphan key, retaining the existing assertion that published fragments are unmarked. This corroborates the frozen T4 finding; it is a test gap, not evidence that the implementation leaks bytes. Threat model: §14.5 Torn write / half-commit observable (orphan collectability), §14.5 Write-path DoS / resource exhaustion, §14.6.

- NEEDS-HUMAN [impl] — `crates/server/tests/s3_multipart_complete.rs:2143`: the new restore-gate test covers incomplete, complete and absent records, but neither a corrupt `mpufence` value nor a failed metadata read. The implementation at `crates/server/src/multipart.rs:558` currently propagates both errors correctly; that fail-closed property lacks an abuse-case test. Add both fault cases and assert refusal before any multipart operation, with no publication or session mutation. Otherwise treating an unreadable record as absent could silently admit Complete over reclaimed bytes. Threat model: §14.5 Premature GC of a still-referenced fragment, §14.6–§14.7.

- `docs/design/architecture/06-runtime-view.md:69`: the newly served Complete operation depends on keeping gateways disabled until post-restore reconciliation completes; an absent or previously completed snapshot record cannot enforce this requirement. Record that restore/republication risk, the deployment assumption and the gate's test in threat-model §14.5, §14.7 and §14.8. The runtime documentation explains it, but the threat model does not yet describe this new mitigation and its limit.

No implementation-level weakening was demonstrated. Review was read-only, using target source and frozen gate evidence; no build or tests were run. Existing deferrals #660 and #1191 are not re-raised.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Strengthen the discarded-fragment oracle — earlier part-2 marks can satisfy the count while the latest unnamed replacement has no marks, leaving a retirement regression undetected (`crates/server/tests/s3_multipart_complete.rs:1930`, `crates/server/tests/s3_multipart_complete.rs:2010`; `AGENTS.md:190`).
- [ ] T4 Contribution — Confirm the unpublished #508 v2/v7 dispositions and #625 landing obligation — path-based history searches ran, but cannot establish the omitted rejection records, and #625's tracker remains open despite reaper code being present (`brief.md:226`, `brief.md:248`, `reviewer-evidence/prior-art.json:1`).
- [ ] T5 Judgment — Ratify unsigned-body incompatibility and the two minimum-size exceptions — they affect default-client compatibility and Complete's state precedence, and are deliberate choices in the brief, not new implementation findings (`crates/gateway-s3/src/multipart_complete.rs:220`, `docs/design/architecture/06-runtime-view.md:110`, `brief.md:261`).
- [ ] Validation — fitness-to-purpose — Eduard Ralph must confirm the real 8+ GB default-settings AWS CLI round trip and restore deployment order — that topology and aws-cli 2.36.1 were not exercised; evidence is loopback tests and a checksum-XML fixture, with only CLI 2.31.35 installed here (`brief.md:229`, `crates/server/tests/s3_multipart_complete.rs:1417`, `docs/design/architecture/06-runtime-view.md:69`, `reviewer-evidence/run-summary.txt:8`).
- [ ] **One (H2) negative assertion can never fail, and the others are checked before the task is known to have finished.** `crates/server/tests/s3_multipart_complete.rs:2256-2262` (`ready`) stages 5 MiB + 1,000 B. At the test's 64 KiB chunk size that is 81 chunks. 81 is under `MAX_MAP_CHUNKS` (158), so the object would be published flat, and no `seg:` record is ever written whether core behaves or not. That makes the "no segment record" check at `:2387-2390` always pass. The other two negative checks (`Completing@1` at `:2381-2386`, no dirent at `:2391-2394`) run as soon as the poll at `:2359-2373` sees the read after release. Nothing waits for the detached Complete task to end. If core wrongly took the in-doubt fence as its own (the #1010 G5 bug this leg guards against), it would flip a few milliseconds later, and the test could still pass. The red leg never ran these lines: the test panicked earlier, at `:2281` (`Refused(NotImplemented)`). **Fix:** stage more than 158 chunks, as leg (A) does with 162. Then wait for the adapter's in-doubt log (`capture().errors_naming(&upload_id)`, emitted at `crates/server/src/multipart.rs:1038`) before the negative checks.
- [ ] **The restore gate's fail-closed arm has no test.** `crates/gateway-s3/src/multipart.rs:312` answers an unreadable record as an error. `crates/server/src/multipart.rs:561` turns a record that fails to decode into `Err`. `docs/design/architecture/06-runtime-view.md:69` promises "a record it cannot decode refuses them `500 InternalError`, never read as absent or complete". Leg (F) plants only canonical bytes (`s3_multipart_complete.rs:2134-2160`). A mutant that maps the decode error to `Ok(None)` would pass all 15 tests, and that turns the gate from fail-closed into fail-open. **Concrete case:** plant `mpufence` = `{"generation":0,"complete":false}` (generation 0 is refused at decode) or non-JSON bytes, then assert `500 InternalError` on all six verbs with nothing published.
- [ ] **`unrecorded_etag` has no test.** `crates/server/src/multipart.rs:468`, `:523-546`. This is a hand-written copy of core's answer order (state first, then list order, then `InvalidPart`) for an ETag that is not 64 lowercase hex characters. No test in `s3_multipart_complete.rs` or the adapter's unit tests (`multipart.rs:1333`) sends one. A wrong arm would pass everything. **Concrete cases to pin:** a `Completing` session plus a Complete naming a part by an MD5-shaped ETag such as `"d41d8cd98f00b204e9800998ecf8427e"` should answer `409 OperationAborted`, not `400 InvalidPart`. An `Open` upload plus a staged part's ETag in uppercase hex should answer `400 InvalidPart`, with nothing published and no inode spent. A `Completed` upload plus a bad ETag should answer `404 NoSuchUpload`.
- [ ] **Stale architecture doc (the rubric's docs-currency MUST).** `docs/design/architecture/05-building-block-view.md:256` still says "No gateway reads it yet. The gateway gate (#508) needs a restore-scoped signal beside it…" about the `mpufence` record. This patch makes the S3 front door read that record before every multipart verb. The patch updates section 6.5 and the building-block paragraph at `:137`, but not this sentence.
- [ ] **The part-size pre-check turns `409` into `500` for a `Completing` upload stamped under another clock.** In `crates/gateway-s3/src/multipart_complete.rs:350`, the S3 layer calls `list_parts` for any strictly ascending list of 2 or more parts. The adapter's `list_parts` lists a `Completing` session (`FrozenSet`), then fails on a clock other than the wall clock (`crates/server/src/multipart.rs:678`). `:174` answers that failure `500 InternalError`, and Complete is never called. Without the pre-check, core answers the state first: `409 OperationAborted` (`crates/core/src/multipart/complete.rs:1085`). This follows the brief's rule "if `list_parts` fails with an error, answer as any seam error", but it breaks the brief's own (C) promise that core's state answer comes first on a `Completing` session. The case needs damage or a hand edit to reach, so it is low impact. A human should pick which rule wins.
- [ ] `crates/server/tests/s3_multipart_complete.rs:2010`: The retirement assertion can pass without marking the latest unnamed part. Part 2 is uploaded twice at lines 1930–1931, so marks for its superseded version alone can make `marks.len() > wanted.len()` true even if its current version remains entirely unmarked. Capture each version's chunk references before replacement/completion and use the existing `positions` helper to assert every expected orphan key. This confirms the frozen batch review's test-gap finding.
- [ ] `crates/gateway-s3/src/multipart_complete.rs:210`: Feeding the entire buffered body to `streaming::decode` as one item introduces unnecessary repeated copying. The decoder copies that item into its buffer (`crates/gateway-s3/src/streaming.rs:358`), then removes each chunk's header and data with prefix `Vec::drain` calls (`crates/gateway-s3/src/streaming.rs:390`, `crates/gateway-s3/src/streaming.rs:442`). Each removal shifts the remaining body, making copying grow with body size times chunk count. Feed bounded slices of the buffered `Bytes` to the existing decoder, preserving the body cap and authentication checks, so multi-chunk Complete requests retain incremental decoding costs.
- [ ] `crates/server/tests/s3_multipart_complete.rs:2010`: the orphan-count assertion does not prove that the latest unnamed part was retired. Marks from its earlier replacement can satisfy `marks.len() > wanted.len()` even if the latest part's retirement obligation disappears without its fragments being marked. Capture both versions' fragment positions before replacement/publication and assert every expected orphan key, retaining the existing assertion that published fragments are unmarked. This corroborates the frozen T4 finding; it is a test gap, not evidence that the implementation leaks bytes. Threat model: §14.5 Torn write / half-commit observable (orphan collectability), §14.5 Write-path DoS / resource exhaustion, §14.6.
- [ ] `crates/server/tests/s3_multipart_complete.rs:2143`: the new restore-gate test covers incomplete, complete and absent records, but neither a corrupt `mpufence` value nor a failed metadata read. The implementation at `crates/server/src/multipart.rs:558` currently propagates both errors correctly; that fail-closed property lacks an abuse-case test. Add both fault cases and assert refusal before any multipart operation, with no publication or session mutation. Otherwise treating an unreadable record as absent could silently admit Complete over reclaimed bytes. Threat model: §14.5 Premature GC of a still-referenced fragment, §14.6–§14.7.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b
- [ ] external dependency: aws cli (S3 gateway round-trip) — the brief's DEFERRED headline acceptance, `aws s3 cp <8+ GB file> s3://b/k` (auto-multipart, default settings) round-tripping `sha256`-identical against a deploy stack on this host with `WYRD_S3_MULTIPART_REAPER_DEPLOYED=true`, needs a running gateway, real disk and the named confirmer (Eduard Ralph at sign-off; aws-cli 2.36.1). It is not reachable from `cargo xtask ci` and was not faked with a smaller object; record the command and the `sha256` comparison in the sign-off notes.
- [ ] builder-declared external dependency `aws cli (S3 gateway round-trip)` was REFUTED deterministically — its detect cmd (`aws --version`) exited 0, so the dependency is present and full Check ran (#341); weigh the builder's claim against the review before accept
- [ ] **The minimum-size check's claimed race proof misses its bypass branch.** `brief.md:153-165` forwards a missing/mismatched listing to Complete unchanged, assuming core will refuse it. Core instead reads the current part set (`crates/core/src/multipart/complete.rs:1139-1167`); part commits can insert or replace those records while the session is Open (`crates/core/src/multipart/commit.rs:13`, `:1199-1213`). A listing mismatch can therefore become a match before core validates, allowing publication of a non-final part whose size the S3 layer never validated. The equal-ETag argument only proves safety for entries that actually passed the earlier check. Revise the forwarding rule to require size evidence for every path capable of fresh publication, preserving tombstone retries, and add a deterministic concurrency criterion covering changes from missing/mismatched to matching parts.
- [ ] **The same precheck changes the normative answer for an already-Completing session.** `brief.md:153-156` mandates `400 EntityTooSmall` without calling Complete whenever matching listed parts include a short non-final part. But ListParts also returns the frozen set in `Completing` (`crates/core/src/multipart/answers.rs:581-588`), and the seam's `Listed(Vec<ListedPart>)` carries no state discriminator (`crates/gateway-core/src/lib.rs:659-665`). Such a request would receive `400` instead of the required `409 OperationAborted`: core explicitly answers state before list validation (`crates/core/src/multipart/complete.rs:1082-1104`; `docs/design/proposals/draft/0016-multipart-commit-protocol.md:976-985`). Criterion (C) omits this cell. Reconcile the S3-only validation constraint with state precedence and require an exact Completing-state assertion; otherwise the proposed tests can all pass while the mandated verb table changes.
- [ ] **The split dependency chain no longer supports the all-six-verbs promise.** `brief.md:196` assigns ListMultipartUploads to #1193, excludes it from the stated prerequisite chain, and says Complete needs none of its listing. Yet (F) requires all six verbs to serve when the restore record permits it (`brief.md:92-96`), and the migration instructions assert that “no multipart verb answers `501` any more” (`brief.md:179`). The supplied target still has a separate ListUploads `501` arm (`crates/gateway-s3/src/multipart.rs:55-62`) and an unimplemented adapter (`crates/server/src/lib.rs:893-898`). Either establish #1193 as already landed or add its dependency, or revise the served-state expectations and migrations to retain the unsupported listing response. Leaving both promises intact silently makes implementing another verb part of this Complete-only slice.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Strengthen the discarded-fragment oracle — earlier part-2 marks can satisfy the count while the latest unnamed replacement has no marks, leaving a retirement regression undetected (`crates/server/tests/s3_multipart_complete.rs:1930`, `crates/server/tests/s3_multipart_complete.rs:2010`; `AGENTS.md:190`).; T4 Contribution — Confirm the unpublished #508 v2/v7 dispositions and #625 landing obligation — path-based history searches ran, but cannot establish the omitted rejection records, and #625's tracker remains open despite reaper code being present (`brief.md:226`, `brief.md:248`, `reviewer-evidence/prior-art.json:1`).; **One (H2) negative assertion can never fail, and the others are checked before the task is known to have finished.** `crates/server/tests/s3_multipart_complete.rs:2256-2262` (`ready`) stages 5 MiB + 1,000 B. At the test's 64 KiB chunk size that is 81 chunks. 81 is under `MAX_MAP_CHUNKS` (158), so the object would be published flat, and no `seg:` record is ever written whether core behaves or not. That makes the "no segment record" check at `:2387-2390` always pass. The other two negative checks (`Completing@1` at `:2381-2386`, no dirent at `:2391-2394`) run as soon as the poll at `:2359-2373` sees the read after release. Nothing waits for the detached Complete task to end. If core wrongly took the in-doubt fence as its own (the #1010 G5 bug this leg guards against), it would flip a few milliseconds later, and the test could still pass. The red leg never ran these lines: the test panicked earlier, at `:2281` (`Refused(NotImplemented)`). **Fix:** stage more than 158 chunks, as leg (A) does with 162. Then wait for the adapter's in-doubt log (`capture().errors_naming(&upload_id)`, emitted at `crates/server/src/multipart.rs:1038`) before the negative checks.; **The restore gate's fail-closed arm has no test.** `crates/gateway-s3/src/multipart.rs:312` answers an unreadable record as an error. `crates/server/src/multipart.rs:561` turns a record that fails to decode into `Err`. `docs/design/architecture/06-runtime-view.md:69` promises "a record it cannot decode refuses them `500 InternalError`, never read as absent or complete". Leg (F) plants only canonical bytes (`s3_multipart_complete.rs:2134-2160`). A mutant that maps the decode error to `Ok(None)` would pass all 15 tests, and that turns the gate from fail-closed into fail-open. **Concrete case:** plant `mpufence` = `{"generation":0,"complete":false}` (generation 0 is refused at decode) or non-JSON bytes, then assert `500 InternalError` on all six verbs with nothing published.; **`unrecorded_etag` has no test.** `crates/server/src/multipart.rs:468`, `:523-546`. This is a hand-written copy of core's answer order (state first, then list order, then `InvalidPart`) for an ETag that is not 64 lowercase hex characters. No test in `s3_multipart_complete.rs` or the adapter's unit tests (`multipart.rs:1333`) sends one. A wrong arm would pass everything. **Concrete cases to pin:** a `Completing` session plus a Complete naming a part by an MD5-shaped ETag such as `"d41d8cd98f00b204e9800998ecf8427e"` should answer `409 OperationAborted`, not `400 InvalidPart`. An `Open` upload plus a staged part's ETag in uppercase hex should answer `400 InvalidPart`, with nothing published and no inode spent. A `Completed` upload plus a bad ETag should answer `404 NoSuchUpload`.; **Stale architecture doc (the rubric's docs-currency MUST).** `docs/design/architecture/05-building-block-view.md:256` still says "No gateway reads it yet. The gateway gate (#508) needs a restore-scoped signal beside it…" about the `mpufence` record. This patch makes the S3 front door read that record before every multipart verb. The patch updates section 6.5 and the building-block paragraph at `:137`, but not this sentence.; `crates/server/tests/s3_multipart_complete.rs:2010`: The retirement assertion can pass without marking the latest unnamed part. Part 2 is uploaded twice at lines 1930–1931, so marks for its superseded version alone can make `marks.len() > wanted.len()` true even if its current version remains entirely unmarked. Capture each version's chunk references before replacement/completion and use the existing `positions` helper to assert every expected orphan key. This confirms the frozen batch review's test-gap finding.; `crates/gateway-s3/src/multipart_complete.rs:210`: Feeding the entire buffered body to `streaming::decode` as one item introduces unnecessary repeated copying. The decoder copies that item into its buffer (`crates/gateway-s3/src/streaming.rs:358`), then removes each chunk's header and data with prefix `Vec::drain` calls (`crates/gateway-s3/src/streaming.rs:390`, `crates/gateway-s3/src/streaming.rs:442`). Each removal shifts the remaining body, making copying grow with body size times chunk count. Feed bounded slices of the buffered `Bytes` to the existing decoder, preserving the body cap and authentication checks, so multi-chunk Complete requests retain incremental decoding costs.; `crates/server/tests/s3_multipart_complete.rs:2010`: the orphan-count assertion does not prove that the latest unnamed part was retired. Marks from its earlier replacement can satisfy `marks.len() > wanted.len()` even if the latest part's retirement obligation disappears without its fragments being marked. Capture both versions' fragment positions before replacement/publication and assert every expected orphan key, retaining the existing assertion that published fragments are unmarked. This corroborates the frozen T4 finding; it is a test gap, not evidence that the implementation leaks bytes. Threat model: §14.5 Torn write / half-commit observable (orphan collectability), §14.5 Write-path DoS / resource exhaustion, §14.6.; `crates/server/tests/s3_multipart_complete.rs:2143`: the new restore-gate test covers incomplete, complete and absent records, but neither a corrupt `mpufence` value nor a failed metadata read. The implementation at `crates/server/src/multipart.rs:558` currently propagates both errors correctly; that fail-closed property lacks an abuse-case test. Add both fault cases and assert refusal before any multipart operation, with no publication or session mutation. Otherwise treating an unreadable record as absent could silently admit Complete over reclaimed bytes. Threat model: §14.5 Premature GC of a still-referenced fragment, §14.6–§14.7.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_670/review-b. Deferred, not addressed here: 7 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 3 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
