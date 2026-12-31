**Would:** stop-for-human — 5 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | A delimiter listing over many groups of 32 or more keys makes about 2,000 serial store calls, so a page that answers 200 in about 1 s on the base can answer 500 after the 60 s bound on a slow \(\~30 ms/call\) store, on every retry. | crates/server/src/container\_listing.rs:64 | check-advisory-adversary \(also deferred §6 rows from rounds 2–5\) |
| HUMAN | P2 | A published object whose stored name is not UTF-8 now fails the listing page that reaches it with 500; the base listed it under a replacement-character name with 200. | crates/server/src/container\_listing.rs:217 | deferred §6 \(earlier-round reviewer/adversary findings\) |
| HUMAN | P2 | A v2 continuation token issued after a common prefix now ends in byte 0xFF, and a pre-patch gateway rejects it with 400, which can break paged delimiter listings during a rolling upgrade or after a rollback. | crates/gateway-s3/src/listing.rs:284 | check-advisory-adversary notes \(also deferred §6 row\) |
| HUMAN | P2 | The new 60-second whole-page budget is a chosen number, and a run of unlistable names too long to cross within it hides every key after it from plain listings. | crates/gateway-core/src/lib.rs:794 | check-review Validation \(concrete trade-off\) / build-notes decision 2 |
| IMPL | P3 | ADR-0046 still lists the container listing paging contract as \[OPEN\], although this patch settles it for objects \(not for ListBuckets\). | docs/design/adr/0046-bucket-model-real-namespace.md:161 | check-advisory-adversary notes |
| HUMAN | P3 | Prior art by every affected path \(merged and closed/rejected work\) cannot be confirmed from the bundle: its history is one synthetic commit and no remote is configured. | brief.md:86 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* Update ADR-0046 paging contract status for object listing \(ListBuckets still open, #1239\)

Notes: All gating gates pass and the T4 batch review is clean. The reviewer passes C1–C5 and T1–T5, the red→green run was reproduced independently \(17/20 red, 20/20 green\), and the adversary's 37,622-page random comparison matched the base. The criterion is met as tested, but two deviations from 'answers exactly as today' remain for sign-off: the slow-store 500 for groups of 32+ keys and the 500 for non-UTF-8 names. C5-mutants is pending; the builder ran the mutation tool locally \(4 survivors, fixed by a new unit test\), and its run took 28 minutes, so the settled-round run may report PARTIAL against its 30-minute budget. The deferred §6 rows about pending mutation evidence and the earlier 8-key-threshold measurements are superseded by the current round. The two plan-review §6 items \(page-read bound vs visibility, error visibility\) were answered by the brief's revision and can be ticked. Size signal: 5 auto-iterations and a 190 KB patch.
