**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The edited mutants jobs \(fetch/diff, scoped shard run, survivors report discovery\) have not been exercised on GitHub Actions, and a green job proves nothing because of continue-on-error. | .github/workflows/mutants.yml:120 | check-review T3 Runtime \(NEEDS-HUMAN\) |
| IMPL | P3 | The threat model does not yet record the new no-expression-in-run rule or its regression guard under §14.5/§14.7. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |
| IMPL | P3 | The guard refuses valid YAML unrelated to scripts \(anchors/aliases under env:, a leading ---\), but its failure message opens with "a run: script must not contain…" and AGENTS.md does not mention the supported subset. | xtask/tests/workflow\_run\_expressions.rs:497 | check-advisory-adversary |
| IMPL | P3 | Step shapes such as steps: $\{\{ … \}\}, a bare - $\{\{ … \}\} step and run: \[ … \] are reported clean instead of refused. | xtask/tests/workflow\_run\_expressions.rs:450 | check-advisory-adversary |
| IMPL | P3 | The guard covers only .github/workflows/, so run: steps in any future composite action.yml would be unguarded. | xtask/tests/workflow\_run\_expressions.rs:476 | check-advisory-adversary |
| HUMAN | P3 | Prior-art corroboration by affected path \(mutants.yml, AGENTS.md, the new test file\) is not backed by source results in the bundle, because the target holds only one synthetic base commit. | brief.md:70 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Record the workflow env-var boundary and run-expression guard in threat model §14.5/§14.7
* Clarify the workflow guard's unsupported-YAML message and document its YAML subset in AGENTS.md
* Refuse non-mapping steps and non-scalar run values in the workflow expression guard
* Extend the run-expression guard to composite action.yml files

Notes: All gating gates pass. C4-verify shows a genuine red→green: the pre-fix run names the four sites, and 9/9 tests pass with the fix. The 3-pass batch review is clean, and the adversary's PyYAML differential and mutation probing found no misses. C5-mutants is pending and T4-contribution is deferred to publish. The three \[human\] rows in §6 came from plan review and look resolved by the current brief text: comments inside run: blocks must be caught \(brief Falsifiability\); the verification posture now spells out which log evidence to inspect; the repro instruction uses $PDCA\_TARGET/$PDCA\_WORKTREE. The human should confirm and tick them rather than treat them as new work. The Validation row asks the human to accept the deliberately restricted YAML subset \(anchors, aliases, tags, ---, expression keys are refused\) as a long-term guard. That is the standing fitness judgment, not a separate finding. Test code is about 27 KB against about 3.5 KB of logic.
