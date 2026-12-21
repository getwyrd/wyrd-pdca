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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (12 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 89.5% — 239 of 267 instrumentable changed lines executed (floor 80%); 267 of 699 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.81s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

The #1247 fix for unsafe inode allocation under damaged counters and ID exhaustion passes independent red→green verification; prior-art confirmation and operational fitness remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The acceptance contract explicitly covers occupied and retired IDs, corrupt counters, exhaustion and bounded recovery, with the retirement read-to-commit race already scoped to #1249 (`brief.md:39`, `brief.md:108`, `brief.md:134`). |
| C2 Reproduction (red pre-fix) | PASS | Independent testing with the tracked fix stashed reproduced 11 failures among 12 tests; the in-flight-commit budget case also passes on the base, as specified (`review-red.log:103`, `crates/server/tests/inode_allocator_safety.rs:960`). |
| C3 Change | PASS | The implementation stays within the approved allocator, callers, tests and living documentation, preserves public CLI entry points and create ordering, and introduces no durable namespace (`crates/server/src/cli/store.rs:80`, `crates/server/src/lib.rs:403`, `crates/core/src/inode_alloc.rs:237`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 12/12 passing binding tests; independent DST, related regressions and feature compilation also pass, supporting the frozen full-CI result (`review-restored-green.log:21`, `review-dst.log:666`, `review-regressions.log:222`, `gate-logs/C4-ci.log:5968`). |
| C5 Causal adequacy | PASS | Counter-damage reproductions exercise the allocation defect directly, including retirement exclusion and unknown-result attribution; decisive overflow and slow-read cases address the carried findings (`crates/server/tests/inode_allocator_safety.rs:243`, `crates/server/tests/inode_allocator_safety.rs:359`, `crates/server/tests/inode_allocator_safety.rs:662`, `crates/server/tests/inode_allocator_safety.rs:1056`). |
| T1 Structure | PASS | Production counter writes have one core owner behind MetadataStore and an injected runtime; callers retain the required dependency direction and one monotonic budget clock (`crates/core/src/inode_alloc.rs:114`, `crates/core/src/inode_alloc.rs:384`, `crates/server/src/lib.rs:1404`). |
| T2 Shape | PASS | Counter parsing, walk bounds and audit outcomes are explicit and centrally defined; CLI delegates retain their signatures and unknown commits remain errors (`crates/core/src/inode_alloc.rs:151`, `crates/core/src/inode_alloc.rs:240`, `crates/core/src/inode_alloc.rs:490`, `crates/server/src/cli/store.rs:91`). |
| T3 Runtime | PASS | Disk-backed tests and seeded races exercise bounded reads/commits, recovery under conflict, real counter damage and acknowledged-object integrity; independent execution passed (`crates/dst/tests/concurrency.rs:1120`, `crates/dst/tests/concurrency.rs:1326`, `review-dst.log:480`, `review-regressions.log:137`). |
| T4 Contribution | N/A | Commit/PR artifacts are absent by design at Check; their substantive contribution audit is required at publish (`gate-logs/T4-contribution.log:10`). |
| T5 Judgment | NEEDS-HUMAN | Confirm affected-path prior art across merged history and closed/rejected work before sign-off — the supplied target has one synthetic commit, no remote and no such audit evidence, so a superseding or previously rejected approach cannot be excluded (`review-prior-art.log:3`, `review-prior-art.log:20`, `brief.md:209`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that observed recovery/write behavior meets operational needs — long occupied runs can temporarily fail writes, and an in-flight backend call can outlast the two-second retry budget; automated safety results do not decide acceptable availability and latency (`docs/design/architecture/m4-first-deployment-blueprint.md:242`, `crates/server/tests/inode_allocator_safety.rs:967`). |

Source citations resolve against `$PDCA_TARGET`; `brief.md`, `check-gates.json`, `gate-logs/` and `review-*.log` refer to this review bundle. The target matches the supplied patch, and tracked changes plus both new files were preserved exactly after the stash/pop rerun (`review-validation.log:6`). No implementation defect was found.

The independent evidence supports the corrected failure cases:

- **Reproduction and recovery:** `cargo test --locked --offline -p wyrd-server --test inode_allocator_safety` compiled against the pre-fix production code with the new test retained, failed 11 cases, and passed all 12 after restoration. The failures include conflicting writes, an obligated ID being returned, overflow, missing repair attribution, unbounded seeding and a call starting after budget expiry (`review-red.log:103`, `review-restored-green.log:21`).
- **Regression and simulation:** two allocator unit tests and 75 tests across backend selection, recovery totality, lease expiry, multiple writers, bucket deletion, HTTP and multipart completion passed. `cargo xtask dst` passed its Clippy step and 136 tests, with two existing ignored tests. Its allocator race checks actual stored objects, includes landed unknown creates, and requires damage and budget-straddling calls to occur (`review-regressions.log:99`, `review-regressions.log:102`, `review-dst.log:480`, `crates/dst/tests/concurrency.rs:1348`, `crates/dst/tests/concurrency.rs:1355`).
- **Rubric and dependencies:** formatting, spell checking, documentation lint/render, statics, conformance and the black-box dependency guard passed independently. The renderer produced 100 pages and passed its link audit. Both TiKV feature checks compiled successfully. The brief's named external dependencies, `typos` and `docs-renderer`, were therefore exercised (`review-validation.log:2`, `review-guards.log:4`, `review-guards.log:7`, `review-guards.log:12`, `review-tikv.log:197`, `review-tikv.log:363`).

The remaining gate evidence is adjudicated as follows. Instance-root wrapper results are supported by their captured logs; the complete `cargo xtask ci` aggregation, coverage wrapper and batched review were not independently rerun.

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Captured full CI completes successfully, including real spell/docs commands, workspace checks, dependency checks, conformance and DST (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5294`, `gate-logs/C4-ci.log:5968`). |
| C4-verify | PASS | Independently reproduced; the log's “12 tests ran red” means 12 executed on the base, of which 11 actually failed (`gate-logs/C4-verify.log:113`, `review-red.log:103`). |
| C4-diff-cov | PASS | Captured coverage is 239/267 instrumentable changed lines, 89.5%, above the 80% floor; 432 changed lines are unscored, and the log discloses its existing-suite/co-located-test boundary (`gate-logs/C4-diff-cov.log:10`, `gate-logs/C4-diff-cov.log:1251`). |
| C5-mutants | N/A | Scheduled for the settled round; the current row is pending and supplies no mutation verdict (`check-gates.json:69`, `check-gates.json:73`). |
| T4-batch-review | PASS | All three captured passes report no findings; the combined result reports zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | The substantive artifact audit runs at publish, when the descriptions exist (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Independently rerun: metadata-tikv with `tikv`, and server with `tikv,etcd`, both finish successfully (`review-tikv.log:197`, `review-tikv.log:363`). |

The review boundaries remain explicit. The patch is 145,149 bytes, above the brief's soft “aim under 90 KB”; its additional material remains within the authorized allocator/test/documentation surfaces (`review-validation.log:10`, `brief.md:131`). The accepted #1249 retirement-range deferral remains documented at the read and in the architecture overview (`crates/core/src/inode_alloc.rs:327`, `docs/design/architecture/m4-first-deployment-blueprint.md:249`). No capability-probe workaround was introduced. The prior-art investigation queried all 15 affected paths and found only the synthetic base or no history; the brief supplies lineage, but no merged/closed affected-path search. No `INTEGRATION.md` was supplied or found in the target (`review-prior-art.log:5`, `review-prior-art.log:20`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1247 (inode allocator stops trusting the counter)

I ran the code, not just read it: the binding test, the DST leg, nine hand-made mutants (deliberate small code changes, to see whether any test notices) and one probe test, all in a scratch copy of the target. Two findings survive. Both are cheap to fix and neither is a safety defect in the allocator. Everything else I tried did not break.

## Findings

- NEEDS-HUMAN [impl] — **The architecture doc says a lowered counter "no longer turns a new-key write into a `Conflict`". That is false for an id that is in flight.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241`. Concrete case, run as a probe through the production path (`cli::alloc_inode`, `cli::cluster_store_put`, `write::write_new_object`, redb on disk). Writer W1 is handed id 1 and is still streaming its body. The counter is lowered to 1, as a restore or an operator edit would do. W2's new-key PUT walks to 1 (no `inode:1` yet, no obligation), claims it and commits. W1's create under 1 then answers `Conflict` for a key nobody else wrote. Probe output: `W1 handed id 1; W2 committed under id 1; W1's new-key create answered Conflict`. The patch's own DST leg is built to reach this state: `crates/dst/tests/concurrency.rs:882-885` (a counter lowered to `n` offers `n` again) and `:1389-1391` ("the create's own guard is what keeps two objects off one id"). The brief accepts this outcome ("two writers handed the same id cannot both commit"), so the code is fine and the doc is not. Docs currency is a merge requirement under the rubric. Fix: the sentence should say that a damaged counter no longer fails writes over ids already committed, but an id handed out and not yet created when the counter was lowered can be handed out again, and one of the two creates then answers `Conflict`.

- NEEDS-HUMAN [impl] — **Round-1 finding 4 ("left in place" reported without a re-read) is tested on the seed's path only. The allocator has its own give-up branch, and no test covers it.** `crates/core/src/inode_alloc.rs:257-263` calls `witness.settle(meta)` (`:499-517`) when an allocation that lost a compare-and-set over unparsable bytes gives up with budget left. Leg (F) (`crates/server/tests/inode_allocator_safety.rs:721-801`) drives only `seed_floor`'s `settle` (`inode_alloc.rs:392`). Diff coverage confirms `inode_alloc.rs:262` and `:501-514` never ran (`gate-logs/C4-diff-cov.log:1233`, `:1239-1244`). I ran two mutants of that branch:
  - replacing the re-read with `abandon()`;
  - writing `left-in-place` with **no** re-read (the exact round-1 defect, moved to the allocator).

  Both pass all 12 binding tests, `gateway_recover_totality`, `backend_selection`, `gateway_multi_writer` and core's `inode_alloc` unit tests. The impact is small: the path is reachable only when every claim loses while nobody replaces the bytes (a store that keeps answering `Conflict`), and the result is a wrong audit `outcome`, never a wrong id. But the class has already shipped once. Fix: add a leg that runs `alloc_inode` over the `Faulty` wrapper with `Fault::Conflict` and unparsable bytes, and asserts three things: the last counter call is a `Get` that found the bytes, the audit says `left-in-place`, and it says so once.

- Not for the patch: the `check-gates.json` C4-verify line says "12 test(s) ran red", but `gate-logs/C4-verify.log` shows 11 failed and 1 passed on the base. The test that passed, `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` (`inode_allocator_safety.rs:966`), is the leg the brief allows to be green on the base. The evidence is fine. The gate's summary miscounts, so don't rely on the "12".

## Attempted, could not refute

- **Red→green evidence.** 11 of 12 legs fail on the base, each for the reason the brief names: (A)/(B) `Conflict`, (C) id 7 handed out, (D) overflow panic at `store.rs:99`, (E) parse error, (F) 20 s hang, (G-walk) occupied id 1, slow reads (commit starting at 3 s). The legs drive the production path: `cli::alloc_inode` delegates to core, and the (D) legs go through `Gateway::put_object`, which calls core directly (`crates/server/src/lib.rs:403-404`).
- **The `u64::MAX` guards (the iteration-2 finding).** Removing the `NO_SUCCESSOR => FIRST_ID` arm (`inode_alloc.rs:164`) or the `< NO_SUCCESSOR` bound (`:174`) now fails `the_last_ids_never_overflow_the_counter_without_a_stray_record`.
- **The budget checks (the iteration-1 finding).** Removing the check before the commit (`:234`) or the one between the inode read and the scan (`:324`) fails `no_read_starts_after_the_budget`. Letting the walk use the whole budget (`:215`) fails `a_walk_longer_than_the_budget_keeps_its_progress`.
- **The claim's `require_absent(inode_key(id))` (`:225`).** No binding leg is concurrent, but the DST leg catches its removal ("id 13 was handed out while durable state keyed by it existed"), and the 24-seed sweep fails too.
- **Obligations keyed by inode id.** Only `retire:bytes:g:` exists. `superseded_generation` is Bytes-mode only (`crates/core/src/multipart/retire.rs:1316-1318`), and Records mode carries only session tokens (`crates/custodian/src/restore.rs:1172-1178`, `retirement/marks.rs:275`). The range ends in `:`, and leg (C) checks that `g:70:` does not hold id 7.
- **A delete window outside #1249.** `unlink` removes `inode:<id>` and installs the obligation in one batch (`crates/core/src/metadata/ops.rs:180-211`). The allocator reads the inode first and the range second (`inode_alloc.rs:321-331`), so no window exists beyond the deferred one.
- **Re-issued ids fooling version checks.** ETags are content digests (`crates/core/src/metadata/inode.rs:82`), not `(inode, version)`. The resolver detects a retired generation through the root and the segment group, not through `retire:` keys (`crates/core/src/metadata/resolve.rs:154-170`). So the #1249 window costs no more than the brief states.
- **One writer of the counter.** `NEXT_INODE_KEY` is written only in `inode_alloc.rs` (`:237`, `:384`).
- **Weakened tests.** `gateway_lease_expiry.rs` still loses the PUT, now by refusing the dirent commit. `s3_http_wire.rs` now asserts that `recover` seeds the counter above 1 before any PUT, so the seed is still tested.

## Not refutations (left for the human)

- A progress write that answers `CommitUnknownResult` fails the whole allocation (`inode_alloc.rs:240`). It claims no id, so a re-read and carry-on would be safe. It is conservative and rare (damaged counter plus a transient ambiguity), so I am not filing it.
- With a stray `inode:<u64::MAX>` the seed's floor becomes 1 (`inode_alloc.rs:365-369`). If the counter is also absent or unreadable, the first allocations walk every live id from 1. That follows from maintainer decision (3) and is still far better than the base, which panics or hands out the root id.
<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. No introduced correctness bugs or actionable reuse, simplification, or efficiency issues found in this diff.

Reviewed the allocator, bounded seed, audit handling, retirement-prefix helper, production call sites, and changed tests against the read-only target. The explicitly deferred #1249 interleaving remains outside this review's findings.

Validation evidence: frozen logs show all 12 binding tests passing post-fix, 11 failing pre-fix, both new DST tests passing, and the CI and TiKV feature checks passing. Gates were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and commit integrity, fragment-retirement safety, audit/event log; boundaries: gateway/CLI → zonal metadata commit authority and custodian retirement state (§14.1–§14.2).

- No security findings. The allocator strengthens occupied-ID checks through an exact-byte counter CAS and atomic inode-absence precondition (`crates/core/src/inode_alloc.rs:224`), with a bounded retirement-range read that propagates errors (`crates/core/src/inode_alloc.rs:318`). Publication and retirement guards remain intact: no weakening found against **§14.5 Torn write / half-commit observable, Premature GC, or A name's id issued again**. Store calls stop starting at budget expiry (`crates/core/src/inode_alloc.rs:234`, `crates/core/src/inode_alloc.rs:318`), preserving the resource bound relevant to **§14.5 Write-path DoS / resource exhaustion**. Audit quotes remain bounded and escaped (`crates/core/src/inode_alloc.rs:534`; **§14.4 Repudiation / Information disclosure**). No supply-chain expansion or threat-model inconsistency was identified.

Abuse-case coverage remains substantive (§14.6–§14.7): retirement exclusion, both overflow guards, slow reads, and concurrent allocation with ambiguous commits are asserted in `crates/server/tests/inode_allocator_safety.rs:243`, `crates/server/tests/inode_allocator_safety.rs:359`, `crates/server/tests/inode_allocator_safety.rs:1056`, and `crates/dst/tests/concurrency.rs:1102`. The changed lease test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:180`). Frozen `gate-logs/C4-ci.log` reports these and existing name-binding/GC tests passing; `gate-logs/C4-verify.log` records 12 passing post-fix tests and 11 pre-fix failures. No builds or tests were run for this review. The explicitly deferred #1249 interleaving is not reopened.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T5 Judgment — Confirm affected-path prior art across merged history and closed/rejected work before sign-off — the supplied target has one synthetic commit, no remote and no such audit evidence, so a superseding or previously rejected approach cannot be excluded (`review-prior-art.log:3`, `review-prior-art.log:20`, `brief.md:209`).
- [ ] Validation — fitness-to-purpose — Confirm that observed recovery/write behavior meets operational needs — long occupied runs can temporarily fail writes, and an in-flight backend call can outlast the two-second retry budget; automated safety results do not decide acceptable availability and latency (`docs/design/architecture/m4-first-deployment-blueprint.md:242`, `crates/server/tests/inode_allocator_safety.rs:967`).
- [ ] **The architecture doc says a lowered counter "no longer turns a new-key write into a `Conflict`". That is false for an id that is in flight.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241`. Concrete case, run as a probe through the production path (`cli::alloc_inode`, `cli::cluster_store_put`, `write::write_new_object`, redb on disk). Writer W1 is handed id 1 and is still streaming its body. The counter is lowered to 1, as a restore or an operator edit would do. W2's new-key PUT walks to 1 (no `inode:1` yet, no obligation), claims it and commits. W1's create under 1 then answers `Conflict` for a key nobody else wrote. Probe output: `W1 handed id 1; W2 committed under id 1; W1's new-key create answered Conflict`. The patch's own DST leg is built to reach this state: `crates/dst/tests/concurrency.rs:882-885` (a counter lowered to `n` offers `n` again) and `:1389-1391` ("the create's own guard is what keeps two objects off one id"). The brief accepts this outcome ("two writers handed the same id cannot both commit"), so the code is fine and the doc is not. Docs currency is a merge requirement under the rubric. Fix: the sentence should say that a damaged counter no longer fails writes over ids already committed, but an id handed out and not yet created when the counter was lowered can be handed out again, and one of the two creates then answers `Conflict`.
- [ ] **Round-1 finding 4 ("left in place" reported without a re-read) is tested on the seed's path only. The allocator has its own give-up branch, and no test covers it.** `crates/core/src/inode_alloc.rs:257-263` calls `witness.settle(meta)` (`:499-517`) when an allocation that lost a compare-and-set over unparsable bytes gives up with budget left. Leg (F) (`crates/server/tests/inode_allocator_safety.rs:721-801`) drives only `seed_floor`'s `settle` (`inode_alloc.rs:392`). Diff coverage confirms `inode_alloc.rs:262` and `:501-514` never ran (`gate-logs/C4-diff-cov.log:1233`, `:1239-1244`). I ran two mutants of that branch:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The commit-time retirement guarantee lacks a concurrency mechanism.** `brief.md:78-80` requires the entire `retire:bytes:g:<id>:` range to be empty when allocation commits. The target's scans are separate reads (`crates/traits/src/lib.rs:1352`), and transaction preconditions constrain individual keys only (`crates/traits/src/lib.rs:1492`). After counter damage, a previously allocated writer can create and then retire/unlink the candidate between an allocator's emptiness read and its CAS: create does not guard the counter (`crates/core/src/metadata/ops.rs:17`), and unlink removes the inode while installing retirement evidence (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:515`). The inode can therefore be absent again and the counter unchanged while a retirement obligation now exists. An inode-absence guard plus a prior range read does not prove the promised invariant. Leg C preloads an obligation; the DST scenario specifies allocate/create writers, not this create/unlink race (`brief.md:37-40`, `brief.md:61-73`). Specify the protocol and a forced regression for this interleaving. If it requires transactional range guards or changes to retirement producers, declare that additional scope or invoke the STOP rule during Plan.
- [ ] **The budget acceptance rules contradict each other.** The DST leg requires every allocation to return within its budget (`brief.md:70-71`), but `brief.md:105-106` expressly permits an in-flight commit to run until the backend deadline. These are different bounds: the target allocator budget is 2 seconds (`crates/server/src/cli.rs:150`), while TiKV's default operation deadline is 50 seconds (`crates/metadata-tikv/src/lib.rs:175`, `crates/metadata-tikv/src/lib.rs:181`). Align the DST assertion with leg G's commit-start rule and specify the allowed completion bound; include a commit that crosses the retry deadline so the test distinguishes the two contracts.
- [ ] **Permanent skip history conflicts with required resets and reuse.** `brief.md:101-103` says that once an occupied id has been passed, “no later allocation re-examines it,” yet requires restarting from 1 at exhaustion; the tests also deliberately delete or rewind the counter (`brief.md:63-64`). An id skipped earlier can subsequently become free because unlink deletes its inode (`crates/core/src/metadata/ops.rs:184`). Finding the first free id after a reset requires reconsidering such ids, and the brief forbids new persisted record kinds (`brief.md:116`). Limit the no-re-examination promise to uninterrupted counter advancement, and state what progress guarantee survives a reset. Otherwise Do receives incompatible requirements.
- [ ] **The governing tracker evidence is unavailable.** This run contains neither `notes.json` nor `sources/`. `brief.md:5-6` delegates the exhaustion and budget policy to maintainer decisions (3) and (4), while `brief.md:158-161` relies on a parent brief and prior review that are also absent. The target's existing exhaustion comment instead describes failing closed (`crates/core/src/metadata/ops.rs:668-676`); the brief claims a later decision superseded that behavior. Embed the dated decision excerpts and relevant prior findings, with tracker references, so that policy change and the claimed resolution of earlier failures can be verified. The source alone cannot establish what the missing thread authorized.
- [ ] **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.
- [ ] **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.
- [ ] C5 Causal adequacy — Review the settled-round mutation results before claiming a surviving-mutant disposition — `C5-mutants` is pending with no log supplied, and its instance wrapper is unavailable in the supplied target; independent red→green and source review support the fix, but do not establish that missing result (`check-gates.json:69`).
- [ ] C5-mutants — Obtain and assess the scheduled settled-round result — no log or mutant dispositions accompany this pending, non-gating row (`check-gates.json:69`).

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — **The architecture doc says a lowered counter "no longer turns a new-key write into a `Conflict`". That is false for an id that is in flight.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241`. Concrete case, run as a probe through the production path (`cli::alloc_inode`, `cli::cluster_store_put`, `write::write_new_object`, redb on disk). Writer W1 is handed id 1 and is still streaming its body. The counter is lowered to 1, as a restore or an operator edit would do. W2's new-key PUT walks to 1 (no `inode:1` yet, no obligation), claims it and commits. W1's create under 1 then answers `Conflict` for a key nobody else wrote. Probe output: `W1 handed id 1; W2 committed under id 1; W1's new-key create answered Conflict`. The patch's own DST leg is built to reach this state: `crates/dst/tests/concurrency.rs:882-885` (a counter lowered to `n` offers `n` again) and `:1389-1391` ("the create's own guard is what keeps two objects off one id"). The brief accepts this outcome ("two writers handed the same id cannot both commit"), so the code is fine and the doc is not. Docs currency is a merge requirement under the rubric. Fix: the sentence should say that a damaged counter no longer fails writes over ids already committed, but an id handed out and not yet created when the counter was lowered can be handed out again, and one of the two creates then answers `Conflict`.; **Round-1 finding 4 ("left in place" reported without a re-read) is tested on the seed's path only. The allocator has its own give-up branch, and no test covers it.** `crates/core/src/inode_alloc.rs:257-263` calls `witness.settle(meta)` (`:499-517`) when an allocation that lost a compare-and-set over unparsable bytes gives up with budget left. Leg (F) (`crates/server/tests/inode_allocator_safety.rs:721-801`) drives only `seed_floor`'s `settle` (`inode_alloc.rs:392`). Diff coverage confirms `inode_alloc.rs:262` and `:501-514` never ran (`gate-logs/C4-diff-cov.log:1233`, `:1239-1244`). I ran two mutants of that branch:. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
