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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 96.5% — 247 of 256 instrumentable changed lines executed (floor 80%); 256 of 703 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1247/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.87s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1247: make inode allocation safe and bounded despite damaged counters; no implementation defect found, with patch-size, prior-art, and fitness-to-purpose decisions remaining.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The agreed safety protocol and retry-budget semantics are explicit and falsifiable, including the accepted #1249 boundary (`brief.md:99`, `brief.md:223`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the fix while retaining the public-API regression produced 16 assertion/timeout failures and one expected pass, not a compilation failure (`pdca-reviewer-1247-artifacts/red.log:140`). |
| C3 Change | PASS | The change stays within allocator repair, compatibility delegates, supporting tests, and living documentation; it introduces no persisted namespace or write-phase reordering (`crates/core/src/inode_alloc.rs:218`, `crates/server/src/cli/store.rs:80`, `docs/design/architecture/m4-first-deployment-blueprint.md:236`). |
| C4 Verification (red→green) | PASS | Restoring the patch made all 17 binding tests pass; 75 neighboring tests and both allocator DST tests also passed independently (`pdca-reviewer-1247-artifacts/green-restored.log:60`, `pdca-reviewer-1247-artifacts/review-checks.log:60`, `pdca-reviewer-1247-artifacts/dst.log:249`). |
| C5 Causal adequacy | PASS | Counter corruption no longer determines unsafe hand-outs under the agreed protocol; cancellation attribution and concurrent progress have exercised regressions, with no optional-capability probe masking a load-time cause (`crates/core/src/inode_alloc.rs:218`, `crates/server/tests/inode_allocator_safety.rs:831`, `crates/dst/tests/concurrency.rs:1497`). |
| T1 Structure | PASS | The dependency direction and single-clock lifecycle conform to the rubric: runtime policy enters core through a narrow seam and gateway callers no longer depend on CLI allocation (`crates/core/src/inode_alloc.rs:109`, `crates/server/src/lib.rs:404`, `crates/server/src/lib.rs:1401`). |
| T2 Shape | NEEDS-HUMAN | Accept the 169,421-byte, 15-file patch against the under-90 KB aim — the functional scope remains allocator repair, but the expanded tests substantially increase review size (`brief.md:131`, `pdca-reviewer-1247-artifacts/review-checks.log:1`). |
| T3 Runtime | PASS | Exercised slow reads, straddling commits, perpetual conflicts, and concurrent progress respect the retry-budget contract and bounded seed; completion still relies on the store's documented per-call bound (`crates/server/tests/inode_allocator_safety.rs:1399`, `crates/dst/tests/concurrency.rs:1230`, `crates/core/src/inode_alloc.rs:348`). |
| T4 Contribution | NEEDS-HUMAN | Confirm prior-art disposition by affected path across merged history and closed/rejected work — all 15 path searches find only the synthetic base or no history, and the supplied lineage does not establish that broader check (`brief.md:209`, `pdca-reviewer-1247-artifacts/review-checks.log:14`, `pdca-reviewer-1247-artifacts/review-checks.log:57`). |
| T5 Judgment | PASS | The previous progress-write coverage gap is addressed with non-vacuity assertions for ambiguity, contention, and damaged-byte replacement; the tracked #1249 deferral remains settled (`crates/dst/tests/concurrency.rs:1497`, `crates/dst/tests/concurrency.rs:1542`, `crates/core/src/inode_alloc.rs:322`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the tested recovery behavior meets deployment availability needs — long occupied runs can require failed-and-retried PUTs; executable evidence establishes integrity and bounded work, while operational acceptability remains human sign-off (`docs/design/architecture/m4-first-deployment-blueprint.md:245`). |

Independent verification supports the implementation verdict. Source citations above resolve against `$PDCA_TARGET`; evidence and brief citations resolve against this review directory. The disposable target represents base `c0912b2b8479672800589ac441708df587109735`. After the red run, stash restoration succeeded and reverse-application checking confirmed the supplied patch was restored (`pdca-reviewer-1247-artifacts/review-checks.log:2`).

- **Red→green:** `cargo test --offline --locked --manifest-path target/Cargo.toml -p wyrd-server --test inode_allocator_safety` failed 16/17 on the base and passed 17/17 with the fix. The always-green test exercises a commit begun within budget that finishes afterward (`crates/server/tests/inode_allocator_safety.rs:1301`). The restored run also passed all seven neighboring suites named in `pdca-reviewer-1247-artifacts/green-restored.log` (92 tests total).
- **DST:** `RUSTFLAGS='--cfg madsim' MADSIM_TEST_NUM=50 cargo test --offline --locked --manifest-path target/Cargo.toml -p wyrd-dst --test concurrency -- the_allocator` passed both tests, including their fixed 24-seed non-vacuity sweep (`pdca-reviewer-1247-artifacts/dst.log:249`, `crates/dst/tests/concurrency.rs:1525`). Build and temporary directories stayed within the review sandbox.
- **Scanners and dependencies:** independent whitespace, formatting, spelling, docs lint, and docs rendering checks passed; rendering produced 100 pages and passed link audit. The brief's `typos` and docs-renderer dependencies were exercised, not substituted (`pdca-reviewer-1247-artifacts/review-checks.log:69`).

Frozen evidence supports the remaining gate dispositions, with these limits:

- **C4-ci / C4-verify / C4-diff-cov — PASS:** the logs show completed CI, 17 green versus 16 red tests, and 247/256 instrumentable changed lines covered (96.5%); 447 changed lines were unscored. Full CI and coverage were assessed from their captured logs, not independently repeated (`gate-logs/C4-ci.log:5973`, `gate-logs/C4-verify.log:150`, `gate-logs/C4-diff-cov.log:1237`).
- **T4-batch-review / host-tikv — PASS:** the captured output records three clean review passes and successful TiKV-feature compilation; this is compilation evidence, not a live-service runtime test (`gate-logs/T4-batch-review.log:10`, `gate-logs/host-tikv.log:213`).
- **T4-contribution — N/A:** publication artifacts are absent by design; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This is not a missing-evidence finding.
- **C5-mutants — pending:** the configured mutation run belongs to the settled round; no mutation result is claimed here (`check-gates.json:70`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review: #1247 (inode allocator), round 6

**Bottom line:** I could not break the allocator. The red→green proof reproduces, and I found no input that makes it hand out an occupied id, return 0, overflow, or run past budget plus one call. Two findings concern the evidence and the claims around it. One is a test gap the builder can fix. The other is a premise in GC that this patch makes false; it needs a scope call.

## Findings

- NEEDS-HUMAN [impl] — **The DST leg passes when the claim commit drops its counter compare-and-set.** `crates/core/src/inode_alloc.rs:218`. Mutant: `guarded(&current).require_absent(inode_key(id))` → `WriteBatch::new().require_absent(inode_key(id))`. Both DST tests still pass (`cargo test -p wyrd-dst --test concurrency -- the_allocator`, `--cfg madsim`, `MADSIM_TEST_NUM=50`), and so do all 17 binding legs. I logged every re-issue at `crates/dst/tests/concurrency.rs:1258-1260`. Under the mutant, 263 ids were re-issued **before** the damage landed. The real code re-issued none before the damage (all 183 came after). The leg counts re-issues as a sign the race was reached (`:1534-1537`) but never checks *when* they happen, even though its own doc says they come only after the damage or a create that did not land (`:1515-1517`). Today only `crates/server/tests/gateway_multi_writer.rs:271` kills this mutant, and that test is tokio, not seeded DST. Fix: when `handed_out.insert(id)` finds a repeat, assert the damage was already armed. Set that flag in `ia_damage` (`:1344`) **before** the damage commit starts, not after it returns (`:1372`), so a legitimate re-issue in between is not miscounted.

- NEEDS-HUMAN [human] — **Re-issuing ids makes generation retirement tokens reusable, but two GC safety comments say a token is never reused.** `crates/core/src/inode_alloc.rs:48-50` says re-issuing is safe "because nothing durable derives from the inode id". Generation tokens do derive from it: `retire:bytes:g:<inode>:<version>` and the orphan-mark event `g:<inode>:<version>`, which GC reads back and turns into an obligation key (`crates/custodian/src/gc.rs:916-919`). A new object starts at version 1 (`crates/core/src/write.rs:288`). So once an old `g:n:1` obligation has drained and `n` is re-issued, the new object's retirement installs `g:n:1` again. GC's reclaim and sweep reasoning both cite "a token is never reused" (`gc.rs:908-910`, `gc.rs:1014-1016`). By my reading GC stays safe. Marks are keyed by fragment (`crates/core/src/metadata.rs:413`), and fragments come from random chunk ids (#1245), so a reused token never names a position the old drain marked. The only effect is that old leftover marks naming `g:n:1` are held while the new obligation exists. Still, no test runs GC over a reused token, and two safety comments now rest on a false premise. A human should decide whether to amend `gc.rs` and `inode_alloc.rs:48-50` in this PR or file a follow-up issue. (The rubric's out-of-scope rule may apply, since `gc.rs` is outside the brief's files.)

- Note, not blocking (worth folding in only if finding 1 triggers a rebuild): two precision slips in the living doc. `docs/design/architecture/m4-first-deployment-blueprint.md:245` says the walk costs "one read per occupied id". An id held only by an outstanding obligation costs two reads, the `inode:` read and the scan (`inode_alloc.rs:314-325`). The DST leg's own comment says so (`crates/dst/tests/concurrency.rs:834-836`). `:247` says a counter at `u64::MAX` is "left by a stray `inode:<u64::MAX>`". With this patch the seed maps that floor to 1 (`inode_alloc.rs:358-362`), so the counter reaches `u64::MAX` only by handing out `u64::MAX - 1` (or from an older binary).

## Refutation attempts that failed

- **Red→green, re-run in a scratch copy.** I put the base production code back and kept the new test: 16 of 17 legs fail at the expected assertions. Those are `Conflict` at `inode_allocator_safety.rs:199` and `:226`, obligated id 7 handed out at `:154`, the overflow panic at base `cli/store.rs:99`, and the seed hanging at `:505`. The (G) commit leg passes on base, as the brief predicted. With the fix: 17/17 green, and the DST allocator legs are green at 50 seeds. The tests drive the production path (`cli::alloc_inode` → `wyrd_core::inode_alloc::allocate`), not a copy. This matches `gate-logs/C4-verify.log`.
- **Mutant M1: drop `require_absent(inode_key(id))` from the claim** (`inode_alloc.rs:218`). DST kills it, but only through the harness's batch-shape check: `concurrency.rs:1182` treats a claim with no inode precondition as a progress write, which then panics at `:1093`. It is not caught by observing a duplicate claim. I instrumented the DST store view: the race this guard closes (the record appears between the walk's read and the claim, with the counter unchanged) happens 3 times in about 74 runs, so the guard has some real behavioural reach. The binding legs and the server tests all pass with M1.
- **Budget accounting.** Every store call in `allocate` and `settle` is gated by `spent()` (`inode_alloc.rs:207`, `:227`, `:254`, `:311`, `:317`), and a backoff runs only if it ends before the deadline (`:245`). I found no path with two calls in flight past the deadline.
- **Obligation probe with `limit = 1`.** It is sound: the trait says an empty page is always terminal (`crates/traits/src/lib.rs:1389`). Generation tokens are Bytes-mode only (`crates/core/src/multipart/retire.rs:1316-1318`), so the `retire:bytes:g:<id>:` range covers every generation obligation. No other key builder takes an inode id except `dirent:<parent>/` (`crates/core/src/metadata.rs:56-62`), and every object binds under the root.
- **`u64::MAX` and wrap.** `start_of` and `after` (`inode_alloc.rs:162-179`) never yield 0 or `NO_SUCCESSOR`, so the claim's `id + 1` cannot overflow.
- **ABA on the counter.** Suppose a lowered counter puts back bytes that a slow writer pinned earlier. A stale progress write can then land, but it only skips ids, which is safe. A stale claim is the documented double hand-out, and the create's `require_absent` (`crates/core/src/metadata/ops.rs:59-73`) resolves it.
- **Gate evidence.** The C4-ci, C4-verify, T4 and host-tikv logs match `check-gates.json`. The diff-coverage misses at `inode_alloc.rs:378` and `:433` (a seed commit that succeeds) are asserted by `crates/server/tests/gateway_recover_totality.rs:413`. Diff coverage did not run that file; C4-ci did.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- Correctness: no introduced bugs found in the diff. Reviewed allocation guards and budget handling (`crates/core/src/inode_alloc.rs:196`), bounded seeding (`crates/core/src/inode_alloc.rs:357`), cancellation-safe audit attribution (`crates/core/src/inode_alloc.rs:481`), and the concurrent progress-write assertions (`crates/dst/tests/concurrency.rs:1079`).
- Reuse, simplification and efficiency: no actionable findings. The CLI delegates to the shared core implementation (`crates/server/src/cli/store.rs:80`); retirement detection uses the shared key builder and a one-entry page (`crates/core/src/inode_alloc.rs:324`).

Validation used the supplied frozen gate evidence: CI and both allocator DST tests passed; the binding suite passed all 17 tests with the fix and failed 16 without it; diff coverage reported 96.5% of instrumentable changed lines. No tests were rerun for this advisory review. The documented retirement race deferred to #1249 is not re-raised.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, stored-data integrity, audit/event log; boundaries: gateway/CLI → metadata authority (L2/L4), shared retirement state → custodian (L4).

No security findings. This diff strengthens allocator defences; no weakening or threat-model mismatch was identified.

- `crates/core/src/inode_alloc.rs:218` adds atomic inode-absence protection alongside the exact-byte counter compare-and-set; `crates/core/src/inode_alloc.rs:323` checks a bounded retirement page and propagates read errors. Publication and retirement guards remain intact. Relevant rubric: **§14.5 Torn write / half-commit, Premature GC, and name-id reuse**. The explicitly deferred range-read race (#1249) is not re-raised.
- `crates/core/src/inode_alloc.rs:231` arms audit attribution before the replacing commit; `crates/core/src/inode_alloc.rs:547` preserves unknown-outcome attribution on cancellation. Logged counter bytes remain bounded and escaped (`crates/core/src/inode_alloc.rs:526`). Relevant rubric: **§14.1 audit/event-log asset; §14.4 core Tampering/Repudiation**.
- Abuse-case assertions cover cancellation (`crates/server/tests/inode_allocator_safety.rs:831`), retry limits (`crates/server/tests/inode_allocator_safety.rs:1399`), and concurrent allocation/progress writes under ambiguity (`crates/dst/tests/concurrency.rs:1511`). The adjusted lease test retains its expiry assertions (`crates/server/tests/gateway_lease_expiry.rs:181`). Relevant rubric: **§14.5 Write-path DoS; §14.6–§14.7 abuse-case verification**.

Reading review only. Frozen evidence reports all 17 allocator regressions and both allocator DST tests passing. No builds or tests were run for this review.

<!-- pdca:leaf-complete -->

### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] T2 Shape — Accept the 169,421-byte, 15-file patch against the under-90 KB aim — the functional scope remains allocator repair, but the expanded tests substantially increase review size (`brief.md:131`, `pdca-reviewer-1247-artifacts/review-checks.log:1`).
- [x] T4 Contribution — Confirm prior-art disposition by affected path across merged history and closed/rejected work — all 15 path searches find only the synthetic base or no history, and the supplied lineage does not establish that broader check (`brief.md:209`, `pdca-reviewer-1247-artifacts/review-checks.log:14`, `pdca-reviewer-1247-artifacts/review-checks.log:57`).
- [x] Validation — fitness-to-purpose — Confirm that the tested recovery behavior meets deployment availability needs — long occupied runs can require failed-and-retried PUTs; executable evidence establishes integrity and bounded work, while operational acceptability remains human sign-off (`docs/design/architecture/m4-first-deployment-blueprint.md:245`).
- [x] **The DST leg passes when the claim commit drops its counter compare-and-set.** `crates/core/src/inode_alloc.rs:218`. Mutant: `guarded(&current).require_absent(inode_key(id))` → `WriteBatch::new().require_absent(inode_key(id))`. Both DST tests still pass (`cargo test -p wyrd-dst --test concurrency -- the_allocator`, `--cfg madsim`, `MADSIM_TEST_NUM=50`), and so do all 17 binding legs. I logged every re-issue at `crates/dst/tests/concurrency.rs:1258-1260`. Under the mutant, 263 ids were re-issued **before** the damage landed. The real code re-issued none before the damage (all 183 came after). The leg counts re-issues as a sign the race was reached (`:1534-1537`) but never checks *when* they happen, even though its own doc says they come only after the damage or a create that did not land (`:1515-1517`). Today only `crates/server/tests/gateway_multi_writer.rs:271` kills this mutant, and that test is tokio, not seeded DST. Fix: when `handed_out.insert(id)` finds a repeat, assert the damage was already armed. Set that flag in `ia_damage` (`:1344`) **before** the damage commit starts, not after it returns (`:1372`), so a legitimate re-issue in between is not miscounted.
- [x] **Re-issuing ids makes generation retirement tokens reusable, but two GC safety comments say a token is never reused.** `crates/core/src/inode_alloc.rs:48-50` says re-issuing is safe "because nothing durable derives from the inode id". Generation tokens do derive from it: `retire:bytes:g:<inode>:<version>` and the orphan-mark event `g:<inode>:<version>`, which GC reads back and turns into an obligation key (`crates/custodian/src/gc.rs:916-919`). A new object starts at version 1 (`crates/core/src/write.rs:288`). So once an old `g:n:1` obligation has drained and `n` is re-issued, the new object's retirement installs `g:n:1` again. GC's reclaim and sweep reasoning both cite "a token is never reused" (`gc.rs:908-910`, `gc.rs:1014-1016`). By my reading GC stays safe. Marks are keyed by fragment (`crates/core/src/metadata.rs:413`), and fragments come from random chunk ids (#1245), so a reused token never names a position the old drain marked. The only effect is that old leftover marks naming `g:n:1` are held while the new obligation exists. Still, no test runs GC over a reused token, and two safety comments now rest on a false premise. A human should decide whether to amend `gc.rs` and `inode_alloc.rs:48-50` in this PR or file a follow-up issue. (The rubric's out-of-scope rule may apply, since `gc.rs` is outside the brief's files.)
- [x] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [x] **The commit-time retirement guarantee lacks a concurrency mechanism.** `brief.md:78-80` requires the entire `retire:bytes:g:<id>:` range to be empty when allocation commits. The target's scans are separate reads (`crates/traits/src/lib.rs:1352`), and transaction preconditions constrain individual keys only (`crates/traits/src/lib.rs:1492`). After counter damage, a previously allocated writer can create and then retire/unlink the candidate between an allocator's emptiness read and its CAS: create does not guard the counter (`crates/core/src/metadata/ops.rs:17`), and unlink removes the inode while installing retirement evidence (`crates/core/src/metadata/ops.rs:181`, `crates/core/src/metadata/retirement.rs:515`). The inode can therefore be absent again and the counter unchanged while a retirement obligation now exists. An inode-absence guard plus a prior range read does not prove the promised invariant. Leg C preloads an obligation; the DST scenario specifies allocate/create writers, not this create/unlink race (`brief.md:37-40`, `brief.md:61-73`). Specify the protocol and a forced regression for this interleaving. If it requires transactional range guards or changes to retirement producers, declare that additional scope or invoke the STOP rule during Plan.
- [x] **The budget acceptance rules contradict each other.** The DST leg requires every allocation to return within its budget (`brief.md:70-71`), but `brief.md:105-106` expressly permits an in-flight commit to run until the backend deadline. These are different bounds: the target allocator budget is 2 seconds (`crates/server/src/cli.rs:150`), while TiKV's default operation deadline is 50 seconds (`crates/metadata-tikv/src/lib.rs:175`, `crates/metadata-tikv/src/lib.rs:181`). Align the DST assertion with leg G's commit-start rule and specify the allowed completion bound; include a commit that crosses the retry deadline so the test distinguishes the two contracts.
- [x] **Permanent skip history conflicts with required resets and reuse.** `brief.md:101-103` says that once an occupied id has been passed, “no later allocation re-examines it,” yet requires restarting from 1 at exhaustion; the tests also deliberately delete or rewind the counter (`brief.md:63-64`). An id skipped earlier can subsequently become free because unlink deletes its inode (`crates/core/src/metadata/ops.rs:184`). Finding the first free id after a reset requires reconsidering such ids, and the brief forbids new persisted record kinds (`brief.md:116`). Limit the no-re-examination promise to uninterrupted counter advancement, and state what progress guarantee survives a reset. Otherwise Do receives incompatible requirements.
- [x] **The governing tracker evidence is unavailable.** This run contains neither `notes.json` nor `sources/`. `brief.md:5-6` delegates the exhaustion and budget policy to maintainer decisions (3) and (4), while `brief.md:158-161` relies on a parent brief and prior review that are also absent. The target's existing exhaustion comment instead describes failing closed (`crates/core/src/metadata/ops.rs:668-676`); the brief claims a later decision superseded that behavior. Embed the dated decision excerpts and relevant prior findings, with tracker references, so that policy change and the claimed resolution of earlier failures can be verified. The source alone cannot establish what the missing thread authorized.
- [x] **When the metadata store is slow but healthy, every new-key write now fails. On the base it did not.** `crates/core/src/inode_alloc.rs:193-216`. Each allocation now makes three reads, one after another, before its first commit: the counter (:196), the walk's `inode:` get (:294) and the retirement scan (:300-302). The check at :216 then refuses to start that commit once the 2 s budget is spent. So once each read takes more than about 667 ms, an allocation with no contention, on an empty store, never commits. Probe results (every read delayed, empty redb): 500 ms → `Ok(1)` after 1.5 s; 700 ms → `Err(AllocBudgetSpent)` after 2.1 s; 1500 ms → `Err` after 4.5 s. The base allocator made one read and always started its first commit, and it returned `Ok(1)` at all three latencies. Every new-key PUT (`crates/server/src/lib.rs:403`), CLI put (`crates/server/src/cli/put_get.rs:107`) and multipart Complete (`crates/server/src/multipart.rs:509`) gets this behaviour. Before the patch a slow backend made writes slow. Now, read latency above about a third of the budget stops new-key writes entirely, with no contention and no damage to the store. The fix runs into maintainer decision (4) ("no commit starts once [the budget] is spent"), so it is a policy choice. Options: let the first claim commit start even after the budget; read the `inode:` key and the retirement range at the same time (this raises the threshold to about 1 s but does not remove it); or count only retries against the budget. No test and no DST seed uses read latency near this threshold. This is separate from the T4 finding below, which is about how late an allocation returns. This one is about the allocation failing.
- [x] **A stray `inode:<u64::MAX>` turns the startup seed off, so after a restart allocation walks up from id 1 past every live object.** `crates/server/src/lib.rs:228` passes `max_inode.saturating_add(1)`, which is `u64::MAX`, and `seed_floor` treats that as `FIRST_ID` (`crates/core/src/inode_alloc.rs:335-339`). So the seed does not touch a counter that is absent or at `u64::MAX`, and `u64::MAX` is exactly what the base's recover wrote over such a store. Probe: 1000 live ids, a stray `inode:u64::MAX`, counter `18446744073709551615`. After the seed the counter was unchanged, and the next allocations failed twice (two 2 s budgets) before one returned 1001. An occupied id costs one read. At about 1 ms per read, one allocation walks about 2000 ids, so a store with 1M objects would fail about 500 allocations in a row: around 17 minutes if writers ran one at a time. With concurrent writers it is no better: they all repeat the same walk, and only one progress write wins per round. The doc comment at :327-329 ("the seed only saves the first allocation a walk") understates this cost. Decision (3) accepts "start again from 1". Whether the seed should skip the stray record is a scope call, because it touches recovery, which may belong to child-4. One way: have `high_water_marks` (`crates/core/src/metadata/ops.rs:780`) report the highest id below `u64::MAX`.
- [x] C5 Causal adequacy — Review the settled-round mutation results before claiming a surviving-mutant disposition — `C5-mutants` is pending with no log supplied, and its instance wrapper is unavailable in the supplied target; independent red→green and source review support the fix, but do not establish that missing result (`check-gates.json:69`).
- [x] C5-mutants — Obtain and assess the scheduled settled-round result — no log or mutant dispositions accompany this pending, non-gating row (`check-gates.json:69`).
- [x] T5 Judgment — Confirm affected-path prior art across merged history and closed/rejected work before sign-off — the supplied target has one synthetic commit, no remote and no such audit evidence, so a superseding or previously rejected approach cannot be excluded (`review-prior-art.log:3`, `review-prior-art.log:20`, `brief.md:209`).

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
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
- issue_1247 follow-up: simulation allocator leg should assert repeat hand-outs happen only after the damage is armed (adversary mutant on the claim's counter check survives DST).
- issue_1247 follow-up: GC comments (`gc.rs:908-910`, `:1014-1016`) and `inode_alloc.rs` "nothing durable derives from the inode id" are now false (generation tokens can be reused); fix comments + add a GC test over a reused token.
- issue_1247 follow-up: reads slower than ~667 ms make every new-key write fail (3 reads before the first commit under the 2 s retry budget); revisit decision (4) policy.
- issue_1247 follow-up: a stray `inode:<u64::MAX>` leaves the counter at max after the seed, so allocation walks from 1 past every live object; candidate for #1248 (child-4 recovery).
