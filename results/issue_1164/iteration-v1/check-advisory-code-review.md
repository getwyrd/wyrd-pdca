- No introduced correctness defects found. `deny.toml:83` and `deny-all-features.toml:58` actively set the intended scope. The helper at `xtask/tests/fdb_harness.rs:1233` checks comments, table boundaries, and exact key/value pairs; the assertions and synthetic cases at `xtask/tests/fdb_harness.rs:1330` exercise the intended behavior.
- No actionable reuse, simplification, or efficiency findings. Both keys and both configs share the small helper at `xtask/tests/fdb_harness.rs:1233`; no equivalent reusable helper was found in xtask.

Validation: both target configs parsed successfully with the expected advisory scopes. Frozen C4-ci evidence records the extended test and both advisory checks passing. C4-verify is green-only, as agreed in the brief; builds and independent mutation runs were not repeated during this read-only review.

<!-- pdca:leaf-complete -->
