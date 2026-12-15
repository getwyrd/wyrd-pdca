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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.1% — 423 of 431 instrumentable changed lines executed (floor 80%); 431 of 1555 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.32s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Issue #1098 — autonomous `Completing` upload exits, shared orphan grace, and batch-budget calibration: no implementation defect found; deployment-budget policy and fitness require human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria distinguish stalled, over-age, live, foreign-clocked and profile-mismatched uploads, and require durable teardown without releasing admission twice; `brief.md:64`, `target/crates/server/tests/multipart_reaper_completing.rs:14`. |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the added CLI test retained, the base compiled and produced seven failures and one pass; the profile refusal alone already passed, so it is not claimed as reproduced red; `review-red-green.log:418`. |
| C3 Change | PASS | The change stays within the requested lifecycle and grace ownership: both exits use the existing atomic fence contract, preserving the attempt identity and leaving the tombstone mechanism alone; `target/crates/custodian/src/reaper.rs:1425`, `target/crates/core/src/multipart/session.rs:576`, `target/crates/server/src/custodian.rs:123`. |
| C4 Verification (red→green) | PASS | Restoring the patch gives eight passing CLI tests; clock-boundary, GC and new DST cases also pass locally, while the frozen CI log covers the checks unavailable in this sandbox; `review-red-green.log:471`, `review-ci.log:1400`, `review-ci.log:1500`, `review-ci.log:4580`, `gate-logs/C4-ci.log:5775`. |
| C5 Causal adequacy | PASS | The missing autonomous state transition is addressed directly: residency wins over fence age, and the session CAS fences late publication while creating its cleanup obligations atomically; no capability probe or load-time symptom guard was added; `target/crates/custodian/src/reaper.rs:1136`, `target/crates/custodian/src/reaper.rs:1476`, `target/crates/core/src/multipart/abort.rs:95`. |
| T1 Structure | PASS | State-transition constructors remain in core, the reaper uses the metadata trait and shared fence builder, and calibration receives budget values without introducing a concrete backend dependency into the shared suite; `target/crates/core/src/multipart/session.rs:576`, `target/crates/metadata-conformance/src/lib.rs:1578`, `target/crates/metadata-fdb/Cargo.toml:39`. |
| T2 Shape | PASS | Boundary tests distinguish equality from expiry and cover ahead-of-clock stamps; compile-time bounds retain both lease floors and strict late-write margins against the deployed grace; `target/crates/custodian/src/reaper/tests.rs:845`, `target/crates/server/src/custodian.rs:129`, `target/crates/custodian/src/gc.rs:339`. |
| T3 Runtime | NEEDS-HUMAN | Choose the supported network-latency envelope or #655 budget revaluation, and confirm the retained raw measurements — source-reported TiKV at 2 ms takes 2.66 s and FDB at 10 ms takes 2.94 s against 2.5 s; live replicated backends were not exercised here, so timing evidence rests on source-reported results, not these reruns; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`, `review-calibration-environment.log:3`. |
| T4 Contribution | N/A | Contribution artifacts are intentionally absent at Check and must be audited at publish; path-based merged and closed/rejected prior art was independently checked, and the frozen batch review reports no findings; `gate-logs/T4-contribution.log:10`, `review-prior-art.json:3`, `gate-logs/T4-batch-review.log:13`. |
| T5 Judgment | PASS | Crash cuts assert intermediate durable state and eventual count correctness; both multi-segment Complete/rollback interleavings protect the winner's segments, and no new builder-fixable concern remains; `target/crates/dst/tests/custodian.rs:12616`, `target/crates/dst/tests/custodian.rs:12655`, `review-ci.log:4589`, `review-ci.log:4593`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm that the fifteen-minute rollback window and operator intervention for foreign-clocked uploads meet the intended recovery objectives — passing transition tests cannot decide acceptable interruption of a slow live Complete or how promptly operators clear held sessions; `target/crates/custodian/src/reaper.rs:298`, `target/crates/custodian/src/reaper.rs:984`. |

**The implementation evidence is independently reproduced.** The regression command was `cargo test -p wyrd-server --test multipart_reaper_completing --offline`, run inside the supplied disposable target before and after `git stash pop`. The red leg failed assertions on durable state and the held/kept signals, rather than failing to compile. The restored tree matches `patch.diff`, has no leftover reviewer stash, and passes `git diff --check` (`review-target-state.log:4`). No implementation files were edited.

The local CI run exercised the new reaper unit tests, the fence/drain GC boundary, all 17 deployed custodian-GC tests, the calibration harness tests, and all five new seeded DST cases. In particular, the deployed GC test retains fragments within grace and reclaims them at equality (`review-ci.log:2981`); the rollback/flip race and crash cuts pass (`review-ci.log:4548`, `review-ci.log:4556`, `review-ci.log:4580`, `review-ci.log:4589`, `review-ci.log:4593`). Private-item documentation also builds with `cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items` (`review-rustdoc.log:11`).

**The local aggregate CI result has environment limitations, not a demonstrated patch defect.** This sandbox lacks `cargo-fmt` and `cargo-clippy` (`review-ci.log:22`, `review-ci.log:28`). Its synthetic base index also lacks the `.github/advisory-db` gitlink: the existing pin test fails and the dependency audit cannot resolve its pin (`review-ci.log:4190`, `review-ci.log:4208`). The patch does not change that index entry or test. Typos, documentation lint/render, dependency-usage scanning, conformance vectors, statics and deployment guards ran successfully. The frozen CI log shows the original pin test and actual dependency audits succeeding, and ends with all checks passed (`gate-logs/C4-ci.log:4621`, `gate-logs/C4-ci.log:5066`, `gate-logs/C4-ci.log:5775`). The aggregate exits 1 with five failed steps attributable to those tooling/index limitations (`review-ci.log:4679`); this review does not claim an independently green full CI run.

The frozen gate rows were adjudicated as follows; instance-scoped wrappers were not treated as missing target files:

| Gate | Verdict | Evidence |
|------|---------|----------|
| C4-ci | PASS | Frozen full run passes; local execution and its environment caveats are distinguished above; `gate-logs/C4-ci.log:5775`. |
| C4-verify | PASS | Independent seven-failure red leg and eight-pass green leg agree with the captured gate; `review-red-green.log:418`, `review-red-green.log:471`, `gate-logs/C4-verify.log:171`. |
| C4-diff-cov | PASS | Frozen measurement is 423/431 instrumentable changed lines, 98.1%; 1,124 unscored lines are explicitly not counted as covered; `gate-logs/C4-diff-cov.log:2406`, `gate-logs/C4-diff-cov.log:2430`. |
| T4-batch-review | PASS | All three captured reviews report clean; zero blocking, rejected or noise-dropped findings; `gate-logs/T4-batch-review.log:10`. |
| T4-contribution | N/A | Explicitly deferred until the mandatory publish-time artifact audit; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Captured clippy invocations compile the TiKV tests and server `tikv,etcd` selection; this is compilation evidence, not live timing; `gate-logs/host-tikv.log:2`, `gate-logs/host-tikv.log:213`. |
| C5-mutants | N/A | Scheduled for the settled round and currently pending; no mutation result is claimed; `check-gates.json:66`. |

**Prior art was checked by changed path.** GitHub history was queried at bundle base `01d4403d37760267ee925cf414ad659d19ef55b2` for all 20 affected paths, including the former `crates/core/src/multipart.rs` before its split. The closed/unmerged search returned 26 candidates; each candidate's changed files were intersected with this patch's paths. Overlaps beyond dependency updates were #647 (segmented-map representation) and #336 (DST global-state policy), neither an earlier Completing-reaper implementation. The merged reaper history contains the Open reaper, completed-session expiry and cleanup-gate integration; the new CLI test path has no merged history. Queries, counts and intersections are retained in `review-prior-art.json:4`, `review-prior-art.json:537` and `review-prior-art.json:575`.

**The remaining runtime decision concerns an observed budget boundary, not merely missing single-node testing.** The patch now reports replicated and multi-region measurements, including over-bound in-budget batches. Their raw output is not in the supplied gate logs; this review did not read the deliberately withheld builder notes. Docker is available here, but the configured FDB cluster file does not exist and TiKV endpoints are unset (`review-calibration-environment.log:1`, `review-calibration-environment.log:7`). Per `brief.md:315`, leave constants unchanged in this patch and have the human assess the retained first-attempt output, deployment applicability and any #655 value-set change. `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance` are the supplied single-node rerun commands; deployment acceptance additionally needs the replicated latency conditions described at `target/crates/core/src/multipart/knobs.rs:237`. Tier-1 disk-fault and Tier-2 kill/reconstruct observation remain useful follow-up for this custodian durability change, as the standing rubric requests; they are not Check gates.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart-reaper-completing-exit)

Inputs: `patch.diff`, `brief.md`, `check-gates.json`, `gate-logs/`. Every `path:line` below is on the target source at `$PDCA_TARGET`.

## Summary

I could not break the reaper's `Completing` arms. I re-ran the proof myself: 7 of the 8 legs fail on the base and all 8 pass with the fix. A deliberate break of the residency-first rule was caught, the new crash and race rows ran in CI, and the clock identity holds. Two findings remain. A comment claims a test proves the deployed GC grace is wired to `G_orphan`; a break of that wiring keeps every test green (`[impl]`, a comment fix). The rollback at segment cursor 0 differs from Complete's own release on purpose, and a human should choose between the two (`[human]`).

## What I tried and could not break

- **Red→green, re-run independently.** I used a scratch copy with its own build directory and the real `wyrd custodian --reap-abandoned-uploads` binary. With the fix, all 8 legs of `crates/server/tests/multipart_reaper_completing.rs` pass. With the production files reverted to the base and the test kept, 7 fail. This matches `gate-logs/C4-verify.log`. The legs reach production only through the CLI and raw seeded records, so they do not test a copy of the code.
- **Negation 15′** (fence age judged before residency: keep any session whose fence is inside `W_completing` before the ceiling check in `judge_completing`, `crates/custodian/src/reaper.rs:1113`). I applied it and both test levels went red:
  - `over_age_completing_session_with_a_recent_fence_goes_straight_to_aborting`;
  - `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks` (`crates/custodian/src/reaper/tests.rs:882`).
- **Round-1 surviving mutants.** Both are now pinned by new rows in the tick test:
  - fence stamped ahead on an over-age session: `crates/custodian/src/reaper/tests.rs:869`, asserted at `:899`;
  - `created_at` stamped ahead: `:874`, the guard at `reaper.rs:1126`.
- **Lost-fence classification over both obligation keys.** `lost_any` (`reaper.rs:1562`) is a line-for-line copy of core's private `lost_any` (`crates/core/src/multipart/abort.rs:559-574`). A taken `retire:records:` key behind a ceiling fence is held, not counted as contention (`reaper/tests.rs:1099-1123`).
- **One clock per lifecycle (ADR-0009).** `fenced_at_millis` is only ever stamped on the session's own `clock_source`: Complete refuses a request whose clock differs (`crates/core/src/multipart/complete.rs:969`). The reaper compares that same source before judging (`reaper.rs`, `visit`).
- **Race and crash coverage (Tier-0 DST, the deterministic simulation suite).** The Complete-vs-rollback row runs the production Create, Complete and reaper on a multi-segment upload, in both orders. The crash rows stop all I/O at the cut, then restart and check that the exit finishes. All five new rows ran in `gate-logs/C4-ci.log:5644-5689`.
- **Liveness of `W_completing` against a slow, healthy Complete.** At most 512 root segments, about 48 segment puts per batch and `R_PUBLISH = 3` (`crates/core/src/multipart/knobs.rs:383`). That is roughly a dozen 5-second batches per round. A live Complete stays well under 15 minutes, so the rollback cannot keep killing a healthy completer.

## Findings

- NEEDS-HUMAN [impl] — **The claim that a test pins the deployed GC grace to `G_orphan` is false.** `crates/server/tests/custodian_gc.rs:462-464` says its boundary legs "pin that the deployed loop honours `G_orphan` itself". `crates/custodian/tests/gc.rs:1826-1829` says the same. I changed `crates/server/src/custodian.rs:123` back to `const GC_GRACE_WINDOW_MILLIS: u64 = crate::cli::LEASE_TTL_MILLIS;`. It still compiles: every compile-time assert at `custodian.rs:129-144` holds at 60 000. All 17 `custodian_gc` tests still pass. No test can tell the two apart, because both constants are 60 000. This is the gap round 2's carry-forward named ("rests only on `custodian.rs:121`, which no test reads"), and switching `GRACE_MILLIS` to read `G_ORPHAN_MILLIS` does not close it. Runtime behaviour is the same today, so this is a claims fix, not a logic fix. Reword both comments to say the wiring holds by construction at `custodian.rs:123` and the value is pinned at `crates/custodian/tests/gc.rs:1846-1848`. In the same pass, fix two stale comments the patch left: `crates/custodian/tests/gc_mark_sweep.rs:16` and `:102-103` still say `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`, which is no longer true.
- NEEDS-HUMAN [human] — **At segment cursor 0 the reaper's rollback charges the client an attempt that Complete's own release would give back.** `SessionRecord::completing_rollback` (`crates/core/src/multipart/session.rs:576-582`, used at `reaper.rs:1440`) always keeps `attempts` charged and installs `retire:records:{seg}`. At cursor 0, `release_batch` (`crates/core/src/multipart/complete.rs:1335-1336`) restores the pre-fence attempts and installs nothing. The patch says so openly (`session.rs:567-571`). Concrete case:
  - A completer dies before its first segment batch lands (for example, while it reads and validates the part list), three times.
  - `MAX_COMPLETE_ATTEMPTS = 3` (`knobs.rs:391`) is then used up, although no segment epoch was ever minted.
  - The upload sits `Open` with no Complete the fence will admit. The client must abort and upload every part again.

  The brief's instructions disagree here, so this needs a human call. Scope says "exactly as 0016's pseudocode spells them" (`brief.md:197-199`; `0016:2197-2198` installs the obligation unconditionally). The citations name Complete's release as the peer (`brief.md:337-339`). Matching the release at cursor 0 looks equally safe: the rollback's compare-and-swap on the session bytes blocks any segment batch still in flight, and with no obligation installed the attempt cap's bound on obligations (X58) is untouched. Pick one. If the choice is "match the release", the builder needs a one-branch change plus a tick row.

## Notes (no action needed)

- `check-gates.json` C4-verify says "8 test(s) ran red". Only 7 failed on the base; `profile_mismatch_rolls_back_and_fences_no_completing_session` (`multipart_reaper_completing.rs:841`) passed, as `brief.md:128` predicted. That leg cannot go red from anything in this diff: the profile guard runs once for the whole pass and predates it, and `judge_completing` never reads the profile. So H confirms existing behaviour; it is not red→green evidence for this patch. The wording comes from the harness, not the builder.
- The patch edits a doc comment at `crates/server/src/cli.rs:129-131`. The brief puts every line of `crates/server/src/*` except the `custodian.rs` grace constant out of scope (`brief.md:182-184`, `:217`). The edit is comment-only and keeps a cross-reference true after the constant moved, so I am not raising it.
- The `B_ops` calibration figures in `knobs.rs:232-262` (over the bound on replicated TiKV with a client 2 ms or more away) were already deferred to the human in earlier rounds. Per the rubric's deferral rule I am not raising them again.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings. The diff is clean on both advisory lenses: no introduced correctness bugs or actionable reuse, simplification, or efficiency issues were identified within its scope.

Reviewed the changed source at `$PDCA_TARGET` and the supplied frozen gate evidence. Tests were not re-run; the target was left unchanged.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: fragment bytes, multipart metadata/admission state, commit integrity and maintenance events; boundaries: zonal metadata/coordination, custodian maintenance authority and GC deletion of D-server fragments (§14.1–§14.2).

No security findings in this diff. No weakened defence, missing abuse-case coverage or necessary threat-model update identified.

- The new exits retain foreign-clock and skew guards, exact-session CAS, absent-obligation preconditions and atomic retirement obligations (`crates/custodian/src/reaper.rs:984`, `crates/custodian/src/reaper.rs:1125`, `crates/custodian/src/reaper.rs:1476`). These preserve §14.5 “Torn write / half-commit observable” and “Clock skew extends a lease or breaks GC timing”.
- The deployed orphan grace remains 60 seconds, with strict late-write bounds and checks against both pending-lease TTLs (`crates/custodian/src/gc.rs:335`, `crates/server/src/custodian.rs:123`). Boundary coverage asserts no reclamation one tick early (`crates/custodian/tests/gc.rs:1956`), supporting §14.5 Premature GC.
- Crash/restart coverage exercises both exits, and the publication race asserts that a stale flip loses while a winning publication retains its segments (`crates/dst/tests/custodian.rs:11883`, `crates/dst/tests/custodian.rs:12096`; §14.6–§14.7). The dependency additions are existing workspace crates used only for tests (`crates/metadata-fdb/Cargo.toml:47`, `crates/metadata-tikv/Cargo.toml:40`; §14.5 Supply-chain compromise).

Reading review only. The supplied C4-ci log records the relevant tests passing; C4-verify records all eight integration tests passing with the fix. No builds or tests were run for this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Choose the supported network-latency envelope or #655 budget revaluation, and confirm the retained raw measurements — source-reported TiKV at 2 ms takes 2.66 s and FDB at 10 ms takes 2.94 s against 2.5 s; live replicated backends were not exercised here, so timing evidence rests on source-reported results, not these reruns; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`, `review-calibration-environment.log:3`.
- [ ] Validation — fitness-to-purpose — Confirm that the fifteen-minute rollback window and operator intervention for foreign-clocked uploads meet the intended recovery objectives — passing transition tests cannot decide acceptable interruption of a slow live Complete or how promptly operators clear held sessions; `target/crates/custodian/src/reaper.rs:298`, `target/crates/custodian/src/reaper.rs:984`.
- [ ] **The claim that a test pins the deployed GC grace to `G_orphan` is false.** `crates/server/tests/custodian_gc.rs:462-464` says its boundary legs "pin that the deployed loop honours `G_orphan` itself". `crates/custodian/tests/gc.rs:1826-1829` says the same. I changed `crates/server/src/custodian.rs:123` back to `const GC_GRACE_WINDOW_MILLIS: u64 = crate::cli::LEASE_TTL_MILLIS;`. It still compiles: every compile-time assert at `custodian.rs:129-144` holds at 60 000. All 17 `custodian_gc` tests still pass. No test can tell the two apart, because both constants are 60 000. This is the gap round 2's carry-forward named ("rests only on `custodian.rs:121`, which no test reads"), and switching `GRACE_MILLIS` to read `G_ORPHAN_MILLIS` does not close it. Runtime behaviour is the same today, so this is a claims fix, not a logic fix. Reword both comments to say the wiring holds by construction at `custodian.rs:123` and the value is pinned at `crates/custodian/tests/gc.rs:1846-1848`. In the same pass, fix two stale comments the patch left: `crates/custodian/tests/gc_mark_sweep.rs:16` and `:102-103` still say `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`, which is no longer true.
- [ ] **At segment cursor 0 the reaper's rollback charges the client an attempt that Complete's own release would give back.** `SessionRecord::completing_rollback` (`crates/core/src/multipart/session.rs:576-582`, used at `reaper.rs:1440`) always keeps `attempts` charged and installs `retire:records:{seg}`. At cursor 0, `release_batch` (`crates/core/src/multipart/complete.rs:1335-1336`) restores the pre-fence attempts and installs nothing. The patch says so openly (`session.rs:567-571`). Concrete case:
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
- [ ] **The patch edits lines the brief puts off-limits.** The brief allows only the GC grace constant and its compile-time check in `crates/server/src/custodian.rs` (`brief.md:182-184`), and excludes "any other line of `crates/server/src/*`" (`brief.md:217`). The patch also changes:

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
- Iteration delta (if iterating): Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Choose the supported network-latency envelope or #655 budget revaluation, and confirm the retained raw measurements — source-reported TiKV at 2 ms takes 2.66 s and FDB at 10 ms takes 2.94 s against 2.5 s; live replicated backends were not exercised here, so timing evidence rests on source-reported results, not these reruns; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`, `review-calibration-environment.log:3`.; **The claim that a test pins the deployed GC grace to `G_orphan` is false.** `crates/server/tests/custodian_gc.rs:462-464` says its boundary legs "pin that the deployed loop honours `G_orphan` itself". `crates/custodian/tests/gc.rs:1826-1829` says the same. I changed `crates/server/src/custodian.rs:123` back to `const GC_GRACE_WINDOW_MILLIS: u64 = crate::cli::LEASE_TTL_MILLIS;`. It still compiles: every compile-time assert at `custodian.rs:129-144` holds at 60 000. All 17 `custodian_gc` tests still pass. No test can tell the two apart, because both constants are 60 000. This is the gap round 2's carry-forward named ("rests only on `custodian.rs:121`, which no test reads"), and switching `GRACE_MILLIS` to read `G_ORPHAN_MILLIS` does not close it. Runtime behaviour is the same today, so this is a claims fix, not a logic fix. Reword both comments to say the wiring holds by construction at `custodian.rs:123` and the value is pinned at `crates/custodian/tests/gc.rs:1846-1848`. In the same pass, fix two stale comments the patch left: `crates/custodian/tests/gc_mark_sweep.rs:16` and `:102-103` still say `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`, which is no longer true.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
