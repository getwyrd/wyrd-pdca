**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The gating \`cargo xtask ci\` fails at the existing DST assertion \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\`, which requires a late renewal to commit after GC deleted a fragment; the brief also forbids editing existing tests, so the two cannot both hold. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci\); reviewer T5 Judgment; advisory-adversary; advisory-code-review; advisory-security caveat |
| HUMAN | P1 | On TiKV, GC now CAS-rewrites the \`pending:\` entry of every expired lease, including the lease of a just-committed object, so the writer's blind release can lose a write race and a published, whole PUT is answered with an error. | crates/custodian/src/gc.rs:538 | advisory-adversary |
| IMPL | P2 | C4 diff coverage is unverifiable because the llvm-cov run aborted on the same network DST failure, so diff coverage of the changed lines was never measured. | gate-logs/C4-diff-cov.log:2387 | C4 diff coverage \(C4-diff-cov\) |
| IMPL | P3 | \`cargo xtask ci\` runs \`cargo test -p wyrd-dst\` without \`--no-fail-fast\`, so the DST binaries after \`network.rs\` never ran in the gate. | xtask/src/main.rs:1811 | advisory-adversary |
| IMPL | P3 | The audit line emitted when a lease revocation is lost \(\`emit\_lease\_changed\`\) has no test assertion. | crates/custodian/src/gc.rs:2084 | build-notes \(builder self-report\) |
| HUMAN | P3 | Confirm the brief's path-based prior-art disposition \(merged #565, #559, #1273; closed #647\), which the reviewer could not independently verify from a single-commit target with no remotes. | brief.md:112 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* xtask ci: run the wyrd-dst tier with --no-fail-fast so one failure does not hide later binaries
* Assert the emit\_lease\_changed audit line for a lost lease revocation in gc\_expired\_lease\_race

Notes: The core fix holds up under every reviewer: 10 of 13 new tests are red on the base and 13 of 13 green on the patch, both DST properties pass at 50 seeds and reach both outcomes, and the adversary found 0 publications over missing bytes versus 17 on the base. The only red gate is the existing DST reachability test, which asserts the very race this fix closes. Rebuilding without permission to edit it would waste a round. The builder's proposed edit \(in build-notes.md, not in patch.diff\) made the whole \`cargo xtask ci\` green in a scratch clone. The T4 batch review's three clean passes missed a change that deterministically breaks an existing test, so do not read that pass as clearing the patch. The C4-verify wording '13 test\(s\) ran red' overstates the result: 10 ran red. The builder's two other CI failures \(mermaid download, advisory DB fetch\) were sandbox network blocks and passed once those hosts were allowed. The reviewer saw a one-line hunk offset in crates/server/src/custodian.rs and attributes no defect to it.
