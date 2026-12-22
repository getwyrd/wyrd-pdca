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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 95.0% — 208 of 219 instrumentable changed lines executed (floor 80%); 219 of 633 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.71s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #560’s buffered PUT lease keepalive passes red→green, but its late-write reclamation coverage still needs builder work.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The progressing-write and stalled-write outcomes are falsifiable for both public helpers, with explicit progress and scope boundaries; `brief.md:35`, `brief.md:53`, `brief.md:87`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production patch makes both required slow creates return Conflict instead of Committed; all 10 new tests execute and fail, without a compilation failure; `reviewer-tests-red.log:55`, `reviewer-tests-red.log:62`. |
| C3 Change | PASS | All three buffered entry points reach the shared lease lifecycle without changing the existing helper signatures, and the living architecture covers the new operation; `crates/core/src/write.rs:540`, `crates/core/src/write.rs:612`, `crates/server/src/lib.rs:313`, `docs/design/architecture/06-runtime-view.md:22`. |
| C4 Verification (red→green) | PASS | Restoring the patch makes all 10 regression tests pass; 28 additional relevant tests and three scanners pass independently, while full CI, feature compilation and measured coverage are supported by frozen logs; `reviewer-tests-restored.log:17`, `reviewer-dst.log:259`, `gate-logs/C4-ci.log:6011`. |
| C5 Causal adequacy | PASS | The single-stamp cause is removed for progressing writes; late renewals and expiry at the commit reading fail closed, using the caller’s clock rather than a capability fallback; `crates/core/src/write.rs:494`, `crates/core/src/write.rs:733`, `crates/core/tests/buffered_lease_renewal.rs:602`. |
| T1 Structure | PASS | Lease policy remains in core behind MetadataStore and PlacementChunkStore, and the gateway delegates to it; the new write loop owns its futures without spawning detached production work; `crates/core/src/write.rs:463`, `crates/core/src/write.rs:476`, `crates/server/src/lib.rs:313`. |
| T2 Shape | PASS | Formatting, documentation lint and spelling pass independently; the new integration-test root forbids unsafe code and the architecture describes the concurrency and renewal boundaries; `reviewer-scanners.log:1`, `crates/core/tests/buffered_lease_renewal.rs:39`, `docs/design/architecture/06-runtime-view.md:22`. |
| T3 Runtime | NEEDS-HUMAN | Accept the eight-chunk window’s latency cost for buffered callers — a 158-chunk asynchronous 20-ms-ack fixture measured medians of 78.50 ms for the unbounded phase sequence versus 510.56 ms for the new helper; this measures a tradeoff, not production throughput; `crates/core/src/write.rs:431`, `reviewer-latency.log:30`. |
| T4 Contribution | FAIL | One frozen multi-pass finding remains substantiated by the target’s restricted reclamation fixture; affected-path prior art is independently settled, and contribution-artifact auditing is N/A until publish; `gate-logs/T4-batch-review.log:13`, `crates/dst/tests/network.rs:1720`, `reviewer-prior-art.log:43`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN [impl] | Exercise staggered late fragments while GC continues — stopping GC before parked writes land excludes pending-entry retirement between fragments, so the claimed late-write reclaimability remains unproved; `crates/dst/tests/network.rs:1234`, `crates/dst/tests/network.rs:1720`, `crates/dst/tests/network.rs:1894`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the bounded progress guarantee and measured latency tradeoff fit the intended buffered workloads — deployed performance is unmeasured and the reclamation interleaving in T5 remains unexercised; `brief.md:53`, `crates/core/src/write.rs:447`, `reviewer-latency.log:30`. |

The remaining builder concern is a test-fidelity gap, not an independently demonstrated production failure. The Gate fixture publishes every fragment of a parked chunk at the same scheduled instant (`crates/dst/tests/network.rs:1234`), stops concurrent GC at 1.5 TTLs (`crates/dst/tests/network.rs:1720`), and publishes parked chunks at 2 and 2.25 TTLs (`crates/dst/tests/network.rs:1715`). It explicitly asserts that GC ended before those writes landed (`crates/dst/tests/network.rs:2027`). Its final reclamation assertions therefore cover a controlled ordering that preserves the pending evidence.

That ordering omits a meaningful case: the real GC retires an expired chunk’s pending entry after reclaiming its visible fragments if none are recorded as still held (`crates/custodian/src/gc.rs:607`); a later fragment without pending or orphan evidence is conservatively retained (`crates/custodian/src/gc.rs:887`). Add a seeded companion scenario that lets different fragments of one abandoned chunk land on opposite sides of a continuing GC pass, confirms that this ordering actually occurred, and checks no publication plus durable reclamation evidence and eventual byte cleanup. The rubric requires faithful seeded coverage for the concurrent path (`AGENTS.md:203`). This independently supports the frozen T4 finding; it does not request successful publication of an out-of-scope stalled chunk or an unrelated GC redesign.

The independent verification supports the promised progress and refusal behavior:

- Ran `cargo test --offline -p wyrd-core --test buffered_lease_renewal` with tracked changes stashed and the new test retained: 10 failures, including both required Conflict-versus-Committed failures. After `git stash pop`, the same command passed all 10 (`reviewer-red-restore.log:2`, `reviewer-tests-restored.log:17`). The four commit-boundary cases use a clock-read sequence specific to the new lifecycle; their pre-fix failures are not evidence that the old helper lacked a fresh commit reading.
- Ran the unchanged `buffered_lease_lapse`, `stream_lease_lapse` and `stream_lease_renewal` suites: 3 + 5 + 4 passed (`reviewer-tests-green.log:184`, `reviewer-tests-green.log:211`, `reviewer-tests-green.log:221`). Both new core unit tests and both gateway wall-clock tests passed (`reviewer-core-unit.log:9`, `reviewer-gateway.log:180`). The gateway tests exercise shortened private TTLs, not a deployed 30-second upload.
- Ran `RUSTFLAGS='--cfg madsim' MADSIM_TEST_SEED=560 MADSIM_TEST_NUM=16 cargo test --offline -p wyrd-dst --test network`: 12 passed, including the built-in 64-seed brink sweep (`reviewer-dst.log:257`). These passing tests do not discharge the omitted T5 ordering. `cargo fmt --all -- --check`, documentation lint and `typos` also passed (`reviewer-scanners.log:1`).

The frozen gates provide additional, explicitly bounded evidence. Full `cargo xtask ci` reports success after its build, lint, test, dependency and DST stages (`gate-logs/C4-ci.log:6011`); the TiKV and server feature compilations finish successfully (`gate-logs/host-tikv.log:213`). Diff coverage reports 208/219 instrumentable changed lines executed, with 414 changed lines unscored (`gate-logs/C4-diff-cov.log:1392`). These full gates were adjudicated from their logs rather than independently rerun. `T4-contribution` is **N/A**: its artifacts are absent by design and its substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` is pending for the settled round, so this report claims no mutation-test result.

The prior-art question is settled by affected-path inspection. GitHub history was queried at the patch’s base for every affected path and the existing lapse test, and the changed-file lists of all 28 closed/unmerged PRs were inspected. Only #647 overlaps; its changes concern segmented maps and reads, and its closure requested a smaller split, not rejection of buffered renewal. There are no open PRs in the query results (`reviewer-prior-art.log:2`, `reviewer-prior-art.log:40`). The latency comparison uses five trials, in-memory redb, 158 single-fragment chunks and asynchronous 20-ms acknowledgements; its baseline calls the retained `intent` and unbounded `write_fragments` operations (`pdca-reviewer-560-latency/src/main.rs:30`, `reviewer-latency.log:30`).

All source citations above were checked against `$PDCA_TARGET`; artifact citations refer to this review directory. The disposable target is current for this patch, reverse-application checking succeeds, the stash is empty, and the supplied changes are restored (`reviewer-target.log:5`, `reviewer-target.log:17`). No target-state caveat or missing external tool dependency affects these verdicts. The unexercised reclamation schedule is recorded explicitly in T5 and Validation. This report is advisory and does not decide acceptance.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 560 / buffered-put-lease-keepalive

Scope: `patch.diff`, `brief.md`, `check-gates.json` and `gate-logs/`, grounded on `$PDCA_TARGET`. I ran probes and mutants on a throwaway copy of the target (`cargo test --offline`, wyrd-core and wyrd-server `--lib`). The copy has since been deleted.

- NEEDS-HUMAN [impl] — **Two safety-critical early returns are not covered by any test; removing either one lets a torn object be published.** The locations are `crates/core/src/write.rs:613-617` (the placed helper) and `crates/server/src/lib.rs:314-325` (the gateway). In both, I replaced the `if lease_and_write(..) != Committed { return .. }` check with `let _ = lease_and_write(..).await?;`.
  - With the placed mutant, every wyrd-core test binary still passed: `buffered_lease_renewal` 10/10, `buffered_lease_lapse` 3/3, `write::tests`, and all the others.
  - With the gateway mutant, all 89 `wyrd-server --lib` tests still passed, including both new #560 gateway tests.
  - **The concrete failing case** uses the existing `LateRenewal` fixture (`crates/core/tests/buffered_lease_renewal.rs:354-443`), sent through `write_new_object_placed` instead: 8 chunks a quarter TTL apart, with the first renewal landing TTL/2 late.
    - The real code answers `Conflict` after 2 puts and publishes nothing.
    - The mutant answers `Committed` and the key resolves, but the read fails with "committed chunk map references missing fragment". Six of the eight chunks were never written.
  - **Why no existing test sees it.** The stall tests use a renewal that is *refused*. A refused renewal leaves the leases lapsed, so the commit guard refuses on its own and the early return makes no difference. Only a renewal that *lands late* extends the leases far enough for the commit guard to pass. That case is tested only for the plain helper (`buffered_lease_renewal.rs:452`).
  - **Fix:**
    - Add a placed leg to `a_renewal_that_lands_at_the_deadline_stops_the_write`.
    - Add a gateway unit test beside `lib.rs:1656`. It needs a `MetadataStore` wrapper that sleeps in real time on the renewal batch until it lands past the test's shortened TTL. Assert `GatewayError::Conflict`, that `resolve` returns `None`, and that no fragment is written after the renewal.
- NEEDS-HUMAN [human] — **The patch does not deliver the brief's "less than TTL/2 apart keeps the leases" promise (`brief.md:56-60`) once a renewal takes any time at all.**
  - **Why:** a renewal comes due at the first progress point at or after the last stamp plus TTL/2 (`write.rs:736`, `:761`). It counts only if it lands before `lapses_at` (`write.rs:733`). So the time it has to land is `TTL − (now − last stamp)`, and that shrinks towards 0 when progress points fall just under TTL/2 apart in step with the first lease.
  - **Probe** (TTL 30 000; first chunk completes at 14 999, the next 14 999 later):
    - A renewal that lands 2 ms after it is issued gives `Conflict` after 2 puts. With 0 ms the write commits.
    - Gaps of 0.45 TTL with a 0.1 TTL renewal (3 s at the gateway's TTL) also give `Conflict`.
  - **The streaming path behaves differently.** It accepts the same inputs, because its renewal check passes `|| now_millis` (`write.rs:792`). So the paths share `InFlightLeases`, but they no longer accept the same writes, which is weaker than the "one lease-keeping rule" the brief asks for (`brief.md:68-70`).
  - **The patch narrows the promise in its docs** instead (`write.rs:652`, and "does not catch a late renewal yet" at `write.rs:667`). No tracking issue is cited for that gap.
  - **The hazard this check guards against only exists under `ExpiredPendingPolicy::Reclaim`** (`crates/custodian/src/gc.rs:553-556`). The deployed policy is `Defer`. So the deployed gateway pays a liveness cost at the boundary for a race it cannot hit.
  - The success criterion's cadence holds up: with TTL/4 gaps and a renewal taking TTL/4 − 1, the write still commits.
  - **Decision needed:** either accept the narrowed promise (and amend the issue/brief to match), or renew earlier. Renewing earlier changes the shared streaming rule, which the brief froze.
- NEEDS-HUMAN [human] — **The gating T4 blocker (`crates/dst/tests/network.rs:1720`) is real, but it cannot be closed honestly within this brief's scope.**
  - **How GC behaves:** under `Reclaim`, GC deletes a chunk's `pending:` entry once it has reclaimed the fragments its listing showed (`gc.rs:613-616`). `held()` (`gc.rs:1264-1268`) only counts fragments that were *listed*. A fragment that lands afterwards, with no mark and no lease, is kept forever with no record pointing at it (`gc.rs:889`).
  - **So the test the blocker asks for would go red because of GC, not this patch.** A test that lets GC run while one chunk's fragments land at different times would fail.
  - **The same race exists on `main`.** A stalled buffered write waits out its in-flight fragments while GC reclaims; a crashed client does the same.
  - **The custodian sweep is out of scope** (`brief.md:94-97`).
  - **What the builder can fix is wording that claims more than is true.** Two places say a late fragment is still covered by its lease: `docs/design/architecture/06-runtime-view.md:22` ("the lease left behind is what lets GC reclaim it") and `network.rs:1685-1687` / `:2007` ("still evidenced by its chunk's lease"). Both hold only until GC deletes that lease.
  - **Recommendation:**
    - Decline the T4 finding with a reference to a new issue: GC needs a late-write deadline for `pending:` entries, like `LATE_WRITE_DEADLINE_MILLIS` for marks.
    - Fix the wording.
  - Another Do round aimed at T4 as written would either reach into the custodian or keep failing.
- NEEDS-HUMAN [impl] — **Two CLI comments are now wrong.** `crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` say "Both clock reads return the CLI's fixed logical zero". `write_new_object` now reads the clock once per chunk lease (`write.rs:483`), once per completed chunk (`:494`), and again at the commit. Behaviour is unchanged, because a clock fixed at 0 never reaches `renew_at`; only the comment needs updating.
- Production reach (context for sign-off, not a defect). The CLI passes `|| NOW_MILLIS` (`store.rs:197`, `put_get.rs:124`), so #560 could never happen through `wyrd put`. On that path the fix changes only latency, through the 8-chunk window. The brief's "Production reach" (`brief.md:115-117`) therefore overstates what the core helpers reach. The one production path whose behaviour actually changes is `Gateway::put_object`: the CLI-demo / in-process buffered PUT, not the S3 front door (`lib.rs:295`).
- Evidence audit of `check-gates.json` C4-verify ("10 test(s) ran red"):
  - **Four tests are genuine #560 reproductions:** `slow_buffered_create…`, `slow_buffered_placed…`, `chunks_just_under_half…` and `…lands_just_before_the_deadline…`. They drive the production helpers over a real `FsChunkStore` and redb, not a copy, and they are sound.
  - **Two are red because of the new early stop, not the defect.** `stalled…` fails on puts 8 vs 1, and `…lands_at_the_deadline…` on puts 8 vs 2.
  - **The four commit-instant tests are red on `main` only because of how their clock fixture works.** `commit_instant_clock` (`buffered_lease_renewal.rs:527`) switches value on its *third* read, and `main` reads the clock only twice. So on `main` no lease ever lapsed at the commit, and `main`'s #490 check is correct.
    - These tests are valid guards for the patched code: they catch a mutant that commits at time 0.
    - They are not red→green evidence.
    - Their `reads == 3` assertions (`:612`, `:653`) will break on any change to how many times the clock is read.
- Pre-existing, not filed as a finding. The commit's lease guard (`crates/core/src/metadata/ops.rs:59`, `pending.rs:264-281`) reads `now` before its reads and batch, the same late-landing shape as the renewal, and a publication cannot be undone. The patch makes this less likely by leaving more than TTL/2 of margin at the last progress point. It also only matters under `Reclaim`.
- Refutation attempts that failed:
  - **The streaming path behaves exactly as before.** The order of encode, `put_pending` and write, the `renew_at` arming, and the `LeaseLapsed` payload are all unchanged. Its `|| now_millis` check cannot fire, because `lapses_at` is the true minimum expiry, which `renew_pending` has just checked.
  - **`lapses_at` is tracked correctly** across renewals and new leases (`write.rs:737`, `:764`).
  - **The `>=` at the deadline matches the sweep's `expiry <= now`.**
  - **No single-stamp buffered path remains in production code.** Only the bench and custodian tests call `intent` / `write_fragments`.
  - **A renewal store error comes back as `Err`, never as a clean `Conflict`.**
  - **The new DST and gateway tests ran green in C4-ci** (`gate-logs/C4-ci.log:3328`, `:3332`, `:5964-5968`).

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/dst/tests/network.rs:1720`: The new late-write reclamation test excludes the overlap it needs to cover. GC stops at 1.5 TTL, before parked writes publish at 2 or 2.25 TTL; each parked chunk's fragments share one publication time (`crates/dst/tests/network.rs:1234`). The reclamation assertions then run another GC pass only after every write has landed (`crates/dst/tests/network.rs:1907`). This cannot detect GC reclaiming early fragments and retiring their chunk's pending entry before remaining fragments arrive, leaving those late bytes without reclamation evidence. Add a seeded case with staggered fragment publications within a chunk and GC active through the late arrivals; assert no object publication and that every late fragment remains evidenced or is reclaimed. This confirms the test gap recorded in the frozen T4 review; it is not an independently reproduced production failure.

No additional production correctness defects or reuse, simplification, or efficiency findings identified. Reviewed the target source and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk fragments, metadata/namespace, commit authority and pending leases; boundaries: gateway/thick client ↔ D servers and metadata authority, and custodian ↔ metadata/D-server reclamation (§§14.1–14.2).

- NEEDS-HUMAN [impl] — **Missing abuse-case coverage for reclamation racing late fragment publication after renewal refusal.** `crates/dst/tests/network.rs:1720` stops GC before parked writes publish, and `crates/dst/tests/network.rs:1234` schedules every fragment of a parked chunk at the same instant. The reclaimability assertion at `crates/dst/tests/network.rs:1894` therefore excludes GC running between partial publication and the remaining fragments landing. This matters for the new return-and-drop path at `crates/core/src/write.rs:495`: accepted remote writes can continue after cancellation (`crates/chunkstore-grpc/src/server.rs:78`), while GC retires a chunk's pending entry after reclaiming its visible fragments (`crates/custodian/src/gc.rs:613`). Add seeded coverage with staggered fragment publication and GC continuing across refusal and late completion; require no object publication and reclamation evidence plus eventual collection for every late fragment. Scope this finding to the new cancellation path's missing test, not a proven new GC implementation defect. The frozen T4 review independently identifies this gap. **Threat model:** §14.5 “Torn write / half-commit observable” (failed-write chunks remain collectable), and §§14.6–14.7 interrupted-write/GC abuse cases (ADR-0009, ADR-0011, ADR-0015).

No additional defence weakening identified. Reading-only review; frozen gate evidence reports the lease-regression and network DST suites passing. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

**Would:** rebuild — 3 IMPL P0-P2 finding\(s\); gating gate red: T4 batched multi-pass rubric review \(3x codex, union, triaged\); 5 HUMAN finding\(s\) held for the handover.  
**Today's rule (auto-iterate, as `pdca flow` applies it) decides:** rebuild.  
**Success criterion met (model's view):** yes.

| Type | Prio | Finding | Where | Source |
|---|---|---|---|---|
| IMPL | P0 | The gating T4 review's one blocking finding: the DST late-write reclamation test stops GC before parked writes land and publishes each chunk's fragments together, so it never covers GC retiring a chunk's pending entry between staggered fragment arrivals. | crates/dst/tests/network.rs:1720 | T4 batched multi-pass rubric review \(gate\); reviewer T5 Judgment; advisory code-review; advisory security-review |
| IMPL | P1 | No test covers the early returns after a non-Committed lease\_and\_write in the placed helper and in the gateway; replacing either with \`let \_ =\` publishes a torn object, and every test still passes. | crates/core/src/write.rs:613-617 | advisory adversary |
| HUMAN | P1 | The T4 blocker cannot be closed within this brief: the requested staggered-fragment test would go red because of a pre-existing custodian GC race, and the custodian sweep is out of scope, so someone must decide whether to decline it with a follow-up issue or widen scope. | crates/custodian/src/gc.rs:613 | advisory adversary |
| IMPL | P2 | Docs and test comments claim a late fragment stays covered by its chunk's lease, but that holds only until GC deletes the lease. | docs/design/architecture/06-runtime-view.md:22 | advisory adversary |
| HUMAN | P2 | Once a renewal takes any time, the 'progress points less than TTL/2 apart keep leases' promise no longer holds, and the buffered and streaming paths now accept different writes. | crates/core/src/write.rs:733 | advisory adversary; deferred HUMAN \(one lease-keeping rule diverges, no tracking issue\); build-notes sign-off item 2 |
| HUMAN | P2 | Accept the latency cost of the eight-chunk window: 78.50 ms versus 510.56 ms median on a 158-chunk 20-ms-ack fixture. | crates/core/src/write.rs:431 | reviewer T3 Runtime; deferred HUMAN \(chunk-by-chunk throughput trade-off\) |
| HUMAN | P2 | The brief, and possibly the PR text, overstate production reach: \`wyrd put\` passes a frozen clock and never had the defect, so the only moving-clock path the patch changes is Gateway::put\_object \(CLI demo and in-process callers, not S3\). | crates/server/src/cli/store.rs:197 | deferred HUMAN \(earlier rounds\); advisory adversary |
| IMPL | P3 | Two CLI comments still say both clock reads return the fixed logical zero, but write\_new\_object now reads the clock per chunk lease, per completed chunk and at commit. | crates/server/src/cli/store.rs:191 | advisory adversary |
| IMPL | P3 | The commit-time lease guard reads \`now\` before its reads and batch, so a commit can apply after expiry; this is pre-existing and untouched by the diff. | crates/core/src/metadata/pending.rs:264-282 | deferred HUMAN \(scope of the commit-guard twin\); build-notes follow-up |
| IMPL | P3 | The four commit-instant tests are red on main only because of their clock script, and their \`reads == 3\` assertions break on any change to the number of clock reads. | crates/core/tests/buffered\_lease\_renewal.rs:612 | advisory adversary |
| HUMAN | P3 | The header of buffered\_lease\_lapse.rs still describes the helpers' old two-read clock, but the brief requires that file unmodified. | crates/core/tests/buffered\_lease\_lapse.rs:49 | build-notes sign-off item 5 |

Proposed follow-up issues (IMPL P3):

* Update CLI clock-read comments for the per-chunk lease lifecycle
* Commit-time lease guard can apply after expiry \(stale pre-read instant\)
* Make commit-instant lease tests robust to clock-read count changes

Notes: C4-verify passes red→green on both helpers, and the reviewer independently confirmed it; xtask ci and the TiKV compile pass, and diff coverage is 95%. The success criterion is therefore met, but gating T4 is still red on one test-gap finding. The adversary argues convincingly that this finding needs a custodian change \(pending-entry late-write deadline\) outside the brief's scope. After 4 auto-iterations and a 119 KB patch, another rebuild aimed at T4 as written is likely to loop. The human should consider recording a decline-with-issue for T4 in review-rejected.md, then fixing the overclaiming wording and the untested placed and gateway early returns. Brief-level items from plan review \(TTL/2 streaming band, RS\(6,3\) fragment progress\) were folded into the revised brief, and the concurrent fan-out concern is mitigated by the 8-chunk window. All three are left out of the list; the RS\(6,3\) case remains a possible sign-off follow-up issue per the brief.

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Accept the eight-chunk window’s latency cost for buffered callers — a 158-chunk asynchronous 20-ms-ack fixture measured medians of 78.50 ms for the unbounded phase sequence versus 510.56 ms for the new helper; this measures a tradeoff, not production throughput; `crates/core/src/write.rs:431`, `reviewer-latency.log:30`.
- [ ] T5 Judgment — Exercise staggered late fragments while GC continues — stopping GC before parked writes land excludes pending-entry retirement between fragments, so the claimed late-write reclaimability remains unproved; `crates/dst/tests/network.rs:1234`, `crates/dst/tests/network.rs:1720`, `crates/dst/tests/network.rs:1894`.
- [ ] Validation — fitness-to-purpose — Decide whether the bounded progress guarantee and measured latency tradeoff fit the intended buffered workloads — deployed performance is unmeasured and the reclamation interleaving in T5 remains unexercised; `brief.md:53`, `crates/core/src/write.rs:447`, `reviewer-latency.log:30`.
- [ ] **Two safety-critical early returns are not covered by any test; removing either one lets a torn object be published.** The locations are `crates/core/src/write.rs:613-617` (the placed helper) and `crates/server/src/lib.rs:314-325` (the gateway). In both, I replaced the `if lease_and_write(..) != Committed { return .. }` check with `let _ = lease_and_write(..).await?;`.
- [ ] **The patch does not deliver the brief's "less than TTL/2 apart keeps the leases" promise (`brief.md:56-60`) once a renewal takes any time at all.**
- [ ] **The gating T4 blocker (`crates/dst/tests/network.rs:1720`) is real, but it cannot be closed honestly within this brief's scope.**
- [ ] **Two CLI comments are now wrong.** `crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` say "Both clock reads return the CLI's fixed logical zero". `write_new_object` now reads the clock once per chunk lease (`write.rs:483`), once per completed chunk (`:494`), and again at the commit. Behaviour is unchanged, because a clock fixed at 0 never reaches `renew_at`; only the comment needs updating.
- [ ] `crates/dst/tests/network.rs:1720`: The new late-write reclamation test excludes the overlap it needs to cover. GC stops at 1.5 TTL, before parked writes publish at 2 or 2.25 TTL; each parked chunk's fragments share one publication time (`crates/dst/tests/network.rs:1234`). The reclamation assertions then run another GC pass only after every write has landed (`crates/dst/tests/network.rs:1907`). This cannot detect GC reclaiming early fragments and retiring their chunk's pending entry before remaining fragments arrive, leaving those late bytes without reclamation evidence. Add a seeded case with staggered fragment publications within a chunk and GC active through the late arrivals; assert no object publication and that every late fragment remains evidenced or is reclaimed. This confirms the test gap recorded in the frozen T4 review; it is not an independently reproduced production failure.
- [ ] **Missing abuse-case coverage for reclamation racing late fragment publication after renewal refusal.** `crates/dst/tests/network.rs:1720` stops GC before parked writes publish, and `crates/dst/tests/network.rs:1234` schedules every fragment of a parked chunk at the same instant. The reclaimability assertion at `crates/dst/tests/network.rs:1894` therefore excludes GC running between partial publication and the remaining fragments landing. This matters for the new return-and-drop path at `crates/core/src/write.rs:495`: accepted remote writes can continue after cancellation (`crates/chunkstore-grpc/src/server.rs:78`), while GC retires a chunk's pending entry after reclaiming its visible fragments (`crates/custodian/src/gc.rs:613`). Add seeded coverage with staggered fragment publication and GC continuing across refusal and late completion; require no object publication and reclamation evidence plus eventual collection for every late fragment. Scope this finding to the new cancellation path's missing test, not a proven new GC implementation defect. The frozen T4 review independently identifies this gap. **Threat model:** §14.5 “Torn write / half-commit observable” (failed-write chunks remain collectable), and §§14.6–14.7 interrupted-write/GC abuse cases (ADR-0009, ADR-0011, ADR-0015).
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
- [ ] **The "one lease-keeping rule" is shared code, but buffered and streaming PUTs now behave differently, and there is no tracking issue.** The streaming path passes `|| now_millis` as the re-read (`crates/core/src/write.rs:789`), so its late-renewal check can never fire. The code says it "does not catch a late renewal yet" (`write.rs:664`, `:788`), and `06-runtime-view.md` says the same in §6.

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Accept the eight-chunk window’s latency cost for buffered callers — a 158-chunk asynchronous 20-ms-ack fixture measured medians of 78.50 ms for the unbounded phase sequence versus 510.56 ms for the new helper; this measures a tradeoff, not production throughput; `crates/core/src/write.rs:431`, `reviewer-latency.log:30`.; T5 Judgment — Exercise staggered late fragments while GC continues — stopping GC before parked writes land excludes pending-entry retirement between fragments, so the claimed late-write reclaimability remains unproved; `crates/dst/tests/network.rs:1234`, `crates/dst/tests/network.rs:1720`, `crates/dst/tests/network.rs:1894`.; **Two safety-critical early returns are not covered by any test; removing either one lets a torn object be published.** The locations are `crates/core/src/write.rs:613-617` (the placed helper) and `crates/server/src/lib.rs:314-325` (the gateway). In both, I replaced the `if lease_and_write(..) != Committed { return .. }` check with `let _ = lease_and_write(..).await?;`.; **Two CLI comments are now wrong.** `crates/server/src/cli/store.rs:191` and `crates/server/src/cli/put_get.rs:118` say "Both clock reads return the CLI's fixed logical zero". `write_new_object` now reads the clock once per chunk lease (`write.rs:483`), once per completed chunk (`:494`), and again at the commit. Behaviour is unchanged, because a clock fixed at 0 never reaches `renew_at`; only the comment needs updating.; `crates/dst/tests/network.rs:1720`: The new late-write reclamation test excludes the overlap it needs to cover. GC stops at 1.5 TTL, before parked writes publish at 2 or 2.25 TTL; each parked chunk's fragments share one publication time (`crates/dst/tests/network.rs:1234`). The reclamation assertions then run another GC pass only after every write has landed (`crates/dst/tests/network.rs:1907`). This cannot detect GC reclaiming early fragments and retiring their chunk's pending entry before remaining fragments arrive, leaving those late bytes without reclamation evidence. Add a seeded case with staggered fragment publications within a chunk and GC active through the late arrivals; assert no object publication and that every late fragment remains evidenced or is reclaimed. This confirms the test gap recorded in the frozen T4 review; it is not an independently reproduced production failure.; **Missing abuse-case coverage for reclamation racing late fragment publication after renewal refusal.** `crates/dst/tests/network.rs:1720` stops GC before parked writes publish, and `crates/dst/tests/network.rs:1234` schedules every fragment of a parked chunk at the same instant. The reclaimability assertion at `crates/dst/tests/network.rs:1894` therefore excludes GC running between partial publication and the remaining fragments landing. This matters for the new return-and-drop path at `crates/core/src/write.rs:495`: accepted remote writes can continue after cancellation (`crates/chunkstore-grpc/src/server.rs:78`), while GC retires a chunk's pending entry after reclaiming its visible fragments (`crates/custodian/src/gc.rs:613`). Add seeded coverage with staggered fragment publication and GC continuing across refusal and late completion; require no object publication and reclamation evidence plus eventual collection for every late fragment. Scope this finding to the new cancellation path's missing test, not a proven new GC implementation defect. The frozen T4 review independently identifies this gap. **Threat model:** §14.5 “Torn write / half-commit observable” (failed-write chunks remain collectable), and §§14.6–14.7 interrupted-write/GC abuse cases (ADR-0009, ADR-0011, ADR-0015).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_560/review-b. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-21

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
