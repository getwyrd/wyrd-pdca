**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | The advisory 'adversary' review leaf was killed \(exit status 143, SIGTERM under its systemd memory scope\) and gave no verdict, so the adversarial review of this round never ran. | check-advisory-adversary.md | advisory adversary |
| IMPL | P3 | With revocation to expiry 0, \`write::sweep\_expired\_leases\` would delete a revoked \`pending:\` entry on any clock, which could strand the remaining fragments of a half-reclaimed chunk with no durable record naming them. | crates/core/src/write.rs \(sweep\_expired\_leases\) | build-notes.md \(builder's sign-off note\) |
| IMPL | P3 | The reviewer recommends running the non-gating Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns for this durability change. | AGENTS.md:78 | check-review \(reviewer\) |

Proposed follow-up issues (IMPL P3):

* sweep\_expired\_leases can delete a GC-revoked pending: entry before its chunk's fragments are fully reclaimed
* Run Tier-1 disk-fault and Tier-2 kill/reconstruct campaigns against the #557 GC lease-revocation change

Notes: All gating gates pass, including \`cargo xtask ci\` after six rounds. C4-verify shows 14 tests red→green, and the network.rs edit falls under the human's explicit exception. The reviewer and the code-review and security advisories found no defects. The only blocking item is the adversary leaf that failed to run; the human should re-run it or adjudicate it by hand before accepting. The reviewer could not repeat full CI because the target copy lacks the advisory-db gitlink, which is a target-state limitation and not a patch defect. Two follow-ups were already settled by the human and are not re-raised here: the TiKV release-vs-revocation false error and the stale \`crates/server\` comments. The builder also notes that leases are now revoked even when their chunk is kept in that pass; this is a deliberate, defensible trade-off.
