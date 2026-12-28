**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The edited \`mutants.yml\` jobs \(\`mutants-pr\` fetch/diff, \`mutants-full\` shard argument, survivors report discovery\) have not run on real GitHub Actions, so only local parsing, \`bash -n\` and stubbed runs support them. | .github/workflows/mutants.yml:120 | check-review T3 Runtime \(NEEDS-HUMAN\); build-notes NEEDS-HUMAN external dependency; §6 open items |
| IMPL | P3 | The threat model does not record the new workflow-expression guard as a §14.5 mitigation or as a row in the §14.7 threat-to-test map. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* Record workflow run-script expression guard in threat model §14.5 and §14.7 test map

Notes: All gating gates pass, the three T4 review passes are clean, and red→green is independently confirmed: the test fails only on mutants.yml:138, :139, :231 and :280 before the fix, and 9 of 9 pass after it. The T3 runtime item has been sent back as IMPL for three rounds, and iteration 4's patch is byte-identical to iteration 3's. It cannot be fixed by rebuilding; it needs the human to read the GitHub logs as the brief describes. The three earlier deferred §6 human items \(script comments, masked-failure evidence, sibling-path repro\) are already resolved by the revised brief and the patch, so I did not relist them. Further context: - \*\*Guard stricter than the rule:\*\* the guard is a roughly 470-line YAML-subset reader, not the indentation scan the brief asked for. It refuses anchors, tags, \`---\` and expression keys, which is stricter than the AGENTS.md rule. Reviewers accept this as defensible, but the human should accept that authoring constraint. - \*\*New open PR:\*\* Dependabot PR #1357 now touches mutants.yml. The patch reportedly applies cleanly on top of it. - \*\*No mutation evidence from gates:\*\* C5-mutants will find no mutants, because the only Rust is under xtask/tests. The adversary's hand mutation \(124 of 126 caught\) is the only mutation evidence.
