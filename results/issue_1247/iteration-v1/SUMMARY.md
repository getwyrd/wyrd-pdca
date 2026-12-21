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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (10 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 87.4% — 202 of 231 instrumentable changed lines executed (floor 80%); 231 of 631 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.69s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1247: make inode allocation safe after counter damage and bound startup recovery; one independently reproduced runtime defect needs implementation iteration.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The brief defines falsifiable damaged-counter cases, the retry-budget rule, and the accepted retirement-race boundary; the intended outcome is sufficiently specified (`brief.md:38`, `brief.md:100`, `brief.md:154`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the public-API regression test produced nine failures and one pass, including the overflow and unbounded seed (`review-red.log:90`; `crates/server/tests/inode_allocator_safety.rs:297`). |
| C3 Change | PASS | The change stays within the allocator/seed scope, preserves public CLI entry points and existing record namespaces, and updates the living architecture description (`crates/server/src/cli/store.rs:80`, `crates/core/src/inode_alloc.rs:227`, `docs/design/architecture/m4-first-deployment-blueprint.md:236`). |
| C4 Verification (red→green) | PASS | Restoring the patch independently changes the binding suite to 10/10 passing; the full DST command and 24 affected existing tests also pass; this does not establish the omitted slow-read bound (`review-green-restored.log:19`, `review-dst.log:480`, `review-existing-tests.log:43`). |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Fix and test budget expiry between metadata reads before treating allocation as bounded — an empty store with 3-second reads returns after 9 seconds against the documented 5-second limit (`crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `review-slow-reads.log:9`). |
| T1 Structure | PASS | A narrow caller-supplied clock keeps core runtime-independent and lets production and DST exercise the same allocator; counter writes have one owner (`crates/core/src/inode_alloc.rs:107`, `crates/server/src/lib.rs:1417`, `crates/dst/tests/concurrency.rs:1066`). |
| T2 Shape | PASS | Existing lease and legacy-recovery tests preserve their assertions under the new behavior; only one test file is added, and formatting/docs checks pass (`crates/server/tests/gateway_lease_expiry.rs:139`, `crates/server/tests/s3_http_wire.rs:790`, `review-scanners.log:3`). |
| T3 Runtime | FAIL | Allocation starts further metadata reads after its budget expires, extending caller latency by multiple backend calls; both 1.5-second and 3-second read schedules violate the stated completion bound (`crates/core/src/inode_alloc.rs:279`, `crates/core/src/inode_alloc.rs:300`, `review-slow-reads.log:4`). |
| T4 Contribution | FAIL | One confirmed review defect remains unresolved under the project's completion protocol; the batch's three reports describe that same defect, while contribution-artifact checking is N/A until publish (`AGENTS.md:221`, `gate-logs/T4-batch-review.log:13`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The counter-trust cause is addressed without a capability-probe workaround; the explicit #1249 deferral remains settled, and affected-path history plus closed/unmerged work reveals no conflicting allocator proposal (`crates/core/src/inode_alloc.rs:219`, `crates/core/src/inode_alloc.rs:299`, `review-prior-art.log:19`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Decide whether the damaged-store write and recovery behavior meets operational needs after the timing defect is corrected — passing local and simulated invariants cannot decide deployment fitness (`brief.md:38`, `docs/design/architecture/m4-first-deployment-blueprint.md:236`). |

**One finding: enforce the completion bound across slow reads (P2).** The allocator checks time before the counter read and before committing, but unconditionally enters `walk` after the counter read (`crates/core/src/inode_alloc.rs:196`, `crates/core/src/inode_alloc.rs:207`). `is_free` then performs an inode read followed by a retirement-range read without a time check between them (`crates/core/src/inode_alloc.rs:293`). Thus multiple backend calls can begin after expiry. This violates the module's explicit budget-plus-one-store-call guarantee (`crates/core/src/inode_alloc.rs:33`), increasing request latency when metadata is slow.

An independent harness linked the unchanged patched core and used paused Tokio time with an empty store whose successful reads each took a fixed duration. At 3 seconds per read, calls started at 0 seconds (counter), 3 seconds (inode), and 6 seconds (retirement range), and allocation returned `AllocBudgetSpent` at 9 seconds; the stated limit is 2 + 3 = 5 seconds. At 1.5 seconds per read it returned at 4.5 seconds against a 3.5-second limit. Both assertions failed (`review-slow-reads.log:4`, `review-slow-reads.log:9`). The harness source is `review-slow-reads.rs`; its executable reruns with `./review-slow-reads --nocapture` from this bundle.

Check the remaining budget before starting each subsequent store read, while allowing an already-started call/commit to finish. Add coverage that delays the counter read and retirement scan as well as the inode read. The supplied `Slow` wrapper delays only inode reads (`crates/server/tests/inode_allocator_safety.rs:792`); its counter and range reads cannot expose this case. The DST view uses at most 8 ms read jitter while its completion allowance includes a 2.5-second commit stall (`crates/dst/tests/concurrency.rs:827`, `crates/dst/tests/concurrency.rs:839`). The green suites therefore do not refute this finding. The three frozen batch findings are duplicates of this one issue, not three separate defects.

**Verification supports the intended repairs, with the timing exception above.** The disposable target matched the supplied patch: reverse-apply checking succeeded before and after the red→green rerun. Its synthetic base commit identifies source base `c0912b2b8479672800589ac441708df587109735`. Production source was restored after stashing; no fix was made during review. All source citations above are relative to `$PDCA_TARGET`; bundle evidence citations are relative to this report.

- Independent regression command: `cargo test --offline --locked -p wyrd-server --test inode_allocator_safety`; pre-fix 1 passed/9 failed, restored patch 10 passed. The budget-straddling commit test is the expected pre-fix pass (`review-red.log:90`, `review-green-restored.log:8`).
- Independent `cargo xtask dst` completed successfully, including clippy, the allocator campaign under the configured 50-seed sweep, and the 24-seed non-vacuity test (`xtask/src/main.rs:1780`, `crates/dst/tests/concurrency.rs:1343`, `review-dst.log:480`). Existing ignored cases stayed ignored; no claim is made for them.
- Independent `gateway_lease_expiry`, `gateway_recover_totality`, and `s3_http_wire` test targets passed 1, 4, and 19 tests respectively (`review-existing-tests.log:8`, `review-existing-tests.log:18`, `review-existing-tests.log:43`).
- Independent whitespace, rustfmt, typos, docs lint/render/link audit, statics, and conformance checks all passed (`review-scanners.log:1`). Both external dependencies named in `brief.md:173` were exercised; neither was substituted with a shim or code-read.

The remaining frozen gate evidence has the following disposition; full workspace CI, coverage instrumentation, and TiKV feature compilation were assessed from their captured logs rather than independently repeated.

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | Captured workspace checks complete successfully, including docs and DST; independent relevant reruns also pass (`gate-logs/C4-ci.log:5964`). |
| C4-verify | PASS | Actual captured assertions show nine pre-fix failures and ten post-fix passes, independently reproduced (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:99`). |
| C4-diff-cov | PASS | Captured coverage is 202/231 instrumentable changed lines, 87.4%; 400 unscored lines are explicitly excluded, not counted as covered (`gate-logs/C4-diff-cov.log:1206`, `gate-logs/C4-diff-cov.log:1248`). |
| C5-mutants | N/A | Scheduled for the settled round and still pending; no mutation result is claimed (`check-gates.json`, rule `C5-mutants`). |
| T4-batch-review | FAIL | Three reports identify the same slow-read defect, independently reproduced here (`gate-logs/T4-batch-review.log:13`). |
| T4-contribution | N/A | Publication artifacts are absent by design; the substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | Captured clippy invocations compile both the TiKV crate and server feature selection; this is compilation evidence, not a live-cluster run (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

**Prior art was checked by affected path.** GitHub main-history queries covered all 15 changed paths, including the allocator's former location in `cli.rs`. Related merged work includes #487's shared allocator, #689's recovery repair, and #1145's CLI split. File lists for all 26 returned closed/unmerged PRs were compared against the affected paths. The only overlap was #647's segmented-map work in `crates/server/src/lib.rs`, which does not implement this allocator repair. Queries, hashes, titles, and file intersections are retained in `review-prior-art.json`, summarized at `review-prior-art.log:1`. No additional human decision arises from that check. The diff is 133,425 bytes, above the brief's aspirational 90 KB aim, but its additional tests and allocator move stay within the named scope.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversary review — #1247 (the inode allocator stops trusting the counter)

How the probes were run: I copied `$PDCA_TARGET` into a scratch directory and built a small test against it, under paused tokio time. The test wraps real redb in a `MetadataStore` that delays reads and calls only `wyrd_server::cli::{alloc_inode, seed_next_inode_floor}`. I ran it once on the patched tree and once with the production changes stashed back to the base. The scratch directory has been removed.

## Findings

- NEEDS-HUMAN [human] — **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.

- NEEDS-HUMAN [impl] — **The documented bound "returns no later than the budget plus one store call" is false, and the test that claims to prove it cannot catch the cause.** `crates/core/src/inode_alloc.rs:36`; the same claim is in the leg-(G) message at `crates/server/tests/inode_allocator_safety.rs:908-909`. The deadline is checked at :193 and not again until :284 or :216, and up to three reads can run in between (:196, :294, :300-302). Probe with 1500 ms reads: the allocation returned after 4.5 s; the doc's bound would be 3.5 s. T4-batch-review already blocks on this (`inode_alloc.rs:207`, `:279`). What T4 did not say is why the evidence missed it. First, the `Slow` wrapper delays only `inode:` gets (`inode_allocator_safety.rs:793-796`), never the counter get or `scan_page`, so `took <= BUDGET + READ.max(COMMIT)` (:908) cannot fail on this defect. Second, the DST bound `IA_CALL_BOUND_MS` (`crates/dst/tests/concurrency.rs:839`, asserted at :1092) is 2510 ms wide because it includes the stall, so about 30 ms of reads past the deadline never trips it. Fix either the code or the doc, and make the wrapper delay every read so the leg actually tests the bound it names.

- NEEDS-HUMAN [impl] — **The architecture doc promises "never a failed write", but the patch's own test asserts a failed allocation.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241` says an absent, lowered or unparsable counter "costs a walk past occupied ids, never a failed write". Against that: `crates/server/tests/inode_allocator_safety.rs:912` asserts `first.is_err()` for 60 occupied ids at 50 ms per read, and the brief says the allocator fails "only when no free id is found within the budget". My probe below saw 2 failed allocations for 1000 occupied ids at 5 ms per read. The rubric makes docs currency a merge requirement. The paragraph should say that a long run of occupied ids makes allocations fail until progress writes move the counter past it.

- NEEDS-HUMAN [human] — **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.

- Gate claim that overstates (harness wording, not a patch defect): check-gates.json C4-verify says "10 test(s) ran red". `gate-logs/C4-verify.log` shows 9 failed and 1 passed on the base. The one that passed on the base is leg (G), `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end` (`crates/server/tests/inode_allocator_safety.rs:846`), and the brief expected that. The other 9 failed for the reasons the brief names, on the production path (`cli::alloc_inode` → `inode_alloc::allocate`, `crates/server/src/cli/store.rs:81`):
  - (A)/(B): `Conflict`.
  - (C): id 7 handed out.
  - (D): overflow panic in the base `store.rs`.
  - (E): parse error.
  - (F): the 20 s hang guard fired.

## Tried and could not refute

- **Other durable state keyed by an inode id.** Only `inode:` (`crates/core/src/metadata.rs:57`) and `retire:<mode>:g:` (`crates/core/src/multipart/keys.rs:716`) put an inode id in the key. Generation tokens are only ever built in `Bytes` mode (`crates/core/src/multipart/retire.rs:1317`, reached from `metadata/retirement.rs:413` and `multipart/complete.rs:2003`), so checking only `retire:bytes:g:<id>:` covers everything. `pending:`, orphan and segment keys use the chunk id, the fragment or the nonce instead.
- **Two holders of one id.** Both create paths require the inode key to be absent: `crates/core/src/metadata/ops.rs:63` and `crates/core/src/staged_publication.rs:1057-1058` (the multipart fresh flip).
- **Id space.** `after` (`inode_alloc.rs:164`) never returns 0 or `u64::MAX`, and `start_of` (:152) maps `u64::MAX` to 1, so the claim's `id + 1` (:222) cannot overflow.
- **One writer of the counter.** No production code outside `inode_alloc.rs` writes `meta:next_inode`. All callers delegate to core: `lib.rs:228`, `:403`, `multipart.rs:509`, `cli/store.rs:81`, `:92`.
- **Reworked tests.**
  - `gateway_lease_expiry.rs` still forces a losing PUT and keeps both of its assertions.
  - `s3_http_wire.rs` changes the no-recover case to expect a commit, which is correct for the new allocator. It also adds a check that recover seeds the counter before any PUT.
  - Neither test's assertions got weaker.
- **DST leg.**
  - An allocator with a strict deadline would drop the stalled commit, leave `straddles == 0`, and fail at `crates/dst/tests/concurrency.rs:1319`.
  - Removing the occupied-id refusal would make `ia_allocate` hit its retry limit and panic.
  - C4-ci ran the leg under 50 madsim seeds, plus its own 24-seed sweep.
  - The #1249 window is deferred and not raised again here.
<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `crates/core/src/inode_alloc.rs:301`: **Recheck the retry budget between metadata reads.** After reading the counter, allocation enters `walk` unconditionally; `is_free` then reads the inode and scans retirement obligations without checking the deadline between calls. On an empty store where each call successfully returns after 3 seconds, allocation takes 9 seconds before reporting budget exhaustion, exceeding the documented 2-second budget plus one 3-second store call. Slow backends therefore keep new-key PUTs waiting through additional calls after the budget is spent. Check the deadline before starting each subsequent read, while preserving the rule that an in-flight commit may finish. Add a paused-time regression delaying the counter read and retirement scan as well as the inode read: the current wrapper at `crates/server/tests/inode_allocator_safety.rs:792` delays only inode reads, leaving this path uncovered. This is the single defect repeated by the three frozen T4 batch-review findings.

No additional correctness or reuse/simplification/efficiency findings in this diff. Review used the read-only target and frozen gate evidence; no tests were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace and commit integrity, fragment-retirement safety, audit evidence; boundaries: L1 gateway/admin recovery → L4 metadata, including custodian-owned retirement state.

- NEEDS-HUMAN [impl] — **Allocation continues metadata work after its retry budget expires.** At `crates/core/src/inode_alloc.rs:207`, a counter read that exhausts the budget still enters `walk`; `crates/core/src/inode_alloc.rs:294` and `crates/core/src/inode_alloc.rs:300` can then start an inode read and a retirement scan without another deadline check. This weakens the write path's resource bound under slow metadata responses: PUT and multipart completion can retain their tasks and issue further backend work beyond the documented budget plus one store call (`crates/core/src/inode_alloc.rs:33`). Each call remains backend-bounded, and publication still fails closed; the concern is availability, not an unbounded wait or data exposure. Check the same monotonic budget before each additional read while preserving completion of a commit started within budget. Add paused-clock coverage for counter and retirement reads crossing expiry, asserting that no subsequent call starts and the total duration stays within budget plus one call; the current wrapper delays only inode reads and commits (`crates/server/tests/inode_allocator_safety.rs:792`). Threat model: **§14.5 Write-path DoS / resource exhaustion; §14.6 abuse-case verification**. The frozen T4 review independently reports this same deadline defect.

No other security findings. The diff strengthens occupied-id and retirement-obligation checks, preserves atomic creation and lease guards, and keeps damaged-counter audit output bounded and escaped. The explicitly deferred #1249 retirement race is not re-raised.

Read-only review using target source and frozen evidence: C4-ci and C4-verify passed, including the new allocator and seeded DST tests. No builds or tests were run here.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Fix and test budget expiry between metadata reads before treating allocation as bounded — an empty store with 3-second reads returns after 9 seconds against the documented 5-second limit (`crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `review-slow-reads.log:9`).
- [ ] Validation — fitness-to-purpose — Decide whether the damaged-store write and recovery behavior meets operational needs after the timing defect is corrected — passing local and simulated invariants cannot decide deployment fitness (`brief.md:38`, `docs/design/architecture/m4-first-deployment-blueprint.md:236`).
- [ ] **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.
- [ ] **The documented bound "returns no later than the budget plus one store call" is false, and the test that claims to prove it cannot catch the cause.** `crates/core/src/inode_alloc.rs:36`; the same claim is in the leg-(G) message at `crates/server/tests/inode_allocator_safety.rs:908-909`. The deadline is checked at :193 and not again until :284 or :216, and up to three reads can run in between (:196, :294, :300-302). Probe with 1500 ms reads: the allocation returned after 4.5 s; the doc's bound would be 3.5 s. T4-batch-review already blocks on this (`inode_alloc.rs:207`, `:279`). What T4 did not say is why the evidence missed it. First, the `Slow` wrapper delays only `inode:` gets (`inode_allocator_safety.rs:793-796`), never the counter get or `scan_page`, so `took <= BUDGET + READ.max(COMMIT)` (:908) cannot fail on this defect. Second, the DST bound `IA_CALL_BOUND_MS` (`crates/dst/tests/concurrency.rs:839`, asserted at :1092) is 2510 ms wide because it includes the stall, so about 30 ms of reads past the deadline never trips it. Fix either the code or the doc, and make the wrapper delay every read so the leg actually tests the bound it names.
- [ ] **The architecture doc promises "never a failed write", but the patch's own test asserts a failed allocation.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241` says an absent, lowered or unparsable counter "costs a walk past occupied ids, never a failed write". Against that: `crates/server/tests/inode_allocator_safety.rs:912` asserts `first.is_err()` for 60 occupied ids at 50 ms per read, and the brief says the allocator fails "only when no free id is found within the budget". My probe below saw 2 failed allocations for 1000 occupied ids at 5 ms per read. The rubric makes docs currency a merge requirement. The paragraph should say that a long run of occupied ids makes allocations fail until progress writes move the counter past it.
- [ ] **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.
- [ ] `crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `crates/core/src/inode_alloc.rs:301`: **Recheck the retry budget between metadata reads.** After reading the counter, allocation enters `walk` unconditionally; `is_free` then reads the inode and scans retirement obligations without checking the deadline between calls. On an empty store where each call successfully returns after 3 seconds, allocation takes 9 seconds before reporting budget exhaustion, exceeding the documented 2-second budget plus one 3-second store call. Slow backends therefore keep new-key PUTs waiting through additional calls after the budget is spent. Check the deadline before starting each subsequent read, while preserving the rule that an in-flight commit may finish. Add a paused-time regression delaying the counter read and retirement scan as well as the inode read: the current wrapper at `crates/server/tests/inode_allocator_safety.rs:792` delays only inode reads, leaving this path uncovered. This is the single defect repeated by the three frozen T4 batch-review findings.
- [ ] **Allocation continues metadata work after its retry budget expires.** At `crates/core/src/inode_alloc.rs:207`, a counter read that exhausts the budget still enters `walk`; `crates/core/src/inode_alloc.rs:294` and `crates/core/src/inode_alloc.rs:300` can then start an inode read and a retirement scan without another deadline check. This weakens the write path's resource bound under slow metadata responses: PUT and multipart completion can retain their tasks and issue further backend work beyond the documented budget plus one store call (`crates/core/src/inode_alloc.rs:33`). Each call remains backend-bounded, and publication still fails closed; the concern is availability, not an unbounded wait or data exposure. Check the same monotonic budget before each additional read while preserving completion of a commit started within budget. Add paused-clock coverage for counter and retirement reads crossing expiry, asserting that no subsequent call starts and the total duration stays within budget plus one call; the current wrapper delays only inode reads and commits (`crates/server/tests/inode_allocator_safety.rs:792`). Threat model: **§14.5 Write-path DoS / resource exhaustion; §14.6 abuse-case verification**. The frozen T4 review independently reports this same deadline defect.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- [ ] **The commit-time retirement guarantee lacks a concurrency mechanism.** `brief.md:78-80` requires the entire `retire:bytes:g:<id>:` range to be empty when allocation commits. The target's scans are separate reads (`crates/traits/src/lib.rs:1352`), and transaction preconditions constrain individual keys only (`crates/traits/src/lib.rs:1492`). After counter damage, a previously allocated writer can create and then retire/unlink the candidate between an allocator's emptiness read and its CAS: create does not guard the counter (`crates/core/src/metadata/ops.rs:17`), and unlink removes the inode while installing retirement evidence (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:515`). The inode can therefore be absent again and the counter unchanged while a retirement obligation now exists. An inode-absence guard plus a prior range read does not prove the promised invariant. Leg C preloads an obligation; the DST scenario specifies allocate/create writers, not this create/unlink race (`brief.md:37-40`, `brief.md:61-73`). Specify the protocol and a forced regression for this interleaving. If it requires transactional range guards or changes to retirement producers, declare that additional scope or invoke the STOP rule during Plan.
- [ ] **The budget acceptance rules contradict each other.** The DST leg requires every allocation to return within its budget (`brief.md:70-71`), but `brief.md:105-106` expressly permits an in-flight commit to run until the backend deadline. These are different bounds: the target allocator budget is 2 seconds (`crates/server/src/cli.rs:150`), while TiKV's default operation deadline is 50 seconds (`crates/metadata-tikv/src/lib.rs:175`, `crates/metadata-tikv/src/lib.rs:181`). Align the DST assertion with leg G's commit-start rule and specify the allowed completion bound; include a commit that crosses the retry deadline so the test distinguishes the two contracts.
- [ ] **Permanent skip history conflicts with required resets and reuse.** `brief.md:101-103` says that once an occupied id has been passed, “no later allocation re-examines it,” yet requires restarting from 1 at exhaustion; the tests also deliberately delete or rewind the counter (`brief.md:63-64`). An id skipped earlier can subsequently become free because unlink deletes its inode (`crates/core/src/metadata/ops.rs:184`). Finding the first free id after a reset requires reconsidering such ids, and the brief forbids new persisted record kinds (`brief.md:116`). Limit the no-re-examination promise to uninterrupted counter advancement, and state what progress guarantee survives a reset. Otherwise Do receives incompatible requirements.
- [ ] **The governing tracker evidence is unavailable.** This run contains neither `notes.json` nor `sources/`. `brief.md:5-6` delegates the exhaustion and budget policy to maintainer decisions (3) and (4), while `brief.md:158-161` relies on a parent brief and prior review that are also absent. The target's existing exhaustion comment instead describes failing closed (`crates/core/src/metadata/ops.rs:668-676`); the brief claims a later decision superseded that behavior. Embed the dated decision excerpts and relevant prior findings, with tracker references, so that policy change and the claimed resolution of earlier failures can be verified. The source alone cannot establish what the missing thread authorized.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — C5 Causal adequacy — Fix and test budget expiry between metadata reads before treating allocation as bounded — an empty store with 3-second reads returns after 9 seconds against the documented 5-second limit (`crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `review-slow-reads.log:9`).; **The documented bound "returns no later than the budget plus one store call" is false, and the test that claims to prove it cannot catch the cause.** `crates/core/src/inode_alloc.rs:36`; the same claim is in the leg-(G) message at `crates/server/tests/inode_allocator_safety.rs:908-909`. The deadline is checked at :193 and not again until :284 or :216, and up to three reads can run in between (:196, :294, :300-302). Probe with 1500 ms reads: the allocation returned after 4.5 s; the doc's bound would be 3.5 s. T4-batch-review already blocks on this (`inode_alloc.rs:207`, `:279`). What T4 did not say is why the evidence missed it. First, the `Slow` wrapper delays only `inode:` gets (`inode_allocator_safety.rs:793-796`), never the counter get or `scan_page`, so `took <= BUDGET + READ.max(COMMIT)` (:908) cannot fail on this defect. Second, the DST bound `IA_CALL_BOUND_MS` (`crates/dst/tests/concurrency.rs:839`, asserted at :1092) is 2510 ms wide because it includes the stall, so about 30 ms of reads past the deadline never trips it. Fix either the code or the doc, and make the wrapper delay every read so the leg actually tests the bound it names.; **The architecture doc promises "never a failed write", but the patch's own test asserts a failed allocation.** `docs/design/architecture/m4-first-deployment-blueprint.md:239-241` says an absent, lowered or unparsable counter "costs a walk past occupied ids, never a failed write". Against that: `crates/server/tests/inode_allocator_safety.rs:912` asserts `first.is_err()` for 60 occupied ids at 50 ms per read, and the brief says the allocator fails "only when no free id is found within the budget". My probe below saw 2 failed allocations for 1000 occupied ids at 5 ms per read. The rubric makes docs currency a merge requirement. The paragraph should say that a long run of occupied ids makes allocations fail until progress writes move the counter past it.; `crates/core/src/inode_alloc.rs:207`, `crates/core/src/inode_alloc.rs:294`, `crates/core/src/inode_alloc.rs:301`: **Recheck the retry budget between metadata reads.** After reading the counter, allocation enters `walk` unconditionally; `is_free` then reads the inode and scans retirement obligations without checking the deadline between calls. On an empty store where each call successfully returns after 3 seconds, allocation takes 9 seconds before reporting budget exhaustion, exceeding the documented 2-second budget plus one 3-second store call. Slow backends therefore keep new-key PUTs waiting through additional calls after the budget is spent. Check the deadline before starting each subsequent read, while preserving the rule that an in-flight commit may finish. Add a paused-time regression delaying the counter read and retirement scan as well as the inode read: the current wrapper at `crates/server/tests/inode_allocator_safety.rs:792` delays only inode reads, leaving this path uncovered. This is the single defect repeated by the three frozen T4 batch-review findings.; **Allocation continues metadata work after its retry budget expires.** At `crates/core/src/inode_alloc.rs:207`, a counter read that exhausts the budget still enters `walk`; `crates/core/src/inode_alloc.rs:294` and `crates/core/src/inode_alloc.rs:300` can then start an inode read and a retirement scan without another deadline check. This weakens the write path's resource bound under slow metadata responses: PUT and multipart completion can retain their tasks and issue further backend work beyond the documented budget plus one store call (`crates/core/src/inode_alloc.rs:33`). Each call remains backend-bounded, and publication still fails closed; the concern is availability, not an unbounded wait or data exposure. Check the same monotonic budget before each additional read while preserving completion of a commit started within budget. Add paused-clock coverage for counter and retirement reads crossing expiry, asserting that no subsequent call starts and the total duration stays within budget plus one call; the current wrapper delays only inode reads and commits (`crates/server/tests/inode_allocator_safety.rs:792`). Threat model: **§14.5 Write-path DoS / resource exhaustion; §14.6 abuse-case verification**. The frozen T4 review independently reports this same deadline defect.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
