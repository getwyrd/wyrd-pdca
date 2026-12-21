Assets: fragment integrity, metadata/chunk maps, commit point and leases; boundaries: CLI/admin composition → metadata authority and fragment storage, with custodian GC interaction (§14.1–§14.2).

No security findings. This diff strengthens existing defences against inode reuse.

- `crates/server/src/cli/put_get.rs:108` and `crates/server/src/cli/store.rs:375` use the existing `ChunkIds` minter, removing deterministic fragment/lease identity reuse when an inode is reissued. The write-phase ordering and atomic publication guards remain intact (`crates/core/src/write.rs:398`, `crates/core/src/metadata/ops.rs:59`). This supports §14.5 **Torn write / half-commit observable** and **Premature GC**, under ADR-0019's existing probabilistic uniqueness assumption.
- `crates/server/tests/cli_chunk_ids_leave_the_inode.rs:72`, `:93`, `:166` and `:198` assert byte preservation after absent/stale counters, disjoint chunk IDs after deletion, and preservation of the winning concurrent writer's bytes with the loser unpublished. These cover the changed surface under §14.6–§14.7 **Torn write / atomicity** and **Premature GC**. Frozen `gate-logs/C4-verify.log` records all five cases failing without the fix and passing with it.
- `crates/server/tests/s3_bucket_delete.rs:908` updates the local-writer model's ID scheme; the refusal and unchanged-state assertions at `:1834` and `:1940` remain intact. Frozen `gate-logs/C4-ci.log` records all 30 bucket-deletion tests passing, preserving §14.5/§14.7 **A write racing a bucket's deletion** (ADR-0046).

Read-only source review and frozen gate evidence only; no builds or tests were run. No new dependency, unsafe code, disclosure, or fail-open path was identified.
<!-- pdca:leaf-complete -->
