**Would:** rebuild — 0 IMPL P0-P2 finding\(s\); 1 AI-decided DESIGN P2/P3 to build; 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P2 | One shed \(RESOURCE\_EXHAUSTED\) or otherwise transient page fails the whole paginated listing, so busy D servers that could be listed in one message before now usually fail. | crates/chunkstore-grpc/src/client.rs:315-319 | check-advisory-adversary \(also two deferred §6 HUMAN rows on the same mechanism\) |
| HUMAN | P2 | The deferral of per-listing client memory \(unbounded except by the 600 s budget\) has no tracking issue, and nobody has chosen between rejecting it as out of scope and adding an id cap. | docs/design/architecture/14-threat-model.md:217-222 | check-review T4 Contribution \(also check-advisory-adversary and deferred §6 memory finding\) |
| IMPL | P3 | The listing budget applies per server rather than per pass, so GC can hold the serial custodian loop, and with it scrub and reconstruction, far beyond 10 minutes. | crates/custodian/src/gc.rs:829 | deferred §6 HUMAN rows \(repair hold-up / per-listing budget\) |
| IMPL | P3 | The guard against a root lost mid-walk catches a missing root but not an emptied one \(e.g. a detached volume leaving its mount point\), so the walk ends early with Ok, and the code comment claims more than it covers. | crates/chunkstore-fs/src/lib.rs:634-646 | check-advisory-adversary |

AI-decided (DESIGN P2/P3):

* One shed \(RESOURCE\_EXHAUSTED\) or otherwise transient page fails the whole paginated listing, so busy D servers that could be listed in one message before now usually fail. → Retry the same page, up to 5 attempts with short backoff, only when class\_of\(status.code\(\)\).is\_transient\(\), inside the existing whole-listing budget; terminal errors still fail the whole call, and add a test with a shed or transient page. Pages are stateless and the cursor is client-held, so retrying cannot repeat or skip ids and keeps complete-or-error intact.

Proposed follow-up issues (IMPL P3):

* custodian: bound total GC listing time per pass so scrub/reconstruction are not starved
* chunkstore-fs: detect a root emptied/remounted mid-listing and correct the guard comment

Notes: The success criterion is met. The 400,000-id test is red on the base and green with the fix \(independently reproduced\), the complete-or-error and old-client legs pass, and all gating gates pass. Three §6 rows criticise the brief: the overstated fleet-wide impact, the liveness promise versus filesystem work, and missing DST coverage. The current brief already addresses all three \(work done before the failing server stands, a 'What this does not promise' section citing #1364, and a Simulation section\), so they look stale and can be ticked. The deferred C5 causal-adequacy row waits on C5-mutants, which is pending for the settled round, and the reviewer now passes C5. The Validation row asks the human to approve the 600 s per-server budget for the intended fleet; this ties in with the per-pass hold-time follow-up. The patch is based on 41503b9 \(main plus 1191 and 1276\) and does not apply to plain origin/main until 1276 lands. The reviewer's local CI failure comes from the snapshot's missing advisory-db gitlink, not from the patch. The builder skipped the transient-retry fix last round because deferred-findings held it for the human; to get it built this round, the AI decision has to be written into the brief.
