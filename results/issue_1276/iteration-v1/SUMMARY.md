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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (2 test(s) ran, 1 red without the fix).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 100.0% — 6 of 6 instrumentable changed lines executed (floor 80%); 6 of 37 changed lines were instrumentab
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1276/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.83s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1276: reject streaming PUT renewals observed at or after lease expiry; no implementation defect found, with prior-art confirmation and fitness-to-purpose sign-off still owed.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The exact-expiry failure and one-millisecond-early success make the intended boundary falsifiable, including publication and subsequent writes; `brief.md:19`, `crates/core/tests/stream_late_renewal.rs:190`, `crates/core/tests/stream_late_renewal.rs:247`. |
| C2 Reproduction (red pre-fix) | PASS | With only the production fix stashed, the deadline test published inode 1 and both streaming DST tests published after a late renewal; `pdca-reviewer-1276-work/core-red.log:13`, `pdca-reviewer-1276-work/dst-red.log:16`. |
| C3 Change | PASS | Scope stays within streaming renewal timing, its test clocks, simulation coverage and documentation; the public signature and buffered production path remain intact; `crates/core/src/write.rs:795`, `crates/core/src/write.rs:855`, `crates/server/src/lib.rs:691`. |
| C4 Verification (red→green) | PASS | Restoring the fix makes the core regression and both streaming DST regressions pass; the full frozen CI also passed, subject to the separate local snapshot caveats below; `pdca-reviewer-1276-work/ci-pinned.log:1886`, `pdca-reviewer-1276-work/dst-restored-green.log:9`, `gate-logs/C4-ci.log:6623`. |
| C5 Causal adequacy | PASS | Replacing the stale observation activates the existing expiry invariant on the same clock, and the failing DST counterexample proves GC refusal alone cannot explain success; no capability probe or symptom guard was added; `crates/core/src/write.rs:746`, `crates/core/src/write.rs:805`, `crates/dst/tests/network.rs:2302`. |
| T1 Structure | PASS | Lease correctness remains owned by the shared helper and caller clock, preserving trait boundaries without new dependencies or shared global state; `crates/core/src/write.rs:682`, `crates/core/src/write.rs:719`, `crates/core/src/write.rs:805`. |
| T2 Shape | PASS | Both complete and trailing chunks use the same corrected path, and existing tests preserve their timing/assertions while making clock reads stable; `crates/core/src/write.rs:887`, `crates/core/src/write.rs:898`, `crates/core/tests/stream_lease_renewal.rs:42`. |
| T3 Runtime | PASS | Late renewals stop before another lease or fragment write, while timely renewals still commit readable bytes; seeded runs enforce all three race outcomes and bound later dispatch; `crates/core/tests/stream_late_renewal.rs:199`, `crates/core/tests/stream_late_renewal.rs:222`, `crates/dst/tests/network.rs:2273`, `crates/dst/tests/network.rs:2317`. |
| T4 Contribution | N/A | Contribution text is intentionally not drafted at Check; the substantive artifact audit must rerun at publish, so its deferred result is neither a failure nor a human clearance item; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Confirm the affected-path prior-art disposition against merged and closed/rejected work — the brief records a search, but the supplied target has one snapshot commit, no remote and no search-result evidence to independently settle superseding or rejected work; `brief.md:88`, `pdca-reviewer-1276-work/snapshot.log:6`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the conservative streaming abort policy when the post-renewal observation reaches expiry, even if a timely batch acknowledgement was delayed — this aligns streaming with the buffered safety rule and preserves the stated scope; `crates/core/src/write.rs:743`, `docs/design/architecture/06-runtime-view.md:22`, `brief.md:76`. |

Source citations resolve under `$PDCA_TARGET`; bundle and reviewer-log citations resolve under the review cwd. The target's standing review rubric was applied. No source fix was made during review; the temporary production-only stash was popped.

The independent counterexamples establish causality. `cargo test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-core --test stream_late_renewal` failed only the deadline case without the production fix: publication returned `Some(Committed)` and resolved to inode 1. The early control passed. Under `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50`, `cargo test --offline --locked --manifest-path "$PDCA_TARGET/Cargo.toml" -p wyrd-dst --test network streaming` failed both streaming tests without the fix, including an applied renewal at 11037 against deadline 11036 (`pdca-reviewer-1276-work/dst-red.log:18`). With the patch restored, both passed, including replay of seed `1798427101304414633` (`pdca-reviewer-1276-work/dst-restored-green.log:12`). The complete network suite passed all 14 tests; its fixed sweep covers 64 seeds and its campaign uses 50 (`crates/dst/tests/network.rs:1101`, `pdca-reviewer-1276-work/dst-green.log`). The 11 targeted core tests also passed, including the unmodified lease-lapse suite.

The broader rerun exercised the actual toolchain. On pinned Rust 1.96.0, formatting, workspace Clippy, workspace build, spelling, documentation lint/render/link audit, dependency-usage checking, conformance, statics and the orchestrator guard passed. The full seeded DST tier passed, including all 14 network tests (`pdca-reviewer-1276-work/ci-pinned.log:6098`). Both TiKV feature-check commands passed independently (`pdca-reviewer-1276-work/host-tikv.log:105`, `pdca-reviewer-1276-work/host-tikv.log:204`). The restored core boundary tests passed in this run too (`pdca-reviewer-1276-work/ci-pinned.log:1883`).

The complete `cargo +1.96.0 xtask ci` rerun exited 1 with two check failures caused by the disposable snapshot omitting the `.github/advisory-db` gitlink (`pdca-reviewer-1276-work/ci-pinned.log:6139`); the local full run is not green. The workspace test run consequently fails `the_index_pins_the_rustsec_database_as_a_declared_submodule`, and the dependency audit cannot obtain its pin (`pdca-reviewer-1276-work/ci-pinned.log:5393`, `pdca-reviewer-1276-work/ci-pinned.log:5412`). This is a target-state caveat, not a patch defect; the patch changes neither the gitlink nor the audit. The frozen original gate actually exercised the pinned database and passed all three dependency walls (`gate-logs/C4-ci.log:5851`, `gate-logs/C4-ci.log:5874`, `gate-logs/C4-ci.log:5893`, `gate-logs/C4-ci.log:5896`), ending with all checks passed at line 6623. No missing runtime dependency undermines the demonstrated red→green: the real redb adapter and seeded distributed simulation both exhibited the forbidden pre-fix publication.

The remaining gate evidence is accounted for. The frozen per-fix gate agrees with the independent reproduction (`gate-logs/C4-verify.log:14`). The instance-specific coverage gate reports 6/6 instrumentable changed lines executed, with 31 lines unscored; this is not a claim that all 37 changed lines were instrumented (`gate-logs/C4-diff-cov.log:1471`, `gate-logs/C4-diff-cov.log:1484`). The batch-review log records three clean passes and zero blocking findings (`gate-logs/T4-batch-review.log:10`). The contribution audit is N/A until its mandatory publish rerun (`gate-logs/T4-contribution.log:10`). Mutation testing is pending for the settled round, not a claimed green result (`check-gates.json:69`); C5 rests on the independently reproduced causal counterexamples.

The reviewed source is grounded in the supplied target. All five Rust files match the patch's resulting blob IDs. The architecture document has a different base blob outside the edited hunk; that hunk matches exactly, and `git apply --reverse --check patch.diff` succeeds (`pdca-reviewer-1276-work/snapshot.log:10`). The edited paragraph is also grounded directly at `patch.diff:608`; this base difference does not invalidate it. Prior-art provenance remains the separate T5 decision: `brief.md:88` names an affected-path search over merged and closed work, but the single-commit, remote-free snapshot cannot independently substantiate it (`pdca-reviewer-1276-work/snapshot.log:17`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: issue 1276 (streaming-put-late-lease-renewal)

I tried to refute the fix and could not. The production change is correct on every input I tried. The two `[impl]` findings are small: one test gap and one false comment. All runs below were in a scratch clone whose `crates/` was identical to the target.

## Findings

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:898`: no test covers the new check at the second of the two call sites the patch changes, the one for a partial last chunk. The body at `crates/core/tests/stream_late_renewal.rs:44` is exactly three full chunks, and the simulation body is whole chunks with the late renewal at chunk 9, so every late renewal goes through `write.rs:887`. **Surviving mutant:** at the tail only, read the clock once (`let t = now_fn();`) and pass `move || t`, which restores the original defect there. All 869 `wyrd-core` tests and the 14 tests in the simulation's `network.rs` (20 seeds) still pass; I did not run the server crate against it. **Failing case it hides:** body `b"AAAABB"`, chunk size 4, renewal landing at `TTL`. With the mutant the upload commits and publishes; with the patch as written it is correctly refused. Running the existing at-the-deadline test on that body as well kills the mutant. The gate's "diff coverage 100%" does not show this gap, because it only records that the line ran, not that a late renewal reached it. The code is right today; this is a weak test, not a live bug.
- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:2260`: the new comment says the buffered PUT holds "sixteen" leases at the brink renewal. It holds **24**. I counted the keys in every applied brink renewal of both fixed-seed sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. `lease_and_write` refills its window while the held chunk waits, so all 24 chunks are leased by then, as the existing doc of `BRINK_CHUNK` ("re-reads all the object's leases") already says. The "nine" is right. Comment only; no assertion depends on it.

## Attempted refutations that failed

- **Red→green evidence.** Reverting only `write.rs` turns the at-the-deadline test red at `crates/core/tests/stream_late_renewal.rs:190` with `commit: Some(Committed)`, so it fails because the object was published, not for a side reason. The one-millisecond-earlier control passes on both trees. The test drives the production `stream_write_data` and `commit_create`.
- **Boundary.** Changing `>=` to `>` in the landing check in `renew_if_due` (`crates/core/src/write.rs`) fails the same test, so the exact-deadline case is pinned.
- **Simulation leg passing for the wrong reason.** With only `write.rs` reverted, both new streaming legs go red with "published after a renewal that landed at or past its deadline", while both buffered brink legs stay green. With the fix, the 64 fixed seeds reach all three required outcomes many times each, not once by luck.
- **Unlucky seed.** `a_streaming_renewal_racing_gc_at_the_deadline_never_publishes_over_a_lapsed_lease` passed 4000 seeds with the fix (the gate runs 50). No unexpected error, lock race or later-chunk write appeared.
- **Re-clocked existing tests.** `crates/core/tests/stream_lease_renewal.rs` keeps its instants and assertions; only how the clock advances changed. `stream_lease_lapse.rs` is unmodified and passes.
- **Other callers and stale docs.** The gateway's `stream_publish` (`crates/server/src/lib.rs:685`) is the only production caller. It returns the error before its commit, so nothing is published. I found no remaining text in `docs/` or `crates/` saying the streaming path skips the check.

## Limits of the evidence

- The `C5-mutants` row is still `pending` (deferred to the settled round), so no automated mutation result backs this verdict yet. I ran hand mutations only, not a `cargo mutants` sweep.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues found.

- `crates/core/src/write.rs:804`: streaming reuses the existing renewal check with the caller’s clock and returns before leasing or writing the next chunk on a late renewal; both chunk-dispatch sites pass that clock.
- `crates/core/tests/stream_late_renewal.rs:186` and `crates/dst/tests/network.rs:2273`: regression assertions cover the deadline boundary, typed failure, no later writes, and no publication. The fixed-seed sweep at `crates/dst/tests/network.rs:2302` requires all three race outcomes.

Validation evidence: frozen logs show CI/DST passing, the new deadline test failing without the fix by publishing an object, and both boundary tests passing with the fix. Tests were not rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/chunk maps, pending leases and the commit point (§14.1); boundaries: gateway (L1), metadata/lease store (L4), D servers and custodian GC (§14.2).

- No security findings. `crates/core/src/write.rs:805` passes the upload's own clock into the existing post-renewal check (`crates/core/src/write.rs:746`), so a late renewal fails closed before another chunk is encoded, leased or written. Both full and final partial chunks use this path; the gateway propagates the error before publication (`crates/server/src/lib.rs:699`). This strengthens §14.5 Premature GC and preserves §14.5 Torn write / half-commit observable, consistent with ADR-0011, ADR-0015 and ADR-0009. The updated runtime description (`docs/design/architecture/06-runtime-view.md:22`) remains consistent with the threat model; no model update is needed.
- Abuse-case coverage supports §14.6–§14.7 lease expiry and premature GC: `crates/core/tests/stream_late_renewal.rs:186` asserts the exact-deadline failure, no publication and no later lease or fragment; `crates/core/tests/stream_late_renewal.rs:247` checks the one-millisecond-earlier successful round trip. `crates/dst/tests/network.rs:2273` checks the late-renewal error and absence of later writes, with publication checked at `crates/dst/tests/network.rs:1885` and `crates/dst/tests/network.rs:1953`. The fixed-seed sweep at `crates/dst/tests/network.rs:2302` requires timely success, an applied late renewal and GC-first refusal. No missing abuse-case test identified for this change.

Read-only review against the target's threat model, SECURITY.md and relevant ADRs. Frozen `gate-logs/C4-verify.log` records red without the fix and green with it; `gate-logs/C4-ci.log` records passing existing lease tests and new DST cases. No builds or tests were run during this review.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); 1 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P2 | No test exercises a late renewal at the partial-last-chunk call site, so a mutant that restores the stale clock there survives every core and DST test. | crates/core/src/write.rs:898 | check-advisory-adversary |
| HUMAN | P2 | Confirm the brief's prior-art disposition \(no superseding or rejected work on the affected paths\) against merged and closed history. | brief.md:88 | check-review \(T5 Judgment\) |
| IMPL | P3 | The new DST comment says the buffered PUT holds "sixteen" leases at the brink renewal; it actually holds 24. | crates/dst/tests/network.rs:2260 | check-advisory-adversary |
| IMPL | P3 | The doc of brink\(\) says delays of up to 60 ms and 40 ms, but the code draws 0..=80 and 0..=160. | crates/dst/tests/network.rs:2017 | build-notes |

Proposed follow-up issues (IMPL P3):

* Fix buffered brink lease count in network.rs comment \(sixteen -&gt; 24\)
* Correct brink\(\) delay ranges in network.rs doc comment

Notes: The \[human\] §6 item asking the brief to require an applied late renewal \(at &gt;= deadline\) in the streaming simulation is already resolved. The current brief requires it, and the patch's fixed-seed sweep fails unless an applied late renewal occurs \(28 of 64 seeds\); the reviewer and the adversary confirm the leg goes red without the fix. It is therefore not listed and can be ticked. The reviewer's local full xtask ci rerun failed only because the snapshot omits the .github/advisory-db gitlink; the frozen gate passed, and the patch does not touch that gitlink. C5 mutation testing is still pending for the settled round. The partial-tail test gap is the kind of thing it should catch. The Validation row's conservative abort-policy note matches the brief's scope and is not an objection.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm the affected-path prior-art disposition against merged and closed/rejected work — the brief records a search, but the supplied target has one snapshot commit, no remote and no search-result evidence to independently settle superseding or rejected work; `brief.md:88`, `pdca-reviewer-1276-work/snapshot.log:6`.
- [ ] Validation — fitness-to-purpose — Accept the conservative streaming abort policy when the post-renewal observation reaches expiry, even if a timely batch acknowledgement was delayed — this aligns streaming with the buffered safety rule and preserves the stated scope; `crates/core/src/write.rs:743`, `docs/design/architecture/06-runtime-view.md:22`, `brief.md:76`.
- [ ] `crates/core/src/write.rs:898`: no test covers the new check at the second of the two call sites the patch changes, the one for a partial last chunk. The body at `crates/core/tests/stream_late_renewal.rs:44` is exactly three full chunks, and the simulation body is whole chunks with the late renewal at chunk 9, so every late renewal goes through `write.rs:887`. **Surviving mutant:** at the tail only, read the clock once (`let t = now_fn();`) and pass `move || t`, which restores the original defect there. All 869 `wyrd-core` tests and the 14 tests in the simulation's `network.rs` (20 seeds) still pass; I did not run the server crate against it. **Failing case it hides:** body `b"AAAABB"`, chunk size 4, renewal landing at `TTL`. With the mutant the upload commits and publishes; with the patch as written it is correctly refused. Running the existing at-the-deadline test on that body as well kills the mutant. The gate's "diff coverage 100%" does not show this gap, because it only records that the line ran, not that a late renewal reached it. The code is right today; this is a weak test, not a live bug.
- [ ] `crates/dst/tests/network.rs:2260`: the new comment says the buffered PUT holds "sixteen" leases at the brink renewal. It holds **24**. I counted the keys in every applied brink renewal of both fixed-seed sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. `lease_and_write` refills its window while the held chunk waits, so all 24 chunks are leased by then, as the existing doc of `BRINK_CHUNK` ("re-reads all the object's leases") already says. The "nine" is right. Comment only; no assertion depends on it.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **Require the streaming simulation to reach an applied late renewal.** `brief.md:58-61` asks for a seeded leg that never publishes after a late renewal, but does not require evidence that any renewal actually committed at or past its original deadline. This matters because the brief itself acknowledges GC's independent protection (`brief.md:14-18`): on the target, GC revokes expired leases by compare-and-swap before reclamation (`crates/custodian/src/gc.rs:2168-2176`), and the unchanged streaming path already aborts when renewal returns `Conflict` (`crates/core/src/write.rs:806-810`). A simulation where GC always wins, or every renewal lands early, can therefore pass before this fix. The buffered precedent explicitly distinguishes an applied late renewal from a GC-refused renewal and requires both outcomes to occur (`crates/dst/tests/network.rs:2127-2143`). Revise the brief to require at least one selected seed to record a successfully applied renewal with `at >= deadline`, then verify `LeaseLapsed`, no further chunk writes, and no publication; fail the simulation if that interleaving is never reached. Reusing the setup alone does not establish this coverage.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/write.rs:898`: no test covers the new check at the second of the two call sites the patch changes, the one for a partial last chunk. The body at `crates/core/tests/stream_late_renewal.rs:44` is exactly three full chunks, and the simulation body is whole chunks with the late renewal at chunk 9, so every late renewal goes through `write.rs:887`. **Surviving mutant:** at the tail only, read the clock once (`let t = now_fn();`) and pass `move || t`, which restores the original defect there. All 869 `wyrd-core` tests and the 14 tests in the simulation's `network.rs` (20 seeds) still pass; I did not run the server crate against it. **Failing case it hides:** body `b"AAAABB"`, chunk size 4, renewal landing at `TTL`. With the mutant the upload commits and publishes; with the patch as written it is correctly refused. Running the existing at-the-deadline test on that body as well kills the mutant. The gate's "diff coverage 100%" does not show this gap, because it only records that the line ran, not that a late renewal reached it. The code is right today; this is a weak test, not a live bug.; `crates/dst/tests/network.rs:2260`: the new comment says the buffered PUT holds "sixteen" leases at the brink renewal. It holds **24**. I counted the keys in every applied brink renewal of both fixed-seed sweeps: 24 in all 36 buffered renewals, 9 in all 44 streaming ones. `lease_and_write` refills its window while the held chunk waits, so all 24 chunks are leased by then, as the existing doc of `BRINK_CHUNK` ("re-reads all the object's leases") already says. The "nine" is right. Comment only; no assertion depends on it.. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-27

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 1 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
