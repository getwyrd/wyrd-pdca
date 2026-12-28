**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The missing-packages warning in the new test is written with \`eprintln\!\`, which \`cargo test\` hides for passing tests, so a local run without the Python packages looks like a full pass. | xtask/tests/docs\_render\_mermaid\_digest.rs:101 | check-advisory-adversary |
| HUMAN | P2 | The prior-art search the brief asserts \(merged history and closed or rejected PRs on the affected paths\) cannot be corroborated from this bundle. | brief.md:70 | check-review \(T4 Contribution\) |
| HUMAN | P2 | The C4 \`cargo xtask ci\` gate was flaky: the first run failed and the re-run passed; both runs are in \`gate-logs/C4-ci.log\`. | gate-logs/C4-ci.log | C4 Wyrd gate \(deferred HUMAN item\) |
| IMPL | P3 | CI's \`changes\` filter treats a PR that touches only \`docs/publishing/tools/render\_site.py\` as docs-only and skips the \`rust\` job, so the new digest test does not run on changes to the file it guards. | .github/workflows/ci.yml:75 | check-advisory-adversary \(also a deferred HUMAN item from an earlier round\) |
| IMPL | P3 | Two correct properties have no test: the atomic cache replace \(\`part.replace\(cache\)\`\) and publishing the same bytes that were checked rather than re-reading them; both mutations survive all seven tests. | docs/publishing/tools/render\_site.py:626 | check-advisory-adversary \(minor\) |
| IMPL | P3 | Threat model §14.5 and §14.7 do not record the new committed-digest mitigation for Mermaid or link its regression tests. | docs/design/architecture/14-threat-model.md:116 | check-advisory-security-review |

Proposed follow-up issues (IMPL P3):

* CI: run the Rust gate when docs/publishing/tools/\*.py changes so docs\_render\_mermaid\_digest guards render\_site.py
* Add tests pinning atomic cache replace and publish-checked-bytes in ensure\_mermaid
* Threat model §14.5/§14.7: record Mermaid committed-digest check and link its tests

Notes: All gating gates pass. Independent red→green \(5 red without the fix, 7/7 green with it\), real-library renders through all three sources, and concurrent-cache stress runs back the success criterion, and both round-1 findings are fixed. The one IMPL P2 \(the hidden local warning\) is a one-line fix with a known approach. The CI-filter gap was deferred as HUMAN in an earlier round and is already in §6. It is classed here as an out-of-scope follow-up because the brief excludes workflow edits. The human may still prefer to widen scope \(count \`docs/publishing/tools/\*.py\` as code\) rather than track it separately.
