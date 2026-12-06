- No correctness bugs or actionable reuse, simplification, or efficiency findings in this diff. The label documentation, event types, and job condition are consistent (`.github/workflows/mutants.yml:35`, `.github/workflows/mutants.yml:51`, `.github/workflows/mutants.yml:68`); the PR steps, timeout, concurrency, and nightly job are unchanged.

Validation: the target workflow parses as YAML. The frozen `check-gates.json` reports a worktree-reconstruction failure because the lane was busy; no gate logs were supplied. This advisory does not establish gate success or GitHub runtime behavior. The label-add/remove observation remains deferred to GitHub as specified in the brief.

<!-- pdca:leaf-complete -->
