**Would:** stop-for-human — 2 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The criterion's 'every sound flat object' is still false for legacy records stored without a \`placement\` field: unlink works, but both overwrites return Conflict and Complete is refused, at any length. | crates/core/src/metadata/ops.rs:329 | check-advisory-adversary \(also C1 Spec, deferred from an earlier round; build-notes 'Found, not fixed'\) |
| IMPL | P3 | A patched comment in custodian retirement claims the ceiling hold can only come from an obligation installed 'by an earlier build', which the patch's own comment at multipart/retire.rs:689-691 contradicts. | crates/custodian/src/retirement.rs:151-156 | check-advisory-adversary |
| IMPL | P3 | The multipart part \`\{chunks\}\` obligation installer \(\`obligation\_for\`/\`part\_chunks\`\) never measures list length against the ceiling, so wide schemes \(e.g. RS\(20,5\) with long ids\) can install an obligation the drain holds for good. | crates/core/src/multipart/commit.rs:1209 | check-advisory-adversary |
| HUMAN | P3 | T4 Contribution: the brief's affected-path search of merged and closed/rejected work cannot be corroborated from the artifact-only snapshot, which has a synthetic base, no remote and no search transcript. | brief.md:88 | check-review \(T4 Contribution NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Correct retirement.rs:151-156 comment to except the unmeasured \{chunks\} obligation installer
* Bound multipart \{chunks\} retirement obligations against RETIRE\_VALUE\_CEILING for wide schemes

Notes: All gating gates pass: CI is green, the T4 batched review is clean, and TiKV compiles. Red→green was reproduced independently \(9/15 red on the base, 15/15 green\). Diff coverage is 100%, and the earlier surviving mutant is now caught. C5 whole-diff mutants is pending, and T4 contribution is deferred to publish. The three \[human\] §6 items quoting plan-review text \(the size condition for RED, 'nothing written' including Complete, and the oversized-fallback budget exception\) were already resolved by the 2026-12-28 brief revision. The patch also uses no large batch and adds no committer exception, so I did not re-list those three. FoundationDB/TiKV behaviour is unexercised, but no routed batch exceeds 500 ops \(the largest seen was about 260 KB\). The leased-overwrite OverBudget limit near the budget is documented and out of scope. criterion\_met is true for criteria \(a\)–\(e\) as tested, with one exception the human must rule on: the legacy no-placement records.
