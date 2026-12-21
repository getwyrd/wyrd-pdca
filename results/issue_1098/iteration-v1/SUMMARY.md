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
- C4 diff coverage: changed lines executed by the patch's tests: fail — diff coverage 74.5% — 237 of 318 instrumentable changed lines executed (below the 80% floor); 318 of 1190 changed lines 
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.25s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1098's unattended `Completing` recovery and shared orphan grace pass behavioral red→green, but the patch still fails private-item rustdoc and the recorded diff-coverage floor.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery has falsifiable outcomes: residency takes precedence, rollback preserves the upload, foreign clocks are held, and reclamation waits for grace; brief.md:55 and brief.md:366. |
| C2 Reproduction (red pre-fix) | PASS | With tracked production changes stashed and the added test retained, the base compiled and failed seven of eight tests, including both missing exits; review-red.log:150 and crates/server/tests/multipart_reaper_completing.rs:606. |
| C3 Change | PASS | The previously absorbing state now has atomic exits with epoch-specific obligations, while the terminal deletion schedule remains intact; crates/custodian/src/reaper.rs:1133, crates/custodian/src/reaper.rs:1429, and crates/core/src/multipart/session.rs:573. |
| C4 Verification (red→green) | FAIL | Behavioral red→green is independently confirmed, but private-item documentation fails and frozen diff coverage is 237/318 (74.5%), below 80%; review-restored-green.log:17, review-rustdoc.log:11, and gate-logs/C4-diff-cov.log:2579. |
| C5 Causal adequacy | PASS | Tests demonstrate the missing transition is repaired without losing published segments or releasing admission twice; both crash exits and both publication-race orders passed, with no capability-probe workaround added; crates/dst/tests/custodian.rs:11793, crates/dst/tests/custodian.rs:12096, and review-dst.log:245. |
| T1 Structure | PASS | Core owns valid transition records, custodian owns judgment and grace, and calibration retains the trait-only dependency direction; crates/core/src/multipart/session.rs:573, crates/custodian/src/gc.rs:334, crates/metadata-conformance/Cargo.toml:11, and crates/metadata-tikv/Cargo.toml:32. |
| T2 Shape | PASS | The change follows the existing fence/clock seams and updates living architecture; formatting, spelling, docs lint/render, and diff whitespace checks passed; crates/custodian/src/reaper.rs:1472, docs/design/architecture/08-crosscutting-concepts.md:113, and review-docs-render.log:3. |
| T3 Runtime | NEEDS-HUMAN | Confirm the first-attempt FDB/TiKV calibration evidence and its deployment applicability — neither backend was timed in these reruns, frozen logs contain no measurements, and the source's figures describe single-node topology; review-calibration.log:25, review-calibration.log:33, and crates/core/src/multipart/knobs.rs:237. |
| T4 Contribution | NEEDS-HUMAN | Confirm path-based merged and closed/rejected prior art for the full changed surface — the brief records the reaper-path search, but the supplied one-commit target cannot settle the calibration/GC history; brief.md:345 and review-prior-art.log:1; the unresolved batch-review defect is detailed below. |
| T5 Judgment | NEEDS-HUMAN [impl] | Repair the dangling `seed_of` documentation link so the new calibration helper does not break private-item documentation builds under the repository's deny policy; crates/metadata-conformance/src/lib.rs:1654, Cargo.toml:293, and review-rustdoc.log:11. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the 15-minute rollback policy for intended workloads and the operational handling of foreign-clock uploads — automated fixtures establish the transitions, while deployment fitness remains a sign-off decision; crates/custodian/src/reaper.rs:294 and crates/custodian/src/reaper.rs:981. |

**One implementation defect is confirmed.** `cargo doc --offline -p wyrd-metadata-conformance --no-deps --document-private-items` exits 101 because the new link at `crates/metadata-conformance/src/lib.rs:1654` names no item. The error is a patch defect, not a toolchain or stale-target failure. Replace that link with accurate prose or a valid item reference, then rerun the same command. This independently reproduces the single finding recorded in `gate-logs/T4-batch-review.log:13`; it is not an additional distinct finding.

**Recovery behavior is independently reproduced.** The disposable target matched the complete patch before testing and again after restoration (`git apply --reverse --check patch.diff`, run with the input path adjusted from the target). Its synthetic base is `a925aaf`, representing `01d4403d37760267ee925cf414ad659d19ef55b2`. No stale-target caveat applies. Source citations above are relative to `$PDCA_TARGET`; input and evidence citations are relative to this review directory.

The independent sequence was: patched test run, `git stash push` of tracked changes while retaining the added test, base test run, `git stash pop`, and restored test run. The same command, `cargo test --offline -p wyrd-server --test multipart_reaper_completing`, produced eight passes, seven failures/one pass, then eight passes. The profile-mismatch leg passed on the base as the brief predicts. The kept-session leg's red result concerns the missing kept tally; the exit legs independently fail on durable session bytes. Logs are `review-green.log`, `review-red.log`, `review-stash.log`, and `review-restored-green.log`.

Additional independent checks passed:

- All 49 reaper unit tests and the core rollback-constructor test (`review-reaper-tests.log:104`, `review-core-test.log`).
- The deployed-value orphan-grace boundary test, including opening the cleanup gate before judging the mark's own grace (`review-gc-test.log:6`; `crates/custodian/tests/gc.rs:1886`).
- Five `reaper_completing` DST tests with `RUSTFLAGS="--cfg madsim"` and `MADSIM_TEST_NUM=50`: crash/restart for both exits, stage-reachability checks, and both flip/rollback interleavings (`review-dst.log:245`). The fixture actually uses a segmented upload (`crates/dst/tests/custodian.rs:10754`).
- `cargo fmt --all -- --check`, `typos`, docs lint, the 100-page docs render/link audit, and `git diff --check`.

**Frozen gate evidence remains separately attributable.** Instance-root wrappers are absent from this target by design; their captured results below are not represented as full independent reruns.

| Gate | Verdict | Evidence assessed |
|------|---------|-------------------|
| C4-ci | PASS | The captured output contains the compiler/test/scanner steps, DST tests, and final success; gate-logs/C4-ci.log:11, gate-logs/C4-ci.log:5354, and gate-logs/C4-ci.log:5769. This does not cover the separately failing private-item rustdoc command. |
| C4-verify | PASS | Captured eight green tests and seven red failures; independently reproduced above; gate-logs/C4-verify.log:10 and gate-logs/C4-verify.log:168. |
| C4-diff-cov | FAIL | The captured measurement is 74.5%; ten changed custodian lines and 71 calibration lines were not executed. This is a coverage shortfall, not proof of a runtime defect; gate-logs/C4-diff-cov.log:2579. |
| C5-mutants | N/A | Pending for the settled round, not executed or claimed green in this round; check-gates.json:65. |
| T4-batch-review | FAIL | One unresolved rustdoc finding, independently reproduced; gate-logs/T4-batch-review.log:13. |
| T4-contribution | N/A | Contribution artifacts are absent by design; substantive audit must rerun at publish; gate-logs/T4-contribution.log:10. |
| host-tikv | PASS | Captured feature-enabled clippy compilation completed for backend and server; gate-logs/host-tikv.log:2 and gate-logs/host-tikv.log:213. Compilation supplies no backend timing evidence. |

**Three human decisions remain.** First, retain or confirm the first raw outputs from `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance` before accepting the source's calibration claim: each operation-full and byte-full batch must report its charged operations/bytes, all five timings, successful commits, and a slowest time no greater than 2.5 seconds. The independent default-feature calibration run visibly skipped FDB because its feature was disabled and TiKV because no endpoints were configured. Docker and the local toolchain are available; this is an unexercised backend/topology dependency, not a claim that those tools are missing. The disclosed single-node measurements also do not establish a replicated deployment's latency bound.

Second, confirm the prior-art search for the full affected file set against merged and closed/rejected work. The brief records that search for `crates/custodian/src/reaper.rs` and names existing teardown peers, but this target contains only the synthetic base commit and no remote. No additional historical conclusion can be derived from it.

Third, accept fitness for the intended workload and decide the real-environment follow-up. Tier-1 disk-fault and Tier-2 kill/reconstruct observation is warranted for this custodian durability change (`AGENTS.md:78`); it complements the seeded DST results and is not promoted here into a deterministic gate. `INTEGRATION.md` was neither supplied nor present in the target, so any additional human-only items from its §4 must be checked at sign-off.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Bottom line:** I could not break the fix. The red→green proof holds up when re-run, and the reaper's two `Completing` exits match 0016's pseudocode (`0016:2188-2199`). What I did find: two clock-guard branches whose stated behaviour no test pins (both mutants survive every test), one doc that contradicts itself about the calibration, and two items only a human can settle.

## Re-run of the evidence

- Re-ran it myself on a scratch copy of `$PDCA_TARGET`. With the fix, `cargo test -p wyrd-server --test multipart_reaper_completing` passes 8/8. With the 7 production files put back to `HEAD`, 7 of 8 fail, at the same lines as `gate-logs/C4-verify.log`: `multipart_reaper_completing.rs:607`, `:696` ×2, `:754`, `:817`, `:932`, `:1038`. Each fails for the right reason: the session is left `Completing@3`, or the hold is never named, or `reaper_sessions_kept` is 0. The test reaches production only through the `wyrd` binary and seeded raw records, with no copy of production logic. The red is real.
- The C4-verify row in `check-gates.json` says "8 test(s) ran red". That is not quite right: the log says `1 passed; 7 failed`. The leg that stays green on the base is `profile_mismatch_rolls_back_and_fences_no_completing_session` (`multipart_reaper_completing.rs:841`). The brief predicted this ("H is vacuous on the base"). That leg cannot go red for any `Completing`-specific defect, because the profile check runs once per pass, before any session is read (`crates/custodian/src/reaper.rs:632-636`). It is regression cover, not red→green evidence. This is a wording issue in the harness, not a patch defect.

## Findings

- NEEDS-HUMAN [impl] — **Residency-first under a fence stamped ahead is claimed but never tested.** `crates/custodian/src/reaper.rs:118-119` promises "the ceiling is judged before the fence's stamp is read, so a fence stamped ahead never keeps an over-age session". This is 0016's residency-first rule (`0016:1919-1927`). I swapped the `ahead(fenced_at)` hold above `over_age` in `judge_completing` (`reaper.rs:1133-1139`). All 49 `wyrd-custodian` reaper unit tests and all 8 integration legs still pass. The failing case: a session with `created_at = now − 40 d` and `fenced_at = now + DELTA_CLOCK_MILLIS + 1` must end at `Aborting@E+1`, but the mutant holds it as `stamp-ahead-of-clock` instead. The tick test's over-age row uses `fenced = T`, which is not ahead (`crates/custodian/src/reaper/tests.rs:856`). Fix: add one row (over-age, fence ahead → `assert_fenced_to_aborting`) to `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks`.
- NEEDS-HUMAN [impl] — **The `created_at` clock guard for `Completing` never runs and can be deleted with no test failing.** `reaper.rs:1123-1132` is listed as MISS in `gate-logs/C4-diff-cov.log`, and deleting the block leaves 49/49 unit and 8/8 integration tests green. The branch matters when a server's clock was set back between Create and Complete. Example: `created_at = now + 1 h`, `fenced_at = now − 16 min`. With the guard, the session is held as `stamp-ahead-of-clock`. Without it, `over_age` saturates to 0, the fence stamp is not ahead, and the session is rolled back. The module doc (`reaper.rs:117-118`) and `08-crosscutting-concepts.md:113` ("its creation … is held the same way") both promise the hold, so it needs a tick test like the `Open` one.
- NEEDS-HUMAN [impl] — **`knobs.rs` now disagrees with itself about calibration.** `crates/core/src/multipart/knobs.rs:226` says `SLOWEST_OP_MILLIS` is "a bound the calibration held on both networked backends". But `MAX_BATCH_OPS` still says "**Uncalibrated.** … this slice has no backend to measure … must replace `SLOWEST_OP_MILLIS` with a measured figure" (`knobs.rs:257-260`), and `:247`/`:252` still say "the assumed latency". The brief's "replace only the 'assumed, not measured' wording" was followed literally, but a reader of `B_ops` now gets two opposite answers in one file. Reword `:247-260` to match (or point to `:226`). No constant changes.
- NEEDS-HUMAN [human] — **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- NEEDS-HUMAN [human] — **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".
- **Confirmed, already blocking (T4):** the intra-doc link `` [`seed_of`] `` at `crates/metadata-conformance/src/lib.rs:1654` points at nothing. No item named `seed_of` exists anywhere under `crates/`. The T4 finding is real, not a false positive, and the T4 row already sends it back.
- Minor test gap (not routed): the idempotence leg's claim that the teardown is "partly drained" after the fencing one-shot (`multipart_reaper_completing.rs:902-909`) is not asserted. I probed it: after that one-shot, the `retire:bytes:` obligation is still owed and `retire:records:` is drained, so the premise holds today. But a faster drain would quietly turn the leg into a fully-drained-in-one-pass case. One `assert!(!owes_nothing(&store, &id))` at `:940` would pin it.

## What I tried and could not break

- **Rollback vs. a live completer:** every segment batch and the flip require `mpu:<id>` at the exact `Completing@E` bytes (`crates/core/src/multipart/complete.rs` table rows `:149`, `:160`, `:211`), and the rollback requires the bytes it read, so exactly one side lands. The unit test covers a segment batch landing first (`Moved`), and the DST race covers the flip in both orders over a segmented upload (`RACE_PART_CHUNKS = MAX_MAP_CHUNKS/2 + 1`).
- **Obligation keys:** `retire:records:s:<id>:<E>` beside an unchanged `Completing@E` cannot be legitimate. Complete's release and flip move the session in the same batch, and later attempts use epoch `E+2` and above. So holding it as `obligation-key-taken` is correct. `lost_any` checks the bytes key first, then the records key, and the unit test covers both.
- **Batch shape:** `{session, all}` plus `{seg}` for the over-age edge, `{seg}` alone for the rollback, no slot pins, one commit. The unit test checks preconditions and puts exactly (`reaper/tests.rs`, `each_completing_exit_is_one_batch_installing_its_obligations`). `completing_rollback` reuses `fence_released(self.attempts)`, Complete's own release (`session.rs:573-579`).
- **Clock lifecycle (rubric):** `fenced_at_millis` is always stamped under the session's own `clock_source`, because Complete refuses a mismatched clock (`complete.rs:969`). So one clock covers stamp, judgment and rollback.
- **Is `W_completing` (15 min) long enough?** `MAX_ROOT_SEGMENTS = 512` puts of at most ~100 KB fit about 11 batches of 5 MB, each under 5 s. That is under 1 min per round, or about 3 min at `R_PUBLISH = 3`. A healthy maximum-size Complete is not rolled back.
- **`G_orphan`:** the deployed pass reads `wyrd_custodian::gc::G_ORPHAN_MILLIS` (`crates/server/src/custodian.rs:121`). Both strict bounds are checked at compile time in `gc.rs` and again in the server. The boundary test opens #1176's gate first, then pins `fenced_at + G − 1` (held) and `fenced_at + G` (reclaimed).

Scratch dirs I created (`pdca-adversary-1098-src`, `pdca-adversary-1098-tgt` under `$PDCA_SCRATCH`) were removed after this report.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — `crates/metadata-conformance/src/lib.rs:1654`: The new `seed_of` intra-doc link names no item. The crate inherits `broken_intra_doc_links = "deny"`, so documenting private items (`cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items`) fails on this link. Replace it with plain text referring to the returned seeding batch. Confirmed against the target source and the frozen `T4-batch-review` finding.

No additional correctness or reuse/simplification/efficiency findings in this diff. Validation relied on source inspection and frozen gate evidence; builds were not rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: chunk data, multipart metadata/admission state, commit atomicity, fencing/GC timing and maintenance audit events. Boundaries: custodian (L4), zonal metadata/coordination (L4/L5), and D-server reclamation.

- No security findings. The new exits preserve epoch advancement, session CAS and atomic retirement obligations (`crates/core/src/multipart/session.rs:573`, `crates/custodian/src/reaper.rs:1472`); clock-source and timestamp guards remain fail-closed (`crates/custodian/src/reaper.rs:982`, `crates/custodian/src/reaper.rs:1122`). These preserve §14.5 Torn write / half-commit, Premature GC and Clock skew mitigations.
- No missing abuse-case coverage identified for these changes. Crash recovery and both publication/rollback interleavings assert atomicity and preservation of published segments (`crates/dst/tests/custodian.rs:11793`, `crates/dst/tests/custodian.rs:12096`). The deployed grace remains 60 seconds with both strict late-write bounds, and the boundary test checks retention before expiry and reclamation at equality (`crates/custodian/src/gc.rs:334`, `crates/custodian/tests/gc.rs:1840`): §14.5 Premature GC; §14.6–14.7 atomicity and GC tests.
- No supply-chain widening beyond existing workspace code: both added dependencies are test-only `wyrd-core` references (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`), with no new external package, build script or CI action (§14.5 Supply-chain compromise).

Reading review only, including frozen C4-ci and C4-verify evidence. No builds or tests were run. No threat-model wording update is needed for these existing mitigation paths.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Confirm the first-attempt FDB/TiKV calibration evidence and its deployment applicability — neither backend was timed in these reruns, frozen logs contain no measurements, and the source's figures describe single-node topology; review-calibration.log:25, review-calibration.log:33, and crates/core/src/multipart/knobs.rs:237.
- [ ] T4 Contribution — Confirm path-based merged and closed/rejected prior art for the full changed surface — the brief records the reaper-path search, but the supplied one-commit target cannot settle the calibration/GC history; brief.md:345 and review-prior-art.log:1; the unresolved batch-review defect is detailed below.
- [ ] T5 Judgment — Repair the dangling `seed_of` documentation link so the new calibration helper does not break private-item documentation builds under the repository's deny policy; crates/metadata-conformance/src/lib.rs:1654, Cargo.toml:293, and review-rustdoc.log:11.
- [ ] Validation — fitness-to-purpose — Accept the 15-minute rollback policy for intended workloads and the operational handling of foreign-clock uploads — automated fixtures establish the transitions, while deployment fitness remains a sign-off decision; crates/custodian/src/reaper.rs:294 and crates/custodian/src/reaper.rs:981.
- [ ] **Residency-first under a fence stamped ahead is claimed but never tested.** `crates/custodian/src/reaper.rs:118-119` promises "the ceiling is judged before the fence's stamp is read, so a fence stamped ahead never keeps an over-age session". This is 0016's residency-first rule (`0016:1919-1927`). I swapped the `ahead(fenced_at)` hold above `over_age` in `judge_completing` (`reaper.rs:1133-1139`). All 49 `wyrd-custodian` reaper unit tests and all 8 integration legs still pass. The failing case: a session with `created_at = now − 40 d` and `fenced_at = now + DELTA_CLOCK_MILLIS + 1` must end at `Aborting@E+1`, but the mutant holds it as `stamp-ahead-of-clock` instead. The tick test's over-age row uses `fenced = T`, which is not ahead (`crates/custodian/src/reaper/tests.rs:856`). Fix: add one row (over-age, fence ahead → `assert_fenced_to_aborting`) to `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks`.
- [ ] **The `created_at` clock guard for `Completing` never runs and can be deleted with no test failing.** `reaper.rs:1123-1132` is listed as MISS in `gate-logs/C4-diff-cov.log`, and deleting the block leaves 49/49 unit and 8/8 integration tests green. The branch matters when a server's clock was set back between Create and Complete. Example: `created_at = now + 1 h`, `fenced_at = now − 16 min`. With the guard, the session is held as `stamp-ahead-of-clock`. Without it, `over_age` saturates to 0, the fence stamp is not ahead, and the session is rolled back. The module doc (`reaper.rs:117-118`) and `08-crosscutting-concepts.md:113` ("its creation … is held the same way") both promise the hold, so it needs a tick test like the `Open` one.
- [ ] **`knobs.rs` now disagrees with itself about calibration.** `crates/core/src/multipart/knobs.rs:226` says `SLOWEST_OP_MILLIS` is "a bound the calibration held on both networked backends". But `MAX_BATCH_OPS` still says "**Uncalibrated.** … this slice has no backend to measure … must replace `SLOWEST_OP_MILLIS` with a measured figure" (`knobs.rs:257-260`), and `:247`/`:252` still say "the assumed latency". The brief's "replace only the 'assumed, not measured' wording" was followed literally, but a reader of `B_ops` now gets two opposite answers in one file. Reword `:247-260` to match (or point to `:226`). No constant changes.
- [ ] **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- [ ] **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".
- [ ] `crates/metadata-conformance/src/lib.rs:1654`: The new `seed_of` intra-doc link names no item. The crate inherits `broken_intra_doc_links = "deny"`, so documenting private items (`cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items`) fails on this link. Replace it with plain text referring to the returned seeding batch. Confirmed against the target source and the frozen `T4-batch-review` finding.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- [ ] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [ ] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — T3 Runtime — Confirm the first-attempt FDB/TiKV calibration evidence and its deployment applicability — neither backend was timed in these reruns, frozen logs contain no measurements, and the source's figures describe single-node topology; review-calibration.log:25, review-calibration.log:33, and crates/core/src/multipart/knobs.rs:237.; T4 Contribution — Confirm path-based merged and closed/rejected prior art for the full changed surface — the brief records the reaper-path search, but the supplied one-commit target cannot settle the calibration/GC history; brief.md:345 and review-prior-art.log:1; the unresolved batch-review defect is detailed below.; T5 Judgment — Repair the dangling `seed_of` documentation link so the new calibration helper does not break private-item documentation builds under the repository's deny policy; crates/metadata-conformance/src/lib.rs:1654, Cargo.toml:293, and review-rustdoc.log:11.; **Residency-first under a fence stamped ahead is claimed but never tested.** `crates/custodian/src/reaper.rs:118-119` promises "the ceiling is judged before the fence's stamp is read, so a fence stamped ahead never keeps an over-age session". This is 0016's residency-first rule (`0016:1919-1927`). I swapped the `ahead(fenced_at)` hold above `over_age` in `judge_completing` (`reaper.rs:1133-1139`). All 49 `wyrd-custodian` reaper unit tests and all 8 integration legs still pass. The failing case: a session with `created_at = now − 40 d` and `fenced_at = now + DELTA_CLOCK_MILLIS + 1` must end at `Aborting@E+1`, but the mutant holds it as `stamp-ahead-of-clock` instead. The tick test's over-age row uses `fenced = T`, which is not ahead (`crates/custodian/src/reaper/tests.rs:856`). Fix: add one row (over-age, fence ahead → `assert_fenced_to_aborting`) to `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks`.; **The `created_at` clock guard for `Completing` never runs and can be deleted with no test failing.** `reaper.rs:1123-1132` is listed as MISS in `gate-logs/C4-diff-cov.log`, and deleting the block leaves 49/49 unit and 8/8 integration tests green. The branch matters when a server's clock was set back between Create and Complete. Example: `created_at = now + 1 h`, `fenced_at = now − 16 min`. With the guard, the session is held as `stamp-ahead-of-clock`. Without it, `over_age` saturates to 0, the fence stamp is not ahead, and the session is rolled back. The module doc (`reaper.rs:117-118`) and `08-crosscutting-concepts.md:113` ("its creation … is held the same way") both promise the hold, so it needs a tick test like the `Open` one.; **`knobs.rs` now disagrees with itself about calibration.** `crates/core/src/multipart/knobs.rs:226` says `SLOWEST_OP_MILLIS` is "a bound the calibration held on both networked backends". But `MAX_BATCH_OPS` still says "**Uncalibrated.** … this slice has no backend to measure … must replace `SLOWEST_OP_MILLIS` with a measured figure" (`knobs.rs:257-260`), and `:247`/`:252` still say "the assumed latency". The brief's "replace only the 'assumed, not measured' wording" was followed literally, but a reader of `B_ops` now gets two opposite answers in one file. Reword `:247-260` to match (or point to `:226`). No constant changes.; `crates/metadata-conformance/src/lib.rs:1654`: The new `seed_of` intra-doc link names no item. The crate inherits `broken_intra_doc_links = "deny"`, so documenting private items (`cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items`) fails on this link. Replace it with plain text referring to the returned seeding batch. Confirmed against the target source and the frozen `T4-batch-review` finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
