**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The brief contradicts itself: an existing DST test asserts that GC deletes a fragment before a late renewal commits, the very interleaving this fix must forbid, while the brief demands green \`cargo xtask ci\` and forbids editing existing tests, so C4-ci stays red for any correct fix. | crates/dst/tests/network.rs:2122 | C4-ci gate \(gating, fail\); T5 Judgment \(reviewer\); advisory adversary; advisory code-review; deferred findings from rounds 1–4 |
| HUMAN | P1 | On TiKV, a PUT whose object is already published and whole can be answered with an error, because GC's revocation write can collide with the writer's lease release. | crates/custodian/src/gc.rs:538 | deferred finding \(earlier round\); build-notes 'Behaviour to weigh' |
| IMPL | P2 | Diff coverage could not be measured because the instrumented run stops on the same failing network reach assertion. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate \(unverifiable\) |
| HUMAN | P2 | Revoking leases before the pass knows whether anything will be reclaimed means a writer whose clock lags GC can be refused even in a pass that deletes nothing. | crates/custodian/src/gc.rs:542 | Validation — fitness-to-purpose \(reviewer, concrete objection\); advisory adversary |
| IMPL | P3 | Production comments and one existing test's doc comment still say that Reclaim lets a writer commit over missing bytes, which is no longer true. | crates/server/src/custodian.rs:647 | advisory adversary; build-notes |
| IMPL | P3 | No test pins the claim that an already-revoked \`pending:\` entry is not written a second time; removing that branch leaves all new tests green. | crates/custodian/src/gc.rs:2073 | advisory adversary |
| IMPL | P3 | \`write::sweep\_expired\_leases\` will delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a chunk that GC has only partly reclaimed. | — | build-notes \(review findings not acted on\) |

Proposed follow-up issues (IMPL P3):

* Update stale 'commit over missing bytes' comments after #557 lease revocation
* Test that GC does not rewrite an already-revoked pending entry
* Check sweep\_expired\_leases against revoked leases of half-reclaimed chunks

Notes: The new regression file passes 13/13 \(10 red on the base\), and every reviewer found the fix itself sound. The only red is the existing \`the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race\` assertion, which requires the #557 defect. patch.diff is byte-identical to round 4's, so another automatic rebuild cannot clear the gate. The human must decide on the network.rs edit. The builder proposes one in the build-notes appendix and measured \`xtask ci\` green with it; the base plus the edit is red. The adversary suggests asserting \`reclaimed\_first == 0\` instead. Three later DST binaries \(no\_fdb\_linkage, segmented\_publication, tikv\_await\_commit\_interleaving\) have no gate evidence because the tier stops at the first failure; the adversary ran them by hand and they pass. Expect a full CI run after the decision.
