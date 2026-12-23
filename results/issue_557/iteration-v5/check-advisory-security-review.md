Assets: fragment integrity/durability, metadata/namespace, commit authority and pending leases; boundaries: custodian delete authority ↔ metadata authority ↔ D-server storage (§14.1–§14.2).

No security findings. The diff strengthens the premature-GC defence; no weakened mitigation or threat-model mismatch identified.

- Lease revocation pins the exact stored bytes and precedes protection-set reads (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2058`). Invalid entries are skipped, commit errors abort before deletion, and unfinished reclamation retains its ledger evidence (`crates/custodian/src/gc.rs:2097`, `crates/custodian/src/gc.rs:2121`, `crates/custodian/src/gc.rs:646`). Reader grace, retirement holds and the default `Defer` policy remain intact. Rubric: §14.5 Premature GC and Torn write / half-commit.
- Abuse-case coverage exercises publication and renewal with fresh/stale reads and a zero-valued writer clock, interrupted deletion, unknown commit outcomes and canonical-key validation (`crates/custodian/tests/gc_expired_lease_race.rs:195`, `crates/custodian/tests/gc_expired_lease_race.rs:759`, `crates/custodian/tests/gc_expired_lease_race.rs:815`, `crates/custodian/tests/gc_expired_lease_race.rs:885`). Seeded DST asserts byte preservation and reaches both winners (`crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/custodian.rs:8745`). Rubric: §14.6–§14.7 Premature GC / lease expiry.

Frozen evidence: `C4-verify` reports all 13 added tests passing with the fix; `C4-ci` records both new DST tests passing. Overall CI remains failed at the network reach assertion (`crates/dst/tests/network.rs:2122`), and diff coverage is unavailable. This advisory does not override those gate results. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->
