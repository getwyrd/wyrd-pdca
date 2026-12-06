Assets and boundaries: none from §14.1–§14.2; only CI mutation-testing scheduling (§14.9).

- No security findings; no security effect identified in this diff. `.github/workflows/mutants.yml:35` documents reviewer verification of code relocation, `.github/workflows/mutants.yml:51` adds label-event re-evaluation, and `.github/workflows/mutants.yml:68` skips the experimental, non-gating PR mutation job for `move-only`. The nightly/manual sweep remains enabled at `.github/workflows/mutants.yml:127`. Required checks and the §14.6–§14.7 abuse-case tests are unchanged. The diff introduces no dependencies, executable interpolation of label text, permission changes, or action-pin changes affecting §14.5 Supply-chain compromise or §14.9 Build / release integrity (ADR-0030). No missing abuse-case test or threat-model update is warranted.

Reading review only; no build or tests run. `check-gates.json` reports a worktree-reconstruction failure because the lane was busy, with no gate-log reference; passing verification is not established by that evidence. The changed hunks were grounded directly on the target source.

<!-- pdca:leaf-complete -->
