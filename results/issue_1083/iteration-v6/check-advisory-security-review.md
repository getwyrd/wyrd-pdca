Assets/boundaries touched: bulk fragments, metadata/namespace, restore-fence state and durability audit; zonal metadata/coordination, the fenced custodian and its D-server delete authority (§14.1–§14.2).

No security findings in this diff. It strengthens the premature-GC defence; no additional weakening, unchecked trust-boundary crossing, disclosure or supply-chain expansion was identified.

- The gate holds stamped and reclaiming marks until a valid, current-generation marker has aged through grace (`crates/custodian/src/gc.rs:704`, `crates/custodian/src/orphan_identity.rs:495`). Cleanup retains earlier blocks across windows and conditions certification and mark deletion on the records it judged (`crates/custodian/src/orphan_identity.rs:686`, `crates/custodian/src/orphan_identity.rs:1726`). These support §14.5 Premature GC and Clock skew mitigations.
- Abuse-case assertions check actual fragment retention through supersede/grace and repeated-restore races, and prevent an early-window block from being forgotten (`crates/custodian/tests/orphan_identity_cleanup.rs:1252`, `crates/custodian/tests/orphan_identity_cleanup.rs:3312`, `crates/custodian/src/orphan_identity/tests.rs:1414`; §14.6–§14.7 Premature GC). Existing safety assertions remain in place. The explicit expired-lease and seeded-DST deferrals (#1085, #660) are not reopened.

Reading-only review of the target source, SECURITY.md, threat model, relevant ADRs and supplied evidence. Frozen logs report CI success and 52 integration tests passing with the fix; no builds or tests were run here. The frozen batch gate remains failed on its diagnostic-counter finding; this advisory makes no acceptance decision.
<!-- pdca:leaf-complete -->
