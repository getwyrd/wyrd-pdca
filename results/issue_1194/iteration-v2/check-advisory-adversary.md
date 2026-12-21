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
