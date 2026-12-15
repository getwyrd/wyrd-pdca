# Build notes — #1098 `multipart-reaper-completing-exit` (iteration 4)

Target: `getwyrd/wyrd @ main`, worktree base `01d4403` (main carrying #1175, #1176, #1085, #1019,
#1099). All `path:line` below are on that base unless marked *(patched)*, which means the line in
this round's patched tree. Line numbers inside the *Iteration 2* and *Iteration 3* sections refer
to those rounds' trees: this round added doc lines that move `crates/custodian/src/reaper.rs`
after line 115, `crates/core/src/multipart/session.rs` after line 568 and
`crates/core/src/multipart/knobs.rs` after line 243 down by three. The anchor table under *What
the patch does* is current.

This is the fourth build. It starts from the third attempt's patch (`iteration-v3/patch.diff`,
which applied cleanly to `01d4403` and passed every Check gate, C4-ci, C4-verify, C4-diff-cov at
98.1 %, T4 batch review with 0 blocking, and host-tikv). It keeps every code line of it. This
round changes doc comments and architecture-doc prose only.

## Iteration 4: what changed and why

The round-3 carry-forward names no code finding. Its two items, T3 and T4, are the rows round 3's
Check put in §6 as NEEDS-HUMAN, and the five deferred findings are held for the human. So this
round does what a build can do for each and leaves the decisions where they belong.

| Carry-forward item | What I did | Where |
|---|---|---|
| **T3: confirm the retained first-attempt calibration evidence.** | It is kept verbatim under *Calibration* (iteration 1's raw output; iteration 2's re-run kept separately). Check cannot see it: the driver withholds this file from the reviewer, and at Check the backend tests only compile. So the confirmation is the human's, against that block, or by the run the brief already asks Eduard Ralph to make before merge (§9). I did not run the calibration again: its code and the backend tests are unchanged since iteration 2, so a third set of single-node figures does not change the question. | — |
| **T3: is the unmeasured replicated topology acceptable?** | A decision, not build work (see *For the human*). I made the source claim narrower still. The `SLOWEST_OP_MILLIS` doc now also says the figures do not cover a batch spread over several key ranges: every calibration key sits under one fresh prefix, so on TiKV the batch most likely commits in one region, while a production fence's `mpu:`, `retire:` and `slot:` keys may sit in several. This was one of the deferred findings. `MAX_BATCH_OPS`'s pointer now says that doc carries "what they do not cover" (it said "the topology"). No constant changed. | *(patched)* `crates/core/src/multipart/knobs.rs:243-246`, `:265` |
| **Why I did not declare a replicated cluster as a missing external dependency.** | `pdca.toml:251` sets `dependency_halt = true`. A confirmed marker sends the bundle straight to sign-off with every gate N/A and no reviewer. That path is for a patch that cannot be verified. This one can: the brief's binding criterion needs only the base toolchain, and C4-ci, C4-verify and C4-diff-cov all passed in round 3. A replicated cluster bears only on how far the off-Check calibration applies, and the brief does not make that a criterion. A marker would skip review of this round's changes and say the patch is unverifiable, which is false. | — |
| **T4: prior art for the full changed surface.** | Done again, path by path, on the worktree's full history (1,292 commits on `main`) and on GitHub: every one of the 20 changed paths; all 25 closed-unmerged PRs, by intersecting their file lists with this patch's; open PRs (none); and a history search for each new symbol. Nothing earlier implements any part of this change. Detail under *Prior art*. The reviewer's copy of the target has one synthetic commit, so this record is what the human checks against. | — |
| **The patch's stated reason for the rollback's unconditional obligation was false** (found while re-reading the code behind the deferred findings). `reaper.rs` said "a segment batch whose answer the completer never saw may have landed past the cursor"; `session.rs` said "a cursor the dead completer may not have moved must not decide". But a segment batch moves the cursor **in the commit that writes its records** (`crates/core/src/multipart/complete.rs:204-205`; the segment-write row, `0016:662`). The reaper reads the durable record and fences on its exact bytes, so a cursor of 0 at the fence means the attempt wrote no segment. | Both docs now give the true reason: the obligation is installed every time because 0016's pseudocode spells the rollback that way (`0016:2197-2199`) and brief criterion D requires it; at cursor 0 its drain is one empty read. The `session.rs` doc also says plainly that at cursor 0 this is not what Complete's own release does (that release gives the attempt back and installs nothing), and that the client is left one attempt fewer. No behaviour changed; the choice is listed under *For the human*. | *(patched)* `crates/custodian/src/reaper.rs:116-118`; `crates/core/src/multipart/session.rs:564-572` |
| **Docs half of a deferred finding: "so the client can complete again" was promised without condition** (`reaper.rs:110`, `08-crosscutting-concepts.md:113`, `06-runtime-view.md:116`). After a rollback the idle arm still measures progress only from the `created_at`, `psum:` and `slot:` stamps (`0016:2184-2186`). So an upload whose last part is already near `W_open` is ended as idle on a following pass. | Each promise now says what holds: "while it has an attempt left", plus one sentence that the rollback is not progress, so such an upload can be ended as idle on a following pass. The behaviour follows 0016's normative pseudocode, which the brief forbids editing. Whether a rollback should count as progress stays the human's call (a follow-up against 0016 / #625). | *(patched)* `reaper.rs:110-114`; `docs/design/architecture/08-crosscutting-concepts.md:113`; `docs/design/architecture/06-runtime-view.md:116` |
| **Four citations of the rollback's pseudocode read `0016:2196-2198`** (found in self-review). The rollback is `0016:2197-2199`; `:2196` is the over-age arm's second `put`. | Corrected all four. | *(patched)* `session.rs:560`, `:566`; `reaper.rs:547`; `crates/custodian/src/reaper/tests.rs:938` |
| Deferred findings (5, in `deferred-findings.json`) | Besides the two doc corrections above, untouched: they are the human's. My analysis of the two behaviour questions is under *For the human*. | — |

Every change this round is a doc comment or architecture-doc prose. No code line, test or
constant changed, so the round-3 negations and test results still describe the code. I re-ran
the full gate and the red→green on the final tree anyway (see *Gates run (iteration 4)* and *Red →
green*).

## Iteration 3: what changed and why (kept for the record)

| Carry-forward item | What I did | Where |
|---|---|---|
| **The deployed GC grace is no longer tied to the lease TTL its doc says it covers.** Before the patch `GC_GRACE_WINDOW_MILLIS = crate::cli::LEASE_TTL_MILLIS` (base `crates/server/src/custodian.rs:115`); now it is `G_ORPHAN_MILLIS`, and nothing checked either lease TTL against it. Raising `LEASE_TTL_MILLIS` to 90 s built green and left GC's grace at 60 s. | Added the two compile-time checks the reviewer proposed, beside the existing ones: `crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS` and `crate::DEFAULT_LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS`. `<=`, not `==`: the doc's rule is a floor ("no shorter than the grace the write path already relies on"), and `G_orphan` is 0016's knob with its own bounds, so tying it to equal the CLI TTL would make the TTL a second owner. Since the post-restore grace *is* the CLI TTL (`cli.rs:136`), the first check also keeps that grace no longer than GC's. | *(patched)* `crates/server/src/custodian.rs:125-130` |
| Same item: the doc at base `custodian.rs:99-106` still said the grace "reuses the LONGER of the two". | Rewrote that paragraph: the grace is never shorter than the longer TTL; until #1098 that held by construction, now the build holds it; today all three values are 60 s. Fixed its stale anchor `lib.rs:49` into a link to `crate::DEFAULT_LEASE_TTL_MILLIS` (`lib.rs:121`). The owner paragraph now says 60 s is the TTL it was derived from *before* #1098. | *(patched)* `custodian.rs:99-108`, `:118-122` |
| Same item, two more sentences the patch had made false (not named by the reviewer; found by grepping every use of `GC_GRACE_WINDOW_MILLIS` and `RESTORE_GRACE_WINDOW_MILLIS`). The run loop's comment said the grace "is DERIVED inside the role from the lease TTL … exactly as the post-restore pass derives it" (base `custodian.rs:913-915`), and the restore grace's doc said "The deployed GC pass shares this derivation exactly" (base `cli.rs:129-130`). | Comment-only rewording of both: the grace is `G_orphan`, held no shorter than either lease TTL. The `cli.rs` sentence's link to `crate::custodian::GC_GRACE_WINDOW_MILLIS` was already unresolved on the base under `--document-private-items`; it is now plain text. See *Deviation from the brief's file list*. | *(patched)* `custodian.rs:932-935`; `cli.rs:129-131` |
| **Related point: "pins the value that runs, not a copy" rested only on `custodian.rs:121`, which no test reads.** The `G_orphan` boundary leg passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs`). | The deployed loop's own boundary legs already exist: `crates/server/tests/custodian_gc.rs` drives the real run loop (`CustodianService` → `reconcile_pass` with `GC_GRACE_WINDOW_MILLIS`) at `orphaned_at + grace − 1` (`deployed_role_keeps_orphaned_bytes_within_the_grace_window`, keeps) and at exactly `orphaned_at + grace` (`deployed_role_reclaims_at_the_exact_grace_boundary`, reclaims). But their grace was a literal `60_000` whose comment said "`GC_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS`", false after this patch. It now reads `wyrd_custodian::gc::G_ORPHAN_MILLIS`, so those two legs pin that the deployed loop honours `G_orphan` at both ticks. The boundary leg's doc and `G_ORPHAN_MILLIS`'s doc say where each half is pinned. | *(patched)* `crates/server/tests/custodian_gc.rs:462-465` (base same lines); `crates/custodian/tests/gc.rs:1826-1830`; `crates/custodian/src/gc.rs:330-332` |
| **T3: decide whether the unmeasured replicated-cluster latency is acceptable before merge.** | A decision for the human, not build work; it stays under *For the human at sign-off*. I did not run a multi-node cluster: `cargo xtask {fdb,tikv}-conformance` start single-node stacks (`deploy/tikv-single-node/docker-compose.yml`, `xtask/src/main.rs:265`), and a replicated stack on one host would still have no cross-host network hop, so it would not answer the deployment question either. The calibration code is unchanged this round, so I did not re-run it. | — |
| Deferred findings (4, in `deferred-findings.json`) | Not build work per the carry-forward; untouched. | — |

### Negations run this iteration (each on the patched tree, then restored and checked with `cmp`)

| Negation | Edit | Result |
|---|---|---|
| The reviewer's case: CLI lease TTL raised past the grace | `crates/server/src/cli.rs:115` `60_000` → `90_000` | **build fails**: `evaluation panicked: assertion failed: crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS` at *(patched)* `custodian.rs:129` |
| Gateway lease TTL raised past the grace | `crates/server/src/lib.rs:121` `30_000` → `90_000` | **build fails** at *(patched)* `custodian.rs:130` |
| The reviewer's case on the iteration-2 tree (the two new checks removed) | same `90_000` edit | `cargo check -p wyrd-server` **finishes clean** — the gap was real |
| Deployed grace one tick longer than `G_orphan` | *(patched)* `custodian.rs:123` `= … G_ORPHAN_MILLIS + 1` | **`deployed_role_reclaims_at_the_exact_grace_boundary` FAILED** (`custodian_gc.rs:946`); 16 others pass |
| The deployed pass stops reading `G_orphan` (back to the base's line) while `G_orphan` moves | `custodian.rs:123` `= crate::cli::LEASE_TTL_MILLIS`, and `gc.rs:335` `G_ORPHAN_MILLIS = 61_000` | **`deployed_role_keeps_orphaned_bytes_within_the_grace_window` FAILED** (`custodian_gc.rs:663`); 16 others pass |
| The same mutant with the test's old literal `GRACE_MILLIS = 60_000` | as above, plus `custodian_gc.rs:465` back to `60_000` | **17 of 17 pass** — so before this round, no test bound the deployed pass to `G_orphan` |

Not run, but it follows from the first check: a deployed grace one tick *shorter* than today's
60 s (59,999) would be below the CLI's 60,000 TTL and fail the build, so the floor covers that
direction before any test runs. If `G_orphan` is ever raised above the TTL, `within_grace`
catches a deployed grace that lags behind it (the second mutant above is that case).

## Iteration 2: what changed and why (kept for the record)

| Carry-forward item | What I did | Where |
|---|---|---|
| **Residency first under a fence stamped ahead was never tested.** Swapping the `fenced_at_millis` hold above `over_age` left every test green. | Added one row to the tick test: over-age (`created = T − 40 d`) with its fence `δ_clock + 1` ahead must end at `Aborting@E+1` with both obligations. Tally and counter assertions updated. | *(patched)* `crates/custodian/src/reaper/tests.rs:852-874`, `:899` |
| **The `created_at` clock guard for `Completing` never ran.** Deleting it left every test green. | Added two rows. Both carry a fence older than `W_completing` (a clock set back between Create and Complete, the reviewer's example). `created = T + 1 h` must be **held** as `stamp-ahead-of-clock`, named by `created_at_millis` on the line that names its `mpu:` key, and left exactly as seeded. `created = T + δ_clock` (the exact tick) must be **judged**, so it is rolled back. Without the guard the first would be rolled back too. | *(patched)* `reaper/tests.rs:873-874`, `:901`, `:909`, `:915-924` |
| **`knobs.rs` disagreed with itself about calibration.** `SLOWEST_OP_MILLIS` said "a bound the calibration held", `MAX_BATCH_OPS` still said "Uncalibrated … no backend to measure", and two other lines said "the assumed latency". | Reworded all four so they say the same thing: measured on single-node clusters only, inside the bound with room, and not measured on a replicated deployment. No constant changed. | *(patched)* `crates/core/src/multipart/knobs.rs:225-245` (`SLOWEST_OP_MILLIS`), `:248` (`DEADLINE_OPS`), `:251-264` (`MAX_BATCH_OPS`), `:552-553` (`KnobClamp::BatchOpsAboveDeadline`; base `:537`) |
| **T3: deployment applicability of the figures.** The source's figures came from single-node clusters. | The `SLOWEST_OP_MILLIS` doc now has a "What that does not show" paragraph: a single-node cluster on one host has no replica network hop, so the figures are a floor; they do not show 5 ms holds on a replicated cluster, which no run has measured. I also re-ran both backends this iteration (see *Calibration*), kept separate from the first attempt's verbatim output. Whether to measure a replicated topology before merge is the human's call (see *For the human at sign-off*). | `knobs.rs:240-243` *(patched)* |
| **T5: the dangling `seed_of` intra-doc link** broke `cargo doc --document-private-items` under the workspace's `broken_intra_doc_links = "deny"`. | Replaced with plain text ("keys the returned seeding batch puts"). `cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items` now exits 0. | *(patched)* `crates/metadata-conformance/src/lib.rs:1653-1657` |
| **C4 diff coverage 74.5% (floor 80%).** 81 misses: 71 in the calibration's timing loop and stress experiment (they only run against live FDB/TiKV), 10 in `reaper.rs`. | (1) Five unit tests drive `calibrate_batch_budget` and `stress_batch_experiment` over a small in-memory store that judges preconditions like a backend and logs every commit (see below). (2) The `created_at` rows above cover the 8 guard lines. (3) Removed an unreachable `let … else { return Ok(()) }` in `judge_completing`: the caller already matched `Completing`, so it now passes `fenced_at_millis` in. (4) A unit test for `plan`'s edge table covers its `_ => None` arm and `state_name`'s `Completed` arm. | `metadata-conformance/src/lib.rs:1814-2098` *(patched)*; `reaper.rs:1001-1007`, `:1110-1119` *(patched)*; `reaper/tests.rs:986-1025` *(patched)* |
| **T4 contribution: prior art for the full changed surface.** | Searched merged, closed and open PRs on `getwyrd/wyrd` (see *Prior art*). Nothing earlier adds a calibration helper, measures `SLOWEST_OP_MILLIS`, or defines a `G_orphan` constant. | — |
| **T4 batch review: 1 blocking** (the `seed_of` link). | Fixed (T5 row above). | — |
| Deferred findings (4, in `deferred-findings.json`) | Not build work per the carry-forward; untouched. | — |
| (found in self-review) `plan`'s doc said `None` means only "the last epoch"; the new edge-table test shows it is also `None` for a pair outside its table. | One doc sentence added; no code change. | *(patched)* `reaper.rs:1420-1421` |

### The calibration unit tests (new, `crates/metadata-conformance/src/lib.rs`, *(patched)* `:1814-2098`)

The store, `Recorder`, judges each precondition the way every backend must (an exact guard by
the value its key holds, `require_absent` by the key being absent), applies the batch whole or
not at all, and logs `(tag, batch)` for every commit. Its `scan_page` delegates to
`wyrd_testkit::test_double_scan_page`, the shared dev-only body other doubles use. It is a
dev-only test double (`#[cfg(test)]`), like the stubs in `tests/demonstrated_red.rs`.

- `each_batch_is_committed_once_per_run_on_a_store_of_its_own_seeded_first`: the whole commit log
  equals 5 × (`calibrate-operation-full-<run>`, operation-full) then 5 × (`calibrate-byte-full-<run>`,
  seed, then byte-full), and the returned timings carry the charged ops and bytes and 5 runs each.
- `a_batch_that_does_not_commit_fails_the_calibration`: a store already holding an earlier run's
  key answers `Conflict`, and the calibration panics rather than time it.
- `a_batch_slower_than_its_bound_fails_the_calibration`: 1 ms per commit against a zero bound
  panics with "the slowest run took".
- `an_odd_operation_budget_is_refused`.
- `the_stress_experiment_sends_twice_the_operations_once_and_asserts_nothing`: one commit, tagged
  `stress-experiment`, at twice the operations; a `Conflict` answer does not panic.

The timing test does not judge time (bound 1,000 ms per op, 40 s for the batch), so it cannot
flake on a loaded host; only the zero-bound test reads the clock, and it uses a 1 ms sleep
against a bound of zero.

### Negations run this iteration (each on the patched tree, then restored)

Restored from a saved copy each time and checked with `cmp`.

| Negation | Edit (`crates/custodian/src/reaper.rs`, `judge_completing`) | Result |
|---|---|---|
| Fence stamp-ahead hold judged before residency (the reviewer's mutant) | moved `if ahead(fenced_at_millis, now) { … }` above `if over_age(…)` | **`the_completing_arms_judge_at_their_exact_and_neighbouring_ticks` FAILED** at `reaper/tests.rs:882` (the pass tallies: `over_age_fence_ahead` held, not fenced); 48 others pass |
| Delete the `created_at` hold for `Completing` (the reviewer's mutant) | removed the `if ahead(record.created_at_millis(), now) { … }` block | **same test FAILED** at `:882` (`created_ahead` rolled back, not held) |
| Hold `created_at` one tick early | `ahead(record.created_at_millis(), now - 1)` (holds at exactly `δ_clock`) | **same test FAILED** at `:882` (`created_skewed` held, not rolled back) |

The first two are exactly the mutants the carry-forward reported as surviving. Before this
iteration's rows, both left 49/49 unit tests green.

## What the patch does

The reaper now drives a `Completing@E` session out without a client, as 0016's pseudocode spells
it (`0016:2188-2199`):

1. **Residency first.** `now - created_at > W_session` → one batch `Completing@E → Aborting@E+1`
   with `retire:bytes:s:<id>:E {session, all}` and `retire:records:s:<id>:E {seg:<g,E>}` —
   whatever the fence's age, and whatever its stamp.
2. **Then the fence's age.** `now - fenced_at_millis > W_completing` (15 min) → one batch
   `Completing@E → Open@E+1` with `retire:records:s:<id>:E {seg:<g,E>}`, parts and the charged
   attempt kept.
3. Otherwise kept as seeded.
4. **Clock guard:** a foreign-clocked `Completing` session is never judged; it is held and named
   with reason `foreign-clock`, as a foreign `Open` session is. A local-clock session whose
   `created_at` (before the ceiling) or `fenced_at_millis` (after it) is more than `δ_clock`
   ahead is held as `stamp-ahead-of-clock`.
5. **Profile guard:** unchanged pass-level check; a refused pass reaches no `Completing` session.
6. `G_orphan` (60 s) is now a named constant owned by `wyrd-custodian`, with both strict bounds
   held at compile time, and the deployed GC pass reads it.

### Files and anchors

| Change | Where |
|---|---|
| The skip being replaced: `// deferred: #1017 — the Completing judgments …` then `if !open { return Ok(()); }` | `crates/custodian/src/reaper.rs:914-920` |
| Foreign `Completing` now held (`foreign-clock`), then `judge_completing` with the matched `fenced_at_millis` | *(patched)* `crates/custodian/src/reaper.rs:969-1010` |
| `judge_completing`: one clock read; `created_at` stamp-ahead hold; `over_age` → `Arm::Ceiling`; `fenced_at_millis` stamp-ahead hold; `> w_completing_millis` → `Arm::Rollback`; else `kept` | *(patched)* `reaper.rs:1113-1147` |
| `over_age` (shared by the `Open` and `Completing` ceiling) | *(patched)* `reaper.rs:1083` |
| `W_COMPLETING_MILLIS = 15 min`, `< W_OPEN_MILLIS` asserted | *(patched)* `reaper.rs:314`, `:320` |
| `ReaperPolicy::w_completing_millis` (base struct `reaper.rs:346`) | *(patched)* `reaper.rs:414` |
| `Arm::Rollback` (`"completing-rollback"`), `Pass::rolled_back`, metric `reaper_sessions_rolled_back` | *(patched)* `reaper.rs:548`, `:569` |
| `plan()` / `Planned`: the one transition core mints per (state, arm) | *(patched)* `reaper.rs:1425-1450` |
| `fence()` generalised over `Planned` (base `reaper.rs:1247`); slot pins only for `Idle` | *(patched)* `reaper.rs:1454` |
| `lost_any` (mirror of core's private one, `crates/core/src/multipart/abort.rs:559`) | *(patched)* `reaper.rs:1562` |
| `state_name`, used by the `epoch-exhausted` hold and `emit_fenced` | *(patched)* `reaper.rs:1580` |
| `emit_fenced` logs `to` state | *(patched)* `reaper.rs:1694` |
| `SessionRecord::completing_rollback` + `CompletingRollback`, beside `completing_teardown` (base `crates/core/src/multipart/session.rs:543`, `:703`) | *(patched)* `session.rs:576`, `:755` |
| Payload-table row `(#1017, not yet built)` → names the reaper | `crates/core/src/multipart/retire.rs:721` |
| `SLOWEST_OP_MILLIS` made `pub`, value unchanged (base `knobs.rs:231`); docs as above | *(patched)* `crates/core/src/multipart/knobs.rs:248` |
| `G_ORPHAN_MILLIS = 60_000` + both strict bounds | *(patched)* `crates/custodian/src/gc.rs:334`, `:338`, `:341` |
| Deployed grace reads it (base `crates/server/src/custodian.rs:115` was `crate::cli::LEASE_TTL_MILLIS`, also 60 s); held no shorter than either lease TTL (iteration 3) and strictly above both late-write deadlines | *(patched)* `crates/server/src/custodian.rs:123`; lease floor `:129-130`; late-write bounds `:140-144` |
| Calibration: `BatchBudget`, `batch_charge`, `calibrate_batch_budget` (`:1702`), `stress_batch_experiment` (`:1791`), outside `run_all` (base `crates/metadata-conformance/src/lib.rs:1526`) | *(patched)* `crates/metadata-conformance/src/lib.rs:1576-1812` |
| Backend calibration tests, gated like the trait-contract test beside each | `crates/metadata-fdb/tests/conformance.rs`, `crates/metadata-tikv/tests/conformance.rs` (appended) |
| `wyrd-core` dev-dependency of both backends; `Cargo.lock` (2 lines) | `crates/metadata-{fdb,tikv}/Cargo.toml` |
| Docs | `docs/design/architecture/08-crosscutting-concepts.md:113` (multipart bullet), `:115` (`W_write`/`G_orphan` bullet); `docs/design/architecture/06-runtime-view.md:116` (see *Deviation*) |

### Call path (production reach)

Every deployed shape reaches the new arms through the one existing dispatch, no new entry point:
`reap_abandoned_uploads_once` (`crates/server/src/custodian.rs:476`) and the fleet / no-fleet
loops → `reaper_pass` (`crates/server/src/custodian.rs:508`) → `wyrd_custodian::reconcile_step`
(`crates/custodian/src/reconciliation.rs:148`) → `reap` → `reaper::reconcile` → `pass` → `walk` →
`visit` → *(patched)* `judge_completing` → `fence` → `wyrd_core::multipart::abort::fence_batch`.
The integration test drives exactly this through `wyrd custodian --data-dir <dir>
--reap-abandoned-uploads` as a bounded subprocess.

## Design decisions

- **Why the rollback constructor is in core.** The rollback is Complete's own release
  (`SessionRecord::fence_released`, `session.rs:656`, `pub(crate)`) plus
  `RetireObligation::attempt_segments` (`pub(super)` in `retire.rs`). Both are deliberately
  crate-private so no caller can mint an edge core does not define ("No free constructor" doc on
  `SessionRecord`). Putting `completing_rollback` beside `completing_teardown` keeps that rule:
  the reaper gets the one transition core defines, with its obligation, and builds nothing itself.
  Alternative rejected: making `fence_released` and `attempt_segments` `pub` — two visibility
  changes, but it opens exactly the free-constructor hole that doc closes.
- **Judgment order.** Ceiling before fence age (`0016:1919-1927`, pseudocode `:2191-2198`); the
  `fenced_at_millis` stamp-ahead hold is read only after the ceiling, so a fence stamped in the
  future never keeps an over-age session (now tested). `created_at` stamp-ahead is checked first,
  as for `Open` (now tested).
- **No range reads, no slot pins for `Completing`.** The fence pins only the session's exact bytes
  plus `require_absent` on each obligation key (`fence_batch`). Nothing else can move under a
  `Completing` session: no part commits outside `Open` (`0016:1030`), and Complete's own segment
  batches and flip all require the session bytes, so any of them landing turns the fence into a
  `Conflict` classified as `Moved`.
- **Obligation regardless of `segments_written`.** Because 0016's pseudocode spells the rollback
  with an unconditional `put retire:records:{seg:<g>:E}` (`0016:2197-2199`) and brief criterion D
  requires it. *Corrected in iteration 4:* earlier rounds gave a different reason, that a segment
  batch might have landed past the cursor. That is false: a segment batch moves the cursor in the
  commit that writes its records (`crates/core/src/multipart/complete.rs:204-205`), so at cursor 0
  the attempt wrote nothing and the drain is one empty read. The open question this leaves is under
  *For the human*.
- **`lost_any` duplicated, not shared.** Core's is private and takes `&impl MetadataStore`
  (not `?Sized`), so the reaper's `&dyn MetadataStore` cannot call it. Sharing it costs a 3-line
  change in `crates/core/src/multipart/abort.rs` (`pub`, `+ ?Sized`, a doc line) — a file outside
  the brief's file list. The mirror is 14 lines and names its original in its doc.
- **`emit_fenced` message** now ends "fenced an abandoned upload to {Aborting|Open}"; the prefix
  the existing `multipart_reaper.rs` test greps is kept.
- **F-wait uses a `{chunks}` obligation, not the reaper's `{session, all}`.** Under marks.rs arm
  (0), a `reclaiming` mark is a *wait* only where no record the drain keeps names the position; a
  position a kept `part:` record names is a *hold* (`Hold::ReclaimingRetained`), and the owned
  walk treats `reclaiming` as a hold always. The positions a reaper-installed `{session, all}`
  owes are all named by kept `part:` records, so a `reclaiming` mark there is a hold, never the
  wait the brief describes. The leg therefore fences the session through the reaper (one-shot 1),
  then seeds a `{chunks}` row on the same `Aborting` session (token epoch 2, part 1, attempt
  `a7…`) whose one position carries the `reclaiming` mark — the shape where arm (0) waits.
- **F idempotence, "partly drained".** Forcing a multi-pass drain of one obligation would need
  more than `STEPS_PER_PASS` (16) × ~499 records per step ≈ 8,000 seeded records. The leg instead
  asserts the drain's real schedule: after the fencing one-shot the session still stands with its
  obligations partly or wholly drained, the terminal delete never lands in the same one-shot as
  the last obligation's drain, convergence within `CONVERGE_RUNS`, one more one-shot changes
  nothing, and `mpuctl.count` is read after every one-shot and drops exactly once.
- **Test fixtures stamp progress after creation.** Parts, slots and residue leases are stamped
  `created + 1 min` (+2 min for lease expiry), so no fixture holds a part older than its session.
- **Iteration 2, `judge_completing` takes `fenced_at_millis`.** Iteration 1's caller matched
  `Completing` with `matches!` and `judge_completing` matched it again with a `let … else`
  whose `else` no caller could reach. The caller now matches once with `if let` and passes the
  stamp: one fewer branch, and the function cannot be called with a state it does not judge.

## Deviation from the brief's file list

`docs/design/architecture/06-runtime-view.md:116` said the reaper "judges only an **open** one …
and a **completed** one's tombstone window", and that a foreign upload is held "while it is open,
or completed". After this patch both sentences are false. The brief lists only
`08-crosscutting-concepts.md` for docs, but the repo's review rubric (docs currency) requires the
living architecture doc to stay true in the same PR, so I corrected those two sentences and added
one sentence describing the two `Completing` exits. No other line of that file changed.

Iteration 2 also rewords one doc line outside the brief's `knobs.rs` list, the
`KnobClamp::BatchOpsAboveDeadline` variant (base `knobs.rs:537`, "at the assumed per-operation
latency"), so the file says one thing about calibration. Doc only.

Iteration 3 touches three places outside the brief's list, each to keep a sentence true that
this patch made false, and none changes behaviour:

- `crates/server/src/cli.rs:129-131` *(patched)* (base `:129-130`), the doc of
  `RESTORE_GRACE_WINDOW_MILLIS`: "The deployed GC pass shares this derivation exactly" became
  false when the GC grace stopped being `LEASE_TTL_MILLIS`. The brief keeps every line of
  `crates/server/src/*` except the grace constant and its check out of scope; I read that as
  guarding #1016's deployed shapes, which a doc sentence does not touch. Leaving it would ship a
  false statement next to the constant the reviewer asked about.
- `crates/server/src/custodian.rs:932-935` *(patched)* (base `:913-915`), the run loop's comment
  on the grace it hands `GcContext`, for the same reason. Same file as the constant.
- `crates/server/tests/custodian_gc.rs:462-465`, the existing deployed-loop test's grace: a
  literal `60_000` whose comment named the old derivation. It now reads `G_ORPHAN_MILLIS`. It is
  a modified, not an added, test file, so the verify gate's classification is unchanged (one
  `ADDED_TEST`).

If the human prefers the brief's file list kept to the letter, the two `src/` comment edits can
be dropped without affecting any test or check; the `custodian_gc.rs` change is what binds the
deployed pass to `G_orphan` (see the iteration-3 negations).

Iteration 4 adds no new file. It extends the `06-runtime-view.md:116` sentence above with the
same caveat as `08-crosscutting-concepts.md:113` ("while it has an attempt left"; the rollback is
not progress), so the two architecture docs say the same thing.

## Red → green

The discriminator is the one added test file: `run-verify.sh --classify patch.diff` prints
`ADDED_TEST crates/server/tests/multipart_reaper_completing.rs` and no other `ADDED_TEST`. It
imports no symbol this patch adds, so it builds on the base. The file is unchanged from
iteration 1.

Re-run in iteration 4 in the cycle worktree (`cargo test -p wyrd-server --test
multipart_reaper_completing`, under `timeout 1500`), with the same result as iterations 2 and 3.
The failing lines are the same as before:

- **Green (patch applied): 8 passed, 0 failed**, both inside the full `cargo xtask ci` run and
  again on its own after the re-apply.
- **Red (every tracked change reverted with `git apply -R`, the new test file kept): 7 failed,
  1 passed** ("test result: FAILED. 1 passed; 7 failed", panics at `:607`, `:696` twice, `:754`,
  `:817`, `:932`, `:1038`). Then re-applied; `git diff HEAD` compared byte for byte with the
  saved diff (identical).

| Leg | Red on base | Where and why |
|---|---|---|
| D rollback (`stale_completing_session_rolls_back_…`) | FAILED | `:607` "rolled back to exactly Open@E+1, attempts kept" — the base skips `Completing` (`reaper.rs:914-920`) |
| D over-age, fence 1 h (`over_age_…_torn_down`) | FAILED | `:696` "straight to Aborting@E+1 …" |
| D over-age, fence 1 min (`…_with_a_recent_fence_…`) | FAILED | `:696`, same |
| D kept inside both windows | FAILED | `:754` "judged the session and kept it": records are unchanged on the base too, but the base never judges the session, so the `kept` tally the leg reads is 0 |
| E foreign clock | FAILED | `:817` no `reaper-session-held` + `foreign-clock` + `mpu:e4…` line (the base holds only `Open`) |
| F idempotence | FAILED | `:932` the reaper never fences the session, so there is no teardown to converge |
| F wait for GC | FAILED | `:1038`, same |
| H profile mismatch | **passed** | Vacuous on the base, as the brief says: the base never fences a `Completing` session. Bound by the profile negation below. |

## Refute your own test

- **(a) Genuine red? Yes.** With every tracked change reverted and only the new test file kept,
  7 of 8 legs fail (table above, re-run in iteration 4 on this round's final tree; iteration 4
  changed no code, so the negations below still apply as run). The eighth, H, cannot be red on the base
  by construction, and goes red under the "drop the profile check" negation. Each other guard has
  its own negation that turns its named leg red on the patched tree. This iteration's new unit
  rows each go red under the mutant they exist for (three negations above), including both
  mutants the carry-forward found surviving. Iteration 3's fix is a pair of compile-time checks
  plus a test that now reads `G_orphan`: the reviewer's own case (CLI TTL raised to 90 s) built
  clean on the iteration-2 tree and fails the build now; the gateway TTL likewise; and the
  "deployed pass stops reading `G_orphan`" mutant passed 17/17 with the old literal and fails
  `deployed_role_keeps_orphaned_bytes_within_the_grace_window` now (iteration-3 negation table).
- **(b) Production path? Yes.** Every leg runs the real `wyrd` binary
  (`CARGO_BIN_EXE_wyrd custodian --data-dir <dir> --reap-abandoned-uploads`) as a bounded
  subprocess over a redb store the test seeded and then closed, and reads the durable records
  back after the process exits. That is the operator one-shot,
  `reap_abandoned_uploads_once` → `reaper_pass` → `reconcile_step` (call path above). No stand-in,
  no mock store, no copy of the reaper. The unit rows call the production `pass` over the
  module's in-memory store. The calibration unit tests call the production
  `calibrate_batch_budget` and `stress_batch_experiment`; only the store is a test double, and
  it judges preconditions as a backend must. The DST rows call `reconcile_step` through the
  existing `reap` helper over the simulated-TiKV store, and the race row runs the production
  `create_session` and `complete_upload`. The `G_orphan` leg runs the deployed step plus a real
  GC pass. The iteration-3 test change is in `custodian_gc.rs`, whose legs drive the real run
  loop (`CustodianService` → `reconcile_pass`, the `GcContext` built at *(patched)*
  `custodian.rs:937-940` with `GC_GRACE_WINDOW_MILLIS`); only its grace constant changed.
- **(c) Fixture includes the fault? Yes.** The fixtures carry the thing each guard exists for: a
  fence past `W_completing` (D), an over-age session with a fence still inside `W_completing` (D),
  an over-age session whose fence is stamped past `δ_clock` ahead (unit, new), a session whose
  `created_at` is an hour ahead with a fence past `W_completing` (unit, new — without the guard it
  would be rolled back), foreign-clocked sessions whose stamps *would* be judged if the guard were
  missing (E: fence a day old, one session also 40 days old), a mismatched `mpuctl` profile
  beside sessions that would otherwise be fenced (H), a later epoch's `seg:` records the drain
  must not touch, a `reclaiming` mark on the obligation's own position (F wait), a live second
  session sharing the admission count so a double decrement shows (F), a store already holding
  an earlier run's key (calibration, new). The DST crash rows cut every read and commit at every
  quarter-millisecond across the passes, including after a commit was sent and before it was
  answered (asserted reached); the race row lands the flip *between* the reaper's read and its
  commit, and the rollback before the flip, by hooks on the real commits, not by timing luck.

## Negations (iteration 1; the judgment they edit is unchanged)

Each one edited one production line on the patched tree, ran the whole new test file (or the DST
rows), and restored the file.

| Negation | Edit | Result |
|---|---|---|
| (6′) skip the clock guard for `Completing` | `if foreign {` → `if foreign && !completing {` (`reaper.rs`, the second foreign branch) | **E FAILED**; 7 others pass |
| (15) roll back an over-age session before aborting it | `W_completing` test moved above `over_age` in `judge_completing` | **D over-age (1 h fence) FAILED**, and both F legs (their sessions are over-age, so they now roll back instead of tearing down); the recent-fence leg passes, as it should (a 1-min fence is not rollback-eligible, so it still reaches the ceiling) |
| (15′) judge fence age before residency | `if now - fenced_at <= W_completing { kept; return }` before `over_age` | **D over-age recent-fence FAILED**; 7 others pass |
| (9) delete and decrement while a `retire:` obligation stands | terminal delete's wait made dead: `if !left.is_empty() && left.is_empty()` (`retirement/sessions.rs:948-953` on base) | **both F legs FAILED** (and both D over-age legs, which check the teardown's order); D rollback, E, H, kept pass |
| (8) treat a `reclaiming` mark as a different event's mark | `Ok(mark) if mark.is_reclaiming() => Arm::Reclaiming` narrowed to marks with no event (`retirement/marks.rs:307`), so the fixture's `g:77:1` reclaiming mark takes the different-event arm | **F wait FAILED** at `:1058` "the reclaiming mark, byte for byte": the drain replaced it with its own event's mark |
| drop the profile check | both of the pass's profile reads made never to refuse (`refusal(…).filter(\|_\| false)`) | **H FAILED**; 7 others pass |
| (DST) the base's behaviour: no `Completing` arm | `if completing {` → `if completing && record.epoch() == u64::MAX {` | **all 5 DST rows FAILED** ("not settled after 6 uncut passes"; the race row finds no fence) |
| (DST) fence and obligation in two commits | session put committed alone, then a second batch puts the obligations | **both sweep rows FAILED**: "the attempt's segment is never left with no obligation naming it — Rollback exit, 1 passes cut at 4125us … a commit sent and never answered: true" (Ceiling likewise). The single-cut campaign rows passed on seed 1 — one random cut misses a 1 ms window most of the time — which is why the sweep row exists |

Iteration 2 changed `judge_completing`'s signature (the stamp is passed in) but not its
judgment, and the `if completing {` line the DST negation edits is now the `if let
SessionState::Completing { … }` at *(patched)* `reaper.rs:1001`; the same edit there (a guard
that never matches) has the same effect. I did not re-run the iteration-1 negations this round.

Negation (8) was run in the cycle worktree, not a separate scratch tree: `marks.rs` is not changed
by this patch, and the file was restored from a saved copy and the tree compared byte for byte
with `patch.diff` afterwards.

## DST rows (`crates/dst/tests/custodian.rs`, new `mod completing_reaper_rows`) — unchanged

- **Crash at every step, per exit** (`Exit::Rollback`, `Exit::Ceiling`). The store is
  `operator_abort_rows::Sent` (a commit spends one hop in transit, then runs on a task of its
  own); `madsim::time::timeout` cuts the whole run of passes, so every read and commit stops at
  the cut and only a commit already sent goes on. The span is measured uncut through the same
  store. After each cut: wait for what was sent to land, judge the store (panics on any state no
  step leaves — a segment or part left behind a fence with nothing owing it, a rolled-back part
  marked, a dropped part unmarked, an admission count other than the number of sessions), then
  restart with uncut passes and assert the exact end state: `Open@4` owing nothing, count 1; or
  the session deleted, its chunk marked, count 0.
  - `reaper_completing_{rollback,ceiling}_cut_never_strands`: one cut drawn from the seed.
  - `reaper_completing_{rollback,ceiling}_cut_reaches_every_step`: every cut across the span;
    progress never goes backwards from one cut to the next; it must see the session as seeded,
    fenced with the segment still owed, settled, (ceiling) fenced with the part still owed and
    drained-but-not-deleted, and at least one cut between a commit's send and its answer.
  - `prop_every_completing_exit_cut_never_strands` added to the committed regression replay.
- **The Complete/rollback race, both interleavings** (`reaper_completing_rollback_races_the_flip_both_interleavings`),
  over `operator_abort_rows::race_store` — the production Create plus 2 parts of
  `MAX_MAP_CHUNKS / 2 + 1` chunks, so the production Complete writes a segment batch before its
  flip. A store hook on the flip (the commit that puts the target dirent) runs one whole reaper
  pass at `fenced_at + W_completing + 1`, after asserting the reaper reads `Completing@1` past the
  segment batch with `seg:<g>:1:` non-empty.
  - *Rollback first:* the fence lands `Open@2` (attempts as read), the flip answers `Conflict`, the
    Complete answers `Refused(OperationAborted)`, no dirent and no inode (no fallback publish); the
    drain empties `seg:<g>:1:`; parts stay; count 1. A retried Complete then publishes at epoch 3
    and three more passes leave `seg:<g>:3:` and the dirent.
  - *Flip first:* the held flip lands as the reaper's fence is sent; the fence answers `Conflict`;
    the Complete answers `Published`; no obligation names `seg:<g>:1:`; over four checks across
    three more passes the segments are byte-identical to what the reaper read, the dirent stays,
    and the count equals the sessions held.
- Visibility-only edits to existing helpers so the module reuses them rather than copying:
  `reaper_rows::{counted, any_marked}`, `operator_abort_rows::{Sent (+ fields), CUT_STEP_MICROS,
  LAND_MILLIS, racer, racer_nonce, race_group, RACE_COMPLETED_AT, race_store}` → `pub(super)`.

## Calibration (`B_ops`)

Shared code: `calibrate_batch_budget` and `stress_batch_experiment` in
`crates/metadata-conformance/src/lib.rs`, outside `run_all`. The suite depends on the trait
surface only (ADR-0016), so it takes the budget as a `BatchBudget` argument and the two backend
tests pass `wyrd_core::multipart::{MAX_BATCH_OPS, MAX_BATCH_BYTES, SLOWEST_OP_MILLIS}` (a new
dev-dependency of each backend), never copies. `batch_charge` charges as `fence_cost` does
(base `crates/custodian/src/reaper.rs:1219`): every precondition, put and delete one operation;
every key, put value and expected value counted. Batch (i) is 250 `require_absent` guarded puts
of 9-byte values (500 ops, 10,250 bytes). Batch (ii) is 250 puts, 125 guarded `require_absent`
and 125 by exact value on keys seeded before the timed commit, the value bytes spread to one-byte
granularity so the batch is charged exactly 5,000,000 bytes. Both are asserted in budget and
printed before any is timed. Each of 5 runs gets a fresh store under its own tag; TiKV's
namespace and FDB's prefix carry the pid, a per-process nanosecond stamp and the tag.

**First attempt, raw output, verbatim (iteration 1; both passed on the first attempt; compile
lines and the other test binaries' lines omitted).** Host: `Linux 7.0.0-48-generic x86_64`,
single-node clusters in Docker on that host, worktree `01d4403` + the iteration-1 patch.

```
date: 2026-12-13T08:44:56Z
fdbcli: FoundationDB CLI 7.3 (v7.3.77) source version 3ea44ce1d9003ad095e408039e1f755c319c4dfb
image: foundationdb/foundationdb:7.3.77
$ cargo xtask fdb-conformance
$ cargo test -p wyrd-metadata-fdb --features fdb --test conformance
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 24.485885ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 17.08565ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 16.230767ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 14.697426ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 14.885621ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 24.485885ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 30.493333ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 35.022634ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 35.191112ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 34.584017ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 34.592223ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 35.191112ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 37.716364ms, answered Ok(Committed)
test batch_budget_calibration_against_fdb ... ok
test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.32s
(contention 3/3, scan 4/4, timeout 4/4, --lib 40/40 passed; stack torn down; exit 0)

date: 2026-12-13T08:45:41Z
images: pingcap/pd:v8.5.1, pingcap/tikv:v8.5.1
$ cargo xtask tikv-conformance
$ cargo test -p wyrd-metadata-tikv --features tikv --test conformance
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 244.294933ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 239.784759ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 223.01786ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 309.245785ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 311.291353ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 311.291353ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 422.590638ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 451.57193ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 423.337095ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 410.991715ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 395.062977ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 451.57193ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 593.995889ms, answered Ok(Committed)
test batch_budget_calibration_against_tikv ... ok
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 4.65s
(contention 3/3, scan 2/2, deadline 1/1 passed; no retry attempt was needed; stack torn down; exit 0)
```

**Iteration 2 re-run, raw output (a second set of figures, not a replacement for the first;
calibration lines only, in the order printed).** Same host, 2026-12-13, worktree `01d4403` + this
patch, run through the project's wrapper (`./engine/xtask.sh fdb-conformance`, then
`./engine/xtask.sh tikv-conformance`); images `foundationdb/foundationdb:7.3.77`,
`pingcap/pd:v8.5.1`, `pingcap/tikv:v8.5.1`. Both exit 0. The calibration code is unchanged from
iteration 1 (this round only adds unit tests and fixes a doc link in that file).

```
date: 2026-12-13T09:46:23Z
$ ./engine/xtask.sh fdb-conformance
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 19.482549ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 13.976364ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 13.717135ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 12.163639ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 12.507096ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 19.482549ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 25.587511ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 30.270335ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 31.27131ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 30.189142ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 31.383763ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 31.383763ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 32.860204ms, answered Ok(Committed)
test batch_budget_calibration_against_fdb ... ok
xtask fdb-conformance: FoundationDB passed the shared MetadataStore conformance suite and the contention properties

date: 2026-12-13T09:46:38Z
$ ./engine/xtask.sh tikv-conformance
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 245.971292ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 215.44751ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 212.311681ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 213.620758ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 214.286161ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 245.971292ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 303.574236ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 304.168024ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 309.963664ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 300.056788ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 399.540762ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 399.540762ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 571.81135ms, answered Ok(Committed)
test batch_budget_calibration_against_tikv ... ok
xtask tikv-conformance: TiKV passed the shared MetadataStore conformance suite
```

Slowest of five, iteration 2: FDB 0.019 s operation-full, 0.031 s byte-full; TiKV 0.25 s
operation-full, 0.40 s byte-full. Both inside 2.5 s, and close to the first attempt's figures.

**Result.** Both in-budget batches are inside the bound on both backends: slowest 0.45 s (TiKV,
byte-full) against 2.5 s. Per the brief, no constant changed. The "assumed, not measured"
wording on `SLOWEST_OP_MILLIS` is replaced, citing the first attempt's figures, and iteration 2
makes every other calibration sentence in `knobs.rs` agree with it and say what the figures do
not cover. The stress line is labelled as such and raises nothing. The brief's evidence rule
also has Eduard Ralph run both legs before merge and record the raw output in SUMMARY §9.

Iterations 3 and 4 did not re-run either backend: the calibration code and the backend tests are
unchanged from iteration 2. Iteration 4 changed only the `SLOWEST_OP_MILLIS` doc (the
single-range caveat) and one pointer in `MAX_BATCH_OPS`'s doc.

At Check the calibration's backend tests only compile (host-tikv). Its timing loop now also runs
at Check through the five in-memory unit tests above.

## For the human at sign-off (judgments, not missing dependencies)

None of these is build work: each is a choice the brief or 0016 leaves to a person.

1. **T3, the calibration evidence.** Confirm the first-attempt raw output under *Calibration*
   (command, backend versions, host, date, every run), or run both legs before merge and record
   the output in SUMMARY §9, as the brief asks: `./engine/xtask.sh fdb-conformance` and
   `./engine/xtask.sh tikv-conformance` (each starts its own single-node stack in Docker). The
   figures in *(patched)* `crates/core/src/multipart/knobs.rs:236-238` are the first attempt's.
2. **T3, the replicated topology.** Both calibrations ran on single-node clusters on one host.
   They show 5 ms per operation is not too small there. They say nothing about a replicated
   cluster, where each commit pays replica round trips, or about a fence whose keys span several
   TiKV regions. *(patched)* `knobs.rs:240-247` now says both. Measuring it needs a multi-node
   cluster across hosts (for example the Tier-1 FDB / TiKV jobs); a multi-node stack on this one
   host would still have no cross-host hop. Re-valuing stays #655's call. The decision: is
   single-node evidence enough before #625 relies on `B_ops`?
3. **T4, prior art.** The record is under *Prior art*, done path by path this round.
4. **Deferred: the rollback uses up a Complete attempt even at segment cursor 0.**
   - Today `completing_rollback` always keeps `attempts` charged and always installs the `{seg}`
     obligation (*(patched)* `crates/core/src/multipart/session.rs:576-581`). Complete's own
     release at cursor 0 gives the attempt back and installs nothing
     (`crates/core/src/multipart/complete.rs:1330-1337`). A client whose completer dies before
     its first segment batch is left with one of `MAX_COMPLETE_ATTEMPTS` (3, *(patched)*
     `knobs.rs:375`) fewer; after three such deaths only Abort is left.
   - My reading: a refund at cursor 0 would be safe. The durable cursor is exact
     (`complete.rs:204-205`), and the reaper's fence requires the session's exact bytes, so a
     segment batch landing after the reaper's read turns the fence into a `Conflict`. The cap
     exists to bound how many `seg:` generations one session can mint (*(patched)*
     `knobs.rs:369-374`, `0016:1479`), and a cursor-0 rollback mints none.
   - Why I did not change it: brief criterion D says the rollback's commit installs
     `retire:records:{seg:<g>:<E>}`, and 0016's normative pseudocode puts it unconditionally
     (`0016:2197-2198`). A refund contradicts both, and editing 0016 is out of scope.
   - Cost, if wanted: in `completing_rollback`, a branch on `segments_written == 0` returning the
     session at `fence_released(attempts - 1)` with no obligation (about 10 lines);
     `CompletingRollback::records` becomes an `Option`, and the reaper's `plan` hands
     `fence_batch` zero or one obligation key (about 5 lines); the cursor-0 case of the unit test
     at *(patched)* `session.rs:983-986` flips to the refund, plus a reaper unit row for cursor 0
     (about 25 lines); and a 0016 erratum. The integration test's `Completing` fixtures all seed
     cursor 2 (`crates/server/tests/multipart_reaper_completing.rs:482`, `:783-784`,
     `:847-848`), so it would not change.
5. **Deferred: an upload rolled back near its idle deadline is ended as idle on the next pass.**
   The docs now say so (iteration-4 table). Whether a rollback should count as progress (for
   example, the idle arm reading the fence's stamp) is a 0016 change and the human's call.
6. **Driver observation, not about this patch.** Round 3's Check passed every gate, and its T5 row
   said no implementation concern warranted another Do iteration. The auto-iterate still rebuilt
   for round 4 on the T3 and T4 rows alone, which the reviewer had marked NEEDS-HUMAN. If an
   auto-iterate on judgment-only §6 rows is not intended, that is an issue for
   eduralph/pdca-harness.

## Prior art (T4, re-done path by path in iteration 4)

Searched on 2026-12-13 against the worktree's full history (`main` at `01d4403`, 1,292 commits,
`origin` = `getwyrd/wyrd`) and on GitHub.

**Merged history, per changed path** (`git log --first-parent HEAD -- <path>`, the PR numbers of
the merge commits, newest first):

| Path | Merged PRs touching it | Newest | What they did, against this change |
|---|---|---|---|
| `Cargo.lock` | 132 | #1215, #1214, #1212 | dependency bumps; no overlap |
| `crates/core/src/multipart/{knobs,retire,session}.rs` | 1 each | #1144 | the split of `multipart.rs` into modules. `SLOWEST_OP_MILLIS` came in with #801 (#655's knob constants) as "assumed, not measured" and was never calibrated |
| `crates/custodian/src/gc.rs` | 28 | #1179, #1178, #1104, #1073, #1066 | consumers of the grace (#1178 is #1176's gate); no `G_orphan` constant |
| `crates/custodian/src/reaper.rs` | 3 | #1178, #1174, #1104 | #1097 (#1015) created the reaper and deferred `Completing`; #1174 (#1099) added `Completed`; no `Completing` arm |
| `crates/custodian/src/reaper/tests.rs` | 2 | #1174, #1104 | as above |
| `crates/custodian/tests/gc.rs` | 18 | #1178, #1104, #793 | no `G_orphan` boundary leg |
| `crates/dst/tests/custodian.rs` | 36 | #1178, #1177, #1174, #1138, #1103 | #1103's operator-abort rows, which this patch reuses; no `Completing` reaper row |
| `crates/metadata-conformance/src/lib.rs` | 3 | #645, #518, #489 | the trait-contract suite only; no calibration |
| `crates/metadata-{fdb,tikv}/Cargo.toml`, `crates/metadata-{fdb,tikv}/tests/conformance.rs` | 2 to 5 each | #645, #618, #535 | contract and contention tests; no calibration |
| `crates/server/src/cli.rs` | 35 | #1145, #1138, #1103 | `LEASE_TTL_MILLIS` and the restore grace; nothing on `G_orphan` |
| `crates/server/src/custodian.rs` | 11 | #1174, #1102, #1104 | the GC grace came in with #559 as `LEASE_TTL_MILLIS`; this patch moves its owner, not its value |
| `crates/server/tests/custodian_gc.rs` | 10 | #1178, #1174, #1102 | the deployed-loop grace legs this patch points at `G_ORPHAN_MILLIS` |
| `docs/design/architecture/06-runtime-view.md`, `08-crosscutting-concepts.md` | 36, 19 | #1216, #1197; #1187, #1174 | no `Completing` exit or `G_orphan` text before this patch |
| `crates/server/tests/multipart_reaper_completing.rs` | new file | — | — |

**Symbol history** (`git log --all -S<symbol> -- crates docs`): `W_COMPLETING`, `w_completing`,
`completing_rollback` and `calibrate_batch_budget` appear in no commit. `G_ORPHAN` matches one
commit, `11aa85f` (segmented maps in GC and scrub), where the match is `SEG_ORPHAN`, a test chunk
id. `SLOWEST_OP_MILLIS`: `4533549` (#801, defined) and `73891a5` (#1144, moved).
`GC_GRACE_WINDOW_MILLIS`: `342ef51` and `1ea566c` (#559, defined as `LEASE_TTL_MILLIS`), then
`818096c` (#821) and `f683dbe` (#824), both consumers.

**Closed without merging:** all 25 such PRs on `getwyrd/wyrd`, their file lists intersected with
this patch's 20 paths. 16 are dependency bumps (overlap: `Cargo.lock` only) and 6 are CI bumps
(no overlap). #400 (proposal 0007 docs) has no overlap. #336 (ADR-0040) touches
`crates/dst/tests/custodian.rs` for the statics rule, not the reaper. #647 ("segmented chunk maps
beyond one value", closed 2026-07-30) overlaps on `gc.rs`, `tests/gc.rs`,
`dst/tests/custodian.rs` and both architecture docs; its 22,092-line diff has no `G_orphan`,
`W_completing`, calibration or `Completing` reaper text (its "orphan grace" lines are GC comments
and test messages about segmented objects).

**Open PRs:** none on `getwyrd/wyrd` at the time of the search.

**PR title and body search** (GitHub PR search, every state): `calibration` finds only #802 (GC
ledger paging); `SLOWEST_OP_MILLIS`, none; `G_orphan`, only #627 (proposal 0016); `W_completing`,
#627 and #1032 (the Complete fence that stamps `fenced_at_millis`); `Completing reaper`, #1097
(defers it), #856 (restore fence, the peer), #1103 (operator abort, the peer), #1174
(`Completed`), the S3 front-door PRs (#1187, #1196, #1197, #1216) and the Complete path (#1032,
#1063). Iteration 2's `B_ops` search found only consumers of the budget (#823, #821, #812, #965).

**Result:** no earlier, competing or rejected implementation of any part of this patch.

## External dependencies

All of the brief's tokens were present on this host on 2026-12-13 (`cmake` included, which the
brief recorded as missing on 2026-12-03): Docker 29.10.2, `libfdb_c` and its headers, `fdbcli`
7.3.77, OpenSSL dev, `pkg-config`. No external dependency was missing.

The environment carries `WYRD_FDB_CLUSTER_FILE=/home/eddie/wyrd/wyrd/target/fdb-single-node/fdb.cluster`,
a path in the primary checkout where no file exists. `cargo xtask fdb-doctor` therefore reports
the cluster file missing; `cargo xtask fdb-conformance` writes and exports its own, so it was not
affected. Worth clearing from the shell profile.

## Gates run (iteration 4)

All on the worktree at base `01d4403` plus this patch, 2026-12-13.

- **`cargo xtask ci`** (the project's full gate, via `PDCA_WORKTREE=… ./engine/xtask.sh ci`,
  under `timeout 5400`), on the tree after every Rust edit of this round: exit 0, "xtask ci: all
  checks passed". Across the log: 3,166 tests passed, 0 failed, including
  `multipart_reaper_completing` (8 of 8). That covers typos, docs lint, the site render with its
  link audit, the gitlink / unsafe / blackbox guards, `cargo fmt --check`, workspace clippy with
  `-D warnings`, build, workspace tests, machete, `cargo deny` (both configs), conformance
  vectors, statics, deploy-guard, DST clippy, and DST tests under `--cfg madsim`. (A first run
  was stopped part-way, by its own process id, when I found the off-by-one citation; the run
  above started after that fix.)
- **After that run**, one prose change in `docs/design/architecture/08-crosscutting-concepts.md`
  (my own new sentence reworded: "an upload that has made no progress for nearly `W_open`"). On
  it I re-ran the gate's doc steps: `typos` clean, `lint_docs: OK`, `render_site --check`: 100
  pages, "link audit OK".
- **Red/green of the added test file:** green 8/8; red on the base (all tracked changes
  reverted, the new file kept) 7 failed, 1 passed (H, vacuous by construction). Re-applied and
  compared byte for byte with the saved diff; green 8/8 again.
- **Rustdoc, private items** (`cargo doc -p <crate> --no-deps --document-private-items`), which
  `cargo xtask ci` does not run, for the two crates whose doc comments this round edits. Both fail
  on the base already, for items this patch does not touch. I compared the sorted error messages
  on the base (during the red run) and on the patched tree: `wyrd-core` 23 and 23, `wyrd-custodian`
  63 and 63, the same messages, so the patch adds no rustdoc error. This round removed one
  intra-doc link (`Self::completing_teardown` in `session.rs`) and added none.
- **`run-verify.sh --classify patch.diff`**: one `ADDED_TEST`,
  `crates/server/tests/multipart_reaper_completing.rs`. I did not run the full `run-verify.sh`,
  because it writes a shared `../wyrd-verify` worktree outside my roots; Check runs it.
- **Not run this round**: `cargo xtask {fdb,tikv}-conformance` (calibration code unchanged since
  iteration 2); the `fdb` / `tikv` feature clippy builds (no line in those crates changed, and
  `wyrd-core`'s doc edits are linted by the workspace clippy above; Check's host-tikv row builds
  the tikv feature); and `engine/scripts/run-diff-cov.sh` (it builds in the shared `../wyrd-cov`
  worktree, outside my roots; this round has no instrumentable changed line).
- **Commit-readiness:** `cargo fmt --all -- --check` clean; `typos` clean. The target's
  pre-commit hook (`.pre-commit-config.yaml`) is a secret guard: a filename block list (no touched
  path matches) and gitleaks. `gitleaks stdin` over the whole patch: "no leaks found".
- `patch.diff` is `git diff HEAD` of the worktree with the new test file added intent-to-add;
  `git apply --check -R patch.diff` on the worktree succeeds. It touches the same 20 paths as
  round 3, and its difference from `iteration-v3/patch.diff` is comment and doc-prose lines only
  (checked with `diff` over the two patches' `+`/`-` lines). The bundle's
  `multipart_reaper_completing.rs` is byte-identical to the worktree's and unchanged since
  iteration 1.

Iteration 3's gate record (same full gate, 3,166 passed; its `wyrd-server` rustdoc comparison,
34 to 33 base error locations; and its fdb/tikv feature clippy builds, clean) is in
`iteration-v3/build-notes.md`.
