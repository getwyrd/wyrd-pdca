# Result — issue 562 / custodian-reconnects-peer-down-at-boot

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a D server (a storage node) that is down when the custodian starts is forgotten until
  someone restarts the custodian. `connect_fleet` logs it and leaves it out
  (`crates/server/src/custodian.rs:271-284`), and the run loop only ever looks at the servers it was
  handed (`:793`). GC runs only when it sees every configured server, so garbage collection stays paused
  for the life of the process even after the server is back. The run-loop doc says a paused reclaim "is
  recovered in full on the next whole-fleet pass" (`:621`), which is untrue in this case.
  A second effect, found at Plan by reading: the forgotten server is not in the pass's `unreachable`
  list either, because `live_reconstruction_view` builds that list only from the servers it was handed
  (`:314-334`). So its fragments count as confirmed gone, and a chunk that is short only because of that
  server can raise the data-loss alarm (`Gathered::settle`, `crates/custodian/src/reconstruction.rs:1092`).
- Success criterion: a configured D server that was down at startup takes part again once it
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
- Repo + branch target: getwyrd/wyrd @ main
- Scope: how the looping custodian role treats a configured D server that did not answer at startup.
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

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran, 6 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 86 of 86 instrumentable changed lines executed (floor 80%); 86 of 289 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.89s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #562: restore configured storage peers that were down when the custodian started; recovery passes, but DNS retries still need a bound on outstanding work.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery without restart, whole-fleet GC safety, false-loss suppression and concurrent retry latency are falsifiable requirements with explicit exclusions (`brief.md:15`, `brief.md:49`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch while retaining its binary test produced six assertion failures, including the false data-loss alarm; two control tests passed (`pdca-reviewer-562-evidence/red.log:432`, `crates/server/tests/custodian_reconnects_a_peer.rs:543`). |
| C3 Change | PASS | The patch remains within configured-peer recovery and the required callers, tests and living documentation; it applies cleanly to the supplied target (`pdca-reviewer-562-evidence/source-audit.log:9`, `docs/design/architecture/06-runtime-view.md:47`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently gives 8/8 passing regressions; the frozen full CI is green, with the local snapshot-only advisory-pin limitation detailed below (`pdca-reviewer-562-evidence/green-restored.log:17`, `gate-logs/C4-ci.log:6731`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Bound outstanding resolver work across retries — a lookup can outlive its timeout while every subsequent pass starts another, eventually obstructing other hostname peers' recovery (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:282`). |
| T1 Structure | PASS | Fleet ownership stays within the server role and uses the existing connector/ChunkStore seam, preserving the backend dependency direction (`crates/server/src/custodian.rs:246`, `crates/server/src/custodian.rs:423`). |
| T2 Shape | PASS | Mixed successful and timed-out retries retain every unresolved peer, and the waits overlap within the required retry budget; both properties have direct assertions (`crates/server/src/custodian.rs:282`, `crates/server/src/custodian.rs:1163`). |
| T3 Runtime | FAIL | Per-pass waits and exit are bounded, but unresolved DNS work can accumulate for the process lifetime; background shutdown only addresses exit (same defect as C5; `crates/server/src/custodian.rs:298`, `crates/server/src/cli/custodian_role.rs:33`). |
| T4 Contribution | FAIL | One distinct deep-review defect remains unresolved, reported three times; affected-path prior art is independently cleared and the contribution-artifact audit is N/A until publish (`gate-logs/T4-batch-review.log:13`, `pdca-reviewer-562-evidence/prior-art.md:70`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The evidence exercises the actual binary plus seeded staggered recovery, another outage, grace/reference preservation and stale-term refusal; fixture network waits are bounded (`crates/server/tests/custodian_reconnects_a_peer.rs:196`, `crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational policy for the intended deployment — GC remains paused until every configured endpoint returns, and retries can add one connect timeout per pass; this trade-off needs operator judgment (`docs/design/architecture/06-runtime-view.md:47`, `crates/server/src/custodian.rs:701`). |

Source citations resolve inside `$PDCA_TARGET` (`target/`); evidence paths resolve in this review directory. Reverse-application and whitespace checks passed, and the original patched state was restored (`pdca-reviewer-562-evidence/restore.log`).

**One implementation correction remains: keep unresolved DNS work bounded.** `AbsentDServer::dial` creates a fresh connector future on each invocation, drops its wait at the timeout, and returns the peer to the retry list. The patch itself documents that a lookup can remain blocked after that cancellation (`crates/server/src/custodian.rs:255`). The next pass starts fresh work for the same peer (`crates/server/src/custodian.rs:884`). `RoleRuntime::drop` prevents an exit hang but does not limit those outstanding operations while the role runs. Retain or otherwise bound unfinished resolution per peer, preserve the per-pass timeout and shutdown behavior, and add a regression asserting bounded outstanding work across timeouts and subsequent peer recovery. The existing resolver test ends after a few passes and checks shutdown, without measuring outstanding work (`crates/server/tests/custodian_reconnects_a_peer.rs:743`). This accumulation finding is source-derived; the reruns confirm the existing timeout/exit assertions, not a blocking-pool exhaustion experiment. The frozen review's three reports describe this same defect, not three separate corrections.

**Verification supports ordinary recovery and the seeded safety properties.**

- Independent binary regression: 8/8 green initially, 6 red and 2 passing controls with production reverted, then 8/8 green after restoration. Recovery, staggered returns, false-loss suppression, repeat outage, concurrent timeout, partial-restore refusal and blocked-resolver exit all ran (`pdca-reviewer-562-evidence/rerun-summary.log:1`).
- Independent feature checks: server `fdb,etcd`, metadata `tikv`, and server `tikv,etcd` all passed clippy with tests enabled (`pdca-reviewer-562-evidence/rerun-summary.log:10`). These are feature compilation/lint results; no live distributed metadata service was exercised.
- Independent CI rerun: formatting, documentation lint/render, clippy, workspace build, dependency-use checks, conformance, global-state/dependency-direction guards and the seeded DST suite passed. Both new recovery properties ran in the 50-seed campaign (`pdca-reviewer-562-evidence/ci.log:5914`, `pdca-reviewer-562-evidence/ci.log:5926`). The command finished with exit 1 solely from the missing snapshot gitlink and its dependent test/audit (`pdca-reviewer-562-evidence/ci.log:6036`); the workspace test command stopped at that xtask test.
- Frozen diff coverage: 86/86 instrumentable changed lines executed; 203 other changed production lines were unscored. The instance-scoped coverage wrapper was adjudicated from its captured output (`gate-logs/C4-diff-cov.log:1504`, `gate-logs/C4-diff-cov.log:1519`).
- C5 mutation testing remains **pending** for the settled round; no mutation result is claimed (`check-gates.json`, row `C5-mutants`).
- T4 contribution-artifact check is **N/A**: the PR description is intentionally drafted after Check, and the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).

**The local CI limitation belongs to the supplied snapshot.** Its base commit and index both omit the `.github/advisory-db` gitlink, which this patch does not touch (`pdca-reviewer-562-evidence/source-audit.log:34`). That causes the index-pin test to fail and prevents the pinned advisory audit (`pdca-reviewer-562-evidence/ci.log:5285`, `pdca-reviewer-562-evidence/ci.log:5303`). The frozen original-worktree log demonstrates the pinned advisory checks passing and the complete CI ending successfully (`gate-logs/C4-ci.log:5953`, `gate-logs/C4-ci.log:5976`, `gate-logs/C4-ci.log:6731`). This is a host/snapshot caveat, not a C4 patch defect; the local full command is not claimed green.

**Prior art is mechanically checked by affected path.** GitHub history was queried for all 13 paths at the real base revision; complete changed-file lists for all 31 closed, unmerged PRs were intersected with those paths. The two overlaps, #647 and #336, concern segmented maps and a withdrawn duplicate ADR, respectively; their closure discussions do not reject this reconnection policy. Results and source links are preserved in `pdca-reviewer-562-evidence/prior-art.md:7` and `pdca-reviewer-562-evidence/prior-art.md:70`.

For deployment follow-up, observe the existing Tier-2 kill/reconstruct campaign (`WYRD_TIER2=1 cargo xtask kill-reconstruct` on its Docker runner; `.github/workflows/tier2-kill-reconstruct.yml:48`). This connectivity change warrants that observation; no new Tier-1 disk-fault concern was found. Fitness-to-purpose remains the human decision stated in the table.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary review: issue 562

**Verdict: refuted for D servers configured by host name. It holds for servers configured by IP address.**
The red→green proof is genuine. The break is in how `dial` gives up a name lookup.

How the lookups were made slow: I ran the built `wyrd custodian` (base and fix) against real `wyrd d-server` processes, with a `getaddrinfo` replacement (`LD_PRELOAD`) that delays or blocks chosen names. No real slow resolver was used.

## Findings

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:261` (also `:282`): **a D server whose name takes longer to look up than the connect timeout is never taken in, although it is up. The base connects to it.** The new timeout covers the lookup as well as the connect. Each pass drops the unfinished lookup and starts again from zero, so no pass can ever succeed. GC then stays paused for good, which is the defect this issue is about.
  - Measured with both servers up, a 3 s lookup for one of them, `--connect-timeout-secs 2`, over 25 s. Base: connected at startup, 22 passes, GC never deferred. Fix: unreachable at startup, 8 of 8 retries failed, GC deferred in 8 of 8 passes.
  - The same happens at the default 10 s timeout with a 12 s lookup (4 of 4 retries failed; the base connected). A 5 s lookup at the default is fine. With the lookup at 0 s, base and fix behave the same.
  - It takes a slow resolver, for example several dead nameservers at glibc's 5 s each.
  - Fix: keep the unfinished dial in `AbsentDServer` and go on polling it next pass, for at most one connect timeout per pass. Add a leg with a lookup that is slow but does end: the current tests only have lookups that never end (`crates/server/tests/custodian_reconnects_a_peer.rs:743`, `:755`). `docs/design/architecture/06-runtime-view.md:47` ("such a server takes part again") is untrue in this case.
- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:282`: **the T4 gate's blocking finding is real, and the result is worse than it says: the whole run loop can stop.** Every pass leaves one more blocked thread per absent server whose lookup hangs.
  - With 3 hanging names the process grew by 3 threads a pass (39 to 57 in 7 passes) and kept working. With 90 it reached 545 threads, tokio's limit of 512 blocking threads plus its workers, by the fifth pass.
  - I then restarted a *healthy* server that is reached by name. Its health probe (`:402`) waited for a free thread and never returned. No pass ran in the 20 s after it was back, and the role was still running 6 s after Ctrl-C. In the 3-name control the passes went on and Ctrl-C worked. So `RoleRuntime` (`crates/server/src/cli/custodian_role.rs:21`) does not cover this case: the loop never gets as far as exiting.
  - Likelihood is low. With one such server at the default settings it takes about 512 passes of 40 s, or 5.7 hours (calculated), and the lookups must never end. Lookups that do end keep the count small.
  - The base does not pile up threads, but it is no better if the name already hangs at startup: it waits there without running a pass.
  - Keeping the unfinished dial, as above, fixes this too: at most one lookup per absent server.
- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:351`: **the startup dials now give up on a slow lookup too, so a role that used to start can refuse to.** With both servers up and both reached by a name that takes 3 s, at `--connect-timeout-secs 2`, the base starts and runs normally. The fix exits 101 with "NO configured D server was reachable at startup", and a supervisor would restart it into the same failure. Keeping the dial between passes does not help here, because the role stops before its first pass. The choice is between refusing to start (now) and waiting for the lookup however long it takes (before). If refusing is right, the description of `--connect-timeout-secs` should say that it covers the name lookup.

## Attempted, could not refute

- **The evidence.** I rebuilt both trees and ran the new test on each: 8 of 8 pass with the fix, 6 of 8 fail on the base, each for its intended reason. The two that pass on the base are leg (d), as the brief says, and the restore refusal, which is unchanged behaviour. The test drives the real binary over real gRPC.
- **Legs (b) and (d) can fail.** Without `unreachable.extend(...)` (`crates/server/src/custodian.rs:889`), leg (b) fails. With the dials made one after another, leg (d) fails with passes 7.0 s apart.
- **A server forgotten when another one connects** (round 1). The unit test (`crates/server/src/custodian.rs:1139`) and the new leg with two late servers both cover it.
- **Seeded coverage** (round 1). The two new DST rows go through `connect_fleet` and `run_reconstruction_until`, and both passed in `gate-logs/C4-ci.log:6610` and `:6621`. I read them and did not re-run them.
- **Work cut short by `shutdown_background`** (`crates/server/src/cli/custodian_role.rs:33`). I found no other `spawn_blocking` call in the workspace that the custodian role uses, so the comment's claim stands.

Not checked: the full `cargo xtask ci`, the TiKV and FoundationDB backends, and `C5-mutants`, which is still pending in `check-gates.json`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:261` and `crates/server/src/custodian.rs:282`: **Repeated timeouts accumulate unfinished DNS lookups.** The timeout drops the dial future, but an already-running blocking name lookup continues. Each subsequent pass starts another lookup for the same absent endpoint. A persistently hung resolver therefore accumulates blocking threads until Tokio's blocking pool fills, then queued work, preventing other hostname-based connections from progressing. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds process exit but does not bound resource use while the role runs. Keep outstanding resolution/dial work bounded per endpoint across passes, while retaining the per-pass deadline. Add coverage that checks this bound across repeated timeouts; the new DNS test at `crates/server/tests/custodian_reconnects_a_peer.rs:746` checks continued passes and exit only. The frozen T4 review reports the same defect; its three entries represent one finding.

No additional correctness or reuse/simplification findings. Reviewed the target source and frozen gate evidence; no tests were re-run.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, placement/pending metadata, leases and fencing tokens; boundaries: operator configuration → custodian (L4), custodian ↔ D servers/internal network, and custodian ↔ metadata/coordination (L4/L5).

- NEEDS-HUMAN [impl] — **Retry timeouts bound waiting, but not outstanding resolver work.** At `crates/server/src/custodian.rs:261`, timing out drops the dial while a blocking DNS lookup can continue; `crates/server/src/custodian.rs:282` starts another on every pass without accounting for the previous lookup. A sustained resolver stall can therefore fill the runtime's blocking pool and prevent otherwise healthy hostname-based peers from reconnecting, prolonging degraded repair and the GC pause. This weakens the availability defense in threat-model §14.4, Denial of service (repair around lost/slow D servers), under the internal-network fault/adversary boundary of §14.2–§14.3. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds exit only. Bound outstanding resolution work across passes and add a regression asserting bounded in-flight work and independent healthy-peer recovery: `crates/server/tests/custodian_reconnects_a_peer.rs:743` checks pass progress and shutdown, not accumulation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect; it is one finding, not three.

No other diff-scoped weakening found. The whole-fleet GC gate remains at `crates/server/src/custodian.rs:1034`. Seeded recovery coverage checks referenced-fragment preservation (`crates/dst/tests/custodian.rs:11773`), reader grace (`crates/dst/tests/custodian.rs:11701`), and stale-term refusal (`crates/dst/tests/custodian.rs:11847`), covering §14.5 Premature GC and Split-brain custodian and §14.6–§14.7. Frozen CI evidence reports these recovery campaigns passing. This was a reading review; no builds or tests were run.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 DESIGN P0/P1 finding\(s\) for the human.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | Each retry pass starts a fresh blocking DNS lookup while earlier timed-out lookups keep running, so a resolver that hangs piles up blocking threads; the adversary measured the pool filling up and the whole run loop stalling, including healthy hostname peers and Ctrl-C. | crates/server/src/custodian.rs:261, crates/server/src/custodian.rs:282 | T4 batched multi-pass rubric review \(gating, 3 blocking = one defect\); reviewer C5/T3; advisory code-review; advisory security-review; advisory adversary |
| IMPL | P1 | A D server whose name lookup takes longer than the connect timeout never rejoins, even though it is up, because each pass drops the unfinished lookup and starts again from zero; the base connected to such a server. | crates/server/src/custodian.rs:261, crates/server/src/custodian.rs:282 | advisory adversary |
| DESIGN | P1 | The startup dials now give up on a slow name lookup too, so a role whose servers are all reached by slow-resolving names exits 101 where the base started and ran normally. | crates/server/src/custodian.rs:351 | advisory adversary |
| HUMAN | P2 | A server that was down at startup and comes back hung \(it accepts TCP but never answers\) now counts as connected, and its serial health probe adds a full connect timeout to every pass \(7 s versus 1 s on the base\). | crates/server/src/custodian.rs:883, crates/server/src/custodian.rs:401 | advisory adversary \(earlier round, deferred to human\); acknowledged in build-notes |

Notes: Legs \(a\)–\(d\) and the unchanged behaviours are green on the real binary, cargo xtask ci is green, and the red→green proof was independently confirmed, so the criterion holds in its main case. However, the gating T4 gate is red on the DNS-accumulation defect, and hostname-configured servers with slow resolvers still never rejoin. Two §6 items are no longer open and are left out: the multi-peer scope item was answered by the brief revision \(the bound covers retry dials only, and \(d\) tests it\), and the false T4 finding at custodian\_reconnects\_a\_peer.rs:595 is gone, now answered by an added precondition assertion; prior art is also independently cleared by the reviewer. The builder flags that the patch edits several test files not named in the brief, so the 'shares no file with another bundle' ordering note may not hold; the human may want to check batch conflicts. This is auto-iteration 4 with a 156 KB patch, so the size backstop and max\_auto\_iters may stop a further rebuild.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Bound outstanding resolver work across retries — a lookup can outlive its timeout while every subsequent pass starts another, eventually obstructing other hostname peers' recovery (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:282`).
- [ ] Validation — fitness-to-purpose — Accept the operational policy for the intended deployment — GC remains paused until every configured endpoint returns, and retries can add one connect timeout per pass; this trade-off needs operator judgment (`docs/design/architecture/06-runtime-view.md:47`, `crates/server/src/custodian.rs:701`).
- [ ] `crates/server/src/custodian.rs:261` (also `:282`): **a D server whose name takes longer to look up than the connect timeout is never taken in, although it is up. The base connects to it.** The new timeout covers the lookup as well as the connect. Each pass drops the unfinished lookup and starts again from zero, so no pass can ever succeed. GC then stays paused for good, which is the defect this issue is about.
- [ ] `crates/server/src/custodian.rs:282`: **the T4 gate's blocking finding is real, and the result is worse than it says: the whole run loop can stop.** Every pass leaves one more blocked thread per absent server whose lookup hangs.
- [ ] `crates/server/src/custodian.rs:351`: **the startup dials now give up on a slow lookup too, so a role that used to start can refuse to.** With both servers up and both reached by a name that takes 3 s, at `--connect-timeout-secs 2`, the base starts and runs normally. The fix exits 101 with "NO configured D server was reachable at startup", and a supervisor would restart it into the same failure. Keeping the dial between passes does not help here, because the role stops before its first pass. The choice is between refusing to start (now) and waiting for the lookup however long it takes (before). If refusing is right, the description of `--connect-timeout-secs` should say that it covers the name lookup.
- [ ] `crates/server/src/custodian.rs:261` and `crates/server/src/custodian.rs:282`: **Repeated timeouts accumulate unfinished DNS lookups.** The timeout drops the dial future, but an already-running blocking name lookup continues. Each subsequent pass starts another lookup for the same absent endpoint. A persistently hung resolver therefore accumulates blocking threads until Tokio's blocking pool fills, then queued work, preventing other hostname-based connections from progressing. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds process exit but does not bound resource use while the role runs. Keep outstanding resolution/dial work bounded per endpoint across passes, while retaining the per-pass deadline. Add coverage that checks this bound across repeated timeouts; the new DNS test at `crates/server/tests/custodian_reconnects_a_peer.rs:746` checks continued passes and exit only. The frozen T4 review reports the same defect; its three entries represent one finding.
- [ ] **Retry timeouts bound waiting, but not outstanding resolver work.** At `crates/server/src/custodian.rs:261`, timing out drops the dial while a blocking DNS lookup can continue; `crates/server/src/custodian.rs:282` starts another on every pass without accounting for the previous lookup. A sustained resolver stall can therefore fill the runtime's blocking pool and prevent otherwise healthy hostname-based peers from reconnecting, prolonging degraded repair and the GC pause. This weakens the availability defense in threat-model §14.4, Denial of service (repair around lost/slow D servers), under the internal-network fault/adversary boundary of §14.2–§14.3. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds exit only. Bound outstanding resolution work across passes and add a regression asserting bounded in-flight work and independent healthy-peer recovery: `crates/server/tests/custodian_reconnects_a_peer.rs:743` checks pass progress and shutdown, not accumulation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect; it is one finding, not three.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- [ ] **The multi-peer timeout promise has an unresolved scope and no acceptance check.** `brief.md:45–46` requires several down servers not to delay a pass by the sum of their timeouts, but the scenarios at `brief.md:19–26` cover only one down server and no deliberately slow connections. On the target, initial dials are serial (`crates/server/src/custodian.rs:271–272`), and each pass also awaits health probes serially (`crates/server/src/custodian.rs:320–324`); the transport applies the same timeout to requests and connections (`crates/chunkstore-grpc/src/client.rs:319–328`). Parallel re-dials alone therefore would not satisfy a whole-pass guarantee when several previously reconnected peers stop responding. That would require changing the existing probe scheduling too, beyond merely retaining startup omissions, while `brief.md:25–26` promises existing mid-run handling. Revise the brief to specify whether the non-additive bound covers retry dials alone or also health probes, and add an acceptance case with multiple peers consuming their timeout budgets and an explicit aggregate bound. The current single-peer red→green scenario cannot distinguish serial retries from the promised behavior.
- [ ] `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).
- [ ] **The one blocking T4 finding is false, so reject it on the record; do not send it to a rebuild.** `gate-logs/T4-batch-review.log` says of `crates/server/tests/custodian_reconnects_a_peer.rs:595` that "the first degraded pass already moves fragment 2 onto server 3", so `rebuilt(2)` would be true before the second outage. It is not. Nothing queues the object's chunk during the first outage: scrub visits only servers in the live fleet (`crates/custodian/src/scrub.rs:255`), and it finds every fragment there intact. The role's log shows `reconstruction_queue_depth=0` until the test loses fragment 1. I added an assertion just before `:582` that server `i` holds fragment `i` and no other server holds any. It passed 5 of 5 runs. Fragment 2 reached server 3 only after the second outage, so the leg does test repair around the reconnected server. If another round runs anyway, that assertion is worth adding, because it states the precondition the T4 pass misread.

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — C5 Causal adequacy — Bound outstanding resolver work across retries — a lookup can outlive its timeout while every subsequent pass starts another, eventually obstructing other hostname peers' recovery (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:282`).; `crates/server/src/custodian.rs:261` (also `:282`): **a D server whose name takes longer to look up than the connect timeout is never taken in, although it is up. The base connects to it.** The new timeout covers the lookup as well as the connect. Each pass drops the unfinished lookup and starts again from zero, so no pass can ever succeed. GC then stays paused for good, which is the defect this issue is about.; `crates/server/src/custodian.rs:282`: **the T4 gate's blocking finding is real, and the result is worse than it says: the whole run loop can stop.** Every pass leaves one more blocked thread per absent server whose lookup hangs.; `crates/server/src/custodian.rs:261` and `crates/server/src/custodian.rs:282`: **Repeated timeouts accumulate unfinished DNS lookups.** The timeout drops the dial future, but an already-running blocking name lookup continues. Each subsequent pass starts another lookup for the same absent endpoint. A persistently hung resolver therefore accumulates blocking threads until Tokio's blocking pool fills, then queued work, preventing other hostname-based connections from progressing. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds process exit but does not bound resource use while the role runs. Keep outstanding resolution/dial work bounded per endpoint across passes, while retaining the per-pass deadline. Add coverage that checks this bound across repeated timeouts; the new DNS test at `crates/server/tests/custodian_reconnects_a_peer.rs:746` checks continued passes and exit only. The frozen T4 review reports the same defect; its three entries represent one finding.; **Retry timeouts bound waiting, but not outstanding resolver work.** At `crates/server/src/custodian.rs:261`, timing out drops the dial while a blocking DNS lookup can continue; `crates/server/src/custodian.rs:282` starts another on every pass without accounting for the previous lookup. A sustained resolver stall can therefore fill the runtime's blocking pool and prevent otherwise healthy hostname-based peers from reconnecting, prolonging degraded repair and the GC pause. This weakens the availability defense in threat-model §14.4, Denial of service (repair around lost/slow D servers), under the internal-network fault/adversary boundary of §14.2–§14.3. The new `shutdown_background()` at `crates/server/src/cli/custodian_role.rs:33` bounds exit only. Bound outstanding resolution work across passes and add a regression asserting bounded in-flight work and independent healthy-peer recovery: `crates/server/tests/custodian_reconnects_a_peer.rs:743` checks pass progress and shutdown, not accumulation. The frozen `gate-logs/T4-batch-review.log` independently reports this same defect; it is one finding, not three.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
