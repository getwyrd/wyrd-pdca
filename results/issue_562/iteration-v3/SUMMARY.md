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
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 20.50s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #562 — restore bounded, automatic custodian recovery for D servers down at startup, without premature GC or false data-loss alarms; no new implementation defect found.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery, outage classification, repeat outages, and concurrent retry timing have falsifiable acceptance criteria; startup failure and restore safety remain explicit scope boundaries (`brief.md:15`, `brief.md:49`). |
| C2 Reproduction (red pre-fix) | PASS | The independently stashed base fails four recovery/alarm regressions, including an observed false data-loss alarm; the same regression file compiles against the base (`pdca-reviewer-562-evidence/red.log:20`, `pdca-reviewer-562-evidence/red.log:413`). |
| C3 Change | PASS | The patch stays within configured-peer recovery and preserves the whole-fleet GC and partial-restore refusal policies (`crates/server/src/custodian.rs:883`, `crates/server/src/custodian.rs:1033`, `crates/server/src/cli/custodian_role.rs:462`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 6/6 regression, 106/106 library, and 15/15 day-one passes; frozen full-CI evidence also records success (`pdca-reviewer-562-evidence/green-restored.log:118`, `pdca-reviewer-562-evidence/green-restored.log:151`, `gate-logs/C4-ci.log:6737`). |
| C5 Causal adequacy | PASS | Recovery no longer depends on restarting the process: mixed successful/failed dials retain every peer, and seeded recovery/fencing tests exercise safe GC resumption; no capability guard masks a load-time cause (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:888`, `crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`). |
| T1 Structure | PASS | Fleet membership remains owned by the server orchestration layer through the existing connector seam, with no new backend coupling or shared mutable global (`crates/server/src/custodian.rs:246`, `crates/server/src/custodian.rs:422`, `pdca-reviewer-562-evidence/statics.log:4`). |
| T2 Shape | PASS | The changed API has matching callers and living documentation; the earlier empty-fleet rationale and retry-budget contradiction is corrected, and format/docs checks pass (`docs/design/architecture/06-runtime-view.md:47`, `docs/design/architecture/06-runtime-view.md:130`, `pdca-reviewer-562-evidence/docs-render.log:4`). |
| T3 Runtime | PASS | Several absent peers consume one retry timeout rather than additive timeouts; real loopback timing and the mixed-result timeout test pass, while connected-peer probes retain their scoped sequential behavior (`crates/server/tests/custodian_reconnects_a_peer.rs:651`, `crates/server/src/custodian.rs:1138`, `pdca-reviewer-562-evidence/green-restored.log:149`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the affected-path history contains only the synthetic base, so the brief's prior-art assertion cannot be independently established from this bundle (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:10`, `pdca-reviewer-562-evidence/source-audit.log:49`). |
| T5 Judgment | PASS | The earlier implementation gaps are addressed: fixture network operations are bounded, staggered returns preserve the remaining absent peers, and seeded tests protect pending evidence, referenced/within-grace fragments, and fencing (`crates/server/tests/custodian_reconnects_a_peer.rs:194`, `crates/server/tests/custodian_reconnects_a_peer.rs:490`, `crates/dst/tests/custodian.rs:11653`, `crates/dst/tests/custodian.rs:11847`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the recovery contract for deployment — functional evidence meets the brief, but operator acceptance of the retained whole-fleet GC pause and retry-only latency bound remains a human decision (`brief.md:49`, `crates/server/src/custodian.rs:700`, `docs/design/architecture/06-runtime-view.md:47`). |

Source citations resolve against `$PDCA_TARGET`, the supplied disposable `target/` checkout. It matches the patch: reverse-apply checking succeeded, and the tracked diff was restored byte-for-byte after the red leg (`pdca-reviewer-562-evidence/source-audit.log:8`, `pdca-reviewer-562-evidence/red-green-state.log:29`). No stale-target or host-toolchain failure was observed in the functional reruns.

- **The failure and recovery are independently demonstrated.** `cargo test --offline -p wyrd-server --test custodian_reconnects_a_peer` ran with tracked changes stashed and the new test retained: four tests failed, two passed. The false alarm appears explicitly in `pdca-reviewer-562-evidence/red.log:32`; the other failures retain deferred GC after peers return. After stash restoration, all six pass through the real binary, redb, and loopback gRPC servers. The day-one suite also confirms all-down startup failure and topology rejection (`pdca-reviewer-562-evidence/green-restored.log:125`). The sole added file under a tests directory is `crates/server/tests/custodian_reconnects_a_peer.rs`.
- **The safety and scheduling evidence covers the previous gaps.** Both new DST campaigns passed independently with `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`: staggered return/repeated outage and stale-term refusal (`pdca-reviewer-562-evidence/dst-reentry.log:257`, `pdca-reviewer-562-evidence/dst-fencing.log:6`). The production retry timeout, identity retention, and remaining absent IDs are asserted together (`crates/server/src/custodian.rs:1158`). A supplemental diff-scoped `cargo mutants` run over the server library, day-one suite, and new regression suite passed its baseline and caught all six viable mutants; four others cannot type-check, with no survivors or timeouts (`pdca-reviewer-562-evidence/mutants-checked.log:4`). The initial mutation invocation's warning-induced build rejections were discarded; the reported run uses `--cap-lints true` and preserves Git metadata.
- **Gate evidence is distinguished from independent reruns.** Format, spelling, docs lint/render, repository hygiene guards, statics, and conformance were rerun successfully. The hygiene dry run executes its guards but only prints its Cargo commands; those printed commands are not counted as executed (`pdca-reviewer-562-evidence/guards.log:12`). The instance-root wrappers are outside the supplied target, so the remaining gate judgments below use their frozen captured output. The required functional evidence uses real compilation and sockets; the brief lists no unmet external dependency (`brief.md:64`).

Frozen-gate dispositions:

- **C4-ci — PASS:** captured fmt/clippy/build/tests, dependency scans, conformance, and DST finish successfully (`gate-logs/C4-ci.log:5981`, `gate-logs/C4-ci.log:6004`, `gate-logs/C4-ci.log:6737`). This is frozen full-CI evidence, not a claim that the reviewer reran the entire CI command.
- **C4-verify — PASS:** the log's six green and four red tests agree with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:421`).
- **C4-diff-cov — PASS:** 76/76 instrumentable changed lines executed; 185 other changed lines are unscored. This does not establish semantic completeness or every feature combination (`gate-logs/C4-diff-cov.log:1532`, `gate-logs/C4-diff-cov.log:1545`).
- **C5-mutants:** the frozen row is pending for the settled round, not a recorded green (`check-gates.json:70`). The supplemental independent mutation result above supplies current advisory evidence.
- **T4-batch-review — PASS:** three captured clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). This does not prove the missing affected-path historical check.
- **T4-contribution — N/A:** publication artifacts are absent by design; the substantive contribution audit must rerun at publish (`gate-logs/T4-contribution.log:10`). No human clearance is requested for this deferral.
- **host-tikv — PASS:** the captured command actually checks the TiKV crate and server feature selection and finishes successfully (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). It is compile evidence, not a live-service claim.

The two human decisions are the T4 historical disposition and deployment fitness above. No `INTEGRATION.md` is present in the supplied target (`pdca-reviewer-562-evidence/source-audit.log:48`). Per the standing follow-up protocol, observe the next Tier-2 network kill/reconstruct campaign for this custodian change; no new disk-fault path calls for a dedicated Tier-1 campaign (`AGENTS.md:75`, `AGENTS.md:79`, `AGENTS.md:81`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 562

**Verdict: not refuted.** I found no input that breaks the fix, and the red→green proof holds. One measured side effect needs a human scope decision; nothing needs to go back to the builder.

## For the human

- NEEDS-HUMAN [human] — `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).

## What I tried, and could not break

- **The red leg is red for the right reasons** (`gate-logs/C4-verify.log:28`, `:78`, `:174`, `:297`). On the base, (b) fails on a real `DATA IS LOST` line, and the other three fail because the late server is never taken back in. None is a compile or setup failure. The two legs that pass on the base are (d), as the brief predicts, and the restore refusal, which is existing behaviour.
- **The green leg is stable.** `crates/server/tests/custodian_reconnects_a_peer.rs` drives the built `wyrd` binary over real gRPC servers. It passed 6/6 in three runs in a row and in six copies run at once.
- **The seeded coverage asked for in round 1 is real** (`crates/dst/tests/custodian.rs:11262`). It drives `connect_fleet` and `run_reconstruction_until` themselves, not a copy. CI ran both legs under `--cfg madsim` (`gate-logs/C4-ci.log:6612`, `:6627`). I ran each over 3,000 seeds with no failure.
- **The tests catch a broken fix.** I made five hand mutations in a scratch copy, and every one was caught:
  - `break` after the first server that connects (the round-1 gap, `crates/server/src/custodian.rs:277`): caught by the unit test, the one-by-one leg and both seeded legs.
  - Absent servers left out of `unreachable` (`:888`): caught by leg (b) and a seeded leg.
  - GC gated on the dialed servers instead of the operator's count (`:1033`): caught by five subprocess legs and a seeded leg.
  - Dials run one after the other: caught by the unit test, leg (d) and a seeded leg.
  - No outer timeout on a dial (`:260`): caught by the unit test only (`:1138`).
- **The reason given for the outer timeout is correct** (`crates/server/src/custodian.rs:260`). In tonic 0.14.11, `Endpoint::connect` passes the connect timeout to the HTTP connector only, so a stalled name lookup would outlast it. I did not reproduce a stalled lookup.
- **False data-loss alarm on an unreplicated chunk.** `EcScheme::None` is always assessed as lost (`crates/custodian/src/reconstruction.rs:1000`), whatever `unreachable` says. But scrub and the read path queue such a chunk only for a missing, corrupt or unreadable fragment, never because its server is down, so I found no way for this outage to raise the alarm.
- **The round-2 doc finding is fixed.** `docs/design/architecture/06-runtime-view.md:130` now gives the same reason as `crates/server/src/cli/custodian_role.rs:394`, and includes the re-dial timeout.

## Minor, no action needed

- `crates/server/tests/custodian_gc.rs:529-531` still calls its setup "the exact input path `cmd_custodian` produces". It passes an empty `absent` list with an operator count above `configured.len()`, which the deployed role no longer does. The assertion is still valid, because it tests the operator-count gate alone.

## Not checked

- The `C5-mutants` sweep is still pending. The five mutations above are not a substitute for it.
- No gate compiled the FoundationDB arm the patch edits (`crates/server/src/cli/custodian_role.rs:1168`): `C4-ci` builds default features and `host-tikv` builds `tikv,etcd`. By reading, it is the same call as the redb and TiKV arms. The TiKV arm is compiled but was not run.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness findings. Retry deadlines, retention of unsuccessful dials, and accounting for absent peers preserve the configured fleet (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:883`). The mixed-result unit test, staggered recovery test, and seeded recovery/fencing cases exercise those paths (`crates/server/src/custodian.rs:1134`, `crates/server/tests/custodian_reconnects_a_peer.rs:490`, `crates/dst/tests/custodian.rs:11716`, `crates/dst/tests/custodian.rs:11807`).
- No actionable reuse, simplification, or efficiency findings. Startup and retry dials share `AbsentDServer::dial`, retries run concurrently, and connected peers reuse the existing health-probe path (`crates/server/src/custodian.rs:258`, `crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:350`, `crates/server/src/custodian.rs:884`).

Validation used the frozen gate evidence; no tests were rerun. It records six subprocess tests passing, four failing without the fix, and both new DST cases passing under madsim.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, metadata/pending evidence, leases and fencing state; boundaries: operator fleet configuration → custodian, D servers ↔ custodian (L4), custodian ↔ metadata/coordination (L4/L5).

- **No security findings in this diff.** Retries retain each configured identity, bound each dial, and preserve failed peers for subsequent passes (`crates/server/src/custodian.rs:258`, `:281`). Recovered peers undergo the existing health probe; absent peers remain explicitly unreachable (`crates/server/src/custodian.rs:883`). GC still requires the whole operator fleet and uses the existing grace, expiry policy and fenced reconciliation (`crates/server/src/custodian.rs:1033`; `crates/custodian/src/reconciliation.rs:161`). No defence is weakened under §14.2, §14.4 Denial of service, or §14.5 Premature GC / Clock skew / Split-brain custodian.
- **No missing abuse-case test identified for the changed path.** Seeded tests exercise staggered recovery and another outage, preserve pending evidence, retain referenced and within-grace fragments, and reject a stale custodian term (`crates/dst/tests/custodian.rs:11653`, `:11773`, `:11807`). The subprocess tests also preserve the partial-fleet restore refusal (`crates/server/tests/custodian_reconnects_a_peer.rs:690`). These cover the relevant §14.6–§14.7 obligations; no threat-model update is required by this diff.

Read-only review; no builds or tests run. Frozen `C4-ci` evidence records both new DST campaigns and all six subprocess tests passing; `C4-verify` records four subprocess tests failing without the fix. No dependency, feature, build-script or CI-action changes. The existing Tier-2 kill/reconstruct campaign is the relevant follow-up observation; this patch adds no disk-fault surface requiring a new Tier-1 scenario.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** stop-for-human — 1 HUMAN finding\(s\).  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| HUMAN | P3 | The reviewer cannot confirm the brief's prior-art disposition from this bundle, because the affected-path history holds only the synthetic base. | brief.md:76 | check-review T4 Contribution \(NEEDS-HUMAN\) |

Notes: x

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the affected-path history contains only the synthetic base, so the brief's prior-art assertion cannot be independently established from this bundle (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:10`, `pdca-reviewer-562-evidence/source-audit.log:49`).
- [ ] Validation — fitness-to-purpose — Accept the recovery contract for deployment — functional evidence meets the brief, but operator acceptance of the retained whole-fleet GC pause and retry-only latency bound remains a human decision (`brief.md:49`, `crates/server/src/custodian.rs:700`, `docs/design/architecture/06-runtime-view.md:47`).
- [ ] `crates/server/src/custodian.rs:883` with `:401`: **a server that was down at startup and comes back hung now slows every pass, which the base did not do.** Such a server accepts TCP but never answers. The dial succeeds, so the server moves into `configured`, and from then on its health probe runs out the whole connect timeout in every pass, one server after another. I ran the real binary with one live server and three down at startup that later hung this way (`--interval-secs 1 --connect-timeout-secs 2`). "gc pass deferred" lines came 7 s apart on the patched build and stayed 1 s apart on the base. GC stayed paused in both, so nothing unsafe happens. The brief puts the serial probes out of scope, and a server that hangs mid-run already behaves this way. But the brief also asks for `build-notes.md` to say so if the change makes them worse, and it does in this case; I cannot see that file. Decision: accept this as is, or file an issue for running the probes side by side (the brief says none exists).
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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the affected-path history contains only the synthetic base, so the brief's prior-art assertion cannot be independently established from this bundle (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:10`, `pdca-reviewer-562-evidence/source-audit.log:49`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
