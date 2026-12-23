Assets: bulk fragments, metadata/commit integrity, pending leases; boundaries: fenced custodian maintenance authority, authoritative metadata, and D-server storage (§14.1–§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence or missing abuse-case test was identified within scope.

- Lease revocation precedes staged and committed reference reads (`crates/custodian/src/gc.rs:542`). Exact-byte conditional writes revoke authority at expiry zero; commit errors stop the pass before deletion, and malformed values or noncanonical keys authorize no reclaim (`crates/custodian/src/gc.rs:2052`, `crates/custodian/src/gc.rs:2094`). Reader grace, retirement protection, and ledger retention remain enforced (`crates/custodian/src/gc.rs:840`, `crates/custodian/src/gc.rs:874`, `crates/custodian/src/gc.rs:646`). These preserve §14.5 Premature GC and Torn write / half-commit mitigations.
- Abuse-case coverage includes stale batches and zero-clock writers, interrupted deletion, unknown commit outcomes, and seeded commit/renewal races (`crates/custodian/tests/gc_expired_lease_race.rs:196`, `crates/custodian/tests/gc_expired_lease_race.rs:760`, `crates/custodian/tests/gc_expired_lease_race.rs:843`, `crates/dst/tests/custodian.rs:8729`). The revised network test asserts refusal of renewal after reclamation and retains publication-integrity checks (`crates/dst/tests/network.rs:1866`, `crates/dst/tests/network.rs:1871`), supporting §14.6–§14.7 Premature GC and lease-expiry coverage.

Reading review only; no builds or tests run. Frozen evidence reports CI success and all 14 new regression tests passing, with 10 failing when the production fix is reverted (`gate-logs/C4-ci.log`, `gate-logs/C4-verify.log`).
<!-- pdca:leaf-complete -->
