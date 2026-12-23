- Correctness: no introduced bugs found in this diff. Reviewed revocation-before-reference ordering, conflict isolation, unknown commit outcomes, and retry evidence (`crates/custodian/src/gc.rs:542`, `crates/custodian/src/gc.rs:2094`), plus the regression and DST assertions (`crates/custodian/tests/gc_expired_lease_race.rs:647`, `crates/dst/tests/custodian.rs:8700`, `crates/dst/tests/network.rs:1866`).
- Reuse, simplification, and efficiency: no actionable findings. Revocation follows the existing bounded conditional-batch pattern and avoids rewriting already-revoked entries (`crates/custodian/src/gc.rs:975`, `crates/custodian/src/gc.rs:2111`).

Validation used the frozen gate evidence: `cargo xtask ci` passed, including the new DST properties and revised network race tests. The regression file passed all 14 tests with the fix; 10 failed against the base. Checks were not rerun. Settled follow-ups in the brief were not reopened.

<!-- pdca:leaf-complete -->
