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
