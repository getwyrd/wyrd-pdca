Assets: bulk fragments, retirement/grace metadata, and the audit log; boundaries: the custodian’s L4 delete authority, L4/L5 metadata/coordination, and D-server storage.

- No security findings. The change anchored at `crates/custodian/src/retirement/marks.rs:484` preserves unreadable orphan marks and hands their grace obligation to a settlement record atomically with retirement progress, under the existing obligation precondition (`crates/custodian/src/retirement.rs:1024`). Settlement replacement derives its position and grace from the validated obligation. The existing clock source (`crates/custodian/src/retirement.rs:1007`), settlement preconditions and grace checks (`crates/custodian/src/vacated.rs:208`), and GC settlement guards (`crates/custodian/src/gc.rs:791`, `crates/custodian/src/gc.rs:891`, `crates/custodian/src/gc.rs:1001`) remain intact. No weakening identified under §14.5 Premature GC, Clock skew, Torn write, or Oversized metadata value.

The diff preserves staged-record holds and adds assertions for malformed/oversized marks, repaired and reclaiming marks, full reader grace, and bounded drain work (§14.6–14.7). Its threat-model update describes the added retirement coverage. No new dependency, unsafe code, credential exposure, or tenant-access surface appears.

Reading review only; no builds or tests run. Frozen evidence reports CI passing and all six new regression tests green with the fix and red without it. Seeded DST of the new drain handoff is explicitly deferred to #660; that settled deferral is not raised again.

<!-- pdca:leaf-complete -->
