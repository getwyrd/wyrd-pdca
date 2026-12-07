# Build notes — #1099: a `Completed` multipart session exits after `W_tombstone`, and the publication stamp moves to the flip

Target: `getwyrd/wyrd @ main`, base `c378fc1`. Worktree `wyrd.pdca-wt-l1`. Line numbers are
`path:line` on the patched tree unless marked *base*.

## What changed, and why

### 1. One judgment, per session, on the context's clock

- `crates/custodian/src/retirement.rs:412` — `Tombstone::Window(u64)`, a new variant. It is
  additive, so the ~60 existing `Tombstone::Retain` / `Tombstone::Elapsed` literals compile
  unchanged and keep their meaning: `Retain` keeps every `Completed` session, `Elapsed` ends
  every one once nothing is owed, with no clock read (as on base).
- `crates/custodian/src/retirement.rs:417` — `Verdict { Inside, Elapsed, Foreign, Ahead }`.
- `crates/custodian/src/retirement.rs:456-482` — `Tombstone::judge(session, ours, clock)`: the
  `0016:2211` term. Only `Window` reads anything: `Foreign` when the session's `clock_source` is
  not the context's (or the context names none), `Ahead` when the stamp is more than
  `DELTA_CLOCK_MILLIS` (1 s, `crates/custodian/src/gc.rs:231`) past the reading, `Elapsed` when
  `now − completed_at > W` (strict, as 0016 writes it), else `Inside`.
- `crates/custodian/src/retirement/sessions.rs:938-946` (*base* `:928`, which compared
  `ctx.tombstone == Tombstone::Retain`) — the terminal delete now asks `judge` and goes on only
  on `Elapsed` (or an operator authorization of a foreign session, unchanged). The order is
  unchanged: the owned `sidx:` walk (`:371`) and the obligations check (`:948-955`) still come
  before the delete.

The reaper and the terminal delete share this one function, so the session the reaper names
held is exactly the session the leg keeps.

### 2. The knob and the deployed input

- `crates/custodian/src/reaper.rs:249` — `W_TOMBSTONE_MILLIS = 2 min` (the round-1 sign-off
  value). Its doc (`:218-248`) says when the window starts (the stamp the flip carries, read after
  the last segment write), what the flip's latency costs (TiKV `WYRD_TIKV_OPERATION_TIMEOUT_MS`
  50 s, FDB `WYRD_FDB_TRANSACTION_TIMEOUT_MS` 10 s, redb none; a deadline ≥ `W_tombstone`
  leaves no retry window; X33 `0016:2572`), and the throughput ceiling corrected for the loop
  interval and the drain: 120 s + 30 s interval = 150 s a slot, so `MAX_SESSIONS` (46) allows
  about 46 completions per 150 s, ~18/min.
- `crates/custodian/src/reaper.rs:257` — `const _: () = assert!(W_TOMBSTONE_MILLIS < W_OPEN_MILLIS);`
- `crates/custodian/src/reaper.rs:364` — `ReaperPolicy::default()` now carries
  `Tombstone::Window(W_TOMBSTONE_MILLIS)` (*base* `:316`, `Tombstone::Retain`).
- `crates/server/src/custodian.rs:809` (*base* `:807`) — the expression `policy.tombstone()` is
  unchanged; only its comment (`:805-808`) and the one at `:724-728` changed. The one-shot
  (`:487`) already reads `ReaperPolicy::default()`, so both the deployed loop and
  `--reap-abandoned-uploads` get the window through the policy with no wiring change.

### 3. Held and named

- `crates/custodian/src/reaper.rs:881-887` — `visit` (`:857`): a `Completed` session goes to
  `tombstone()` (`:985`) whatever its clock. That names a foreign, unauthorized one held with
  reason `foreign-clock` (the line carries `reaper-session-held`, `foreign-clock` and
  `mpu:<id>`), and one stamped ahead with `stamp-ahead-of-clock` on `completed_at_millis`. A
  hold makes the pass `Blocked` and the one-shot exit non-zero, as an `Open` foreign hold already
  does. A foreign session that an operator authorized is not held: #1019's expiry ends it.
- The foreign `Open` hold (*base* `:824-843`) is unchanged.

### 4. The publication stamp, taken at the flip

- `crates/core/src/staged_publication.rs:493-515` — `publish_stamped` (crate-private). It checks
  every refusal before any I/O at `WIDEST_STAMP = u64::MAX` (`:460`), so no reading can make the
  flip longer than the one checked. Then it runs the segment phase (`:549`, now shared with
  `publish`), reads the clock **once** (`:510`), rebuilds and re-checks the flip for that stamp
  (`flip_of`, `:655`), and sends it with nothing awaited in between. `publish` (`:447`) behaves
  as before.
- `crates/core/src/multipart/complete.rs:1527-1532` — `complete_upload` takes the session's clock
  as `impl FnMut() -> u64 + Send` (the `write.rs` precedent). `PublishRequest` (`:1471`) drops
  `completed_at_millis` (*base* `:1474`). The root's `modified` is `None` here (`:1578`, *base*
  `:1561`), and the committer stamps it at the flip. `overwrite_modified` still orders it after a
  prior's (`staged_publication.rs:1025`).
- `crates/core/src/multipart/complete.rs:1604-1660` — each round builds its flip through
  `flip_at(stamp)`. The flip the recovery path keeps for an unknown outcome is rebuilt at the
  stamp actually sent (`sent_flip`), so a flip that landed unreported is matched by its exact
  bytes. A later round after a lost flip reads the clock again, which is right: its stamp is the
  reading before *its* send.
- Callers keep their old stamp as a closure (`|| COMPLETED_AT`, `|| 3_000`, `|| at`):
  `crates/core/tests/multipart_complete.rs`, `multipart_complete_value_ceiling.rs`,
  `crates/custodian/src/rebalance.rs` (test module), `crates/custodian/tests/{move_destination_marks,
  multipart_retirement_drain, multipart_retirement_marks, multipart_session_terminal}.rs`,
  `crates/dst/tests/custodian.rs` (`complete`), `crates/server/tests/custodian_gc.rs:1509`.
  `complete_upload` has no production caller yet (#670).

### 5. Docs

`docs/design/architecture/05-building-block-view.md:246` and `:254` (the window, and when the
publication time is read), `06-runtime-view.md:92` (the window, when it starts, the flip latency
and the deadlines, the holds) and `:94` (the reaper judges a completed one's window too; the
publication stamp joins the ahead-of-clock hold), `08-crosscutting-concepts.md:113` (the window,
the latency cost, the throughput ceiling, the holds). Module docs updated in `reaper.rs`,
`retirement.rs`, `retirement/sessions.rs`, `reconstruction.rs`, `staged_publication.rs` and
`complete.rs`.

## Tests

| What | Where | Base / reverted |
|---|---|---|
| G past window → deleted, count −1, bystander kept | `crates/server/tests/multipart_reaper_tombstone.rs` `g_a_local_tombstone_past_its_window_is_deleted_and_its_slot_released` | red |
| G inside window → kept, retry `AlreadyCompleted`, every one-shot exits 0 | `g_a_local_tombstone_inside_its_window_keeps_its_record_and_answers_the_retry` | green (a guard, as the brief expects) |
| G residue walked first, then the record | `g_residue_is_walked_before_a_tombstone_past_its_window_is_deleted` | red |
| E foreign kept, held and named on every one-shot, one line | `e_a_foreign_tombstone_is_kept_held_and_named_on_every_one_shot` | red |
| E residue + obligation drain, record and count stay | `e_a_foreign_tombstones_residue_and_obligation_drain_while_its_record_stays` | red, **only** at its hold-line assertion (record and count matched after one-shot 0; checked). Its drain half is the brief's base-green guard. |
| L deployed loop ends a tombstone past window | `l_the_deployed_loop_ends_a_tombstone_past_its_window` | red |
| Core: segment phase > W spends none of the window; retry `AlreadyCompleted` | `crates/core/tests/multipart_complete.rs` `stamp_a_segment_phase_longer_than_w_tombstone_spends_none_of_the_window` | red with the stamp reverted |
| Core: delayed flip, stamp = reading before send, window left = W − D exactly | `stamp_a_delayed_flip_is_stamped_at_its_send_and_leaves_the_window_less_the_delay` | red with the stamp reverted |
| Unit: exact and neighbouring ticks of W | `crates/custodian/src/reaper/tests.rs` `the_tombstone_window_is_judged_at_its_exact_and_neighbouring_ticks` | — |
| Unit: stamp ahead > δ held, = δ judged | `a_tombstone_stamped_ahead_of_the_clock_is_held` | — |
| Unit: context's clock and `clock_source` | `the_judgment_reads_the_contexts_clock_and_clock_source` | red with a fixed clock name |
| DST: Complete/reap race on the reaper's `ManualClock` | `crates/dst/tests/custodian.rs` `reaper_tombstone_window_race_on_the_reapers_clock` | red with the stamp reverted |
| DST: crash at a seeded store call of the pass | `reaper_tombstone_terminal_crash_never_strands` | — |
| DST: crash at every store call, commit lost and landed | `reaper_tombstone_terminal_crash_reaches_both_sides` | red with the terminal delete split into two commits |

The new file is not `cfg`-gated, has `#![forbid(unsafe_code)]`, and imports nothing this slice
adds. It compiles and runs against base production (the red leg below). Its helpers are copied
from `multipart_reaper.rs`, `multipart_operator_expire.rs` and `custodian_gc.rs`, not shared.

### Red → green, as the verify gate does it

In the worktree: every tracked change reverted (`git checkout HEAD -- <22 tracked files>`), the
new test kept, then `cargo test -p wyrd-server --test multipart_reaper_tombstone`: **5 of 6
failed**, and `g_a_local_tombstone_inside_its_window…` passed (the guard). Restored with
`git apply`, and `git diff HEAD` was byte-identical to `patch.diff`. With the patch, all 6 pass.

### Negations from the brief (each applied alone, run, then restored)

| Negation | Result |
|---|---|
| Revert the stamp change (read the clock once at the start of `complete_upload`) | both core regressions red; DST race row red — first at "the tombstone survives a reap 108084 ms after the flip's send" (fence 17 s, flip 97.5 s) |
| Deployed input back to `Retain` (`crates/server/src/custodian.rs:809`) | L red, alone |
| Walk `sidx:` for `Aborting` only (`sessions.rs:371` wrapped in `if aborting`) | G residue red (and E residue) |
| Terminal delete before `sidx:` is seen empty (terminal before the walk) | G residue red: "one-shot 0 deleted the record with `sidx:` residue left" |
| Skip the clock guard for `Completed` (`judge`'s `Foreign` arm disabled) | both E legs red |
| Skip a foreign `Completed` session wholesale in the session leg | E residue red, alone |
| Judge on a fixed clock name (`WALL_CLOCK_SOURCE`) | `the_judgment_reads_the_contexts_clock_and_clock_source` red, alone |
| (extra) Terminal delete split into ledger-first + record commits | `reaper_tombstone_terminal_crash_reaches_both_sides` red: crash at call 14 left the record with its slot released |

## Refute-your-own-test

- **(a) Genuine red? Yes.** With production reverted the new file fails 5 of 6 legs (above); the
  sixth is the brief's guard. Each brief negation turns its named test red (table above).
- **(b) Production path? Yes.** G and E run the built `wyrd` binary
  (`env!("CARGO_BIN_EXE_wyrd")`) `custodian --data-dir <dir> --reap-abandoned-uploads` over a
  real redb store: the production reaper and record-only retirement leg. L runs
  `CustodianService::run_reconstruction_until`, the deployed loop, with
  `ReaperPolicy::default()` set inside it. The core regressions call the production
  `complete_upload` over redb through the existing `Logged` wrapper. The DST rows call
  production `complete_upload`, `reconcile_step` and `ReaperPolicy::default()`. Nothing is
  re-implemented.
- **(c) Fixture includes the fault? Yes.** G seeds the never-expiring tombstone itself (an hour
  past the window) and one with `sidx:` residue; E seeds a foreign tombstone far past any window
  with residue and a `retire:bytes:` obligation; L seeds the expired tombstone into the deployed
  loop's store; the core regressions make the segment batch take `W + 1` and hold the flip for
  `¾ W`; the DST race injects fence and flip latency and a reaper pass while the flip is in
  flight; the crash rows crash at every store call, the commit both lost and landed.

## Alternatives ruled out, with their cost

- **Change `Publication::flip_contribution` from a `WriteBatch` to a stamp → batch closure**
  inside `publish`. Edits 23 uses across 4 files (20 in `crates/core/tests/segmented_publication.rs`,
  1 each in `multipart_complete.rs`, `crates/dst/tests/segmented_publication.rs`, `complete.rs`).
  Chosen instead: one crate-private `publish_stamped` beside an unchanged `publish`, 0 test edits.
- **Read the stamp in `complete.rs` after the fence and pass it into `publish`.** It still comes
  before the segment phase, since `publish` writes segments and flips in one call, so a long
  segment phase still spends the window. This keeps the cause; core regression (1) fails on it.
- **Make `publish`'s phases public and drive them from `complete.rs`.** Three new public seams
  (`prepare`, `segment_phase`, flip) instead of one crate-private function.
- **`StageClock` (`crates/core/src/multipart/stage.rs:340`) as the clock parameter.** Each of the
  11 `complete_upload` call sites would need a type that implements it, where a closure is one
  token (`|| at`). The closure follows `write.rs`'s `impl FnMut() -> u64`.
- **Give `Retain` the measured meaning instead of adding `Window`.** That silently changes ~60
  literals, which the brief forbids.
- **A margin on top of `W_tombstone` for flip latency.** It guards the symptom and does not bound
  the segment phase; 0016's predicate has no margin. The doc states the latency cost instead.

## Scope deviations — the human decides

NEEDS-HUMAN scope deviation: `crates/server/tests/multipart_operator_expire.rs` is edited, beyond the brief's "nothing else in `crates/server/*`". Two of its legs conflict with this slice's own success criterion. (1) D1/D2 (`expire_authorizes_and_the_next_one_shot_ends_that_session_alone`, base `:515` and `:552`) asserted the one-shot **exits 0** over two foreign `Completed` tombstones. Leg E requires those to be held and named, and a hold fails the one-shot (as the foreign `Open` hold already does), so both status assertions now expect a non-zero exit and check the hold line (`:544`, `:587`, helper `:501`). The store assertions are unchanged. (2) D10 (`an_authorization_under_the_reapers_own_clock_ends_nothing`, base `:951`) seeded a wall-clock tombstone stamped at 1 000 ms. With the window measured, that is long expired, so the custodian rightly deletes it, and the leg would no longer test what it names. It is now stamped at seeding (`wall_now()`, `:88`, the `multipart_reaper.rs` wall-clock exemption copied) and still asserts that the authorization ends nothing. Without these edits C4-ci is red. Reject them and those two legs fail.

NEEDS-HUMAN scope deviation: `crates/server/tests/custodian_gc.rs` is edited past "only the timestamp/age". `complete_upload` lost `PublishRequest::completed_at_millis` and gained the clock argument, so the call at `:1509` changes shape (it now publishes at the loop's own instant `LOOP_NOW`, inside the window, so the partial-fleet assertions stay as they were). Two comments that still said the deployed input is `Retain` (`:53-54`, `:1449-1451`) now say `W_tombstone`.

Base-dependent fact: the brief's cited line numbers (`sessions.rs:912-935`, `reaper.rs:826-843`, `crates/server/src/custodian.rs:590`, `:628`) are from the brief's base; on `c378fc1` the same code sits at `sessions.rs:918-940`, `reaper.rs:824-843` and `custodian.rs:726`, `:807`. #1098's `Completing` arms and the `deferred: #1017 — the Completing judgments` note are untouched.

## Known risk

The wall-clock legs (G inside window, and the D10 edit) read the deployment wall clock and need
their one-shots to finish within `W_tombstone` (2 min) of seeding: six one-shots, each ~0.1 s
here. `ONE_SHOT_BOUND` allows 120 s per one-shot, so a host slow enough to take 20 s per one-shot
would fail them, and the failure message names the elapsed time. The deployed-loop leg (L) and
every DST and unit row use a fixed or manual clock and cannot hit this.

## External dependencies

Both are present. `typos` is `typos-cli 1.48.0` (`~/.cargo/bin/typos`); run over every changed
file, it reports nothing. `docs-renderer` (`markdown_it` 3.0.0, `yaml` 6.0.3) imports, so
`cargo xtask ci`'s docs check runs instead of warn-skipping. No `NEEDS-HUMAN external dependency`
item.

## Gate runs

- `cargo xtask ci` through `./engine/xtask.sh ci` (`PDCA_WORKTREE` set), on the exact tree
  `patch.diff` holds: **`xtask ci: all checks passed`, exit 0**, including typos, `lint_docs`,
  `render_site --check` (link audit OK), the guards, clippy, every test, and the DST tier at
  50 seeds. An earlier run failed only at clippy's `doc_lazy_continuation` on a `3a.` list item
  in `reaper.rs`'s module doc, which is fixed (the item is now a paragraph of step 3).
- `cargo test -p wyrd-dst` under `--cfg madsim`, `MADSIM_TEST_NUM=5`: all green; the three new
  rows also at 10 seeds.
- `cargo fmt --all --check` and `cargo clippy --workspace --all-targets -- -D warnings` clean;
  `cargo clippy -p wyrd-dst --all-targets` under `--cfg madsim` clean.
- I did not run `run-verify.sh` (C4-verify): it creates a worktree beside the primary checkout,
  outside the roots I write to. I ran its red leg by hand in my worktree instead (above). Check
  runs the gate itself.

Scratch left for the harness to reclaim: `$PDCA_SCRATCH/pdca-builder-1099-madsim-target` (3.6 GB,
a separate `--cfg madsim` target dir, so DST builds didn't overwrite the normal build cache) and
`$PDCA_SCRATCH/pdca-builder-1099-neg` (diff backups and the negation swap script).
