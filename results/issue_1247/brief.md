# core,server: the inode allocator stops trusting the counter (687.3)

> Do reads ONLY this file. Third of four children of #687, split at Plan round 2 on 2026-12-17.
> Builds on child-1 (CLI chunk ids no longer derive from the inode) and child-2 (name lookups
> hold their binding). Both are on your base. Line numbers are getwyrd/wyrd @ `origin/main`
> `41ef9cf`; re-locate them on your base.
>
> **Maintainer decisions this child follows** (taken with the maintainer at #687's Plan round 2
> on 2026-12-17, after round 1's sign-off answered `iterate-plan`; recorded in the parent brief
> `results/issue_687/brief.md` header, not on the tracker thread), quoted:
> (3) "**a stray `inode:u64::MAX` must not stop new writes for good**: with no successor the
> allocator starts again from 1 and hands out the first free id";
> (4) "**the 2 s allocation budget is a retry budget**, not a strict deadline: no commit starts
> once it is spent, and a commit in flight runs to the backend's own deadline".
> Decision (3) **supersedes** the plan in the doc comment at
> `crates/core/src/metadata/ops.rs:668-676`, which says the allocator should "fail closed there
> rather than wrap". Rewrite that paragraph to say what the allocator now does; do not
> implement fail-closed. Decision (3) answers round 1's adversary finding that a fail-closed
> allocator leaves a store with one stray `inode:u64::MAX` unable to create objects for good
> (`results/issue_687/iteration-v1/check-advisory-adversary.md:14`), against principle C-1.

- **Slug:** inode-allocator-stops-trusting-the-counter
- **Track:** alpha
- **Defect:** `alloc_inode` (`crates/server/src/cli/store.rs:86-119`) returns whatever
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
- **Success criterion:** the NEW file `crates/server/tests/inode_allocator_safety.rs` passes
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
- **Falsifiability:** assertion-red, in-process, on the base this child builds on (main + child-1
  + child-2). (A)/(B): `b` answers `Conflict`. (C): the obligated id is handed out. (D): panic or
  `Ok(0)`. (E): every allocation fails. (F): the seed does not return. Name in `build-notes.md`
  any leg that is green on the base and why it stays. Record the base commit and RED counts.
- **Invariant to restore:** an id is handed out only when nothing durable is keyed by it — no
  inode record and no outstanding `retire:bytes:g:<id>:` obligation — as the allocator observes
  it. Two writers handed the same id cannot both commit. The id space never wraps, never yields
  ROOT, and is never closed for good while free ids remain. Every allocation and seed finishes in
  bounded time, and a seed that gives up never leaves the store unable to allocate (parent
  invariants (ii), (iv), narrowed at plan review as below). One core module owns every write of
  `meta:next_inode`.
  **Protocol, and what it does not cover.** A store precondition constrains one key, never a
  range (`Precondition`, `crates/traits/src/lib.rs:1492`), and scans are separate reads
  (`:1352`). So the guarantee is in two parts: (1) the allocation's own commit carries
  `require_absent(inode_key(id))` beside the counter compare-and-set, so the inode half holds
  **at the commit**; (2) the `retire:bytes:g:<id>:` range is read empty **after** the counter
  read and before that commit, so the retirement half holds **at that read**. "Two writers
  cannot both commit" is the create's own `require_absent(inode_key(id))`
  (`crates/core/src/metadata/ops.rs:59-73`). One interleaving is left open, on purpose: after
  the counter was damaged, a writer that was handed the same id **earlier** creates it and then
  unlinks it (which installs a retirement obligation, `retirement.rs:515-518`) between this
  allocator's range read and its commit. The cost is bounded and loses nothing: the reused
  object's later retirement at the same version is refused by `install`'s
  `require_absent(obligation key)` (`retirement.rs:515-518`; multipart, `complete.rs:1933`) and
  answers `Conflict` until the custodian drains the old obligation. No bytes or records of
  either object are touched. Closing it needs a range precondition in the `MetadataStore` trait
  or a change to the retirement producers, both out of this child's scope. It is deferred to
  getwyrd/wyrd#1249 (see Scope, "Markers and docs").
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** wave 3. Depends on child-1 and child-2: this allocator re-issues deleted ids,
  which is safe only once chunk ids leave the inode and name lookups hold their binding.
  Child-4 depends on this.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size budget:** the largest child. Moving the allocator and seed with their doc comments
  counts on both sides of the diff (~35 KB); with the logic, the DST leg and the new test, aim
  under 90 KB.
- **Scope:**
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
- **Repro instruction:** on `origin/main` (`41ef9cf`), put `a`, delete `meta:next_inode`, put
  `b`: `b` answers `Conflict`. Set `meta:next_inode` to `u64::MAX` and call `alloc_inode`: it
  panics in a debug build.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/inode_allocator_safety.rs` (new). It must be the patch's
  **only** new test file. The per-fix gate runs every added test in one `cargo test` invocation
  and adds `--cfg madsim` when any added test needs it, and `wyrd-server` does not compile under
  `--cfg madsim`; a second, new DST file would leave both with no test run. So the DST leg is
  **appended to the existing** `crates/dst/tests/concurrency.rs` (`#![cfg(madsim)]`, `:36`). Do
  not add a new file under `crates/dst/tests/`. Gate dry-run on the expected file set:
  `ADDED_TEST crates/server/tests/inode_allocator_safety.rs`, `CRATE crates/core`,
  `CRATE crates/server`, `CRATE crates/dst`.
- **Verification posture:** DEFAULT for the binding test: red on this child's base (the wave's
  folded branch, main + child-1 + child-2), green with the fix, at Check (C4-verify). The DST leg
  is **net-new coverage**: it calls the core allocator API this child adds, so it has no pre-fix
  red to flip and C4-verify does not run it. Its green is confirmed at Check by the gating C4-ci
  (`cargo xtask ci` runs `cargo xtask dst`). Do demonstrates its red with a temporary negation
  (drop the occupied-id refusal, or the retirement-key refusal, from the core allocator), runs
  `cargo xtask dst` to see it fail, restores it, and records the failing seed and assertion in
  `build-notes.md`. Built and exercised at Check: the core allocator and seed through the binding
  test; the DST leg through C4-ci.
- **Citations expected:** cite `path:line` on the target branch for every change. Peer callsites
  to mirror: core code that needs a wait and a clock but has no runtime, `CreateRuntime`
  (`crates/core/src/multipart/create.rs:72-87`), its production impl `GatewayRuntime`
  (`crates/server/src/multipart.rs:1252`) and its simulator impl `SimRuntime`
  (`crates/dst/tests/multipart_admission.rs:199`); seeded DST with commit ambiguity,
  `crates/dst/tests/multipart_admission.rs:1-60`; a counter replacement attributed on the audit
  seam, `attribute_unreadable_next_inode` (`crates/server/src/cli/store.rs:281`, called at
  `:221-229`); the retirement key layout (`crates/core/src/multipart/keys.rs:688-697`); a bounded
  allocator test over a perpetual-conflict store (`crates/server/tests/backend_selection.rs:128-131`).
  Existing tests that must stay green: #652's counter-repair race
  (`the_counter_repair_yields_to_an_allocator_that_won_the_race`,
  `crates/server/tests/gateway_recover_totality.rs:515`), the unparseable-counter recover test
  (`:387`), `crates/server/tests/backend_selection.rs:81-131`, `gateway_multi_writer.rs:282`,
  `s3_bucket_delete.rs:904`, and the other callers in `s3_http_wire.rs` and
  `s3_multipart_complete.rs`. A test whose *setup* relied on the allocator handing out an
  occupied id (round 1 found `gateway_lease_expiry.rs`, which forces a create conflict by
  pre-occupying the inode) is reworked to test the same thing another way, and
  `build-notes.md` names each one and why; no test's assertion is weakened.
- **Prior-art check (triage cycles):** parent #687 (bundle `results/issue_687/`; siblings
  #1245 child-1, #1246 child-2, #1248 child-4, per `split-lineage.json`). Round 1's
  `inode_alloc.rs` (`results/issue_687/iteration-v1/patch.diff`) is the starting point. The
  round-1 findings this child carries, as listed in the parent brief's "Round-1 findings carried
  into the children": version-1 collision with an outstanding `retire:bytes:g:<id>:<v>`
  (`iteration-v1/check-advisory-code-review.md:3`) → (C); audit lost when a counter repair
  answers `CommitUnknownResult` → (E); "left in place" reported without re-reading the counter
  → (F); the DST ledger skipped creates with an unknown result → DST ledger; a commit started
  after the budget was spent → (G); the DST leg mints with its own minter, so it must not claim
  the fragment harm (`check-advisory-adversary.md:18`) → DST leg. Round 1's leg 4 asserted
  `Err` at `u64::MAX`; maintainer decision (3) replaced that with "start again from 1".
- **Disposition hint:** likely-fix
- **Depends on:** 1245, 1246

Plan-review response: all four findings accepted and the brief revised: the invariant states the two-part protocol (inode absence pinned in the allocation's commit; the retirement range checked at a read before it) and names the one interleaving left open (a stale-handed writer creating and unlinking the id inside the allocator's read-to-commit window). That race costs a temporary `Conflict`, never lost data, and is deferred to a follow-up issue with a code marker. The maintainer confirmed this narrowing of the parent's invariant (ii) on 2026-12-17, and the race is filed as getwyrd/wyrd#1249. The DST budget assertion now matches leg (G) (a commit started in budget may finish after it, up to a fixed per-commit bound), and both legs force such a commit. "No re-examination" now covers only a counter moving forward undisturbed, and the brief states what progress survives a reset. Maintainer decisions (3) and (4) are quoted with their source, and the brief says the fail-closed comment at `ops.rs:668-676` is superseded.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix and test budget expiry between metadata reads before treating allocation as bounded — an empty store with 3-second reads returns after 9 seconds against the documented 5-second limit (`crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `review-slow-reads.log:9`).; **The documented bound "returns no later than the budget plus one store call" is false, and the test that claims to prove it cannot catch the cause.** `crates/core/src/inode_alloc.rs:36`; the same claim is in the leg-(G) message at `crates/server/tests/inode_allocator_safety.rs:908-909`. The deadline is checked at :193 and not again until :284 or :216, and up to three reads can run in between (:196, :294, :300-302). Probe with 1500 ms reads: the allocation returned after 4.5 s; the doc's bound would be 3.5 s. T4-batch-review already blocks on this (`inode_alloc.rs:207`, `:279`). What T4 did not say is why the evidence missed it. First, the `Slow` wrapper delays only `inode:` gets (`inode_allocator_safety.rs:793-796`), never the counter get or `scan_page`, so `took <= BUDGET + READ.max(COMMIT)` (:908) cannot fail on this defect. Second, the DST bound `IA_CALL_BOUND_MS` (`crates/dst/tests/concurrency.rs:839`, asserted at :1092) is 2510 ms wide because it includes the stall, so about 30 ms of reads past the deadline never trips it. Fix either the code or the doc, and make the wrapper delay every read so the leg actually tests the bound it names.; **The architecture doc promises "never a failed write", but the patch's own test asserts a failed allocation.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241` says an absent, lowered or unparsable counter "costs a walk past occupied ids, never a failed write". Against that: `crates/server/tests/inode_allocator_safety.rs:912` asserts `first.is_err()` for 60 occupied ids at 50 ms per read, and the brief says the allocator fails "only when no free id is found within the budget". My probe below saw 2 failed allocations for 1000 occupied ids at 5 ms per read. The rubric makes docs currency a merge requirement. The paragraph should say that a long run of occupied ids makes allocations fail until progress writes move the counter past it.; `crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `crates/core/src/inode_alloc.rs:301`: **Recheck the retry budget between metadata reads.** After reading the counter, allocation enters `walk` unconditionally; `is_free` then reads the inode and scans retirement obligations without checking the deadline between calls. On an empty store where each call successfully returns after 3 seconds, allocation takes 9 seconds before reporting budget exhaustion, exceeding the documented 2-second budget plus one 3-second store call. Slow backends therefore keep new-key PUTs waiting through additional calls after the budget is spent. Check the deadline before starting each subsequent read, while preserving the rule that an in-flight commit may finish. Add a paused-time regression delaying the counter read and retirement scan as well as the inode read: the current wrapper at `crates/server/tests/inode_allocator_safety.rs:792` delays only inode reads, leaving this path uncovered. This is the single defect repeated by the three frozen T4 batch-review findings.; **Allocation continues metadata work after its retry budget expires.** At `crates/core/src/inode_alloc.rs:207`, a counter read that exhausts the budget still enters `walk`; `crates/core/src/inode_alloc.rs:294` and `crates/core/src/inode_alloc.rs:300` can then start an inode read and a retirement scan without another deadline check. This weakens the write path's resource bound under slow metadata responses: PUT and multipart completion can retain their tasks and issue further backend work beyond the documented budget plus one store call (`crates/core/src/inode_alloc.rs:33`). Each call remains backend-bounded, and publication still fails closed; the concern is availability, not an unbounded wait or data exposure. Check the same monotonic budget before each additional read while preserving completion of a commit started within budget. Add paused-clock coverage for counter and retirement reads crossing expiry, asserting that no subsequent call starts and the total duration stays within budget plus one call; the current wrapper delays only inode reads and commits (`crates/server/tests/inode_allocator_safety.rs:792`). Threat model: **§14.5 Write-path DoS / resource exhaustion; §14.6 abuse-case verification**. The frozen T4 review independently reports this same deadline defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — **Neither `u64::MAX` guard is tested. Either one can be broken and all 11 tests still pass.** `crates/core/src/inode_alloc.rs:226` computes `id + 1`. Two guards keep that from overflowing: the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`) and the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`). Leg (D) always puts records at **both** `u64::MAX` and `u64::MAX - 1` (`crates/server/tests/inode_allocator_safety.rs:309-310`). That means the walk always finds `u64::MAX` occupied and steps past it, so neither guard decides anything. I ran each mutant against the 11 binding tests in a scratch copy, and both passed:. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — **The architecture doc says a lowered counter "no longer turns a new-key write into a `Conflict`". That is false for an id that is in flight.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241`. Concrete case, run as a probe through the production path (`cli::alloc_inode`, `cli::cluster_store_put`, `write::write_new_object`, redb on disk). Writer W1 is handed id 1 and is still streaming its body. The counter is lowered to 1, as a restore or an operator edit would do. W2's new-key PUT walks to 1 (no `inode:1` yet, no obligation), claims it and commits. W1's create under 1 then answers `Conflict` for a key nobody else wrote. Probe output: `W1 handed id 1; W2 committed under id 1; W1's new-key create answered Conflict`. The patch's own DST leg is built to reach this state: `crates/dst/tests/concurrency.rs:882-885` (a counter lowered to `n` offers `n` again) and `:1389-1391` ("the create's own guard is what keeps two objects off one id"). The brief accepts this outcome ("two writers handed the same id cannot both commit"), so the code is fine and the doc is not. Docs currency is a merge requirement under the rubric. Fix: the sentence should say that a damaged counter no longer fails writes over ids already committed, but an id handed out and not yet created when the counter was lowered can be handed out again, and one of the two creates then answers `Conflict`.; **Round-1 finding 4 ("left in place" reported without a re-read) is tested on the seed's path only. The allocator has its own give-up branch, and no test covers it.** `crates/core/src/inode_alloc.rs:257-263` calls `witness.settle(meta)` (`:499-517`) when an allocation that lost a compare-and-set over unparsable bytes gives up with budget left. Leg (F) (`crates/server/tests/inode_allocator_safety.rs:721-801`) drives only `seed_floor`'s `settle` (`inode_alloc.rs:392`). Diff coverage confirms `inode_alloc.rs:262` and `:501-514` never ran (`gate-logs/C4-diff-cov.log:1233`, `:1239-1244`). I ran two mutants of that branch:. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — C5 Causal adequacy — Preserve attribution when a counter-repair future is cancelled — a repair can become durable while its damaged bytes disappear without an audit event; both allocator and seed probes reproduce it (`crates/core/src/inode_alloc.rs:240`, `crates/core/src/inode_alloc.rs:387`, `review-audit-cancel.log:4`, `review-audit-cancel.log:15`).; **A cancelled allocation can destroy unreadable counter bytes with no audit event.** This confirms the blocking T4 finding with a reproduction. `crates/core/src/inode_alloc.rs:240-241` awaits the claim commit and only then calls `witness.resolved(...)`. `DamageWitness` (`inode_alloc.rs:454-459`) has no `Drop`, so if the future is dropped while that commit is in flight, nothing is logged. A PUT future is dropped when the client disconnects or the HTTP/2 stream is reset (`axum::serve`, `crates/gateway-s3/src/lib.rs:346`). Probe: the counter is set to `not-a-number`, and a wrapper store applies each commit and then holds the reply. `tokio::time::timeout(200ms, alloc_inode(..))` stands in for the disconnect. Output: `before=Some(b"not-a-number") after=Some(b"2") cancelled=true audit_event=false`, and the captured log is empty. This path is new: before the patch, only the startup seed replaced the bytes, and clients cannot cancel the seed. Fix: mark the replacement as in flight before the await, and in `Drop` report any in-flight replacement as `outcome-unknown`. Add a leg that drops the future mid-commit.; **No test checks that the result of the "left in place" re-read decides the outcome, so round-1 finding 4 can come back unnoticed.** `crates/core/src/inode_alloc.rs:505-512` compares the re-read bytes and picks `left-in-place` or `superseded-by-a-concurrent-writer`. I made a mutant that does the read but ignores its result (`Ok(now) if now.as_ref() == Some(&bytes)` → `Ok(_now) if true`). It passes all 13 tests in `inode_allocator_safety.rs`, all 4 in `gateway_recover_totality.rs`, and the core unit tests. The legs at `crates/server/tests/inode_allocator_safety.rs:779-787` and `:882-891` only check that a re-read happened and that it found the same bytes. `gateway_recover_totality.rs:547-548` checks `superseded` only through the loop's own re-read (`observe`, `inode_alloc.rs:471-479`), never through `settle`. Diff coverage agrees: `inode_alloc.rs:511-516` never ran (`gate-logs/C4-diff-cov.log:1236-1240`). A probe kills the mutant: every conditional commit answers `Conflict`, and on the 8th one a peer writes `999` first. The real code then logs `superseded` (`left=false superseded=true`). The mutant logs `left-in-place` over bytes that are already gone. Add that leg for the seed, and one for the allocator's give-up path.; `crates/core/src/inode_alloc.rs:240`: **Preserve counter-repair attribution on cancellation.** Normal PUT awaits the allocator directly (`crates/server/src/lib.rs:404`). If a networked repair commits but the request future is dropped before its reply, `witness.resolved()` never runs. `DamageWitness` has no drop attribution and only records pending bytes after a returned conflict (`crates/core/src/inode_alloc.rs:494`), so the new allocation-time repair can erase the damaged bytes without an audit event. Register the repair before awaiting its commit and retain cancellation-safe attribution that reports `outcome-unknown` when dropped, without duplicating normal completion events. Add a regression whose commit applies the replacement and suspends, then drop the allocation and assert one audit event containing the damaged bytes and unknown outcome. The existing unknown-result test awaits completion (`crates/server/tests/inode_allocator_safety.rs:697`), so it cannot cover this case. This confirms the frozen T4 batch-review finding.; **Cancellation can discard the evidence of a counter repair.** At `crates/core/src/inode_alloc.rs:240`, the new allocation-time repair awaits the counter CAS before calling `witness.resolved`. The PUT path awaits this allocator directly (`crates/server/src/lib.rs:404`). If that future is cancelled while the backend commit is in flight, the replacement may land without any audit event: `DamageWitness` has no drop attribution and does not arm the first repair before the await (`crates/core/src/inode_alloc.rs:454`). Subsequent allocations see a readable counter, so the overwritten damage is no longer attributable. Previously allocation rejected these bytes; this diff introduces their destructive repair on the request path. Preserve a cancellation-safe audit guard before submitting the repair, reporting `outcome-unknown` when dropped. Add a regression that cancels during a pending repair commit and requires that attribution; the returned-`CommitUnknownResult` test at `crates/server/tests/inode_allocator_safety.rs:682` does not exercise cancellation. Threat model: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation; §14.6 abuse-case verification** (ADR-0011, decision 1).; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T2 Shape — Accept the 162,340-byte, 15-file patch against the brief's under-90 KB aim — the move and expanded regression coverage substantially exceed the planned review size, although the functional scope stays within allocator repair (`brief.md:131`, `review-checks.log:3`).; **The DST leg never starts a progress write, so the new concurrent counter write has no seeded Tier-0 coverage** (rubric, *Test fidelity*: "a new destructive or concurrent path lands with seeded Tier-0 DST coverage"). The progress write is the commit at `crates/core/src/inode_alloc.rs:222` + `:230-232`. It is new in this patch, contended (a compare-and-set on the shared counter) and destructive (it can replace unparsable bytes, with the witness on the `claim == None` path). The probe: I put `panic!` immediately before that commit, firing only when `claim` is `None`, then ran `cargo test -p wyrd-dst --test concurrency -- the_allocator` (`RUSTFLAGS=--cfg madsim`, `MADSIM_TEST_NUM=50`). Both legs **passed**, so no progress commit started in the 24-seed sweep or in the 50 random seeds. The reason: DST walks cover a handful of ids (`crates/dst/tests/concurrency.rs:823-825`) at ≤ 8 ms per call (`:827`), so a walk never reaches `walk_until`, which is half the remaining budget (`inode_alloc.rs:214`). The only call long enough is the 2.5 s stall (`concurrency.rs:833`), and that also spends the budget, so `inode_alloc.rs:227` refuses the commit. The only test that runs progress writes is the sequential `a_walk_longer_than_the_budget_keeps_its_progress` (`crates/server/tests/inode_allocator_safety.rs:1343`): one writer, no commit ambiguity, no damage racing it. A scratch probe found the behaviour correct, so this is a gap, not a bug. The probe ran 8 concurrent `cli::alloc_inode` callers over 600 occupied ids on redb, with 5 ms reads and 7 ms commits. Each writer lost one allocation, then all got distinct free ids 601–608 and the counter ended at `609`. Fix: add a seed-chosen phase to the DST leg in which a walk passes `walk_until` with budget left (a longer occupied run after the damage, or slow reads that are not the stall). Then assert at least one progress commit per sweep, ideally one the ambiguity nemesis strikes.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
