**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P1 | A \`run:\` inside a \`parallel:\` step \(block or flow form\) is not scanned, so an expression there passes the guard silently. | xtask/tests/workflow\_run\_expressions.rs:477 | advisory adversary |
| IMPL | P2 | Inside a flow mapping, \`\{?run: …\}\` is read as a key named \`?run\` and reported clean instead of being refused. | xtask/tests/workflow\_run\_expressions.rs:252 | advisory adversary |
| HUMAN | P2 | The edited \`mutants-pr\`, \`mutants-full\` and survivors steps have not run on GitHub Actions, so fetch/diff, scoped shard execution and report discovery are unproven. | .github/workflows/mutants.yml:213 | reviewer \(T3 Runtime NEEDS-HUMAN\); also builder-declared external dependency, the deferred HUMAN item, and the REFUTED-dependency note |
| IMPL | P3 | The threat model's §14.5 and §14.7 do not record the new workflow-context-to-shell defence or its tests. | docs/design/architecture/14-threat-model.md:116 | advisory security review |

Proposed follow-up issues (IMPL P3):

* Record the workflow run-script expression guard in threat model §14.5 and §14.7

Notes: The literal criterion holds: no committed \`run:\` script contains \`$\{\{\`, the test proves red→green, and the gating T4 review is clean. The adversary nonetheless argues the guard is refuted by the \`parallel:\` gap, and AGENTS.md:97's claim that the test 'enforces' the rule overstates it until that gap is fixed. Three §6 HUMAN rows \(shell comments inside scripts, unspecified log evidence, the \`../wyrd\` sibling path\) are already resolved by the current brief text \(lines 15-22, 40-41, 47-60\), so the human can tick them. T3 Runtime was routed as \[impl\] in rounds 1–4 and drove rebuilds that could never close it; it is a human log check. C5-mutants will be vacuous for this diff because the scanner lives in a test file. This is auto-iter 4 and the patch is mostly test code.
