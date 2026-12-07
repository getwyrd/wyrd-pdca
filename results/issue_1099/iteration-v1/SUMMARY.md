# Result — issue 1099 / multipart-tombstone-expiry

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: a `Completed` multipart session never leaves the store, and the window that should
  end it is measured from the wrong instant.
  - **No expiry.** The deployed loop hands the retirement leg `Tombstone::Retain`
    (`crates/custodian/src/reaper.rs:304-317`, passed at
    `crates/server/src/custodian.rs:628`). So every `Completed` session keeps its record and its
    admission slot forever (`crates/custodian/src/retirement/sessions.rs:924`). Admission counts
    tombstones (`0016:965-969`), so completed uploads alone eventually fill `MAX_SESSIONS`.
  - **The input cannot judge a session.** `Tombstone` is one value for the whole pass
    ("the window has passed for every `Completed` session this pass reads",
    `crates/custodian/src/retirement.rs:386-400`). It reads no session's stamp and no clock
    identity, so it cannot hold a foreign-clocked session while expiring a local one.
  - **The stamp is taken too early.** The caller supplies `completed_at_millis` before Complete
    fences and writes segments (`crates/core/src/multipart/complete.rs:1465-1475`, `:1516`,
    `:1522`), and it is persisted unchanged (`:1834`). A slow Complete therefore publishes a
    tombstone with part or all of its window already gone. An identical retry straight after
    gets `NoSuchUpload` instead of `AlreadyCompleted` (round-2 reviewer probe).
- Success criterion: a NEW test file `crates/server/tests/multipart_reaper_tombstone.rs`.
  Every leg asserts on durable store state.
  **(G) Tombstone expiry, through the one-shot** (`wyrd custodian --data-dir <dir>
  --reap-abandoned-uploads`, as a bounded subprocess):
  - A local-clock `Completed` session whose `completed_at_millis` is older than `W_tombstone`,
    with no session `retire:` obligation and an empty `sidx:` range, has its record deleted and
    `mpuctl.count` lowered by exactly one.
  - A `Completed` session inside `W_tombstone` keeps its record. Read it back and assert
    `wyrd_core::multipart::complete_answer` gives `AlreadyCompleted` for its recorded
    fingerprint (`crates/core/src/multipart.rs:5623-5640`).
  - A `Completed` session past the window that still owns `sidx:` residue has that residue
    walked first: each named position orphan-marked, and the entries deleted. Only then is its
    record deleted, with the count lowered by exactly one. Run the one-shot until it
    converges.

  **(E) The clock guard on `Completed` gates the judgment, not the teardown.** 0016 makes this
  normative (`0016:1891-1909`, X-row `:2277`).
  - A foreign-clocked `Completed` session far past `W_tombstone` keeps its `mpu:` record (byte
    for byte) and its admission slot (`mpuctl.count` unchanged), and is **held and named** on
    every one-shot: one output line carries `reaper-session-held`, the `foreign-clock` reason
    and `mpu:<id>` together. Its only exit is #1019's operator expiry.
  - **Its residue still drains.** Seed that session with **both** kinds of residue: owned
    `sidx:<id>:` entries and a session `retire:` obligation. Run the one-shot until it
    converges. Each named position is orphan-marked, the `sidx:` entries are deleted and the
    obligation is gone, while the record and the count stay as above. A reaper that skips the
    whole foreign session passes the first bullet and fails this one.

  **(L) The deployed loop expires tombstones.** Drive the deployed run loop in-process, as
  `crates/server/tests/custodian_gc.rs` does (`drive_deployed_loop` `:458-470`,
  `drive_deployed_loop_operator` `:491-517` and the fleet helpers they use, **copied** into the
  new file). A `Completed` session past `W_tombstone` with
  nothing owed is deleted, and the count drops by one. With the deployed input swapped back to
  `Retain`, this leg MUST go red. Round 3 found that swap passed every test.
- Repo + branch target: getwyrd/wyrd @ main
- Scope: 
  - the `W_tombstone` judgment, per session and on the reaper context's clock, replacing
    `Retain` as the deployed tombstone input;
  - the knob `W_tombstone`: **2 minutes**, decided at the round-1 sign-off, kept below `W_open`.
    Its doc says when the window starts and gives the throughput ceiling, corrected for the
    loop interval and the drain before the delete;
  - the publication stamp taken as decided above;
  - the store binding;
  - a foreign-clocked or ahead-stamped `Completed` session held and named;
  - the matching text in `05`, `06` and `08` of `docs/design/architecture/`.

  **Out of scope:**
  - the `Completing` arms, `G_orphan` and the calibration (#1098);
  - the operator expiry verb and the foreign-clock alarm (#1019);
  - #1016's deployed shapes, beyond the two narrow exceptions;
  - #670's S3 verb;
  - the `orphan:` mark guard (#1061/#1062) and X56, two drainers (#660);
  - ADRs, specs, and any edit to 0016.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — (no gate configured)
- C3 Change: none — patch.diff
- C4 Wyrd gate: cargo xtask ci (fmt/clippy/build/test/deny/conformance): pass — xtask ci: all checks passed
- C4 per-fix red->green: this patch's test red pre-fix, green post-fix: pass — run-verify.sh: PASS — red without the fix, green with it (6 test(s) ran red).
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.3% — 175 of 178 instrumentable changed lines executed (floor 80%); 178 of 642 changed lines were instru
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1099/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.68s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review #1099: expire completed multipart sessions after the publication-based retry window, release their admission slots, and drain foreign-clock residue without expiring its session.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Retry lifetime, exact admission accounting, foreign-clock retention and deployed-loop behavior have concrete durable-state criteria; the strict two-minute predicate is explicit (`brief.md:22`, `crates/custodian/src/retirement.rs:477`). |
| C2 Reproduction (red pre-fix) | PASS | With tracked changes stashed and the new test retained, the base compiled and produced five expected failures plus one passing retention control (`review-red.log:164`); the patch was restored. |
| C3 Change | NEEDS-HUMAN | Authorize the additional operator-expiry test changes on this newer base — their updated hold expectations and fresh timestamp are justified by the behavior, but exceed the explicit server-file boundary (`brief.md:154`, `crates/server/tests/multipart_operator_expire.rs:544`, `crates/server/tests/multipart_operator_expire.rs:981`). |
| C4 Verification (red→green) | PASS | The independently restored patch passes all six G/E/L tests; both stamp regressions, 43 reaper tests and three seeded race/crash tests also pass (`review-restored-green.log:15`, `review-focused-tests.log:98`, `review-focused-tests.log:182`, `review-focused-tests.log:433`). |
| C5 Causal adequacy | PASS | The stamp is sampled after durable segment verification with no intervening await before sending the flip; foreign-clock protection still permits residue drainage, and the mutation audit leaves no unresolved viable survivor (`crates/core/src/staged_publication.rs:505`, `crates/server/tests/multipart_reaper_tombstone.rs:659`, `review-mutants-operator-explicit.log:4`). |
| T1 Structure | PASS | The store that verifies segments also receives the publication commit, and the new phase helpers remain private to core; callers cannot publish against a second store through this API (`crates/core/src/staged_publication.rs:493`, `crates/core/src/staged_publication.rs:514`). |
| T2 Shape | PASS | Existing Retain/Elapsed inputs retain their meanings, the persisted record shape is unchanged, and the living architecture describes the changed publication and expiry contract (`crates/custodian/src/retirement.rs:465`, `docs/design/architecture/05-building-block-view.md:251`, `docs/design/architecture/06-runtime-view.md:91`). |
| T3 Runtime | PASS | Real CLI/redb runs and the deployed loop demonstrate record deletion, exact slot release and preserved retries; seeded checks cover the publication race and terminal-delete crashes (`crates/server/tests/multipart_reaper_tombstone.rs:446`, `crates/server/tests/multipart_reaper_tombstone.rs:855`, `crates/dst/tests/custodian.rs:9236`). |
| T4 Contribution | N/A | Publication artifacts are absent by design; their substantive contribution audit must re-run at publish (`gate-logs/T4-contribution.log:10`). Path-based prior art and the frozen review evidence were checked separately below. |
| T5 Judgment | PASS | No additional implementation defect was substantiated; the sole crate-local mutation survivor is caught by existing server tests, and the accepted flip-latency cost is documented explicitly (`review-mutants-serial.log:43`, `review-mutants-operator-explicit.log:4`, `crates/custodian/src/reaper.rs:225`). |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Confirm deployment fitness under the accepted two-minute policy — commit latency consumes retry time, and the documented 46-slot/default-interval capacity is about 18 completions per minute before upload duration and excess drainage (`crates/custodian/src/reaper.rs:225`, `crates/custodian/src/reaper.rs:240`). |

The scope exception concerns the already-landed #1019 tests, not an observed correctness failure. The patch changes their one-shot expectations to require named foreign holds, preserves the record/count assertions, and stamps the local-clock control inside its retry window. Approval should explicitly cover `crates/server/tests/multipart_operator_expire.rs`; the brief currently excludes it. The changes to existing Complete callers are mechanical adaptations to the required clock-taking API.

Independent evidence supports the runtime verdict:

- **Red→green:** `cargo test --offline -p wyrd-server --test multipart_reaper_tombstone`, run with the tracked patch stashed and then restored, exits 101 then 0. Five tests fail on the base; all six pass after restoration. The foreign-residue test's base failure is its missing held diagnostic, not a claim that base teardown is broken (`review-red.log:7`, `review-restored-green.log:7`).
- **Clock and crash behavior:** `cargo test --offline -p wyrd-core --test multipart_complete stamp_`, `cargo test --offline -p wyrd-custodian --lib reaper::tests`, and `RUSTFLAGS="--cfg madsim" cargo test --offline -p wyrd-dst --test custodian reaper_tombstone` pass 2, 43 and 3 tests respectively. The new clock guards enforce specified foreign/ahead-stamp conditions; the capability-probe/load-time symptom-guard trigger does not apply.
- **Validators and declared dependencies:** `typos`, `cargo fmt --all -- --check`, docs lint, the actual docs renderer, `cargo xtask statics`, `cargo xtask blackbox-guard`, and `git diff --check` all succeed. The renderer produced 100 pages and passed its link audit (`review-scanners.log:1`). Both external dependencies named in `brief.md:158` were exercised.
- **Mutations:** the serial `cargo mutants --in-diff ../patch.diff` audit tested 40 candidates: 23 caught, 16 unviable, one missed by its crate's tests (`review-mutants-serial.log:43`). Selecting the server package explicitly kills that remaining guard mutation with three failing operator-expiry regressions (`review-mutants-operator-explicit.log:4`; the corresponding raw log is under `pdca-reviewer-1099-mutants-operator-explicit/mutants.out/log/`). Unviable mutations are not counted as test kills. The earlier parallel experiment shared a Cargo target directory and is excluded from the verdict. The frozen C5 row remains marked pending; this is supplemental reviewer evidence.

The frozen logs support the checks not repeated end-to-end through the instance-root wrappers: full CI reports all checks passed (`gate-logs/C4-ci.log:5318`); its stamp and DST rows ran; diff coverage is 175/178 instrumentable changed lines, 98.3%, with 464 lines unscored (`gate-logs/C4-diff-cov.log:2516`); both TiKV feature compilations finished (`gate-logs/host-tikv.log:111`, `gate-logs/host-tikv.log:210`); and all three batched review passes reported no findings (`gate-logs/T4-batch-review.log:10`). The verify log agrees with the independent red→green (`gate-logs/C4-verify.log:174`). The deferred contribution audit is N/A here and remains mandatory at publish.

Prior art was checked by every affected path against the bundle's base history and by intersecting closed/unmerged PR file lists with those paths (`review-prior-art-summary.log:1`). The overlapping rejected work was [PR #647](https://github.com/getwyrd/wyrd/pull/647), closed because the original segmented-map change needed splitting, and [PR #336](https://github.com/getwyrd/wyrd/pull/336), withdrawn as a duplicate of ADR-0035. Neither supplies a competing tombstone-expiry fix or an applicable unresolved rejection. The present patch uses the landed split committer and passes the ADR-0035 scanner.

All source citations above refer to the supplied `$PDCA_TARGET`; evidence-log and brief citations refer to the review bundle. All 22 patched file hashes match `patch.diff`, and reverse-application checking succeeds after restoration (`review-source-integrity.log:1`). The supplied implementation remains exactly as provided. Scratch artifacts remain inside the harness-owned review directory.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — #1099 (`W_tombstone` expiry and the publication stamp)

Bottom line: I tried to break the fix and the red→green evidence and could not. I found one scope item for the human and a few low-severity notes. None of them is a concrete failing case in the shipped paths. I did not rebuild; every judgment below comes from reading the target source (base + patch) and the frozen gate logs.

## The evidence

- Attempted to refute red→green; could not. In `gate-logs/C4-verify.log`, five legs fail on the base for the right reason. G-past (`crates/server/tests/multipart_reaper_tombstone.rs:419`), G-residue (`:507`) and L (`:841`) fail because the record is still there. E-held (`:574`) and E-residue (`:613`) fail because no line carries `reaper-session-held` (the base emits only `reaper-foreign-clock`). The tests reach production code, not a copy: G and E run the real `wyrd custodian --reap-abandoned-uploads` binary as a subprocess, and L runs the real `CustodianService::run_reconstruction_until`. L reads its tombstone input through `crates/server/src/custodian.rs:809` (`policy.tombstone()`), so changing that line or `ReaperPolicy::default()` (`crates/custodian/src/reaper.rs:364`) back to `Retain` turns L red. I could not find a way for these tests to pass for the wrong reason.
- One claim in `check-gates.json` is loose. The C4-verify row says "(6 test(s) ran red)", but the red run ended "1 passed; 5 failed". The leg that passes on the base is `g_a_local_tombstone_inside_its_window_keeps_its_record_and_answers_the_retry` (`multipart_reaper_tombstone.rs:467`). That leg is a keep-guard, green on the base by design, so the verdict stands. The gate's summary line just shouldn't be read as "all six went red". This is about how the harness reports, not about the patch.
- The core stamp regressions hold up when read together. The delayed-flip test (`crates/core/tests/multipart_complete.rs:7259`) uses a flat publication, and its `ManualClock` only moves on commits. On its own it would accept a stamp read anywhere between the fence landing and the flip's send. The segmented test (`:7202`) is what rules out a stamp read before the segment phase, and the DST race row checks the exact last tick (`flip_sent + W`). Together they catch every misplacement I tried. I am not raising this.

## The fix

- Attempted to refute the publication stamp; could not.
  - Rounds can now carry different stamps. That does not break unknown-outcome recovery, because each `unknown_flips` entry holds its own round's exact `completed` bytes and recovery matches on those (`crates/core/src/multipart/complete.rs:1652`, `:1676`, `:1715`).
  - `WIDEST_STAMP = u64::MAX` (`crates/core/src/staged_publication.rs:460`) is never refused. `overwrite_modified` gives `published.max(prior.saturating_add(1))` (`crates/core/src/metadata/ops.rs:419`), and no stamp a clock can return encodes wider.
  - `clock()` is read at `staged_publication.rs:510`, after `segment_phase` reads the segments back and with no await before `store.commit`. Publication still goes through one `pub(crate)` call over one store, so no public API can verify segments in one store and flip in another.
- Attempted to refute the tombstone judgment; could not.
  - `Tombstone::judge` (`crates/custodian/src/retirement.rs:456-482`) checks the clock guard before it reads the stamp. The window is strict, the ahead check uses the shared `DELTA_CLOCK_MILLIS`, and `Retain`/`Elapsed` keep their old meaning (`Elapsed` still ignores foreignness, as on the base).
  - A step with no reaper (`crates/custodian/src/reconciliation.rs:191`, `clock_source: None`) judges every session foreign and keeps it. That fails safe.
  - The reaper's hold (`reaper.rs:985-1006`) and the terminal delete's authorization check (`crates/custodian/src/retirement/sessions.rs:1013-1018`) agree on foreign-and-authorized sessions. So a session is never left in a state where it is neither held nor deleted.
  - The terminal delete still requires the session's exact bytes before it commits, so a racing identical retry cannot see a half-deleted tombstone.
- Low, not production-reachable: the tombstone input lives in two places. The reaper's hold reads `ReaperContext.policy.tombstone` (`reaper.rs:986-989`). The fleet-path terminal delete reads `ReconstructionContext::tombstone` (`retirement.rs:639`). Production sets both from one `ReaperPolicy` (`crates/server/src/custodian.rs:727`, `:809`; the one-shot via `reconciliation.rs:208`), so they agree there. A library or test caller that sets the context to `Elapsed` while keeping the default policy would see a foreign tombstone named "held … only an operator expiry ends it", then deleted in the same pass. The reaper doc's claim of "the one comparison" holds only while the two inputs match. I'm not tagging this, because the brief forbids touching the ~60 existing literals that would be needed to remove the second source.
- Low, API shape for #670: `complete_upload` takes `fenced_at_millis` and `clock_source` inside the request, but the publication clock as a bare closure (`complete.rs:1527-1533`). Nothing ties that closure to `clock_source`. This is the same weakness the old `completed_at_millis: u64` field had, so it is not a regression. Still, #670 must hand in the same wall-clock source it stamps the fence with, or the tombstone lifecycle mixes clocks (the #557 class).

## Scope and the reviewer's verdict

- NEEDS-HUMAN [human] — The patch edits a server test file outside the brief's server allow-list. The brief says "Nothing else in `crates/server/*`. If more is needed, raise a §6 item", and the only grants are `custodian_gc.rs` and `src/custodian.rs`. Yet `crates/server/tests/multipart_operator_expire.rs` changes #1019's accepted tests. D1 and D2 now expect the one-shot to fail (`:544`, `:587`, `!status.success()`) where they used to expect success. D10 now stamps its session with the wall clock (`:975`). The behaviour change is the intended result of leg E: a foreign `Completed` tombstone is now held, so every `--reap-abandoned-uploads` exits 1 until someone runs `wyrd mpu expire`. Operators of the already-landed expire verb will see it. I can't see whether Do raised this as a §6 item. A human should confirm both the exit-code change and the edit to #1019's tests. One related staleness: the brief says #1019 depends on this child, but #1019's expire verb and tests are already on the base.
- Docs nit, not tagged: `docs/design/architecture/06-runtime-view.md:94` still says the one-shot "exits non-zero when anything was held … so an open upload under another clock keeps it failing". A completed upload under another clock now keeps it failing too. The sentence is incomplete rather than wrong, because the same paragraph now says completed foreign uploads are held. The CLI help (`crates/server/src/cli.rs:252`, "exits non-zero when a session is held") is still accurate.
- The T4 review reported "0 blocking" across three clean passes. Apart from the scope item above, I found nothing that says it rationalized.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No introduced correctness bugs found. One low-priority simplification/efficiency finding:

- NEEDS-HUMAN [impl] — `crates/core/src/multipart/complete.rs:1652`: After a stamped flip returns, `sent_flip` rebuilds the entire `FlipPlan::flip`, although callers only use its `completed` and `publication` fields. This also clones a superseded flat chunk map and serializes every retirement obligation into a discarded `WriteBatch` (`crates/core/src/multipart/complete.rs:1900`). Preserve the completion bytes and response from the stamped construction, or extract their construction from the write contribution, to avoid this extra allocation and serialization on successful, conflicting, and unknown-outcome rounds. Keep the existing preflight checks.

Validation: inspected the target source and frozen CI, red/green, and diff-coverage evidence; no tests rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: metadata/namespace, commit integrity, multipart admission accounting, and fragment retention; boundaries: core publication → zonal metadata (L4), fenced custodian → metadata/GC, and operator expiry.

No security findings. This diff changes security-relevant publication and expiry paths without an identified weakening of the target threat model.

- Publication retains same-store segment verification, fence checks, size limits, and one atomic flip; the timestamp is read after segment verification (`crates/core/src/staged_publication.rs:493`, `crates/core/src/staged_publication.rs:655`). These preserve §14.5 **Torn write / half-commit observable** and **Write-path DoS / resource exhaustion** mitigations.
- Tombstone expiry checks clock identity before comparing timestamps and retains foreign or excessively future-stamped sessions (`crates/custodian/src/retirement.rs:456`). Deletion still follows the owned-index walk, waits for retirement obligations, and atomically releases the admission slot under exact-record preconditions (`crates/custodian/src/retirement/sessions.rs:371`, `crates/custodian/src/retirement/sessions.rs:938`). No weakening found against §14.5 **Clock skew**, **Premature GC**, or **Split-brain custodian**.
- Abuse-case assertions cover clock identity/skew, retention during publication/reaping, and atomic terminal deletion across crashes (`crates/custodian/src/reaper/tests.rs:2466`, `crates/dst/tests/custodian.rs:8995`, `crates/dst/tests/custodian.rs:9236`). Foreign-session residue must drain while its record remains (`crates/server/tests/multipart_reaper_tombstone.rs:613`). These support §14.6–§14.7; no missing abuse-case test identified for the changed defences.

No new dependency, unsafe code, authentication/transport change, or secret-bearing output was introduced. No threat-model wording update is required by these changes.

Reading-only review. Frozen `gate-logs/C4-ci.log` reports the cited regressions and existing GC/fencing checks passing; `gate-logs/C4-verify.log` records six tests green with the fix and five failing without it. No build or test was run during this review.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] C3 Change — Authorize the additional operator-expiry test changes on this newer base — their updated hold expectations and fresh timestamp are justified by the behavior, but exceed the explicit server-file boundary (`brief.md:154`, `crates/server/tests/multipart_operator_expire.rs:544`, `crates/server/tests/multipart_operator_expire.rs:981`).
- [ ] Validation — fitness-to-purpose — Confirm deployment fitness under the accepted two-minute policy — commit latency consumes retry time, and the documented 46-slot/default-interval capacity is about 18 completions per minute before upload duration and excess drainage (`crates/custodian/src/reaper.rs:225`, `crates/custodian/src/reaper.rs:240`).
- [ ] The patch edits a server test file outside the brief's server allow-list. The brief says "Nothing else in `crates/server/*`. If more is needed, raise a §6 item", and the only grants are `custodian_gc.rs` and `src/custodian.rs`. Yet `crates/server/tests/multipart_operator_expire.rs` changes #1019's accepted tests. D1 and D2 now expect the one-shot to fail (`:544`, `:587`, `!status.success()`) where they used to expect success. D10 now stamps its session with the wall clock (`:975`). The behaviour change is the intended result of leg E: a foreign `Completed` tombstone is now held, so every `--reap-abandoned-uploads` exits 1 until someone runs `wyrd mpu expire`. Operators of the already-landed expire verb will see it. I can't see whether Do raised this as a §6 item. A human should confirm both the exit-code change and the edit to #1019's tests. One related staleness: the brief says #1019 depends on this child, but #1019's expire verb and tests are already on the base.
- [ ] `crates/core/src/multipart/complete.rs:1652`: After a stamped flip returns, `sent_flip` rebuilds the entire `FlipPlan::flip`, although callers only use its `completed` and `publication` fields. This also clones a superseded flat chunk map and serializes every retirement obligation into a discarded `WriteBatch` (`crates/core/src/multipart/complete.rs:1900`). Preserve the completion bytes and response from the stamped construction, or extract their construction from the write contribution, to avoid this extra allocation and serialization on successful, conflicting, and unknown-outcome rounds. Keep the existing preflight checks.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **The accepted commit-latency cost rests on an unsupported bound.** `brief.md:120-125` says the flip's latency consumes the retry window but is bounded to 5 seconds by the transaction envelope. The target's `crates/traits/src/lib.rs:1326-1345` describes inherited backend limits and termination, not a universal five-second call deadline. TiKV's default operation deadline is **50 seconds** and is configurable (`crates/metadata-tikv/src/lib.rs:168-181`); its commit awaits that deadline (`:1359-1365`). redb explicitly adds no timeout (`crates/metadata-redb/src/lib.rs:23-34`). Sampling immediately before send therefore does not establish the stated maximum loss from the 120-second window. Revise the accepted cost and delayed-success criterion (`brief.md:131-132`) to cover the actual send-to-publication delay, or declare the enforced latency guarantee this reasoning requires. The delayed-flip test should assert the agreed retry behavior, not only where the stamp was sampled.
- [ ] **E can pass while the clock guard strands teardown work.** `brief.md:45-48` requires retaining and naming a foreign-clocked tombstone; G's residue case (`:40-43`) does not require foreign-clock residue. An implementation that logs and skips the entire foreign session satisfies those observations. Yet the cited plan of record explicitly requires foreign `Completed` sessions to continue draining both `sidx:` and `retire:` (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:2277`, also `:2200-2215`). Add a foreign-clocked tombstone with both kinds of residue to the acceptance criteria: marks and drains must progress while its session record and admission slot remain. Require a whole-session-skip negation to fail that evidence.
- [ ] **The server scope excludes a required wiring change.** On the brief's own assumed base, `brief.md:17-18` identifies the deployed `Tombstone::Retain` input in `crates/server/src/custodian.rs`; `:54-55`, `:154` and `:167-168` require replacing that input and proving the deployed behavior changes. But `:102-105` permits changing **ONLY the stale comment** in that file and excludes everything else. This is a substantive scope contradiction even after the prerequisites land. Explicitly authorize the necessary deployed input/context wiring alongside the comment, with a narrow boundary that preserves the unrelated fleet behavior.
- [ ] **The declared target resolves, but the assumed implementation base does not match it.** `getwyrd/wyrd` and `origin/main` resolve to the inspected target, which has neither `crates/custodian/src/reaper.rs` nor `retirement.rs` / `retirement/sessions.rs`; its module declarations confirm their absence (`crates/custodian/src/lib.rs:23-31`). The cited deployed tombstone input is instead a GC comment here (`crates/server/src/custodian.rs:628`), and the prescribed `crates/server/tests/multipart_reaper.rs` helper source is absent. `dependency-state.json:2-5` confirms #1015 exists and is COMPLETE, but does not establish that its code was folded into this target; the brief itself says its PR is open (`brief.md:75`). Thus the claimed base/repro (`:56-63`, `:184-189`) cannot demonstrate the stated retained-tombstone defect here. Specify the required integrated base and enforce the fold/order precondition, including #1098 and the other predecessors asserted at `:78-81`, before treating G/E/L as meaningful red evidence. Do must not silently acquire the missing prerequisite implementations as extra scope.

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
- Iteration delta (if iterating): Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/multipart/complete.rs:1652`: After a stamped flip returns, `sent_flip` rebuilds the entire `FlipPlan::flip`, although callers only use its `completed` and `publication` fields. This also clones a superseded flat chunk map and serializes every retirement obligation into a discarded `WriteBatch` (`crates/core/src/multipart/complete.rs:1900`). Preserve the completion bytes and response from the stamped construction, or extract their construction from the write contribution, to avoid this extra allocation and serialization on successful, conflicting, and unknown-outcome rounds. Keep the existing preflight checks.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-07

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 4 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
