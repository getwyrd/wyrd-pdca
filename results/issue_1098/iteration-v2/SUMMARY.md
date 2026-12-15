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
- C4 diff coverage: changed lines executed by the patch's tests: pass — diff coverage 98.1% — 423 of 431 instrumentable changed lines executed (floor 80%); 431 of 1508 changed lines were instr
- C5 surviving mutants on the bundle diff (cargo mutants --in-diff): pending — deferred to the settled round (rounds = "settled")

## 4. Conformance (Check — stack)
- T1 Structure: none — (no gate configured)
- T2 Shape: none — (no gate configured)
- T3 Runtime: none — (no gate configured)
- T4 batched multi-pass rubric review (3x codex, union, triaged): pass — review-branch: 0 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- T4 contribution artifacts complete (user-impact opener + tracker id in both): deferred — pr-description.md not drafted yet — the substantive T4 audit of the contribution artifacts runs at publish
- T4 tikv feature compiles (crate + server selection arms): pass —     Finished `dev` profile [unoptimized + debuginfo] target(s) in 14.30s
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

No new implementation defect found in #1098's client-independent `Completing` exits and shared orphan grace; deployment calibration and fitness-to-purpose still require human sign-off.

| Item | Verdict | Basis |
|------|---------|-------|
| C1 Spec | PASS | Recovery without a client has falsifiable durable-state criteria, with residency taking precedence and newer attempts protected; `brief.md:55`, `brief.md:64`, `brief.md:87`. |
| C2 Reproduction (red pre-fix) | PASS | Independently stashing the tracked patch while retaining the new integration test produced seven assertion failures and one pass, confirming the missing exits and hold reporting; `review-red.log:150`, `target/crates/server/tests/multipart_reaper_completing.rs:607`. |
| C3 Change | PASS | Concurrent publication and later attempts remain protected by exact-session CAS, epoch advancement and attempt-scoped obligations in one batch; `target/crates/custodian/src/reaper.rs:1422`, `target/crates/custodian/src/reaper.rs:1473`, `target/crates/core/src/multipart/abort.rs:102`. |
| C4 Verification (red→green) | PASS | Restoring the identical patch gives 8/8 integration passes; independent boundary, crash/race and feature-compilation checks also pass, consistent with the frozen CI and coverage evidence; `review-targeted.log:17`, `review-dst.log:252`, `gate-logs/C4-ci.log:5775`. |
| C5 Causal adequacy | PASS | The previously missing state-machine exits now have an actor and atomic cleanup obligations; guards enforce clock identity and metadata invariants rather than conceal a capability/load-time cause; `target/crates/custodian/src/reaper.rs:1001`, `target/crates/custodian/src/reaper.rs:1122`, `target/crates/core/src/multipart/session.rs:574`. |
| T1 Structure | PASS | Policy ownership stays in custodian, typed transitions and the shared fence builder stay in core, and calibration depends on the metadata trait; `target/crates/custodian/src/gc.rs:305`, `target/crates/core/src/multipart/session.rs:574`, `target/crates/metadata-conformance/src/lib.rs:1578`. |
| T2 Shape | PASS | The change preserves deployed grace and budget values and the drain schedule, with living architecture updated for the behavior; `target/crates/server/src/custodian.rs:121`, `target/crates/server/tests/multipart_reaper_completing.rs:947`, `target/docs/design/architecture/06-runtime-view.md:116`, `target/docs/design/architecture/08-crosscutting-concepts.md:113`. |
| T3 Runtime | NEEDS-HUMAN | Decide whether the unmeasured replicated-cluster latency is acceptable before merge — the documented timings cover single-node clusters, and supplied gate logs contain no live calibration measurements establishing the 2.5-second budget on the deployment topology; `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `brief.md:311`. |
| T4 Contribution | N/A | Commit/PR contribution artifacts are drafted after Check; their substantive audit is owed to the mandatory publish rerun; `gate-logs/T4-contribution.log:10`. |
| T5 Judgment | PASS | The previous clock-ordering test gaps and documentation faults are addressed, and affected-path history plus closed/unmerged work reveal no competing Completing-reaper implementation; `target/crates/custodian/src/reaper/tests.rs:868`, `target/crates/custodian/src/reaper/tests.rs:899`, `review-targeted.log:169`, `review-prior-art.json:1`. |
| Validation — fitness-to-purpose | NEEDS-HUMAN | Accept the recovery windows and operator burden for intended workloads — a live Complete exceeding fifteen minutes can be rolled back, residency can cancel an active upload, and foreign-clock sessions need operator intervention; `target/crates/custodian/src/reaper.rs:301`, `target/crates/custodian/src/reaper.rs:1087`, `target/crates/custodian/src/reaper.rs:981`. |

Independent verification supports the behavior, including the previous iteration's missing cases. All commands ran against the supplied disposable `$PDCA_TARGET`, with build and temporary output confined to this review directory. The tracked diff before stash and after pop compared byte-for-byte equal; `git apply --reverse --check ../patch.diff` also passed. No implementation edits were made.

- `cargo test --locked --offline -p wyrd-server --test multipart_reaper_completing`: 8 passed with the patch, 7 failed/1 passed with it stashed, then 8 passed after restoration (`review-red.log:159`, `review-targeted.log:17`). The pre-fix inside-window failure concerns the missing kept tally; the profile refusal already passes on the base.
- `cargo test --locked --offline -p wyrd-custodian --lib reaper::`: 50 passed, including over-age plus an ahead-of-clock fence, and an ahead-of-clock creation stamp with a stale fence (`review-targeted.log:96`, `review-targeted.log:123`). The focused GC test passes at grace-minus-one and exact grace after opening the cleanup gate (`review-targeted.log:130`, `target/crates/custodian/tests/gc.rs:1955`, `target/crates/custodian/tests/gc.rs:1972`).
- `RUSTFLAGS="--cfg madsim" MADSIM_TEST_NUM=50 cargo test --locked --offline -p wyrd-dst --test custodian reaper_completing_`: all five crash/race tests passed (`review-dst.log:245`). The race uses the existing segmented upload fixture and forces both commit orderings (`target/crates/dst/tests/custodian.rs:10754`, `target/crates/dst/tests/custodian.rs:12045`).
- Metadata-conformance unit tests: 9 passed; private-item rustdoc succeeded, resolving the earlier broken-link issue (`review-targeted.log:160`, `review-targeted.log:169`). Both networked calibration drivers compile with their actual features; TiKV server selection arms compile too (`review-host-fdb.log:41`, `review-host-tikv.log:361`). These are compilation results, not live timing measurements.
- Independent diff whitespace, formatting, spelling, docs lint/render/link audit, shared-global-state scan and dependency-use scan passed (`review-docs-render.log:3`, `review-scans.log:3`).

The remaining frozen gate results are supported within their stated limits. Full `cargo xtask ci` is evidenced by its captured output (`gate-logs/C4-ci.log:5775`); I independently reran the relevant tests and scanners above, rather than claiming another full CI run. Diff coverage reports 423/431 instrumentable changed lines, 98.1%, with 1,077 changed lines unscored (`gate-logs/C4-diff-cov.log:2427`); the eight misses are test-double read methods (`target/crates/metadata-conformance/src/lib.rs:1901`). The three-pass rubric review reports no findings (`gate-logs/T4-batch-review.log:10`). The mutation row is explicitly pending the settled round, not an executed clean result (`check-gates.json:67`); no mutant-clean claim is made here.

Prior-art checking was repeated by affected path. GitHub `main` history was queried for all seventeen non-lockfile paths, and changed-file lists for all 26 returned closed/unmerged PRs were compared against all eighteen affected paths (`review-prior-art.json:1`). Reaper history contains the Open reaper, Completed expiry and cleanup-gate integration. Non-lockfile overlap in unmerged work is [#647's earlier segmented-map work](https://github.com/getwyrd/wyrd/pull/647) and [#336's global-state ADR](https://github.com/getwyrd/wyrd/pull/336), neither implementing these exits. Dependency-only lockfile overlaps do not duplicate this patch's two local dev-dependency additions. Existing tracked-issue deferrals were treated as settled. The target was readable and supported the actual red→green run; no stale-target caveat applies. No `INTEGRATION.md` was supplied or present in this target, so its additional human-only checklist could not be enumerated.

The runtime decision needs deployment evidence, not another code-read. The documented single-node figures are not independently substantiated by this bundle's gate logs, and a replicated topology was not exercised. At handover, retain the first-attempt raw calibration output required by `brief.md:311`; `cargo xtask fdb-conformance` and `cargo xtask tikv-conformance` reproduce the single-node experiment. Establish deployment suitability by running the same `batch_budget_calibration_against_fdb` / `batch_budget_calibration_against_tikv` tests, with the corresponding feature and configured cluster, on a representative replicated topology. Each of the two in-budget shapes must commit in every run and have its slowest of five runs at most 2.5 seconds; an over-bound result belongs to the human's #655 value-set decision (`brief.md:315`). Tier-1 disk-fault and Tier-2 kill/restart observation are useful follow-ups for this custodian lifecycle change, as the standing rubric requests (`target/AGENTS.md:78`).

<!-- pdca:leaf-complete -->

### Advisory — adversary

# Adversarial review — issue 1098 (multipart reaper `Completing` exits)

**Bottom line:** I could not break the reaper arms themselves. The red→green proof reproduces on the production path. Two findings stand: a rolled-back upload whose parts are older than `W_open` is torn down one pass later, and the server's GC grace no longer follows the lease TTL it is documented to cover. A third item asks the human to confirm the calibration figures.

## Findings

- NEEDS-HUMAN [human] — **A rolled-back upload is idle-reaped on the very next pass when its last part is older than `W_open`, so "the client can complete again" is not true in that case.** The `Open` idle arm measures progress as `max(created_at, slot reserved_at, psum committed_at)` (`crates/custodian/src/reaper.rs:1046`, judged at `:1059`). The rollback is `fence_released` (`crates/core/src/multipart/session.rs:656`), which leaves no stamp on the `Open@E+1` record, so neither the Complete nor the rollback counts as progress. I ran a scratch-only probe through the real `wyrd custodian --reap-abandoned-uploads` binary over redb. The session was created, and its parts committed, 7 d 5 min ago, and its Complete was fenced 20 min ago, when its last progress was only 7 d − 16 min old: a legal Complete of a live upload. One-shot 1 ended at `Open @ 4`. One-shot 2 ended at `Aborting @ 5`, and the teardown destroyed the parts. A retried Complete answers `OperationAborted` until the rollback, so the client's only window is about one `--interval-secs` (30 s by default). The behaviour follows 0016's normative pseudocode (`0016:2184-2186`), so this is a spec question, not a coding slip. The DST race row avoids the case on purpose ("well inside `W_open` … so the session the rollback leaves Open is not idle", `crates/dst/tests/custodian.rs:11935`). Yet `reaper.rs:110` and `docs/design/architecture/08-crosscutting-concepts.md:113` promise without condition that the client can complete again. The human should decide between (a) stating the caveat in both docs and filing a 0016 follow-up (for example, counting the rollback as progress), or (b) accepting it as designed. Either way, the pass is no worse than before the patch, when the session stayed `Completing` forever.

- NEEDS-HUMAN [impl] — **The deployed GC grace is no longer tied to the lease TTL its own doc says it covers.** Before this patch, `GC_GRACE_WINDOW_MILLIS = crate::cli::LEASE_TTL_MILLIS`. Now it is `wyrd_custodian::gc::G_ORPHAN_MILLIS` (`crates/server/src/custodian.rs:121`), a separate `60_000` literal (`crates/custodian/src/gc.rs:334`). Nothing checks `LEASE_TTL_MILLIS` (`crates/server/src/cli.rs:115`) or the gateway's `DEFAULT_LEASE_TTL_MILLIS` (`crates/server/src/lib.rs:121`) against it. The doc at `custodian.rs:99-106` still says the grace "reuses the LONGER of the two" lease timescales, so that "the deployed floor is no shorter than the grace the write path already relies on". Meanwhile `RESTORE_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS` (`cli.rs:136`) still follows the TTL. Concrete case: raise `LEASE_TTL_MILLIS` to `90_000`. Before the patch, the deployed GC grace became 90 s. Now it stays 60 s, shorter than the CLI's pending lease, the post-restore grace and GC grace drift apart, and the build stays green. Fix, inside the lines this child owns: add `const _: () = assert!(crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS);` and the same check for `crate::DEFAULT_LEASE_TTL_MILLIS` beside the existing asserts at `custodian.rs:131-135`. A related point: the `G_orphan` boundary test passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs:1873`). So the claim that it pins "the value that runs, not a copy" rests only on `custodian.rs:121`, which no test reads.

- NEEDS-HUMAN [human] — **The calibration figures written into source have no Check evidence, and the fixture is a best case beyond "single-node".** `crates/core/src/multipart/knobs.rs:236-238` states measured TiKV and FDB timings dated 2026-12-13. Both calibration tests skip at Check, because no cluster file is set: `batch_budget_calibration_against_fdb ... ok` and `..._tikv ... ok`, each "finished in 0.00s" (`gate-logs/C4-ci.log:2976`, `:3145`). The figures can only be confirmed against the raw first-attempt output the brief requires in `build-notes.md`, or the §9 run before merge. Separately, every calibration key is `calibrate/NNNNNN` on a fresh, empty prefix (`crates/metadata-conformance/src/lib.rs:1637-1639`). On TiKV that is very likely a single-region commit. A production fence spans the `mpu:`, `retire:` and `slot:` prefixes, which can sit in different regions. The caveat at `knobs.rs:240-243` names the single-node topology but not this single-range layout. Carried in part from round 1's T3 item. The new part is the single-range layout.

## Notes (no action asked)

- `check-gates.json`'s C4-verify row says "8 test(s) ran red". The red run was **7 failed, 1 passed** (`gate-logs/C4-verify.log`, "1 passed; 7 failed"). The leg that passes is H, `profile_mismatch_rolls_back_and_fences_no_completing_session`, which the brief already called vacuous on the base. I reproduced exactly the same 7/8 split myself. This is the harness's wording, not a builder defect.
- `emit_foreign` (`crates/custodian/src/reaper.rs:1685-1686`) still says "its teardown, once it leaves Open, still runs". For a foreign `Completing` session, the same pass now also logs a `foreign-clock` hold for the same key, which says the opposite. The wording predates this patch, so this is a wording nit only.

## Refutation attempts that failed

- **Red→green, re-run myself.** I copied the target to scratch and ran `cargo test -p wyrd-server --test multipart_reaper_completing`: 8/8 green with the fix. With the production code reverted and the test kept, 7/8 went red; only H passed. The test drives the real `wyrd` binary against a real redb file and asserts on durable records. It is not a copy of production logic.
- **Last round's surviving mutants are now killed.** The over-age row with a fence stamped ahead (`crates/custodian/src/reaper/tests.rs:869`) fails if the `ahead(fenced_at)` hold is moved above `over_age`. The `created_ahead` row (`:874`) fails if the `created_at` guard is deleted. Both are checked by reading the assertions against the mutant behaviour.
- **Other mutants, by reading.** Off-by-one on either window: the exact-tick rows. A rollback with no obligation: `each_completing_exit_is_one_batch_installing_its_obligations`. A `lost_any` that checks only the first key: the Taken loop over the `Records` key in `a_lost_completing_fence_is_classified_from_the_store`. `fenced()` without `rolled_back`: `pass.fenced() == 1` in the one-batch test. Each is caught.
- **Clock mixing.** Complete refuses a request whose clock source differs from the session's (`crates/core/src/multipart/complete.rs:969`). So `fenced_at_millis` is always on the session's clock, and the reaper's guard on `clock_source` covers both stamps.
- **The race with a live completer.** The DST race row runs the production Create, Complete and reaper through a store wrapper, in both orders. A completer's segment batch after the reaper's read moves the session, so the rollback loses as `Moved`. I found no way for both the flip and the rollback to land.
- **Profile guard (H).** It is pass-wide (`reaper.rs:632`), so it refuses before any session is judged. No `Completing`-specific check exists to be bypassed.
- **Can a held foreign `Completing` session block GC?** No. The cleanup lap behind #1176's gate runs "whatever the reaper answered" (`crates/custodian/src/orphan_identity.rs:490-491`). A rollback also breaks a clean reaper lap (`reaper.rs:892` uses `fenced()`).
- **Is `W_completing` (15 min) too short for a healthy Complete?** At most 512 segments of about 100 KB fit in roughly 11 batches. Even at TiKV's 50 s default deadline, plus 3 flip rounds, that fits inside 15 min.
- **Does F's idempotence leg really start partly drained?** Yes. I printed `owes_nothing` after the fencing one-shot and got `false`: an obligation still stands. The leg tests what the brief asked.

<!-- pdca:leaf-complete -->

### Advisory — code-review

No findings on either advisory lens: no patch-introduced correctness defects or actionable reuse, simplification, or efficiency issues found.

Reviewed the changed source and tests against `$PDCA_TARGET`, using `patch.diff`, `brief.md`, and the frozen gate evidence. No builds or backend calibration were rerun.

<!-- pdca:leaf-complete -->

### Advisory — security-review

Assets and boundaries: multipart metadata/namespace, commit integrity, session fencing/admission state, fragment durability and audit events; the custodian (L4), zonal metadata/coordination (L4/L5), and downstream GC authority over D-server fragments.

No security findings. The diff adds abandoned-upload recovery without an identified weakening of the target threat model's defences.

- Atomicity and epoch fencing remain intact: `crates/core/src/multipart/session.rs:573` advances the epoch while preserving the charged attempt, and `crates/custodian/src/reaper.rs:1473` uses the existing conditional batch to install the session transition and retirement obligations together (§14.5 Torn write / half-commit observable; §14.5 Premature GC).
- Clock and reclamation guards remain intact: foreign-clock sessions are held at `crates/custodian/src/reaper.rs:981`, judged timestamps use one clock read with ahead-of-clock checks at `crates/custodian/src/reaper.rs:1122`, and `crates/custodian/src/gc.rs:334` retains the 60-second grace with both strict late-write bounds. The deployed pass consumes that constant at `crates/server/src/custodian.rs:121` (§14.5 Clock skew; §14.5 Premature GC).
- Abuse-case coverage exercises both crash-interrupted exits and both publication/rollback orderings at `crates/dst/tests/custodian.rs:12616` and `crates/dst/tests/custodian.rs:12654`; assertions preserve published segments and reject publication after rollback. `crates/custodian/tests/gc.rs:1840` pins reclamation before and at the grace boundary. The frozen C4-ci log records these tests passing (§14.6–§14.7 Torn write / atomicity and Premature GC).
- Dependency changes add only the existing workspace `wyrd-core` as a development dependency at `crates/metadata-fdb/Cargo.toml:47` and `crates/metadata-tikv/Cargo.toml:40`; no external package, build script, or CI action is added (§14.5 Supply-chain compromise).

Read-only review of the supplied diff, brief, gate evidence and target source/security documents; no builds or tests were run. No threat-model update is required by these changes.
<!-- pdca:leaf-complete -->

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] T3 Runtime — Decide whether the unmeasured replicated-cluster latency is acceptable before merge — the documented timings cover single-node clusters, and supplied gate logs contain no live calibration measurements establishing the 2.5-second budget on the deployment topology; `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `brief.md:311`.
- [ ] Validation — fitness-to-purpose — Accept the recovery windows and operator burden for intended workloads — a live Complete exceeding fifteen minutes can be rolled back, residency can cancel an active upload, and foreign-clock sessions need operator intervention; `target/crates/custodian/src/reaper.rs:301`, `target/crates/custodian/src/reaper.rs:1087`, `target/crates/custodian/src/reaper.rs:981`.
- [ ] **A rolled-back upload is idle-reaped on the very next pass when its last part is older than `W_open`, so "the client can complete again" is not true in that case.** The `Open` idle arm measures progress as `max(created_at, slot reserved_at, psum committed_at)` (`crates/custodian/src/reaper.rs:1046`, judged at `:1059`). The rollback is `fence_released` (`crates/core/src/multipart/session.rs:656`), which leaves no stamp on the `Open@E+1` record, so neither the Complete nor the rollback counts as progress. I ran a scratch-only probe through the real `wyrd custodian --reap-abandoned-uploads` binary over redb. The session was created, and its parts committed, 7 d 5 min ago, and its Complete was fenced 20 min ago, when its last progress was only 7 d − 16 min old: a legal Complete of a live upload. One-shot 1 ended at `Open @ 4`. One-shot 2 ended at `Aborting @ 5`, and the teardown destroyed the parts. A retried Complete answers `OperationAborted` until the rollback, so the client's only window is about one `--interval-secs` (30 s by default). The behaviour follows 0016's normative pseudocode (`0016:2184-2186`), so this is a spec question, not a coding slip. The DST race row avoids the case on purpose ("well inside `W_open` … so the session the rollback leaves Open is not idle", `crates/dst/tests/custodian.rs:11935`). Yet `reaper.rs:110` and `docs/design/architecture/08-crosscutting-concepts.md:113` promise without condition that the client can complete again. The human should decide between (a) stating the caveat in both docs and filing a 0016 follow-up (for example, counting the rollback as progress), or (b) accepting it as designed. Either way, the pass is no worse than before the patch, when the session stayed `Completing` forever.
- [ ] **The deployed GC grace is no longer tied to the lease TTL its own doc says it covers.** Before this patch, `GC_GRACE_WINDOW_MILLIS = crate::cli::LEASE_TTL_MILLIS`. Now it is `wyrd_custodian::gc::G_ORPHAN_MILLIS` (`crates/server/src/custodian.rs:121`), a separate `60_000` literal (`crates/custodian/src/gc.rs:334`). Nothing checks `LEASE_TTL_MILLIS` (`crates/server/src/cli.rs:115`) or the gateway's `DEFAULT_LEASE_TTL_MILLIS` (`crates/server/src/lib.rs:121`) against it. The doc at `custodian.rs:99-106` still says the grace "reuses the LONGER of the two" lease timescales, so that "the deployed floor is no shorter than the grace the write path already relies on". Meanwhile `RESTORE_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS` (`cli.rs:136`) still follows the TTL. Concrete case: raise `LEASE_TTL_MILLIS` to `90_000`. Before the patch, the deployed GC grace became 90 s. Now it stays 60 s, shorter than the CLI's pending lease, the post-restore grace and GC grace drift apart, and the build stays green. Fix, inside the lines this child owns: add `const _: () = assert!(crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS);` and the same check for `crate::DEFAULT_LEASE_TTL_MILLIS` beside the existing asserts at `custodian.rs:131-135`. A related point: the `G_orphan` boundary test passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs:1873`). So the claim that it pins "the value that runs, not a copy" rests only on `custodian.rs:121`, which no test reads.
- [ ] **The calibration figures written into source have no Check evidence, and the fixture is a best case beyond "single-node".** `crates/core/src/multipart/knobs.rs:236-238` states measured TiKV and FDB timings dated 2026-12-13. Both calibration tests skip at Check, because no cluster file is set: `batch_budget_calibration_against_fdb ... ok` and `..._tikv ... ok`, each "finished in 0.00s" (`gate-logs/C4-ci.log:2976`, `:3145`). The figures can only be confirmed against the raw first-attempt output the brief requires in `build-notes.md`, or the §9 run before merge. Separately, every calibration key is `calibrate/NNNNNN` on a fresh, empty prefix (`crates/metadata-conformance/src/lib.rs:1637-1639`). On TiKV that is very likely a single-region commit. A production fence spans the `mpu:`, `retire:` and `slot:` prefixes, which can sit in different regions. The caveat at `knobs.rs:240-243` names the single-node topology but not this single-range layout. Carried in part from round 1's T3 item. The new part is the single-range layout.
- [ ] C5 surviving mutants on the bundle diff (cargo mutants --in-diff) NEVER RAN — deferred to the settled round, which did not run on this patch; `pdca run <id>` runs it
- [ ] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [ ] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.
- [ ] **No gate in this round produced the calibration figures in `knobs.rs:237-240`** (TiKV 0.31 s / 0.45 s, FoundationDB 0.024 s / 0.035 s, dated 2026-12-13). `calibrate_batch_budget` and `stress_batch_experiment` never ran at Check: `crates/metadata-conformance/src/lib.rs:1702-1812` is all MISS in `gate-logs/C4-diff-cov.log`, and `host-tikv` only compiles. Those 71 lines are also most of why C4-diff-cov reads 74.5% (by design: the calibration runs outside Check). I don't have the build notes. Before the "measured" wording merges, check these numbers against the retained raw output (command, backend version, host, every run). If no raw output was kept, the brief says to quote no figures.
- [ ] **A rollback near the `W_open` deadline gives the client about one pass interval to retry.** After the rollback, the session is `Open@E+1`, and the idle arm measures progress only from `created_at`, `psum` and `slot` stamps (`reaper.rs:1042-1046`). The Complete attempt doesn't count. Timeline: last part at `t0`; Complete at `t0 + 7 d − 5 min`; the completer dies; rollback at `t0 + 7 d + 10 min`. On the next pass, 30 s later, `now − progress > W_open` and nothing holds a live lease, so the session is fenced to `Aborting`. The client has been getting `409` for 15 minutes, and the promise that "the client can complete again" (`reaper.rs:110`, `08-crosscutting-concepts.md:113`) lasts about one `--interval-secs`. This follows 0016's normative pseudocode (`0016:2184-2188`), so the builder cannot change it alone. Decide whether to accept it or record it against 0016/#625. The DST race leg avoids it on purpose: its `RACE_REAPER_AT` comment says the session is kept "well inside `W_open`".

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
- Iteration delta (if iterating): Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether the unmeasured replicated-cluster latency is acceptable before merge — the documented timings cover single-node clusters, and supplied gate logs contain no live calibration measurements establishing the 2.5-second budget on the deployment topology; `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `brief.md:311`.; **The deployed GC grace is no longer tied to the lease TTL its own doc says it covers.** Before this patch, `GC_GRACE_WINDOW_MILLIS = crate::cli::LEASE_TTL_MILLIS`. Now it is `wyrd_custodian::gc::G_ORPHAN_MILLIS` (`crates/server/src/custodian.rs:121`), a separate `60_000` literal (`crates/custodian/src/gc.rs:334`). Nothing checks `LEASE_TTL_MILLIS` (`crates/server/src/cli.rs:115`) or the gateway's `DEFAULT_LEASE_TTL_MILLIS` (`crates/server/src/lib.rs:121`) against it. The doc at `custodian.rs:99-106` still says the grace "reuses the LONGER of the two" lease timescales, so that "the deployed floor is no shorter than the grace the write path already relies on". Meanwhile `RESTORE_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS` (`cli.rs:136`) still follows the TTL. Concrete case: raise `LEASE_TTL_MILLIS` to `90_000`. Before the patch, the deployed GC grace became 90 s. Now it stays 60 s, shorter than the CLI's pending lease, the post-restore grace and GC grace drift apart, and the build stays green. Fix, inside the lines this child owns: add `const _: () = assert!(crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS);` and the same check for `crate::DEFAULT_LEASE_TTL_MILLIS` beside the existing asserts at `custodian.rs:131-135`. A related point: the `G_orphan` boundary test passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs:1873`). So the claim that it pins "the value that runs, not a copy" rests only on `custodian.rs:121`, which no test reads.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- By / date: auto-iterate / 2026-12-13

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
