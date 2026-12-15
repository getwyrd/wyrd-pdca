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
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): fail — 97 mutants tested in 8m: 1 missed, 88 caught, 8 unviable

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): fail — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.37s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

Review of #1098: give abandoned `Completing` uploads bounded exits and centralize orphan grace; the behavior reproduces red→green, but the crash-test oracle needs repair and calibration still requires human judgment.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | The criteria distinguish stale, over-age, fresh, foreign-clock and mismatched-profile sessions, and define observable durable outcomes and bounded convergence; `brief.md:62`, `brief.md:90`, `brief.md:124`. |
| C2 Reproduction (red pre-fix) | PASS | The added CLI test compiles against the stashed pre-fix production tree and fails behaviorally: seven failures and one pass, independently reproduced; `review-red.log:405`, `target/crates/server/tests/multipart_reaper_completing.rs:607`. |
| C3 Change | PASS | The transition and grace changes fit the accepted scope and address the absorbing state directly; the deployed grace retains its lease and late-write bounds; `target/crates/custodian/src/reaper.rs:1136`, `target/crates/server/src/custodian.rs:123`. |
| C4 Verification (red→green) | PASS | Restoring the patch makes all eight CLI tests pass; independent unit, GC, DST, scanner and TiKV compilation checks also pass, with full CI and coverage supported by frozen logs; `review-green.log:17`, `review-checks.log:133`, `review-dst.log:252`, `review-host-tikv.log:361`. |
| C5 Causal adequacy | NEEDS-HUMAN [impl] | Require both seeded part records to survive rollback independently — the crash oracle accepts a missing part when its summary remains, so its green result cannot establish preservation; `target/crates/dst/tests/custodian.rs:11667`, `target/crates/dst/tests/custodian.rs:11715`. |
| T1 Structure | PASS | Core owns the legal transition and custodian commits it through the existing atomic fence seam; backend production dependencies remain separate from calibration-only dev-dependencies; `target/crates/core/src/multipart/session.rs:576`, `target/crates/custodian/src/reaper.rs:1433`, `target/crates/metadata-fdb/Cargo.toml:44`. |
| T2 Shape | PASS | The rollback preserves the charged attempt and limits retirement to its original segment epoch; canonical record and boundary assertions pass, and the living architecture describes the new behavior; `target/crates/core/src/multipart/session.rs:579`, `target/crates/custodian/src/reaper/tests.rs:862`, `target/docs/design/architecture/08-crosscutting-concepts.md:113`. |
| T3 Runtime | NEEDS-HUMAN | Confirm the retained raw calibration measurements and choose the supported network envelope or #655 revaluation — live replicated backends were not exercised in this review, frozen logs contain no timings, and source-reported TiKV at 2 ms and FDB at 10 ms exceed 2.5 seconds; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`. |
| T4 Contribution | FAIL | The frozen batch review remains unresolved: its three entries represent two distinct concerns, independently grounded below; path-based prior-art checks completed, while contribution-artifact auditing is separately N/A until publish; `gate-logs/T4-batch-review.log:13`, `review-prior-art.log:3`, `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | NEEDS-HUMAN | Decide whether to limit the calibration claim to the prescribed workloads or authorize a read-heavy acceptance case — both fixtures exercise only 250 sequential FDB reads for 500 charged operations, leaving other permitted mixes unestablished; `target/crates/metadata-conformance/src/lib.rs:1644`, `target/crates/metadata-fdb/src/lib.rs:1485`, `brief.md:290`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the 15-minute rollback, 30-day residency exit and 60-second orphan grace for the intended deployment after resolving the preservation and calibration concerns — passing automated checks cannot make that operational decision; `target/crates/custodian/src/reaper.rs:262`, `target/crates/custodian/src/reaper.rs:314`, `target/crates/custodian/src/gc.rs:334`. |

The implementation concern is a false-positive preservation oracle, not demonstrated production data loss. At `target/crates/dst/tests/custodian.rs:11667`, `parts` is true if either the `part:` range or the `psum:` range is nonempty. The rollback branch then checks only `parts && !marked` at line 11716. A missing part with its summary intact passes, as does a missing summary with its part intact; corruption of retained bytes also escapes this presence check. I independently evaluated those counter-states (`review-oracle-analysis.log:1`). This is predicate evidence, not a claim that I injected data loss into the DST run. Compare each original key and value separately before fencing and after rollback/restart, and demonstrate that either missing or altered record fails the oracle. The two crash-oracle entries in the frozen batch log are the same finding and need one repair.

The calibration concern requires a scope decision because the implementation follows the brief's specified shapes. Both batches contain 250 guards and 250 puts. FoundationDB awaits each guard read, then buffers the puts locally (`target/crates/metadata-fdb/src/lib.rs:1489`, `target/crates/metadata-fdb/src/lib.rs:1532`). A batch with 499 distinct guards and one put still costs 500 operations but has nearly twice as many sequential reads. Thus the reported timings do not establish the per-operation bound for every allowed mix (`review-oracle-analysis.log:8`). This does not invalidate the measured result for the two prescribed workloads. Keep that distinction explicit; adding a broader acceptance workload should be an agreed Plan change rather than silently changing the criterion.

The deployment measurements remain unconfirmed reviewer evidence. Docker is available, the FDB cluster variable is set, and TiKV endpoints are unset (`review-calibration-environment.log:8`); tool availability alone does not reproduce the documented replicated, delayed-network topology. Check deliberately compiles the calibration while measurement is off-Check (`brief.md:319`). The human should inspect the first-attempt raw output required by `brief.md:311` and settle the over-bound result under `brief.md:315`. The repository entry points are `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance`; their default single-node runs alone cannot establish the replicated network envelope. No budget constant should be silently retuned in this patch.

Independent verification used the disposable `$PDCA_TARGET`, with all generated files inside this review sandbox. I stashed tracked production changes while retaining the added test, ran `cargo test --locked --offline -p wyrd-server --test multipart_reaper_completing`, restored the stash, and ran it again. The pre-fix result is seven failures out of eight, not eight failures; the post-fix result is eight passes. The tracked diff and added test were then checked byte-for-byte against `patch.diff`, and the stash is empty. The target compiled on both legs; no stale-target caveat applies.

Additional independent checks passed: 50 reaper unit tests, the core rollback constructor test, the orphan-grace boundary test, 17 deployed-GC tests, seven calibration-helper tests, and five `reaper_completing` DST tests with `RUSTFLAGS='--cfg madsim'`, `MADSIM_TEST_SEED=1098`, `MADSIM_TEST_NUM=3`. Formatting, typos, documentation lint/render, repository hygiene guards and the statics scanner passed. Both commands in the TiKV compilation row passed. Evidence is retained in `review-checks.log:1`, `review-checks.log:215`, `review-checks.log:405`, `review-checks.log:434`, `review-checks.log:460`, `review-dst.log:245`, and `review-host-tikv.log:196`. The hygiene guards ran through `ci-dry-run`; that command's printed cargo steps are not counted as executed tests. Full workspace CI, coverage instrumentation, the mutation campaign and the three-reviewer wrapper were adjudicated from their frozen logs rather than claimed as independently re-run.

| Frozen gate | Verdict | Basis |
|-------------|---------|-------|
| C4-ci | PASS | The captured output runs the build/test/scanner sequence and ends with all checks passed; this supports the gate's result, not live calibration; `gate-logs/C4-ci.log:5775`. |
| C4-verify | PASS | Eight green tests and seven behavioral failures pre-fix agree with the independent rerun; `gate-logs/C4-verify.log:14`, `gate-logs/C4-verify.log:18`. |
| C4-diff-cov | PASS | The log reports 423/431 instrumentable changed lines covered (98.1%), with 1,124 changed lines unscored; this is execution coverage, not proof of oracle adequacy; `gate-logs/C4-diff-cov.log:2427`. |
| C5-mutants | FAIL | The campaign reports 88 caught, eight unviable and one missed: deletion-count addition changed to subtraction; both current calibration batches have zero deletes, so this is uncovered accounting behavior, not evidence that current batch charges are wrong; `gate-logs/C5-mutants.log:61`, `target/crates/metadata-conformance/src/lib.rs:1616`. |
| T4-batch-review | FAIL | Three unresolved entries collapse to the two grounded concerns discussed above; `gate-logs/T4-batch-review.log:13`. |
| T4-contribution | N/A | The artifacts are absent by design; the substantive contribution audit is rerun at publish, so no human clearance is owed for this deferral; `gate-logs/T4-contribution.log:10`. |
| host-tikv | PASS | Frozen feature compilation succeeds and both commands independently succeed here; `gate-logs/host-tikv.log:213`, `review-host-tikv.log:361`. |

The prior-art investigation is complete for this review. Read-only GitHub queries checked recent merged history and closed-PR path mentions for all 21 affected paths, then compared the actual changed-file lists of all 26 closed, unmerged PRs against those paths. The only substantive overlapping rejected candidates were [#647, segmented maps](https://github.com/getwyrd/wyrd/pull/647) and [#336, DST global state](https://github.com/getwyrd/wyrd/pull/336); neither implements these exits or calibration. The reaper history contains the Open reaper, Completed expiry and GC cleanup prerequisite, and the new integration-test path has no prior commit. Queries and results are retained in `review-prior-art.log:3`, `review-prior-art.json`, and `review-closed-pr-files.json`. No prior-art human decision remains from the earlier carry-forward caveat.

The standing rubric was applied from `target/AGENTS.md`. The new production judgment uses one supplied clock reading, shared transition constructors and the existing fence builder; no capability probe or load-time symptom guard was added. The preservation finding is the rubric's test-fidelity class. Previously addressed grace-wiring and documentation findings are not re-raised. No `INTEGRATION.md` is present in the supplied target or bundle, so no additional enumerated human-only items could be applied. This report is advisory; it does not change the harness's gate results or accept the patch.

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart reaper `Completing` exits, `G_orphan` owner)

**Verdict: the production fix held up. I could not refute it.** The three findings below are about how strong the tests and one doc claim are, not about reaper behaviour. Two of them confirm the open T4 batch-review findings with concrete cases. Everything I tried and could not break is listed at the end.

## Findings

- NEEDS-HUMAN [impl] — **The DST crash oracle merges two records into one boolean** (`crates/dst/tests/custodian.rs:11667-11668`): `parts` is true if *either* `part:` or `psum:` is non-empty. A concrete state that passes even though the property fails: a restart ends with `part:<id>:1` deleted and `psum:<id>:1` still present. The Rollback arm's check `parts && !marked` (`:11715-11718`) passes. The final Rollback assertions (`:11836-11843`) check only the session bytes and the count, never the part record. In the Ceiling arm the same state, with the chunk left unmarked, passes `parts || marked` (`:11728-11731`). This confirms T4's blocking finding (`gate-logs/T4-batch-review.log`). The non-crash path is still guarded: the integration leg checks every kept key (`crates/server/tests/multipart_reaper_completing.rs:638-644`). The gap is in the crash campaign only, which is where the brief asks for "assert the state at that point". Fix: judge the two records separately. For Rollback, both must be present and byte-identical to the seed. For Ceiling, both present or both absent, and absent ⇒ marked.

- NEEDS-HUMAN [impl] — **The FoundationDB latency envelope is stated more broadly than the calibration measured.** `crates/core/src/multipart/knobs.rs:258-259` says 5 ms "holds while the client's round trip … stays under about 8 ms on FoundationDB". But `knobs.rs:228` says FDB pays only for each *precondition read*, and the operation-full batch (`crates/metadata-conformance/src/lib.rs:1643-1650`) has 250 reads in its 500 operations. The table's 8 ms row is 2.40 s for 250 reads, about 9.6 ms per read. So a 500-operation batch that is all reads would take about 4.8 s, past the 2.5 s bound. I found no shipped batch with more reads than writes: the reaper's only extra preconditions are slot pins (`crates/custodian/src/reaper.rs:1364`), capped at `MAX_INFLIGHT_PARTS = 16` (`knobs.rs:175`). So the bound probably holds for real batches, and the wording is what's wrong. Fix: limit the claim at `:258-259` to batches whose precondition reads are at most half their operations. Adding a read-heavy batch to the calibration would change the shapes the brief prescribes, so that part is the human's call, not build work. This is the substance of T4's second finding (`lib.rs:1644`).

- NEEDS-HUMAN [impl] — **The idempotence leg never asserts its own starting condition** (`crates/server/tests/multipart_reaper_completing.rs:937-940`). The brief says "over a partly drained obligation". I added a probe in a scratch copy. After the fencing one-shot, one `retire:bytes:` obligation still stands (`retire:records:` 0, `seg:` 0), so the leg does start partly drained today. But nothing asserts `!owes_nothing(&store, &id)` there. If the drain ever finished both obligations inside the fencing one-shot, the leg would still pass while no longer testing that case. Fix: add one assert after `:937`. Low priority.

- **A wording problem in `check-gates.json`'s C4-verify row (not a defect in the fix).** It says "8 test(s) ran red". `gate-logs/C4-verify.log` shows 7 failed and 1 passed on the red run. The leg that passed is H (`profile_mismatch_rolls_back_and_fences_no_completing_session`), which the brief expected to pass vacuously on the base. I ran H's negation myself: I skipped the reaper's first profile check (`reaper.rs:635-636`), and H fails at `multipart_reaper_completing.rs:873`. So H does catch the defect it targets, and only the gate's summary overstates.

## Attempted refutations that failed

- **Red→green evidence.** On the base, 7 of 8 legs fail, and each failure is the real missing behaviour: a `Completing` session left untouched, or no held line. The test drives the built `wyrd` binary as a subprocess over raw seeded records, so it exercises the production path, not a copy of it.
- **Residency first, both clock guards, last epoch, lost/taken/unknown fences.** The tick tests cover each boundary exactly, including over-age with the fence stamped ahead and `created_at` ahead (`crates/custodian/src/reaper/tests.rs:845`, `:940`, `:1098-1139`, `:1144`). Earlier rounds' findings in this area are closed.
- **Mutant:** I dropped `rolled_back` from `Pass::fenced()` (`reaper.rs:592`). `each_completing_exit_is_one_batch_installing_its_obligations` caught it.
- **Races with a live completer.** The rollback and the over-age fence both require the exact `mpu:` bytes they read. A segment batch, release or flip that lands first makes the fence lose as `Moved`. The obligation keys use the attempt's epoch `E`, and the next attempt writes at `E+2`, so a retried Complete cannot collide with a pending drain. The DST race row covers both orders on the shared multi-part race store.
- **`G_orphan` leg as a tautology.** The value is pinned to the literal `60_000` (`crates/custodian/tests/gc.rs:1849`). I probed whether the cleanup re-certifies during the teardown, which would make GC's gate open on the same tick as the mark's grace. It does not: `certified_at` stays at 8640000000, and the fence is at that plus 60 000. So the hold one tick early comes from the mark's own grace, not the gate.
- **A held foreign `Completing` session blocking other work.** `crates/custodian/src/reconciliation.rs:297-334`: a held session makes the step `Blocked` but still runs the retirement leg and the orphan-identity cleanup, the same as a held foreign `Open` session today. GC's gate is not pinned shut.
- **Dependency direction.** `wyrd-core` is added to the FDB and TiKV backends only as a dev-dependency, as the brief prescribes.

<!-- pdca:leaf-complete -->

### Advisory — code-review

- NEEDS-HUMAN [impl] — **The crash/restart test can accept a lost part.** At `crates/dst/tests/custodian.rs:11667`, `parts` is true when either the `part:` range or the `psum:` range is nonempty. The rollback assertion at `crates/dst/tests/custodian.rs:11716` therefore passes if the actual part record disappears but its summary remains; the final restart assertions never check the part independently. Compare both seeded records with their original bytes before fencing and throughout rollback recovery. This confirms the duplicate crash-oracle findings in the frozen batch-review log.

- NEEDS-HUMAN [impl] — **The new latency claim exceeds what the calibration measures.** `crates/core/src/multipart/knobs.rs:258` says the 5 ms operation bound holds up to about an 8 ms FoundationDB round trip. Both calibration shapes contain only 250 guards and 250 puts (`crates/metadata-conformance/src/lib.rs:1644`, `crates/metadata-conformance/src/lib.rs:1659`); FoundationDB awaits each guard read but buffers puts locally (`crates/metadata-fdb/src/lib.rs:1489`, `crates/metadata-fdb/src/lib.rs:1534`). Consequently, passing these shapes does not establish that bound for batches containing more guards: at 7 ms per read, 250 reads take 1.75 s, while 499 guards plus one put still charge 500 operations but require roughly 3.49 s of reads, exceeding 2.5 s. Qualify the new claim to the measured shapes; establishing a general bound would require a guard-heavy measurement. This confirms the frozen batch-review concern without requesting changes to #655's constants or reopening the deferred deployment decision.

- **Optional reuse:** `crates/custodian/src/reaper.rs:1562` duplicates the existing `lost_any` classifier at `crates/core/src/multipart/abort.rs:559`. Exposing that helper with the same `MetadataStore + ?Sized` seam as `lost` would let both callers share the obligation-ordering and conflict-classification rules.

No introduced production transition bug was confirmed. Review used the target source and frozen gate evidence; no builds or live backend measurements were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets: multipart metadata/namespace and commit integrity, fencing state, stored fragments, and audit telemetry; boundaries: custodian ↔ zonal metadata/coordination and custodian → D-server reclamation (§14.1–§14.2).

- NEEDS-HUMAN [impl] — **The rollback crash test can accept lost part metadata.** `crates/dst/tests/custodian.rs:11667` defines `parts` as either the `part:` range or the `psum:` range being nonempty; `crates/dst/tests/custodian.rs:11715` uses that boolean to assert preservation after rollback. A missing `part:` record with its summary intact therefore passes, despite losing the upload's chunk references. This leaves the new crash/restart coverage unable to reject that torn state under §14.5 “Torn write / half-commit observable” and §14.6–§14.7's fault-injection atomicity requirement (ADR-0015). Assert both seeded records independently, byte-for-byte, before fencing and after every rollback cut/restart; either record missing or changed must fail. This confirms the same gap in the frozen T4 batch-review evidence, not an observed production data-loss defect.

No production defence weakening identified: the transitions retain atomic session/obligation fencing, clock/profile holds, and epoch-scoped retirement. GC keeps its 60-second grace and strict late-write bounds. Dependency additions are workspace-only dev-dependencies. Review used source and frozen gate evidence; no builds or tests were run.

<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] C5 Causal adequacy — Require both seeded part records to survive rollback independently — the crash oracle accepts a missing part when its summary remains, so its green result cannot establish preservation; `target/crates/dst/tests/custodian.rs:11667`, `target/crates/dst/tests/custodian.rs:11715`.
- [x] T3 Runtime — Confirm the retained raw calibration measurements and choose the supported network envelope or #655 revaluation — live replicated backends were not exercised in this review, frozen logs contain no timings, and source-reported TiKV at 2 ms and FDB at 10 ms exceed 2.5 seconds; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`.
- [x] T5 Judgment — Decide whether to limit the calibration claim to the prescribed workloads or authorize a read-heavy acceptance case — both fixtures exercise only 250 sequential FDB reads for 500 charged operations, leaving other permitted mixes unestablished; `target/crates/metadata-conformance/src/lib.rs:1644`, `target/crates/metadata-fdb/src/lib.rs:1485`, `brief.md:290`.
- [x] Validation — fitness-to-purpose — Accept the 15-minute rollback, 30-day residency exit and 60-second orphan grace for the intended deployment after resolving the preservation and calibration concerns — passing automated checks cannot make that operational decision; `target/crates/custodian/src/reaper.rs:262`, `target/crates/custodian/src/reaper.rs:314`, `target/crates/custodian/src/gc.rs:334`.
- [x] **The DST crash oracle merges two records into one boolean** (`crates/dst/tests/custodian.rs:11667-11668`): `parts` is true if *either* `part:` or `psum:` is non-empty. A concrete state that passes even though the property fails: a restart ends with `part:<id>:1` deleted and `psum:<id>:1` still present. The Rollback arm's check `parts && !marked` (`:11715-11718`) passes. The final Rollback assertions (`:11836-11843`) check only the session bytes and the count, never the part record. In the Ceiling arm the same state, with the chunk left unmarked, passes `parts || marked` (`:11728-11731`). This confirms T4's blocking finding (`gate-logs/T4-batch-review.log`). The non-crash path is still guarded: the integration leg checks every kept key (`crates/server/tests/multipart_reaper_completing.rs:638-644`). The gap is in the crash campaign only, which is where the brief asks for "assert the state at that point". Fix: judge the two records separately. For Rollback, both must be present and byte-identical to the seed. For Ceiling, both present or both absent, and absent ⇒ marked.
- [x] **The FoundationDB latency envelope is stated more broadly than the calibration measured.** `crates/core/src/multipart/knobs.rs:258-259` says 5 ms "holds while the client's round trip … stays under about 8 ms on FoundationDB". But `knobs.rs:228` says FDB pays only for each *precondition read*, and the operation-full batch (`crates/metadata-conformance/src/lib.rs:1643-1650`) has 250 reads in its 500 operations. The table's 8 ms row is 2.40 s for 250 reads, about 9.6 ms per read. So a 500-operation batch that is all reads would take about 4.8 s, past the 2.5 s bound. I found no shipped batch with more reads than writes: the reaper's only extra preconditions are slot pins (`crates/custodian/src/reaper.rs:1364`), capped at `MAX_INFLIGHT_PARTS = 16` (`knobs.rs:175`). So the bound probably holds for real batches, and the wording is what's wrong. Fix: limit the claim at `:258-259` to batches whose precondition reads are at most half their operations. Adding a read-heavy batch to the calibration would change the shapes the brief prescribes, so that part is the human's call, not build work. This is the substance of T4's second finding (`lib.rs:1644`).
- [x] **The idempotence leg never asserts its own starting condition** (`crates/server/tests/multipart_reaper_completing.rs:937-940`). The brief says "over a partly drained obligation". I added a probe in a scratch copy. After the fencing one-shot, one `retire:bytes:` obligation still stands (`retire:records:` 0, `seg:` 0), so the leg does start partly drained today. But nothing asserts `!owes_nothing(&store, &id)` there. If the drain ever finished both obligations inside the fencing one-shot, the leg would still pass while no longer testing that case. Fix: add one assert after `:937`. Low priority.
- [x] **The crash/restart test can accept a lost part.** At `crates/dst/tests/custodian.rs:11667`, `parts` is true when either the `part:` range or the `psum:` range is nonempty. The rollback assertion at `crates/dst/tests/custodian.rs:11716` therefore passes if the actual part record disappears but its summary remains; the final restart assertions never check the part independently. Compare both seeded records with their original bytes before fencing and throughout rollback recovery. This confirms the duplicate crash-oracle findings in the frozen batch-review log.
- [x] **The new latency claim exceeds what the calibration measures.** `crates/core/src/multipart/knobs.rs:258` says the 5 ms operation bound holds up to about an 8 ms FoundationDB round trip. Both calibration shapes contain only 250 guards and 250 puts (`crates/metadata-conformance/src/lib.rs:1644`, `crates/metadata-conformance/src/lib.rs:1659`); FoundationDB awaits each guard read but buffers puts locally (`crates/metadata-fdb/src/lib.rs:1489`, `crates/metadata-fdb/src/lib.rs:1534`). Consequently, passing these shapes does not establish that bound for batches containing more guards: at 7 ms per read, 250 reads take 1.75 s, while 499 guards plus one put still charge 500 operations but require roughly 3.49 s of reads, exceeding 2.5 s. Qualify the new claim to the measured shapes; establishing a general bound would require a guard-heavy measurement. This confirms the frozen batch-review concern without requesting changes to #655's constants or reopening the deferred deployment decision.
- [x] **The rollback crash test can accept lost part metadata.** `crates/dst/tests/custodian.rs:11667` defines `parts` as either the `part:` range or the `psum:` range being nonempty; `crates/dst/tests/custodian.rs:11715` uses that boolean to assert preservation after rollback. A missing `part:` record with its summary intact therefore passes, despite losing the upload's chunk references. This leaves the new crash/restart coverage unable to reject that torn state under §14.5 “Torn write / half-commit observable” and §14.6–§14.7's fault-injection atomicity requirement (ADR-0015). Assert both seeded records independently, byte-for-byte, before fencing and after every rollback cut/restart; either record missing or changed must fail. This confirms the same gap in the frozen T4 batch-review evidence, not an observed production data-loss defect.
- [x] settled round INTERRUPTED before its re-review and SUMMARY finished — `pdca run <id>` completes it
- [x] T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 3 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- [x] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [x] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.
- [x] **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- [x] **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".
- [x] **A rolled-back upload is idle-reaped on the very next pass when its last part is older than `W_open`, so "the client can complete again" is not true in that case.** The `Open` idle arm measures progress as `max(created_at, slot reserved_at, psum committed_at)` (`crates/custodian/src/reaper.rs:1046`, judged at `:1059`). The rollback is `fence_released` (`crates/core/src/multipart/session.rs:656`), which leaves no stamp on the `Open@E+1` record, so neither the Complete nor the rollback counts as progress. I ran a scratch-only probe through the real `wyrd custodian --reap-abandoned-uploads` binary over redb. The session was created, and its parts committed, 7 d 5 min ago, and its Complete was fenced 20 min ago, when its last progress was only 7 d − 16 min old: a legal Complete of a live upload. One-shot 1 ended at `Open @ 4`. One-shot 2 ended at `Aborting @ 5`, and the teardown destroyed the parts. A retried Complete answers `OperationAborted` until the rollback, so the client's only window is about one `--interval-secs` (30 s by default). The behaviour follows 0016's normative pseudocode (`0016:2184-2186`), so this is a spec question, not a coding slip. The DST race row avoids the case on purpose ("well inside `W_open` … so the session the rollback leaves Open is not idle", `crates/dst/tests/custodian.rs:11935`). Yet `reaper.rs:110` and `docs/design/architecture/08-crosscutting-concepts.md:113` promise without condition that the client can complete again. The human should decide between (a) stating the caveat in both docs and filing a 0016 follow-up (for example, counting the rollback as progress), or (b) accepting it as designed. Either way, the pass is no worse than before the patch, when the session stayed `Completing` forever.
- [x] **The calibration figures written into source have no Check evidence, and the fixture is a best case beyond "single-node".** `crates/core/src/multipart/knobs.rs:236-238` states measured TiKV and FDB timings dated 2026-12-13. Both calibration tests skip at Check, because no cluster file is set: `batch_budget_calibration_against_fdb ... ok` and `..._tikv ... ok`, each "finished in 0.00s" (`gate-logs/C4-ci.log:2976`, `:3145`). The figures can only be confirmed against the raw first-attempt output the brief requires in `build-notes.md`, or the §9 run before merge. Separately, every calibration key is `calibrate/NNNNNN` on a fresh, empty prefix (`crates/metadata-conformance/src/lib.rs:1637-1639`). On TiKV that is very likely a single-region commit. A production fence spans the `mpu:`, `retire:` and `slot:` prefixes, which can sit in different regions. The caveat at `knobs.rs:240-243` names the single-node topology but not this single-range layout. Carried in part from round 1's T3 item. The new part is the single-range layout.
- [x] C5 Causal adequacy — Review the settled-round mutation results to finish assessing causal adequacy — the direct missing exits are repaired, but `C5-mutants` remains pending with no log and its instance wrapper is unavailable in this bundle, so surviving mutants cannot be adjudicated (`check-gates.json:66`, `review-evidence-audit.log:7`).
- [x] **The reaper's rollback always uses up a Complete attempt, even when no segment was written. Complete's own release refunds it in that case.**
- [x] **A session rolled back near its idle deadline is idle-reaped on the very next pass.**
- [x] **The patch edits lines the brief puts off-limits.** The brief allows only the GC grace constant and its compile-time check in `crates/server/src/custodian.rs` (`brief.md:182-184`), and excludes "any other line of `crates/server/src/*`" (`brief.md:217`). The patch also changes:
- [x] **At segment cursor 0 the reaper's rollback charges the client an attempt that Complete's own release would give back.** `SessionRecord::completing_rollback` (`crates/core/src/multipart/session.rs:576-582`, used at `reaper.rs:1440`) always keeps `attempts` charged and installs `retire:records:{seg}`. At cursor 0, `release_batch` (`crates/core/src/multipart/complete.rs:1335-1336`) restores the pre-fence attempts and installs nothing. The patch says so openly (`session.rs:567-571`). Concrete case:

## 7. Proven / not proven
- Proven by which oracle: gates overall = fail (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating):
- By / date: Eduard Ralph / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
