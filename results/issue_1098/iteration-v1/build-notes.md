# Build notes — #1098 `multipart-reaper-completing-exit`

Target: `getwyrd/wyrd @ main`, worktree base `01d4403` (main carrying #1175, #1176, #1085, #1019,
#1099). All `path:line` below are on that base unless marked *(patched)*, which means the line in
the patched tree.

## What the patch does

The reaper now drives a `Completing@E` session out without a client, as 0016's pseudocode spells
it (`0016:2188-2199`):

1. **Residency first.** `now - created_at > W_session` → one batch `Completing@E → Aborting@E+1`
   with `retire:bytes:s:<id>:E {session, all}` and `retire:records:s:<id>:E {seg:<g,E>}` —
   whatever the fence's age.
2. **Then the fence's age.** `now - fenced_at_millis > W_completing` (15 min) → one batch
   `Completing@E → Open@E+1` with `retire:records:s:<id>:E {seg:<g,E>}`, parts and the charged
   attempt kept.
3. Otherwise kept as seeded.
4. **Clock guard:** a foreign-clocked `Completing` session is never judged; it is held and named
   with reason `foreign-clock`, as a foreign `Open` session is.
5. **Profile guard:** unchanged pass-level check; a refused pass reaches no `Completing` session.
6. `G_orphan` (60 s) is now a named constant owned by `wyrd-custodian`, with both strict bounds
   held at compile time, and the deployed GC pass reads it.

### Files and anchors

| Change | Where |
|---|---|
| The skip being replaced: `// deferred: #1017 — the Completing judgments …` then `if !open { return Ok(()); }` | `crates/custodian/src/reaper.rs:914-920` |
| Foreign `Completing` now held (`foreign-clock`), then `judge_completing` | *(patched)* `crates/custodian/src/reaper.rs:966-1003` |
| `judge_completing`: one clock read; `created_at` stamp-ahead hold; `over_age` → `Arm::Ceiling`; `fenced_at_millis` stamp-ahead hold; `> w_completing_millis` → `Arm::Rollback`; else `kept` | *(patched)* `crates/custodian/src/reaper.rs:1105-1145` |
| `over_age` (shared by the `Open` and `Completing` ceiling) | *(patched)* `reaper.rs:1076` |
| `W_COMPLETING_MILLIS = 15 min`, `< W_OPEN_MILLIS` asserted | *(patched)* `reaper.rs:311`, `:317` |
| `ReaperPolicy::w_completing_millis` (base struct `reaper.rs:346`) | *(patched)* `reaper.rs:411` |
| `Arm::Rollback` (`"completing-rollback"`), `Pass::rolled_back`, metric `reaper_sessions_rolled_back` | *(patched)* `reaper.rs:545`, `:566` |
| `plan()` / `Planned`: the one transition core mints per (state, arm) | *(patched)* `reaper.rs:1406-1443` |
| `fence()` generalised over `Planned` (base `reaper.rs:1247`); slot pins only for `Idle` | *(patched)* `reaper.rs:1450` |
| `lost_any` (mirror of core's private one, `crates/core/src/multipart/abort.rs:559`) | *(patched)* `reaper.rs:1558` |
| `emit_fenced` logs `to` state (base `reaper.rs:1456`) | *(patched)* `reaper.rs:1690` |
| `SessionRecord::completing_rollback` + `CompletingRollback`, beside `completing_teardown` (base `crates/core/src/multipart/session.rs:543`, `:703`) | *(patched)* `session.rs:573`, `:752` |
| Payload-table row `(#1017, not yet built)` → names the reaper | `crates/core/src/multipart/retire.rs:721` |
| `SLOWEST_OP_MILLIS` made `pub`, value unchanged (base `knobs.rs:231`) | *(patched)* `crates/core/src/multipart/knobs.rs:240` |
| `G_ORPHAN_MILLIS = 60_000` + both strict bounds | *(patched)* `crates/custodian/src/gc.rs:334`, `:338`, `:341` |
| Deployed grace reads it (base `crates/server/src/custodian.rs:115` was `crate::cli::LEASE_TTL_MILLIS`, also 60 s) | *(patched)* `crates/server/src/custodian.rs:121`, asserts `:131-136` |
| Calibration: `BatchBudget`, `batch_charge`, `calibrate_batch_budget`, `stress_batch_experiment`, outside `run_all` (base `crates/metadata-conformance/src/lib.rs:1526`) | *(patched)* `crates/metadata-conformance/src/lib.rs` after `run_all_cap_scoped` |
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
  future never keeps an over-age session. `created_at` stamp-ahead is checked first, as for `Open`.
- **No range reads, no slot pins for `Completing`.** The fence pins only the session's exact bytes
  plus `require_absent` on each obligation key (`fence_batch`). Nothing else can move under a
  `Completing` session: no part commits outside `Open` (`0016:1030`), and Complete's own segment
  batches and flip all require the session bytes, so any of them landing turns the fence into a
  `Conflict` classified as `Moved`.
- **Obligation regardless of `segments_written`.** A segment batch whose answer the dead
  completer never saw may have landed past the cursor; the rule `completing_teardown` already keeps.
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

## Deviation from the brief's file list

`docs/design/architecture/06-runtime-view.md:116` said the reaper "judges only an **open** one …
and a **completed** one's tombstone window", and that a foreign upload is held "while it is open,
or completed". After this patch both sentences are false. The brief lists only
`08-crosscutting-concepts.md` for docs, but the repo's review rubric (docs currency) requires the
living architecture doc to stay true in the same PR, so I corrected those two sentences and added
one sentence describing the two `Completing` exits. No other line of that file changed.

## Red → green

The discriminator is the one added test file: `run-verify.sh --classify patch.diff` prints
`ADDED_TEST crates/server/tests/multipart_reaper_completing.rs` and no other `ADDED_TEST`. It
imports no symbol this patch adds, so it builds on the base.

I did not run `engine/scripts/run-verify.sh` itself: it checks the patch out into the shared
`../wyrd-verify` worktree, which is outside the roots this leaf may write, and Check runs it. The
same two legs were run in the cycle worktree instead, with the project's runner for this target
(`cargo test -p wyrd-server --test multipart_reaper_completing`, under `timeout`):

- **Green (patch applied): 8 passed, 0 failed.**
- **Red (every change reverted except the new test file, `git apply -R` of the rest of
  `patch.diff`): 7 failed, 1 passed.** Then re-applied; `git diff 01d4403` is byte-identical to
  `patch.diff`.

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

- **(a) Genuine red? Yes.** With every change reverted except the new test file, 7 of 8 legs fail
  (table above). The eighth, H, cannot be red on the base by construction, and goes red under the
  "drop the profile check" negation. Each other guard has its own negation below that turns its
  named leg red on the patched tree, so no leg passes for a reason other than the code it names.
- **(b) Production path? Yes.** Every leg runs the real `wyrd` binary
  (`CARGO_BIN_EXE_wyrd custodian --data-dir <dir> --reap-abandoned-uploads`) as a bounded
  subprocess over a redb store the test seeded and then closed, and reads the durable records
  back after the process exits. That is the operator one-shot,
  `reap_abandoned_uploads_once` → `reaper_pass` → `reconcile_step` (call path above). No stand-in,
  no mock store, no copy of the reaper. The DST rows call `reconcile_step` through the existing
  `reap` helper over the simulated-TiKV store, and the race row runs the production
  `create_session` and `complete_upload`. The `G_orphan` leg runs the deployed step plus a real
  GC pass.
- **(c) Fixture includes the fault? Yes.** The fixtures carry the thing each guard exists for: a
  fence past `W_completing` (D), an over-age session with a fence still inside `W_completing` (D),
  foreign-clocked sessions whose stamps *would* be judged if the guard were missing (E: fence a
  day old, one session also 40 days old), a mismatched `mpuctl` profile beside sessions that
  would otherwise be fenced (H), a later epoch's `seg:` records the drain must not touch, a
  `reclaiming` mark on the obligation's own position (F wait), a live second session sharing the
  admission count so a double decrement shows (F). The DST crash rows cut every read and commit
  at every quarter-millisecond across the passes, including after a commit was sent and before
  it was answered (asserted reached); the race row lands the flip *between* the reaper's read and
  its commit, and the rollback before the flip, by hooks on the real commits, not by timing luck.

## Negations

Each one edits one production line on the patched tree, runs the whole new test file (or the DST
rows), and restores the file; after all of them `git diff 01d4403` was compared byte for byte with
`patch.diff`.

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

Negation (8) was run in the cycle worktree, not a separate scratch tree: `marks.rs` is not changed
by this patch, and the file was restored from a saved copy and the tree compared byte for byte
with `patch.diff` afterwards.

## DST rows (`crates/dst/tests/custodian.rs`, new `mod completing_reaper_rows`)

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
- 50 seeds (the gate's `DST_SEEDS`): all five rows and the regression replay pass.

## Calibration (`B_ops`)

Shared code: `calibrate_batch_budget` and `stress_batch_experiment` in
`crates/metadata-conformance/src/lib.rs`, outside `run_all`. The suite depends on the trait
surface only (ADR-0016), so it takes the budget as a `BatchBudget` argument and the two backend
tests pass `wyrd_core::multipart::{MAX_BATCH_OPS, MAX_BATCH_BYTES, SLOWEST_OP_MILLIS}` (a new
dev-dependency of each backend), never copies. `batch_charge` charges as `fence_cost` does
(`crates/custodian/src/reaper.rs:1381` *(patched)*): every precondition, put and delete one
operation; every key, put value and expected value counted. Batch (i) is 250 `require_absent`
guarded puts of 9-byte values (500 ops, 10,250 bytes). Batch (ii) is 250 puts, 125 guarded
`require_absent` and 125 by exact value on keys seeded before the timed commit, the value bytes
spread to one-byte granularity so the batch is charged exactly 5,000,000 bytes. Both are asserted
in budget and printed before any is timed. Each of 5 runs gets a fresh store under its own tag;
TiKV's namespace and FDB's prefix carry the pid, a per-process nanosecond stamp and the tag.
`calibration_tests` (2 unit tests in `lib.rs`) pin the exact charges on a non-production budget.

**First attempt, raw output (both passed on the first attempt; compile lines and the other test
binaries' lines omitted).** Host: `Linux 7.0.0-48-generic x86_64`, single-node clusters in
Docker on that host, worktree `01d4403` + this patch.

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

**Result.** Both in-budget batches are inside the bound on both backends: slowest 0.45 s (TiKV,
byte-full) against 2.5 s. Per the brief, no constant changed; only the "assumed, not measured"
wording on `SLOWEST_OP_MILLIS` was replaced, citing these figures
(`crates/core/src/multipart/knobs.rs` *(patched)* `:225-243`). I kept the caveat in that doc: a
single-node cluster on one host has no replica network hop, so these figures are a floor, not a
deployment's. `MAX_BATCH_OPS`'s "**Uncalibrated.**" paragraph was left as it is, since the brief
allows replacing only the "assumed, not measured" wording; whether these figures retire that
paragraph is the human's call. The stress line is labelled as such and raises nothing.
The brief's evidence rule also has Eduard Ralph run both legs before merge and record the raw
output in SUMMARY §9.

At Check the calibration only compiles (host-tikv); I also ran `cargo clippy` on both feature
builds (`-p wyrd-metadata-fdb --features fdb --tests`, `-p wyrd-metadata-tikv --features tikv
--tests`): clean.

## External dependencies

All of the brief's tokens were present on this host on 2026-12-13 (`cmake` included, which the
brief recorded as missing on 2026-12-03): Docker 29.10.2, `libfdb_c` and its headers, `fdbcli`
7.3.77, OpenSSL dev, `pkg-config`. No NEEDS-HUMAN external dependency.

The environment carries `WYRD_FDB_CLUSTER_FILE=/home/eddie/wyrd/wyrd/target/fdb-single-node/fdb.cluster`,
a path in the primary checkout where no file exists. `cargo xtask fdb-doctor` therefore reports
the cluster file missing; `cargo xtask fdb-conformance` writes and exports its own, so it was not
affected. Worth clearing from the shell profile.

## Gates run

All on the worktree at base `01d4403` plus this patch, 2026-12-13.

- **`cargo xtask ci`** (the project's full gate, via `engine/xtask.sh ci`): exit 0, "xtask ci:
  all checks passed". That covers typos, docs lint, the site render with its link audit (100
  pages), the gitlink / unsafe / blackbox guards, `cargo fmt --check`, workspace clippy with
  `-D warnings`, build, workspace tests (3029 passed, 0 failed), machete, `cargo deny` (only
  the existing warnings about unmatched RUSTSEC-2026-0543 / ISC entries), statics, deploy-guard,
  DST clippy, and DST tests under `--cfg madsim` (131 passed, 0 failed). The first full run
  failed only on two clippy findings in new code (`manual_is_multiple_of`, `type_complexity`);
  a clippy re-run after fixing those found a third (`assertions_on_constants` in
  `crates/custodian/tests/gc.rs`). All three were fixed before this run.
- **New DST rows** at `MADSIM_TEST_NUM=50`, with `committed_regression_seeds_stay_green`: all
  pass in about 25 s.
- **Targeted suites after the last edits:** `wyrd-core` `completing_rollback` unit test 1 pass;
  `wyrd-custodian` `reaper::` 49 pass, `gc` integration 15 pass; `wyrd-server`
  `multipart_reaper_completing` 8 pass and `multipart_reaper` 13 pass;
  `wyrd-metadata-conformance` lib 4 pass.
- **Feature builds:** `cargo clippy -p wyrd-metadata-fdb --features fdb --tests` and
  `-p wyrd-metadata-tikv --features tikv --tests` with `-D warnings`: clean.
- **`cargo xtask fdb-conformance`** and **`cargo xtask tikv-conformance`**: both exit 0, figures
  under "Calibration" above.
- **`run-verify.sh --classify patch.diff`**: one `ADDED_TEST`,
  `crates/server/tests/multipart_reaper_completing.rs`. I did not run the full `run-verify.sh`
  because it writes a shared `../wyrd-verify` worktree outside the roots I was given; Check runs
  it.
- **Rustdoc** (`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` on `wyrd-core`,
  `wyrd-custodian`, `wyrd-metadata-conformance`, `wyrd-server`): fails, but on base too, and
  `cargo xtask ci` does not run it. Every error it reports in a file this patch touches sits on a
  line outside the patch's added hunks; the two in `reaper.rs` (:78, :337) are base lines :70 and
  :279, unchanged. The patch adds no new rustdoc error.
- **`cargo fmt --all`** run after the last edit; `git diff 01d4403` (with the new test added
  intent-to-add) is byte-identical to `patch.diff`.
