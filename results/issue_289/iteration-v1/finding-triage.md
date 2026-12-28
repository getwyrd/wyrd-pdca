**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); 2 AI-decided DESIGN P2/P3 to build; gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 batched rubric review is red: 15 blocking entries \(about nine distinct scanner points\), none fixed or recorded-rejected. | results/issue\_289/review-batch.md | T4 batched multi-pass rubric review \(gate\) |
| IMPL | P2 | A quoted \`run\` value whose continuation line sits at the key's own column is dropped by the indent test, so an expression on that line goes unreported. | xtask/tests/workflow\_run\_expressions.rs:123 | advisory adversary; advisory code-review; T4 batch |
| IMPL | P2 | Any key named \`run\` is treated as a script, so an expression in \`env.run\` or \`with.run\` fails a compliant workflow. | xtask/tests/workflow\_run\_expressions.rs:189 | T5 reviewer; advisory code-review; T4 batch |
| IMPL | P2 | Continuation state for multiline quoted values outside scripts is discarded, so a continuation line in a name or input that looks like \`run:\` is scanned as a script. | xtask/tests/workflow\_run\_expressions.rs:196 | T5 reviewer; advisory code-review; T4 batch |
| DESIGN | P2 | The scanner does not handle flow-style steps and \`run: \*alias\`. It misses expressions behind a quoted \` #\`, on a multiline flow value, after \`"run":\` with no space, and in \`steps: \[\{...\}\]\`. It also wrongly flags expressions that sit only in sibling \`name\` or \`env\` fields. | xtask/tests/workflow\_run\_expressions.rs:182 | T5 reviewer; advisory adversary; advisory code-review; advisory security-review; T4 batch \(:98, :181, :182, :183, :87\) |
| DESIGN | P2 | An expression opener written with YAML escapes \(for example \`\\u0024\{\{\`\) in a double-quoted run value is not detected. | xtask/tests/workflow\_run\_expressions.rs:116 | T4 batch; advisory adversary |
| HUMAN | P2 | The edited mutants-pr, mutants-full and survivors steps have not run on GitHub Actions; the human must read their logs as the brief specifies. | .github/workflows/mutants.yml:120 | T3 Runtime \(reviewer\) |
| IMPL | P3 | The planted snippets do not pin three behaviours: the block-indent digit, anchor skipping, and taking the key's column rather than the dash's. Breaking any of them leaves all six tests green. | xtask/tests/workflow\_run\_expressions.rs:248 | advisory adversary |
| IMPL | P3 | The threat model's §14.5 and the §14.7 threat-to-test map omit the new context-to-shell mitigation and its regression test. | docs/design/architecture/14-threat-model.md:115 | advisory security-review |

AI-decided (DESIGN P2/P3):

* The scanner does not handle flow-style steps and \`run: \*alias\`. It misses expressions behind a quoted \` #\`, on a multiline flow value, after \`"run":\` with no space, and in \`steps: \[\{...\}\]\`. It also wrongly flags expressions that sit only in sibling \`name\` or \`env\` fields. → Reject every flow-style step and every \`run: \*alias\` with an explicit "write this step in block style" error, and add one planted snippet per rejected shape. No existing workflow uses these shapes, and an explicit error is safer than teaching an indentation scanner more YAML.
* An expression opener written with YAML escapes \(for example \`\\u0024\{\{\`\) in a double-quoted run value is not detected. → Record-reject it in review-rejected.md with the reason that this is deliberate evasion by someone who can commit and could equally edit the test, and that the build notes already list it as a known limit. Decoding YAML escapes by hand would add complexity for no real threat reduction.

Proposed follow-up issues (IMPL P3):

* Add planted snippets pinning block-indent digit, anchor skip and dash-column handling in workflow\_run\_expressions
* Document workflow context-to-shell mitigation and its test in threat model §14.5/§14.7

Notes: The success criterion holds as stated. C4-verify shows the test red on main naming mutants.yml:138, :139, :231 and :280, and 6/6 green with the fix. Independent PyYAML scans found no expressions in any of the 73 scripts across 21 workflows, and no misses or false alarms on the repository's own style. The open scanner gaps all involve YAML shapes no workflow uses yet. Two kinds of item are left out of the list. First, the three \[human\] rows in §6, which ask for the brief's comment-fixture requirement, its explicit log-evidence criteria and the $PDCA\_TARGET repro path. The current brief already contains all three, so they look like stale plan-review items the human can tick. Second, the reviewer's local-CI failure, which comes from a missing advisory-db gitlink in the snapshot, not from the patch; the frozen C4-ci gate passed. The builder also left a small scratch directory \($PDCA\_SCRATCH/pdca-builder-289-wf\) behind.
