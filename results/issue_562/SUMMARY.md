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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (9 test(s) ran, 7 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 97.1% — 99 of 102 instrumentable changed lines executed (floor 80%); 102 of 352 changed lines were instrum
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #562: restore automatic custodian recovery for D servers down at startup, without premature GC or false data-loss alarms; no patch defect found, with prior-art confirmation and fitness-to-purpose left to human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery, outage classification, repeated outages and concurrent retry deadlines have falsifiable binary-level criteria and explicit scope limits (`brief.md:14`, `brief.md:45`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining its new test reproduced seven failures, including stranded garbage and the false data-loss alarm (`pdca-reviewer-562-evidence/red.log:433`). |
| C3 Change | PASS | The change addresses configured-fleet continuity and documents its timeout semantics; every supplied base and patched blob matches the target (`crates/server/src/custodian.rs:350`, `docs/design/architecture/06-runtime-view.md:47`, `pdca-reviewer-562-evidence/source-audit.log:1`). |
| C4 Verification (red→green) | PASS | Restoring the same patch made all nine subprocess tests pass; the focused dial-state test and both 50-seed campaigns also passed independently (`pdca-reviewer-562-evidence/green.log:18`, `pdca-reviewer-562-evidence/dial-unit.log:9`, `pdca-reviewer-562-evidence/dst-fencing.log:8`). |
| C5 Causal adequacy | PASS | Configured identities remain recoverable and unavailable fragments remain distinguishable from lost data; retained slow dials address resolver accumulation without a capability-probe workaround (`crates/server/src/custodian.rs:275`, `crates/server/src/custodian.rs:308`, `crates/server/src/custodian.rs:917`). |
| T1 Structure | PASS | Fleet recovery stays within the server's existing connector seam, while GC retains its whole-fleet safety boundary (`crates/server/src/custodian.rs:231`, `crates/server/src/custodian.rs:1062`, `pdca-reviewer-562-evidence/guards.log:17`). |
| T2 Shape | PASS | The patch adds only the designated integration-test file, updates the living runtime description and passes independent formatting, spelling and documentation checks (`pdca-reviewer-562-evidence/source-audit.log:14`, `pdca-reviewer-562-evidence/format.log:2`, `pdca-reviewer-562-evidence/docs-lint.log:2`). |
| T3 Runtime | PASS | Real loopback and blocked-resolver tests confirm bounded concurrent retry waits, stable resolver-thread count, eventual recovery and process exit (`crates/server/tests/custodian_reconnects_a_peer.rs:666`, `crates/server/tests/custodian_reconnects_a_peer.rs:780`, `pdca-reviewer-562-evidence/green.log:14`). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path prior art against merged history and closed/rejected work — the brief asserts a check, but this one-commit snapshot has no remote or review records to establish its disposition (`brief.md:76`, `pdca-reviewer-562-evidence/prior-art.log:6`). |
| T5 Judgment | PASS | Mixed retry results, subsequent outages, retained lease evidence, reader grace and stale-leader fencing are exercised through the production loop; fixture RPC waits are bounded (`crates/dst/tests/custodian.rs:11663`, `crates/dst/tests/custodian.rs:11822`, `crates/server/tests/custodian_reconnects_a_peer.rs:198`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the documented operational recovery envelope — GC still waits for every configured endpoint, and established-peer health probes remain serial, so automated recovery evidence cannot decide deployment fitness (`brief.md:45`, `crates/server/src/custodian.rs:1044`, `docs/design/architecture/06-runtime-view.md:47`). |

Independent verification supports the recovery claim. The unmodified new integration test compiled on the base, produced seven failures and two passes, then passed all nine cases after `git stash pop`. This includes the real binary, real gRPC servers, saturated TCP accept queues and a real glibc lookup blocked on a named pipe; no replacement compiler, resolver or transport supplied the result. The dial-state unit test also passed. Both new DST campaigns passed with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`, covering staggered recovery and fencing (`pdca-reviewer-562-evidence/red.log:442`, `pdca-reviewer-562-evidence/green.log:18`, `pdca-reviewer-562-evidence/dst-recovery.log:1`, `pdca-reviewer-562-evidence/dst-fencing.log:8`).

Independent scanners passed: formatting, typos, docs lint, the actual repository guards invoked by `ci-dry-run`, statics, conformance and server clippy across all targets. The dry-run's printed workspace build/test commands were not executed by that dry-run; the scoped compilations and tests above were executed separately (`pdca-reviewer-562-evidence/guards.log:4`, `pdca-reviewer-562-evidence/statics.log:4`, `pdca-reviewer-562-evidence/conformance.log:2`, `pdca-reviewer-562-evidence/clippy-server.log:1`).

The remaining gate judgments use the supplied frozen logs; instance-scoped wrappers are not part of this target snapshot. Full CI reports all checks passed, including the seeded tests; TiKV/etcd feature compilation completed; and the batched review reports zero findings. Diff coverage is 99/102 instrumentable changed lines (97.1%), with 250 other changed lines unscored, not a claim that every changed line ran (`gate-logs/C4-ci.log:6732`, `gate-logs/host-tikv.log:213`, `gate-logs/T4-batch-review.log:13`, `gate-logs/C4-diff-cov.log:1504`). The contribution-artifact audit is **N/A** at Check: its subject is drafted later and its substantive audit is required at publish (`gate-logs/T4-contribution.log:10`). Mutation testing is pending for the settled round and supplies no result here (`check-gates.json:69`).

Source citations resolve against `$PDCA_TARGET`; all thirteen file pairs match `patch.diff`, so there is no target-staleness caveat. The patch was restored intact and the temporary stash consumed (`pdca-reviewer-562-evidence/source-audit.log:1`). No unmet external dependency was identified for the brief's loopback/redb criteria. Observe reconnect behavior in the existing Tier-2 kill/reconstruct campaign after integration; this is follow-up deployment observation, not an unrun prerequisite or an implementation finding. No new disk-adapter behavior calls for a separate Tier-1 fault campaign (`AGENTS.md:79`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 562

One refutation landed: a regression from the base at startup, for a human to decide. The run-loop fix and its red→green evidence held up against everything else I tried.

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:286` (used at startup by `:379`), `crates/server/src/cli/custodian_role.rs:409-451` and `:489`: **if name lookups take longer than `--connect-timeout-secs`, the role now refuses to start, or refuses the restore pass, although every D server is up. The base does both.** The new timeout around a dial also covers the lookup at startup. The run loop makes up for that by keeping the unfinished dial for the next pass. Two paths end before any next pass, so there the kept dial is dropped:
  - no server connected at startup: the role panics with "NO configured D server was reachable at startup", and a supervisor that restarts it gets the same result each time;
  - `--reconcile-after-restore`: it refuses as soon as one name is slow.

  **Reproduced** with the real binary, three D servers up on loopback, `--connect-timeout-secs 2`, and each `getaddrinfo` delayed by 3 s through a preloaded library:

  | Case | Base | Patch |
  |---|---|---|
  | Loop, all three endpoints by name | starts with 3 of 3, GC reclaims | exit 101, "3 endpoint(s) all unreachable" |
  | Restore one-shot, all three by name | exit 0, reconciliation complete | exit 101, same panic |
  | Restore one-shot, one of three by name | not run | exit 1, "only 2 of 3 configured D server(s) are reachable" |

  The default timeout is 10 s, so this needs a slow resolver, for example a dead first nameserver plus a search list (I did not measure that case). Raising `--connect-timeout-secs` avoids it, but also lengthens every request timeout. No test covers it: `does_not_hold_up_the_failure_when_no_server_is_reachable` (`crates/server/tests/custodian_reconnects_a_peer.rs:820`) only has lookups that never end.

  **Why this is a human's call:** the patch documents the behaviour as intended (`docs/design/architecture/06-runtime-view.md:47`, `crates/server/src/cli.rs:292`), and there is a real trade-off. The base waits for a slow name but hangs on a lookup that never ends; the patch does the reverse. Either accept it, or have these two paths wait longer for the dials they kept, up to a limit you choose. The brief's "unchanged" clause covers a fleet that is down, not one that is up with slow names.

## Attempted and could not refute

- **The red→green proof.** Re-run on separate copies of the base and the patch: 7 of 9 tests fail on the base, 9 of 9 pass on the patch, matching `gate-logs/C4-verify.log`. The tests drive the real binary over real gRPC. Leg (b) is red on the base for the claimed reason: its "no data is lost" assertion fails (`crates/server/tests/custodian_reconnects_a_peer.rs:545`). Leg (d) and the restore-refusal leg are green on the base; the brief says so for (d).
- **Flaky tests.** 24 runs of the new test file, 8 at a time, all passed. That includes the thread-count check at `:780` and the timing check in leg (d).
- **The seeded coverage.** The two new DST tests passed 5,000 seeds (`MADSIM_TEST_SEED=1000`); CI runs 50.
- **A kept dial that gives a stale answer** (`crates/server/src/custodian.rs:270-290`). If it fails, a fresh dial follows in the same wait; removing that step fails the unit test. If it connects to a server that has since gone down, the health probe still drops that server and GC stays paused.
- **A slow name in the run loop.** With one of three servers behind a 9 s lookup and a 2 s timeout, the role takes it in after a few passes and GC runs.
- **Exit without waiting for blocked threads** (`RoleRuntime`, `crates/server/src/cli/custodian_role.rs`). I searched the non-test code for other blocking calls this could cut short. The only ones are in `chunkstore-fs` and `validate`, which the custodian role does not run on this runtime.

The mutation gate (`C5-mutants`) is still pending in `check-gates.json`. I tried one mutant by hand and ran no sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed the source at `$PDCA_TARGET` and the supplied frozen gate evidence. CI includes the new seeded DST cases; all nine subprocess regressions pass, with seven failing before the fix. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, metadata/pending-orphan evidence, leases and fencing tokens; boundaries: operator/admin → custodian (L4), custodian ↔ D servers, and custodian ↔ metadata/coordination (L4/L5).

No security findings. The diff improves recovery availability; no weakened defence or missing abuse-case test was identified.

- GC still requires the whole operator-configured fleet, preserves reader grace and the expired-pending policy, and stops on fencing (`crates/server/src/custodian.rs:1062`). The restore one-shot still refuses a partial fleet (`crates/server/src/cli/custodian_role.rs:489`). These preserve §14.5 Premature GC and Split-brain custodian mitigations.
- Retry waits are bounded, retain at most one unfinished dial per absent peer, and preserve each peer's identity (`crates/server/src/custodian.rs:270`, `crates/server/src/custodian.rs:308`). The regression checks bounded resolver work, independent peer recovery, and eventual reclamation (`crates/server/tests/custodian_reconnects_a_peer.rs:780`), supporting §14.4 Denial of service.
- Seeded tests exercise staggered recovery and another outage, preserve pending evidence, referenced fragments and reader grace, and reject a stale custodian term (`crates/dst/tests/custodian.rs:11726`, `crates/dst/tests/custodian.rs:11822`), covering §14.6–§14.7 Premature GC and Split-brain custodian. No threat-model wording update is required by these changes.

Reading review only; no build or tests run. Frozen `gate-logs/C4-ci.log` records both seeded tests passing; `gate-logs/C4-verify.log` records all nine subprocess tests passing on the fix, with seven failing without it.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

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

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T4 Contribution — Confirm affected-path prior art against merged history and closed/rejected work — the brief asserts a check, but this one-commit snapshot has no remote or review records to establish its disposition (`brief.md:76`, `pdca-reviewer-562-evidence/prior-art.log:6`).
- [x] Validation — fitness-to-purpose — Accept the documented operational recovery envelope — GC still waits for every configured endpoint, and established-peer health probes remain serial, so automated recovery evidence cannot decide deployment fitness (`brief.md:45`, `crates/server/src/custodian.rs:1044`, `docs/design/architecture/06-runtime-view.md:47`).
- [x] `crates/server/src/custodian.rs:286` (used at startup by `:379`), `crates/server/src/cli/custodian_role.rs:409-451` and `:489`: **if name lookups take longer than `--connect-timeout-secs`, the role now refuses to start, or refuses the restore pass, although every D server is up. The base does both.** The new timeout around a dial also covers the lookup at startup. The run loop makes up for that by keeping the unfinished dial for the next pass. Two paths end before any next pass, so there the kept dial is dropped:
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The multi-peer timeout promise has an unresolved scope and no acceptance check.** `brief.md:45–46` requires several down servers not to delay a pass by the sum of their timeouts, but the scenarios at `brief.md:19–26` cover only one down server and no deliberately slow connections. On the target, initial dials are serial (`crates/server/src/custodian.rs:271–272`), and each pass also awaits health probes serially (`crates/server/src/custodian.rs:320–324`); the transport applies the same timeout to requests and connections (`crates/chunkstore-grpc/src/client.rs:319–328`). Parallel re-dials alone therefore would not satisfy a whole-pass guarantee when several previously reconnected peers stop responding. That would require changing the existing probe scheduling too, beyond merely retaining startup omissions, while `brief.md:25–26` promises existing mid-run handling. Revise the brief to specify whether the non-additive bound covers retry dials alone or also health probes, and add an acceptance case with multiple peers consuming their timeout budgets and an explicit aggregate bound. The current single-peer red→green scenario cannot distinguish serial retries from the promised behavior.
- [x] `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).
- [x] **The one blocking T4 finding is false, so reject it on the record; do not send it to a rebuild.** `gate-logs/T4-batch-review.log` says of `crates/server/tests/custodian_reconnects_a_peer.rs:595` that "the first degraded pass already moves fragment 2 onto server 3", so `rebuilt(2)` would be true before the second outage. It is not. Nothing queues the object's chunk during the first outage: scrub visits only servers in the live fleet (`crates/custodian/src/scrub.rs:255`), and it finds every fragment there intact. The role's log shows `reconstruction_queue_depth=0` until the test loses fragment 1. I added an assertion just before `:582` that server `i` holds fragment `i` and no other server holds any. It passed 5 of 5 runs. Fragment 2 reached server 3 only after the second outage, so the leg does test repair around the reconnected server. If another round runs anyway, that assertion is worth adding, because it states the precondition the T4 pass misread.
- [x] `crates/server/src/custodian.rs:351`: **the startup dials now give up on a slow lookup too, so a role that used to start can refuse to.** With both servers up and both reached by a name that takes 3 s, at `--connect-timeout-secs 2`, the base starts and runs normally. The fix exits 101 with "NO configured D server was reachable at startup", and a supervisor would restart it into the same failure. Keeping the dial between passes does not help here, because the role stops before its first pass. The choice is between refusing to start (now) and waiting for the lookup however long it takes (before). If refusing is right, the description of `--connect-timeout-secs` should say that it covers the name lookup.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue to file (wyrd): custodian startup and `--reconcile-after-restore` give up when D-server name lookups outlast `--connect-timeout-secs`, though every server is up; wait longer for the kept dials, up to a limit.
- Follow-up issue to file (wyrd): run the custodian's health probes side by side; a D server that comes back hung slows every pass by a full connect timeout.
