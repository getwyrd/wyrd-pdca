- No introduced correctness findings. The shared helper suppresses only post-publication release errors (`crates/core/src/write.rs:482`); all three callers retain publishing errors and conflicts (`crates/core/src/write.rs:695`, `crates/core/src/write.rs:768`, `crates/server/src/lib.rs:480`). The regression tests exercise failed releases, both applied and unapplied unknown outcomes, publishing failures, and fixture teardown (`crates/server/tests/published_write_release_fault.rs:199`, `crates/server/tests/published_write_release_fault.rs:350`, `crates/server/tests/published_write_release_fault.rs:821`).
- No actionable reuse, simplification, or efficiency findings. The three callers share one helper, which reuses `release` and avoids an empty cleanup commit (`crates/core/src/write.rs:482`).

Validation: inspected the target source and frozen gate logs; no builds were rerun. The recorded CI and TiKV checks passed. All seven regression tests passed with the fix; five failed when the production fix was reverted. This diff is clean on both advisory lenses.

<!-- pdca:leaf-complete -->
