# Brief — issue 562 / custodian-reconnects-peer-down-at-boot

- **Slug:** custodian-reconnects-peer-down-at-boot
- **Track:** alpha
- **Defect:** a D server (a storage node) that is down when the custodian starts is forgotten until
  someone restarts the custodian. `connect_fleet` logs it and leaves it out
  (`crates/server/src/custodian.rs:271-284`), and the run loop only ever looks at the servers it was
  handed (`:793`). GC runs only when it sees every configured server, so garbage collection stays paused
  for the life of the process even after the server is back. The run-loop doc says a paused reclaim "is
  recovered in full on the next whole-fleet pass" (`:621`), which is untrue in this case.
  A second effect, found at Plan by reading: the forgotten server is not in the pass's `unreachable`
  list either, because `live_reconstruction_view` builds that list only from the servers it was handed
  (`:314-334`). So its fragments count as confirmed gone, and a chunk that is short only because of that
  server can raise the data-loss alarm (`Gathered::settle`, `crates/custodian/src/reconstruction.rs:1092`).
- **Success criterion:** a configured D server that was down at startup takes part again once it
  answers, without a custodian restart. A new test, `crates/server/tests/custodian_reconnects_a_peer.rs`,
  runs the **real `wyrd custodian` binary** (`CARGO_BIN_EXE_wyrd`) on a redb data directory the test
  prepared, over real gRPC D servers on loopback, with `--interval-secs 1 --gc-expired-pending`:
  (a) three servers are configured and one is down at startup. A fragment behind an expired write lease
  sits on a server that is up, and another on the one that is down. While it is down neither is
  reclaimed. The test then starts it on its configured address, and both are reclaimed within a bounded
  number of passes, by the same process;
  (b) while it is down, a chunk below its read threshold only because of that server is reported as
  unreachable, and not as lost data;
  (c) a server that goes down again after it was reconnected is handled as any server that drops
  mid-run is today: GC pauses, repair reads around it, and GC resumes when it returns;
  (d) the retries of several down servers do not add up. One server is up and three were down at startup
  and stay so, each at a loopback address whose accept queue is full, so that every dial runs out its
  whole timeout. With `--connect-timeout-secs 2` and an interval of one second, two "gc pass deferred"
  lines in a row come less than 5 seconds apart. Retries one after the other would take at least 7.
  Unchanged and still tested: with every server down at startup the role fails loudly
  (`crates/server/tests/custodian_day_one.rs:1649`); `--reconcile-after-restore` refuses a partial
  fleet; mismatched `--ids` or `--failure-domains` are refused. `cargo xtask ci` is green.
- **Falsifiability:** RED on the plain cargo runner, on loopback. On the base the late server is never
  dialed again, so in (a) the fragments are still there however long the test waits (bound the wait),
  and (b) reports data loss. If (b) turns out not to be red on the base, say so in `build-notes.md`
  with what the base does instead: Plan read it in the code and did not run it. (d) is green on the base,
  which never retries. It guards the change: a version that dials one server after the other fails it.
- **Invariant to restore:** the fleet a pass works on is the fleet the operator configured. In every
  pass each configured server is either in use or counted as unreachable for that pass, whatever its
  state was at startup, and a state that pauses reclamation ends by itself once its cause is gone.
  Sources: `docs/principles.md` §5 C-1 (every state has an actor that exits it in bounded time) and §6,
  storage lifecycle; the run-loop contract at `crates/server/src/custodian.rs:606-626`.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** shares no file with another bundle of this batch.
- **Surfaces:** data
- **Difficulty:** medium
- **Do model:** opus
- **Scope:** how the looping custodian role treats a configured D server that did not answer at startup.
  Any wait on such a server stays bounded by the existing connect timeout, and the retries of several such
  servers together add at most about one connect timeout to a pass, however many there are. This bound is
  for the **retry dials only**. The health probes of servers that are connected still run one after the
  other (`crates/server/src/custodian.rs:314-334`), so several connected servers that stop answering still
  add up, as they do today. Correct the comments that state the
  old behaviour: `connect_fleet`'s doc, `:606-626`, `:900-925`, and
  `crates/server/src/cli/custodian_role.rs:391-397` ("`connect_fleet` never re-dials"). / out of scope:
  keeping the role up when **every** server is down at startup (it fails loudly on purpose); discovering
  servers that are not in `--endpoints`; a server that comes back at another address; relaxing GC's
  whole-fleet gate; the restore one-shot's refusal of a partial fleet; the order of the health probes, and
  of the first dials at startup (`:271-272`). No issue owns those two yet, so do not mark them as deferred.
  If the change makes either one worse, say so in `build-notes.md`.
- **Repro instruction:** start `wyrd custodian --endpoints A,B,C ...` with C stopped, then start C. The
  line "gc pass deferred (2 of 3 ...)" repeats on every pass for good.
- **External dependencies:** none
- **Test file:** `crates/server/tests/custodian_reconnects_a_peer.rs` (NEW). Drive the binary, not
  `connect_fleet` or `run_reconstruction_until`: their signatures may change, and the test must compile
  on the red leg. It must be the only file the patch adds under a `tests/` directory. Redb takes an
  exclusive lock, so the test closes the store before it starts the role and opens it again only after
  the role has stopped; watch the servers' own fragments meanwhile. Reserve the late server's port so
  that no other test can take it.
- **Citations expected:** path:line on the target branch for every change. Peers Do may open: running the
  real role in `crates/server/tests/multipart_reaper_deployed.rs`; a loopback D server in
  `crates/server/tests/dserver.rs:57`; a listener whose accept queue is full, `saturated_listener` in
  `crates/validate/tests/s3_client_smoke_verbs.rs:1901-1917`; the armed expired-lease leg in
  `crates/server/tests/custodian_gc.rs:682`.
- **Prior-art check (triage cycles):** by path. Follow-up of #554. No commit on `main` names #562, no
  open PR touches these files, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): the finding holds; brief revised. The bound now covers the retry dials only, and (d) tests it with
three servers that each use up the whole timeout. The health probes stay one after the other, as today:
changing that is a separate improvement to how a server that drops mid-run is handled. **For the human:**
no issue asks for that yet. File one if it matters to you.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Supply the required seeded Tier-0 recovery coverage — the concurrent fleet-reentry path can resume GC, but its added tests do not exercise seeded scheduling (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:1127`, `AGENTS.md:203`).; T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the brief asserts it, but the supplied single-commit snapshot has no remote or historical review records (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:17`).; T5 Judgment — Bound the fixture's network operations — stalled setup or mutation RPCs can hang outside every polling deadline, violating the standing bounded-await rule (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `crates/server/tests/custodian_reconnects_a_peer.rs:235`, `crates/server/tests/custodian_reconnects_a_peer.rs:253`, `AGENTS.md:196`).; **No test covers a pass in which one absent server connects and another does not, so forgetting a server again would go unnoticed.** `redial_absent` empties the list first (`std::mem::take(absent)`, `crates/server/src/custodian.rs:282`) and relies on the `Err` arm to put each unreached server back (`:297`). I added a `break` after `configured.push(connected)` (`:289`), so the first server to connect drops every absent server after it. Result: `wyrd-server --lib` 106/106, `custodian_day_one` 15/15 and `custodian_reconnects_a_peer` 5/5, all green. Concrete case: four servers configured, 2 and 3 down at startup, 2 returns, then 3 returns. The mutant never dials 3 again and GC stays paused for good, which is the original defect. The tests miss it because legs (a), (b) and (c) have one absent server each, and in leg (d) and the unit test (`:1128`) every dial fails. The 100% in `C4-diff-cov` does not show this: both arms run, but never in the same pass. The shipped code is correct here. A leg I wrote for this case (two down, returning one after the other, with "3 of 4" passes in between) passes on the fix and fails on the mutant. Add that leg, or a unit test of `redial_absent` with mixed results that checks both lists.; `crates/server/tests/custodian_reconnects_a_peer.rs:220` (also `:235` and `:253`): The new `put`, `lose`, and `write_object` helpers block on gRPC connections and requests without an enclosing timeout. `GrpcChunkStore::connect` supplies no request deadline, and `connect_fanout` uses that same constructor. A stalled transport can therefore hang the test outside every `BOUND` check; those checks only run in the role-polling helpers. Bound each helper's complete network operation and reuse `GrpcChunkStore::connect_with_timeout` where individual channel deadlines are needed.; `crates/server/src/custodian.rs:281` and `crates/server/src/custodian.rs:1127`: The new concurrent retry/fleet-reentry path lacks the seeded Tier-0 DST coverage required by the test-fidelity rubric. The paused-Tokio test exercises only three permanently pending dials; the subprocess tests exercise recovery under the host scheduler. Neither supplies seeded coverage of mixed successful/timed-out retries and subsequent failure/recovery through the run loop. Add a seeded regression checking that every configured ID remains accounted for and GC preserves evidence until the whole fleet is reachable.; Missing seeded abuse-case coverage for concurrent peer re-entry (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:883`; threat model §14.5 Premature GC and Split-brain custodian, §14.6–§14.7; ADR-0009). The new concurrent dials change the fleet that can reopen GC. The subprocess regression (`crates/server/tests/custodian_reconnects_a_peer.rs:448`) covers recovery, and the paused-Tokio test (`crates/server/src/custodian.rs:1128`) covers all dials timing out, but neither supplies the seeded Tier-0 coverage required for a new concurrent path. Existing DST GC coverage constructs a fixed fleet and calls reconciliation directly (`crates/dst/tests/custodian.rs:1073`). Add a seeded regression through the actual retry/run-loop path with staggered recovery and subsequent probe failure; assert that a partial fleet preserves pending evidence, and that recovery preserves referenced/within-grace fragments and rejects a stale custodian term. This is a verification gap, not an observed premature deletion; the frozen T4 review independently records the same missing DST coverage.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path disposition against merged history and closed/rejected work — the brief asserts prior art was checked, but the supplied one-commit snapshot and review logs cannot establish it (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:2`).; `docs/design/architecture/06-runtime-view.md:130`: **the doc still gives the old behaviour as a reason, and now contradicts the paragraph this patch adds at `:47`.** Line 130 says: "The role is not kept up on the empty fleet, because it never dials a server again after startup." Line 47 says: "Every pass dials the servers that were down at startup again." The patch corrected the same sentence in the code comment (`crates/server/src/cli/custodian_role.rs:394-395`: the loop would dial again, but a role up over an empty fleet hides the outage from its supervisor) and missed its copy in the doc. Fix: give line 130 that same reason. In the same paragraph, "A pass is bounded by what it may do …" also lacks the one connect timeout for the re-dials, which the patch did add to the matching doc comment (`crates/server/src/custodian.rs:797-800`). The three "NO FINDINGS" passes in `gate-logs/T4-batch-review.log` missed this.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the affected-path history contains only the synthetic base, so the brief's prior-art assertion cannot be independently established from this bundle (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:10`, `pdca-reviewer-562-evidence/source-audit.log:49`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior art against merged history and closed/rejected PRs — the available history contains only a synthetic base and no PR records, so the brief's assertion cannot be independently established; this remains a human item (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:22`, `pdca-reviewer-562-evidence/source-audit.log:47`).; `crates/server/src/custodian.rs:258`, `crates/server/src/cli/custodian_role.rs:191`: **with a name lookup that hangs, Ctrl-C now takes as long as the lookup, not the connect timeout.** The new timeout in `dial` ends the wait, but the lookup keeps running on a runtime thread. When `cmd_custodian` returns, dropping the runtime waits for that thread. Every pass starts another lookup, so one is nearly always running.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Bound outstanding resolver work across retries — a lookup can outlive its timeout while every subsequent pass starts another, eventually obstructing other hostname peers' recovery (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:282`).; `crates/server/src/custodian.rs:261` (also `:282`): **a D server whose name takes longer to look up than the connect timeout is never taken in, although it is up. The base connects to it.** The new timeout covers the lookup as well as the connect. Each pass drops the unfinished lookup and starts again from zero, so no pass can ever succeed. GC then stays paused for good, which is the defect this issue is about.; `crates/server/src/custodian.rs:282`: **the T4 gate's blocking finding is real, and the result is worse than it says: the whole run loop can stop.** Every pass leaves one more blocked thread per absent server whose lookup hangs.; `crates/server/src/custodian.rs:261` and `crates/server/src/custodian.rs:282`: **Repeated timeouts accumulate unfinished DNS lookups.** The timeout drops the dial future, but an already-running blocking name lookup continues. Each subsequent pass starts another lookup for the same absent endpoint. A persistently hung resolver therefore accumulates blocking threads until Tokio's blocking pool fills, then queued work, preventing other hostname-based connections from progressing. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds process exit but does not bound resource use while the role runs. Keep outstanding resolution/dial work bounded per endpoint across passes, while retaining the per-pass deadline. Add coverage that checks this bound across repeated timeouts; the new DNS test at `crates/server/tests/custodian_reconnects_a_peer.rs:746` checks continued passes and exit only. The frozen T4 review reports the same defect; its three entries represent one finding.; **Retry timeouts bound waiting, but not outstanding resolver work.** At `crates/server/src/custodian.rs:261`, timing out drops the dial while a blocking DNS lookup can continue; `crates/server/src/custodian.rs:282` starts another on every pass without accounting for the previous lookup. A sustained resolver stall can therefore fill the runtime's blocking pool and prevent otherwise healthy hostname-based peers from reconnecting, prolonging degraded repair and the GC pause. This weakens the availability defense in threat-model §14.4, Denial of service (repair around lost/slow D servers), under the internal-network fault/adversary boundary of §14.2–§14.3. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds exit only. Bound outstanding resolution work across passes and add a regression asserting bounded in-flight work and independent healthy-peer recovery: `crates/server/tests/custodian_reconnects_a_peer.rs:743` checks pass progress and shutdown, not accumulation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect; it is one finding, not three.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
