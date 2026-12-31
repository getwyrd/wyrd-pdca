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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 249 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 16.50s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #562 fix restores startup-unreachable D servers without restarting the custodian, allowing GC to resume without false data-loss alarms; no implementation defect was found, while prior art and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery, outage classification, repeated outages and concurrent retry latency have falsifiable binary-level criteria, with all-down startup and restore behavior explicitly preserved (`brief.md:13`, `crates/server/tests/custodian_reconnects_a_peer.rs:455`). |
| C2 Reproduction (red pre-fix) | PASS | Independent pre-fix execution reproduced four behavioral failures, including the false data-loss alarm and permanently deferred GC; the tests compiled and ran (`pdca-reviewer-562-evidence/red.log:286`, `pdca-reviewer-562-evidence/red.log:667`). |
| C3 Change | PASS | Configured identities survive failed startup dials and mixed retry outcomes, so repair can distinguish inaccessible fragments from lost ones (`crates/server/src/custodian.rs:282`, `crates/server/src/custodian.rs:888`). |
| C4 Verification (red→green) | PASS | Restoring the patch changed four regression failures to six passes; 121 supporting tests and both seeded campaigns also passed independently, with broader gate verdicts supported by frozen logs (`pdca-reviewer-562-evidence/green.log:116`, `pdca-reviewer-562-evidence/green.log:149`, `pdca-reviewer-562-evidence/dst.log:259`). |
| C5 Causal adequacy | PASS | The forgotten-peer lifecycle is repaired at its cause, without a capability guard masking a load-time effect; failed retries remain eligible and partial fleets preserve reclamation evidence (`crates/server/src/custodian.rs:297`, `crates/server/src/custodian.rs:1033`, `crates/dst/tests/custodian.rs:11659`). |
| T1 Structure | PASS | Transport remains behind the existing connector seam, and independent guards found no forbidden dependency or shared mutable global (`crates/server/src/custodian.rs:250`, `pdca-reviewer-562-evidence/guards.log:21`, `pdca-reviewer-562-evidence/statics.log:3`). |
| T2 Shape | PASS | Changes stay within the fleet lifecycle and necessary callers, tests and living documentation; exactly one new test file is added and the deployed CLI/storage formats are unchanged (`patch.diff:1377`, `docs/design/architecture/06-runtime-view.md:47`). |
| T3 Runtime | PASS | Retry dials share one bounded timeout, including a stalled connector; both the mixed-result unit test and saturated-socket binary regression passed, while connected-peer probes retain their existing serial order (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:281`, `crates/server/tests/custodian_reconnects_a_peer.rs:651`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path disposition against merged history and closed/rejected work — the brief asserts prior art was checked, but the supplied one-commit snapshot and review logs cannot establish it (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:2`). |
| T5 Judgment | PASS | The previous implementation-level coverage gaps are addressed: fixture RPCs have enclosing deadlines, mixed retries retain every peer, and seeded recovery/fencing checks protect pending evidence, referenced fragments and grace windows (`crates/server/tests/custodian_reconnects_a_peer.rs:194`, `crates/server/src/custodian.rs:1134`, `crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept automatic recovery at the configured address with whole-fleet GC and all-down startup failure — these operator-visible policies remain deliberate limits on recovery despite the demonstrated red→green (`brief.md:47`, `docs/design/architecture/06-runtime-view.md:47`). |

The independent runs establish the requested recovery behavior and close the carried-forward test gaps.

- **Real binary, red→green:** stashed the tracked patch in the disposable target, retained the new binary-level test, and ran `cargo test --offline -p wyrd-server --test custodian_reconnects_a_peer`. Four tests failed behaviorally and two passed. After `git stash pop`, ran that suite together with `--test custodian_day_one --lib`: 6, 15 and 106 tests passed respectively. This includes all-down startup failure, topology rejection, restore refusal, staggered returns, a second outage and the retry-latency bound. Evidence: `pdca-reviewer-562-evidence/red.log:264`, `pdca-reviewer-562-evidence/green.log:61`, `pdca-reviewer-562-evidence/green.log:123`, `pdca-reviewer-562-evidence/green.log:141`.
- **Seeded correctness:** ran `cargo test --offline -p wyrd-dst --test custodian -- late_servers_return_one_by_one_and_gc_waits_for_the_last a_deposed_role_collects_nothing_from_a_fleet_its_dials_made_whole` with `RUSTFLAGS='--cfg madsim'`, `MADSIM_TEST_SEED=562` and `MADSIM_TEST_NUM=50`. Both campaigns passed. Assertions cover preserved pending evidence during incomplete fleets and repeat outages, eventual reclamation, referenced/grace-protected bytes, unreachable accounting and refusal of a stale custodian term (`pdca-reviewer-562-evidence/dst.log:256`, `crates/dst/tests/custodian.rs:11693`, `crates/dst/tests/custodian.rs:11702`, `crates/dst/tests/custodian.rs:11773`, `crates/dst/tests/custodian.rs:11807`).
- **Source and convention checks:** all eleven patched file contents match the patch's resulting Git object IDs; the target was restored exactly after the red leg, with no stale-target caveat. `git diff --check`, typos, docs lint, repository hygiene/dependency guards, the statics scanner and 5 valid/7 invalid conformance vectors passed. `ci-dry-run` executed its guards, not the cargo steps it merely prints (`pdca-reviewer-562-evidence/source-audit.log:5`, `pdca-reviewer-562-evidence/guards.log:14`, `pdca-reviewer-562-evidence/docs-lint.log:1`, `pdca-reviewer-562-evidence/conformance.log:1`).

The frozen gate evidence supports the following dispositions; it is distinguished from the independent runs above.

| Gate | Verdict | Evidence and limits |
|------|---------|---------------------|
| C4-ci | PASS | The captured output shows the actual prose, fmt, clippy, build, test, dependency, conformance and simulated-test checks ending successfully (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5957`, `gate-logs/C4-ci.log:6261`, `gate-logs/C4-ci.log:6731`). Full CI was not independently replayed: local fmt could not run because this toolchain lacks `cargo-fmt` (`pdca-reviewer-562-evidence/fmt.log:1`); the frozen fmt step is at `gate-logs/C4-ci.log:30`. This is a reviewer-host limitation, not a patch defect. |
| C4-verify | PASS | Frozen output records 6 green and 4 red tests, matching the independent reproduction (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:421`). |
| C4-diff-cov | PASS | Frozen instrumentation executed 76/76 scored changed production lines; 173 other changed lines were unscored. This does not establish complete behavioral coverage (`gate-logs/C4-diff-cov.log:684`, `gate-logs/C4-diff-cov.log:697`). |
| C5-mutants | N/A | Not scheduled in this round: the input row is pending for the settled round, not a completed green mutation run. No mutation-resistance result is claimed (`check-gates.json:69`). |
| T4-batch-review | PASS | Frozen output records three clean review passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). It contains no affected-path historical search evidence. |
| T4-contribution | N/A | Contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this deferred row. |
| host-tikv | PASS | Frozen output shows actual successful feature compilation for the TiKV crate and server selection arms; it does not claim a live TiKV service test (`gate-logs/host-tikv.log:114`, `gate-logs/host-tikv.log:213`). |

Prior-art confirmation remains the only evidence gap requiring a separate human decision. Every affected path was checked against the supplied history: it contains only the synthetic base commit, no remote refs, and no closed/rejected review records (`pdca-reviewer-562-evidence/source-audit.log:2`). The brief's assertion alone cannot establish the merged-history and closed-work disposition. No `INTEGRATION.md` was supplied in the target, so no additional project-specific human-only checklist could be derived from it (`pdca-reviewer-562-evidence/source-audit.log:38`).

The brief names no external dependency, and the acceptance environment was exercised with real gRPC sockets and redb, complemented by the required seeded simulation. For the standing rubric's non-gating follow-up, observe the next Tier-2 integration/kill-and-reconstruct run for this custodian recovery change; the patch introduces no disk-fault behavior requiring a new Tier-1 disk campaign (`AGENTS.md:81`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 562

I could not refute the code change. One statement the patch makes false is still in the
architecture doc.

## Findings

- NEEDS-HUMAN [impl] — `docs/design/architecture/06-runtime-view.md:130`: **the doc still gives the
  old behaviour as a reason, and now contradicts the paragraph this patch adds at `:47`.** Line 130
  says: "The role is not kept up on the empty fleet, because it never dials a server again after
  startup." Line 47 says: "Every pass dials the servers that were down at startup again." The patch
  corrected the same sentence in the code comment (`crates/server/src/cli/custodian_role.rs:394-395`:
  the loop would dial again, but a role up over an empty fleet hides the outage from its supervisor)
  and missed its copy in the doc. Fix: give line 130 that same reason. In the same paragraph, "A pass
  is bounded by what it may do …" also lacks the one connect timeout for the re-dials, which the patch
  did add to the matching doc comment (`crates/server/src/custodian.rs:797-800`). The three "NO
  FINDINGS" passes in `gate-logs/T4-batch-review.log` missed this.

- Minor, not worth a rebuild on its own; fold it in if the item above causes one.
  `crates/server/src/custodian.rs:1157`: the unit test awaits `redial_absent` with no bound of its
  own. I removed the `tokio::time::timeout` in `AbsentDServer::dial` (`:260`), which is the regression
  this test is there for. The test then hung instead of failing: it was killed at 100 s, exit 124. With
  the clock paused and no timer armed, nothing ever wakes it. A `tokio::time::timeout(10 * timeout, …)`
  around the call makes it a failure with a message. Both DST rows stay green with that regression,
  because the simulated peer ends its own silent dials. I have no result for it from the subprocess
  test: the hang came first.

- Nit: `crates/server/src/custodian.rs:232-234`: the `DServerConnector::connect` doc still says an
  `Err` "is a *startup-unreachable* peer". The run loop's re-dials now get that `Err` too.

## Attempted to refute, could not

- **The red→green evidence holds.** With `crates/server/src` put back to the base and the new test
  kept, 4 of 6 legs fail, as `C4-verify` says, and for the claimed reasons. (a), the one-by-one leg and
  (c) run out of passes waiting for the server to be taken back in. (b) fails on a real `DATA IS LOST`
  line from the base. (d) and the restore refusal are green on the base; the brief says so for (d). The
  legs run the built `wyrd` binary over real gRPC, not a copy of the logic.
- **Mutants by hand** (`C5-mutants` is still pending, so no gate covers this yet). Each was run against
  `wyrd-server --lib`, `custodian_day_one`, `custodian_reconnects_a_peer` and the two new DST rows:
  - `break` after the first server that connects (the survivor from round 1): now caught by the unit
    test, the one-by-one leg and both DST rows.
  - Dials one after the other: caught by the unit test, leg (d) and DST.
  - Absent servers left out of `unreachable` (`custodian.rs:888`): caught by leg (b) and DST.
  - GC gate on `configured.len()` instead of the operator's fleet size: caught by five legs and DST.
  - Re-dial after the server list for the pass is taken, so a returning server is in neither list for
    that pass: caught by leg (b) and DST.
- **A seed that breaks the new DST rows.** The gate sweeps 50 seeds. I ran 9,000 for each row (three
  ranges of 3,000): no failure.
- **Flaky timing in the subprocess test.** Three runs in a row, then four copies at once beside 40
  busy loops on 32 cores: all green, about 18.6 s each.
- **Several servers that accept a connection and never answer.** They count as connected, so their
  health probes add up one after the other. The brief puts that out of scope, and a server in that
  state at startup already behaves this way on the base, so I do not count it against the patch.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings: the diff is clean on both advisory lenses—introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the shared bounded dial and concurrent retry bookkeeping (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:281`), absent-peer accounting (`crates/server/src/custodian.rs:883`), staggered recovery regression (`crates/server/tests/custodian_reconnects_a_peer.rs:490`), and seeded recovery/fencing coverage (`crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`). All locations were verified against `$PDCA_TARGET`.

Validation evidence was read from the frozen gate logs, not rerun: CI includes the new madsim tests; all six subprocess tests pass with the patch, and four fail with production changes reverted. No target files were modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: D-server fragments, placement/pending metadata, coordination leases and fencing tokens; boundaries: operator configuration → custodian (L4), custodian ↔ D servers, custodian ↔ metadata/coordination (L4/L5).

No findings. The diff restores fleet recovery without an identified weakening of a defence or adverse security effect.

- Reconnects retain the operator-supplied identity, endpoint and failure domain, reuse the existing connector, bound each dial, and retain failed peers for subsequent passes (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:281`). Reconnected peers undergo the existing health probe; still-absent peers count as unreachable (`crates/server/src/custodian.rs:883`). No new trust boundary or transport fallback is introduced (§14.2 D servers/Custodian; §14.4 Denial of service).
- GC still requires the whole operator-configured fleet, preserves the existing grace window and expired-pending policy, and stops on a fencing error (`crates/server/src/custodian.rs:1033`, `crates/server/src/custodian.rs:1058`). The restore one-shot still refuses a partial fleet (`crates/server/src/cli/custodian_role.rs:462`). These preserve §14.5 Premature GC and Split-brain custodian mitigations.
- Seeded tests exercise staggered recovery and a subsequent outage, assert pending evidence survives a partial fleet, retain within-grace and referenced fragments, and reject reclamation under a stale term (`crates/dst/tests/custodian.rs:11653`, `crates/dst/tests/custodian.rs:11703`, `crates/dst/tests/custodian.rs:11773`, `crates/dst/tests/custodian.rs:11851`; §14.6–§14.7 Premature GC/Split-brain custodian). Existing abuse-case assertions are not weakened. No additional missing abuse-case test or threat-model wording update was identified.

Read-only review of the supplied diff, brief, gate evidence and target source. Frozen `gate-logs/C4-ci.log` records both new DST cases passing; `gate-logs/C4-verify.log` records all six subprocess tests passing, with four failing before the fix. No build or tests were run for this review. No dependency, feature, build-script or CI-action changes appear in the diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 2 IMPL P0-P2 finding\(s\); 2 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | The architecture doc still says the role is not kept up on an empty fleet 'because it never dials a server again after startup'. This contradicts the paragraph the patch adds at :47, and the bounded-pass paragraph omits the one connect timeout for re-dials. | docs/design/architecture/06-runtime-view.md:130 | check-advisory-adversary |
| IMPL | P2 | The redial\_absent unit test awaits with no bound of its own, so removing the dial timeout makes it hang under the paused clock instead of failing. | crates/server/src/custodian.rs:1157 | check-advisory-adversary |
| IMPL | P3 | The DServerConnector::connect doc still says an Err is a startup-unreachable peer, though run-loop re-dials now get that Err too. | crates/server/src/custodian.rs:232-234 | check-advisory-adversary |
| IMPL | P3 | The ReconstructionContext::unreachable doc still says the set comes from the probe alone, but it now also includes absent configured servers. | crates/custodian/src/reconstruction.rs:108-120 | build-notes \(for sign-off\) |
| IMPL | P3 | A queued EcScheme::None chunk is always reported as lost, even when its server is only unreachable. This is pre-existing behaviour and the patch does not change it. | crates/custodian/src/reconstruction.rs | build-notes \(for sign-off\) |
| HUMAN | P3 | Prior-art disposition for the affected paths against closed or rejected PRs is unconfirmed; the builder's GitHub search hit a rate limit and the snapshot has no remote history. | brief.md:76 | check-review \(T4 Contribution NEEDS-HUMAN\) |
| HUMAN | P3 | The patch edits six existing test files across crates, which the brief's 'shares no file with another bundle' ordering note may not have counted. | — | build-notes \(for sign-off\) |

Proposed follow-up issues (IMPL P3):

* Update DServerConnector::connect doc: Err also returned by run-loop re-dials
* Update ReconstructionContext::unreachable doc to include absent configured D servers
* Report unreachable \(not lost\) for EcScheme::None chunks whose server is only down

Notes: All gating gates pass. The real-binary red→green was reproduced independently: 4 of 6 legs fail on the base and all pass with the fix, and leg \(d\) guards the non-additive retry bound. C5-mutants is pending for the settled round; the adversary's hand mutants were all caught. The §6 HUMAN row on the multi-peer timeout scope was resolved by the brief's plan-review revision \(the bound covers retry dials only; leg \(d\) tests three saturated peers\), so it is not relisted, and the human can tick it. The brief invites the human to file an issue for concurrent health probes if that matters. Build notes disclose that the first repair pass can start up to one connect timeout later when a peer never answers, as the brief asked them to.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path disposition against merged history and closed/rejected work — the brief asserts prior art was checked, but the supplied one-commit snapshot and review logs cannot establish it (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:2`).
- [ ] Validation — fitness-to-purpose — Accept automatic recovery at the configured address with whole-fleet GC and all-down startup failure — these operator-visible policies remain deliberate limits on recovery despite the demonstrated red→green (`brief.md:47`, `docs/design/architecture/06-runtime-view.md:47`).
- [ ] `docs/design/architecture/06-runtime-view.md:130`: **the doc still gives the old behaviour as a reason, and now contradicts the paragraph this patch adds at `:47`.** Line 130 says: "The role is not kept up on the empty fleet, because it never dials a server again after startup." Line 47 says: "Every pass dials the servers that were down at startup again." The patch corrected the same sentence in the code comment (`crates/server/src/cli/custodian_role.rs:394-395`: the loop would dial again, but a role up over an empty fleet hides the outage from its supervisor) and missed its copy in the doc. Fix: give line 130 that same reason. In the same paragraph, "A pass is bounded by what it may do …" also lacks the one connect timeout for the re-dials, which the patch did add to the matching doc comment (`crates/server/src/custodian.rs:797-800`). The three "NO FINDINGS" passes in `gate-logs/T4-batch-review.log` missed this.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The multi-peer timeout promise has an unresolved scope and no acceptance check.** `brief.md:45–46` requires several down servers not to delay a pass by the sum of their timeouts, but the scenarios at `brief.md:19–26` cover only one down server and no deliberately slow connections. On the target, initial dials are serial (`crates/server/src/custodian.rs:271–272`), and each pass also awaits health probes serially (`crates/server/src/custodian.rs:320–324`); the transport applies the same timeout to requests and connections (`crates/chunkstore-grpc/src/client.rs:319–328`). Parallel re-dials alone therefore would not satisfy a whole-pass guarantee when several previously reconnected peers stop responding. That would require changing the existing probe scheduling too, beyond merely retaining startup omissions, while `brief.md:25–26` promises existing mid-run handling. Revise the brief to specify whether the non-additive bound covers retry dials alone or also health probes, and add an acceptance case with multiple peers consuming their timeout budgets and an explicit aggregate bound. The current single-peer red→green scenario cannot distinguish serial retries from the promised behavior.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path disposition against merged history and closed/rejected work — the brief asserts prior art was checked, but the supplied one-commit snapshot and review logs cannot establish it (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:2`).; `docs/design/architecture/06-runtime-view.md:130`: **the doc still gives the old behaviour as a reason, and now contradicts the paragraph this patch adds at `:47`.** Line 130 says: "The role is not kept up on the empty fleet, because it never dials a server again after startup." Line 47 says: "Every pass dials the servers that were down at startup again." The patch corrected the same sentence in the code comment (`crates/server/src/cli/custodian_role.rs:394-395`: the loop would dial again, but a role up over an empty fleet hides the outage from its supervisor) and missed its copy in the doc. Fix: give line 130 that same reason. In the same paragraph, "A pass is bounded by what it may do …" also lacks the one connect timeout for the re-dials, which the patch did add to the matching doc comment (`crates/server/src/custodian.rs:797-800`). The three "NO FINDINGS" passes in `gate-logs/T4-batch-review.log` missed this.. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
