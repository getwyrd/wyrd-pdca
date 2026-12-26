No findings: the diff is clean on both advisory lenses.

- **Correctness:** the PUT, DELETE and Complete guards refuse unsupported conditions before mutation; PUT and Complete also refuse before reading the body (`crates/gateway-s3/src/dispatch.rs:331`, `crates/gateway-s3/src/dispatch.rs:450`, `crates/gateway-s3/src/multipart.rs:305`). The new tests check preserved object state, withheld bodies and subsequent multipart completion (`crates/server/tests/s3_write_conditions.rs:449`, `crates/server/tests/s3_write_conditions.rs:512`, `crates/server/tests/s3_write_conditions.rs:590`).
- **Reuse / simplification / efficiency:** the shared presence check removes the duplicated condition list and preserves CopyObject's existing response (`crates/gateway-s3/src/write_condition.rs:23`, `crates/gateway-s3/src/copy.rs:107`). No actionable cleanup found.

Validation used the frozen gate logs; no builds or tests were rerun. They record all eight new tests passing with the fix, seven failing without it while the unconditional control passes, and the existing CopyObject suite passing. All patch context and added lines were verified against `$PDCA_TARGET`.

<!-- pdca:leaf-complete -->
