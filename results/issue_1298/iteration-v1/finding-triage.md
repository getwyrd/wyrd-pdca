**Would:** rebuild — 1 IMPL P0-P2 finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The sweep now deletes, unreported, an expired entry whose key is not a canonical chunk key, and can report chunk 7 as reclaimed from \`pending:07\` while the revoked \`pending:7\` stays in place. | crates/core/src/write.rs:978-979, :991-1000 | check-advisory-adversary \(also in §6 open-items as \[impl\]\) |
| IMPL | P3 | Two edited doc comments in gc.rs were not re-wrapped: line 52 is 166 characters and line 2056 is 109, in blocks wrapped at about 100. | crates/custodian/src/gc.rs:52, :2056 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Re-wrap over-long doc comments in custodian gc.rs \(lines 52, 2056\)

Notes: The §6 \[human\] item about a revocation landing between the sweep's read and its delete is a plan-review finding the brief already answered: it added criterion \(d\), criterion \(e\) and the seeded leg. The patch satisfies it with per-entry byte preconditions and a one-by-one retry. Reviewers and the adversary confirmed this through red/green runs and partial-fix mutations, so the human can tick that row rather than treat it as open. The reviewer's local \`cargo xtask ci\` rerun exited 1 only because the synthetic base lacks the \`.github/advisory-db\` gitlink; the frozen C4-ci run passed. The adversary accidentally left a gitignored \`target/\` build directory in $PDCA\_TARGET, which the harness should clean up. C5 mutants are still pending for the settled round. The sweep has no production caller, so the fix is preventive.
