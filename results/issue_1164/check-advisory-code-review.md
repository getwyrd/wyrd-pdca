- No findings on either lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues. Both configs actively set `unmaintained = "all"` (`deny.toml:86`, `deny-all-features.toml:62`). The shared helper checks the advisory table, strips comments, and matches the complete key/value (`xtask/tests/fdb_harness.rs:1233`); both scope assertions use it, with positive and negative synthetic cases (`xtask/tests/fdb_harness.rs:1330`, `xtask/tests/fdb_harness.rs:1350`).

Validation: independently parsed both target configs as TOML. Frozen C4-verify evidence reports passing xtask tests (green-only). C4-ci remains unverifiable after its 7200-second timeout in server capacity tests; this review does not establish a completed CI or deny-wall run.

<!-- pdca:leaf-complete -->
