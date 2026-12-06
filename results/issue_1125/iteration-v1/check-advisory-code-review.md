- NEEDS-HUMAN [impl] — `crates/server/tests/health_probe.rs:1118` and `crates/server/tests/health_probe.rs:1120`: Bound the new regression test's shutdown joins. Both raw `JoinHandle` awaits can hang the test binary indefinitely if shutdown stops progressing, and `let _ =` silently discards task panics and server errors. This violates the standing await-discipline rubric. Apply a timeout and assert both result layers, following the existing pattern at `crates/server/tests/health_probe.rs:615`; retain handles so timed-out tasks can be aborted. The three frozen batch-review entries describe this same finding.

No additional introduced correctness defects or substantive reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->
