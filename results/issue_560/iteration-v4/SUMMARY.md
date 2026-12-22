# Result — issue 560 / buffered-put-lease-keepalive

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a buffered PUT whose data phase takes longer than the lease TTL always fails, and
  a retry fails the same way. The buffered write paths stamp every chunk's pending lease once,
  at `now + ttl`, write all fragments, then commit with a lease-conditional create (#490) that
  is evaluated at the commit instant. Nothing extends the leases in between, so any data phase
  past the TTL commits over a lapsed lease and answers `Conflict`, even while the writer is
  making steady progress. The three buffered paths on `origin/main @ 6f1e868`:
  - `wyrd_core::write::write_new_object` (`crates/core/src/write.rs:418-447`): `intent` at
    `:433` stamps `now_fn() + lease_ttl_millis` once; `write_fragments` at `:434`; commit at
    `now_fn()` at `:435-443`. It backs the `wyrd put` CLI (`crates/server/src/cli/store.rs:182`,
    `cli/put_get.rs:109`; CLI TTL 60 s, `crates/server/src/cli.rs:110`).
  - `wyrd_core::write::write_new_object_placed` (`write.rs:485-515`): the same sequence.
  - `Gateway::put_object` (`crates/server/src/lib.rs:295-318`): stamps
    `now_millis() + self.lease_ttl_millis` once at `:301-302`, writes at `:303`, commits through
    `commit_written` (TTL 30 s, `lib.rs:123`).

  The streaming path does not have this defect, within a bounded cadence. `lease_write_chunk`
  (`write.rs:570-633`) renews the in-flight leases to `now + TTL` at the first chunk that
  arrives at or after `renew_at` (`:595`), then sets `renew_at` half a TTL out (`:617`). It
  refuses to revive a lapsed lease (`metadata/pending.rs:240-242`). So chunks that arrive
  **less than TTL/2 apart** always keep their leases, and a stall of **TTL or more** always
  lapses them. Between those two bounds a lapse is possible: with TTL = 100, chunks at 0, 49
  and 100 renew nothing at 49 and find the first lease expired at 100. (The function's doc
  comment, "a stall longer than the TTL between two chunks still lapses", states only the
  second bound.)
  **What counts as progress.** A progress point is **a chunk becoming fully written** (all of
  its fragments acknowledged), the unit the streaming path renews at. The buffered paths write
  every fragment of every chunk at once (`write_fragments`, `write.rs:238-260`,
  `try_join_all`), so a chunk is done when its last fragment is.
- Success criterion: a buffered create through `write::write_new_object` **and**
  `write::write_new_object_placed`, with a data phase that runs past the TTL while making
  progress (logical time advances by **≤ TTL/4 per progress point**, total **≥ 2 × TTL**),
  returns `CommitOutcome::Committed`. The key resolves, the object reads back byte-identical,
  and its pending entries are released. RED on `origin/main` (both answer `Conflict`), GREEN
  with the fix. The three existing tests in `crates/core/tests/buffered_lease_lapse.rs` pass
  **unmodified**: a stall past the TTL with no progress still answers `Ok(Conflict)`, publishes
  nothing, and leaves the pending entries for the sweep.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: make every buffered PUT path keep its pending leases live across its data phase
  under the invariant above: `write::write_new_object`, `write::write_new_object_placed`, and
  `Gateway::put_object`. Keep the public signatures of `write_new_object` /
  `write_new_object_placed` as they are on `origin/main`: the CLI, about 20 test files and the
  binding test call them. If they must change, the new test will not compile on C4-verify's red
  leg (scored UNVERIFIABLE), so say so in `build-notes.md`. A stall past the TTL keeps its
  current answer, `Ok(CommitOutcome::Conflict)` from the core helpers, and nothing is
  published. /
  out of scope: the streaming path's behaviour (`stream_write_data`, `lease_write_chunk`): it
  may be reused but must not change; multipart (its own renewal protocol in
  `crates/core/src/multipart/`); the TTL values; making `Gateway`'s clock or TTL injectable for
  tests; the custodian sweep; **a single chunk whose own fragment writes take TTL/2 or longer**
  (e.g. one RS(6,3) chunk, the gateway default at `crates/server/src/lib.rs:57-58`, whose nine
  fragment acknowledgments trickle in slowly). Progress inside one chunk is not a progress
  point on any path, streaming included. Making it one would change the streaming rule, which
  this brief keeps fixed. If the reviewer or Do thinks that case matters, it is a follow-up
  issue raised at sign-off, not part of this fix.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.0% — 208 of 219 instrumentable changed lines executed (floor 80%); 219 of 629 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.61s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The buffered-PUT lease keepalive fix for #560 meets its red→green criterion, but one commit-boundary regression-test gap remains.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The progressing-write and stalled-write outcomes are falsifiable, with explicit cadence and single-chunk exclusions; `brief.md:35`, `brief.md:97`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production patch while retaining the new test reproduced all six assertion failures, including both required create paths; `reviewer-red.log:241`, `gate-logs/C4-verify.log:35`. |
| C3 Change | PASS | All three buffered entry points reach the shared lease lifecycle without changing the existing public helper signatures; `crates/core/src/write.rs:539`, `crates/core/src/write.rs:611`, `crates/server/src/lib.rs:313`. |
| C4 Verification (red→green) | PASS | Restoring the patch passed 13 core, two gateway and 12 network-DST tests independently; full CI and 95% instrumentable diff coverage are supported by frozen logs; `reviewer-green.log:22`, `reviewer-gateway.log:180`, `reviewer-dst.log:259`, `gate-logs/C4-ci.log:6007`, `gate-logs/C4-diff-cov.log:1388`. |
| C5 Causal adequacy | PASS | Missing renewal is addressed at completed-chunk progress, and renewal crossing the prior expiry cannot authorize buffered publication; the seeded GC race exercises both timely and late outcomes; `crates/core/src/write.rs:493`, `crates/core/src/write.rs:730`, `crates/dst/tests/network.rs:2065`. |
| T1 Structure | PASS | Lease ownership remains local to each write and behind the existing narrow metadata/chunk-store traits, with no background renewal task or second clock; `crates/core/src/write.rs:461`, `crates/core/src/write.rs:668`. |
| T2 Shape | PASS | The shared lifecycle and its concurrency/latency contract are documented in the living architecture; formatting, changed-file spelling, docs lint and whitespace checks passed independently; `docs/design/architecture/06-runtime-view.md:22`, `reviewer-evidence-summary.log:30`. |
| T3 Runtime | NEEDS-HUMAN | Accept the eight-chunk window's latency cost for buffered callers — a 158-chunk, 20-ms asynchronous-ack fixture measured medians of 75.47 ms before versus 499.39 ms with the helper; this is a tradeoff measurement, not production throughput; `crates/core/src/write.rs:419`, `reviewer-probes.log:110`. |
| T4 Contribution | FAIL | The required deep review still has one unresolved commit-boundary test finding, independently confirmed below; affected-path prior art is checked, and contribution-artifact auditing is N/A until publish; `gate-logs/T4-batch-review.log:13`, `reviewer-prior-art.md:3`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Add regression coverage for expiry after the final progress check — both existing stall tests now exit before the commit clock read, leaving the helper's fresh-commit-time contract unprotected; `crates/core/tests/buffered_lease_lapse.rs:49`, `crates/core/src/write.rs:539`, `reviewer-probes.log:114`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept completed chunks as the required progress unit and the excluded slow-single-chunk case for the intended workloads — passing timing and GC tests cannot decide that product boundary; `brief.md:31`, `brief.md:97`, `docs/design/architecture/06-runtime-view.md:22`. |

**One builder-fixable concern remains: preserve the buffered commit-instant regression.** The new data-phase check consumes the second clock reading at `crates/core/src/write.rs:492`. The old tests' clock returns expiry on that reading, so renewal refuses and the helpers return before `commit_create` at `crates/core/src/write.rs:544` / `:616`. This agrees with the frozen batch-review finding; it is a coverage loss, not an observed faulty publication.

An isolated copy of the existing tests, instrumented outside the target, recorded exactly two clock reads for both stalled cases (`reviewer-probes.log:114`). With readings `0, 0, TTL`, both helpers reached the third reading and correctly returned Conflict (`reviewer-commit-gap.log:5`). Add equivalent permanent cases for plain and placed creates, plus the just-before-expiry boundary, asserting no publication and retained pending entries on refusal. Keep the existing stall tests unmodified, as the brief requires. T4 and T5 above describe this same concern, not two defects.

**The correctness evidence is substantially stronger than in earlier rounds.** Independent runs covered the six new binding tests, three unchanged buffered lapse tests, four streaming renewal tests, two gateway wall-clock tests, and all 12 network tests with `RUSTFLAGS='--cfg madsim' MADSIM_TEST_SEED=0 MADSIM_TEST_NUM=16`. The network suite includes its own fixed 64-seed brink campaign. It checks actual GC fragment deletion before late renewal and server-received writes landing after refusal (`crates/dst/tests/network.rs:2010`, `:2065`). The gateway tests use reduced private TTLs and one-fragment chunks; RS(6,3) concurrency is exercised by DST. No unmet external dependency is declared or needed for these runs.

The full instance-scoped CI/coverage/feature wrappers were adjudicated from their frozen logs, rather than claimed as independently rerun. `C4-ci` reports successful lint/build/tests/dependency checks/DST (`gate-logs/C4-ci.log:6007`); `host-tikv` shows real feature compilation (`gate-logs/host-tikv.log:213`). Diff coverage is 208/219 instrumentable changed lines, with 410 other changed production lines unscored (`gate-logs/C4-diff-cov.log:1364`). `C5-mutants` remains pending for the settled round; no mutation result is claimed. **T4-contribution: N/A** — the description is intentionally absent at Check and its substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`).

**Prior art and target grounding are settled for this review.** Every patch hunk reverses cleanly against the supplied disposable target; it is not stale (`reviewer-target.log:1`). Merged history was queried by each affected path, and actual file lists for all 28 closed-unmerged PRs were inspected. The relevant predecessor is [PR #565](https://github.com/getwyrd/wyrd/pull/565); the only overlapping unmerged work, [PR #647](https://github.com/getwyrd/wyrd/pull/647), concerns segmented maps, not this renewal fix (`reviewer-prior-art.md:11`). Repository citations resolve inside `$PDCA_TARGET`; evidence citations resolve in this review directory. The target patch was restored, and the probes did not alter its source. No `INTEGRATION.md` was supplied in the target (`reviewer-target.log:5`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 560 (buffered-put-lease-keepalive), round 4

Scope: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Every `path:line` below is on `$PDCA_TARGET`, with the patch applied. Each probe ran on a throwaway copy of the target. `$PDCA_SCRATCH` was read-only in this sandbox, so the copies went under `$TMPDIR` and were deleted afterwards.

## Findings

- NEEDS-HUMAN [impl] — **The T4 blocking finding is real: no test checks the buffered helpers' commit-instant lease check (#490) any more.** I replaced the commit-instant `now_fn()` with `0` at `crates/core/src/write.rs:551` and `:623`. That is exactly the #490 regression: the commit is judged at the stamp instant. The mutant **survives every test**: 747/747 `wyrd-core`, 652/652 `wyrd-server`, and 12/12 `wyrd-dst --test network` (madsim, default seed; the network suite includes the three new property-9 tests).
  - **Why.** `stalling_clock` (`crates/core/tests/buffered_lease_lapse.rs:49`) returns 0 on the first read and `commit_at` on every later read. The second read is now the progress-point read at `write.rs:492`, not the commit. So both `stalled_buffered_*` tests are refused by `renew_pending` inside `lease_and_write` (`write.rs:493`), and `commit_create` never runs. `stalled_buffered_create_stops_at_the_lapsed_lease_and_fails_closed` (`buffered_lease_renewal.rs:297`) is refused at the same point.
  - **The check still matters.** Any delay between the last progress point and the commit-instant read is protected only by this check. In the CLI path the only step in between is the guard reads. In the gateway, `commit_written` first runs `NamePin::read`, `prior()` and the `inode_alloc::allocate` CAS loop (`crates/server/src/lib.rs:396-426`).
  - **Concrete failing case.** A one-chunk `write::write_new_object` whose clock returns `0, 0, TTL` (lease, progress point with renewal not yet due, commit). With the patch it answers `Conflict`; under the mutant it answers `Committed` and publishes at the expiry instant. I ran both.
  - **Fix.** Add that case for both helpers to `crates/core/tests/buffered_lease_renewal.rs`. The brief requires `buffered_lease_lapse.rs` to stay unmodified.
  - **Unwarranted claim.** `brief.md:40-42` ("the three existing tests … pass unmodified") is met to the letter, but those tests now pass for a different reason. Their own header (`buffered_lease_lapse.rs:5-13`, "read it twice … again at the commit point") no longer describes what they test.
- NEEDS-HUMAN [human] — **The "one lease-keeping rule" is shared code, but buffered and streaming PUTs now behave differently, and there is no tracking issue.** The streaming path passes `|| now_millis` as the re-read (`crates/core/src/write.rs:789`), so its late-renewal check can never fire. The code says it "does not catch a late renewal yet" (`write.rs:664`, `:788`), and `06-runtime-view.md` says the same in §6.
  - **The case.** A streaming renewal judged live whose batch lands at or past the earliest expiry is accepted. The same timing on a buffered PUT fails closed (`write.rs:730`). Under `ExpiredPendingPolicy::Reclaim` this is the publish-over-deleted-fragments interleaving the iteration-3 carry-forward describes.
  - **Why this is a human decision.** The brief forbids changing the streaming path, so this can't be fixed in this PR. The exposure predates the patch, but the patch now names the gap in code without a reference. Per the rubric's reviewer protocol, decide whether to file a follow-up issue and put `// deferred: #N` on the "not yet" note.
- Informational, not blocking: the claim at `write.rs:446-447`, "less than half a TTL apart keeps every lease live … however long that runs", is slightly too strong. It also needs the renewal to land before the earliest lease's expiry. When gaps approach TTL/2, a renewal can come due with almost no time left: `chunks_just_under_half_a_ttl_apart_keep_their_leases` (`buffered_lease_renewal.rs:275`) renews with 2 ms left at its fourth chunk, on zero-latency metadata. Such a renewal fails closed at `write.rs:730`, which is the safe direction. My probe charging 1 ms per metadata `get` across the whole write still committed, because the renewal's own time shifts later completions. A reword is optional; no rebuild is needed for this.

## Refutation attempts that failed

- **Red→green.** I re-ran it myself. With the base `write.rs` and the new test file, all 6 `buffered_lease_renewal` tests fail (`Conflict` and put counts 8 vs 1/2), as `gate-logs/C4-verify.log` shows. With the patch all 6 pass, and `buffered_lease_lapse` passes 3/3 both ways. The tests drive the production helpers over real redb and `FsChunkStore`. The gateway tests drive the real `Gateway::put_object`, and `pending == BUFFERED_WRITE_WINDOW` proves it runs the shared `lease_and_write`, not a copy.
- **Earliest-expiry tracking.** Mutant: `self.lapses_at = expiry` instead of `.min(expiry)` (`write.rs:761`). It survives all core tests, because every core late-renewal case leases all chunks at t=0. The DST brink leg kills it (`crates/dst/tests/network.rs:1822`, two tests fail), and `cargo xtask ci` runs that leg.
- **Streaming behaviour unchanged.** `renew_if_due(.., || now_millis)` cannot fire: a successful `renew_pending` has already proved every stored expiry is greater than `now_millis`, and `lapses_at` is the minimum of those expiries. The encode → `put_pending` → fan-out order and the `LeaseLapsed` error are preserved.
- **Clock-sampling race against GC.** `reconcile` takes `now_millis` per pass, before it reads any entry (`crates/custodian/src/gc.rs:493`). So on one clock, a re-read short of `lapses_at` does prove that GC could not yet classify any lease as expired.
- **Missed callers.** No production code outside the three named paths calls `intent` + `write_fragments`. Only benches and custodian tests do. The CLI (`cli/put_get.rs:109`, `cli/store.rs:182`) goes through `write_new_object`.
- **Error ordering.** A renewal that fails with an unknown result is returned as `Err` and never reported as a clean `Conflict` (rubric, *Transactions*).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/write.rs:539` and `crates/core/src/write.rs:611`: the new renewal-refusal returns bypass the commit-time clock regression coverage. `stalling_clock` (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on its second read, which now occurs at the progress check (`crates/core/src/write.rs:492`). Both existing stalled-create tests therefore return before `commit_create`; they no longer detect either helper passing an earlier timestamp to that call. Add companion tests for both helpers with a one-chunk write whose clock stays at zero through the lease and final progress check, then reaches the expiry only at the commit read. Assert `Conflict`, no published key, and retained pending entries, plus a successful expiry-minus-one boundary. Keep the existing tests unchanged. This confirms the frozen T4 batch-review finding against the target source; it is a coverage regression, not an observed production failure.

No additional introduced correctness bugs or actionable reuse/simplification findings identified. Validation relied on source inspection and frozen gate evidence; no builds or tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: bulk fragments, metadata/namespace, commit authority and pending leases (§14.1); boundaries: gateway/client → D servers and zonal metadata, with custodian reclamation (§14.2).

- NEEDS-HUMAN [impl] — **Restore abuse-case coverage of expiry at the commit instant.** The new progress-point clock read and refusal at `crates/core/src/write.rs:492` make both existing stalled-create tests stop before `commit_create`: their clock (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on every read after the lease stamp. Consequently, those tests no longer protect the separate commit-time readings at `crates/core/src/write.rs:551` and `crates/core/src/write.rs:623`. Add companion cases for both buffered helpers where leases remain live through the final progress check but expire before the commit-time reading; assert `Conflict`, no namespace publication, and retained pending entries. Keep the existing stall tests unchanged. This is a coverage regression, not an observed fail-open implementation; the frozen T4 review independently identifies it. **Threat model:** §14.5 “Premature GC of a still-referenced fragment” and “Torn write / half-commit observable”; §§14.6–14.7 lease-expiry/atomicity abuse cases (ADR-0009, ADR-0011, ADR-0015).

No additional defence weakening found. Reviewed source and frozen gate evidence only; no builds or tests were run. The supplied CI log records passing renewal, delayed-renewal/GC and late-server-write regressions.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 1 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 3 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | No test still exercises the buffered helpers' commit-instant lease check \(#490\), so the gating T4 review is red. | crates/core/src/write.rs:551 | T4-batch-review \(gating\); reviewer T4/T5; advisory adversary, code-review and security-review |
| HUMAN | P2 | Accept the eight-chunk buffered write window's latency cost: 75.47 ms vs 499.39 ms median on a 158-chunk, 20-ms-ack fixture. | crates/core/src/write.rs:419 | reviewer T3 Runtime \(also deferred §6 'chunk-by-chunk throughput trade-off'\) |
| HUMAN | P2 | Buffered PUTs re-check a late renewal and fail closed, but streaming passes \`// now\_millis\`, so its re-check never fires, and the 'not yet' note has no tracking issue. | crates/core/src/write.rs:789 | advisory adversary; build-notes sign-off item 1; deferred §6 scope decision |
| HUMAN | P2 | The brief's claim that the fix repairs \`wyrd put\` is wrong: both CLI callers pass a frozen clock, and only Gateway::put\_object runs with a moving clock. | crates/server/src/cli/store.rs:197 | deferred §6 \(HUMAN, earlier rounds\) |
| IMPL | P3 | The doc claim that chunks less than half a TTL apart keep leases live 'however long that runs' also assumes the renewal lands before the earliest expiry. | crates/core/src/write.rs:446 | advisory adversary \(informational\) |
| IMPL | P3 | commit\_create/live\_lease\_guards judge leases at the commit's pre-read instant, and the commit batch can land later. | crates/core/src/metadata/pending.rs:264 | build-notes sign-off item 2 |
| IMPL | P3 | Buffered fragment writes carry no deadline, so a GC pass that sees a partially landed chunk can retire its entry and leave later-landing fragments with no evidence. | crates/core/src/write.rs:278 | build-notes sign-off item 3 |

Proposed follow-up issues (IMPL P3):

* Reword lease\_and\_write liveness doc to note the renewal must land before the earliest expiry
* Commit-time lease guard can apply after lease expiry \(stale pre-read instant\)
* Late buffered fragment writes can outlive a GC pass that retired their pending entry \(#638 write deadlines\)

Notes: The success criterion holds: the six binding tests are red→green on both helpers, the three buffered\_lease\_lapse tests pass unmodified, and CI, DST and diff coverage are green. The only rebuild driver is the commit-instant coverage gap; every source describes the same concern, and the fix is to add tests to buffered\_lease\_renewal.rs only \(clock 0,0,TTL plus an expiry-minus-one boundary\). Note that buffered\_lease\_lapse.rs's header no longer describes what those tests exercise, but the brief forbids modifying that file. The two plan-level §6 items \(streaming liveness band, fragment vs chunk progress\) are already resolved in the revised brief and are not re-raised. The deferred concurrent fan-out concern appears mitigated by the eight-chunk window, at the latency cost listed above. The §6 item 'A new doc claim is false for the gateway' has no detail in these documents and needs the human to check it against iteration logs. C5 mutants is still pending for the settled round.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Accept the eight-chunk window's latency cost for buffered callers — a 158-chunk, 20-ms asynchronous-ack fixture measured medians of 75.47 ms before versus 499.39 ms with the helper; this is a tradeoff measurement, not production throughput; `crates/core/src/write.rs:419`, `reviewer-probes.log:110`.
- [ ] T5 Judgment — Add regression coverage for expiry after the final progress check — both existing stall tests now exit before the commit clock read, leaving the helper's fresh-commit-time contract unprotected; `crates/core/tests/buffered_lease_lapse.rs:49`, `crates/core/src/write.rs:539`, `reviewer-probes.log:114`.
- [ ] Validation — fitness-to-purpose — Accept completed chunks as the required progress unit and the excluded slow-single-chunk case for the intended workloads — passing timing and GC tests cannot decide that product boundary; `brief.md:31`, `brief.md:97`, `docs/design/architecture/06-runtime-view.md:22`.
- [ ] **The T4 blocking finding is real: no test checks the buffered helpers' commit-instant lease check (#490) any more.** I replaced the commit-instant `now_fn()` with `0` at `crates/core/src/write.rs:551` and `:623`. That is exactly the #490 regression: the commit is judged at the stamp instant. The mutant **survives every test**: 747/747 `wyrd-core`, 652/652 `wyrd-server`, and 12/12 `wyrd-dst --test network` (madsim, default seed; the network suite includes the three new property-9 tests).
- [ ] **The "one lease-keeping rule" is shared code, but buffered and streaming PUTs now behave differently, and there is no tracking issue.** The streaming path passes `|| now_millis` as the re-read (`crates/core/src/write.rs:789`), so its late-renewal check can never fire. The code says it "does not catch a late renewal yet" (`write.rs:664`, `:788`), and `06-runtime-view.md` says the same in §6.
- [ ] `crates/core/src/write.rs:539` and `crates/core/src/write.rs:611`: the new renewal-refusal returns bypass the commit-time clock regression coverage. `stalling_clock` (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on its second read, which now occurs at the progress check (`crates/core/src/write.rs:492`). Both existing stalled-create tests therefore return before `commit_create`; they no longer detect either helper passing an earlier timestamp to that call. Add companion tests for both helpers with a one-chunk write whose clock stays at zero through the lease and final progress check, then reaches the expiry only at the commit read. Assert `Conflict`, no published key, and retained pending entries, plus a successful expiry-minus-one boundary. Keep the existing tests unchanged. This confirms the frozen T4 batch-review finding against the target source; it is a coverage regression, not an observed production failure.
- [ ] **Restore abuse-case coverage of expiry at the commit instant.** The new progress-point clock read and refusal at `crates/core/src/write.rs:492` make both existing stalled-create tests stop before `commit_create`: their clock (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on every read after the lease stamp. Consequently, those tests no longer protect the separate commit-time readings at `crates/core/src/write.rs:551` and `crates/core/src/write.rs:623`. Add companion cases for both buffered helpers where leases remain live through the final progress check but expire before the commit-time reading; assert `Conflict`, no namespace publication, and retained pending entries. Keep the existing stall tests unchanged. This is a coverage regression, not an observed fail-open implementation; the frozen T4 review independently identifies it. **Threat model:** §14.5 “Premature GC of a still-referenced fragment” and “Torn write / half-commit observable”; §§14.6–14.7 lease-expiry/atomicity abuse cases (ADR-0009, ADR-0011, ADR-0015).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- [ ] The streaming peer does not satisfy the liveness guarantee attributed to it. `brief.md:22–24` says only a stall longer than the TTL between chunks lapses; `brief.md:44–56` then requires the same progress/liveness property on streaming and buffered paths while `brief.md:80–81` forbids changing streaming behavior. On the target, `crates/core/src/write.rs:595` renews only after the half-TTL threshold, and `:617` resets that threshold only after renewal. With TTL=100 and chunk writes at times 0, 49, and 100, the second write does not renew the first chunk; the third encounters its expired lease although neither inter-chunk gap reaches the TTL (`crates/core/src/metadata/pending.rs:240–242`). Revise the invariant to state the bounded progress cadence actually guaranteed, consistently with the success criterion's TTL/4 bound, rather than treating unchanged streaming as proof of unrestricted progress-based liveness.
- [ ] The proposed success test collapses fragment progress into chunk progress and can approve a fix that still fails the gateway's default durability scheme. `brief.md:35–38` advances time per fragment but tests only `EcScheme::None`; `brief.md:103–105` names the streaming helper as the peer. That helper renews before a chunk, then awaits all of that chunk's fragments without another renewal (`crates/core/src/write.rs:548–559`, `:595–627`). The gateway defaults to RS(6,3), i.e. nine fragments per chunk (`crates/server/src/lib.rs:57–58`; `crates/core/tests/write_fanout.rs:100`). A single chunk whose nine fragment acknowledgments arrive at TTL/4 intervals takes 2.25 TTL with the required steady fragment progress, yet the peer's renewal placement lets its lease expire. Reusing that placement can pass both proposed multi-chunk, single-fragment tests while leaving this case broken. Define whether a progress point means a fragment acknowledgment or a completed chunk. If fragment acknowledgments count, require a deterministic single-chunk RS(6,3) regression and clarify how that obligation coexists with leaving streaming unchanged; otherwise explicitly narrow the promised outcome to chunk-level progress.
- [ ] The brief's production-reach claim doesn't hold. Under Defect and Production reach, the brief says the core helpers "back the `wyrd put` CLI". But both CLI callers pass a frozen clock, `|| NOW_MILLIS` with `NOW_MILLIS = 0` (`crates/server/src/cli/store.rs:197`, `crates/server/src/cli/put_get.rs:124`; constant at `crates/server/src/cli.rs:109`). With stamp 0, expiry 60 000 and commit at 0, the lease check at commit can never fail, so `wyrd put` never had this defect. After the patch, renewal is never due on those paths (0 < 30 000), so they behave exactly as before. The only caller with a real clock is `Gateway::put_object`, whose own doc says it "serves the CLI demo and in-process callers, not the S3 front door" (`crates/server/src/lib.rs:287`). Its only non-test caller is `cmd_demo`, which writes 11 bytes (`crates/server/src/cli/demo.rs:17`). The DST callers also pin `|| 0` (`crates/dst/tests/network.rs:354`, `:412`). In short, the patch hardens a library property that no shipped path runs with a moving clock. That is worth having, but sign-off should not record it as fixing a user-visible `wyrd put` failure.
- [ ] With a real concurrent fan-out, the progress points the fix relies on may never arrive. `intent_and_write` starts every chunk's fragment writes at once (`crates/core/src/write.rs:310-314`), and the production gRPC fan-out places no client-side limit on in-flight puts (`crates/chunkstore-grpc/src/fanout.rs:159-169`). On a bandwidth-bound link the chunks share bandwidth and finish together near the end. Concrete case: a 158-chunk (158 MiB) `Gateway::put_object` at RS(6,3) is 1 422 concurrent puts. At about 4 MB/s its data phase takes about 40 s, and no chunk completes before the 30 s TTL. The first renewal then finds the original lease lapsed, and the PUT still answers `Conflict`. My scratch "lockstep" probe (every chunk in flight, first completion at 2×TTL) gets `Conflict` after 1 fragment. The brief's out-of-scope clause ("a single chunk whose own fragment writes take TTL/2 or longer") technically covers this, because with full fan-out every chunk's writes span the whole data phase. But the brief also says the test fixture "models a slow backend, which is how a real buffered PUT outruns its lease", and that is not accurate. `SlowChunks` (`crates/core/tests/buffered_lease_renewal.rs:62`) finishes each put on its first poll under `pollster`, so chunks complete one at a time, as on a backend that serializes writes. Capping in-flight chunks (e.g. `buffer_unordered(k)`) would make the guarantee reachable in production. That is a design and scope decision: raise it as a follow-up issue, not an in-PR fix.
- [ ] **The fix only changes behaviour on one production path, and that path's success case is untested.** Item 1 of the round-1 sign-off ("accept the unexercised slow-gateway timing boundary"), with new evidence.
- [ ] **Chunk-by-chunk writes are a throughput trade-off the brief did not ask for.**
- [ ] **A new doc claim is false for the gateway.**
- [ ] **Scope decision for the fix above.** The same stale-instant renewal was already on the streaming path before this patch: `write.rs:745` goes through the same `renew_if_due`. The commit guard has a twin of it, `live_lease_guards` at `crates/core/src/metadata/pending.rs:264-282`, which is older and which this diff does not touch. Fixing it inside the shared `InFlightLeases` keeps the brief's "one lease-keeping rule" (`brief.md:68-70`), but it changes streaming behaviour, which the brief puts out of scope (`brief.md:94`). Fixing it only in `lease_and_write` stays in scope but lets the two paths' rules drift. Decide which, and whether the commit-guard twin gets a decline-with-issue reference.
- [ ] **The brief overstates which production path this fixes, and the PR text should not repeat it.**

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the eight-chunk window's latency cost for buffered callers — a 158-chunk, 20-ms asynchronous-ack fixture measured medians of 75.47 ms before versus 499.39 ms with the helper; this is a tradeoff measurement, not production throughput; `crates/core/src/write.rs:419`, `reviewer-probes.log:110`.; T5 Judgment — Add regression coverage for expiry after the final progress check — both existing stall tests now exit before the commit clock read, leaving the helper's fresh-commit-time contract unprotected; `crates/core/tests/buffered_lease_lapse.rs:49`, `crates/core/src/write.rs:539`, `reviewer-probes.log:114`.; **The T4 blocking finding is real: no test checks the buffered helpers' commit-instant lease check (#490) any more.** I replaced the commit-instant `now_fn()` with `0` at `crates/core/src/write.rs:551` and `:623`. That is exactly the #490 regression: the commit is judged at the stamp instant. The mutant **survives every test**: 747/747 `wyrd-core`, 652/652 `wyrd-server`, and 12/12 `wyrd-dst --test network` (madsim, default seed; the network suite includes the three new property-9 tests).; `crates/core/src/write.rs:539` and `crates/core/src/write.rs:611`: the new renewal-refusal returns bypass the commit-time clock regression coverage. `stalling_clock` (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on its second read, which now occurs at the progress check (`crates/core/src/write.rs:492`). Both existing stalled-create tests therefore return before `commit_create`; they no longer detect either helper passing an earlier timestamp to that call. Add companion tests for both helpers with a one-chunk write whose clock stays at zero through the lease and final progress check, then reaches the expiry only at the commit read. Assert `Conflict`, no published key, and retained pending entries, plus a successful expiry-minus-one boundary. Keep the existing tests unchanged. This confirms the frozen T4 batch-review finding against the target source; it is a coverage regression, not an observed production failure.; **Restore abuse-case coverage of expiry at the commit instant.** The new progress-point clock read and refusal at `crates/core/src/write.rs:492` make both existing stalled-create tests stop before `commit_create`: their clock (`crates/core/tests/buffered_lease_lapse.rs:49`) returns the expiry on every read after the lease stamp. Consequently, those tests no longer protect the separate commit-time readings at `crates/core/src/write.rs:551` and `crates/core/src/write.rs:623`. Add companion cases for both buffered helpers where leases remain live through the final progress check but expire before the commit-time reading; assert `Conflict`, no namespace publication, and retained pending entries. Keep the existing stall tests unchanged. This is a coverage regression, not an observed fail-open implementation; the frozen T4 review independently identifies it. **Threat model:** §14.5 “Premature GC of a still-referenced fragment” and “Torn write / half-commit observable”; §§14.6–14.7 lease-expiry/atomicity abuse cases (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
