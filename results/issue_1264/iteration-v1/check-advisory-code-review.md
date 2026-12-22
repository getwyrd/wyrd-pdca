- NEEDS-HUMAN [impl] — `crates/telemetry/src/lib.rs:301`: Dropping the last Prometheus provider handle inside a madsim runtime now attempts to create an OS thread. The frozen `gate-logs/T4-batch-review.log` reports that madsim rejects `pthread_attr_init` and Rust asserts its success, so this call panics instead of returning the `Err` handled at `crates/telemetry/src/lib.rs:316`. Consequently, the documented leak fallback is bypassed; dropping telemetry during unwinding can abort the process. Provide a simulator-safe final-release path and a seeded DST regression for it. The three batch-review entries are duplicates of this one defect; the existing DST metric capture avoids the OpenTelemetry runtime (`crates/dst/tests/custodian.rs:458`), so the green CI run does not exercise this case.

No additional correctness or reuse/simplification/efficiency findings.

Validation note: `gate-logs/C4-verify.log` shows GREEN passing in 1.00 s and RED running one test, reaching the forced last-handle-drop stage, and exiting through the five-second watchdog (`crates/telemetry/tests/meter_drop_under_dispatch_rebuild.rs:143`). Its subsequent “WITHOUT running a test” classification contradicts that output; this is not evidence that the regression test failed to compile or execute. Review used the frozen evidence; no builds were rerun and no target files were changed.

<!-- pdca:leaf-complete -->
