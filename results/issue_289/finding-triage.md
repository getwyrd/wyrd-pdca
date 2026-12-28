**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The edited mutants-pr, mutants-full and mutants-survivors steps have never run on GitHub Actions, so fetch/diff, scoped shard execution and report discovery are unproven on a real runner. | .github/workflows/mutants.yml:139 | check-review T3 Runtime \(NEEDS-HUMAN\); also check-advisory-adversary, §6 \[impl\] T3 row and three deferred external-dependency rows |
| HUMAN | P2 | The project must decide whether to own a 759-line hand-written YAML reader in the test, which fails CI on some valid YAML: anchors, \`--- # comment\`, tabs, and step keys not in OTHER\_STEP\_KEYS. | xtask/tests/workflow\_run\_expressions.rs:48-436 | check-advisory-adversary |
| IMPL | P3 | Fixtures do not pin where an empty or explicitly indented value ends: three one-token mutations at :160, :395 and :372 would make the guard miss expressions while all tests stay green. | xtask/tests/workflow\_run\_expressions.rs:582 | check-advisory-adversary |
| IMPL | P3 | The threat model's §14.5 and §14.7 do not record the new no-expression-in-run rule, the environment-variable boundary, or the regression test enforcing them. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* Add fixtures pinning value-end detection \(empty value, block scalar, explicit indent\) in workflow\_run\_expressions
* Record workflow script-expression prohibition and its test in threat model §14.5/§14.7

Notes: All gating gates pass. C4-verify shows red→green, naming mutants.yml:138, :139, :231 and :280. T4 batch review is clean, and the reviewer and adversary found no patch defect. C5-mutants is pending and T4-contribution is deferred to publish; neither is a finding. Three §6 human items from plan review are already resolved in the current brief, so they are not listed: script comments \(brief now requires keeping all run-block lines, plus fixtures\), masked-failure evidence \(Verification posture now lists what to read in the logs\), and the sibling-path repro \(now uses $PDCA\_TARGET\). The human may tick them off. The 'external dependency REFUTED' row only shows that the workflow exists on GitHub, not that the patch has run there; it is folded into the runtime finding. This is the sixth build round \(5 auto-iterations, test file about 28 KB versus about 3.4 KB of logic\). The remaining items are human-only, so another rebuild would not help.
