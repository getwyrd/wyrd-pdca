# Build notes — #1099: a `Completed` multipart session exits after `W_tombstone`, and the publication stamp moves to the flip

Target: `getwyrd/wyrd @ main`, base `c378fc1`. Worktree `wyrd.pdca-wt-l1`. Line numbers are
`path:line` on the patched tree unless marked *base*.

## Iteration 2 — what the carry-forward asked, and what changed

The round-1 finding (`complete.rs:1652` in v1): after a stamped flip returned, `sent_flip`
rebuilt the whole `FlipPlan::flip`, though the caller only used its `completed` bytes and
`publication`. That rebuild cloned a superseded flat chunk map (`superseded`, `complete.rs:1963`)
and serialized every retirement obligation into a `WriteBatch` that was thrown away, on every
round (landed, lost, or unknown outcome).

It was worse than the finding said. Counting `FlipPlan::flip` calls per round in v1: (1) the
preflight at `WIDEST_STAMP` in `complete.rs`, (2) the committer's own `contribution(WIDEST_STAMP)`
inside `publish_stamped`, (3) `contribution(stamp)` for the flip sent, (4) the `sent_flip` rebuild.
Only (1) and (3) are needed.

**The fix keeps the record and the answer from the one construction that built what was sent.**

- `crates/core/src/staged_publication.rs:465-477` — `StampedFlip` now carries `widest: WriteBatch`
  (the caller's contribution at `WIDEST_STAMP`, passed by value) and one hook,
  `at_flip: &mut dyn FnMut() -> (u64, WriteBatch) + Send`, that reads the stamp and returns it
  with the contribution for it. It replaces v1's `clock` + `contribution: &dyn Fn(u64)` pair.
- `crates/core/src/staged_publication.rs:500-509` — `publish_stamped` checks `widest` before any
  I/O (`:502`, so build (2) is gone), runs the segment phase, then calls `at_flip()` once (`:509`)
  and sends what it returned. The rest (one store, refusals before I/O, the re-check by
  `flip_of`, nothing awaited between the reading and the send) is unchanged.
- `crates/core/src/multipart/complete.rs:1605-1615` — the preflight flip at `WIDEST_STAMP` is kept
  (the finding said to keep it). Its `root` and `contribution` go to the committer; its record
  and answer are dropped.
- `crates/core/src/multipart/complete.rs:1635-1655` — the `at_flip` closure reads the session's
  clock, builds the flip once for that stamp, and keeps `(completed, publication)` in `sent_flip`
  (`:1641`) while handing the contribution to the committer. After the send, `Committed` answers
  that kept `publication` (`:1658`) and an unknown outcome pushes that kept pair (`:1680`). No
  rebuild after the send (build (4) is gone).

So each round now builds the flip twice, not four times: the preflight and the one sent. Neither
can go: the preflight decides every refusal before any I/O, and the stamped one is what is sent.

What stays the same: the stamp is still one reading, taken after the last segment write and
immediately before the flip's send; `sent_flip` is still `None` until the stamp is read, so an
unknown outcome from a segment batch keeps no flip; a flip that cannot be built at the stamp
still hands the committer an empty contribution, which `check_flip_fence`
(`staged_publication.rs:977-997`) refuses before anything is sent.

**Evidence for the change.** The efficiency itself has no observable effect to test (the dropped
builds touch no store and no clock). What the change does touch is *which record is kept for a
flip in doubt*, so I added a guard for that:

- `crates/core/tests/multipart_complete.rs:7326`
  `stamp_a_landed_flip_answered_unknown_is_matched_by_the_record_it_sent` — the store applies the
  flip and answers `CommitUnknownResult` (both `may_still_commit` values) while the session clock
  moves on by `W_tombstone / 4` during the commit. The Complete must answer `Published` (not
  `AlreadyCompleted`), its stamp must be the reading at the flip's send, and nothing may be sent
  after the flip. Helper `Takes::then` (`:7155`) lets the timed step end in any `OnCommit`.
- **Negation:** keep the record from a rebuild at a later clock reading
  (`sent_flip.and_then(|_| flip_at(clock()).ok())` after the send) ⇒ this test goes **red**
  ("expected Published, got Ok(AlreadyCompleted(… completed_at_millis: 3500 }))"), and so does
  `stamp_a_delayed_flip_…`. Restored, both green.

The rest of the patch is v1's, applied unchanged (`git apply` of `iteration-v1/patch.diff` on
`c378fc1`, clean). The file list is identical to v1's; only `staged_publication.rs`,
`complete.rs` and `crates/core/tests/multipart_complete.rs` differ.

## What changed, and why (whole patch)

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

- `crates/core/src/staged_publication.rs:495-512` — `publish_stamped` (crate-private). It checks
  every refusal before any I/O on the caller's contribution at `WIDEST_STAMP = u64::MAX` (`:460`),
  so no reading can make the flip longer than the one checked. Then it runs the segment phase
  (`segment_phase`, `:548`, now shared with `publish`), calls `at_flip` **once** (`:509`) for the
  stamp and the contribution built for it, re-checks the flip (`flip_of`, `:654`), and sends it
  with nothing awaited in between. `publish` (`:447`) behaves as before.
- `crates/core/src/multipart/complete.rs:1527-1532` — `complete_upload` takes the session's clock
  as `impl FnMut() -> u64 + Send` (the `write.rs` precedent). `PublishRequest` (`:1471`) drops
  `completed_at_millis` (*base* `:1474`). The root's `modified` is `None` here (`:1578`, *base*
  `:1561`), and the committer stamps it at the flip. `overwrite_modified` still orders it after a
  prior's.
- `crates/core/src/multipart/complete.rs:1599-1756` — each round builds its preflight flip at
  `WIDEST_STAMP` and, through `at_flip`, the one flip it sends; it keeps that flip's record and
  answer for the outcome (iteration 2, above). A later round after a lost flip reads the clock
  again, which is right: its stamp is the reading before *its* send.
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
`complete.rs`. Iteration 2 changes no port, API, RPC, CLI flag or persisted field (`StampedFlip`
is crate-private), so no architecture doc changes for it.

## Tests

| What | Where | Base / reverted |
|---|---|---|
| G past window → deleted, count −1, bystander kept | `crates/server/tests/multipart_reaper_tombstone.rs` `g_a_local_tombstone_past_its_window_is_deleted_and_its_slot_released` | red |
| G inside window → kept, retry `AlreadyCompleted`, every one-shot exits 0 | `g_a_local_tombstone_inside_its_window_keeps_its_record_and_answers_the_retry` | green (a guard, as the brief expects) |
| G residue walked first, then the record | `g_residue_is_walked_before_a_tombstone_past_its_window_is_deleted` | red |
| E foreign kept, held and named on every one-shot, one line | `e_a_foreign_tombstone_is_kept_held_and_named_on_every_one_shot` | red |
| E residue + obligation drain, record and count stay | `e_a_foreign_tombstones_residue_and_obligation_drain_while_its_record_stays` | red, **only** at its hold-line assertion (record and count matched after one-shot 0). Its drain half is the brief's base-green guard. |
| L deployed loop ends a tombstone past window | `l_the_deployed_loop_ends_a_tombstone_past_its_window` | red |
| Core: segment phase > W spends none of the window; retry `AlreadyCompleted` | `crates/core/tests/multipart_complete.rs` `stamp_a_segment_phase_longer_than_w_tombstone_spends_none_of_the_window` | red with the stamp reverted |
| Core: delayed flip, stamp = reading before send, window left = W − D exactly | `stamp_a_delayed_flip_is_stamped_at_its_send_and_leaves_the_window_less_the_delay` | red with the stamp reverted |
| Core (new in v2): landed flip answered unknown under a moving clock → `Published`, matched by the record it sent | `stamp_a_landed_flip_answered_unknown_is_matched_by_the_record_it_sent` (`:7326`) | red with the stamp reverted; red with the kept record rebuilt at a later reading |
| Unit: exact and neighbouring ticks of W | `crates/custodian/src/reaper/tests.rs` `the_tombstone_window_is_judged_at_its_exact_and_neighbouring_ticks` | — |
| Unit: stamp ahead > δ held, = δ judged | `a_tombstone_stamped_ahead_of_the_clock_is_held` | — |
| Unit: context's clock and `clock_source` | `the_judgment_reads_the_contexts_clock_and_clock_source` | red with a fixed clock name |
| DST: Complete/reap race on the reaper's `ManualClock` | `crates/dst/tests/custodian.rs` `reaper_tombstone_window_race_on_the_reapers_clock` | red with the stamp reverted |
| DST: crash at a seeded store call of the pass | `reaper_tombstone_terminal_crash_never_strands` | — |
| DST: crash at every store call, commit lost and landed | `reaper_tombstone_terminal_crash_reaches_both_sides` | red with the terminal delete split into two commits (v1) |

The new file is not `cfg`-gated, has `#![forbid(unsafe_code)]`, and imports nothing this slice
adds. Its helpers are copied from `multipart_reaper.rs`, `multipart_operator_expire.rs` and
`custodian_gc.rs`, not shared. It is byte-identical to v1's.

### Red → green, re-run in iteration 2, as the verify gate does it

In the worktree: the whole tracked diff saved, every tracked file checked out at `HEAD`
(`c378fc1`), the new test kept, then `cargo test -p wyrd-server --test multipart_reaper_tombstone`:
**5 of 6 failed** (both E legs, L, both G expiry legs), and `g_a_local_tombstone_inside_its_window…`
passed (the guard). Restored with `git apply`; `git diff HEAD` was byte-identical to the saved
diff. With the patch: **6 of 6 pass**.

### Negations

Re-run in iteration 2 (each applied alone, run, restored, `git diff HEAD` checked byte-identical):

| Negation | Result |
|---|---|
| Revert the stamp change (`complete_upload` reads the clock once before the fence and stamps every flip with that reading) | all three core `stamp_*` tests red; DST `reaper_tombstone_window_race_on_the_reapers_clock` red (5 seeds, panic at `crates/dst/tests/custodian.rs:9045`); the two crash rows stay green, as they should |
| Deployed input back to `Retain` (`crates/server/src/custodian.rs:809`, `tombstone: Tombstone::Retain`) | L red, alone (5 of 6 green) |
| Keep the flip-in-doubt record from a rebuild at a later clock reading (the iteration-2 guard) | `stamp_a_landed_flip_answered_unknown_…` red; `stamp_a_delayed_flip_…` red |

Recorded in v1 on the same custodian and server code (v2 does not touch it):

| Negation | Result |
|---|---|
| Walk `sidx:` for `Aborting` only (`sessions.rs:371` wrapped in `if aborting`) | G residue red (and E residue) |
| Terminal delete before `sidx:` is seen empty (terminal before the walk) | G residue red: "one-shot 0 deleted the record with `sidx:` residue left" |
| Skip the clock guard for `Completed` (`judge`'s `Foreign` arm disabled) | both E legs red |
| Skip a foreign `Completed` session wholesale in the session leg | E residue red, alone |
| Judge on a fixed clock name (`WALL_CLOCK_SOURCE`) | `the_judgment_reads_the_contexts_clock_and_clock_source` red, alone |
| Terminal delete split into ledger-first + record commits | `reaper_tombstone_terminal_crash_reaches_both_sides` red: crash at call 14 left the record with its slot released |

## Refute-your-own-test

- **(a) Genuine red? Yes.** With production reverted the new server file fails 5 of 6 legs (re-run
  this iteration); the sixth is the brief's guard. The stamp revert turns all three core `stamp_*`
  tests and the DST race row red (re-run this iteration). The iteration-2 guard goes red when the
  kept record is rebuilt at a later reading.
- **(b) Production path? Yes.** G and E run the built `wyrd` binary
  (`env!("CARGO_BIN_EXE_wyrd")`) `custodian --data-dir <dir> --reap-abandoned-uploads` over a
  real redb store: the production reaper and record-only retirement leg. L runs
  `CustodianService::run_reconstruction_until`, the deployed loop, with
  `ReaperPolicy::default()` set inside it. The core regressions call the production
  `complete_upload` over redb through the existing `Logged` wrapper, so `publish_stamped` and the
  `at_flip` closure are the real ones. The DST rows call production `complete_upload`,
  `reconcile_step` and `ReaperPolicy::default()`. Nothing is re-implemented.
- **(c) Fixture includes the fault? Yes.** G seeds the never-expiring tombstone itself (an hour
  past the window) and one with `sidx:` residue; E seeds a foreign tombstone far past any window
  with residue and a `retire:bytes:` obligation; L seeds the expired tombstone into the deployed
  loop's store; the core regressions make the segment batch take `W + 1`, hold the flip for
  `¾ W`, and (v2) land the flip while answering unknown with the clock moving `W/4` during it; the
  DST race injects fence and flip latency and a reaper pass while the flip is in flight; the
  crash rows crash at every store call, the commit both lost and landed.

## Alternatives ruled out, with their cost

Iteration 2:

- **Keep v1's `Fn(u64) -> WriteBatch` contribution and stash the record through a
  `std::sync::Mutex<Option<(Bytes, Publication)>>` captured by it.** The hook has to be `Sync`
  (it is held across awaits in a `Send` future), so a `Cell`/`RefCell` won't do; a mutex is
  about the same line count as the chosen change but adds a lock to a pure function and leaves
  build (2), the committer's second widest build, in place. The chosen `FnMut` hook (called once)
  is `Send` without a lock and removes builds (2) and (4).
- **Split `FlipPlan::flip` into a record-and-answer part and a contribution part, and rebuild only
  the first after the send.** Smaller rebuild, but still a second `Completion`, `Publication::of`
  and `metadata::encode` per round, and still builds (2). Keeping the one construction costs
  nothing extra and makes the kept record the sent record by construction, not by re-derivation.

v1 (unchanged):

- **Change `Publication::flip_contribution` from a `WriteBatch` to a stamp → batch closure**
  inside `publish`. Edits 23 uses across 4 files (20 in `crates/core/tests/segmented_publication.rs`,
  1 each in `multipart_complete.rs`, `crates/dst/tests/segmented_publication.rs`, `complete.rs`).
  Chosen instead: one crate-private `publish_stamped` beside an unchanged `publish`, 0 test edits.
- **Read the stamp in `complete.rs` after the fence and pass it into `publish`.** It still comes
  before the segment phase, since `publish` writes segments and flips in one call, so a long
  segment phase still spends the window. This keeps the cause; core regression (1) fails on it.
- **Make `publish`'s phases public and drive them from `complete.rs`.** Three new public seams
  (`prepare`, `segment_phase`, flip) instead of one crate-private function, and it would let a
  caller verify segments in one store and flip in another, which the brief rules out.
- **`StageClock` (`crates/core/src/multipart/stage.rs:340`) as the clock parameter.** Each of the
  11 `complete_upload` call sites would need a type that implements it, where a closure is one
  token (`|| at`). The closure follows `write.rs`'s `impl FnMut() -> u64`.
- **Give `Retain` the measured meaning instead of adding `Window`.** That silently changes ~60
  literals, which the brief forbids.
- **A margin on top of `W_tombstone` for flip latency.** It guards the symptom and does not bound
  the segment phase; 0016's predicate has no margin. The doc states the latency cost instead.

## Scope deviations — the human decides

These are carried forward unchanged from v1. They are also among the findings the driver holds in
`deferred-findings.json` for the human; they are not build work.

NEEDS-HUMAN scope deviation: `crates/server/tests/multipart_operator_expire.rs` is edited, beyond the brief's "nothing else in `crates/server/*`". Two of its legs conflict with this slice's own success criterion. (1) D1/D2 (`expire_authorizes_and_the_next_one_shot_ends_that_session_alone`, base `:515` and `:552`) asserted the one-shot **exits 0** over two foreign `Completed` tombstones. Leg E requires those to be held and named, and a hold fails the one-shot (as the foreign `Open` hold already does), so both status assertions now expect a non-zero exit and check the hold line (`:544`, `:587`, helper `:501`). The store assertions are unchanged. Operators of the already-landed `wyrd mpu expire` verb will see every `--reap-abandoned-uploads` exit 1 while a foreign tombstone is held, until they run the expiry. (2) D10 (`an_authorization_under_the_reapers_own_clock_ends_nothing`, base `:951`) seeded a wall-clock tombstone stamped at 1 000 ms. With the window measured, that is long expired, so the custodian rightly deletes it, and the leg would no longer test what it names. It is now stamped at seeding (`wall_now()`, `:88`, the `multipart_reaper.rs` wall-clock exemption copied) and still asserts that the authorization ends nothing. Without these edits C4-ci is red. Reject them and those two legs fail.

NEEDS-HUMAN scope deviation: `crates/server/tests/custodian_gc.rs` is edited past "only the timestamp/age". `complete_upload` lost `PublishRequest::completed_at_millis` and gained the clock argument, so the call at `:1509` changes shape (it now publishes at the loop's own instant `LOOP_NOW`, inside the window, so the partial-fleet assertions stay as they were). Two comments that still said the deployed input is `Retain` (`:53-54`, `:1449-1451`) now say `W_tombstone`.

Base-dependent fact: the brief's cited line numbers (`sessions.rs:912-935`, `reaper.rs:826-843`,
`crates/server/src/custodian.rs:590`, `:628`) are from the brief's base; on `c378fc1` (which
carries #1015 and #1019, so the Do guard — `crates/custodian/src/reaper.rs` present — is met) the
same code sits at `sessions.rs:918-940`, `reaper.rs:824-843` and `custodian.rs:726`, `:807`.
#1098's `Completing` arms and the `deferred: #1017 — the Completing judgments` note are
untouched.

## Known risk

The wall-clock legs (G inside window, and the D10 edit) read the deployment wall clock and need
their one-shots to finish within `W_tombstone` (2 min) of seeding: six one-shots, each ~0.1 s
here. `ONE_SHOT_BOUND` allows 120 s per one-shot, so a host slow enough to take 20 s per one-shot
would fail them, and the failure message names the elapsed time. The deployed-loop leg (L) and
every DST and unit row use a fixed or manual clock and cannot hit this.

## External dependencies

Both are present. `typos` is `typos-cli` (`~/.cargo/bin/typos`); run over the three files changed
this iteration, it reports nothing, and `cargo xtask ci` runs it over the tree. `docs-renderer`
imports, so `cargo xtask ci`'s docs check runs instead of warn-skipping. No
`NEEDS-HUMAN external dependency` item.

## Gate runs (iteration 2)

- `cargo fmt --all --check`: exit 0. `cargo clippy -p wyrd-core --all-targets -- -D warnings`: clean.
- `cargo test -p wyrd-core --test multipart_complete`: 88 passed (87 before the new guard).
- `cargo test -p wyrd-dst --test custodian reaper_` under `--cfg madsim`, `MADSIM_TEST_NUM=10`,
  separate target dir: 10 passed, 1 ignored (#1015's pre-existing registered
  `reaper_slot_cycle_between_the_reads_and_the_fence`, `crates/dst/tests/custodian.rs:10961`).
- `cargo xtask ci` through `./engine/xtask.sh ci` (`PDCA_WORKTREE` set), on the exact tree
  `patch.diff` holds: **`xtask ci: all checks passed`, exit 0**. It ran typos, `lint_docs`,
  `render_site --check`, the gitlink / unsafe / blackbox / statics / deploy guards, `cargo fmt
  --check`, workspace clippy, build and tests (240 `test result: ok`, 0 `FAILED`), machete,
  `cargo deny` (advisories, all-features advisories, licenses/bans/sources), and the DST tier
  (`--cfg madsim` clippy and `cargo test -p wyrd-dst` at 50 seeds). `git diff HEAD` after the
  run was byte-identical to the diff the patch was cut from.
- `patch.diff` checked to apply cleanly to `c378fc1` (`git apply --cached --check` on a scratch
  index).
- I did not run `run-verify.sh` (C4-verify): it creates a worktree beside the primary checkout,
  outside the roots I write to. I ran its red leg by hand in my worktree instead (above). Check
  runs the gate itself.

Scratch left for the harness to reclaim, under `$PDCA_SCRATCH`:
`pdca-builder-1099-madsim-target` (the separate `--cfg madsim` target dir, so DST builds don't
overwrite the normal cache), `pdca-builder-1099-neg` (diff backups and a scratch index), and
`pdca-builder-1099-ci-v2.log`.
