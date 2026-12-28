# Result — issue 1276 / streaming-put-late-lease-renewal

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a streaming PUT accepts a lease renewal that landed after the lease had expired.
  Buffered PUTs do not, since #560. A renewal is judged against the clock before its metadata reads
  and its commit run. If those are slow, the batch can land after the earliest lease lapsed and
  extend a lease that was already dead. `InFlightLeases::renew_if_due`
  (`crates/core/src/write.rs:720-753`) checks for that by reading the clock again through its `then`
  argument. The buffered path passes its real clock (`write.rs:505`). The streaming path passes its
  old reading, `|| now_millis` (`write.rs:806`), so there the check can never fire.
  **What has changed since the issue was filed:** `dc7d416` (#557, 2026-12-23) made GC revoke an
  expired lease before it deletes any fragment, and a renewal after the revocation is refused. So the
  "object published over fragments being deleted" case in the issue is now closed by GC's side. What
  is left is the rule itself: on one PUT path a lapsed lease can still be revived (#490), and the
  streaming path's safety rests on GC's revocation alone.
- Success criterion: `write::stream_write_data`, when a renewal's batch lands **at** the earliest
  lease's expiry, returns an error that downcasts to `WriteError::LeaseLapsed`, writes no further
  chunk, and publishes nothing. When it lands one millisecond **before** the expiry, the upload
  completes and commits, and the object reads back byte-identical. The first leg is RED on
  `origin/main` (the call returns `Ok(plan)` and the commit publishes). GREEN with the fix.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: bring the streaming PUT under the late-renewal rule the buffered PUTs follow. Included:
  - Remove the text that says the streaming path does not check "yet": the comment at
    `write.rs:802-805`, the `InFlightLeases` doc at `write.rs:680-681`, and the two mentions in
    `06-runtime-view.md:22` ("the streaming PUT, left unchanged by #560, does not re-check yet", and
    the sentence limiting the re-read to buffered PUTs).
  - `stream_write_data`'s doc says `now_fn` is read once per chunk. It is now also read after a
    renewal, so correct it there.
  - **Existing tests whose clock counts reads.** `crates/core/tests/stream_lease_renewal.rs:52-61` and
    `:138-143` return the next instant on every call, so one extra reading shifts them and the healthy
    test would fail for the wrong reason. Change only how those clocks advance (move the time when the
    source yields the next piece, or key it to the chunk). Every instant and assertion stays as it is.
    `crates/core/tests/stream_lease_lapse.rs` must pass unmodified.
  - One seeded simulation leg (the rubric asks for Tier-0 DST coverage on concurrent paths): a
    streaming PUT whose renewal lands around the first lease's expiry never publishes after a late
    one. It goes beside property 9, the buffered legs of #560, in `crates/dst/tests/network.rs:1081`
    onward and reuses their set-up. It runs under `cargo xtask dst` (50 seeds), which
    `cargo xtask ci` includes, never under a plain `cargo test`.
    **The leg must prove it reached the case.** GC often wins this race: it revokes the lease, the
    renewal is refused, and the unfixed code already aborts. A leg that only ever sees that, or only
    early renewals, passes without the fix. So, as `the_brink_leg_reaches_every_outcome_of_the_race`
    does (`network.rs:2119`), a sweep over fixed seeds counts the outcomes and **fails**
    unless each of these happened at least once: a renewal that landed in time and a PUT that
    committed; a renewal that **applied** with `at >= deadline` (`Applied::Renewed`, `PacedRun::late_renewal`);
    a renewal refused because GC had revoked first. In every run with an applied late renewal:
    the error is `WriteError::LeaseLapsed`, no D server receives a write for a later chunk, and
    nothing is published. The streaming PUT holds fewer leases at the brink than the buffered one, so
    the delays in `brink()` may need their own values. Do reverts the `write.rs` change once, sees this
    leg go red, and says so in `build-notes.md`.
  - Keep the public signature of `stream_write_data`. /
  **out of scope:** the buffered paths; the TTL and the half-TTL rule; GC's revocation and the sweep;
  the late-landing **fragment** write that `06-runtime-view.md:22` already names as open; multipart
  staging, which has its own renewal protocol; how the gateway words a `LeaseLapsed` answer.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (4 test(s) ran, 2 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 6 of 6 instrumentable changed lines executed (floor 80%); 6 of 37 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pass — 4 mutants tested in 4m: 2 caught, 2 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1276/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 15.11s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1276’s fix for streaming PUTs accepting late lease renewals passes technical review; fitness-to-purpose remains for human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The expiry boundary, successful one-millisecond-earlier control, and excluded work define a falsifiable, bounded change (`brief.md:19`, `brief.md:76`). |
| C2 Reproduction (red pre-fix) | PASS | Independently reverting only production makes both full-chunk and partial-tail deadline cases publish an object; both earlier controls still pass (`pdca-reviewer-1276-evidence/core-red.log:190`, `target/crates/core/tests/stream_late_renewal.rs:212`). |
| C3 Change | PASS | Both streaming dispatch sites now satisfy the existing lease rule without changing the public signature or buffered policy; the implementation stays within the brief (`target/crates/core/src/write.rs:805`, `target/crates/core/src/write.rs:887`, `target/crates/core/src/write.rs:898`). |
| C4 Verification (red→green) | PASS | Restoring the fix passes all 13 focused core tests and all 14 network simulation tests; the unfixed streaming simulation also fails on publication after an applied late renewal (`pdca-reviewer-1276-evidence/core-final.log:13`, `pdca-reviewer-1276-evidence/dst-green.log:24`, `pdca-reviewer-1276-evidence/dst-red.log:265`). |
| C5 Causal adequacy | PASS | The stale clock observation was causal: removing it enforces the shared deadline check, including the final partial chunk; no capability probe or additional symptom guard is introduced (`target/crates/core/src/write.rs:746`, `target/crates/core/src/write.rs:805`, `pdca-reviewer-1276-evidence/tail-mutant.log:18`). |
| T1 Structure | PASS | Lease stamping and post-renewal judgment retain one caller-owned clock and the existing metadata seam; no shared mutable global or dependency-direction change appears (`target/crates/core/src/write.rs:682`, `target/crates/core/src/write.rs:804`, `target/crates/dst/tests/network.rs:1105`). |
| T2 Shape | PASS | The private helper follows the existing buffered design, the public API remains stable, and the living architecture describes the new behavior; formatting, lint and documentation checks pass (`target/crates/core/src/write.rs:795`, `target/crates/core/src/write.rs:855`, `patch.diff:936`). |
| T3 Runtime | PASS | Timely renewals still commit byte-identical objects; late renewals stop before another lease or fragment write, including with concurrent GC, and the fixed-seed sweep proves all three race outcomes occur (`target/crates/core/tests/stream_late_renewal.rs:244`, `target/crates/core/tests/stream_late_renewal.rs:292`, `target/crates/dst/tests/network.rs:2303`). |
| T4 Contribution | PASS | Affected-path merged history and closed-work checks confirm this completes the streaming omission in #1273; the only overlapping unmerged work concerns chunk-map representation. Publish-artifact audit is N/A until publish (`pdca-reviewer-1276-evidence/prior-art.json:27`, `pdca-reviewer-1276-evidence/prior-art.json:1183`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | Both implementation concerns carried into this iteration are resolved: the exact tail-only stale-clock mutant now fails, and the buffered lease-count comment names all PACED_CHUNKS; no further implementation finding remains (`target/crates/core/tests/stream_late_renewal.rs:309`, `target/crates/dst/tests/network.rs:2260`, `pdca-reviewer-1276-evidence/tail-mutant.log:27`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the stricter streaming-upload refusal behavior for the intended workload and #1276’s declared scope — executable evidence establishes the deadline contract, while operational fitness and acceptance of the stated exclusions remain human decisions (`brief.md:19`, `brief.md:76`). |

Independent execution establishes the result, including the previous review’s missed case:

- On Rust 1.96.0, `git stash push -- crates/core/src/write.rs` retained the tests while removing the production fix. `cargo test -p wyrd-core --test stream_late_renewal` then produced two publication failures and two passing controls. `git stash pop` restored the fix; all four regressions, five unchanged lease-lapse tests and four lease-renewal tests passed. Evidence: `pdca-reviewer-1276-evidence/core-red.log:178`, `pdca-reviewer-1276-evidence/core-final.log:7`.
- With `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50`, the two streaming network tests failed without the fix. The fixed 64-seed sweep observed publication after a renewal recorded at 11037 with deadline 11036. With the fix, the complete 14-test network target passed, including both fixed-seed race-outcome sweeps. Evidence: `pdca-reviewer-1276-evidence/dst-red.log:265`, `pdca-reviewer-1276-evidence/dst-green.log:18`.
- Temporarily freezing only the clock passed at the partial-tail call site made exactly the new partial-tail deadline test fail with `Some(Committed)`; the other three tests passed. Restoring the file returned the focused suite to green. The partial-body test therefore kills the exact previously surviving mutant, rather than merely executing the changed line (`pdca-reviewer-1276-evidence/tail-mutant.diff:1`, `pdca-reviewer-1276-evidence/tail-mutant.log:18`).

The configured gate evidence has the following dispositions. Full workspace CI, coverage and optional TiKV feature compilation below are frozen-log conclusions, not claims that this reviewer repeated those entire campaigns.

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured run ends with all checks passed, including the network simulation; independently repeated focused tests, core/network clippy, fmt, typos, documentation lint/render, repository guards, statics, conformance, machete and dependency walls also passed (`gate-logs/C4-ci.log:6625`, `pdca-reviewer-1276-evidence/deny-pinned.log:69`). |
| C4-verify | PASS | The log’s four-green/two-red result was independently reproduced, including both publication failures (`gate-logs/C4-verify.log:46`, `pdca-reviewer-1276-evidence/core-red.log:207`). |
| C4-diff-cov | PASS | The log establishes 6/6 instrumentable changed lines executed, with 31 lines unscored; it does not establish semantic branch coverage (`gate-logs/C4-diff-cov.log:1473`, `gate-logs/C4-diff-cov.log:1486`). |
| C5-mutants | PASS | Independent `--in-diff` runs accounted for all four generated mutations: one caught and three unviable; the separate tail-clock mutant was also caught. The configured settled-round wrapper remains pending, so these runs do not claim its completion (`pdca-reviewer-1276-evidence/mutants.log:4`, `pdca-reviewer-1276-evidence/server-mutants.log:3`, `pdca-reviewer-1276-evidence/tail-mutant.log:27`). |
| T4-batch-review | PASS | The captured three-pass review reports zero findings; this independent review found no remaining implementation defect (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | Contribution artifacts are absent by design during Check; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured real compiler run completed both requested feature checks; this is compilation evidence, not a live-service test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

Mutation evidence has limits: the two core function-replacement mutants did not compile, and the server replacement requires an unimplemented `PublishedObject: Default`. They are unviable, not tests that caught defects. The server mutation touches a function whose patch change is only a comment; its baseline was skipped. The regression and tail-mutant executions carry the causal conclusion.

Prior art was checked mechanically by all six affected file paths against merged history at e343dac, and by inspecting the actual changed filenames of all 28 results from the closed/unmerged PR search. The only overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), whose core patch changes chunk-map representation, not renewal timing. [PR #1273](https://github.com/getwyrd/wyrd/pull/1273) is the merged buffered predecessor. GitHub’s main ref still names e343dac; there is no upstream-ahead ambiguity. Queries and results are preserved in `pdca-reviewer-1276-evidence/prior-art.json:1`.

Two review-environment caveats do not indicate patch defects. The runtime-view document’s base and final blob IDs differ from the patch headers, but its complete changed hunk matches exactly; all five Rust files match the patch’s final blobs, and reverse-application of the entire patch checks successfully. The document citation is consequently grounded in `patch.diff:936` (`pdca-reviewer-1276-evidence/integrity.log:14`). The first offline dependency audit lacked its database; restoring the exact pin recorded by the frozen gate, 40f5be6, into the disposable target cache allowed all three dependency-wall invocations to pass (`pdca-reviewer-1276-evidence/deny-pinned.log:1`). No tool alias or unexercised external dependency underlies the behavioral result.

The supplied patch is restored. Review artifacts and build caches remain within the harness-owned working directory for its cleanup. This report is advisory and does not authorize publication or replace human validation.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1276 / streaming-put-late-lease-renewal

**Result: I tried to refute the fix and could not.** There are no NEEDS-HUMAN findings. There is one
small wording note, which I am not escalating. I ran everything below myself, in a scratch copy of
the target.

## Refutation attempts that failed

- **The red→green evidence holds, on the production path.** With `crates/core/src/write.rs` put back
  to its pre-fix version, both at-the-deadline tests fail at
  `crates/core/tests/stream_late_renewal.rs:212` (`commit: Some(Committed)`), so the object really was
  published. With the fix, all 4 pass. The tests call the real `write::stream_write_data` and
  `write::commit_create`; the test store only delays one commit. The controls that land one
  millisecond earlier pass on both sides, so the red comes from the late landing alone.
- **The gap from iteration 1 is closed.** I restored the stale clock reading at one call site at a
  time. At the partial-last-chunk site (`crates/core/src/write.rs:898`), only the new partial-chunk
  test fails. At the whole-chunk site (`crates/core/src/write.rs:887`), only the whole-chunk test
  fails. Each site is now covered by its own test.
- **Four subtler mutants are all killed** by the lease tests: `>` for `>=` at
  `crates/core/src/write.rs:746`; not advancing `lapses_at` after a renewal; leasing the new chunk
  before the renewal is judged (`crates/core/src/write.rs:805`); and a second reading that is one
  millisecond early. The `C5-mutants` gate is still pending, so these hand-made mutants do not replace
  its sweep.
- **The simulation leg does reach the case.** Over its 64 fixed seeds
  (`crates/dst/tests/network.rs:2303`) I counted 16 in-time renewals that committed, 28 renewals that
  applied late, and 20 refused because GC had revoked first. None of the three `>= 1` assertions is
  close to failing. With the fix reverted, this sweep and the seeded test both fail with "published
  after a renewal that landed at or past its deadline".
- **No flake or failing seed found.** The seeded streaming test passed on 3,000 seeds; the gate runs 50.
- **The corrected comment is right.** I counted the leases in every applied brink renewal: 24 in all
  36 buffered ones and 9 in all 44 streaming ones, as `crates/dst/tests/network.rs:2263`'s doc says.
- **The edited clocks do not weaken the old tests.** In `crates/core/tests/stream_lease_renewal.rs`
  the instants and assertions are unchanged; only the way the clock advances differs.
  `stream_lease_lapse.rs` is untouched and passes. The body now arrives one chunk per buffer in two
  tests, but `create_commit_refuses_when_lease_swept` still splits one buffer into two chunks.
- **One clock per lifecycle is kept.** Both readings come from the caller's `now_fn`, and the
  gateway passes its single `now_millis` (`crates/server/src/lib.rs:695`).

## Minor note, not escalated

- `crates/core/src/write.rs:1073`: the text of `WriteError::LeaseLapsed` does not fit the new cause.
  It says the lease "could not be renewed" and that the upload is "refusing to resurrect a swept
  lease". After a late renewal, the store **did** apply the renewal: I read back `pending:101` with
  expiry 45000 (`TTL / 2 + TTL`), and nothing had been swept. The patch updated the variant's doc
  comment for this second cause but not its message, which an operator can meet in the gateway's
  error log. No behaviour or test depends on it, and the brief puts the wording of the gateway's
  `LeaseLapsed` answer out of scope, so I do not think it is worth another build round. If the file
  is opened again, "lapsed before its renewal landed, or could not be renewed" would cover both.

## Limits

- I did not re-run the full `cargo xtask ci`, the server crate's tests or the TiKV build. For those I
  relied on `gate-logs/C4-ci.log`, which ends in "all checks passed" and lists both new simulation
  tests as `ok`, and on the `host-tikv` row in `check-gates.json`.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- No introduced correctness defects found. Both streaming call sites pass the caller's clock into the existing post-renewal check (`crates/core/src/write.rs:805`, `crates/core/src/write.rs:887`, `crates/core/src/write.rs:898`). The regression tests cover full chunks and a partial tail at the deadline and one millisecond before it (`crates/core/tests/stream_late_renewal.rs:303`); the simulation asserts late-renewal behavior and requires all three race outcomes (`crates/dst/tests/network.rs:2274`, `crates/dst/tests/network.rs:2303`).
- No actionable reuse, simplification, or efficiency findings. The production change reuses `InFlightLeases::renew_if_due` (`crates/core/src/write.rs:805`), and the streaming simulation reuses the existing paced PUT/GC harness (`crates/dst/tests/network.rs:1834`).

Validation evidence: inspected the frozen gate logs; no tests rerun. CI passes, including the streaming regression and network simulation tests. The red/green gate records both deadline cases publishing incorrectly without the fix and all four regression tests passing with it.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragments, pending leases, metadata/namespace and commit point (§14.1). Boundaries: gateway writes to metadata and D servers; custodian GC authority over fragments (§14.2).

- No security findings. `crates/core/src/write.rs:805` supplies the write's own clock to the existing post-renewal expiry check; both full chunks (`crates/core/src/write.rs:887`) and partial tails (`crates/core/src/write.rs:898`) use it. A late renewal stops the upload before another chunk is leased or written. This strengthens the existing defence without relaxing lease preconditions or publication guards (§14.5 Premature GC; §14.5 Torn write / half-commit; ADR-0009, ADR-0011, ADR-0015).
- The touched abuse cases remain asserted: `crates/core/tests/stream_late_renewal.rs:208` checks the typed refusal, no publication and no later fragment or lease; `crates/core/tests/stream_late_renewal.rs:309` includes the partial-tail case. `crates/dst/tests/network.rs:2274` checks late-renewal refusal and dispatch cessation, while `crates/dst/tests/network.rs:2303` requires the fixed-seed sweep to reach on-time commits, applied late renewals and GC-first refusals (§14.6–§14.7 lease expiry / Premature GC).

No additional disclosure, unchecked-input, supply-chain or threat-model currency finding identified. Read-only review; no builds or tests run. Frozen C4-verify evidence records both deadline cases failing without the fix and all four cases passing with it; C4-ci records the existing lease regressions and new DST cases passing.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** ready-for-accept — only follow-up issues remain.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** stop-for-human.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P3 | The \`WriteError::LeaseLapsed\` Display text still says the lease "could not be renewed" and that the upload is "refusing to resurrect a swept lease", which misdescribes the new cause: a renewal that applied after the deadline. | crates/core/src/write.rs:1073 | check-advisory-adversary |

Proposed follow-up issues (IMPL P3):

* Reword WriteError::LeaseLapsed message to cover renewals that landed after the deadline

Notes: All gating gates pass. The batched review, reviewer and every advisory reviewer report no implementation defect, and independent red→green runs confirm both deadline legs, including the partial-tail case missed in iteration 1. The two §6 items look settled by this round's evidence, but only the human can tick them. First, the brief now requires an applied late renewal \(\`at &gt;= deadline\`\), and the fixed-seed sweep records 28 of them \(\`network.rs:2303\`\). Second, the reviewer ran a mechanical prior-art search over merged history and closed PRs \(\`prior-art.json\`\) and found only PR #647, which is unrelated. The builder also noticed a pre-existing doc/code mismatch in \`brink\(\)\`'s delay ranges \(\`network.rs:2017-2020\`\); it is outside this patch and worth a follow-up at most. The mutants-wrapper run is still pending, and the contribution check is deferred to publish.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Validation — fitness-to-purpose — Accept the stricter streaming-upload refusal behavior for the intended workload and #1276’s declared scope — executable evidence establishes the deadline contract, while operational fitness and acceptance of the stated exclusions remain human decisions (`brief.md:19`, `brief.md:76`).
- [x] **Require the streaming simulation to reach an applied late renewal.** `brief.md:58-61` asks for a seeded leg that never publishes after a late renewal, but does not require evidence that any renewal actually committed at or past its original deadline. This matters because the brief itself acknowledges GC's independent protection (`brief.md:14-18`): on the target, GC revokes expired leases by compare-and-swap before reclamation (`crates/custodian/src/gc.rs:2168-2176`), and the unchanged streaming path already aborts when renewal returns `Conflict` (`crates/core/src/write.rs:806-810`). A simulation where GC always wins, or every renewal lands early, can therefore pass before this fix. The buffered precedent explicitly distinguishes an applied late renewal from a GC-refused renewal and requires both outcomes to occur (`crates/dst/tests/network.rs:2127-2143`). Revise the brief to require at least one selected seed to record a successfully applied renewal with `at >= deadline`, then verify `LeaseLapsed`, no further chunk writes, and no publication; fail the simulation if that interleaving is never reached. Reusing the setup alone does not establish this coverage.
- [x] T5 Judgment — Confirm the affected-path prior-art disposition against merged and closed/rejected work — the brief records a search, but the supplied target has one snapshot commit, no remote and no search-result evidence to independently settle superseding or rejected work; `brief.md:88`, `pdca-reviewer-1276-work/snapshot.log:6`.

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
- By / date: Eduard Ralph / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- Follow-up issue: reword the `WriteError::LeaseLapsed` message (`crates/core/src/write.rs`) to cover renewals that landed after the deadline.
