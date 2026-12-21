# Result — issue 1247 / inode-allocator-stops-trusting-the-counter

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: `alloc_inode` (`crates/server/src/cli/store.rs:86-119`) returns whatever
  `meta:next_inode` says:
  - an absent counter answers `1` (`store.rs:93`);
  - a stale one answers an id below a live or deleted object, so the create answers `Conflict`
    and the write fails;
  - unparseable bytes fail every allocation for good (`store.rs:92`);
  - at `u64::MAX`, the `id + 1` (`store.rs:99`) panics in debug and wraps to `0` (ROOT) in
    release.

  A re-issued deleted id restarts at version 1, so its `retire:bytes:g:<id>:1` can collide with
  the deleted object's outstanding obligation (round-1 finding 2). The startup seed
  (`seed_next_inode_floor`, `store.rs:186`) retries without a bound. The allocator lives in the
  CLI module, and the gateway and multipart reach into `crate::cli` for it (`lib.rs:229`, `:382`,
  `multipart.rs:508`).
- Success criterion: the NEW file `crates/server/tests/inode_allocator_safety.rs` passes
  (redb on disk, `FsChunkStore`, `MemCoordination`, Tokio test), red on this child's base and
  green with the fix, driving only API that is public on `origin/main`
  (`wyrd_server::cli::{alloc_inode, cluster_store_put, cluster_store_get,
  seed_next_inode_floor}`, `wyrd_server::Gateway::{new, recover}`, `RedbMetadataStore`,
  `FsChunkStore`, `MemCoordination`); it must not call the new core allocator API, or the red leg
  fails to compile and C4-verify reports UNVERIFIABLE. Supplementary, not part of the binding
  criterion: the seeded DST leg appended to `crates/dst/tests/concurrency.rs` passes under
  `cargo xtask dst` inside the gating `cargo xtask ci` (see Verification posture). Legs:
  - **(A) Absent counter** / **(B) stale counter (set to a live id):** put `a`, damage the
    counter, put `b`. `b` **commits**, both read back, and the counter ends readable and above
    every committed id.
  - **(C) Outstanding retirement:** an id with no `inode:` record but an outstanding
    `retire:bytes:g:<id>:<v>` key is not handed out. The key builder is in a private module
    (`crates/core/src/multipart/keys.rs:688`, `:694`: `retire:bytes:` + `g:<inode>:<version>`),
    so the test writes the key bytes itself, then sets `meta:next_inode` to that id.
  - **(D) No successor:** with a stray `inode:<u64::MAX>` record and the counter at or near
    `u64::MAX`, allocation starts again from 1 and returns the first free id. There is no panic,
    no `Ok(0)`, no occupied id. `Gateway::recover()` over that store returns `Ok` and the next put
    commits.
  - **(E) Unparseable counter:** it is replaced by compare-and-set on the exact bytes read, and
    the audit event (`attribute_unreadable_next_inode`, `store.rs:281`) fires. A wrapper makes
    that replacement land but answer `CommitUnknownResult`; the event still fires and names the
    outcome as unknown (round-1 finding 3).
  - **(F) Bounded seed:** over a `MetadataStore` wrapper (around redb) whose every `commit`
    answers `Conflict` while a test switch is on, and whose `meta:next_inode` bytes do not parse
    (`not-a-number`), `Gateway::recover` returns `Ok(())` within a fixed test timeout (mirror
    `within` / `recover_within`, `crates/server/tests/gateway_recover_totality.rs:179-213`) and
    leaves the counter bytes as they were. Its audit outcome says "left in place" only after a
    re-read saw them so (round-1 finding 4). The switch then goes off and, through the same
    wrapper, a new-key `cluster_store_put` commits, reads back byte-identical, and
    `meta:next_inode` afterwards parses as a number above every committed inode id.
  - **(G) Retry budget:** under paused Tokio time, a wrapper delays each commit and records the
    instant it starts. No commit, including a progress write, starts after the allocation budget
    (`ALLOC_INODE_BUDGET`, 2 s, `crates/server/src/cli.rs:150`) is spent. One commit is made to
    start just before the budget ends and take longer than the time left: the allocation may
    still succeed after the budget, and must return no later than budget + that commit's delay.
    (The production bound for that one commit is the backend's own deadline, e.g. TiKV's 50 s
    default, `crates/metadata-tikv/src/lib.rs:175-181`; the test uses its own delay.) (This leg
    may be green on the base, where the budget is checked before each backoff, `store.rs:107`;
    it guards the moved allocator. Say so in `build-notes.md`.)
  - **DST leg (supplementary):** concurrent allocate-then-create writers over the core
    allocator, commit ambiguity armed on the simulated store, and the counter **damaged
    directly** at a seed-chosen point while at least one writer is between allocation and its
    create commit: delete it, lower it to an id already handed out, or write unparseable bytes.
    (Calling the seed is not damage: it only ever raises the counter.) Every seed must force at
    least one such event while a writer is in flight, and must observe that a later allocation
    was offered an id already handed out or committed; a seed that never reaches that state
    fails. The ledger counts creates from store state, including those that landed with an
    unknown result (round-1 finding 5). Across seeds it asserts: no id was handed out while
    durable state keyed by it existed; no allocation returns 0 or wraps; every allocation
    returns within its budget; every acknowledged object reads back intact and a writer that
    lost left no dirent. "Within its budget" means decision (4)'s rule, the same as leg (G): no
    commit starts after the budget is spent, and an allocation returns no later than budget +
    the simulated store's own per-commit bound (fix that bound in the leg and assert against
    it). At least one seed must have a commit that starts before the budget ends and finishes
    after it, so the leg tells the two rules apart. It mints chunk ids with its own minter, so it
    claims the allocator property only, not the fragment harm (child-1 owns that).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - **Move.** `alloc_inode` and `seed_next_inode_floor` move into one `wyrd-core` module,
    reachable from `crates/dst`. Core has no runtime, so the caller supplies the wait and the
    clock, as multipart Create does. The `wyrd_server::cli` names stay as delegates with
    unchanged signatures. The gateway and multipart call core directly (`lib.rs:229`, `:382`,
    `multipart.rs:508`).
  - **Which ids it hands out.** It never hands out an id with an inode record or an outstanding
    `retire:bytes:g:<id>:` obligation, by the protocol in the Invariant field. Progress is kept
    in the counter itself (no new record kind): when an allocation passes occupied ids it writes
    the counter forward past them (the progress write), so while the counter only moves forward
    under the allocator's own writes, no later allocation re-examines an id below it. A
    **reset** ends that promise: an absent, lowered or unparseable counter, or the restart from 1
    after `u64::MAX` (decision (3)), starts the walk from the reset point, and ids below the old
    counter are examined again. That is intended: an id freed by `unlink` since
    (`crates/core/src/metadata/ops.rs:184`) is free again and may be handed out. What survives a
    reset is forward progress: every allocation either returns a free id or leaves the counter
    past every occupied id it examined, so repeated allocations walk any occupied run at most
    once between two resets. With no successor it starts again from 1, failing only when no free
    id is found within the budget.
  - **Damaged counter.** It is repaired as in (E).
  - **Budget.** The budget is a retry budget: no commit starts once it is spent, and a commit in
    flight runs to the backend's own deadline. Document it that way.
  - **Seed.** The seed retry is bounded, as in (F).
  - **Markers and docs.** Discharge `deferred: getwyrd/wyrd#687` at `store.rs:180`, `store.rs:248`,
    `lib.rs:228` and `ops.rs:676` (rewriting the `ops.rs:668-676` paragraph per decision (3)).
    At the allocator's `retire:bytes:g:<id>:` range read, put `// deferred: #1249` (filed
    2026-12-17 for the open interleaving in the Invariant field). Update the allocator paragraph of
    `docs/design/architecture/m4-first-deployment-blueprint.md` (`:219-232`).

  / out of scope: the CLI minter (child-1), name binding (child-2), recovery paging (child-4), a
  writer that never reads `meta:next_inode` (pre-#477 binary; ADR-0050 decision 2, #1134),
  seeded DST for the bucket paths (#1226), a reserving record or reordered commit for the inode
  id.
  **STOP rule:** no new persisted key namespace or record kind, and no reordering of the write
  phases (intent → fragments → commit). If the invariant cannot be met without either, stop, say
  so in `build-notes.md`, and return to Plan.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (13 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 91.4% — 244 of 267 instrumentable changed lines executed (floor 80%); 267 of 701 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.76s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1247’s damaged-counter-safe inode allocator and bounded startup seed: red→green holds, but cancellation still loses repair attribution.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted contract distinguishes inode absence at commit from retirement absence at read, defines restart at 1 and a retry budget, and explicitly settles the remaining race in #1249 (`brief.md:100`, `brief.md:154`, `crates/core/src/inode_alloc.rs:17`). |
| C2 Reproduction (red pre-fix) | PASS | The independent production-stashed run compiled and failed 12 of 13 tests; the in-flight-commit budget leg was already green, as permitted (`review-red.log:110`, `crates/server/tests/inode_allocator_safety.rs:1045`). |
| C3 Change | PASS | The change stays within the allocator/seed contract, preserves public CLI entry points and write-phase ordering, and introduces no persisted namespace (`crates/core/src/inode_alloc.rs:225`, `crates/server/src/cli/store.rs:80`, `crates/server/src/lib.rs:403`). |
| C4 Verification (red→green) | PASS | After restoring the patch, all 13 binding tests, both allocator DST tests and 75 nearby regressions passed independently; full CI and diff coverage are additionally supported by frozen logs (`review-green-restored.log:22`, `review-dst.log:249`, `review-regressions.log:118`, `gate-logs/C4-ci.log:5969`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Preserve attribution when a counter-repair future is cancelled — a repair can become durable while its damaged bytes disappear without an audit event; both allocator and seed probes reproduce it (`crates/core/src/inode_alloc.rs:240`, `crates/core/src/inode_alloc.rs:387`, `review-audit-cancel.log:4`, `review-audit-cancel.log:15`). |
| T1 Structure | PASS | All production counter writes now have one core owner; runtime injection preserves dependency direction and one monotonic clock per allocation, with no new shared global state (`crates/core/src/inode_alloc.rs:116`, `crates/core/src/inode_alloc.rs:239`, `crates/core/src/inode_alloc.rs:386`, `crates/server/src/lib.rs:1404`). |
| T2 Shape | PASS | One allocator change retains the required single new integration-test file and existing DST file; its 149,368-byte diff exceeds the soft 90 KB aim, but the additional surface is relevant tests, adapters and living documentation (`brief.md:131`, `brief.md:174`, `patch.diff:1896`, `patch.diff:3190`). |
| T3 Runtime | PASS | Independent paused-time and seeded runs cover expiry during each read, progress writes, straddling commits and bounded seeding; calls started in budget retain the backend deadline (`crates/server/tests/inode_allocator_safety.rs:1141`, `crates/dst/tests/concurrency.rs:1120`, `review-dst.log:249`). |
| T4 Contribution | FAIL | The required batch review still has one unresolved finding, independently confirmed here; its fix-or-recorded-rejection requirement is unmet. The separate contribution-artifact check is N/A until publish (`gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`, `AGENTS.md:222`). |
| T5 Judgment | PASS | Prior-art checks covered merged history for all 15 affected paths and file lists for all 26 closed-unmerged PRs; no duplicate allocator fix or rejected allocator approach was found, and #1249 remains settled (`review-prior-art.md:23`, `review-prior-art.md:27`, `crates/core/src/inode_alloc.rs:331`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the demonstrated recovery behavior meets deployment availability and latency needs — long occupied runs can still reject writes, and an in-flight backend operation can extend completion beyond 2 seconds (`docs/design/architecture/m4-first-deployment-blueprint.md:245`, `crates/server/tests/inode_allocator_safety.rs:1111`). |

**The remaining implementation defect is lost audit evidence on cancellation.** At `crates/core/src/inode_alloc.rs:240` and `crates/core/src/inode_alloc.rs:387`, the replacing commit is awaited before `DamageWitness::resolved` records or attributes the unreadable value. The witness starts with no pending value and has no drop attribution (`crates/core/src/inode_alloc.rs:462`). Dropping the future in that await can therefore remove the original bytes durably without producing `unreadable-next-inode-counter`. The next allocation sees a valid number and cannot reconstruct those bytes. The gateway directly awaits this allocator (`crates/server/src/lib.rs:404`); a networked backend can commit despite an abandoned await, as its contract documents (`crates/metadata-tikv/src/lib.rs:969`). This is the frozen batch finding, not an additional finding class.

The independent probe uses the public CLI entry points, real on-disk redb, and a wrapper that commits before holding its reply for 100 ms. Cancelling after 10 ms of paused Tokio time leaves `meta:next_inode = "2"` and **zero audit events** for both allocation and seeding. Both uncancelled controls produce exactly one event (`review-audit-cancel.log:3`, `review-audit-cancel.log:4`, `review-audit-cancel.log:11`, `review-audit-cancel.log:15`). No production source was changed for the probe. Reproduce from this review directory with `python3 review-audit-cancel-run.py`; its expected current result is two failing cancellation assertions and two passing controls. The review-only probe source begins at `review-audit-cancel.rs:1177` after a copy of the supplied regression helpers.

The builder should retain attribution state before entering the cancellable commit and report an unknown outcome if that operation is abandoned, without claiming a confirmed replacement or duplicating completed-operation events. Add cancellation regressions for both entry points. The existing unknown-result test awaits a returned error and cannot detect a dropped future (`crates/server/tests/inode_allocator_safety.rs:697`). Allocation correctness itself addresses the damaged-counter cause; the capability-probe/symptom-guard smell-test does not fire.

**Independent execution supports the allocation behavior and the previous fixes.** The disposable target matched `patch.diff` before testing. Its single synthetic base commit identifies source base `c0912b2b8479672800589ac441708df587109735`. `git stash` reverted tracked production changes while retaining the new regression test; `git stash pop` restored them. The restored tracked diff is byte-identical to the saved original, the complete patch passes reverse-application checking, and no reviewer changes remain in target source.

- `cargo test -p wyrd-server --test inode_allocator_safety --offline`: pre-fix **1 passed / 12 failed**, restored **13 passed** (`review-red.log:110`, `review-green-restored.log:22`). These are assertion failures and bounded-test timeouts, not compilation failures.
- `RUSTFLAGS='--cfg madsim' cargo test -p wyrd-dst --test concurrency the_allocator --offline`: **2 passed**, including the internal 24-seed non-vacuity sweep and store-state accounting for unknown creates (`review-dst.log:249`, `crates/dst/tests/concurrency.rs:1394`).
- The seven server suites named in `review-regressions.log` passed **75 tests**: backend selection, lease expiry, multi-writer, recovery totality, bucket deletion, HTTP wire and multipart completion. No existing assertion was weakened to obtain these results.
- `cargo fmt --all -- --check`, `typos`, docs lint and the real docs renderer all exited successfully; the renderer built 100 pages and passed its link audit (`review-scanners.log:1`). The brief’s two external dependencies, `typos` and `docs-renderer`, were exercised rather than replaced with shims.
- Both `host-tikv` clippy commands were rerun with the actual `tikv` and `tikv,etcd` features and exited successfully (`review-tikv.log:363`). This confirms compilation, not a live TiKV-cluster run.

**Frozen gate evidence is accounted for without overstating it.** Instance-scoped wrappers were not invoked from another checkout. Full `C4-ci` is supported by its captured compiler, tests, scanners and final success line (`gate-logs/C4-ci.log:5969`); its allocator DST execution appears at `gate-logs/C4-ci.log:5784`. `C4-verify` agrees with the independent rerun; its actual red result is 12 failures, despite the final shorthand saying 13 tests “ran red” (`gate-logs/C4-verify.log:120`). `C4-diff-cov` reports **244/267 instrumentable changed lines (91.4%)**, with 434 changed lines unscored; that measurement was not independently recomputed (`gate-logs/C4-diff-cov.log:1247`). `T4-batch-review` remains FAIL for the confirmed audit defect. `T4-contribution` is **N/A**: the PR description is absent by design, and the substantive audit reruns at publish (`gate-logs/T4-contribution.log:10`). `C5-mutants` remains **pending for the settled round**, not a verified green or a missing executed-gate log (`check-gates.json:69`).

Repository-relative source citations above refer to `$PDCA_TARGET`; input and evidence citations refer to this review directory. No stale-target or missing-log caveat was encountered. The full affected-path prior-art record is in `review-prior-art.md` and `review-prior-art.json`. This review is advisory; the deterministic gates retain their own authority.
<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary — issue #1247 (inode allocator stops trusting the counter)

Verdict: the main fix holds. I could not break the id-safety rules (no occupied id, no 0, no overflow, no permanent lockout). Two weaknesses are real and reproducible, both in the audit trail around unreadable counter bytes. Both were reproduced in a scratch copy through the production path (`wyrd_server::cli::{alloc_inode, seed_next_inode_floor}` over redb on disk).

## Findings

- NEEDS-HUMAN [impl] — **A cancelled allocation can destroy unreadable counter bytes with no audit event.** This confirms the blocking T4 finding with a reproduction. `crates/core/src/inode_alloc.rs:240-241` awaits the claim commit and only then calls `witness.resolved(...)`. `DamageWitness` (`inode_alloc.rs:454-459`) has no `Drop`, so if the future is dropped while that commit is in flight, nothing is logged. A PUT future is dropped when the client disconnects or the HTTP/2 stream is reset (`axum::serve`, `crates/gateway-s3/src/lib.rs:346`). Probe: the counter is set to `not-a-number`, and a wrapper store applies each commit and then holds the reply. `tokio::time::timeout(200ms, alloc_inode(..))` stands in for the disconnect. Output: `before=Some(b"not-a-number") after=Some(b"2") cancelled=true audit_event=false`, and the captured log is empty. This path is new: before the patch, only the startup seed replaced the bytes, and clients cannot cancel the seed. Fix: mark the replacement as in flight before the await, and in `Drop` report any in-flight replacement as `outcome-unknown`. Add a leg that drops the future mid-commit.

- NEEDS-HUMAN [impl] — **No test checks that the result of the "left in place" re-read decides the outcome, so round-1 finding 4 can come back unnoticed.** `crates/core/src/inode_alloc.rs:505-512` compares the re-read bytes and picks `left-in-place` or `superseded-by-a-concurrent-writer`. I made a mutant that does the read but ignores its result (`Ok(now) if now.as_ref() == Some(&bytes)` → `Ok(_now) if true`). It passes all 13 tests in `inode_allocator_safety.rs`, all 4 in `gateway_recover_totality.rs`, and the core unit tests. The legs at `crates/server/tests/inode_allocator_safety.rs:779-787` and `:882-891` only check that a re-read happened and that it found the same bytes. `gateway_recover_totality.rs:547-548` checks `superseded` only through the loop's own re-read (`observe`, `inode_alloc.rs:471-479`), never through `settle`. Diff coverage agrees: `inode_alloc.rs:511-516` never ran (`gate-logs/C4-diff-cov.log:1236-1240`). A probe kills the mutant: every conditional commit answers `Conflict`, and on the 8th one a peer writes `999` first. The real code then logs `superseded` (`left=false superseded=true`). The mutant logs `left-in-place` over bytes that are already gone. Add that leg for the seed, and one for the allocator's give-up path.

## Notes (no action needed from a human)

- `crates/custodian/src/gc.rs:908-909` (and the test doc at `crates/custodian/tests/gc_mark_sweep.rs:1267`) says "a token is never reused". Under this patch, a re-issued id starts again at version 1, so `g:<id>:1` can come back after the old obligation has drained. The effect is safe, only a delay: an old drain's leftover mark naming `g:<id>:1` is held while the new object's obligation is present. The comment is now wrong. Fix it here or in #1249.
- `check-gates.json`'s C4-verify line says "13 test(s) ran red". The log shows 12 failed and 1 passed on the base (`gate-logs/C4-verify.log`, `test result: FAILED. 1 passed; 12 failed`). The one that passed is `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` (`inode_allocator_safety.rs:1051`), which the brief allows to be green on the base (leg G). The patch is fine. The harness summary overstates the count.

## What I tried and could not break

- **Overflow and root.** `start_of` (`inode_alloc.rs:162-170`) and `after` (`:174-179`) keep the claimed id at or below `u64::MAX - 1`, so `id + 1` at `:228` cannot overflow. They also never yield 0. The guards are pinned by core unit tests (`:568-590`) and by the binding leg `the_last_ids_never_overflow_the_counter_without_a_stray_record` (`inode_allocator_safety.rs:359`).
- **The claim's `require_absent(inode_key(id))`** (`inode_alloc.rs:227`). I removed it and ran the DST leg under `--cfg madsim` with 50 seeds. It fails at `crates/dst/tests/concurrency.rs:1143` ("handed out while durable state keyed by it existed"), so the leg does protect it.
- **Obligation range boundaries.** `g:7:` does not match `g:70:` (`multipart/keys.rs:714-718`, tested at `inode_allocator_safety.rs:252-259`). Generation tokens exist only in Bytes mode (`crates/core/src/multipart/retire.rs:497-503`), so scanning only `retire:bytes:g:` misses nothing. No other key is named by an inode id: `seg:` rows use a nonce, and `pending:` and `orphan:` use chunk ids.
- **Budget bound.** Every read and commit checks `spent` first (`inode_alloc.rs:204`, `:236`, `:261`, `:320`, `:326`). I traced every way out of the loop. Each one has at most one store call running past the deadline, which matches the doc and leg G.
- **Reworked tests.** `gateway_lease_expiry.rs` still forces a losing create and still checks the leftover lease. `s3_http_wire.rs` now checks the seeded counter directly, so `recover`'s seed is still tested. Neither assertion was weakened.
- **The open race.** The interleaving left open (an id created and unlinked between the allocator's range read and its commit) carries `// deferred: #1249` at `inode_alloc.rs:331`. It is settled under the rubric, so I did not raise it again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:240`: **Preserve counter-repair attribution on cancellation.** Normal PUT awaits the allocator directly (`crates/server/src/lib.rs:404`). If a networked repair commits but the request future is dropped before its reply, `witness.resolved()` never runs. `DamageWitness` has no drop attribution and only records pending bytes after a returned conflict (`crates/core/src/inode_alloc.rs:494`), so the new allocation-time repair can erase the damaged bytes without an audit event. Register the repair before awaiting its commit and retain cancellation-safe attribution that reports `outcome-unknown` when dropped, without duplicating normal completion events. Add a regression whose commit applies the replacement and suspends, then drop the allocation and assert one audit event containing the damaged bytes and unknown outcome. The existing unknown-result test awaits completion (`crates/server/tests/inode_allocator_safety.rs:697`), so it cannot cover this case. This confirms the frozen T4 batch-review finding.

No additional reuse, simplification, or efficiency findings. Reviewed target source and frozen gate evidence; tests were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment-retirement safety, and audit evidence; boundaries: gateway (L1) → zonal metadata (L4), with custodian retirement obligations consulted.

- NEEDS-HUMAN [impl] — **Cancellation can discard the evidence of a counter repair.** At `crates/core/src/inode_alloc.rs:240`, the new allocation-time repair awaits the counter CAS before calling `witness.resolved`. The PUT path awaits this allocator directly (`crates/server/src/lib.rs:404`). If that future is cancelled while the backend commit is in flight, the replacement may land without any audit event: `DamageWitness` has no drop attribution and does not arm the first repair before the await (`crates/core/src/inode_alloc.rs:454`). Subsequent allocations see a readable counter, so the overwritten damage is no longer attributable. Previously allocation rejected these bytes; this diff introduces their destructive repair on the request path. Preserve a cancellation-safe audit guard before submitting the repair, reporting `outcome-unknown` when dropped. Add a regression that cancels during a pending repair commit and requires that attribution; the returned-`CommitUnknownResult` test at `crates/server/tests/inode_allocator_safety.rs:682` does not exercise cancellation. Threat model: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6 abuse-case verification** (ADR-0011, decision 1).

No other defence weakening identified. Frozen CI evidence reports the allocator, name-binding, lease-expiry, and seeded concurrency regressions passing; the frozen T4 batch review independently reports the same cancellation defect. The retirement-range race remains explicitly deferred to #1249. This was a reading-only review; no builds or tests were run.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Preserve attribution when a counter-repair future is cancelled — a repair can become durable while its damaged bytes disappear without an audit event; both allocator and seed probes reproduce it (`crates/core/src/inode_alloc.rs:240`, `crates/core/src/inode_alloc.rs:387`, `review-audit-cancel.log:4`, `review-audit-cancel.log:15`).
- [ ] Validation — fitness-to-purpose — Confirm that the demonstrated recovery behavior meets deployment availability and latency needs — long occupied runs can still reject writes, and an in-flight backend operation can extend completion beyond 2 seconds (`docs/design/architecture/m4-first-deployment-blueprint.md:245`, `crates/server/tests/inode_allocator_safety.rs:1111`).
- [ ] **A cancelled allocation can destroy unreadable counter bytes with no audit event.** This confirms the blocking T4 finding with a reproduction. `crates/core/src/inode_alloc.rs:240-241` awaits the claim commit and only then calls `witness.resolved(...)`. `DamageWitness` (`inode_alloc.rs:454-459`) has no `Drop`, so if the future is dropped while that commit is in flight, nothing is logged. A PUT future is dropped when the client disconnects or the HTTP/2 stream is reset (`axum::serve`, `crates/gateway-s3/src/lib.rs:346`). Probe: the counter is set to `not-a-number`, and a wrapper store applies each commit and then holds the reply. `tokio::time::timeout(200ms, alloc_inode(..))` stands in for the disconnect. Output: `before=Some(b"not-a-number") after=Some(b"2") cancelled=true audit_event=false`, and the captured log is empty. This path is new: before the patch, only the startup seed replaced the bytes, and clients cannot cancel the seed. Fix: mark the replacement as in flight before the await, and in `Drop` report any in-flight replacement as `outcome-unknown`. Add a leg that drops the future mid-commit.
- [ ] **No test checks that the result of the "left in place" re-read decides the outcome, so round-1 finding 4 can come back unnoticed.** `crates/core/src/inode_alloc.rs:505-512` compares the re-read bytes and picks `left-in-place` or `superseded-by-a-concurrent-writer`. I made a mutant that does the read but ignores its result (`Ok(now) if now.as_ref() == Some(&bytes)` → `Ok(_now) if true`). It passes all 13 tests in `inode_allocator_safety.rs`, all 4 in `gateway_recover_totality.rs`, and the core unit tests. The legs at `crates/server/tests/inode_allocator_safety.rs:779-787` and `:882-891` only check that a re-read happened and that it found the same bytes. `gateway_recover_totality.rs:547-548` checks `superseded` only through the loop's own re-read (`observe`, `inode_alloc.rs:471-479`), never through `settle`. Diff coverage agrees: `inode_alloc.rs:511-516` never ran (`gate-logs/C4-diff-cov.log:1236-1240`). A probe kills the mutant: every conditional commit answers `Conflict`, and on the 8th one a peer writes `999` first. The real code then logs `superseded` (`left=false superseded=true`). The mutant logs `left-in-place` over bytes that are already gone. Add that leg for the seed, and one for the allocator's give-up path.
- [ ] `crates/core/src/inode_alloc.rs:240`: **Preserve counter-repair attribution on cancellation.** Normal PUT awaits the allocator directly (`crates/server/src/lib.rs:404`). If a networked repair commits but the request future is dropped before its reply, `witness.resolved()` never runs. `DamageWitness` has no drop attribution and only records pending bytes after a returned conflict (`crates/core/src/inode_alloc.rs:494`), so the new allocation-time repair can erase the damaged bytes without an audit event. Register the repair before awaiting its commit and retain cancellation-safe attribution that reports `outcome-unknown` when dropped, without duplicating normal completion events. Add a regression whose commit applies the replacement and suspends, then drop the allocation and assert one audit event containing the damaged bytes and unknown outcome. The existing unknown-result test awaits completion (`crates/server/tests/inode_allocator_safety.rs:697`), so it cannot cover this case. This confirms the frozen T4 batch-review finding.
- [ ] **Cancellation can discard the evidence of a counter repair.** At `crates/core/src/inode_alloc.rs:240`, the new allocation-time repair awaits the counter CAS before calling `witness.resolved`. The PUT path awaits this allocator directly (`crates/server/src/lib.rs:404`). If that future is cancelled while the backend commit is in flight, the replacement may land without any audit event: `DamageWitness` has no drop attribution and does not arm the first repair before the await (`crates/core/src/inode_alloc.rs:454`). Subsequent allocations see a readable counter, so the overwritten damage is no longer attributable. Previously allocation rejected these bytes; this diff introduces their destructive repair on the request path. Preserve a cancellation-safe audit guard before submitting the repair, reporting `outcome-unknown` when dropped. Add a regression that cancels during a pending repair commit and requires that attribution; the returned-`CommitUnknownResult` test at `crates/server/tests/inode_allocator_safety.rs:682` does not exercise cancellation. Threat model: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6 abuse-case verification** (ADR-0011, decision 1).
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- [ ] **The commit-time retirement guarantee lacks a concurrency mechanism.** `brief.md:78-80` requires the entire `retire:bytes:g:<id>:` range to be empty when allocation commits. The target's scans are separate reads (`crates/traits/src/lib.rs:1352`), and transaction preconditions constrain individual keys only (`crates/traits/src/lib.rs:1492`). After counter damage, a previously allocated writer can create and then retire/unlink the candidate between an allocator's emptiness read and its CAS: create does not guard the counter (`crates/core/src/metadata/ops.rs:17`), and unlink removes the inode while installing retirement evidence (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:515`). The inode can therefore be absent again and the counter unchanged while a retirement obligation now exists. An inode-absence guard plus a prior range read does not prove the promised invariant. Leg C preloads an obligation; the DST scenario specifies allocate/create writers, not this create/unlink race (`brief.md:37-40`, `brief.md:61-73`). Specify the protocol and a forced regression for this interleaving. If it requires transactional range guards or changes to retirement producers, declare that additional scope or invoke the STOP rule during Plan.
- [ ] **The budget acceptance rules contradict each other.** The DST leg requires every allocation to return within its budget (`brief.md:70-71`), but `brief.md:105-106` expressly permits an in-flight commit to run until the backend deadline. These are different bounds: the target allocator budget is 2 seconds (`crates/server/src/cli.rs:150`), while TiKV's default operation deadline is 50 seconds (`crates/metadata-tikv/src/lib.rs:175`, `crates/metadata-tikv/src/lib.rs:181`). Align the DST assertion with leg G's commit-start rule and specify the allowed completion bound; include a commit that crosses the retry deadline so the test distinguishes the two contracts.
- [ ] **Permanent skip history conflicts with required resets and reuse.** `brief.md:101-103` says that once an occupied id has been passed, “no later allocation re-examines it,” yet requires restarting from 1 at exhaustion; the tests also deliberately delete or rewind the counter (`brief.md:63-64`). An id skipped earlier can subsequently become free because unlink deletes its inode (`crates/core/src/metadata/ops.rs:184`). Finding the first free id after a reset requires reconsidering such ids, and the brief forbids new persisted record kinds (`brief.md:116`). Limit the no-re-examination promise to uninterrupted counter advancement, and state what progress guarantee survives a reset. Otherwise Do receives incompatible requirements.
- [ ] **The governing tracker evidence is unavailable.** This run contains neither `notes.json` nor `sources/`. `brief.md:5-6` delegates the exhaustion and budget policy to maintainer decisions (3) and (4), while `brief.md:158-161` relies on a parent brief and prior review that are also absent. The target's existing exhaustion comment instead describes failing closed (`crates/core/src/metadata/ops.rs:668-676`); the brief claims a later decision superseded that behavior. Embed the dated decision excerpts and relevant prior findings, with tracker references, so that policy change and the claimed resolution of earlier failures can be verified. The source alone cannot establish what the missing thread authorized.
- [ ] **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.
- [ ] **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.
- [ ] C5 Causal adequacy — Review the settled-round mutation results before claiming a surviving-mutant disposition — `C5-mutants` is pending with no log supplied, and its instance wrapper is unavailable in the supplied target; independent red→green and source review support the fix, but do not establish that missing result (`check-gates.json:69`).
- [ ] C5-mutants — Obtain and assess the scheduled settled-round result — no log or mutant dispositions accompany this pending, non-gating row (`check-gates.json:69`).
- [ ] T5 Judgment — Confirm affected-path prior art across merged history and closed/rejected work before sign-off — the supplied target has one synthetic commit, no remote and no such audit evidence, so a superseding or previously rejected approach cannot be excluded (`review-prior-art.log:3`, `review-prior-art.log:20`, `brief.md:209`).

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve attribution when a counter-repair future is cancelled — a repair can become durable while its damaged bytes disappear without an audit event; both allocator and seed probes reproduce it (`crates/core/src/inode_alloc.rs:240`, `crates/core/src/inode_alloc.rs:387`, `review-audit-cancel.log:4`, `review-audit-cancel.log:15`).; **A cancelled allocation can destroy unreadable counter bytes with no audit event.** This confirms the blocking T4 finding with a reproduction. `crates/core/src/inode_alloc.rs:240-241` awaits the claim commit and only then calls `witness.resolved(...)`. `DamageWitness` (`inode_alloc.rs:454-459`) has no `Drop`, so if the future is dropped while that commit is in flight, nothing is logged. A PUT future is dropped when the client disconnects or the HTTP/2 stream is reset (`axum::serve`, `crates/gateway-s3/src/lib.rs:346`). Probe: the counter is set to `not-a-number`, and a wrapper store applies each commit and then holds the reply. `tokio::time::timeout(200ms, alloc_inode(..))` stands in for the disconnect. Output: `before=Some(b"not-a-number") after=Some(b"2") cancelled=true audit_event=false`, and the captured log is empty. This path is new: before the patch, only the startup seed replaced the bytes, and clients cannot cancel the seed. Fix: mark the replacement as in flight before the await, and in `Drop` report any in-flight replacement as `outcome-unknown`. Add a leg that drops the future mid-commit.; **No test checks that the result of the "left in place" re-read decides the outcome, so round-1 finding 4 can come back unnoticed.** `crates/core/src/inode_alloc.rs:505-512` compares the re-read bytes and picks `left-in-place` or `superseded-by-a-concurrent-writer`. I made a mutant that does the read but ignores its result (`Ok(now) if now.as_ref() == Some(&bytes)` → `Ok(_now) if true`). It passes all 13 tests in `inode_allocator_safety.rs`, all 4 in `gateway_recover_totality.rs`, and the core unit tests. The legs at `crates/server/tests/inode_allocator_safety.rs:779-787` and `:882-891` only check that a re-read happened and that it found the same bytes. `gateway_recover_totality.rs:547-548` checks `superseded` only through the loop's own re-read (`observe`, `inode_alloc.rs:471-479`), never through `settle`. Diff coverage agrees: `inode_alloc.rs:511-516` never ran (`gate-logs/C4-diff-cov.log:1236-1240`). A probe kills the mutant: every conditional commit answers `Conflict`, and on the 8th one a peer writes `999` first. The real code then logs `superseded` (`left=false superseded=true`). The mutant logs `left-in-place` over bytes that are already gone. Add that leg for the seed, and one for the allocator's give-up path.; `crates/core/src/inode_alloc.rs:240`: **Preserve counter-repair attribution on cancellation.** Normal PUT awaits the allocator directly (`crates/server/src/lib.rs:404`). If a networked repair commits but the request future is dropped before its reply, `witness.resolved()` never runs. `DamageWitness` has no drop attribution and only records pending bytes after a returned conflict (`crates/core/src/inode_alloc.rs:494`), so the new allocation-time repair can erase the damaged bytes without an audit event. Register the repair before awaiting its commit and retain cancellation-safe attribution that reports `outcome-unknown` when dropped, without duplicating normal completion events. Add a regression whose commit applies the replacement and suspends, then drop the allocation and assert one audit event containing the damaged bytes and unknown outcome. The existing unknown-result test awaits completion (`crates/server/tests/inode_allocator_safety.rs:697`), so it cannot cover this case. This confirms the frozen T4 batch-review finding.; **Cancellation can discard the evidence of a counter repair.** At `crates/core/src/inode_alloc.rs:240`, the new allocation-time repair awaits the counter CAS before calling `witness.resolved`. The PUT path awaits this allocator directly (`crates/server/src/lib.rs:404`). If that future is cancelled while the backend commit is in flight, the replacement may land without any audit event: `DamageWitness` has no drop attribution and does not arm the first repair before the await (`crates/core/src/inode_alloc.rs:454`). Subsequent allocations see a readable counter, so the overwritten damage is no longer attributable. Previously allocation rejected these bytes; this diff introduces their destructive repair on the request path. Preserve a cancellation-safe audit guard before submitting the repair, reporting `outcome-unknown` when dropped. Add a regression that cancels during a pending repair commit and requires that attribution; the returned-`CommitUnknownResult` test at `crates/server/tests/inode_allocator_safety.rs:682` does not exercise cancellation. Threat model: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6 abuse-case verification** (ADR-0011, decision 1).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
