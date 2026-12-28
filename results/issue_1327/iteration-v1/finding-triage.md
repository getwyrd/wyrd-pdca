**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| DESIGN | P1 | A paginated listing has no overall time or work budget, so a faulty or compromised D server that keeps advancing its cursor can hold GC, repair and graceful shutdown pending without limit. | crates/chunkstore-grpc/src/client.rs:330 | check-advisory-security-review |
| DESIGN | P2 | Any error on any piece, including a transient 'back off and retry' refusal, fails the whole listing, so a busy server GC could list before \(150k ids: 99% → 55% at a 1-in-50 refusal rate\) now fails most passes. | crates/chunkstore-grpc/src/client.rs:330-339 | check-advisory-adversary |
| HUMAN | P2 | A long paginated listing now blocks scrub and reconstruction in the serial custodian loop, because GC waits for each server's whole listing \(about 8 minutes per pass at 1M chunks on nine servers\). | crates/custodian/src/gc.rs:829 | check-advisory-adversary |
| IMPL | P3 | If the root vanishes mid-walk and a restarted D server recreates it empty, resuming returns Ok with no ids, so the client reports the earlier pieces as the whole listing. | crates/chunkstore-fs/src/lib.rs:636-640 | check-advisory-adversary |
| IMPL | P3 | C4-verify's '2 red without the fix' is effectively one proof: the part-way-failure leg goes red on the base only through its store-call count, not its error semantics. | crates/chunkstore-grpc/tests/list\_fragments\_beyond\_one\_message.rs:159 | check-advisory-adversary |
| HUMAN | P3 | The brief's path-based prior-art clearance \(merged and closed/rejected PRs\) cannot be independently confirmed from this one-commit, remote-less snapshot. | brief.md:118 | check-review \(T4 Contribution\) |

AI-decided (DESIGN P2/P3):

* Any error on any piece, including a transient 'back off and retry' refusal, fails the whole listing, so a busy server GC could list before \(150k ids: 99% → 55% at a 1-in-50 refusal rate\) now fails most passes. → Retry a piece refused with the D server's transient busy status a small bounded number of times \(e.g. 3, with short backoff\) from the same cursor, and keep terminal errors and exhausted retries failing the whole call. This restores pre-fix robustness without ever returning a partial Ok.

Proposed follow-up issues (IMPL P3):

* chunkstore-fs: treat a resumed cursor against a recreated empty root as an error
* Clarify red/green intent of the part-way-failure binding test in #1327

Notes: All gating gates pass. The reviewer independently reproduced red→green on the 400,000-id criterion, and cargo xtask dst passed both new simulation legs. The C5 mutants row is pending for the settled round, so it is not a finding; the reviewer's C5 NEEDS-HUMAN only restates that. The three §6 brief-level rows \(fleet-wide impact overstated, liveness promise vs filesystem work, missing seeded simulation coverage\) look like Plan-stage items the current brief already addresses: it keeps prior-server GC progress, has a 'What this does not promise' section citing #1364, and has a Simulation leg the patch implements. They are left out and can be ticked. The patch is based on main plus 1191 and 1276 and does not apply to plain origin/main, so 1276 must land first. The security budget finding \(DESIGN P1\) and the transient-retry choice interact: any whole-listing budget must leave room for retries and for legitimately large servers.
