Assets: multipart metadata, staging leases and chunk fragments; boundaries: gateway/core request validation, metadata commit authority and D-server writes, with custodian reclamation evidence (§14.1–§14.2).

No security findings. The diff strengthens request validation and clarifies existing abort behavior without weakening a defence or requiring a threat-model update.

- `crates/core/src/multipart/stage.rs:329` rejects a zero `max_part_chunks` through the shared check before either entry point performs I/O (`:1278`, `:1531`). The tests at `crates/core/tests/multipart_stage_zero_chunk_bound.rs:279` and `:290` assert the named refusal and absence of effects; `:300` preserves the valid bound of one. This supports fail-closed resource handling (§14.5 Write-path DoS / resource exhaustion; §14.6).
- `crates/core/src/multipart/stage.rs:1500` and `:2431` only clarify existing abort handling. The added tests at `crates/core/tests/multipart_upload_part_stage.rs:4182` and `:4206` check both outcomes, including durable ownership records (`:4166`), fragment-to-record coverage (`:4196`) and no fragment writes after an observed abort (`:4215`). Commit fencing, write deadlines and reclamation safeguards remain unchanged (§14.5 Torn write / half-commit observable and Premature GC; §14.6–§14.7).

Reading-only review of the target, SECURITY.md, threat model and relevant ADRs. Frozen gate evidence records both abort tests passing, all three bound tests passing, and both zero-bound tests failing without the fix. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
