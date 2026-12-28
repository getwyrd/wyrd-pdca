Assets: bulk chunk data / fragment integrity (§14.1); boundary: untrusted fragment bytes from the least-trusted D-server tier into storage verification and trusted readers (§14.2).

No security findings. This diff strengthens malformed-fragment rejection without weakening an existing defence.

- `crates/chunk-format/src/codec.rs:132` rejects trailing bytes after header verification and checked length arithmetic, before payload allocation or return. Existing truncation and payload-checksum checks remain intact. Storage propagates rejection on both put and get (`crates/chunkstore-fs/src/lib.rs:276`, `crates/chunkstore-fs/src/lib.rs:450`); repair excludes rejected fragments (`crates/core/src/repair.rs:125`). This preserves §14.5 “Malformed / malicious fragment parse” and “Silent bit rot / fragment corruption” (ADR-0019).
- Abuse-case coverage satisfies §14.6–§14.7 “Malformed-fragment parse”: `crates/chunk-format/tests/trailing_bytes.rs:41` checks exact rejection for multiple tails across empty, non-empty and extended-header fragments, while accepting the originals. The committed invalid vector and generator-consistency assertion (`xtask/src/vectors.rs:237`, `xtask/src/vectors.rs:278`) reinforce §14.5 “Multi-language client divergence” (ADR-0002). Frozen gate evidence records all three regression tests red before the fix and green afterward, existing checksum/truncation tests passing, and conformance passing.

No new dependency, unsafe code, sensitive error content, or threat-model mismatch was identified. Review was read-only; no build or tests were run.
<!-- pdca:leaf-complete -->
