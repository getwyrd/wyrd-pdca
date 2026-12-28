- NEEDS-HUMAN [impl] — `crates/chunkstore-fs/src/lib.rs:647`: **A recreated cursor directory can make a replacement root pass as the original store.** `resumed` checks only the chunk name. After an unmount or root replacement, a retried write recreating `after.chunk` satisfies that check; the remaining walk can return `next: None` from the replacement tree. The client then returns an incomplete listing successfully, allowing GC to sweep marks for omitted fragments still on the original volume (`crates/custodian/src/gc.rs:840`). Validate stable root/store identity across continuation requests and fail when it changes. Extend the root-loss regression to cover recreation of the cursor's chunk: its current write recreates chunk 3 while the cursor names chunk 1 (`crates/chunkstore-fs/tests/conformance.rs:291`). The frozen batch gate reports this same defect three times; this is one finding.

No additional correctness or actionable reuse, simplification, or efficiency findings. The repeated root-name scan is explicitly deferred to #1364.

Reviewed the target source and frozen gate evidence; no gates were rerun. CI and the binding red/green regression passed; the batch-review gate failed on the defect above.

<!-- pdca:leaf-complete -->
