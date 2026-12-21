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
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (11 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 88.6% — 217 of 245 instrumentable changed lines executed (floor 80%); 245 of 661 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.90s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1247: make inode allocation and startup seeding safe and bounded despite missing, stale, malformed, or exhausted counters.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The accepted requirements distinguish allocation-time safety, the retirement-read guarantee, restart from 1, and retry-budget semantics; A–G provide observable acceptance criteria (`brief.md:38`, `brief.md:100`, `brief.md:154`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the production changes while retaining the binding test produced assertion/runtime failures, not compilation failure: 10 failed and 1 passed (`review-red.log:96`); the in-flight-commit leg correctly remains green on the base. |
| C3 Change | PASS | The specified damaged-counter cases now succeed without allocating an observed occupied id or ROOT; inode absence is enforced at claim commit, retirement occupancy is checked separately, and unreadable-byte replacement preserves exact CAS attribution (`crates/core/src/inode_alloc.rs:223`, `crates/core/src/inode_alloc.rs:318`, `crates/core/src/inode_alloc.rs:480`). |
| C4 Verification (red→green) | PASS | Independent restoration gives 11/11 binding tests, both seeded allocator tests, and 75 related regressions passing; the frozen full-CI log also ends successfully (`review-restored-green.log:20`, `review-dst.log:249`, `review-regressions.log:118`, `gate-logs/C4-ci.log:5965`). |
| C5 Causal adequacy | NEEDS-HUMAN | Review the settled-round mutation results before claiming a surviving-mutant disposition — `C5-mutants` is pending with no log supplied, and its instance wrapper is unavailable in the supplied target; independent red→green and source review support the fix, but do not establish that missing result (`check-gates.json:69`). |
| T1 Structure | PASS | Core owns allocation and seeding through the existing metadata seam and a caller-supplied runtime; gateway and multipart no longer depend on the CLI allocator implementation (`crates/core/src/inode_alloc.rs:114`, `crates/server/src/lib.rs:403`, `crates/server/src/multipart.rs:509`). |
| T2 Shape | PASS | The persisted counter and retirement-key grammar remain compatible, no reservation namespace or write-phase reordering is introduced, and the living architecture describes the changed behavior (`crates/core/src/inode_alloc.rs:73`, `crates/core/src/multipart/keys.rs:714`, `docs/design/architecture/m4-first-deployment-blueprint.md:236`). |
| T3 Runtime | PASS | One monotonic clock bounds allocation calls, including reads; the seed has eight attempts, and independent slow-read, straddling-commit, and seeded concurrency tests pass (`crates/core/src/inode_alloc.rs:202`, `crates/core/src/inode_alloc.rs:318`, `crates/core/src/inode_alloc.rs:371`, `crates/dst/tests/concurrency.rs:1120`). |
| T4 Contribution | PASS | Prior-art investigation covered all 15 affected paths and closed/unmerged PR file lists; no conflicting allocator rejection was found, and the frozen three-pass review reports zero findings; contribution-artifact auditing is separately N/A until publish (`review-prior-art.json:1`, `gate-logs/T4-batch-review.log:10`, `gate-logs/T4-contribution.log:10`). |
| T5 Judgment | PASS | The patch remains within the authorized allocator scope, addresses the prior slow-read and documentation findings, and preserves the settled #1249 deferral; the guards enforce actual occupancy/deadline invariants rather than masking an eager capability dependency (`crates/server/tests/inode_allocator_safety.rs:985`, `crates/core/src/inode_alloc.rs:329`, `docs/design/architecture/m4-first-deployment-blueprint.md:242`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the demonstrated recovery behavior is suitable for the intended deployment — long occupied runs can still cause temporary write failures, and a call begun within budget may finish at the backend deadline; automated correctness evidence cannot decide operational tolerance (`docs/design/architecture/m4-first-deployment-blueprint.md:242`). |

No implementation defect was found. The independent reproduction and regression checks support the specified behavior; the outstanding evidence decision is the pending mutation assessment, alongside the required human fitness judgment. These are advisory judgments, not acceptance gates.

All source citations above refer to `$PDCA_TARGET`, the supplied disposable tree. Its synthetic base commit is `9e2be56`, identifying original base `c0912b2b8479672800589ac441708df587109735`. After restoration, all 15 patched file blobs match `patch.diff`, and `git diff --check` passes (`review-grounding.log:2`). No stale-target caveat applies. The new core source remained untracked during the red leg, but the stashed base crate root does not export it; the retained binding test compiled against the old public API.

Independent verification used these commands from the target, with `CARGO_TARGET_DIR` and `TMPDIR` confined to this leaf's cwd:

- `cargo test --offline -p wyrd-server --test inode_allocator_safety`, then `git stash push`, the same test, `git stash pop`, and the same test again: green 11/11, red 10 failures/1 pass, restored green 11/11 (`review-red-green.log:1`, `review-red.log:96`, `review-restored-green.log:20`).
- `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline -p wyrd-dst --test concurrency the_allocator_`: both tests passed, including the internal 24-seed non-vacuity sweep (`review-dst.log:245`, `crates/dst/tests/concurrency.rs:1394`). The assertions check call-start deadlines, occupancy at hand-out, actual damaged-counter exposure, acknowledged object contents, and unknown creates counted from durable state.
- `cargo test --offline -p wyrd-server --test gateway_recover_totality --test backend_selection --test gateway_multi_writer --test gateway_lease_expiry --test s3_http_wire --test s3_multipart_complete --test s3_bucket_delete`: all 75 tests passed (`review-regressions.log:3`).
- `cargo clippy --offline --workspace --exclude wyrd-dst --all-targets`, `cargo fmt --all -- --check`, `cargo xtask statics`, and `typos`: all exited 0 (`review-clippy.log:256`, `review-statics.log:3`; formatting and spelling produced no diagnostics).
- `python3 docs/publishing/tools/lint_docs.py` and `python3 docs/publishing/tools/render_site.py --check --out <leaf-local-output>`: lint passed, 100 pages rendered, and link audit passed (`review-docs-lint.log:1`, `review-docs-render.log:2`). The brief's named external dependencies, spelling and docs rendering, were exercised without substitutions.

The remaining frozen evidence supports only the following claims; the instance-scoped wrappers were not independently rerun:

| Gate | Verdict | Basis |
|------|---------|-------|
| C4-ci | PASS | The captured full run includes normal build/test/lint, dependency checks, statics, conformance, and DST, ending with all checks passed; this complements the narrower independent reruns (`gate-logs/C4-ci.log:5965`). |
| C4-verify | PASS | Its captured 10-failure/1-pass red and 11-pass green agree with the independent rerun (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:106`). |
| C4-diff-cov | PASS | The log reports 217/245 instrumentable changed lines executed, 88.6% against an 80% floor; 416 other changed lines are unscored, so this is not whole-diff coverage (`gate-logs/C4-diff-cov.log:1248`). |
| C5-mutants | NEEDS-HUMAN | Obtain and assess the scheduled settled-round result — no log or mutant dispositions accompany this pending, non-gating row (`check-gates.json:69`). |
| T4-batch-review | PASS | The captured three passes each report no findings and the union reports zero blocking findings (`gate-logs/T4-batch-review.log:10`). |
| T4-contribution | N/A | The contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). |
| host-tikv | PASS | The captured commands compile/check the TiKV crate and server feature arms successfully; this establishes feature compilation, not a live-cluster runtime test (`gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`). |

Prior-art checks queried main-branch commit history by each affected file path and compared the changed-file lists of all 26 returned closed/unmerged-search candidates against those paths (`review-prior-art.json:1`). One candidate was actually merged and was not treated as rejected. The only unmerged path overlap was [PR #647](https://github.com/getwyrd/wyrd/pull/647), on `crates/server/src/lib.rs`; its changes concerned segmented-map reads, and the [maintainer's closing comment](https://github.com/getwyrd/wyrd/pull/647#issuecomment-5137104571) required a smaller change. This patch does not resurrect that implementation. The allocator lineage also includes [#427](https://github.com/getwyrd/wyrd/pull/427), [#487](https://github.com/getwyrd/wyrd/pull/487), and [#689](https://github.com/getwyrd/wyrd/pull/689). The supplied parent-plan revisions and tracked #1249 deferral remain settled. The patch is 140,591 bytes, above the brief's approximately 90 KB aim; that is a soft size-target overrun, with no additional feature scope identified.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1247 (inode allocator stops trusting the counter)

I tried to break the fix and its proof. I could not break the production code. I found one real hole in the test evidence and one wrong count in the gate summary.

## Findings

- NEEDS-HUMAN [impl] — **Neither `u64::MAX` guard is tested. Either one can be broken and all 11 tests still pass.** `crates/core/src/inode_alloc.rs:226` computes `id + 1`. Two guards keep that from overflowing: the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`) and the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`). Leg (D) always puts records at **both** `u64::MAX` and `u64::MAX - 1` (`crates/server/tests/inode_allocator_safety.rs:309-310`). That means the walk always finds `u64::MAX` occupied and steps past it, so neither guard decides anything. I ran each mutant against the 11 binding tests in a scratch copy, and both passed:
  - Mutant 1 (delete the arm at `:164`): set the counter to `u64::MAX - 1` on an empty redb store and allocate twice. The real code returns `u64::MAX - 1`, then `1`. The mutant panics on the second call with `attempt to add with overflow` at `inode_alloc.rs:226`. This is the normal way to reach a counter of `u64::MAX`: handing out `u64::MAX - 1` writes exactly that, with no stray record involved.
  - Mutant 2 (`<` → `<=` at `:174`): put a record at `inode:<u64::MAX - 1>` only, with no `inode:<u64::MAX>`, and set the counter to `u64::MAX - 1`. The real code returns `1`. The mutant panics with the same overflow at `:226`.

  Nothing else would catch these. The DST leg never gets near the top of the id space, `inode_alloc.rs` has no `#[cfg(test)]` unit tests, and C5-mutants is deferred to the settled round. This is the exact defect leg (D) exists for ("no panic, no `Ok(0)`"), so the test should prove it without a stray record too. Fix: add a no-stray case to leg (D) (counter at `u64::MAX - 1` on a free id, then at `u64::MAX`, then at an occupied `u64::MAX - 1` with `inode:<u64::MAX>` absent), or add core unit tests for `start_of` and `after`.

- **The gate summary overstates the red count.** `check-gates.json` row C4-verify says "11 test(s) ran red". `gate-logs/C4-verify.log` shows the red leg as `1 passed; 10 failed`. The test that passes on the base is `no_commit_starts_after_the_budget_and_one_in_flight_runs_to_its_end`, and brief leg (G) predicts that. So the evidence is fine (10 red, 1 expected green on the base). Only the harness's count is wrong. This doesn't block the fix.

- **Minor stale comment** (no action needed for this PR): `crates/metadata-fault-conformance/src/lib.rs:461` still says its contention model works "exactly as `alloc_inode` does (`crates/server/src/cli.rs`'s budgeted backoff loop)". The allocator now lives in `crates/core/src/inode_alloc.rs` and reads two more keys per attempt.

## Attacks that did not land

- **Red→green rerun.** I rebuilt the patched tree and all 11 tests passed. On the base, each leg fails for the reason the brief predicts:
  - (A) and (B) answer `Conflict`.
  - (C) hands out obligated id 7.
  - (D) overflows at `store.rs:99`.
  - (E) fails to parse the counter.
  - (F) hangs until the 20 s harness limit.
  - The walk leg hands out occupied id 1.
  - The slow-read leg starts a commit at 3 s.
- **Production path.** The tests call `wyrd_server::cli::alloc_inode`, which hands off directly to core `allocate` with the production `AllocClock`. They also go through `Gateway::{put_object, recover}`. None of it is a parallel copy of the allocator.
- **Budget.** Every store call is checked against the deadline before it starts (`inode_alloc.rs:208`, `:240`, `:265`, `:324`, `:330`), and the backoff never sleeps past it (`:257`). Last round's slow-read finding is now covered by `no_read_starts_after_the_budget`, which delays every kind of call. The DST now asserts that no call starts after the deadline (`crates/dst/tests/concurrency.rs`, the `*start < deadline` check). That closes last round's complaint that the 2510 ms bound was too loose.
- **Obligation scan.** An empty `scan_page` result is always the end of the range (`crates/traits/src/lib.rs`, clause 3, "An empty page is therefore always terminal"), so `limit = 1` is enough. Generation obligations only exist in `Bytes` mode (`crates/core/src/multipart/retire.rs:1317`), so scanning one mode covers them all.
- **DST strength.** Removing `require_absent(inode_key(id))` from the claim commit (`inode_alloc.rs:225`) passes the binding test but fails the DST leg at `concurrency.rs:1143` ("handed out while durable state keyed by it existed"). The DST has real teeth.
- **Contention cost.** Healthy allocations now make 4 store calls instead of 2. A burst probe (paused time, every call delayed) measured how many allocations succeed within one 2 s budget: at 5 ms per call, 31 on the base vs 27 patched; at 1 ms, 35 vs 34. The drop is small. The ceiling itself comes from the base's backoff, which has no jitter.
- **Reused ids through multipart.** A replayed Complete returns only the stored ETag and timestamp (`crates/server/src/multipart.rs`, `seam_publication`). The drain afterwards uses `(inode, version - 1)` right after the flip. A reused id doesn't reach either.
- **Reworked tests.** `gateway_lease_expiry.rs` still forces a losing PUT, now by refusing the dirent commit, and keeps the future-lease assertion. `s3_http_wire.rs` keeps its with-`recover` round trip and adds a check that `recover` seeds the counter above the legacy inode before any PUT. Neither test was weakened.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either lens: introduced correctness bugs, or actionable reuse, simplification, and efficiency improvements.

Reviewed the allocator and bounded seed (`crates/core/src/inode_alloc.rs:194`, `crates/core/src/inode_alloc.rs:364`), retirement-range helper (`crates/core/src/multipart/keys.rs:714`), changed callers, and regression tests. The deadline regressions check each store-call start (`crates/server/tests/inode_allocator_safety.rs:984`); the DST checks cover allocation safety, timing, and committed state after ambiguous outcomes (`crates/dst/tests/concurrency.rs:1102`, `crates/dst/tests/concurrency.rs:1323`). The explicitly deferred #1249 interleaving is not re-raised.

Validation evidence: frozen C4-verify logs show all 11 tests passing with the fix, with 10 failing on the base; C4-ci confirms the DST tests and full CI passed. No builds or tests were rerun for this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets/boundaries touched: metadata/namespace, commit integrity, fragment-retirement safety and audit records; gateway/CLI → metadata authority, with indirect effects on custodian retirement.

No security findings: no weakened defence identified in this diff.

- Allocation preserves exact-byte counter CAS and adds inode-absence and bounded retirement-range checks; store errors propagate without granting an id (`crates/core/src/inode_alloc.rs:224`, `crates/core/src/inode_alloc.rs:318`). Publication retains its lease and namespace guards. This supports §14.5 **Torn write / half-commit observable** and **Premature GC**; the explicitly deferred #1249 range race is not reopened here.
- Budget checks now precede every allocation store call, and counter-repair audit output remains bounded, escaped and explicit about unknown outcomes (`crates/core/src/inode_alloc.rs:202`, `crates/core/src/inode_alloc.rs:324`, `crates/core/src/inode_alloc.rs:479`, `crates/core/src/inode_alloc.rs:533`). No regression found against §14.5 **Write-path DoS / resource exhaustion** or §14.4 **Repudiation**.
- Abuse-case assertions cover outstanding retirement obligations, slow reads crossing expiry, and concurrent allocation under counter damage and commit ambiguity (`crates/server/tests/inode_allocator_safety.rs:243`, `crates/server/tests/inode_allocator_safety.rs:984`, `crates/dst/tests/concurrency.rs:1120`). The changed lease test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`), consistent with §14.6–§14.7.

Read-only review. Frozen C4-verify and C4-ci logs report passing regression and DST coverage; no builds or tests were run for this advisory. No dependency, CI-action, authentication or transport changes appear in the diff.
<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Review the settled-round mutation results before claiming a surviving-mutant disposition — `C5-mutants` is pending with no log supplied, and its instance wrapper is unavailable in the supplied target; independent red→green and source review support the fix, but do not establish that missing result (`check-gates.json:69`).
- [ ] Validation — fitness-to-purpose — Confirm that the demonstrated recovery behavior is suitable for the intended deployment — long occupied runs can still cause temporary write failures, and a call begun within budget may finish at the backend deadline; automated correctness evidence cannot decide operational tolerance (`docs/design/architecture/m4-first-deployment-blueprint.md:242`).
- [ ] C5-mutants — Obtain and assess the scheduled settled-round result — no log or mutant dispositions accompany this pending, non-gating row (`check-gates.json:69`).
- [ ] **Neither `u64::MAX` guard is tested. Either one can be broken and all 11 tests still pass.** `crates/core/src/inode_alloc.rs:226` computes `id + 1`. Two guards keep that from overflowing: the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`) and the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`). Leg (D) always puts records at **both** `u64::MAX` and `u64::MAX - 1` (`crates/server/tests/inode_allocator_safety.rs:309-310`). That means the walk always finds `u64::MAX` occupied and steps past it, so neither guard decides anything. I ran each mutant against the 11 binding tests in a scratch copy, and both passed:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The commit-time retirement guarantee lacks a concurrency mechanism.** `brief.md:78-80` requires the entire `retire:bytes:g:<id>:` range to be empty when allocation commits. The target's scans are separate reads (`crates/traits/src/lib.rs:1352`), and transaction preconditions constrain individual keys only (`crates/traits/src/lib.rs:1492`). After counter damage, a previously allocated writer can create and then retire/unlink the candidate between an allocator's emptiness read and its CAS: create does not guard the counter (`crates/core/src/metadata/ops.rs:17`), and unlink removes the inode while installing retirement evidence (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:515`). The inode can therefore be absent again and the counter unchanged while a retirement obligation now exists. An inode-absence guard plus a prior range read does not prove the promised invariant. Leg C preloads an obligation; the DST scenario specifies allocate/create writers, not this create/unlink race (`brief.md:37-40`, `brief.md:61-73`). Specify the protocol and a forced regression for this interleaving. If it requires transactional range guards or changes to retirement producers, declare that additional scope or invoke the STOP rule during Plan.
- [ ] **The budget acceptance rules contradict each other.** The DST leg requires every allocation to return within its budget (`brief.md:70-71`), but `brief.md:105-106` expressly permits an in-flight commit to run until the backend deadline. These are different bounds: the target allocator budget is 2 seconds (`crates/server/src/cli.rs:150`), while TiKV's default operation deadline is 50 seconds (`crates/metadata-tikv/src/lib.rs:175`, `crates/metadata-tikv/src/lib.rs:181`). Align the DST assertion with leg G's commit-start rule and specify the allowed completion bound; include a commit that crosses the retry deadline so the test distinguishes the two contracts.
- [ ] **Permanent skip history conflicts with required resets and reuse.** `brief.md:101-103` says that once an occupied id has been passed, “no later allocation re-examines it,” yet requires restarting from 1 at exhaustion; the tests also deliberately delete or rewind the counter (`brief.md:63-64`). An id skipped earlier can subsequently become free because unlink deletes its inode (`crates/core/src/metadata/ops.rs:184`). Finding the first free id after a reset requires reconsidering such ids, and the brief forbids new persisted record kinds (`brief.md:116`). Limit the no-re-examination promise to uninterrupted counter advancement, and state what progress guarantee survives a reset. Otherwise Do receives incompatible requirements.
- [ ] **The governing tracker evidence is unavailable.** This run contains neither `notes.json` nor `sources/`. `brief.md:5-6` delegates the exhaustion and budget policy to maintainer decisions (3) and (4), while `brief.md:158-161` relies on a parent brief and prior review that are also absent. The target's existing exhaustion comment instead describes failing closed (`crates/core/src/metadata/ops.rs:668-676`); the brief claims a later decision superseded that behavior. Embed the dated decision excerpts and relevant prior findings, with tracker references, so that policy change and the claimed resolution of earlier failures can be verified. The source alone cannot establish what the missing thread authorized.
- [ ] **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.
- [ ] **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — **Neither `u64::MAX` guard is tested. Either one can be broken and all 11 tests still pass.** `crates/core/src/inode_alloc.rs:226` computes `id + 1`. Two guards keep that from overflowing: the `NO_SUCCESSOR => FIRST_ID` arm in `start_of` (`inode_alloc.rs:164`) and the `next < NO_SUCCESSOR` bound in `after` (`inode_alloc.rs:174`). Leg (D) always puts records at **both** `u64::MAX` and `u64::MAX - 1` (`crates/server/tests/inode_allocator_safety.rs:309-310`). That means the walk always finds `u64::MAX` occupied and steps past it, so neither guard decides anything. I ran each mutant against the 11 binding tests in a scratch copy, and both passed:. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
