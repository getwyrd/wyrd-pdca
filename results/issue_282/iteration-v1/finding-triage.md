**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Concurrent renders sharing one corrupt \`.cache/\` Mermaid file can crash with \`FileNotFoundError\`, either at the unconditional \`cache.unlink\(\)\` or between \`exists\(\)\` and \`read\_bytes\(\)\`, which keeps the T4 batch-review gate red. | docs/publishing/tools/render\_site.py:605 | T4-batch-review \(gating\); corroborated by reviewer T3/T5, advisory adversary and advisory code-review |
| IMPL | P2 | No test checks that a genuine \`MERMAID\_JS\` file is accepted, so mutating \`if problem and override:\` to \`if override:\` rejects every override file and all five tests still pass. | xtask/tests/docs\_render\_mermaid\_digest.rs:142 | advisory adversary |
| IMPL | P3 | The CI docs-only path filter skips the Rust gate, so a PR touching only \`render\_site.py\` would not run the new digest test before deploy. | .github/workflows/ci.yml:75 | advisory adversary; build-notes |
| IMPL | P3 | The threat model's supply-chain sections do not record the new Mermaid digest enforcement or its tamper tests. | docs/design/architecture/14-threat-model.md:115 | advisory security-review |
| HUMAN | P3 | The prior-art search recorded in the brief \(merged history and closed or rejected PRs by path\) could not be corroborated, because the review target has one synthetic commit and no remote. | brief.md:70 | reviewer \(T4 Contribution NEEDS-HUMAN\) |
| HUMAN | P3 | The C4 \`cargo xtask ci\` gate was flaky \(first attempt failed, retry passed\), and the human must confirm the failure was environmental. | gate-logs/C4-ci.log:66 | C4-ci gate \(flaky\) |

Proposed follow-up issues (IMPL P3):

* Run the Rust gate \(or the Mermaid digest test\) on PRs that touch docs/publishing/tools/
* Record Mermaid digest pinning in threat model §14.5/§14.7

Notes: The integrity criterion is met: all three sources reject wrong bytes, red→green is reproduced \(4 red, 5 green\), the pinned digest matches both jsDelivr and npm, and no reviewer could get wrong bytes published. The round is still gated by the T4 batch-review finding. The cache race is reported by five sources and merged here into one finding. The fix the adversary validated \(try \`read\_bytes\` / except \`FileNotFoundError\` treated as a miss, plus \`unlink\(missing\_ok=True\)\`\) closes both race windows; a regression test should go with it. The positive \`MERMAID\_JS\` test leg can land in the same rebuild. The CI path-filter gap is filed as a follow-up rather than a stop, because it is outside the brief's scope; the human may still choose to prioritise it.
