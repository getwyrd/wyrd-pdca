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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran, 4 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 261 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.79s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #562: restore custodian participation for D servers down at startup; independent red→green verification found no confirmed implementation defect.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery, false-loss reporting, repeat outages and retry latency have falsifiable acceptance criteria; startup and health-probe ordering remain explicitly outside scope (`brief.md:15`, `brief.md:49`). |
| C2 Reproduction (red pre-fix) | PASS | Stashing the tracked fix while retaining the binary-driven regression reproduced four behavioral failures, including false data loss and permanent GC deferral; two controls passed (`pdca-reviewer-562-evidence/red.log:407`). |
| C3 Change | PASS | Configured peers remain accounted for without relaxing whole-fleet reclamation; existing all-down and topology-rejection tests also pass (`crates/server/src/custodian.rs:888`, `crates/server/src/custodian.rs:1033`, `pdca-reviewer-562-evidence/existing-regressions.log:10`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch changes the same six tests from four failures to six passes; existing day-one/GC regressions and the mixed-dial unit test pass (`pdca-reviewer-562-evidence/restored-green.log:16`, `pdca-reviewer-562-evidence/existing-regressions.log:24`, `pdca-reviewer-562-evidence/dial-unit.log:10`). |
| C5 Causal adequacy | PASS | Retaining and retrying omitted endpoints removes the permanent-loss cause; mixed success/timeout, staggered recovery and stale-term protection have executable coverage, without a capability-probe workaround (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:1170`, `crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`). |
| T1 Structure | PASS | Transport remains behind the existing narrow connector trait, with fleet ownership in the server layer and maintenance policy unchanged (`crates/server/src/custodian.rs:231`, `crates/server/src/custodian.rs:422`). |
| T2 Shape | PASS | Call sites and living documentation agree on recovery and the retry-only timeout bound; formatting and documentation lint pass (`docs/design/architecture/06-runtime-view.md:47`, `docs/design/architecture/06-runtime-view.md:130`, `pdca-reviewer-562-evidence/docs-lint.log:1`). |
| T3 Runtime | PASS | Concurrent, individually bounded dials preserve failed peers for the next pass; both the mixed-outcome timer test and real saturated-socket regression pass (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:297`, `pdca-reviewer-562-evidence/dial-unit.log:8`, `pdca-reviewer-562-evidence/restored-green.log:14`). |
| T4 Contribution | NEEDS-HUMAN | Confirm affected-path prior art against merged history and closed/rejected PRs — the available history contains only a synthetic base and no PR records, so the brief's assertion cannot be independently established; this remains a human item (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:22`, `pdca-reviewer-562-evidence/source-audit.log:47`). |
| T5 Judgment | PASS | The frozen review's claimed vacuous second-outage assertion is refuted: fragment 2's replacement first appears after fragment 1 is deleted during that outage, and the unmodified test passes (`crates/server/tests/custodian_reconnects_a_peer.rs:589`, `pdca-reviewer-562-evidence/second-outage-observation.log:9`, `pdca-reviewer-562-evidence/second-outage-observation.log:10`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve deployment fit of recovery at the configured address and the unchanged whole-fleet GC pause — executable evidence establishes behavior, but operational acceptance remains the maintainer's decision (`brief.md:49`, `crates/server/src/custodian.rs:1012`). |

Source citations are relative to `$PDCA_TARGET`; bundle and evidence citations are relative to this review directory. All 13 patched file hashes matched the supplied diff before and after the stash/pop, so there is no stale-target caveat (`pdca-reviewer-562-evidence/restored-source-audit.log:1`).

**Reject the frozen T4 test-gap finding.** Its claim is that the first degraded pass already relocates fragment 2 (`gate-logs/T4-batch-review.log:13`). Scrub checks only the live fleet, and reconstruction drains queued obligations (`crates/custodian/src/scrub.rs:255`, `crates/custodian/src/reconstruction.rs:238`); the frozen reproduction actually records an empty startup repair queue (`gate-logs/C4-verify.log:184`). More decisively, a separate run of the unmodified test, with fragment filenames observed every 2 ms, showed initial GC recovery at 1.109 s, deletion of fragment 1 at 2.130 s, and the first replacement of fragment 2 on server 3 at 3.189 s. Fragment 1 was also rebuilt then, and subsequent GC resumed at 6.225 s (`pdca-reviewer-562-evidence/second-outage-observation.log:7`). The assertion exercises the second outage. This is the recorded rejection reason; the frozen gate artifact itself still reports `fail`.

**Verification distinguishes independent runs from frozen evidence.** The independent binary tests use real gRPC loopback servers and redb; no substitute transport or service was needed. Stash/pop restored the original patch exactly. The additional checks comprise the mixed-dial unit test, all 15 day-one tests, all 17 GC tests, formatting, documentation lint, the custodian DST suite and repository scanners. With `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`, the custodian suite passed 78 tests with one pre-existing ignored test; both new properties and the committed-seed replay passed (`pdca-reviewer-562-evidence/dst.log:313`, `pdca-reviewer-562-evidence/dst.log:326`, `pdca-reviewer-562-evidence/dst.log:340`). Repository guards passed through `cargo xtask ci-dry-run`, which executes the guards but only prints the later build/test commands; the separate statics and conformance checks passed too (`pdca-reviewer-562-evidence/scanners.log:56`, `pdca-reviewer-562-evidence/scanners.log:24`, `pdca-reviewer-562-evidence/scanners.log:35`). Initial attempts to invoke internal guards as standalone tasks were command-selection errors, not patch failures.

The instance-scoped gate wrappers are not supplied here. Their frozen logs establish complete CI success (`gate-logs/C4-ci.log:6729`), TiKV/server feature compilation (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`), and coverage of 76/76 instrumentable changed lines; 185 changed lines were unscored, so this is not a claim that all changed code was exercised (`gate-logs/C4-diff-cov.log:1501`). These complete gate runs were not independently repeated.

- **T4-contribution: N/A.** Publication artifacts are intentionally absent; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`).
- **C5-mutants: N/A for this round.** The row is pending until the settled round; no mutation result is claimed (`check-gates.json:73`).

Real multi-host Tier-2 kill/reconstruct observation is a useful deployment follow-up for this custodian change; disk-fault-specific Tier-1 work is not required by the changed surface. Neither substitutes for the seeded Tier-0 checks.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 562

I could not refute the fix itself: a server that was down at startup is dialed again, counted as unreachable meanwhile, and taken back in. I found one small defect in how the role exits. The finding that keeps the T4 gate red is false.

## Findings

- NEEDS-HUMAN [human] — **The one blocking T4 finding is false, so reject it on the record; do not send it to a rebuild.** `gate-logs/T4-batch-review.log` says of `crates/server/tests/custodian_reconnects_a_peer.rs:595` that "the first degraded pass already moves fragment 2 onto server 3", so `rebuilt(2)` would be true before the second outage. It is not. Nothing queues the object's chunk during the first outage: scrub visits only servers in the live fleet (`crates/custodian/src/scrub.rs:255`), and it finds every fragment there intact. The role's log shows `reconstruction_queue_depth=0` until the test loses fragment 1. I added an assertion just before `:582` that server `i` holds fragment `i` and no other server holds any. It passed 5 of 5 runs. Fragment 2 reached server 3 only after the second outage, so the leg does test repair around the reconnected server. If another round runs anyway, that assertion is worth adding, because it states the precondition the T4 pass misread.

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:258`, `crates/server/src/cli/custodian_role.rs:191`: **with a name lookup that hangs, Ctrl-C now takes as long as the lookup, not the connect timeout.** The new timeout in `dial` ends the wait, but the lookup keeps running on a runtime thread. When `cmd_custodian` returns, dropping the runtime waits for that thread. Every pass starts another lookup, so one is nearly always running.
  - **Measured on the real binary:** one server up, one endpoint whose lookup hangs for 20 s (a `getaddrinfo` shim), `--connect-timeout-secs 2 --interval-secs 1`, SIGINT after 25 s in the loop. The base exits in 0.01 s, the patch in 18.9 s.
  - **Why it is in scope:** the brief bounds "any wait on such a server" by the connect timeout, and the comments at `:256` and `:1114` name this exact case. The unit test covers it only with a fake connector, which leaves no thread behind.
  - **Severity is low.** It needs endpoints given by name and a resolver that hangs. The shipped systemd unit is not affected: it stops the role with SIGTERM, which the role does not catch. The base already has the same delay for a connected server that drops mid-run (8.0 s in a similar run); the patch extends it to servers that were down at startup.
  - **A fix that worked here:** keep the result of `runtime.block_on(..)`, call `runtime.shutdown_background()`, then return the result. Exit took 1.9 s, the rest of the pass in hand. I did not check whether the OTLP exporter needs the runtime to flush at exit; if it does, use `shutdown_timeout` with a short limit.

## Attempted and could not refute

- **Red to green.** All 6 tests pass on the patch in my own build. `gate-logs/C4-verify.log` shows 4 red on the base, each for the stated reason; leg (b) fails on a real `DATA IS LOST` line. Leg (d) and the restore refusal are green on the base, as the brief says of (d). The tests drive the built `wyrd` binary, not a copy of its logic.
- **Weak tests.** I made four hand mutants of `crates/server/src/custodian.rs`, and each is caught: a `break` after the first server that connects, absent servers left out of `unreachable`, one dial after the other, and a wrong failure domain on the reconnected server. The first is the gap round 1 reported; the unit test and the "one by one" leg now both catch it. `C5-mutants` is still pending, and this does not replace it.
- **Seeded rows** (`crates/dst/tests/custodian.rs`). The gate runs 50 seeds. I ran 9,000 seeds of the late-servers property and 6,000 of the deposed-role property, with no failure.
- **Flakiness.** The new test file passed 3 of 3 runs with 40 busy loops on 32 cores.
- **Callers.** Every caller of the changed signatures is updated, the TiKV and FoundationDB arms included. No gate here compiles the FoundationDB arm; I only read it (`crates/server/src/cli/custodian_role.rs:1172`).
- **Fleet order.** A reconnected server goes to the end of the list. I found nothing in repair, scrub or GC that depends on the order.
- **Docs.** Line 130 of `docs/design/architecture/06-runtime-view.md`, the round 2 finding, is corrected, and its section references are right. I found no other text that still says a server is never dialed again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues identified in this diff.

- Frozen T4 finding at `crates/server/tests/custodian_reconnects_a_peer.rs:595` is not substantiated by the target source. During the first outage, scrub visits only the live fleet (`crates/custodian/src/scrub.rs:255`); it does not enqueue the disconnected server's fragment. Reconstruction consumes the repair queue (`crates/custodian/src/reconstruction.rs:238`), which the object's write setup does not populate (`crates/core/src/write.rs:622`). The frozen `gate-logs/C4-verify.log` corroborates an empty queue throughout that test's initial outage on the red leg. After the second outage, `cluster.lose(1, OBJECT, 1)` (`crates/server/tests/custodian_reconnects_a_peer.rs:589`) triggers scrub's enqueue, so the subsequent assertion requires both fragments to be rebuilt then; fragment 2 was not already rebuilt during the first outage.

Reviewed the supplied diff, brief, frozen gate evidence, and relevant target source. Tests were not rerun. This advisory does not alter the recorded gate results.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: D-server fragments, metadata/pending-orphan records, leases and fencing tokens; boundaries: operator configuration → custodian, custodian ↔ D servers, custodian ↔ metadata/coordination (L4/L5) (§14.1–§14.2).

No security findings. The diff restores recovery after startup outages without an identified weakening of the modelled defences.

- Retries retain the configured identity, bound each dial, and probe recovered peers before using them (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:883`). GC still requires the whole operator fleet and stops on fencing (`crates/server/src/custodian.rs:1033`, `crates/server/src/custodian.rs:1058`): §14.4 Denial of service; §14.5 Premature GC and Split-brain custodian.
- The added seeded regressions preserve pending evidence during partial-fleet recovery, protect reader grace and referenced fragments, and reject a stale custodian term (`crates/dst/tests/custodian.rs:11658`, `crates/dst/tests/custodian.rs:11703`, `crates/dst/tests/custodian.rs:11775`, `crates/dst/tests/custodian.rs:11851`). These cover the affected §14.6–§14.7 GC/fencing defences; the frozen CI log records both new campaigns passing.

Reading review only; no builds or tests run. This advisory does not override the separate T4 test-fidelity finding recorded in the frozen gates.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P1 | The T4 batched review gate is red \(gating\) on a single TEST-GAP finding at the second-outage assertion, and three independent reviewers refute that finding. | crates/server/tests/custodian\_reconnects\_a\_peer.rs:595 | T4 batched multi-pass rubric review \(gate\) / check-advisory-adversary / check-review T5 / check-advisory-code-review |
| IMPL | P2 | When an endpoint's name lookup hangs, Ctrl-C waits for the lookup to finish \(18.9 s measured, against 0.01 s on the base\), because dropping the runtime waits on the lookup thread that keeps running after the dial times out. | crates/server/src/custodian.rs:258 | check-advisory-adversary |
| HUMAN | P2 | The reviewer cannot confirm the T4 Contribution prior-art claim from the bundle's synthetic one-commit history; the builder did the check against the full history and found no earlier attempt. | brief.md:76 | check-review \(T4 Contribution NEEDS-HUMAN\) |
| HUMAN | P2 | A server that was down at startup and comes back hung \(accepts TCP, never answers\) now joins the fleet, and its serial health probe then slows every pass \(7 s apart against 1 s on the base, with three such servers\). | crates/server/src/custodian.rs:883 | deferred HUMAN finding \(earlier round\) / build-notes.md |

Notes: All of legs \(a\)–\(d\), the restore refusal and the existing regressions are green. C4-verify shows 4 of 6 tests red on the base. Diff coverage is 100% of instrumentable lines, xtask ci is green, and the reviewer and adversary both reproduced red→green. The only red gate is T4 batch review, on a finding three reviewers refute. Under the rubric, routing code will still send a red gating gate to rebuild, and auto\_iters is already 3. A rebuild can do no more than record the rejection in review-rejected.md and add the adversary's precondition assertion \(server i holds only fragment i before :582\); otherwise the human should record the rejection. I left out the §6 item 'multi-peer timeout promise has an unresolved scope' because it is stale: the brief's Plan-review revision already limits the bound to retry dials and added leg \(d\). The prior-art item is now HUMAN, not impl, because rebuilding cannot clear it. Build-notes report that the patch edits seven existing test files and reconstruction.rs comments that the brief does not name, so the ordering note 'shares no file with another bundle' may not hold. C5-mutants is still pending.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm affected-path prior art against merged history and closed/rejected PRs — the available history contains only a synthetic base and no PR records, so the brief's assertion cannot be independently established; this remains a human item (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:22`, `pdca-reviewer-562-evidence/source-audit.log:47`).
- [ ] Validation — fitness-to-purpose — Approve deployment fit of recovery at the configured address and the unchanged whole-fleet GC pause — executable evidence establishes behavior, but operational acceptance remains the maintainer's decision (`brief.md:49`, `crates/server/src/custodian.rs:1012`).
- [ ] **The one blocking T4 finding is false, so reject it on the record; do not send it to a rebuild.** `gate-logs/T4-batch-review.log` says of `crates/server/tests/custodian_reconnects_a_peer.rs:595` that "the first degraded pass already moves fragment 2 onto server 3", so `rebuilt(2)` would be true before the second outage. It is not. Nothing queues the object's chunk during the first outage: scrub visits only servers in the live fleet (`crates/custodian/src/scrub.rs:255`), and it finds every fragment there intact. The role's log shows `reconstruction_queue_depth=0` until the test loses fragment 1. I added an assertion just before `:582` that server `i` holds fragment `i` and no other server holds any. It passed 5 of 5 runs. Fragment 2 reached server 3 only after the second outage, so the leg does test repair around the reconnected server. If another round runs anyway, that assertion is worth adding, because it states the precondition the T4 pass misread.
- [ ] `crates/server/src/custodian.rs:258`, `crates/server/src/cli/custodian_role.rs:191`: **with a name lookup that hangs, Ctrl-C now takes as long as the lookup, not the connect timeout.** The new timeout in `dial` ends the wait, but the lookup keeps running on a runtime thread. When `cmd_custodian` returns, dropping the runtime waits for that thread. Every pass starts another lookup, so one is nearly always running.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- [ ] **The multi-peer timeout promise has an unresolved scope and no acceptance check.** `brief.md:45–46` requires several down servers not to delay a pass by the sum of their timeouts, but the scenarios at `brief.md:19–26` cover only one down server and no deliberately slow connections. On the target, initial dials are serial (`crates/server/src/custodian.rs:271–272`), and each pass also awaits health probes serially (`crates/server/src/custodian.rs:320–324`); the transport applies the same timeout to requests and connections (`crates/chunkstore-grpc/src/client.rs:319–328`). Parallel re-dials alone therefore would not satisfy a whole-pass guarantee when several previously reconnected peers stop responding. That would require changing the existing probe scheduling too, beyond merely retaining startup omissions, while `brief.md:25–26` promises existing mid-run handling. Revise the brief to specify whether the non-additive bound covers retry dials alone or also health probes, and add an acceptance case with multiple peers consuming their timeout budgets and an explicit aggregate bound. The current single-peer red→green scenario cannot distinguish serial retries from the promised behavior.
- [ ] `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T4 Contribution — Confirm affected-path prior art against merged history and closed/rejected PRs — the available history contains only a synthetic base and no PR records, so the brief's assertion cannot be independently established; this remains a human item (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:22`, `pdca-reviewer-562-evidence/source-audit.log:47`).; `crates/server/src/custodian.rs:258`, `crates/server/src/cli/custodian_role.rs:191`: **with a name lookup that hangs, Ctrl-C now takes as long as the lookup, not the connect timeout.** The new timeout in `dial` ends the wait, but the lookup keeps running on a runtime thread. When `cmd_custodian` returns, dropping the runtime waits for that thread. Every pass starts another lookup, so one is nearly always running.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
