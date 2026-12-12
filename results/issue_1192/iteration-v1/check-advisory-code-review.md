- NEEDS-HUMAN [impl] — `crates/gateway-s3/src/streaming.rs:372`: Preserve the transport error's cause chain. Replacing the original `BoxError` with `IncompleteBody(err.to_string())` discards every nested cause, and `StreamingError` exposes no `source()` (`crates/gateway-s3/src/streaming.rs:144`). Consequently, the existing `cause_chain` logging at `crates/gateway-s3/src/error.rs:155` becomes empty for these failures; a layered body error whose diagnosis lives in its source now loses that diagnosis. Retain the original error as the source while keeping the generic `400 IncompleteBody` response, and verify that a nested cause survives decoding.

No other introduced correctness bugs or actionable reuse, simplification, or efficiency findings identified. The shared transport-end check and abort-on-drop ownership are consistent with the brief.

Validation used the frozen evidence: C4-verify shows four assertion failures before the fix and all five tests passing afterward; C4-ci passes the existing decoder suites. Diff coverage was not measured because the patch did not apply to origin/main. The batch review's timeout findings concern the explicit #1191 deferral and are not re-raised here. No tests were rerun or target files modified.

<!-- pdca:leaf-complete -->
