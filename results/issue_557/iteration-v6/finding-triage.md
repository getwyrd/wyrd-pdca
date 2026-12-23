**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P0 | The brief contradicts itself: the existing test the\_brink\_leg\_reaches\_every\_outcome\_of\_the\_race requires the race this fix must remove, and no existing test may be edited, so C4-ci stays red for any correct fix. | crates/dst/tests/network.rs:2122 | C4 Wyrd gate \(C4-ci, gating, fail\); check-review T5 NEEDS-HUMAN; check-advisory-adversary; deferred §6 items from rounds 1-5 |
| HUMAN | P2 | On TiKV, a PUT whose object is published and whole can now be answered with an error, because GC revokes the lease of a just-committed object and the writer's later release can then fail. | crates/custodian/src/gc.rs:538 | deferred §6 item \(earlier-round reviewer\); build-notes 'Behaviour to weigh' |
| IMPL | P3 | C4 diff coverage is unverifiable: llvm-cov stopped on the same existing network.rs failure, so diff coverage was not measured. | crates/dst/tests/network.rs:2122 | C4-diff-cov gate |
| IMPL | P3 | Gate messages overstate their evidence: C4-verify says 14 tests ran red when 10 failed and 4 guards passed, and C4-diff-cov blames the shipped test instead of an existing one. | — | check-advisory-adversary |
| IMPL | P3 | Two server comments still say a swept writer commits a chunk map over missing bytes under Reclaim, which the fix makes false. | crates/server/src/cli/custodian\_role.rs:178 | check-advisory-adversary |
| IMPL | P3 | The reviewer recommends Tier-1 disk-fault and Tier-2 kill/reconstruct observation as a non-gating durability follow-up. | target/AGENTS.md:78 | check-review |

Proposed follow-up issues (IMPL P3):

* Re-run C4 diff coverage after the network.rs reach-oracle decision
* Make C4-verify and C4-diff-cov messages report actual red counts and which test failed
* Update stale 'commits over missing bytes' comments in crates/server after #557
* Tier-1/Tier-2 durability observation for expired-lease GC revocation

Notes: The production fix looks sound. Red-to-green was reproduced independently \(10 fail / 4 pass on base, 14/14 with the fix\), the adversary's five mutations of gc.rs were each caught, and the code and security advisories found nothing. However, cargo xtask ci, part of the success criterion, is red on one existing DST assertion that requires the defect. This is the sixth round on the same failure, and another rebuild cannot clear it. build-notes.md has an appendix edit to network.rs that inverts the assertion and adds a reach check for refused renewals. The builder reports the patch plus that edit gives xtask ci exit 0, and the unfixed base plus the edit goes red. The human should decide whether to authorize it. Also worth weighing, from build-notes and not raised by reviewers: write::sweep\_expired\_leases would delete a revoked \(expiry 0\) entry on any clock, which could strand fragments of a half-reclaimed chunk; that function is out of scope. Leases are revoked even when their chunk is not reclaimed that pass. The reviewer's extra CI failures \(advisory-db gitlink missing from the snapshot\) are an environment artifact, not a patch defect.
