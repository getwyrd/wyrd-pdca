Assets: bulk fragments, metadata/namespace and commit point, pending leases; boundaries: buffered writer ↔ least-trusted D servers, writer ↔ zonal metadata, and writer ↔ custodian GC (§14.1–§14.2).

No security findings: no weakened defence or missing abuse-case coverage identified in this diff.

- Metadata failures stop new fragment calls and preserve the original error while draining other chunks (`crates/core/src/write.rs:302`, `crates/core/src/write.rs:545`, `crates/core/src/write.rs:582`). Publication remains conditional on successful completion (`crates/core/src/write.rs:627`), preserving §14.5 Torn write / half-commit observable and Premature GC.
- The CLI composition installs a finite timeout (`crates/server/src/cli/store.rs:250`), and the client bounds the complete fragment RPC (`crates/chunkstore-grpc/src/client.rs:461`). This strengthens availability at the D-server boundary under §14.4 Denial of service / §14.5 Write-path DoS / resource exhaustion. Tests cover both absent and incomplete responses, preserve the metadata error, and require no publication (`crates/server/tests/gateway_cluster.rs:407`, `crates/server/tests/gateway_cluster.rs:441`).
- Seeded coverage checks no post-fault dispatch, completion of unaffected chunks, concurrent reclamation, and survival of every referenced fragment (`crates/dst/tests/network.rs:2162`, `crates/dst/tests/network.rs:2411`, `crates/dst/tests/network.rs:2665`, `crates/dst/tests/network.rs:2690`), supporting §14.6–§14.7 Torn write / atomicity and Premature GC. The documented per-chunk failure and late-server-write exceptions remain explicit (`docs/design/architecture/06-runtime-view.md:32`).

Reading review only; no build or tests run. Frozen C4-ci and C4-diff-cov logs record the cited regressions passing; C4-verify records the core regression failing before the fix and passing after it. Advisory only; no acceptance decision.
<!-- pdca:leaf-complete -->
