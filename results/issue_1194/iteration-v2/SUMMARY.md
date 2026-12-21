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
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.17s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1194’s streamed S3 UploadPart and paginated ListParts: one idle-deadline defect remains despite an independently reproduced 21-test red→green.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The part-serving contract has observable status, integrity, state, paging and cancellation criteria, with explicit exclusions; `brief.md:16`, `brief.md:167`. |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added test retained, all 21 tests compile and fail by assertion against the placeholders; `review-evidence/red.log:200`. |
| C3 Change | PASS | The change fits the agreed part-serving slice, leaves Complete to #670, and updates the living architecture; `target/crates/server/src/multipart.rs:347`, `target/crates/gateway-s3/src/multipart.rs:223`, `target/docs/design/architecture/06-runtime-view.md:104`. |
| C4 Verification (red→green) | PASS | Stash/restore independently reproduces 21 assertion failures then 21 passes; the full-CI rerun is limited by the snapshot’s missing advisory gitlink, while frozen CI passed; `review-evidence/red.log:200`, `review-evidence/green.log:34`, `review-evidence/ci.log:5052`, `gate-logs/C4-ci.log:5707`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Enforce an already-expired transport-read deadline before accepting late data or EOF — the current ready-result branches can bypass the required RequestTimeout; `target/crates/gateway-s3/src/multipart_body.rs:142`, `target/crates/gateway-s3/src/multipart_body.rs:150`, `review-evidence/idle-probe.log:39`. |
| T1 Structure | PASS | Protocol handling stays behind the narrow gateway seam and core composition stays in server; commit ownership survives request cancellation without a new core protocol; `target/crates/gateway-s3/src/multipart.rs:417`, `target/crates/server/src/multipart.rs:397`. |
| T2 Shape | PASS | Parts use the existing strict parameter parser, computed pagination and timestamp/ETag renderers, so the response has a real resume point and does not fabricate absent metadata; `target/crates/gateway-s3/src/multipart_listing.rs:167`, `target/crates/gateway-s3/src/multipart_listing.rs:223`. |
| T3 Runtime | FAIL | A read resumed after its armed deadline can accept bytes or a clean end instead of failing; the quiet-client guarantee is incomplete even though the ordinary stall and slow-client cases pass; `target/crates/gateway-s3/src/multipart_body.rs:129`, `review-evidence/idle-probe.log:52`. |
| T4 Contribution | FAIL | One substantive batch-review finding remains; its ListParts deadline finding is settled by #1191, and the contribution-artifact audit is N/A until publish; `gate-logs/T4-batch-review.log:13`, `brief.md:173`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Discharge the reaper/operator merge-order obligation before ready/merge — #625 remains open, #633 is closed, and declaring the reaper in these tests does not establish deployment; `brief.md:191`, `review-evidence/prior-art.txt:9`, `target/crates/server/tests/s3_multipart_parts.rs:728`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the alpha slice’s operational limits — Complete remains a separate slice and 16 failed staged bodies can exhaust an upload’s slots until reaping; passing in-process tests does not decide deployment fitness; `brief.md:167`, `target/docs/design/architecture/06-runtime-view.md:104`. |

Source citations resolve inside the supplied disposable `$PDCA_TARGET`; bundle and evidence citations resolve in this review directory. This is advisory and does not make the acceptance decision.

**One implementation correction remains: enforce an armed idle deadline on ready results.** `PartBody::poll_next` polls the source before examining the timer. An empty piece checks the deadline, but a nonempty piece clears the timer and EOF ends successfully. If polling resumes after the deadline and the source has become ready, the read succeeds despite the elapsed bound. This is the first batch-review finding, independently confirmed at `target/crates/gateway-s3/src/multipart_body.rs:129`, `:142` and `:150`.

A scratch test crate includes the original source file without editing it. Two assertions arm a pending read, advance Tokio time beyond the 30-second bound, then make data or EOF ready. They observe `Ready(Some(Ok(...)))` and `Ready(None)` where a stalled-body error is required. Both assertions fail; all seven existing wrapper tests pass (`review-evidence/idle-probe.log:23`, `:39`, `:45`, `:52`). This proves the wrapper behavior, not an observed end-to-end late-body commit. The builder should check the already-armed deadline before accepting either result and add coverage for both, preserving the rule that time spent staging with no pending read does not count against the client. Re-run the local diagnostic with `cargo test --offline --manifest-path pdca-reviewer-1194-probe/Cargo.toml`.

**The normal contract is supported by real red→green execution.** The disposable target identifies its base as `f7a42d45160996682fdffdd1275b54adc9dfa554`. I stashed the tracked patch, retained the added test, ran `cargo test --offline -p wyrd-server --test s3_multipart_parts`, restored the stash, verified unchanged file hashes, and ran the same command again. The results are 0/21 passing before and 21/21 afterward (`review-evidence/red.log:200`, `review-evidence/green.log:34`). Reverse-apply checking also confirms that `patch.diff` matches the supplied target. This target is usable; the coverage gate’s inability to apply to `origin/main` is a stack/base-state caveat, not a compilation defect.

The carry-forward corrections are present and exercised: SDK operation deadlines (`target/crates/server/tests/s3_multipart_parts.rs:825`), stalled signed/unsigned/aws-chunked bodies (`:2060`), and ready-empty-piece expiry tests (`target/crates/gateway-s3/src/multipart_body.rs:235`). The ListParts race test proves an abort inside the summary scan is followed by a rejecting session read (`target/crates/server/tests/s3_multipart_parts.rs:2322`); the held-commit test proves cancellation does not abandon settlement (`:2631`).

**Frozen gates have distinct evidentiary limits.** Every supplied gate log was inspected; instance-root wrappers were not assumed to exist in the target checkout.

| Gate evidence | Adjudication |
|---------------|--------------|
| C4-ci | Frozen log records actual typos, docs lint/render, fmt, clippy, build, tests, dependency checks and DST, ending successfully (`gate-logs/C4-ci.log:11`, `:5707`). Independent rerun passes fmt, clippy, build, the changed suites, conformance, statics and DST, but exits 1 because the snapshot lacks the advisory-db gitlink: one index test fails and the dependency audit cannot start (`review-evidence/ci.log:4378`, `:5052`). |
| C4-verify | Independently reproduced: 21 assertion failures before the fix and 21 passes after; agrees with `gate-logs/C4-verify.log:209`. |
| C4-diff-cov | Coverage was not measured: the wrapper stopped at application to `origin/main`; no patch verification failure is inferred (`gate-logs/C4-diff-cov.log:10`). |
| C5-mutants | Incomplete: 105 mutants discovered, baseline passed, one missed mutation reported, then interruption at the 7,200-second bound; no full survivor count is justified (`gate-logs/C5-mutants.log:6`, `:11`). The reported OR-to-XOR mutation is equivalent because the shifted epoch and u64 sequence occupy disjoint bits (`target/crates/server/src/lib.rs:403`). |
| T4-batch-review | One confirmed deadline defect above; decline the ListParts body-read deadline finding as already deferred to #1191 (`gate-logs/T4-batch-review.log:13`, `brief.md:173`). |
| T4-contribution | N/A: contribution artifacts are intentionally drafted later; the substantive audit re-runs at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | Independently passed both original clippy commands for the TiKV crate and server feature arms (`review-evidence/host-tikv.log:104`, `:205`), agreeing with the frozen log. This is compilation evidence, not a running TiKV service. |

The independent CI limitation is environmental, not an undischarged patch build requirement: `git ls-files -s .github/advisory-db` returns no entry in the supplied synthetic index, while this patch changes neither that pin nor its checker (`target/xtask/tests/advisory_db.rs:65`). The frozen original-worktree log records fetching the pinned database and executing the actual dependency audits (`gate-logs/C4-ci.log:4998`, `:5003`, `:5024`, `:5043`). No missing-log escalation or invented C4 patch failure is warranted.

**The remaining human decision concerns deployment and sequencing.** Both named build dependencies, typos and the docs renderer, executed successfully here. The runtime evidence deliberately uses redb in memory and real local chunk storage, as the brief requires; it does not demonstrate a deployed reaper. Read-only GitHub investigation found [#625 still open](https://github.com/getwyrd/wyrd/issues/625) and [#633 closed](https://github.com/getwyrd/wyrd/issues/633), so the explicit readiness/merge obligation remains for sign-off (`brief.md:191`; `review-evidence/prior-art.txt:9`). An open umbrella issue is not itself proof that its implementation is absent.

Prior-art checks used the affected multipart router, server adapter and server root paths, plus closed/unmerged work and #647’s changed-file list; no duplicate implementation of these verbs surfaced (`review-evidence/prior-art.txt:2`). The rejected #508/#669 failure classes listed in `brief.md:215` have corresponding assertions in the new suite. Settled deferrals are not re-raised: slot compensation #1188, topology #1189 (also marked at `target/crates/server/src/multipart.rs:611`), wide-scheme capacity #1190, ListParts body deadline #1191, and existing core DST deferrals #660/#665. The capability-probe smell test found no new probe masking an eager-load cause; clock and target checks enforce actual session invariants.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1194 (UploadPart and ListParts)

**Bottom line:** I could not break the fix. The red→green proof holds, and it runs the real production path. Three targeted mutations, including the two that got past earlier rounds, all turn a test red. Both T4 blockers are things the builder can clear. One reproduces but has little practical effect. The other is a deferral the brief already settled, but the code has no marker for it, so the T4 reviewer couldn't see that.

## Evidence re-run

- Ran `cargo test -p wyrd-server --test s3_multipart_parts` on a scratch copy of `$PDCA_TARGET`: **21 passed** (39 s). The frozen `gate-logs/C4-verify.log` shows all 21 red on the base. They fail on an assertion (`501 NotImplemented` at `crates/server/tests/s3_multipart_parts.rs:930`), not a build error. The tests start the gateway through `serve_s3`, so they go through the real router, SigV4, the decoder, the adapter, and staging. Only the metadata store is a wrapper around redb's in-memory store. The `check-gates.json` claim "21 test(s) ran red" is warranted.
- Mutations I applied, all caught:
  - Deleted the direct `PartBodyError` match at `crates/gateway-s3/src/error.rs:341-343` (iteration 1's unpinned lines). `a_part_body_that_sends_nothing_is_a_request_timeout` goes red: `500 InternalError` instead of `400 RequestTimeout` on the Signed form. That gap is closed.
  - Deleted ListParts' second session read (`crates/server/src/multipart.rs:487-492`, the #669 v2 mutant). `an_upload_aborted_while_its_parts_are_read_lists_no_part_set` goes red.
  - Moved the clock check (`crates/server/src/multipart.rs:389`) ahead of the state answer (`:382`). Leg H goes red: `503` for an Aborting foreign-clock upload where `404 NoSuchUpload` is expected.

## Findings

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_body.rs:142-153`: **T4 blocker 1 reproduces.** My scratch unit test used a transport that returns `Pending` on the first poll, which starts the 30 s timer. It then advanced the paused clock 35 s, and on the next poll the transport had a byte ready. `PartBody` returned the byte instead of `Stalled`. The empty-piece branch checks the deadline against the clock (`:136-139`), but the non-empty branch (`:142`) and the end-of-body branch (`:150`) don't. Core's rule for this same bound says the opposite: an answer "only seen at or past the deadline … is as late as no answer … a late body answer proves nothing" (`crates/core/src/multipart/stage.rs:65-72`). The patch effectively turns core's bound off (`PART_BODY_READ_MILLIS = W_SESSION_MILLIS`, 30 days, `crates/server/src/multipart.rs:232`), so `PartBody` is now the only quiet-client bound, and it doesn't follow core's rule. The practical effect is small. It only happens when the task is polled late after the timer fires (a loaded runtime), and the result is a body that gets accepted, never wrong bytes committed. The builder can fix it either way:
  - check the armed deadline in both Ready branches, as `:137` already does, and add a paused-clock unit test like the one above; or
  - record the finding as rejected in `review-rejected.md`, with the reason: a ready byte is progress, and the timer can't tell when that byte arrived.

  Either one clears the gating T4 row.
- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart.rs:297` (ListParts reaches it through `:201` and `:357`): **T4 blocker 2 is already deferred by the brief.** The brief lists "a request-body deadline for ListParts' body check (#1191)" as out of scope, and under the rubric a deferral is settled, so this is not a defect in this diff. But the code has no `// deferred: #1191` marker at this call. The only markers are in `crates/gateway-s3/src/streaming.rs:52`, `:477` and `:625`. That's why the T4 reviewer flagged it, and it will flag it again next round. Add the marker at the ListParts body check, or record the finding in `review-rejected.md` citing #1191.

## Attempts that failed (not defects)

- **Truncated body read as a clean end.** Unlike the PUT arm, the UploadPart arm has no declared-length guard. hyper 1.13 sends an "incomplete" error when the body sender is dropped (`hyper-1.13.0/src/proto/h1/dispatch.rs:575-579`). So a short body becomes `PartBodyError::Torn`, which answers `400 IncompleteBody`. For `aws-chunked`, a mismatched `x-amz-decoded-content-length` is refused by the decoder (`crates/gateway-s3/src/streaming.rs:415`, `:642`).
- **Abort racing a part that is staging.** Core answers `NoSuchUpload` for this (`crates/core/src/multipart/stage.rs:1475-1476`), not a `500`.
- **New `GatewayError::ForeignClock` arm vs. the brief's "no new arm".** The brief's "no new arm" refers to `MultipartRefusal`. Before this patch, no `GatewayError` mapped to `503`. The enum is deliberately exhaustive (`crates/gateway-core/src/lib.rs:496-498`), the S3 `classify` is its only wire mapping, and `06-runtime-view.md:104` documents the `503` and the alarm. That meets the docs-currency rule.
- **Possible gap outside the brief (not raised as a finding).** UploadPart doesn't require `Content-Length` (or `x-amz-decoded-content-length` for `aws-chunked`). The PUT arm answers `411` when they're missing (`crates/gateway-s3/src/dispatch.rs:265-283`). Body size is still capped by `MAX_PART_CHUNKS`, and the brief doesn't ask for this check. If it's wanted, it belongs in a new issue, not this PR.

## Gate notes

- C4 diff coverage was never measured, because the patch's base is stacked on #668, #1192 and #1193, which aren't on `origin/main` (`gate-logs/C4-diff-cov.log`). That's a harness limit, not a refutation. C5 mutants are still pending.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/multipart_body.rs:142`: Ready nonempty data clears an already-armed idle deadline without checking whether it expired; ready EOF bypasses it too at `crates/gateway-s3/src/multipart_body.rs:150`. If the task resumes after the deadline with either result ready, a body can finish and commit instead of answering `400 RequestTimeout`. The new deadline check covers only ready empty pieces and pending reads. Check an existing deadline before accepting data or EOF, preserving the exemption for time spent not reading, and add regression coverage for both late-ready branches. This confirms the frozen T4 timeout finding.

No additional reuse, simplification, or efficiency findings. The frozen T4 ListParts body-deadline finding is explicitly deferred to #1191 in the brief and is not re-raised.

Validation used the frozen gate evidence: CI passed; all 21 integration tests passed with the patch and failed by assertion without it. Diff coverage was not measured. No builds were rerun and the target was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk data, multipart metadata/commit state, leases and audit events; boundaries: Internet → L1 gateway, gateway → metadata/D servers, and bucket/key isolation.

- NEEDS-HUMAN [impl] — An expired UploadPart idle deadline can be discarded. At `crates/gateway-s3/src/multipart_body.rs:142`, a ready nonempty piece clears the armed timer without checking its deadline; `crates/gateway-s3/src/multipart_body.rs:150` likewise accepts EOF. If polling resumes after the deadline and transport progress is now ready, the request continues or completes instead of failing `RequestTimeout`. This makes the new quiet-client resource bound fail open under scheduling delays: the slot/lease protection described at `crates/gateway-s3/src/multipart_body.rs:39` is not consistently enforced (§14.4 Gateway / Denial of service; §14.5 Write-path DoS / resource exhaustion). Preserve the expired-deadline check when resuming an armed read. Add a controlled-clock regression that first arms the timer on `Pending`, advances beyond the idle budget without polling the body, then resumes with ready data or EOF; both cases should return `PartBodyError::Stalled`. Existing empty-piece and continuously pending tests do not cover these branches.

No other in-scope security findings. The explicitly deferred slot-release, placement, wide-scheme capacity and ListParts body-deadline issues are not reopened. Review was read-only; no builds or tests were run. Frozen C4 evidence reports all 21 multipart integration tests passing.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Enforce an already-expired transport-read deadline before accepting late data or EOF — the current ready-result branches can bypass the required RequestTimeout; `target/crates/gateway-s3/src/multipart_body.rs:142`, `target/crates/gateway-s3/src/multipart_body.rs:150`, `review-evidence/idle-probe.log:39`.
- [ ] T5 Judgment — Discharge the reaper/operator merge-order obligation before ready/merge — #625 remains open, #633 is closed, and declaring the reaper in these tests does not establish deployment; `brief.md:191`, `review-evidence/prior-art.txt:9`, `target/crates/server/tests/s3_multipart_parts.rs:728`.
- [ ] Validation — fitness-to-purpose — Accept the alpha slice’s operational limits — Complete remains a separate slice and 16 failed staged bodies can exhaust an upload’s slots until reaping; passing in-process tests does not decide deployment fitness; `brief.md:167`, `target/docs/design/architecture/06-runtime-view.md:104`.
- [ ] `crates/gateway-s3/src/multipart_body.rs:142-153`: **T4 blocker 1 reproduces.** My scratch unit test used a transport that returns `Pending` on the first poll, which starts the 30 s timer. It then advanced the paused clock 35 s, and on the next poll the transport had a byte ready. `PartBody` returned the byte instead of `Stalled`. The empty-piece branch checks the deadline against the clock (`:136-139`), but the non-empty branch (`:142`) and the end-of-body branch (`:150`) don't. Core's rule for this same bound says the opposite: an answer "only seen at or past the deadline … is as late as no answer … a late body answer proves nothing" (`crates/core/src/multipart/stage.rs:65-72`). The patch effectively turns core's bound off (`PART_BODY_READ_MILLIS = W_SESSION_MILLIS`, 30 days, `crates/server/src/multipart.rs:232`), so `PartBody` is now the only quiet-client bound, and it doesn't follow core's rule. The practical effect is small. It only happens when the task is polled late after the timer fires (a loaded runtime), and the result is a body that gets accepted, never wrong bytes committed. The builder can fix it either way:
- [ ] `crates/gateway-s3/src/multipart.rs:297` (ListParts reaches it through `:201` and `:357`): **T4 blocker 2 is already deferred by the brief.** The brief lists "a request-body deadline for ListParts' body check (#1191)" as out of scope, and under the rubric a deferral is settled, so this is not a defect in this diff. But the code has no `// deferred: #1191` marker at this call. The only markers are in `crates/gateway-s3/src/streaming.rs:52`, `:477` and `:625`. That's why the T4 reviewer flagged it, and it will flag it again next round. Add the marker at the ListParts body check, or record the finding in `review-rejected.md` citing #1191.
- [ ] `crates/gateway-s3/src/multipart_body.rs:142`: Ready nonempty data clears an already-armed idle deadline without checking whether it expired; ready EOF bypasses it too at `crates/gateway-s3/src/multipart_body.rs:150`. If the task resumes after the deadline with either result ready, a body can finish and commit instead of answering `400 RequestTimeout`. The new deadline check covers only ready empty pieces and pending reads. Check an existing deadline before accepting data or EOF, preserving the exemption for time spent not reading, and add regression coverage for both late-ready branches. This confirms the frozen T4 timeout finding.
- [ ] An expired UploadPart idle deadline can be discarded. At `crates/gateway-s3/src/multipart_body.rs:142`, a ready nonempty piece clears the armed timer without checking its deadline; `crates/gateway-s3/src/multipart_body.rs:150` likewise accepts EOF. If polling resumes after the deadline and transport progress is now ready, the request continues or completes instead of failing `RequestTimeout`. This makes the new quiet-client resource bound fail open under scheduling delays: the slot/lease protection described at `crates/gateway-s3/src/multipart_body.rs:39` is not consistently enforced (§14.4 Gateway / Denial of service; §14.5 Write-path DoS / resource exhaustion). Preserve the expired-deadline check when resuming an armed read. Add a controlled-clock regression that first arms the timer on `Pending`, advances beyond the idle budget without polling the body, then resumes with ready data or EOF; both cases should return `PartBodyError::Stalled`. Existing empty-piece and continuously pending tests do not cover these branches.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) unverifiable — gate exceeded its 7200s timeout
- [ ] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 2 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1194/review-
- [ ] **ListParts promises an unachievable response-time state guarantee.** `brief.md:61-63` requires `404` whenever the session becomes `Aborting` after the first read but before the answer. A final re-read still permits an abort between that read and sending the response. The target's `crates/traits/src/lib.rs:1275-1284` guarantees an observation instant for each read/scan, not protection through response delivery; `crates/core/src/multipart/answers.rs:582-589` judges only the supplied state. Revise F to name the observation point and require the test wrapper to commit the abort before the post-scan session read. The literal broader promise would require additional synchronization absent from Scope.
- [ ] **The no-staging promises have an oracle that permits staging.** D and G (`brief.md:45-49`, `:64-69`) check the refusal and unchanged ListParts, while the invariant (`:114-116`) requires copy and wrong-target requests to write nothing. Core reserves before consuming the body (`crates/core/src/multipart/stage.rs:1521-1526`), and stopped staging retains its reservations/owned records (`:619-620`), without committing a listed part. An implementation that stages and then refuses can therefore satisfy these prescribed observations. Require zero metadata commits and zero fragment writes after a pre-request mark for these cases, extending H's existing no-commit oracle.
- [ ] **Leg C does not prove its claimed reader-lifetime property.** `brief.md:173-175` says C proves that the decoder reader stops when staging does, but C (`:38-44`) observes only HTTP answers, ETags, and listed parts. None observes reader termination after consumer cancellation or early refusal. This distinction exists in the target: `crates/gateway-s3/src/streaming.rs:204-210` spawns a reader that notices receiver loss only after `next_chunk()` returns; staging can stop before consuming the body (`crates/core/src/multipart/stage.rs:2104-2106`). Either add an observable reader-drop/termination assertion through the UploadPart path or explicitly delegate that proof to #1192 and remove the unsupported claim about C.
- [ ] **The prescribed salvage inputs do not resolve.** `brief.md:186-194` directs Do to salvage the prior test harness and tests from `results/issue_669/s3_multipart_parts.rs` and references `results/issue_669/iteration-v2/patch.diff`. Neither path exists in the supplied cwd or target. With “Do reads ONLY this file” (`:3`), the plan leaves an unavailable implementation input implicit. Replace these instructions with self-contained requirements, or identify and supply the exact artifacts through the permitted input mechanism; their contents and claimed prior review cannot be assumed from this bundle.
- [ ] size backstop — this slice is behaving oversized: production logic is 173 KB, tests 132 KB (threshold 150 KB of logic); patch touches 19 production file(s), 8 test file(s) (threshold 15 production files); the mutation gate ran out its timeout on the bundle diff. Recommend answering `iterate-plan` at sign-off and authoring the split in the re-plan (`pdca split`), rather than `iterate-do`: a slice that is too big yields implementation-shaped findings every round, and splitting authors briefs, which is Plan's beat.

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
- Iteration delta (if iterating): Keep the slice whole; no production design problem. Rebuild to clear the red T4 batch-review gate: - crates/gateway-s3/src/multipart_body.rs PartBody::poll_next: when a read's stall timer is armed, check its deadline against the runtime clock before accepting a ready non-empty piece (:142) or end-of-body (:150), as the empty-piece branch already does; a late-seen answer counts as no answer (core's rule, crates/core/src/multipart/stage.rs:64-71). Keep the rule that time with no pending read does not count. Add paused-clock unit tests: arm on Pending, advance past 30 s without polling, then make data / EOF ready -> PartBodyError::Stalled for both. - ListParts body-read deadline finding (crates/gateway-s3/src/multipart.rs:201/:297): out of scope (#1191, brief Scope). Record it as rejected in review-rejected.md citing #1191 and add a `// deferred: #1191` marker at the ListParts body check.
- By / date: Eduard Ralph / 2026-12-10

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
