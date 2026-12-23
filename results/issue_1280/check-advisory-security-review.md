Assets: metadata/namespace, commit integrity, fragment durability, lease/fence state and recovery audit; boundaries: gateway/core ↔ metadata/coordination and maintenance ↔ metadata (§14.1–§14.2).

No security findings. The diff extends existing defensive handling to oversized-row refusals; no weakened mitigation or threat-model mismatch was identified.

- Reclamation remains conservative: refused pending values are skipped, unreadable maps remain protected, and retirement routing refuses unreadable gate records (`crates/core/src/write.rs:927`, `crates/custodian/src/gc.rs:1472`, `crates/core/src/metadata/retirement.rs:204`; §14.5 Premature GC and Torn write / half-commit observable).
- Name-bound reads preserve failure attribution, and oversized entries still prevent bucket deletion; mutations requiring exact record bytes retain their preconditions (`crates/core/src/metadata/resolve.rs:785`, `crates/server/src/container_delete.rs:124`, `crates/server/src/container_delete.rs:209`; §14.5 A name's id issued again and A write racing a bucket's deletion).
- Error formatting omits stored values and escapes displayed keys (`crates/traits/src/lib.rs:372`, `crates/traits/src/lib.rs:394`; §14.4 Information disclosure). No dependency, build-script or CI-action changes widen the supply chain (§14.5 Supply-chain compromise).

Reviewed the relevant abuse-case assertions (§14.6–§14.7) and the frozen `gate-logs/C4-ci.log`: the 72 oversized-value cases, name-binding, bucket-deletion, restore-gate and GC regression suites passed. No new uncovered defensive path was identified. The separate red/green gate is unverifiable because the pre-fix tree lacks the new types, as the brief anticipates. This was a reading review; no builds or tests were run.
<!-- pdca:leaf-complete -->
