No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

Reviewed the patch against the read-only target source, including settlement/GC interactions, cursor progress, batch budgets, retained-record holds, and regression assertions. Frozen gate evidence reports passing CI, six red-before/green-after regressions, and 94.8% instrumentable diff coverage. Tests were not re-run; the explicit seeded-DST deferral to #660 was treated as settled.

<!-- pdca:leaf-complete -->
