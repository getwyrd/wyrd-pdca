**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 5 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 review's one blocking finding: the DST late-write reclamation test stops GC before parked writes land and publishes each chunk's fragments together, so it never covers GC retiring a chunk's pending entry between staggered fragment arrivals. | crates/dst/tests/network.rs:1720 | T4 batched multi-pass rubric review \(gate\); reviewer T5 Judgment; advisory code-review; advisory security-review |
| IMPL | P1 | No test covers the early returns after a non-Committed lease\_and\_write in the placed helper and in the gateway; replacing either with \`let \_ =\` publishes a torn object, and every test still passes. | crates/core/src/write.rs:613-617 | advisory adversary |
| HUMAN | P1 | The T4 blocker cannot be closed within this brief: the requested staggered-fragment test would go red because of a pre-existing custodian GC race, and the custodian sweep is out of scope, so someone must decide whether to decline it with a follow-up issue or widen scope. | crates/custodian/src/gc.rs:613 | advisory adversary |
| IMPL | P2 | Docs and test comments claim a late fragment stays covered by its chunk's lease, but that holds only until GC deletes the lease. | docs/design/architecture/06-runtime-view.md:22 | advisory adversary |
| HUMAN | P2 | Once a renewal takes any time, the 'progress points less than TTL/2 apart keep leases' promise no longer holds, and the buffered and streaming paths now accept different writes. | crates/core/src/write.rs:733 | advisory adversary; deferred HUMAN \(one lease-keeping rule diverges, no tracking issue\); build-notes sign-off item 2 |
| HUMAN | P2 | Accept the latency cost of the eight-chunk window: 78.50 ms versus 510.56 ms median on a 158-chunk 20-ms-ack fixture. | crates/core/src/write.rs:431 | reviewer T3 Runtime; deferred HUMAN \(chunk-by-chunk throughput trade-off\) |
| HUMAN | P2 | The brief, and possibly the PR text, overstate production reach: \`wyrd put\` passes a frozen clock and never had the defect, so the only moving-clock path the patch changes is Gateway::put\_object \(CLI demo and in-process callers, not S3\). | crates/server/src/cli/store.rs:197 | deferred HUMAN \(earlier rounds\); advisory adversary |
| IMPL | P3 | Two CLI comments still say both clock reads return the fixed logical zero, but write\_new\_object now reads the clock per chunk lease, per completed chunk and at commit. | crates/server/src/cli/store.rs:191 | advisory adversary |
| IMPL | P3 | The commit-time lease guard reads \`now\` before its reads and batch, so a commit can apply after expiry; this is pre-existing and untouched by the diff. | crates/core/src/metadata/pending.rs:264-282 | deferred HUMAN \(scope of the commit-guard twin\); build-notes follow-up |
| IMPL | P3 | The four commit-instant tests are red on main only because of their clock script, and their \`reads == 3\` assertions break on any change to the number of clock reads. | crates/core/tests/buffered\_lease\_renewal.rs:612 | advisory adversary |
| HUMAN | P3 | The header of buffered\_lease\_lapse.rs still describes the helpers' old two-read clock, but the brief requires that file unmodified. | crates/core/tests/buffered\_lease\_lapse.rs:49 | build-notes sign-off item 5 |

Proposed follow-up issues (IMPL P3):

* Update CLI clock-read comments for the per-chunk lease lifecycle
* Commit-time lease guard can apply after expiry \(stale pre-read instant\)
* Make commit-instant lease tests robust to clock-read count changes

Notes: C4-verify passes red→green on both helpers, and the reviewer independently confirmed it; xtask ci and the TiKV compile pass, and diff coverage is 95%. The success criterion is therefore met, but gating T4 is still red on one test-gap finding. The adversary argues convincingly that this finding needs a custodian change \(pending-entry late-write deadline\) outside the brief's scope. After 4 auto-iterations and a 119 KB patch, another rebuild aimed at T4 as written is likely to loop. The human should consider recording a decline-with-issue for T4 in review-rejected.md, then fixing the overclaiming wording and the untested placed and gateway early returns. Brief-level items from plan review \(TTL/2 streaming band, RS\(6,3\) fragment progress\) were folded into the revised brief, and the concurrent fan-out concern is mitigated by the 8-chunk window. All three are left out of the list; the RS\(6,3\) case remains a possible sign-off follow-up issue per the brief.
