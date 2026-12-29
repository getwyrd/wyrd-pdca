Assets: multipart metadata, leases and bulk fragments (§14.1); boundaries: gateway/core requests into metadata commit authority and D servers, with custodian reclamation (§14.2).

No security findings: the diff strengthens request validation and does not weaken a defence or require a threat-model update.

- `crates/core/src/multipart/stage.rs:329` rejects a zero chunk bound before either entry point performs storage I/O. `crates/core/tests/multipart_stage_zero_chunk_bound.rs:286` and `crates/core/tests/multipart_stage_zero_chunk_bound.rs:293` assert the named refusal and zero reads, commits, fragment writes and body polls; positive controls retain the valid bound of one. This supports the fail-closed posture in §14.5 “Write-path DoS / resource exhaustion.”
- `crates/core/src/multipart/stage.rs:1497` and `crates/core/src/multipart/stage.rs:2437` clarify existing Abort behaviour without changing session fences, write deadlines or reclamation. The tests at `crates/core/tests/multipart_upload_part_stage.rs:4183` and `crates/core/tests/multipart_upload_part_stage.rs:4208` verify durable owned entries, fragment-position evidence for the unseen Abort, and no fragment writes for the observed Abort. Existing fence-refusal assertions remain intact, consistent with §14.5 “Torn write / half-commit observable” and “Premature GC,” and §14.6–14.7.

Read-only review of the target and frozen gate evidence. The supplied CI log records both Abort tests passing; verification records both zero-bound tests failing before the fix and passing afterward. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->
