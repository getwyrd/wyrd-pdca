Assets: bulk fragments, placement/GC metadata, the commit point and durability audit events; boundaries: custodian ↔ metadata authority and custodian ↔ D-server deletion (§14.1–14.2).

- Threat-model wording update — `docs/design/architecture/14-threat-model.md:151` (§14.7 Premature GC; §14.5 Premature GC) adds the settlement guarantee without its new deployment prerequisite. `crates/custodian/src/vacated.rs:34` and `docs/design/architecture/08-crosscutting-concepts.md:93` explicitly prohibit older custodians, rolling upgrades, rollback and older moves still in flight once settlement records may exist: otherwise an old settlement timestamp can shorten a later move's reader grace. Add this agreed pre-release restriction, or a direct reference to §8.7 / ADR-0050 decision 7, alongside the threat model's guarantee.

No implementation-level weakening or missing abuse-case test identified within the agreed scope. The patch strengthens premature-GC protection through atomic settlement evidence, conditional reclamation and conservative holds for unreadable records. The new tests assert grace preservation, eventual reclamation, move-back safety and fail-closed holds; seeded coverage explicitly requires GC swap attempts between the move's commits (`crates/dst/tests/custodian.rs:10064`; §14.6–14.7).

Reading-only review. Frozen gate evidence reports 20/20 new integration tests passing, 15 failing without the fix, and the seeded properties passing. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
