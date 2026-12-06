Assets/boundaries: D-server fragment availability and coordination registration leases (§14.1); operator-to-D-server probes and D-server-to-L5 coordination (§14.2), exercised only in tests.

No security findings. This test-only diff has no production security effect and requires no threat-model update.

- `crates/server/tests/health_probe.rs:275` preserves the configured-address assertion, bounds retries, and retries only `AddrInUse`. The health-read witness delegates the backend result unchanged (`:192`); the target binds the probe before starting that reader (`crates/server/src/dserver.rs:993`). The new regression verifies the refused first address and subsequent retry (`crates/server/tests/health_probe.rs:1111`). No boundary check is weakened (§14.2; §14.6 abuse-case regression principle).
- Existing defensive assertions remain effective: unhealthy/erroring and stalled probes fail closed (`crates/server/tests/health_probe.rs:502`, `:685`), held Watch streams exhaust the concurrency limit (`:754`), connected watchers cannot pin shutdown (`:623`), and a failed bind revokes registration (`:1037`). The changed setup does not bypass these assertions (§14.4 Denial of service; §14.5 Write-path DoS / resource exhaustion; §14.6–14.7). No new abuse-case coverage gap was identified.

Reading review only; no builds or tests run. Frozen `gate-logs/C4-ci.log` records all 14 health-probe tests passing, but the overall CI gate timed out. `gate-logs/C4-verify.log` reports green-only verification, not an isolated red-to-green proof.

<!-- pdca:leaf-complete -->
