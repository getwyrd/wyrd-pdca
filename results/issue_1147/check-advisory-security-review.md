Assets and boundaries: none of the runtime assets or trust boundaries in §14.1–14.2; only CI mutation-testing scheduling (§14.9).

No security findings. This diff has no runtime security effect and introduces no unaccepted weakening of a threat-model defence.

- `.github/workflows/mutants.yml:35` and `.github/workflows/mutants.yml:87`: the trusted `move-only` label skips only the experimental per-PR mutation job, as explicitly accepted in the brief. The comment requires removing the label after behavioural changes. The nightly sweep remains enabled at `.github/workflows/mutants.yml:152`; the abuse-case assertions and their regular test execution are unchanged (§14.6–14.7; §14.9 CI security workflows).
- `.github/workflows/mutants.yml:71`: unrelated label events and all closed/merged-PR label events use `mutants-label-<run_id>`, separate from `mutants-refs/...`. They cannot cancel the nightly/manual sweep through the shared base ref, including the brief's branch-name collision case. The new label triggers at `.github/workflows/mutants.yml:54` introduce no shell interpolation or privileged execution (§14.9 CI security workflows).
- `.github/workflows/mutants.yml:60` and `.github/workflows/mutants.yml:99`: read-only permissions, SHA-pinned actions, and disabled checkout credential persistence remain intact. No dependency, build step, required check, or supply-chain gate changes (§14.5 Supply-chain compromise; §14.7 Supply-chain; §14.9 Build / release integrity; ADR-0030). No threat-model update or additional security abuse-case test is warranted by this diff.

Reading review only. Frozen gate evidence reports the dependency walls passing; per-fix verification, diff coverage, and mutation checks have no applicable Rust changes. Those results do not prove GitHub event/concurrency behaviour; live verification remains as specified in the brief. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->
