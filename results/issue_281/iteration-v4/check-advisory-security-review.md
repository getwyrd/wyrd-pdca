Assets: bulk chunk data / fragment integrity (§14.1); boundary: untrusted D-server/storage bytes entering the reader and maintenance paths (§14.2).

No security findings. This diff strengthens the existing malformed-fragment defence without weakening another mitigation.

- `crates/chunk-format/src/codec.rs:133` rejects trailing bytes after header verification and checked length arithmetic; accepted payloads still pass their checksum check. `crates/chunk-format/src/error.rs:79` exposes only a fixed error message. Storage verification and repair continue to reject decoder errors (`crates/chunkstore-fs/src/lib.rs:167`, `crates/core/src/repair.rs:125`). This preserves §14.5 Malformed / malicious fragment parse and Silent bit rot / fragment corruption (ADR-0019).
- `crates/chunk-format/tests/trailing_bytes.rs:38` asserts rejection for empty, non-empty and extended-header fragments with extra bytes, while checking the originals remain readable; `crates/chunk-format/tests/trailing_bytes.rs:78` preserves truncation and payload-corruption assertions. The new invalid vector requires the specific rejection (`docs/design/specs/conformance/invalid/v1/trailing-bytes.reason.txt:1`). These cover the changed surface under §14.6–§14.7 Malformed-fragment parse.
- `docs/design/specs/chunk-format/v1.md:120` documents the rejection rule. `xtask/src/main.rs:1841` uses the extracted generator, and `xtask/src/vectors.rs:287` checks both fixture membership and exact contents. This preserves §14.5 Multi-language client divergence mitigation (ADR-0002); no dependency, feature, build-script or CI-action changes widen the supply chain. The existing threat model remains applicable.

Read-only review; no builds or tests run. Frozen `C4-verify.log` records four tests passing with the fix and three failing without it. Frozen `C4-ci.log` records existing checksum tests, the generator consistency test, and all five valid plus seven invalid conformance vectors passing.
<!-- pdca:leaf-complete -->
