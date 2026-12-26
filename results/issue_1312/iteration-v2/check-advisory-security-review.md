Assets: metadata/namespace, multipart commit integrity, upload leases and ownership records; boundaries: gateway/core ↔ metadata authority (§14.1–§14.2).

No security findings. The diff preserves the existing defences and strengthens refusal attribution; no threat-model update is needed.

- `crates/core/src/metadata/stored_value.rs:125`, `crates/core/src/multipart/create.rs:422`: the prefix check rejects refusals naming unrelated keys, and an oversized admission ledger remains an error rather than absence or permission to admit. This preserves fail-closed admission (§14.5 Write-path DoS / resource exhaustion; ADR-0022, ADR-0045).
- `crates/core/src/multipart/commit.rs:1515`, `crates/core/src/multipart/stage.rs:1707`, `crates/core/src/multipart/stage.rs:2365`: refusal handling preserves read order and exact-byte ownership checks. Unrelated store failures retain uncertainty; commit preconditions and lease-clock checks remain intact (§14.5 Torn write / half-commit observable; Clock skew extends a lease or breaks GC timing; ADR-0015, ADR-0024).
- `crates/server/src/container_delete.rs:224`: sorted session processing can return NotEmpty or an error on the affected cases, never authorize deletion past an unreadable session. Fence ownership and cleanup remain enforced (§14.5 A write racing a bucket's deletion; ADR-0046). Existing abuse tests still assert refused writes publish nothing and malformed sessions prevent deletion (`crates/server/tests/s3_bucket_delete.rs:1979`, `crates/server/tests/s3_bucket_delete.rs:2806`; §14.6–§14.7).

Frozen evidence: `gate-logs/C4-verify.log` records 15 core tests passing with the fix and seven failing without it; `gate-logs/C4-ci.log` records the new bucket-delete cases and all 30 existing bucket-delete tests passing. Reviewed source and logs only; no builds or tests were run. Seeded fence coverage remains the recorded #1226 deferral.
<!-- pdca:leaf-complete -->
