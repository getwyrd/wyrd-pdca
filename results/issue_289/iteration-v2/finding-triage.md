**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The new guard silently skips scripts behind expression-bearing structural keys such as \`$\{\{ 'run' \}\}:\` or \`$\{\{ 'steps' \}\}:\`, which GitHub folds into literal keys; this keeps the gating T4 batch review red. | xtask/tests/workflow\_run\_expressions.rs:427 | T4-batch-review \(gating\); reviewer C5; advisory adversary, code-review and security-review |
| HUMAN | P2 | The edited \`mutants-pr\`, \`mutants-full\` and survivors jobs have not been run on GitHub Actions, so fetch/diff, shard execution and report discovery are unconfirmed. | .github/workflows/mutants.yml:120 | reviewer T3 Runtime |
| IMPL | P3 | The threat model's catalog and threat→test map do not record the new rule that workflow context reaches a shell only through \`env:\`, nor its regression test. | docs/design/architecture/14-threat-model.md:116 | advisory security-review |

Proposed follow-up issues (IMPL P3):

* Record workflow env-var script-injection rule and workflow\_run\_expressions test in threat model §14.5/§14.7

Notes: The four \`mutants.yml\` substitutions are correct and C4-verify independently confirms red→green, so the success criterion holds for the committed workflows. One defect remains: expression keys get past the guard, which is low severity but keeps T4 red. The adversary suggests a cheap fix: reject \`$\{\{\` in job- or step-level mapping keys and add both forms to the existing cannot-read fixture. The three \[human\] rows in §6 \(comment-line fixtures, log-observation criteria, \`$PDCA\_TARGET\` repro path\) are carried over from iteration 1. The revised brief already addresses each one, so the human can tick them. The reviewer's Validation row also asks the human to accept the scanner's policy of refusing anchors, aliases, tags and similar forms, even though GitHub accepts aliases. That is a defensible choice the patch has already made, so it is not listed as a finding. C5-mutants is pending to the settled round, and T4-contribution is deferred to publish. The builder also left scratch files behind in \`$PDCA\_SCRATCH/pdca-builder-289-red\`.
