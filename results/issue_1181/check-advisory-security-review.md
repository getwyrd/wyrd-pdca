Assets and boundaries: bulk fragments, retirement/orphan/settlement metadata and atomic commits; custodian deletion authority across metadata and D-server boundaries (§14.1–§14.2).

- `docs/design/architecture/14-threat-model.md:154` — **Qualify the new §14.7 Premature GC assertion.** It says an already-authorized reclaim makes the drain record no grace. The new `unmarkable::past` path, introduced at target anchor `crates/custodian/src/retirement/marks.rs:480`, explicitly documents an exception: a settlement record damaged after reclaim authorization can cause the drain to record fresh grace beside a `reclaiming` mark while the outstanding reclaim can still delete the fragment. The successful-intent deletion path at `crates/custodian/src/gc.rs:1082` does not recheck that record. Reflect this documented corruption/concurrency limitation in the threat model rather than asserting the unconditional property (§14.5 Premature GC; §14.7).

No additional defence weakening identified. Review was read-only; frozen evidence reports passing CI and all 17 new regression tests. No build or tests were run. Seeded coverage remains explicitly deferred to #660.

<!-- pdca:leaf-complete -->
