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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (5 test(s) ran, 3 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 76 of 76 instrumentable changed lines executed (floor 80%); 76 of 224 changed lines were instrume
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.98s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #562: restore automatic recovery of D servers absent at custodian startup while preserving GC safety and outage classification; independent red→green tests confirm the behavior, but two builder-fixable test gaps remain.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery, outage classification, repeat outages, and concurrent retry timing have observable acceptance criteria; the timing bound explicitly excludes existing serial health probes (`brief.md:15`, `brief.md:49`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the new binary-driven test retained, three assertions failed: false data loss and two recovery timeouts; the other two tests passed (`pdca-reviewer-562-evidence/red.log:268`, `pdca-reviewer-562-evidence/red.log:573`). |
| C3 Change | PASS | The change stays within configured-peer recovery and required call-site updates, retains whole-fleet GC, and updates the living runtime description (`crates/server/src/custodian.rs:883`, `crates/server/src/custodian.rs:1033`, `docs/design/architecture/06-runtime-view.md:47`). |
| C4 Verification (red→green) | PASS | Restoring the identical patch changes the regression result from three failures to five passes over the real binary and loopback servers; frozen CI and coverage pass; the local full-CI snapshot caveat is documented below (`pdca-reviewer-562-evidence/green.log:16`, `gate-logs/C4-ci.log:6726`, `gate-logs/C4-diff-cov.log:88`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Supply the required seeded Tier-0 recovery coverage — the concurrent fleet-reentry path can resume GC, but its added tests do not exercise seeded scheduling (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:1127`, `AGENTS.md:203`). |
| T1 Structure | PASS | Fleet state and transport injection remain in the server composition layer, with narrow existing store traits and no new dependency or shared mutable global (`crates/server/src/custodian.rs:246`, `crates/server/src/custodian.rs:422`). |
| T2 Shape | PASS | The public seam's callers and living architecture are updated, and independent formatting, docs, and crate-root checks pass (`crates/server/src/cli/custodian_role.rs:1121`, `pdca-reviewer-562-evidence/ci.log:7`, `pdca-reviewer-562-evidence/ci.log:18`). |
| T3 Runtime | PASS | Retry futures have enclosing deadlines and run together; the real saturated-listener timing regression passes while GC retains its whole-fleet requirement (`crates/server/src/custodian.rs:260`, `crates/server/src/custodian.rs:281`, `pdca-reviewer-562-evidence/green.log:14`). |
| T4 Contribution | NEEDS-HUMAN | Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the brief asserts it, but the supplied single-commit snapshot has no remote or historical review records (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:17`). |
| T5 Judgment | NEEDS-HUMAN [impl] | Bound the fixture's network operations — stalled setup or mutation RPCs can hang outside every polling deadline, violating the standing bounded-await rule (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `crates/server/tests/custodian_reconnects_a_peer.rs:235`, `crates/server/tests/custodian_reconnects_a_peer.rs:253`, `AGENTS.md:196`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the operational behavior and retry-latency tradeoff — startup-missing peers recover automatically, whole-fleet GC stays conservative, and existing serial health probes remain outside the retry bound (`brief.md:39`, `brief.md:49`, `docs/design/architecture/06-runtime-view.md:47`). |

Repository citations resolve under `$PDCA_TARGET` (`target/` in this bundle); brief, gate, and reviewer-evidence citations resolve in the bundle directory. The supplied patch reverse-checks successfully against the target, and the stash/pop rerun restored its tracked diff and new test byte-for-byte (`pdca-reviewer-562-evidence/source-audit.log:14`).

The six batch entries represent two distinct implementation concerns, each repeated across three passes (`gate-logs/T4-batch-review.log:13`). Neither has a recorded tracked-issue deferral in the supplied evidence.

1. **Seeded coverage is required for the new concurrent recovery path.** The added paused-Tokio test checks three permanently pending dials and retention of their identities; it never reconnects a peer or drives GC. The subprocess tests exercise real recovery, but cannot supply seeded Tier-0 scheduling. Searching the target's DST suite finds no call to `connect_fleet`, `redial_absent`, or `run_reconstruction_until` (`pdca-reviewer-562-evidence/source-audit.log:28`); its existing custodian campaign operates at `reconcile_step` (`crates/dst/tests/custodian.rs:8`). Add coverage in an existing DST test module for mixed retry outcomes, partial/complete fleet re-entry, subsequent failure, and GC preservation/resumption, retaining the brief's single-new-test-file constraint. This finding concerns required test adequacy; the observed recovery behavior passed.

2. **The fixture's network calls need deadlines.** `put`, `lose`, and `write_object` await clients/RPCs inside `Runtime::block_on` without an enclosing timeout. `GrpcChunkStore::connect` supplies no request deadline (`crates/chunkstore-grpc/src/client.rs:210`, `crates/chunkstore-grpc/src/client.rs:222`), and `connect_fanout` uses that constructor (`crates/server/src/cli/store.rs:151`). `BOUND` is checked in later polling loops, so it cannot interrupt these awaits (`crates/server/tests/custodian_reconnects_a_peer.rs:382`). Bound the fixture futures, including connection and mutation, and retain the five passing behavioral legs.

The production change addresses the cause: it retains endpoints lost by startup fleet construction, retries them, and carries still-absent identities into reconstruction's unreachable set (`crates/server/src/custodian.rs:358`, `crates/server/src/custodian.rs:883`). It does not introduce an optional-capability probe around an eager load-time side effect; the C5 symptom-guard trigger does not apply. The remaining C5 concern is the mandatory concurrency evidence.

Gate adjudication:

- **C4-verify — PASS, independently reproduced.** The red leg compiled and ran all five tests: three behavioral failures, two passes, exit 101. The restored leg passed all five in 18.60 seconds, exit 0. This agrees with `gate-logs/C4-verify.log:323` and `gate-logs/C4-verify.log:326`.
- **C4-ci — PASS in the frozen evidence.** The captured run includes fmt, Clippy, build, workspace tests, dependency checks, conformance, statics, and DST, ending with all checks passed (`gate-logs/C4-ci.log:6726`). The independent `cargo xtask ci` run exited 1 solely on the advisory-index test and dependency-pin preparation: this synthetic target has no `.github/advisory-db` gitlink in either its base or index, and the patch changes neither `.github` nor `xtask` (`pdca-reviewer-562-evidence/ci.log:5233`, `pdca-reviewer-562-evidence/ci.log:5979`, `pdca-reviewer-562-evidence/source-audit.log:34`). Formatting, docs, Clippy, build, conformance, statics, dependency-usage checks, and DST completed successfully; subsequent workspace tests after the failing advisory-index target were not reached. This is a target-state caveat, not a C4 patch defect. The frozen suite also contains two resolve-related DST cases absent from this snapshot (76 custodian cases passed there versus 74 here), so the frozen full-suite pass is attributed to its captured tree, not asserted as an exact local reproduction (`gate-logs/C4-ci.log:6630`, `pdca-reviewer-562-evidence/ci.log:5885`, `pdca-reviewer-562-evidence/source-audit.log:43`). All ten files this patch changes match their patch postimage hashes.
- **C4-diff-cov — PASS from the frozen log.** It records 76/76 instrumentable changed lines executed by five passing tests; 148 further changed lines are unscored. This is not a claim of complete feature or schedule coverage (`gate-logs/C4-diff-cov.log:74`, `gate-logs/C4-diff-cov.log:88`). The wrapper is instance-scoped; no missing-wrapper finding is raised.
- **T4-batch-review — FAIL, independently grounded.** Its two distinct rubric findings are recorded above as C5/T5 implementation work. The log shows zero recorded rejections (`gate-logs/T4-batch-review.log:13`); the overall gate bundle remains failed.
- **T4-contribution — N/A at Check.** Contribution artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is no human blocker.
- **host-tikv — PASS from the frozen log.** Both the TiKV crate and server feature-selection checks actually compile, with successful completions at `gate-logs/host-tikv.log:114` and `gate-logs/host-tikv.log:213`; no live TiKV service result is claimed.
- **C5-mutants — N/A for this round.** The row is pending and scheduled for the settled round; there is no completed mutation result to affirm (`check-gates.json:69`).

The prior-art investigation was run against every affected path and returned only the synthetic base commit; `git remote -v` returned no entries (`pdca-reviewer-562-evidence/source-audit.log:21`, `pdca-reviewer-562-evidence/source-audit.log:24`). The brief's prior-art claim remains unconfirmed, rather than disproved. No `INTEGRATION.md` was present in the supplied target (`pdca-reviewer-562-evidence/source-audit.log:31`); the provided standing rubric was applied.

The requested behavior was exercised directly, so no additional manual reproduction is needed to establish those test outcomes. Human fitness sign-off still owns the operational decision in the matrix. A Tier-2 kill/reconstruct observation is appropriate deployment follow-up; this patch adds no disk-fault mechanism requiring a separate Tier-1 campaign.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 562 / custodian-reconnects-peer-down-at-boot

**Result:** I could not break the fix. I did break its test suite: one mutant that brings #562 back
passes every test that covers the changed code. I ran everything below in a scratch copy of the
target, except where a bullet says otherwise.

## Needs action

- NEEDS-HUMAN [impl] — **No test covers a pass in which one absent server connects and another does
  not, so forgetting a server again would go unnoticed.** `redial_absent` empties the list first
  (`std::mem::take(absent)`, `crates/server/src/custodian.rs:282`) and relies on the `Err` arm to put
  each unreached server back (`:297`). I added a `break` after `configured.push(connected)` (`:289`),
  so the first server to connect drops every absent server after it. Result: `wyrd-server --lib`
  106/106, `custodian_day_one` 15/15 and `custodian_reconnects_a_peer` 5/5, all green. Concrete case:
  four servers configured, 2 and 3 down at startup, 2 returns, then 3 returns. The mutant never dials 3
  again and GC stays paused for good, which is the original defect. The tests miss it because legs (a),
  (b) and (c) have one absent server each, and in leg (d) and the unit test (`:1128`) every dial fails.
  The 100% in `C4-diff-cov` does not show this: both arms run, but never in the same pass. The shipped
  code is correct here. A leg I wrote for this case (two down, returning one after the other, with
  "3 of 4" passes in between) passes on the fix and fails on the mutant. Add that leg, or a unit test
  of `redial_absent` with mixed results that checks both lists.

## The failing T4 gate

- **Both T4 findings are fair, and the builder can fix both.** They already block through
  `T4-batch-review`, so I do not raise them again as separate items.
  - Seeded DST coverage (`crates/server/src/custodian.rs:277`): the rubric asks for it on a new
    concurrent path, and it looks feasible. `wyrd-dst` already depends on `wyrd-server`, which links
    `madsim-tokio` as `tokio` under madsim (`crates/server/Cargo.toml:119-120`), and `connect_fleet`,
    `DServerConnector` and `run_reconstruction_until` are public. I did not build such a test. The brief
    allows only one new file under `tests/`, so it would go into `crates/dst/tests/custodian.rs`. A
    seeded mix of which servers return, and when, would also close the gap above.
  - Unbounded awaits (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `:235`, `:253`): these
    helpers dial and call without a deadline, outside `BOUND` (`:66`).

## Attempted, could not refute

- **Red to green is real.** With only `crates/server/src` reverted, 3 of 5 legs fail, each for the
  stated reason: (b) at `crates/server/tests/custodian_reconnects_a_peer.rs:489` on a real
  `DATA IS LOST` line, (a) and (c) at `:395` because the server is never taken back in. With the fix, 5
  of 5 pass. The legs drive the built `wyrd` binary over real gRPC, not a copy of the logic. Leg (d) and
  the restore leg are green on the base; the brief says so for (d).
- **The other guards work.** Dialing one server after the other fails leg (d) and the unit test. Leaving
  absent servers out of `unreachable` (`crates/server/src/custodian.rs:887`) fails leg (b). Loosening
  the outer timeout in `dial` fails the unit test.
- **Flakiness.** Three rounds of six copies of the new test in parallel: 18 of 18 runs green.

## For information, no action asked

- **The change does make the serial health probes cost more, as the brief foresaw.** Three servers down
  at startup came back accepting connections but never answering. Passes went from 1 s to 7 s apart
  (interval 1 s, timeout 2 s) and stayed there: each counts as connected, then uses up its own probe
  timeout in turn (`crates/server/src/custodian.rs:401`). At the default 10 s timeout that would be
  about 30 s per pass. The base never dials them again, so by reading it stays at 1 s; I did not run the
  base for this. The brief puts probe order out of scope and asks for this to be stated in
  `build-notes.md`, which I cannot see. The doc sentence on what bounds a pass (`:797-799`) now names
  the dials but still leaves out the probes.
- **The startup dial now has a stricter limit.** `connect_fleet` goes through `dial`, so the connect
  timeout now also covers the name lookup, at startup and for `--reconcile-after-restore`. A lookup
  slower than the timeout used to succeed late and now counts as unreachable. This fits the brief's
  "bounded by the existing connect timeout". By reading only, not reproduced.
- **Small leftovers, only worth fixing in a round that happens anyway.** One comment line was not
  rewrapped (140 columns, `crates/server/src/cli/custodian_role.rs:398`). Comments at
  `crates/server/tests/custodian_gc.rs:968-971`, `:1024` and `:1556` still say `connect_fleet` drops a
  server that is down at startup.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/server/tests/custodian_reconnects_a_peer.rs:220` (also `:235` and `:253`): The new `put`, `lose`, and `write_object` helpers block on gRPC connections and requests without an enclosing timeout. `GrpcChunkStore::connect` supplies no request deadline, and `connect_fanout` uses that same constructor. A stalled transport can therefore hang the test outside every `BOUND` check; those checks only run in the role-polling helpers. Bound each helper's complete network operation and reuse `GrpcChunkStore::connect_with_timeout` where individual channel deadlines are needed.

- NEEDS-HUMAN [impl] — `crates/server/src/custodian.rs:281` and `crates/server/src/custodian.rs:1127`: The new concurrent retry/fleet-reentry path lacks the seeded Tier-0 DST coverage required by the test-fidelity rubric. The paused-Tokio test exercises only three permanently pending dials; the subprocess tests exercise recovery under the host scheduler. Neither supplies seeded coverage of mixed successful/timed-out retries and subsequent failure/recovery through the run loop. Add a seeded regression checking that every configured ID remains accounted for and GC preserves evidence until the whole fleet is reachable.

No additional production correctness defects or worthwhile reuse, simplification, or efficiency findings found. Reviewed against the target source and frozen gate evidence; no gates were rerun. The two findings above independently confirm the two distinct concerns repeated in `gate-logs/T4-batch-review.log`.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: stored fragments, placement/pending/orphan metadata, and lease/fencing state; boundaries: operator configuration → custodian (L4), custodian ↔ D servers, and custodian ↔ metadata/coordination (L4/L5).

- NEEDS-HUMAN [impl] — Missing seeded abuse-case coverage for concurrent peer re-entry (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:883`; threat model §14.5 Premature GC and Split-brain custodian, §14.6–§14.7; ADR-0009). The new concurrent dials change the fleet that can reopen GC. The subprocess regression (`crates/server/tests/custodian_reconnects_a_peer.rs:448`) covers recovery, and the paused-Tokio test (`crates/server/src/custodian.rs:1128`) covers all dials timing out, but neither supplies the seeded Tier-0 coverage required for a new concurrent path. Existing DST GC coverage constructs a fixed fleet and calls reconciliation directly (`crates/dst/tests/custodian.rs:1073`). Add a seeded regression through the actual retry/run-loop path with staggered recovery and subsequent probe failure; assert that a partial fleet preserves pending evidence, and that recovery preserves referenced/within-grace fragments and rejects a stale custodian term. This is a verification gap, not an observed premature deletion; the frozen T4 review independently records the same missing DST coverage.

No concrete production-defense weakening found. The whole-fleet GC gate, reader grace, expired-pending policy and fenced reconciliation remain intact (`crates/server/src/custodian.rs:1033`; §14.5 Premature GC). Retries reuse the existing connector with an enclosing timeout; the diff adds no dependencies or build/CI changes. The runtime documentation describes the new recovery behavior without changing the threat model's trust boundaries.

Reading-only review. Frozen C4 evidence reports CI and all five new subprocess tests passing; no builds or tests were run for this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 4 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The T4 batched rubric review gate is red \(gating\), with 6 blocking entries that reduce to two concerns: missing seeded DST coverage and unbounded fixture awaits. | — | T4-batch-review gate |
| IMPL | P1 | The new concurrent redial and fleet re-entry path has no seeded Tier-0 DST coverage for mixed retry outcomes, staggered recovery, later probe failure, and GC preserving evidence until the whole fleet is back. | crates/server/src/custodian.rs:281 | reviewer C5 / T4-batch-review / advisory code-review / advisory security-review |
| IMPL | P1 | No test covers a redial pass in which one absent server connects and another does not, so a mutant that adds a break after the first connect, and brings #562 back, passes every test. | crates/server/src/custodian.rs:289 | advisory adversary |
| IMPL | P2 | The fixture helpers put, lose and write\_object await gRPC connects and RPCs without any deadline, outside every BOUND check. | crates/server/tests/custodian\_reconnects\_a\_peer.rs:220 | reviewer T5 / T4-batch-review / advisory code-review |
| IMPL | P3 | Several comments are stale or unformatted: custodian\_gc.rs:968-971, :1024 and :1556 still say connect\_fleet drops a down server; custodian\_role.rs:398 is an unwrapped 140-column line; the pass-bound doc at custodian.rs:797-799 omits health probes; reconstruction.rs:108-120 still describes unreachable as probe-only. | crates/server/tests/custodian\_gc.rs:968 | advisory adversary / build-notes |
| HUMAN | P3 | The brief's prior-art claim \(no commit names #562, no open PR, no rejected attempt\) could not be confirmed, because the review snapshot has no remote or history. | brief.md:76 | reviewer T4 Contribution |

Proposed follow-up issues (IMPL P3):

* Refresh stale connect\_fleet/unreachable comments and the pass-bound doc after #562

Notes: The behavioural success criterion is met: red→green is independently reproduced \(3 of 5 legs red on base, 5 of 5 green\), legs \(a\)-\(d\) and the restore leg pass, and cargo xtask ci is green in the frozen evidence. The round is held by the red T4 gate and the adversary's mutant gap. The §6 \[human\] item on the multi-peer timeout scope is stale: the Plan-review revision already limited the bound to retry dials and added leg \(d\), and C1 passes. The adversary measured that peers which accept connections but never answer now push passes from 1 s to about 7 s apart \(about 30 s at the default timeout\), because they rejoin the serial health probes. Build-notes mention this only loosely; it falls under the human's fitness/latency acceptance, and no issue yet asks for concurrent probes. Build-notes also warn that 13 existing test calls in five test files changed, so the brief's 'shares no file with another bundle' may not hold. Build-notes say a DST test is not possible because the simulator drives passes rather than the run loop; the adversary disputes this.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Supply the required seeded Tier-0 recovery coverage — the concurrent fleet-reentry path can resume GC, but its added tests do not exercise seeded scheduling (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:1127`, `AGENTS.md:203`).
- [ ] T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the brief asserts it, but the supplied single-commit snapshot has no remote or historical review records (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:17`).
- [ ] T5 Judgment — Bound the fixture's network operations — stalled setup or mutation RPCs can hang outside every polling deadline, violating the standing bounded-await rule (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `crates/server/tests/custodian_reconnects_a_peer.rs:235`, `crates/server/tests/custodian_reconnects_a_peer.rs:253`, `AGENTS.md:196`).
- [ ] Validation — fitness-to-purpose — Accept the operational behavior and retry-latency tradeoff — startup-missing peers recover automatically, whole-fleet GC stays conservative, and existing serial health probes remain outside the retry bound (`brief.md:39`, `brief.md:49`, `docs/design/architecture/06-runtime-view.md:47`).
- [ ] **No test covers a pass in which one absent server connects and another does not, so forgetting a server again would go unnoticed.** `redial_absent` empties the list first (`std::mem::take(absent)`, `crates/server/src/custodian.rs:282`) and relies on the `Err` arm to put each unreached server back (`:297`). I added a `break` after `configured.push(connected)` (`:289`), so the first server to connect drops every absent server after it. Result: `wyrd-server --lib` 106/106, `custodian_day_one` 15/15 and `custodian_reconnects_a_peer` 5/5, all green. Concrete case: four servers configured, 2 and 3 down at startup, 2 returns, then 3 returns. The mutant never dials 3 again and GC stays paused for good, which is the original defect. The tests miss it because legs (a), (b) and (c) have one absent server each, and in leg (d) and the unit test (`:1128`) every dial fails. The 100% in `C4-diff-cov` does not show this: both arms run, but never in the same pass. The shipped code is correct here. A leg I wrote for this case (two down, returning one after the other, with "3 of 4" passes in between) passes on the fix and fails on the mutant. Add that leg, or a unit test of `redial_absent` with mixed results that checks both lists.
- [ ] `crates/server/tests/custodian_reconnects_a_peer.rs:220` (also `:235` and `:253`): The new `put`, `lose`, and `write_object` helpers block on gRPC connections and requests without an enclosing timeout. `GrpcChunkStore::connect` supplies no request deadline, and `connect_fanout` uses that same constructor. A stalled transport can therefore hang the test outside every `BOUND` check; those checks only run in the role-polling helpers. Bound each helper's complete network operation and reuse `GrpcChunkStore::connect_with_timeout` where individual channel deadlines are needed.
- [ ] `crates/server/src/custodian.rs:281` and `crates/server/src/custodian.rs:1127`: The new concurrent retry/fleet-reentry path lacks the seeded Tier-0 DST coverage required by the test-fidelity rubric. The paused-Tokio test exercises only three permanently pending dials; the subprocess tests exercise recovery under the host scheduler. Neither supplies seeded coverage of mixed successful/timed-out retries and subsequent failure/recovery through the run loop. Add a seeded regression checking that every configured ID remains accounted for and GC preserves evidence until the whole fleet is reachable.
- [ ] Missing seeded abuse-case coverage for concurrent peer re-entry (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:883`; threat model §14.5 Premature GC and Split-brain custodian, §14.6–§14.7; ADR-0009). The new concurrent dials change the fleet that can reopen GC. The subprocess regression (`crates/server/tests/custodian_reconnects_a_peer.rs:448`) covers recovery, and the paused-Tokio test (`crates/server/src/custodian.rs:1128`) covers all dials timing out, but neither supplies the seeded Tier-0 coverage required for a new concurrent path. Existing DST GC coverage constructs a fixed fleet and calls reconciliation directly (`crates/dst/tests/custodian.rs:1073`). Add a seeded regression through the actual retry/run-loop path with staggered recovery and subsequent probe failure; assert that a partial fleet preserves pending evidence, and that recovery preserves referenced/within-grace fragments and rejects a stale custodian term. This is a verification gap, not an observed premature deletion; the frozen T4 review independently records the same missing DST coverage.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b
- [ ] **The multi-peer timeout promise has an unresolved scope and no acceptance check.** `brief.md:45–46` requires several down servers not to delay a pass by the sum of their timeouts, but the scenarios at `brief.md:19–26` cover only one down server and no deliberately slow connections. On the target, initial dials are serial (`crates/server/src/custodian.rs:271–272`), and each pass also awaits health probes serially (`crates/server/src/custodian.rs:320–324`); the transport applies the same timeout to requests and connections (`crates/chunkstore-grpc/src/client.rs:319–328`). Parallel re-dials alone therefore would not satisfy a whole-pass guarantee when several previously reconnected peers stop responding. That would require changing the existing probe scheduling too, beyond merely retaining startup omissions, while `brief.md:25–26` promises existing mid-run handling. Revise the brief to specify whether the non-additive bound covers retry dials alone or also health probes, and add an acceptance case with multiple peers consuming their timeout budgets and an explicit aggregate bound. The current single-peer red→green scenario cannot distinguish serial retries from the promised behavior.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Supply the required seeded Tier-0 recovery coverage — the concurrent fleet-reentry path can resume GC, but its added tests do not exercise seeded scheduling (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:1127`, `AGENTS.md:203`).; T4 Contribution — Confirm the affected-path prior-art disposition against merged history and closed/rejected work — the brief asserts it, but the supplied single-commit snapshot has no remote or historical review records (`brief.md:76`, `pdca-reviewer-562-evidence/source-audit.log:17`).; T5 Judgment — Bound the fixture's network operations — stalled setup or mutation RPCs can hang outside every polling deadline, violating the standing bounded-await rule (`crates/server/tests/custodian_reconnects_a_peer.rs:220`, `crates/server/tests/custodian_reconnects_a_peer.rs:235`, `crates/server/tests/custodian_reconnects_a_peer.rs:253`, `AGENTS.md:196`).; **No test covers a pass in which one absent server connects and another does not, so forgetting a server again would go unnoticed.** `redial_absent` empties the list first (`std::mem::take(absent)`, `crates/server/src/custodian.rs:282`) and relies on the `Err` arm to put each unreached server back (`:297`). I added a `break` after `configured.push(connected)` (`:289`), so the first server to connect drops every absent server after it. Result: `wyrd-server --lib` 106/106, `custodian_day_one` 15/15 and `custodian_reconnects_a_peer` 5/5, all green. Concrete case: four servers configured, 2 and 3 down at startup, 2 returns, then 3 returns. The mutant never dials 3 again and GC stays paused for good, which is the original defect. The tests miss it because legs (a), (b) and (c) have one absent server each, and in leg (d) and the unit test (`:1128`) every dial fails. The 100% in `C4-diff-cov` does not show this: both arms run, but never in the same pass. The shipped code is correct here. A leg I wrote for this case (two down, returning one after the other, with "3 of 4" passes in between) passes on the fix and fails on the mutant. Add that leg, or a unit test of `redial_absent` with mixed results that checks both lists.; `crates/server/tests/custodian_reconnects_a_peer.rs:220` (also `:235` and `:253`): The new `put`, `lose`, and `write_object` helpers block on gRPC connections and requests without an enclosing timeout. `GrpcChunkStore::connect` supplies no request deadline, and `connect_fanout` uses that same constructor. A stalled transport can therefore hang the test outside every `BOUND` check; those checks only run in the role-polling helpers. Bound each helper's complete network operation and reuse `GrpcChunkStore::connect_with_timeout` where individual channel deadlines are needed.; `crates/server/src/custodian.rs:281` and `crates/server/src/custodian.rs:1127`: The new concurrent retry/fleet-reentry path lacks the seeded Tier-0 DST coverage required by the test-fidelity rubric. The paused-Tokio test exercises only three permanently pending dials; the subprocess tests exercise recovery under the host scheduler. Neither supplies seeded coverage of mixed successful/timed-out retries and subsequent failure/recovery through the run loop. Add a seeded regression checking that every configured ID remains accounted for and GC preserves evidence until the whole fleet is reachable.; Missing seeded abuse-case coverage for concurrent peer re-entry (`crates/server/src/custodian.rs:281`, `crates/server/src/custodian.rs:883`; threat model §14.5 Premature GC and Split-brain custodian, §14.6–§14.7; ADR-0009). The new concurrent dials change the fleet that can reopen GC. The subprocess regression (`crates/server/tests/custodian_reconnects_a_peer.rs:448`) covers recovery, and the paused-Tokio test (`crates/server/src/custodian.rs:1128`) covers all dials timing out, but neither supplies the seeded Tier-0 coverage required for a new concurrent path. Existing DST GC coverage constructs a fixed fleet and calls reconciliation directly (`crates/dst/tests/custodian.rs:1073`). Add a seeded regression through the actual retry/run-loop path with staggered recovery and subsequent probe failure; assert that a partial fleet preserves pending evidence, and that recovery preserves referenced/within-grace fragments and rejects a stale custodian term. This is a verification gap, not an observed premature deletion; the frozen T4 review independently records the same missing DST coverage.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 6 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_562/review-b. Deferred, not addressed here: 1 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-28

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
