Assets: metadata/namespace, commit integrity, lease/orphan state, fragment durability and audit events; boundaries: zonal metadata and custodian maintenance (§14.1–14.2).

No security findings. No security effect was found in this diff.

- The split preserves the existing defences: atomic lease-conditioned publication (`crates/core/src/metadata/ops.rs:42`), orphan marking in the deletion transaction (`crates/core/src/metadata/ops.rs:159`), expired-lease refusal (`crates/core/src/metadata/pending.rs:239`), canonical orphan decoding (`crates/core/src/metadata/orphan.rs:192`), and placement CAS/bounds checks (`crates/core/src/metadata/resolve.rs:751`). These retain §14.5 Torn write / half-commit, Premature GC and Clock skew protections. Production blocks match the pre-move implementation apart from imports and module-local visibility; no dependency, unsafe-code, credential, transport or authorization surface is added. No threat-model update is needed.
- Abuse-case assertions remain intact (§14.6–14.7): all 46 relocated tests preserve their bodies/assertions, allowing dedentation and four formatting changes. Examples include malformed orphan rejection (`crates/core/src/metadata/orphan_mark_codec.rs:100`) and seeded placement races (`crates/core/src/metadata/placement_move.rs:793`). Existing tests still assert referenced-fragment retention (`crates/custodian/tests/gc.rs:326`), reader-safe grace (`crates/custodian/tests/gc.rs:851`) and exact-deadline commit refusal (`crates/core/tests/stream_lease_lapse.rs:358`). No new abuse-case coverage gap is introduced by this relocation.

Reading-only review against the target threat model, SECURITY.md and relevant ADRs. Frozen `gate-logs/C4-ci.log` records all 46 relocated tests and the cited GC/lease tests passing, but the overall CI gate timed out after 7,200 seconds; full CI remains unverifiable. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->
