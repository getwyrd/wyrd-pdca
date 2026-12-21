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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (17 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.1% — 246 of 256 instrumentable changed lines executed (floor 80%); 256 of 703 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.59s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1247: the repair of inode allocation and startup seeding over damaged counters has no identified implementation defect; patch-size acceptance and fitness-to-purpose remain human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The contract distinguishes commit-time inode exclusion, read-time retirement exclusion, restart at ID 1, and a retry budget; the accepted #1249 boundary is explicit (`brief.md:99`, `crates/core/src/inode_alloc.rs:17`, `crates/core/src/inode_alloc.rs:320`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing production changes while retaining the unchanged binding test produced 16 assertion/timeout failures and one expected passing budget leg; the base compiled (`review-red.log:143`, `crates/server/tests/inode_allocator_safety.rs:1303`). |
| C3 Change | PASS | Counter updates have one core owner, existing CLI signatures remain usable, and the change introduces no persisted namespace or write-phase reordering (`crates/core/src/inode_alloc.rs:230`, `crates/core/src/inode_alloc.rs:373`, `crates/server/src/cli/store.rs:80`). |
| C4 Verification (red→green) | PASS | Restoring the patch gives 17/17 passing binding tests; independent allocator DST and TiKV feature checks pass; frozen full CI passes, with the local Git-copy limitation documented below (`review-restored-green.log:26`, `review-ci.log:5132`, `review-tikv.log:204`, `gate-logs/C4-ci.log:5973`). |
| C5 Causal adequacy | PASS | Allocation no longer trusts the damaged counter: durable occupancy is checked and inode absence is pinned in the claim; cancellation preserves repair attribution. No capability-probe workaround was introduced (`crates/core/src/inode_alloc.rs:218`, `crates/core/src/inode_alloc.rs:314`, `crates/core/src/inode_alloc.rs:547`). |
| T1 Structure | PASS | Core uses the metadata trait and caller-owned monotonic runtime; CLI, gateway and multipart share that allocator without a concrete-backend dependency in core (`crates/core/src/inode_alloc.rs:112`, `crates/server/src/lib.rs:404`, `crates/server/src/multipart.rs:509`). |
| T2 Shape | NEEDS-HUMAN | Accept the 162,340-byte, 15-file patch against the brief's under-90 KB aim — the move and expanded regression coverage substantially exceed the planned review size, although the functional scope stays within allocator repair (`brief.md:131`, `review-checks.log:3`). |
| T3 Runtime | PASS | Slow counter/inode/retirement reads cannot start another store call after expiry; an in-flight commit may finish, and seed attempts terminate. Paused-time regressions and seeded simulation exercise these bounds (`crates/server/tests/inode_allocator_safety.rs:1399`, `crates/server/tests/inode_allocator_safety.rs:1310`, `crates/core/src/inode_alloc.rs:366`). |
| T4 Contribution | N/A | Contribution copy is absent by design; its substantive audit is owed at publication, not this Check. The frozen three-pass review and independent TiKV compile checks passed (`gate-logs/T4-contribution.log:10`, `gate-logs/T4-batch-review.log:13`, `review-tikv.log:204`). |
| T5 Judgment | PASS | Prior-art checks covered every affected path and closed/unmerged work; no competing allocator repair was found. Prior audit/cancellation findings now have direct regressions; the tracked #1249 deferral remains settled (`review-checks.log:8`, `crates/server/tests/inode_allocator_safety.rs:831`, `crates/server/tests/inode_allocator_safety.rs:1107`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the demonstrated PUT/recovery behavior meets the deployment's availability needs — long occupied runs can require failed attempts before progress reaches a free ID, and reset-reissued in-flight IDs can yield create conflicts; tests establish correctness, not production latency (`docs/design/architecture/m4-first-deployment-blueprint.md:242`, `docs/design/architecture/m4-first-deployment-blueprint.md:245`). |

No builder-fixable concern remains from this review. Source citations resolve under `$PDCA_TARGET`; bundle and reviewer-log citations resolve from this directory. The supplied target matches the patch, and the stash was fully restored (`review-checks.log:5`).

The independent red→green rerun used `cargo test --offline -p wyrd-server --test inode_allocator_safety`, keeping the new test while stashing the production patch. It reproduced the frozen result: 16 failures before, 17 passes after. The unchanged passing leg checks that a commit started within budget may finish afterward. The separate allocator DST tests also passed within `cargo xtask ci`, including the non-vacuity sweep (`review-ci.log:5131`).

The full local CI run exited 1 because the disposable base lacks `.github/advisory-db` in both HEAD and the index. Consequently its gitlink test failed and its dependency audit could not run (`review-ci.log:4625`, `review-ci.log:5317`, `review-checks.log:14`). This is a target-state caveat: the patch never changes that path. The frozen log records the actual pinned database fetch and successful dependency checks (`gate-logs/C4-ci.log:5254`, `gate-logs/C4-ci.log:5278`, `gate-logs/C4-ci.log:5300`). C4 does not claim an independent full-CI green.

The available checks otherwise ran successfully: spelling, docs lint/render/link audit, formatting, workspace clippy/build, the server regressions, conformance, statics/dependency-direction guards, and the full DST suite. Both additional TiKV clippy commands passed. The declared `typos` and docs-renderer dependencies were exercised, not substituted (`review-ci.log:2`, `review-ci.log:7`, `review-tikv.log:105`).

The frozen diff-coverage result is 246/256 instrumentable changed lines, 96.1%; 447 changed lines were unscored. Its instance-scoped wrapper was adjudicated from the captured log, not claimed as independently rerun (`gate-logs/C4-diff-cov.log:1215`, `gate-logs/C4-diff-cov.log:1238`). The frozen batched review reports three clean passes. The C5 mutation campaign is scheduled for the settled round and has no current result; it is not counted as passed (`check-gates.json:70`). Contribution-copy validation is N/A now and must rerun at publish.

Prior-art investigation queried merged history by all 15 affected paths, paginating to exhaustion, and compared the file lists of all 26 returned closed/unmerged PRs. The only rejected overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), a segmented-map change closed for being too large; it was not an allocator-repair rejection. Relevant merged predecessors include #427, #487 and #689. Results are retained in `review-prior-art.json`; no other checkout was inspected. `INTEGRATION.md` was absent from the supplied bundle and target, so no additional enumerated human-only checklist was available (`review-checks.log:8`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1247, inode allocator (round 5)

**Verdict: I could not refute the fix.** I re-ran the binding test in a scratch copy (17/17 green). I also ran the DST allocator legs under `--cfg madsim`, seven mutants of `crates/core/src/inode_alloc.rs`, and two probes. I found one coverage gap and no failing case.

## Finding

- NEEDS-HUMAN [impl] — **The DST leg never starts a progress write, so the new concurrent counter write has no seeded Tier-0 coverage** (rubric, *Test fidelity*: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage"). The progress write is the commit at `crates/core/src/inode_alloc.rs:222` + `:230-232`. It is new in this patch, contended (a compare-and-set on the shared counter) and destructive (it can replace unparsable bytes, with the witness on the `claim == None` path). The probe: I put `panic!` immediately before that commit, firing only when `claim` is `None`, then ran `cargo test -p wyrd-dst --test concurrency -- the_allocator` (`RUSTFLAGS=--cfg madsim`, `MADSIM_TEST_NUM=50`). Both legs **passed**, so no progress commit started in the 24-seed sweep or in the 50 random seeds. The reason: DST walks cover a handful of ids (`crates/dst/tests/concurrency.rs:823-825`) at ≤ 8 ms per call (`:827`), so a walk never reaches `walk_until`, which is half the remaining budget (`inode_alloc.rs:214`). The only call long enough is the 2.5 s stall (`concurrency.rs:833`), and that also spends the budget, so `inode_alloc.rs:227` refuses the commit. The only test that runs progress writes is the sequential `a_walk_longer_than_the_budget_keeps_its_progress` (`crates/server/tests/inode_allocator_safety.rs:1343`): one writer, no commit ambiguity, no damage racing it. A scratch probe found the behaviour correct, so this is a gap, not a bug. The probe ran 8 concurrent `cli::alloc_inode` callers over 600 occupied ids on redb, with 5 ms reads and 7 ms commits. Each writer lost one allocation, then all got distinct free ids 601–608 and the counter ended at `609`. Fix: add a seed-chosen phase to the DST leg in which a walk passes `walk_until` with budget left (a longer occupied run after the damage, or slow reads that are not the stall). Then assert at least one progress commit per sweep, ideally one the ambiguity nemesis strikes.

## Refutation attempts that failed

- **Red→green evidence.** The binding test drives production entry points only (`cli::alloc_inode`, `cluster_store_put`, `seed_next_inode_floor`, `Gateway::recover`). On the base, 16 legs fail on assertions or panics, including the overflow panic (`gate-logs/C4-verify.log:68`, `:88`) and the 20 s hang guard for the unbounded seed. One leg passes on the base: `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` (`inode_allocator_safety.rs:1310`), and the brief allows that. The gate's summary "17 test(s) ran red" (`gate-logs/C4-verify.log:153`) over-counts by one against its own `1 passed; 16 failed` (`:150`). That is the harness's wording, not a defect in the patch.
- **Mutants.** Each was run against `inode_allocator_safety`, `gateway_recover_totality`, `backend_selection` (24 server tests) and the core unit tests, then against the DST legs where those missed it:
  - Drop the claim's `require_absent(inode_key(id))` (`inode_alloc.rs:218`): **survives all 24 server tests and the core unit tests.** The DST catches it, but the plain mutant first fails the DST's *non-vacuity* check rather than the property. The ledger recognises a claim by that same precondition (`concurrency.rs:1064-1069`), so seed 10 reports "the damage was never in play (0 stale offers)". I swapped the precondition for an inert key the ledger still recognises. The 24-seed sweep then fails on the real property ("id 37 was handed out while durable state keyed by it existed"); the 50 random seeds of the other leg pass. So the guard is pinned, but only by some seeds of the supplementary DST sweep, and the first message a regression shows would point the wrong way.
  - Remove the budget check before the give-up re-read (`inode_alloc.rs:254`, `if !spent` → `if true`): survives the server tests. The DST catches it ("a Read started 2.56 s after its allocation began").
  - Remove the counter compare-and-set in `guarded` (`inode_alloc.rs:332`): caught (`gateway_recover_totality.rs:547`).
  - Let the walk use the whole budget (`inode_alloc.rs:214`): caught (`inode_allocator_safety.rs:1374`).
- **Overflow and the root id.** `id + 1` (`inode_alloc.rs:219`) cannot overflow: `start_of` (`:162-170`) and `after` (`:174-179`) never yield `u64::MAX` or `0`.
- **Budget.** Every store call is behind a budget check (`:207`, `:227`, `:254`, `:311`, `:317`). Every path I traced (straddling commit then `Conflict`, progress commit then `continue`, backoff give-up then re-read) starts at most one call after the deadline.
- **Obligation check.** `obligations.is_empty()` on a one-item `scan_page` (`inode_alloc.rs:323-326`) is sound: the trait makes an empty page always terminal (`crates/traits/src/lib.rs:1387-1389`). Generation obligations are bytes-only (`crates/core/src/multipart/retire.rs:497-503`), so scanning only `retire:bytes:g:<id>:` misses nothing.
- **Other durable state keyed by an inode.** Segments are keyed by a random nonce (`crates/core/src/metadata/segmented.rs:475`) and pending leases by chunk id. If a reset hands a multipart Complete's fresh id to another writer, the Complete ends after bounded rounds in a retryable `OperationAborted` (`crates/core/src/multipart/complete.rs:187`).
- **The rework of existing tests.** `gateway_lease_expiry.rs` now forces the losing PUT by refusing the dirent commit. `s3_http_wire.rs` swaps "PUT without recover fails" for "PUT without recover succeeds" and adds a check that `recover` seeds the counter above 1. Neither weakens an assertion.

## Notes for the human (no action asked)

- **Cost on the hot path.** Every allocation, even with a healthy counter, now makes four store calls instead of two: counter read `inode_alloc.rs:210`, inode read `:314`, obligation scan `:323`, commit `:232`. The compare-and-set window widens by two round trips. So in a burst of new-key PUTs over TiKV, each lost round takes about twice as long, and fewer writers fit in the 2 s budget (the #427 concern). The brief's "never hands out an occupied id" needs these reads, so this is the price of the design, not a defect.
- **`inode_alloc.rs:48-50` says "nothing durable derives from the inode id".** Orphan-mark events do name `g:<inode>:<version>`, and `crates/custodian/src/gc.rs:909` assumes "a token is never reused". After a reset re-issues id N, an old mark naming `g:N:1` is held as `draining-retirement` while the new object's `retire:bytes:g:N:1` is outstanding. That only delays reclaiming the old fragments, never deletes early. The base could already re-issue ids after damage, so I'm noting it, not filing it.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness defects or actionable reuse, simplification, or efficiency issues identified.

Reviewed the allocator, bounded seed and cancellation-safe audit witness (`crates/core/src/inode_alloc.rs:196`, `crates/core/src/inode_alloc.rs:357`, `crates/core/src/inode_alloc.rs:449`), shared retirement-range helper (`crates/core/src/multipart/keys.rs:714`), caller changes, and regression assertions (`crates/server/tests/inode_allocator_safety.rs:364`, `crates/server/tests/inode_allocator_safety.rs:831`, `crates/server/tests/inode_allocator_safety.rs:1399`, `crates/dst/tests/concurrency.rs:1102`). Citations were checked against `$PDCA_TARGET`. The explicitly deferred #1249 interleaving is not re-raised.

Validation used the frozen gate evidence: CI and seeded DST passed; the binding suite passed all 17 tests, with 16 failures and one passing test on the base; instrumentable diff coverage was 96.1%. Tests were not rerun and target source was not modified.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, fragment-retirement safety, audit/event log; boundaries: gateway/CLI → metadata authority, and metadata shared with custodian retirement processing (§14.1–§14.2).

No security findings. The diff strengthens allocator safety, availability and repair attribution; no weakened defence was identified.

- `crates/core/src/inode_alloc.rs:218` requires inode absence alongside the counter CAS; `crates/core/src/inode_alloc.rs:324` checks a bounded, inode-specific retirement range. Create-time fencing remains intact at `crates/core/src/metadata/ops.rs:63`. The range-read race explicitly deferred to #1249 at `crates/core/src/inode_alloc.rs:320` is not re-raised. Threat model: §14.5 Torn write / half-commit observable, Premature GC, and name/id reuse.
- `crates/core/src/inode_alloc.rs:207`, `:227` and `:311` enforce the same monotonic retry budget before additional store work; errors propagate without issuing an id. Slow counter, inode and retirement reads are covered at `crates/server/tests/inode_allocator_safety.rs:1399`. Threat model: §14.5 Write-path DoS / resource exhaustion; §14.6.
- `crates/core/src/inode_alloc.rs:231` arms repair attribution before committing; `:547` preserves unknown-outcome attribution on cancellation, while `:526` retains bounded, escaped logging. Cancellation regressions cover allocation and seeding at `crates/server/tests/inode_allocator_safety.rs:831` and `:854`. Threat model: §14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6.

Read-only review; no builds or tests run. Frozen C4 evidence reports all 17 allocator tests passing, plus the seeded allocator and name-binding concurrency tests. The changed lease-expiry test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`; §14.6–§14.7). No dependency, CI-action, authentication or transport changes occur in this diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T2 Shape — Accept the 162,340-byte, 15-file patch against the brief's under-90 KB aim — the move and expanded regression coverage substantially exceed the planned review size, although the functional scope stays within allocator repair (`brief.md:131`, `review-checks.log:3`).
- [ ] Validation — fitness-to-purpose — Decide whether the demonstrated PUT/recovery behavior meets the deployment's availability needs — long occupied runs can require failed attempts before progress reaches a free ID, and reset-reissued in-flight IDs can yield create conflicts; tests establish correctness, not production latency (`docs/design/architecture/m4-first-deployment-blueprint.md:242`, `docs/design/architecture/m4-first-deployment-blueprint.md:245`).
- [ ] **The DST leg never starts a progress write, so the new concurrent counter write has no seeded Tier-0 coverage** (rubric, *Test fidelity*: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage"). The progress write is the commit at `crates/core/src/inode_alloc.rs:222` + `:230-232`. It is new in this patch, contended (a compare-and-set on the shared counter) and destructive (it can replace unparsable bytes, with the witness on the `claim == None` path). The probe: I put `panic!` immediately before that commit, firing only when `claim` is `None`, then ran `cargo test -p wyrd-dst --test concurrency -- the_allocator` (`RUSTFLAGS=--cfg madsim`, `MADSIM_TEST_NUM=50`). Both legs **passed**, so no progress commit started in the 24-seed sweep or in the 50 random seeds. The reason: DST walks cover a handful of ids (`crates/dst/tests/concurrency.rs:823-825`) at ≤ 8 ms per call (`:827`), so a walk never reaches `walk_until`, which is half the remaining budget (`inode_alloc.rs:214`). The only call long enough is the 2.5 s stall (`concurrency.rs:833`), and that also spends the budget, so `inode_alloc.rs:227` refuses the commit. The only test that runs progress writes is the sequential `a_walk_longer_than_the_budget_keeps_its_progress` (`crates/server/tests/inode_allocator_safety.rs:1343`): one writer, no commit ambiguity, no damage racing it. A scratch probe found the behaviour correct, so this is a gap, not a bug. The probe ran 8 concurrent `cli::alloc_inode` callers over 600 occupied ids on redb, with 5 ms reads and 7 ms commits. Each writer lost one allocation, then all got distinct free ids 601–608 and the counter ended at `609`. Fix: add a seed-chosen phase to the DST leg in which a walk passes `walk_until` with budget left (a longer occupied run after the damage, or slow reads that are not the stall). Then assert at least one progress commit per sweep, ideally one the ambiguity nemesis strikes.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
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
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: iterated-to-Do
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T2 Shape — Accept the 162,340-byte, 15-file patch against the brief's under-90 KB aim — the move and expanded regression coverage substantially exceed the planned review size, although the functional scope stays within allocator repair (`brief.md:131`, `review-checks.log:3`).; **The DST leg never starts a progress write, so the new concurrent counter write has no seeded Tier-0 coverage** (rubric, *Test fidelity*: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage"). The progress write is the commit at `crates/core/src/inode_alloc.rs:222` + `:230-232`. It is new in this patch, contended (a compare-and-set on the shared counter) and destructive (it can replace unparsable bytes, with the witness on the `claim == None` path). The probe: I put `panic!` immediately before that commit, firing only when `claim` is `None`, then ran `cargo test -p wyrd-dst --test concurrency -- the_allocator` (`RUSTFLAGS=--cfg madsim`, `MADSIM_TEST_NUM=50`). Both legs **passed**, so no progress commit started in the 24-seed sweep or in the 50 random seeds. The reason: DST walks cover a handful of ids (`crates/dst/tests/concurrency.rs:823-825`) at ≤ 8 ms per call (`:827`), so a walk never reaches `walk_until`, which is half the remaining budget (`inode_alloc.rs:214`). The only call long enough is the 2.5 s stall (`concurrency.rs:833`), and that also spends the budget, so `inode_alloc.rs:227` refuses the commit. The only test that runs progress writes is the sequential `a_walk_longer_than_the_budget_keeps_its_progress` (`crates/server/tests/inode_allocator_safety.rs:1343`): one writer, no commit ambiguity, no damage racing it. A scratch probe found the behaviour correct, so this is a gap, not a bug. The probe ran 8 concurrent `cli::alloc_inode` callers over 600 occupied ids on redb, with 5 ms reads and 7 ms commits. Each writer lost one allocation, then all got distinct free ids 601–608 and the counter ended at `609`. Fix: add a seed-chosen phase to the DST leg in which a walk passes `walk_until` with budget left (a longer occupied run after the damage, or slow reads that are not the stall). Then assert at least one progress commit per sweep, ideally one the ambiguity nemesis strikes.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
