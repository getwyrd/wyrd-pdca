# Result — issue 1098 / multipart-reaper-completing-exit

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: every `Completing` multipart session has an actor that drives it out without a
  client, and the orphan grace the teardown relies on has one owner.

  After #1015 the reaper judges `Open` sessions only. Every later state is skipped
  (`crates/custodian/src/reaper.rs:845-850`, "deferred: #1017"). Four gaps follow.
  - **A dead completer's `Completing` session stays `Completing` forever.**
    - It is never rolled back once its fence is older than `W_completing`.
    - When it is over-age, it is never sent to `Aborting`.
    - Its admission slot, and the `seg:` records that attempt wrote, are held for good.
  - **A foreign-clocked `Completing` session is skipped without being held.** A foreign-clocked
    `Open` session is held and named for an operator (`reaper.rs:826-843`). A `Completing` one
    only gets the generic foreign-clock event (`emit_foreign`, `reaper.rs:1338-1350`), and the
    pass reports nothing held.
  - **`G_orphan` has no owner.**
    - The strict late-write bound is held at compile time against the server's private grace
      constant (`crates/server/src/custodian.rs:115`, the check at `:117-124`).
    - But 0016 names the value as #625's knob (`0016:1480`). Nothing in `wyrd-custodian` owns or
      documents it.
    - Nothing pins the tick at which a fence's mark becomes reclaimable under GC's inclusive check
      (`crates/custodian/src/gc.rs:695-698`: held while `now < orphaned_at + grace`, so
      reclaimable at equality).
  - **`B_ops` rests on an assumed per-operation latency.** `SLOWEST_OP_MILLIS` is "assumed, not
    measured" (`crates/core/src/multipart.rs:5925-5931`), and 0016 assigns its replacement to
    #625.
- Success criterion: a NEW test file, `crates/server/tests/multipart_reaper_completing.rs`.
  - It drives the reaper through #1015's one-shot, `wyrd custodian --data-dir <dir>
    --reap-abandoned-uploads`, as a bounded subprocess.
  - Every leg seeds raw records, drops the store, runs the one-shot, reopens the store, and
    asserts on durable state.
  - Assert on the session's own records (`mpu:`, `seg:`, `retire:`, `slot:`, `mpuctl`), **not a
    whole-store snapshot**. The base carries #1176, whose cleanup writes its own records on a
    fleet step (its D2 keeps the one-shot free of them).

  **(D) `Completing` exits, both ways.**
  - A local-clock `Completing@E` session whose `fenced_at_millis` is older than `W_completing`, and
    which is **not** over-age, ends at `Open@E+1`. The same commit installs
    `retire:records:{seg:<g>:<E>}`.
  - A `Completing@E` session that **is** over-age (`now - created_at > W_session`) ends at
    `Aborting@E+1`, in **one** batch that installs both teardown obligations. It is never rolled
    back first (`0016:1924-1927`).
  - After the drain, that attempt's `seg:<g>:<E>:` range is empty, and a **later** epoch's
    segments are untouched.
  - An over-age `Completing@E` session whose fence is **still inside** `W_completing` (it began
    Complete just before its residency deadline) also ends at `Aborting@E+1` in one batch, as
    above. Residency is judged before fence age (`0016:1919-1927`, pseudocode `0016:2191-2198`).
  - A `Completing` session fenced inside `W_completing` that is **not** over-age is left exactly
    as seeded.

  **(E) The clock guard on `Completing`.** A foreign-clocked `Completing` session whose fence is
  far past `W_completing` keeps its state, epoch, `seg:` range and `retire:` records. It is **held
  and named**: one output line carries `reaper-session-held`, the `foreign-clock` reason and
  `mpu:<id>` together, as a foreign `Open` session's does.

  **(H) The profile guard.** With a mismatched `mpuctl.profile`, a stale `Completing` session is not
  rolled back.

  **(F) Teardown over the reaper's path is idempotent and waits for GC.** Both legs run on the
  drain's existing schedule. The session leg runs **before** the ledger walk
  (`crates/custodian/src/retirement.rs:585-591`) and keeps the session while any obligation
  stands (`crates/custodian/src/retirement/sessions.rs:930-935`). So the terminal delete lands at
  the earliest on the one-shot **after** the one whose walk drains the last obligation. Assert
  bounded convergence, never a same-pass delete. This child MUST NOT reorder the drain.
  - **Idempotence.** Over a partly drained obligation of a session the reaper fenced, run
    one-shots until the session is gone, at most `CONVERGE_RUNS`. Use the copied `reap_until`
    (`crates/server/tests/multipart_reaper.rs:65-68`, `:172-191`). Then run one more one-shot,
    which changes none of the session's records. Read `mpuctl.count` after every one-shot: it is
    exactly one lower once the session is gone, and **never lower** (no double-decrement).
  - **Waiting for GC.** An `Aborting` session's obligation has one position carrying a
    `reclaiming` mark.
    1. After the one-shot, the `mpu:` record, the count, the mark (byte for byte) and the
       obligation are all unchanged.
    2. Delete that key, as GC's blind delete would, and run the one-shot again. That position now
       carries a fresh mark in the obligation's own event, written under `require_absent` (arm
       (c), `retirement/marks.rs:30-47`). This is the drain's progress.
    3. Converge with further one-shots, at most `CONVERGE_RUNS`. The obligation, then the session,
       are gone. The count, read after every one-shot, is the seeded value until the terminal
       delete, then exactly one lower, and never lower.

  **`G_orphan` boundary** (C4-ci evidence, appended to the existing
  `crates/custodian/tests/gc.rs`).
  - Pin the tick at which a mark written by a fence's drain becomes reclaimable.
  - Show that `G_orphan > W_write + δ_clock` and `G_orphan > W_repoint + W_write + δ_clock` hold
    **strictly**.
  - The deployed GC pass reads that same constant, so the test pins the deployed value, not a
    copy.
  - The base carries #1176's closed GC gate: GC reclaims no marked fragment until the cleanup
    marker is valid **and one grace window has passed since its lap certified** (#1176's G3). So
    this leg gets a valid marker first, through full passes as #1176's own GC tests do, and pins
    its tick past that delay. The boundary pinned is still the mark's own `orphaned_at +
    G_orphan`, measured once the gate is open. This is the only fixture contract: no variant for
    a base without the gate.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - the `W_completing` rollback (`Completing@E → Open@E+1`) and the over-age edge
    (`Completing@E → Aborting@E+1`), each committing its teardown obligations in its fencing
    batch, exactly as 0016's pseudocode spells them (`0016:2188-2199`);
  - the clock guard and the profile guard, applied to both;
  - a foreign-clocked `Completing` session held and named, as a foreign `Open` one is;
  - the knob `W_completing` (15 minutes, measured from `fenced_at_millis`, never from part
    progress, `0016:1005-1009`) in `ReaperPolicy` (`reaper.rs:293-328`), cited at its definition;
  - `G_orphan` (60 s) owned by `wyrd-custodian`, both strict bounds held at compile time, and the
    deployed grace reading it. The deployed value is already 60 s (`LEASE_TTL_MILLIS`,
    `crates/server/src/cli.rs:81`), so the owner moves and the value does not;
  - the calibration experiment;
  - the matching text in `08-crosscutting-concepts.md`.

  **Not this child's to choose:** `W_ref`, `B_bytes`, `B_ops`, the profile tuple and
  `MAX_SESSIONS` are #655's single value set, consumed unchanged.

  Out of scope:
  - anything about `Completed` sessions: the tombstone window, its stamp, the retirement leg's
    tombstone input, and the Complete path in `crates/core/src/multipart/complete.rs` (#1099);
  - the operator abort (#1018, merged) and the terminal-expiry verb (#1019);
  - #1016's deployed shapes, and any other line of `crates/server/src/*`;
  - the `orphan:` mark guard (#1061/#1062) and #1176's cleanup gate; X56 (#660);
  - ADRs, specs, and any edit to 0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: new-feature
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (8 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.1% — 423 of 431 instrumentable changed lines executed (floor 80%); 431 of 1530 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.35s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1098: restore client-independent exits from abandoned `Completing` uploads and give orphan grace one custodian owner; independent checks found no new implementation defect, with sign-off evidence still outstanding.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The intended liveness repair has falsifiable durable-state criteria for both exits, holds, teardown and grace boundaries; calibration measurement is explicitly separate from Check (`brief.md:55`, `brief.md:64`, `brief.md:320`). |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing tracked changes while retaining the new test file compiled successfully and produced seven failing tests, including unchanged stale/over-age sessions and missing foreign-clock holds (`review-red.log:150`, `review-red.log:159`). |
| C3 Change | PASS | The repaired exits preserve atomic fencing and epoch-specific retirement, with residency taking precedence and the existing publication path untouched (`target/crates/custodian/src/reaper.rs:1133`, `target/crates/custodian/src/reaper.rs:1422`, `target/crates/core/src/multipart/session.rs:573`). |
| C4 Verification (red→green) | PASS | Restoring the supplied patch independently changed seven failures to eight passes; boundary, deployed-GC and seeded crash/race reruns also passed (`review-green-restored.log:17`, `review-gc-boundary.log:10`, `review-deployed-gc.log:26`, `review-dst.log:255`). |
| C5 Causal adequacy | NEEDS-HUMAN | Review the settled-round mutation results to finish assessing causal adequacy — the direct missing exits are repaired, but `C5-mutants` remains pending with no log and its instance wrapper is unavailable in this bundle, so surviving mutants cannot be adjudicated (`check-gates.json:66`, `review-evidence-audit.log:7`). |
| T1 Structure | PASS | Ownership and dependency direction remain coherent: core mints legal transitions, the reaper uses the shared fence builder, and the calibration accepts trait-level budget inputs; repository guards and the shared-state scanner pass (`target/crates/core/src/multipart/session.rs:573`, `target/crates/custodian/src/reaper.rs:1473`, `target/crates/metadata-conformance/src/lib.rs:1578`, `review-guards.log:18`, `review-statics.log:5`). |
| T2 Shape | PASS | Operators and maintainers receive current lifecycle documentation and held-session signals; formatting, spelling, rendered links and the previously failing private-item rustdoc build pass (`target/crates/custodian/src/reaper.rs:981`, `target/docs/design/architecture/08-crosscutting-concepts.md:113`, `review-fmt.log:4`, `review-typos.log:4`, `review-docs-render.log:5`, `review-rustdoc.log:11`). |
| T3 Runtime | NEEDS-HUMAN | Confirm the retained first-attempt calibration evidence and decide whether the unmeasured replicated topology is acceptable — feature compilation succeeds, but these reruns and frozen gate logs contain no live backend timings, and the documented single-node figures do not exercise replica-network latency (`brief.md:311`, `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `review-fdb-compile.log:46`, `review-host-tikv.log:201`). |
| T4 Contribution | NEEDS-HUMAN | Confirm merged and closed/rejected prior art for the full changed surface — the path-by-path local investigation finds only one synthetic base commit and no remotes; the brief records the reaper search but does not supply complete calibration/GC history (`review-prior-art.log:1`, `review-prior-art.log:64`, `brief.md:345`). |
| T5 Judgment | PASS | The carried implementation concerns are addressed: clock-order cases have assertions, GC grace is constrained by both lease TTLs and tested through deployment, and calibration wording states its topology limit; no new implementation concern warrants another Do iteration (`target/crates/custodian/src/reaper/tests.rs:868`, `target/crates/custodian/src/reaper/tests.rs:899`, `target/crates/server/src/custodian.rs:123`, `target/crates/core/src/multipart/knobs.rs:240`, `review-deployed-gc.log:26`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Approve the lifecycle policy for intended deployments — a live Complete exceeding fifteen minutes can be invalidated, over-age sessions are terminated, and foreign-clock sessions require operator intervention; automated correctness evidence cannot choose that operational tradeoff (`target/crates/custodian/src/reaper.rs:301`, `target/crates/custodian/src/reaper.rs:1133`, `target/crates/custodian/src/reaper.rs:981`). |

The independent evidence supports the repair. All source citations above resolve inside the supplied `$PDCA_TARGET`; its patched state is usable, and all 20 changed paths match `patch.diff` after restoration (`review-target-integrity.log:1`). The new integration file remained present during `git stash`/`git stash pop`, so the red run exercised the pre-fix production code with the same tests. The command on each leg was `cargo test --offline --locked -p wyrd-server --test multipart_reaper_completing`; red exited 101 after running all eight tests, and restored green exited 0.

- The runtime reruns passed 50 reaper unit tests, the rollback-constructor test, the orphan-grace boundary test, all 17 deployed-GC tests, and seven calibration-helper tests (`review-reaper-unit.log:107`, `review-core.log:81`, `review-gc-boundary.log:10`, `review-deployed-gc.log:26`, `review-calibration-unit.log:27`). The five new DST tests passed with `RUSTFLAGS='--cfg madsim'` and `MADSIM_TEST_NUM=50`, covering both crash exits and both publication/rollback interleavings (`review-dst.log:3`, `review-dst.log:249`). These exercise production transitions and durable outcomes, including preservation of later-epoch segments and exactly-once admission release.
- The source review supports the causal explanation: the previously skipped state now has atomic exits with exact-value session guards and absent-obligation guards. The retirement schedule remains unchanged. The capability-probe smell-test found no capability probe masking a load-time cause; the clock checks enforce the specified timestamp and clock-ownership boundaries (`target/crates/custodian/src/reaper.rs:981`, `target/crates/custodian/src/reaper.rs:1122`, `target/crates/custodian/src/reaper.rs:1473`, `target/crates/custodian/src/retirement.rs:680`). Existing tracked deferrals were not reopened.
- The static reruns passed formatting, typos, docs lint/render, private-item rustdoc, all three repository hygiene guards, the DST shared-state scanner and the conformance vectors. TiKV backend/server feature checks and the FDB backend feature check also passed (`review-docs-lint.log:3`, `review-docs-render.log:5`, `review-rustdoc.log:11`, `review-guards.log:18`, `review-statics.log:5`, `review-conformance.log:3`, `review-host-tikv.log:201`, `review-server-tikv.log:168`, `review-fdb-compile.log:46`). `ci-dry-run` ran its hygiene guards; its printed workspace build/test commands are not claimed as executed.

The remaining frozen gates are adjudicated from their captured output, with independent reruns distinguished above:

- **C4-ci — PASS (frozen evidence):** the log includes docs rendering, workspace fmt/clippy/build/tests, dependency checks, conformance, statics and DST, ending with `xtask ci: all checks passed` (`gate-logs/C4-ci.log:11`, `gate-logs/C4-ci.log:5054`, `gate-logs/C4-ci.log:5775`). The full instance wrapper was not independently rerun.
- **C4-verify — PASS (independently reproduced):** the frozen output likewise shows eight post-fix passes and seven pre-fix failures (`gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:168`).
- **C4-diff-cov — PASS (frozen evidence):** 423/431 instrumentable changed lines executed, 98.1%; 1,099 other changed production lines were unscored. This is the wrapper's coverage result, not an independent coverage measurement or proof that feature-gated runtime paths ran (`gate-logs/C4-diff-cov.log:2406`, `gate-logs/C4-diff-cov.log:2427`).
- **T4-batch-review — PASS (frozen evidence):** three passes report no findings and the aggregate reports zero blocking findings (`gate-logs/T4-batch-review.log:10`).
- **T4-contribution — N/A:** the contribution artifacts are absent by design at Check; their substantive audit must rerun at publish (`gate-logs/T4-contribution.log:10`). This deferred row creates no human-clearance item.
- **host-tikv — PASS (independently reproduced):** both the backend test target and server selection arms compile with their requested features (`gate-logs/host-tikv.log:2`, `review-host-tikv.log:201`, `review-server-tikv.log:168`).
- **C5-mutants — pending, evidence unavailable:** no `log` key or captured survivor report is supplied; this is the evidence decision recorded in C5, not a confirmed patch defect (`check-gates.json:66`).

Calibration applicability remains a human decision even though the tooling is available and the helper compiles. The source explicitly limits its figures to single-node clusters, and the raw first-attempt measurements required by the brief are outside these reviewer inputs. On representative test clusters, the runnable measurements are `cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture` with `WYRD_FDB_CLUSTER_FILE` set, and `cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture` with `WYRD_TIKV_PD_ENDPOINTS` set. Retain the host, versions, topology and all five timings per batch; an in-budget batch exceeding 2.5 seconds requires the value-set decision specified in `brief.md:315`. The separately labeled stress experiment does not decide calibration.

The prior-art investigation covered every affected file path within the supplied target and cannot recover merged or closed/rejected work from its single synthetic commit. No other checkout or builder rationale was read. `INTEGRATION.md` is absent from both the supplied target and bundle, so no additional §4 human-only list could be assessed (`review-evidence-audit.log:15`). All review artifacts and build outputs remain within the harness-owned cwd.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Bottom line.** I could not break the core fix. I re-ran the red→green proof myself and got the same result. Two edge cases undercut the docs' promise that a rolled-back client "can complete again". Both follow 0016's design as written, so they need a human call, not a rebuild.

## Evidence re-run

- Re-ran on a scratch copy of the patched target. With the fix: `cargo test -p wyrd-server --test multipart_reaper_completing` gives 8 passed. With every tracked change reverted and only the new file kept: 1 passed, 7 failed. That matches `gate-logs/C4-verify.log:168`.
- The test drives the real production path. It runs the built `wyrd custodian --reap-abandoned-uploads` binary over a seeded redb store (`crates/server/tests/multipart_reaper_completing.rs:228-238`). It is not a copy of production logic.
- The one leg that stays green on the base is H (`profile_mismatch_rolls_back_and_fences_no_completing_session`). It passes there because the profile check runs once per pass, before any session is read (`crates/custodian/src/reaper.rs:632-636`). The brief predicted this ("H is vacuous on the base").
- **Unwarranted gate claim (harness wording, not the patch):** `check-gates.json:48` says "8 test(s) ran red". The log it summarises says `1 passed; 7 failed` (`gate-logs/C4-verify.log:168-171`). The PASS verdict holds, but the count is wrong.

## Refutation attempts that landed

- NEEDS-HUMAN [human] — **The reaper's rollback always uses up a Complete attempt, even when no segment was written. Complete's own release refunds it in that case.**
  - `SessionRecord::completing_rollback` keeps `attempts` as the fence left them and always installs the `{seg}` obligation (`crates/core/src/multipart/session.rs:573-579`). The unit test pins this for `segments_written = 0` (`session.rs:980`).
  - The brief names Complete's own release as the peer to mirror. That release gives the attempt back and installs nothing when the cursor is 0 (`crates/core/src/multipart/complete.rs:513`, `:1333-1337`).
  - Concrete case: `Open@2, attempts 2` → Complete fence → `Completing@3, attempts 3, segments_written 0` → the gateway dies while validating the part list, before any segment batch → the reaper rolls back to `Open@4, attempts 3`. The client's retried Complete is then refused with `CompleteAttemptsExhausted` (`complete.rs:978`). The parts are stranded until the client aborts or the idle reaper takes the session. The same failure handled by a live completer costs nothing.
  - The stated reason is factually wrong. `reaper.rs:113-114` says "a segment batch whose answer the completer never saw may have landed past the cursor". But each segment batch moves the cursor in the same commit that writes its `seg:` records (`require(from).put(to)`, `complete.rs:1602-1607`). The rollback is a CAS (compare-and-swap) on the exact bytes it read, so a committed rollback from cursor 0 proves no segment of epoch `E` exists.
  - The real trade-off: always installing the obligation guards against a damaged cursor (the `completing_teardown` rule, `session.rs:541`), and 0016:2196-2198 plus the brief's D criterion both ask for the obligation unconditionally. A refund at cursor 0 would keep the client's retry budget. That is a 0016 decision. Whichever way it goes, `reaper.rs:113-114` should be corrected.
- NEEDS-HUMAN [human] — **A session rolled back near its idle deadline is idle-reaped on the very next pass.**
  - After the rollback, the session is `Open@E+1`. The idle arm measures progress from `created_at`, slot reservations and `psum` stamps only (`reaper.rs:1046-1050`). The Complete fence does not count.
  - Concrete case: last part at `T`. Complete fenced at `T + 7d − 5min`. The completer dies. Rollback at `T + 7d + 10min`. The next pass (≤ 30 s later) finds `now − progress > W_open` with all leases lapsed and fences the session to `Aborting`. The client's retry window is one pass interval, and the upload is lost.
  - The builder knew about this: the DST race row sets its clock "well inside `W_open` of the session's last progress, so the session the rollback leaves `Open` is not idle" (`crates/dst/tests/custodian.rs:11935`).
  - 0016 handles the matching over-age case on purpose (no rollback first, `0016:1919-1927`) but is silent on this one. The docs promise "so the client can complete again" without qualification (`reaper.rs:110`, `docs/design/architecture/08-crosscutting-concepts.md:113`, `06-runtime-view.md:116`). The same promise also fails in the attempts-exhausted case above. Options: count `fenced_at` as progress for one window after a rollback (a 0016 change, so file an issue), or at least qualify the docs.

## Notes (not routed)

- **Scope bends, comment- and test-only.** The brief allows only `custodian.rs:115`/`:117-124` in `crates/server/src/*`. The patch also edits the comments at `crates/server/src/custodian.rs:932-934` and `crates/server/src/cli.rs:129-131`, plus `crates/server/tests/custodian_gc.rs` and `docs/design/architecture/06-runtime-view.md`, none of which are on the owned list. Each keeps a doc or test accurate after the in-scope change, but the human granted the server exception narrowly.
- **Calibration figures** (`crates/core/src/multipart/knobs.rs:236-238`) appear in no frozen gate log. C4-ci runs only the in-memory `calibration_tests`, and `host-tikv` only compiles. They rest on `build-notes.md`, which I can't see. This is already a deferred T3 item for the human, so I am not raising it again.

## Tried and could not refute

- **Residency first.** An over-age session with its fence stamped more than δ (the clock-skew budget) ahead goes to `Aborting` (row `over_age_fence_ahead`). Moving the fence-ahead hold above `over_age` breaks that row.
- **The `created_at` clock guard.** The row `created_ahead` is held, and the row `created_skewed` is rolled back, so deleting the guard is now caught.
- **Boundary ticks.** `>` versus `>=` on both windows. A window measured from `created_at` instead of `fenced_at`. Progress-relative `W_completing` (the integration test's kept leg has parts two days old and a one-minute-old fence).
- **Edge cases.** Epoch exhaustion. Obligation-key collisions across Complete's release, the flip, the restore fence, the operator abort and the rollback (all are keyed by the `Completing` epoch, so none can collide with an unchanged `Completing@E`). Lost-fence classification over two keys (`lost_any` matches core's private copy, `crates/core/src/multipart/abort.rs:559-574`). Batch budgets for the two-obligation fence.
- **Race with a live completer.** The CAS on the bytes read, plus the epoch bump, makes both the segment batch and the flip conflict. DST covers both interleavings on a two-part upload whose chunk count exceeds one segment map (`RACE_PART_CHUNKS`).
- **The orphan grace (`G_orphan`).** The boundary leg would catch an exclusive check, and an off-by-one check, on GC's inclusive comparison. `LEASE_TTL_MILLIS` and `DEFAULT_LEASE_TTL_MILLIS` are both now held `≤ G_orphan` at compile time (`crates/server/src/custodian.rs:129-130`), closing the round-2 finding. `custodian_gc.rs` reads the constant instead of a literal.
- **`W_completing` against the largest legal Complete.** 512 root segments ÷ 49 segment puts per batch is about 11 batches, so even at a 5 s deadline per batch and `R_PUBLISH` = 3 rounds it fits well inside 15 min. No livelock.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced correctness bugs found. One optional reuse/simplification finding:

- `crates/custodian/src/reaper.rs:1559` — The new `lost_any` duplicates the existing multi-obligation conflict classifier at `crates/core/src/multipart/abort.rs:559`. Consider exposing the core helper with a `MetadataStore + ?Sized` parameter and reusing it here, keeping the ordering and `Moved`/`Taken`/`Unexplained` rules in one place. This is a maintenance suggestion, not a correctness defect or acceptance gate.

Validation used the frozen gate evidence; no tests were rerun and the target source was not modified.
<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata, commit integrity, admission/epoch state, stored fragments and maintenance events; boundaries: custodian ↔ zonal metadata/coordination and GC ↔ D-server storage (§14.1–§14.2).

No security findings. This diff adds recovery for abandoned `Completing` sessions without an identified weakening of the existing defences or a missing abuse-case test. No threat-model update is required by the changed behaviour.

- Atomic fencing and fail-closed guards remain intact: `crates/custodian/src/reaper.rs:1473` uses the existing exact-session/absent-obligation batch builder; profile and foreign-clock checks precede judgment (`:632`, `:967`), and the new judgment uses one clock reading with skew checks (`:1122`). The rollback retains the attempt charge and advances the epoch (`crates/core/src/multipart/session.rs:573`). Relevant rubric: §14.5 Torn write / half-commit, Clock skew, and Write-path DoS.
- GC grace remains 60 seconds with both strict late-write bounds (`crates/custodian/src/gc.rs:335`) and compile-time checks covering both pending-lease TTLs (`crates/server/src/custodian.rs:123`). Boundary coverage (`crates/custodian/tests/gc.rs:1842`), crash coverage (`crates/dst/tests/custodian.rs:11883`), and both publication/rollback interleavings (`:12096`) assert the protected outcomes. Relevant rubric: §14.5 Premature GC and Torn write; §14.6–§14.7 abuse-case tests.
- Dependency changes add only the existing workspace `wyrd-core` as a development dependency (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`); no new external package, build script or CI action is introduced (§14.5 Supply-chain compromise; ADR-0008/ADR-0030).

Reading-only review. Frozen `gate-logs/C4-ci.log` records the cited regression tests and dependency walls passing; `gate-logs/C4-verify.log` records eight tests passing with the fix and seven failing without it. No build or test was run during this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C5 Causal adequacy — Review the settled-round mutation results to finish assessing causal adequacy — the direct missing exits are repaired, but `C5-mutants` remains pending with no log and its instance wrapper is unavailable in this bundle, so surviving mutants cannot be adjudicated (`check-gates.json:66`, `review-evidence-audit.log:7`).
- [ ] T3 Runtime — Confirm the retained first-attempt calibration evidence and decide whether the unmeasured replicated topology is acceptable — feature compilation succeeds, but these reruns and frozen gate logs contain no live backend timings, and the documented single-node figures do not exercise replica-network latency (`brief.md:311`, `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `review-fdb-compile.log:46`, `review-host-tikv.log:201`).
- [ ] T4 Contribution — Confirm merged and closed/rejected prior art for the full changed surface — the path-by-path local investigation finds only one synthetic base commit and no remotes; the brief records the reaper search but does not supply complete calibration/GC history (`review-prior-art.log:1`, `review-prior-art.log:64`, `brief.md:345`).
- [ ] Validation — fitness-to-purpose — Approve the lifecycle policy for intended deployments — a live Complete exceeding fifteen minutes can be invalidated, over-age sessions are terminated, and foreign-clock sessions require operator intervention; automated correctness evidence cannot choose that operational tradeoff (`target/crates/custodian/src/reaper.rs:301`, `target/crates/custodian/src/reaper.rs:1133`, `target/crates/custodian/src/reaper.rs:981`).
- [ ] **The reaper's rollback always uses up a Complete attempt, even when no segment was written. Complete's own release refunds it in that case.**
- [ ] **A session rolled back near its idle deadline is idle-reaped on the very next pass.**
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [ ] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.
- [ ] **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- [ ] **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".
- [ ] **A rolled-back upload is idle-reaped on the very next pass when its last part is older than `W_open`, so "the client can complete again" is not true in that case.** The `Open` idle arm measures progress as `max(created_at, slot reserved_at, psum committed_at)` (`crates/custodian/src/reaper.rs:1046`, judged at `:1059`). The rollback is `fence_released` (`crates/core/src/multipart/session.rs:656`), which leaves no stamp on the `Open@E+1` record, so neither the Complete nor the rollback counts as progress. I ran a scratch-only probe through the real `wyrd custodian --reap-abandoned-uploads` binary over redb. The session was created, and its parts committed, 7 d 5 min ago, and its Complete was fenced 20 min ago, when its last progress was only 7 d − 16 min old: a legal Complete of a live upload. One-shot 1 ended at `Open @ 4`. One-shot 2 ended at `Aborting @ 5`, and the teardown destroyed the parts. A retried Complete answers `OperationAborted` until the rollback, so the client's only window is about one `--interval-secs` (30 s by default). The behaviour follows 0016's normative pseudocode (`0016:2184-2186`), so this is a spec question, not a coding slip. The DST race row avoids the case on purpose ("well inside `W_open` … so the session the rollback leaves Open is not idle", `crates/dst/tests/custodian.rs:11935`). Yet `reaper.rs:110` and `docs/design/architecture/08-crosscutting-concepts.md:113` promise without condition that the client can complete again. The human should decide between (a) stating the caveat in both docs and filing a 0016 follow-up (for example, counting the rollback as progress), or (b) accepting it as designed. Either way, the pass is no worse than before the patch, when the session stayed `Completing` forever.
- [ ] **The calibration figures written into source have no Check evidence, and the fixture is a best case beyond "single-node".** `crates/core/src/multipart/knobs.rs:236-238` states measured TiKV and FDB timings dated 2026-12-13. Both calibration tests skip at Check, because no cluster file is set: `batch_budget_calibration_against_fdb ... ok` and `..._tikv ... ok`, each "finished in 0.00s" (`gate-logs/C4-ci.log:2976`, `:3145`). The figures can only be confirmed against the raw first-attempt output the brief requires in `build-notes.md`, or the §9 run before merge. Separately, every calibration key is `calibrate/NNNNNN` on a fresh, empty prefix (`crates/metadata-conformance/src/lib.rs:1637-1639`). On TiKV that is very likely a single-region commit. A production fence spans the `mpu:`, `retire:` and `slot:` prefixes, which can sit in different regions. The caveat at `knobs.rs:240-243` names the single-node topology but not this single-range layout. Carried in part from round 1's T3 item. The new part is the single-range layout.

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
- Iteration delta (if iterating): Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Confirm the retained first-attempt calibration evidence and decide whether the unmeasured replicated topology is acceptable — feature compilation succeeds, but these reruns and frozen gate logs contain no live backend timings, and the documented single-node figures do not exercise replica-network latency (`brief.md:311`, `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `review-fdb-compile.log:46`, `review-host-tikv.log:201`).; T4 Contribution — Confirm merged and closed/rejected prior art for the full changed surface — the path-by-path local investigation finds only one synthetic base commit and no remotes; the brief records the reaper search but does not supply complete calibration/GC history (`review-prior-art.log:1`, `review-prior-art.log:64`, `brief.md:345`).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
