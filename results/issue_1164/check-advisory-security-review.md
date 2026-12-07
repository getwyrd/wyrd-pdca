Assets/boundaries touched: supply-chain integrity protecting §14.1 assets through build-time dependency admission (§14.3, §14.5, §14.7); no runtime §14.2 boundary changes.

No security findings. The diff strengthens the existing supply-chain defence.

- `deny.toml:86` and `deny-all-features.toml:62` explicitly enable whole-graph unmaintained-advisory checks. Existing unsound-advisory scope and waivers remain intact; no dependency, feature, build script or CI action is added. This supports §14.5 **Supply-chain compromise** and the §14.7 **Supply-chain** test mapping without requiring a threat-model update.
- `xtask/tests/fdb_harness.rs:1233`, `xtask/tests/fdb_harness.rs:1326` and `xtask/tests/fdb_harness.rs:1362` strengthen regression protection: both configurations must actively set both scopes, and synthetic cases reject commented, absent, narrowed and misplaced settings. The helper reads repository configuration, introduces no runtime untrusted-input boundary, and preserves the relevant defence-testing intent of §14.6–§14.7.

Evidence limit: `gate-logs/C4-verify.log` records passing xtask tests with green-only verification. `gate-logs/C4-ci.log` records a 7,200-second timeout during workspace tests, before advisory-wall results; this review therefore does not claim both walls passed. No builds or tests were run for this reading review.

<!-- pdca:leaf-complete -->
