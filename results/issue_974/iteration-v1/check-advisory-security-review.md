Assets: multipart metadata/leases and staged fragments; boundaries: admitted caller → metadata/D-server storage, and the custodian cleanup handoff (§14.1–§14.2).

No security findings. The diff strengthens request validation and has no adverse security effect identified.

- `crates/core/src/multipart/stage.rs:329`: rejects a zero chunk bound before either entry point performs storage operations or consumes the body. The regressions at `crates/core/tests/multipart_stage_zero_chunk_bound.rs:282` and `crates/core/tests/multipart_stage_zero_chunk_bound.rs:296` assert the typed refusal and absence of effects; the bound-of-one control remains valid. This supports the fail-closed posture in §14.5 Write-path DoS / resource exhaustion.
- `crates/core/src/multipart/stage.rs:1495` and `crates/core/src/multipart/stage.rs:2430`: the abort wording describes existing behavior without relaxing the intent's session fence or changing reclamation. Tests at `crates/core/tests/multipart_upload_part_stage.rs:4185` and `crates/core/tests/multipart_upload_part_stage.rs:4208` pin both observation paths, check durable owned-entry evidence, and require no fragment writes when the abort is observed. No mitigation regression or missing abuse-case test introduced by this diff was found against §14.5 Torn write / half-commit observable, §14.5 Premature GC, and §14.6–§14.7. No threat-model update is needed for these changes.

Reading-only review against the target's threat model, SECURITY.md, and relevant ADRs. Frozen C4-ci and C4-verify logs confirm the new tests passed and the zero-bound refusals failed before the fix. No build or test suite was run for this review.
<!-- pdca:leaf-complete -->
