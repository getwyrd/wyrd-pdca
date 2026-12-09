Assets: bulk fragments, metadata (part placements and orphan ledger), coordination/fencing state. Boundaries: custodian (L4), zonal metadata/coordination (L4/L5), and D servers (§14.1–§14.2).

No security findings. This diff strengthens the premature-GC defence; no weakened defence or threat-model drift was identified.

- `crates/custodian/src/reconstruction/staged.rs:560`: clearing an in-place mark retains the exact-value mark precondition, session/part pins and destination drain guard. The batch still commits before any write, including when it has no mutations. The same clock anchors the write gate and deadline at `:606`. This preserves **§14.5 Premature GC**, **Clock skew**, and **Torn write / half-commit** protections.
- `crates/custodian/src/reconstruction/staged.rs:660`: only the position already named for that fragment skips pre-mark consumption; new positions retain their exact-mark adoption check at `:666`. Unreadable or reclaiming destination marks remain inadmissible at `:469`. No new unchecked input, disclosure, dependency, or privilege surface is introduced (**§14.2 D servers / custodian; §14.5 Premature GC**).
- `crates/custodian/tests/staged_in_place_marks.rs:1170` asserts survival through supersede and reader grace; `:1298` covers swapped destinations and `:1447` covers a changed mark. `crates/dst/tests/custodian.rs:5894` adds seeded stale-mark/fencing coverage, with explicit interleaving-reachability assertions at `:5913` and GC survival assertions at `:5827` and `:5870` (**§14.6 old-version reader protection; §14.7 Premature GC**). Existing staged-repair assertions remain intact.

Read-only review; no builds or tests run. Frozen evidence records all 15 new integration tests and both new DST campaign tests passing (`gate-logs/C4-ci.log`); the pre-fix comparison records 10 failures and 5 passing controls (`gate-logs/C4-verify.log`).
<!-- pdca:leaf-complete -->
