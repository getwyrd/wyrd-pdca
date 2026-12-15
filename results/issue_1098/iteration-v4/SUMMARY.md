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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.1% — 423 of 431 instrumentable changed lines executed (floor 80%); 431 of 1539 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.24s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1098: restore client-independent exits from multipart `Completing` and centralize orphan grace; no new implementation defect found, with deployment calibration and operational fitness remaining human decisions.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Durable state, epoch, obligation, clock and admission-count oracles distinguish the required outcomes, including residency before fence age; `brief.md:64`, `brief.md:87`, `target/crates/custodian/src/reaper/tests.rs:845`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked fix while retaining the new integration test produced a compiling baseline with seven failures and one pass; `review-red.log:414`, `target/crates/server/tests/multipart_reaper_completing.rs:607`. |
| C3 Change | PASS | The patch stays within the Completing lifecycle, grace ownership and calibration work; adjacent documentation and test updates preserve the existing deployment contract; `target/crates/custodian/src/reaper.rs:1136`, `target/crates/server/src/custodian.rs:123`. |
| C4 Verification (red→green) | PASS | Restoring the patch independently passes all eight regression tests and the new DST/GC cases; frozen full CI passes, with the local aggregate limited by the copy's missing advisory gitlink as detailed below; `review-green.log:17`, `review-ci.log:5039`, `gate-logs/C4-ci.log:5775`. |
| C5 Causal adequacy | PASS | The missing state exit itself is repaired: the atomic epoch fence invalidates stale publication while recording the cleanup debt, and residency wins even over a future fence stamp; `target/crates/custodian/src/reaper.rs:1136`, `target/crates/custodian/src/reaper.rs:1476`, `target/crates/custodian/src/reaper/tests.rs:899`. |
| T1 Structure | PASS | Existing core constructors and the common fence batch remain the authority for transitions; custodian owns reclaim grace and the server consumes it with lease-floor checks; `target/crates/custodian/src/reaper.rs:1425`, `target/crates/server/src/custodian.rs:123`. |
| T2 Shape | PASS | Existing wire shapes and attempt identity are preserved, cleanup names only the fenced epoch, and exhausted epochs remain explicitly held; `target/crates/core/src/multipart/session.rs:576`, `target/crates/custodian/src/reaper/tests.rs:1144`. |
| T3 Runtime | NEEDS-HUMAN | Accept the unchanged 2.5-second budget for the intended deployment or require representative measurements — live FDB/TiKV were not exercised here, frozen logs contain no timings, and source-reported single-node measurements exclude replica latency and multi-region commits; `target/crates/core/src/multipart/knobs.rs:232`, `review-calibration-environment.log:9`, `brief.md:311`. |
| T4 Contribution | N/A | Contribution artifacts are intentionally drafted later and must be audited at publish; path-based history and closed/unmerged PR checks were completed separately, and the frozen batch review is clean; `gate-logs/T4-contribution.log:10`, `review-prior-art.json:1`, `gate-logs/T4-batch-review.log:13`. |
| T5 Judgment | PASS | Boundary, foreign-clock, profile-refusal, crash, publication-race and exactly-once teardown evidence supports the safety claims; no additional builder-fixable concern was found; `target/crates/custodian/src/reaper/tests.rs:845`, `target/crates/dst/tests/custodian.rs:12083`, `target/crates/server/tests/multipart_reaper_completing.rs:1005`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that a 15-minute rollback window, 30-day residency ceiling and operator intervention for foreign-clock sessions suit the deployment — automated tests establish mechanics, not operational acceptability; `target/crates/custodian/src/reaper.rs:297`, `target/crates/custodian/src/reaper.rs:982`, `brief.md:202`. |

The independent evidence supports the lifecycle change. `cargo test --offline --locked -p wyrd-server --test multipart_reaper_completing` failed on the pre-fix tree and passed after `git stash pop`; the source was restored and still passes reverse-application checking (`review-target-state.log:29`). The full `cargo xtask ci` rerun passed formatting, clippy, workspace build, documentation lint/render, dependency-usage checks, conformance and DST. The custodian DST suite reports **63 passed, one ignored**, including both crash sweeps and both publication-race outcomes (`review-ci.log:4989`, `review-ci.log:5021`, `review-ci.log:5039`). The new orphan-grace boundary also passed (`review-ci.log:1742`). Both required TiKV feature builds passed independently (`review-host-tikv.log:107`, `review-host-tikv.log:208`), as did private-item documentation for the calibration helper (`review-rustdoc.log:12`).

The local aggregate CI result is **red solely because the disposable copy omits the advisory-db gitlink**: the index test fails and the advisory audit cannot obtain its pin (`review-ci.log:4432`, `review-ci.log:5119`). The synthetic base itself lacks that entry, and the patch does not touch it (`review-target-state.log:4`). This is a target-copy caveat, not a C4 patch defect. The frozen gate actually fetched the pinned database and passed its advisory/license checks (`gate-logs/C4-ci.log:5061`, `gate-logs/C4-ci.log:5085`, `gate-logs/C4-ci.log:5104`).

The remaining gate evidence was read with its limits preserved. The instance-scoped coverage wrapper was not independently rerun: its frozen output reports **423/431 instrumentable changed lines covered (98.1%)**, with 1,108 lines unscored (`gate-logs/C4-diff-cov.log:2406`, `gate-logs/C4-diff-cov.log:2427`). The three-pass review reports zero findings (`gate-logs/T4-batch-review.log:10`). The contribution audit is **N/A at Check**, explicitly owed at publish; the pending mutation scan is scheduled for the settled round and supplies no mutation result in this round (`check-gates.json:67`).

Prior-art investigation covered all 20 affected paths through GitHub default-branch commit history and compared their actual filenames against all 26 returned closed/unmerged PRs. The reaper history identifies the Open reaper, Completed expiry and cleanup-gate prerequisites; the conformance history contains no previous calibration. Closed PRs #647 and #336 overlap some files but address segmented maps and global-state policy, respectively; the other overlaps are dependency updates. No earlier implementation of these Completing exits was found. Queries, commit identities and changed-file lists are retained in `review-prior-art.json:150`, `review-prior-art.json:299`, `review-prior-art.json:890` and `review-prior-art.json:987`.

The calibration decision remains external to these passing behavioral tests. Docker and OpenSSL are present, but the configured FDB cluster file does not exist and no TiKV endpoint is configured (`review-calibration-environment.log:1`). The published source numbers are therefore not independently confirmed here. Before merge, verify the retained first-attempt output required by `brief.md:311`; the supplied single-node runners are `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance`. Explicitly accept the documented topology limitation or obtain measurements exercising the intended replica and key-region layout; rerunning the same single-node fixture cannot settle that question (`target/crates/core/src/multipart/knobs.rs:240`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Verdict: I could not refute the fix.** The red→green proof reproduces, the tests run the real one-shot CLI against real redb records, and every concrete attack below either failed or is already pinned by a test. Two minor items follow, one of them a scope question for the human.

## Evidence, re-run

- I re-ran the proof myself in a scratch copy of `$PDCA_TARGET`. Green: `cargo test -p wyrd-server --test multipart_reaper_completing` passed 8 of 8. Red: I reverted the seven production files (`crates/core/src/multipart/{knobs,retire,session}.rs`, `crates/custodian/src/{gc,reaper}.rs`, `crates/server/src/{cli,custodian}.rs`) and kept the new test. It still compiles against the base, and 7 of 8 fail on the same assertions as `gate-logs/C4-verify.log`. The test goes through the production path: it spawns the `wyrd` binary (`crates/server/tests/multipart_reaper_completing.rs:228-239`) and checks exact session bytes (`:606-611`, `:695-700`). It does not use a parallel copy of the logic.
- `check-gates.json`'s C4-verify `path_line` says "8 test(s) ran red". That overstates it. The red run is "1 passed; 7 failed" (`gate-logs/C4-verify.log`, and my own re-run). The test that stays green is the H leg, `crates/server/tests/multipart_reaper_completing.rs:841`. The brief predicts this (`brief.md:127`: "H is vacuous on the base"). The profile guard runs once per pass, before any session is judged (`crates/custodian/src/reaper.rs:635-639`), so it covers `Completing` sessions without any new code. This is a wording problem in the gate's summary, not a weak test.

## Findings

- NEEDS-HUMAN [human] — **The patch edits lines the brief puts off-limits.** The brief allows only the GC grace constant and its compile-time check in `crates/server/src/custodian.rs` (`brief.md:182-184`), and excludes "any other line of `crates/server/src/*`" (`brief.md:217`). The patch also changes:
  - the doc comment at `crates/server/src/cli.rs:129-131`;
  - the GC-wiring comment at `crates/server/src/custodian.rs:932-935`;
  - the test constant at `crates/server/tests/custodian_gc.rs:465` (a file not on the owned list);
  - `docs/design/architecture/06-runtime-view.md:116` (only `08-crosscutting-concepts.md` is listed).

  All four are comments, docs or a test constant, and each keeps the text true: without the `cli.rs` edit, its old line "the deployed GC pass shares this derivation exactly" would be false. Reverting them is not clearly better, so this is a scope call for the human: accept the overreach, or ask for it to be split out. Low severity.

## Refutation attempts that failed

- **Residency judged before fence age, and both clock guards.** The tick test covers: over-age with the fence stamped ahead, which goes to `Aborting`; `created_at` ahead, which is held; `created_at` exactly `δ_clock` ahead, which is rolled back; and the exact and neighbouring ticks of both windows (`crates/custodian/src/reaper/tests.rs:859-874`, `:897-924`). The two gaps flagged in iteration 1 are closed.
- **A taken obligation key on the second of two keys.** On the over-age edge, a `retire:records:` key already present beside an unchanged session is held, not counted as lost (`crates/custodian/src/reaper/tests.rs:1099-1123`). This kills the mutant where `lost_any` checks only the first key.
- **The rollback reaching another epoch's segments.** The group comes from `publish_target.epoch` (`crates/core/src/multipart/session.rs:481-486`). The integration leg seeds an `E+2` segment and checks it is left alone (`multipart_reaper_completing.rs:633-637`).
- **A session deleted while an older rollback obligation still stands.** The terminal delete scans the session's whole `retire:` range, every epoch included (`crates/custodian/src/retirement/sessions.rs:948-955`).
- **A healthy Complete outlasting `W_completing` (15 min) and being rolled back while still working.** One segment batch carries many segments within `MAX_BATCH_BYTES`, and a root has at most 512 segments (`crates/core/src/metadata.rs:186`). So the largest Complete needs about a dozen 5 s transaction envelopes, far under 15 minutes.
- **Charging the attempt at cursor 0** (`crates/core/src/multipart/session.rs:576-581`). This differs from Complete's own release, which gives the attempt back (`crates/core/src/multipart/complete.rs:31-38`). The cost: with `MAX_COMPLETE_ATTEMPTS = 3` (`crates/core/src/multipart/knobs.rs:375`), three completers that die right after their fence leave a fourth Complete answering `CompleteAttemptsExhausted`. But the charge is needed: Complete's in-doubt path relies on it (`crates/core/src/multipart/complete.rs:1029-1035`). That path tells that its own fence was rolled back by seeing an attempt spent since. If the reaper gave the attempt back, that Complete would fence again with a stamp already past `W_completing`. The code follows 0016:2197-2199 and documents why, so I am not raising it as a defect.
- **The `G_orphan` boundary test passing for the wrong reason** (the cleanup gate closed, instead of the mark's own grace). The marker is written once. Later passes return `Satisfied` without certifying again (`crates/custodian/src/orphan_identity.rs:568-579`), so the gate stays open, and the hold one tick early comes from the mark's own grace (`crates/custodian/tests/gc.rs`, the new leg).
- **A held foreign `Completing` session stalling the drain.** A held session only marks the step `Blocked`. The retirement leg still runs (`crates/custodian/src/reconciliation.rs:325-328`), the same as for a foreign `Open` session.
- **The DST rows not actually running.** All five new rows ran and passed in the CI gate (`gate-logs/C4-ci.log:5645-5689`). The race row checks both orders on a multi-part upload whose segment batch has landed.
- I did not re-raise the calibration figures in `knobs.rs`: they are an earlier deferred item, which the rubric treats as settled.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. This diff is clean on both advisory lenses: introduced correctness bugs and actionable reuse, simplification, or efficiency issues.

Reviewed the target source and frozen gate evidence. CI, clock-boundary tests, seeded crash/race tests, and GC-grace tests passed. The new integration file passed all eight tests with the patch; seven failed without it. No tests were rerun during this read-only review.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment durability, multipart metadata and commit atomicity, lease/epoch fencing, and maintenance telemetry. Boundaries: custodian (L4), zonal metadata/coordination (L4/L5), D-server reclamation, and the admin one-shot path (§14.1–14.2).

No security findings. No adverse security effect, weakened defence, or missing abuse-case test was identified in this diff.

- Atomic fencing is preserved: the new exits use the shared batch builder's exact session precondition and absent-obligation guards (`crates/custodian/src/reaper.rs:1476`, `crates/core/src/multipart/abort.rs:102`). Crash and publication-race tests assert that retirement cannot strand records or delete published segments (`crates/dst/tests/custodian.rs:11793`, `crates/dst/tests/custodian.rs:12096`). This preserves §14.5 **Torn write / half-commit observable** and **Premature GC**, with §14.6–14.7 coverage.
- Clock and admission guards remain fail-closed, including foreign clocks, timestamps beyond the skew budget, and profile mismatches (`crates/custodian/src/reaper.rs:970`, `crates/custodian/src/reaper.rs:1123`). Boundary and refusal tests cover the new exits (`crates/custodian/src/reaper/tests.rs:845`, `crates/custodian/src/reaper/tests.rs:1172`): §14.5 **Clock skew** and **Write-path DoS / resource exhaustion**.
- GC retains its 60-second grace and strict late-write bounds; deployment assertions preserve both pending-lease floors (`crates/custodian/src/gc.rs:335`, `crates/server/src/custodian.rs:129`). The boundary test rejects early reclamation (`crates/custodian/tests/gc.rs:1957`): §14.5 **Premature GC**, §14.6–14.7. Dependency changes introduce only test dependencies on the existing workspace crate (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`): §14.5 **Supply-chain compromise**.

Read-only review against the target's threat model, SECURITY.md, and relevant ADRs. Frozen gate evidence reports the cited tests passing; no build or tests were run for this review. No threat-model update is needed for these implementations of existing mitigations.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Accept the unchanged 2.5-second budget for the intended deployment or require representative measurements — live FDB/TiKV were not exercised here, frozen logs contain no timings, and source-reported single-node measurements exclude replica latency and multi-region commits; `target/crates/core/src/multipart/knobs.rs:232`, `review-calibration-environment.log:9`, `brief.md:311`.
- [ ] Validation — fitness-to-purpose — Confirm that a 15-minute rollback window, 30-day residency ceiling and operator intervention for foreign-clock sessions suit the deployment — automated tests establish mechanics, not operational acceptability; `target/crates/custodian/src/reaper.rs:297`, `target/crates/custodian/src/reaper.rs:982`, `brief.md:202`.
- [ ] **The patch edits lines the brief puts off-limits.** The brief allows only the GC grace constant and its compile-time check in `crates/server/src/custodian.rs` (`brief.md:182-184`), and excludes "any other line of `crates/server/src/*`" (`brief.md:217`). The patch also changes:
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [ ] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.
- [ ] **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- [ ] **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".
- [ ] **A rolled-back upload is idle-reaped on the very next pass when its last part is older than `W_open`, so "the client can complete again" is not true in that case.** The `Open` idle arm measures progress as `max(created_at, slot reserved_at, psum committed_at)` (`crates/custodian/src/reaper.rs:1046`, judged at `:1059`). The rollback is `fence_released` (`crates/core/src/multipart/session.rs:656`), which leaves no stamp on the `Open@E+1` record, so neither the Complete nor the rollback counts as progress. I ran a scratch-only probe through the real `wyrd custodian --reap-abandoned-uploads` binary over redb. The session was created, and its parts committed, 7 d 5 min ago, and its Complete was fenced 20 min ago, when its last progress was only 7 d − 16 min old: a legal Complete of a live upload. One-shot 1 ended at `Open @ 4`. One-shot 2 ended at `Aborting @ 5`, and the teardown destroyed the parts. A retried Complete answers `OperationAborted` until the rollback, so the client's only window is about one `--interval-secs` (30 s by default). The behaviour follows 0016's normative pseudocode (`0016:2184-2186`), so this is a spec question, not a coding slip. The DST race row avoids the case on purpose ("well inside `W_open` … so the session the rollback leaves Open is not idle", `crates/dst/tests/custodian.rs:11935`). Yet `reaper.rs:110` and `docs/design/architecture/08-crosscutting-concepts.md:113` promise without condition that the client can complete again. The human should decide between (a) stating the caveat in both docs and filing a 0016 follow-up (for example, counting the rollback as progress), or (b) accepting it as designed. Either way, the pass is no worse than before the patch, when the session stayed `Completing` forever.
- [ ] **The calibration figures written into source have no Check evidence, and the fixture is a best case beyond "single-node".** `crates/core/src/multipart/knobs.rs:236-238` states measured TiKV and FDB timings dated 2026-12-13. Both calibration tests skip at Check, because no cluster file is set: `batch_budget_calibration_against_fdb ... ok` and `..._tikv ... ok`, each "finished in 0.00s" (`gate-logs/C4-ci.log:2976`, `:3145`). The figures can only be confirmed against the raw first-attempt output the brief requires in `build-notes.md`, or the §9 run before merge. Separately, every calibration key is `calibrate/NNNNNN` on a fresh, empty prefix (`crates/metadata-conformance/src/lib.rs:1637-1639`). On TiKV that is very likely a single-region commit. A production fence spans the `mpu:`, `retire:` and `slot:` prefixes, which can sit in different regions. The caveat at `knobs.rs:240-243` names the single-node topology but not this single-range layout. Carried in part from round 1's T3 item. The new part is the single-range layout.
- [ ] C5 Causal adequacy — Review the settled-round mutation results to finish assessing causal adequacy — the direct missing exits are repaired, but `C5-mutants` remains pending with no log and its instance wrapper is unavailable in this bundle, so surviving mutants cannot be adjudicated (`check-gates.json:66`, `review-evidence-audit.log:7`).
- [ ] **The reaper's rollback always uses up a Complete attempt, even when no segment was written. Complete's own release refunds it in that case.**
- [ ] **A session rolled back near its idle deadline is idle-reaped on the very next pass.**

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
- Iteration delta (if iterating): Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the unchanged 2.5-second budget for the intended deployment or require representative measurements — live FDB/TiKV were not exercised here, frozen logs contain no timings, and source-reported single-node measurements exclude replica latency and multi-region commits; `target/crates/core/src/multipart/knobs.rs:232`, `review-calibration-environment.log:9`, `brief.md:311`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
