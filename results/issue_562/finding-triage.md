**Would:** stop-for-human — 3 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human \(auto-iterate budget spent, 5/5\).  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P2 | If name lookups take longer than --connect-timeout-secs, the role now refuses to start \(all servers by name\), and the restore one-shot refuses as soon as one name is slow, although every D server is up; the base waits for the lookup and starts. | crates/server/src/custodian.rs:286 | check-advisory-adversary \(also deferred finding at crates/server/src/custodian.rs:351\) |
| IMPL | P3 | Add an assertion before custodian\_reconnects\_a\_peer.rs:582 that server i holds only fragment i, stating the precondition that an earlier T4 pass misread. | crates/server/tests/custodian\_reconnects\_a\_peer.rs:582 | deferred finding \(earlier round\) |
| HUMAN | P3 | A server that was down at startup and comes back hung now has its health probe time out serially on every pass, so passes run about 7 s apart instead of 1 s. | crates/server/src/custodian.rs:426 | deferred finding \(earlier round\), recorded in build-notes.md |
| HUMAN | P3 | Prior art on the affected paths cannot be confirmed against merged history or closed and rejected work, because the reviewer's snapshot is a single synthetic commit. | brief.md:76 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Proposed follow-up issues (IMPL P3):

* custodian\_reconnects\_a\_peer: assert fragment placement before the second outage

Notes: All gating gates pass: xtask ci, T4 batch review with 0 blocking, and tikv. Red→green was reproduced independently: 7 of 9 tests fail on the base and 9 of 9 pass with the fix. Leg \(d\) is green on the base, as the brief expects. C5-mutants is still pending and T4-contribution is deferred to publish. The §6 item on the multi-peer timeout scope is resolved by the 2026-12-28 brief revision \(the bound covers retry dials only, and leg \(d\) tests it\), so it can be ticked off rather than treated as open. The T4 prior-art item caused repeated rebuilds in earlier rounds even though no build can resolve it. Build notes flag edits to seven existing test files not named in the brief, a possible conflict with other bundles in the batch despite the 'shares no file' note. They also flag that the startup dials remain serial, so the first repair pass can start up to one connect timeout later. The patch is large \(about 165 KB, 13 files\) after 5 auto-iterations.
