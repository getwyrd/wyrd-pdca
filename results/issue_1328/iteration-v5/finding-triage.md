**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** no.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | On a slow store \(about 30 ms a read\), a default-size delimiter listing over 1,000 groups of 32 or more keys now fails with 500 at the 60 s bound on every retry, where the base answered 200 in about 1 s. | crates/server/src/container\_listing.rs:176-181 | check-advisory-adversary \(also Validation row in check-review; deferred §6 rows at container\_listing.rs:40, :41, :55\) |
| HUMAN | P2 | A pre-patch gateway answers the new continuation token after a common prefix \(which ends in byte 0xFF\) with a non-retryable 400, so paged delimiter listings can fail during a rolling upgrade or after a rollback. | crates/gateway-s3/src/listing.rs:284-292 | check-advisory-adversary |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now makes a listing fail with 500 where the base answered 200 with a replacement character; the brief does not state this exception. | crates/server/src/container\_listing.rs:217 | check-advisory-adversary \(also deferred §6 rows at container\_listing.rs:80, :84, :217\) |
| IMPL | P3 | The module doc's claim that "two kinds of page take many calls" leaves out a third: a delimiter page over sparsely published names \(about 3,034 calls when one name in 65 is published\). | crates/server/src/container\_listing.rs:39 | check-advisory-adversary \(lower-severity note\) |
| IMPL | P3 | The surviving-mutant evidence is unassessed because C5-mutants is pending with no log. | crates/server/src/container\_listing.rs:139 | check-review C5 Causal adequacy \(also deferred T5 rows\) |
| IMPL | P3 | The reviewer could not confirm prior art by path because the snapshot holds one synthetic commit and no remote. | brief.md:86 | check-review T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Document the sparse-published delimiter case in the container\_listing call-cost doc
* Review settled-round C5 mutation results for container\_listing.rs
* Re-verify prior art by path at publish \(contribcheck\)

Notes: All gating gates pass, and the HTTP tests \(a\)–\(f\) are red→green, with s3\_list\_objects and the DST race green. The literal clause "every listing that succeeds today answers exactly what it answers today" is still broken in two reproduced cases: slow stores with large groups, and non-UTF-8 names. The criterion is met only if the human accepts those as exceptions. The two plan-review items still open in §6 \(the page-read bound against unlistable names, and error visibility\) were resolved by the brief's 2026-12-28 revision and its tests \(e\) and \(f\), so they can be ticked as superseded. The remaining §6 deferred rows are duplicates merged into the findings above. This is round 5 after 4 auto-iterations, with a 182 KB patch; no builder-fixable work remains, and every open item needs a human decision.
