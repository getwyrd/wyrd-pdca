No additional diff-scoped findings in either advisory lens: introduced correctness bugs, or reuse/simplification/efficiency improvements. Reviewed the revocation and read ordering (`crates/custodian/src/gc.rs:543`), exact-value conditional batches and conflict/error handling (`crates/custodian/src/gc.rs:2052`, `crates/custodian/src/gc.rs:2117`), and the new regression and seeded race tests.

Frozen validation context: `gate-logs/C4-verify.log` confirms all 13 regression tests pass with the fix and 10 fail without it; the new DST properties also pass in `gate-logs/C4-ci.log`. Both CI attempts still fail at `crates/dst/tests/network.rs:2122`: the existing reachability assertion requires a late renewal to commit after fragment deletion, which revocation now prevents. The same failure prevents diff-coverage measurement. This is the already-reported gate/scope issue, not an additional advisory finding; the gate remains failed.

<!-- pdca:leaf-complete -->
