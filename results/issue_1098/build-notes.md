# Build notes — #1098 `multipart-reaper-completing-exit` (iteration 6)

Target: `getwyrd/wyrd @ main`, worktree base `01d4403` (main carrying #1175, #1176, #1085, #1019,
#1099). All `path:line` below are on that base unless marked *(patched)*, which means the line in
this round's patched tree.

This is the sixth build. It starts from the fifth attempt's patch (`iteration-v5/patch.diff`),
which applied cleanly to `01d4403`. I read that patch and its build notes because the
carry-forward points at them (`brief.md:446`); I read no other cycle. Every code line, test and
constant of round 5 is kept. **This round changes comments only, in three test files**, one of
them new to the patch (`crates/custodian/tests/gc_mark_sweep.rs`). No production line, test
assertion or constant changed.

## Iteration 6: what changed and why

The round-5 carry-forward (`brief.md:444-447`) names two items.

| Carry-forward item | What I did | Where |
|---|---|---|
| **"The claim that a test pins the deployed GC grace to `G_orphan` is false."** The reviewer set `crates/server/src/custodian.rs:123` back to `crate::cli::LEASE_TTL_MILLIS`: it built, and all 17 `custodian_gc` tests passed, because both constants are 60 000. | Agreed: the two server legs (`within_grace`, `at_boundary`) drive the deployed loop at `G_orphan`'s **value**, so they bind the deployed grace's value, not which constant it names. Reworded the comment to say exactly that: the legs pin the value; that the loop reads `G_orphan` holds by construction at the constant's definition in `crates/server/src/custodian.rs`; while `LEASE_TTL_MILLIS` is also 60 s no test can tell the two apart; the value is pinned in `wyrd-custodian`'s boundary leg. `GRACE_MILLIS` still reads `G_ORPHAN_MILLIS` (see below for why). | *(patched)* `crates/server/tests/custodian_gc.rs:462-469` (round 5: `:462-465`) |
| Same item, the other comment: the `G_orphan` boundary leg's doc said it "pins the value that runs, not a copy of it" and that the deployed loop's honouring "is pinned on that side". | Reworded: this leg pins `G_orphan`'s value (60 s) and the tick it sets; that the deployed pass hands GC this constant holds by construction (`custodian.rs` defines `GC_GRACE_WINDOW_MILLIS` as `G_ORPHAN_MILLIS`), not by a test; the server legs pin only the value. The value pin the reviewer cites is unchanged, now two lines further down. | *(patched)* `crates/custodian/tests/gc.rs:1823-1832`; value pin `:1848-1851` (round 5: `:1846-1848`) |
| Same item: two stale comments in `crates/custodian/tests/gc_mark_sweep.rs` said `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`. | Both now say `GC_GRACE_WINDOW_MILLIS` = `gc::G_ORPHAN_MILLIS`. The file's `GRACE` stays the literal `60_000`, as the file's header says it pins its constants by number. | `crates/custodian/tests/gc_mark_sweep.rs:15-17`, `:102-105` (base lines; the comment blocks keep their line counts) |
| Same item, in my own notes: round 3's notes said the `custodian_gc.rs` change "binds the deployed pass to `G_orphan`" and that the two legs "pin that the deployed loop honours `G_orphan` at both ticks". That overstated the same thing. | Corrected where it is carried forward below (*Iteration 3* table, *Deviation*), with the reviewer's mutant as the evidence. Round 3's negations still stand as run: they show the legs catch a deployed grace whose **value** drifts from `G_orphan`'s (e.g. `G_orphan` raised to 61 000 while the deployed pass reads the 60 000 TTL), which is what they bind. | below |
| **T3: "Choose the supported network-latency envelope or #655 budget revaluation, and confirm the retained raw measurements."** | No code or constant change, and no new measurement. This is a choice the brief gives to the human and #655, not to Do: "`W_ref`, `B_bytes`, `B_ops` … are #655's single value set, consumed unchanged" (`brief.md:210-211`) and "If it is over the bound, change no constant and raise a §6 item: re-valuing is #655's value set and the human's call" (`brief.md:315-318`). The source already states the measured envelope and says the choice is #655's (*(patched)* `crates/core/src/multipart/knobs.rs:258-263`, `:278-282`). The raw measurements are kept verbatim below (round 5's replicated runs, round 1's single-node runs); Check cannot read this file, so confirming them is the human's. It is item 1 of *For the human*. | — |

**Why `GRACE_MILLIS` still reads `G_ORPHAN_MILLIS` rather than going back to the literal
`60_000`.** Both give the same result today. Reading the constant means a future change to
`G_orphan` moves the server legs with it, and they then fail if the deployed pass is not moved
too (round 3's second negation: deployed pass on the 60 000 TTL, `G_orphan` at 61 000,
`deployed_role_keeps_orphaned_bytes_within_the_grace_window` fails). With the literal, that
mutant passes all 17 legs (round 3's third negation). The comment now claims only that.

**Why no test can close the reviewer's gap.** The mutant is a source-level change between two
constants of equal value. A test sees values only, so any check (a test or a `const` assert of
`GC_GRACE_WINDOW_MILLIS == G_ORPHAN_MILLIS`) passes on both sides of it while the values match.
That is why the carry-forward asks for a claims fix, and why this round adds no assert: it would
be a second value check, not the symbol check the old comments implied.

**What I did not do about T3, and why.**
- *Change `SLOWEST_OP_MILLIS` or `MAX_BATCH_OPS`, or write a "supported envelope" into the source
  as a decision.* Both are #655's (above). The source states what was measured and where 5 ms
  holds; turning that into the supported envelope is the choice the item asks a person to make.
- *Run the calibration again.* Round 5 answered round 4's T3 by measuring replicated stacks, and
  this round's T3 is the decision those figures leave. Another run on the same host adds figures,
  not a decision. The calibration code is unchanged since iteration 2.
- *Declare a multi-host cluster as a missing external dependency.* The brief's binding criterion
  needs only the base toolchain, and its calibration leg asks for the single-node `cargo xtask`
  runs, which ran in round 1 with every listed dependency present. With `dependency_halt = true`
  (`pdca.toml:251` in wyrd-pdca) a marker would send this round to sign-off with no review of its
  changes, and would say the patch cannot be verified, which is false. Same reasoning as rounds 4
  and 5.

## For the human at sign-off (judgments, not missing dependencies)

None of these is build work: each is a choice the brief or 0016 leaves to a person.

1. **T3: choose the network envelope for `B_ops`, or re-value it in #655.** Measured in round 5
   (raw output under *Replicated calibration*): on the repo's replicated TiKV stack the in-budget
   operation-full batch took 2.16 s at a 1.5 ms client round trip and **2.66 s at 2 ms**;
   FoundationDB stayed inside up to 8 ms (2.40 s) and went over at 10 ms (2.94 s). Splitting the
   batch over five TiKV regions made no difference. The network was emulated on one host
   (`tc netem`), not real hosts. The source says the same (*(patched)*
   `crates/core/src/multipart/knobs.rs:243-263`). Per the brief no constant changed. The options:
   - accept `SLOWEST_OP_MILLIS = 5` with a stated network bound (FDB ≤ ~8 ms, TiKV ≤ ~1.5 ms from
     the custodian to the metadata cluster), which rules out TiKV across availability zones that
     are 2 ms apart;
   - re-value it in #655's value set (the operation-full batch measured 5.3 ms per operation on
     TiKV at 2 ms and 11.5 ms at 5 ms, against 5 ms assumed); or
   - measure on real hosts first (the Tier-1 FDB / TiKV jobs).
   Issue #1098's milestone ("0.1 Alpha", per the tracker record in this bundle's `notes.json`)
   follows the FDB go/no-go (#442), the default's flip to FDB, and TiKV development standing down
   (#443). If that holds, the FDB column, with room up to ~8 ms, is the one production relies on.
2. **T3, confirm the retained raw measurements.** The first attempt's raw output (single node,
   the `cargo xtask` legs) is kept verbatim under *Calibration (`B_ops`)*, and round 5's
   replicated runs under *Replicated calibration → Raw output, verbatim*. The brief still has you
   run both single-node legs before merge and record the output in §9:
   `./engine/xtask.sh fdb-conformance` and `./engine/xtask.sh tikv-conformance`. The commands
   for the replicated rows are under *Replicated calibration → Method*.
3. **T4, prior art.** The record from round 4 is under *Prior art* (path by path, all 20 paths;
   this round adds `crates/custodian/tests/gc_mark_sweep.rs`, a comment-only edit).
4. **Deferred: the rollback uses up a Complete attempt even at segment cursor 0.** Unchanged from
   round 5; analysis and cost under *Carried forward → For the human (round 5)* item 4.
5. **Deferred: an upload rolled back near its idle deadline is ended as idle on the next pass.**
   Unchanged; the docs say so (round 4). Whether a rollback should count as progress is a 0016
   change and your call.
6. **Deferred: the patch edits lines outside the brief's `crates/server/src/*` allowance**
   (`cli.rs:129-131` and `custodian.rs:933-935`, both doc comments). Reason and the drop-in
   alternative under *Deviation from the brief's file list*. This round adds one more file outside
   the brief's list, `crates/custodian/tests/gc_mark_sweep.rs`, comment-only, because the
   carry-forward asked for it.
7. **Driver observation, not about this patch** (an issue for eduralph/pdca-harness if
   unintended). Rounds 3, 4 and 5 were each rebuilt with T3 as a carry-forward item, and round 6
   is too. T3 is a row the reviewer marks for a human decision, and the brief says Do must not
   make it. Do has no channel to send a measured, non-dependency §6 item: the only line the
   assembler lifts from build notes into §6 is the `NEEDS-HUMAN external dependency:` marker.

## Red → green (iteration 6)

The discriminator is the one added test file, `crates/server/tests/multipart_reaper_completing.rs`.
It imports no symbol this patch adds, so it builds on the base. It is byte-identical to round 5's
(and the bundle's copy is byte-identical to the worktree's).

- **Red.** On this round's tree: saved `git diff HEAD` (every tracked change), `git apply -R` it,
  leaving only the new test file, and ran `timeout 1800 cargo test -p wyrd-server --test
  multipart_reaper_completing` (rustc 1.96.0): **"test result: FAILED. 1 passed; 7 failed"**.
  Panics at `:1038` (F wait for GC), `:932` (F idempotence), `:696` twice (both D over-age legs),
  `:607` (D rollback), `:754` (D kept: the base never judges the session, so the `kept` tally is
  0), `:817` (E: no `reaper-session-held` + `foreign-clock` + `mpu:` line). Same legs and lines as
  rounds 4 and 5. The one that passes is H
  (`profile_mismatch_rolls_back_and_fences_no_completing_session`), vacuous on the base by
  construction, as the brief says (`brief.md:128`), and bound by the profile negation (iteration-1
  table). Then `git apply` again; the new `git diff HEAD` compared byte for byte with the saved
  one: identical.
- **Green.** **8 passed, 0 failed**, inside the full `cargo xtask ci` run on the re-applied tree
  (*Gates run*), at `crates/server/tests/multipart_reaper_completing.rs` in the workspace test
  step.

## Refute your own test

- **(a) Genuine red? Yes.** Re-run this round, above: with every tracked change reverted, 7 of 8
  legs fail. The eighth, H, cannot be red on the base by construction (the base never fences a
  `Completing` session, so there is nothing for the profile guard to stop) and goes red under the
  "drop the profile check" negation (iteration-1 table). This round's own change is comment text,
  which no test can bind; the reviewer's mutant (deployed grace back on `LEASE_TTL_MILLIS`)
  surviving every test is exactly what the reworded comments now say.
- **(b) Production path? Yes.** Every leg runs the real `wyrd` binary
  (`CARGO_BIN_EXE_wyrd custodian --data-dir <dir> --reap-abandoned-uploads`) as a bounded
  subprocess over a redb store the test seeded and closed, and reads the durable records back
  after the process exits: `reap_abandoned_uploads_once` → `reaper_pass` → `reconcile_step` →
  `judge_completing` → `fence` → `wyrd_core::multipart::abort::fence_batch` (call path below). No
  stand-in.
- **(c) Fixture includes the fault? Yes.** The fixtures carry what each guard exists for: a fence
  past `W_completing` (D), an over-age session with a fence still inside `W_completing` (D), a
  foreign-clocked session whose stamps would be judged without the guard (E), a mismatched
  `mpuctl` profile beside sessions that would otherwise be fenced (H), a later epoch's `seg:`
  records the drain must not touch, a `reclaiming` mark on the obligation's own position (F
  wait), a second live session sharing the admission count so a double decrement shows (F). The
  unit rows add the fence stamped ahead on an over-age session and `created_at` an hour ahead.

## Gates run (iteration 6)

All on the worktree at base `01d4403` plus this patch, 2026-12-13.

- **`cargo xtask ci`**, the project's full gate (`PDCA_WORKTREE=… ./engine/xtask.sh ci`, under
  `timeout 5400`), on the tree after the red run and the byte-identical re-apply: **exit 0,
  "xtask ci: all checks passed"**. 3,166 tests passed, 0 failed, 16 ignored (the same counts as
  round 5). Every step ran: typos, the docs render with link audit, the gitlink / unsafe /
  blackbox guards, `cargo fmt --check`, clippy, build, the workspace tests, cargo-machete,
  cargo-deny, the conformance vectors, statics, deploy-guard, and the DST crate under
  `--cfg madsim`. It includes `multipart_reaper_completing` 8/8, the `G_orphan` boundary leg
  (`a_fence_drains_marks_reclaimable_at_exactly_g_orphan_once_the_gate_is_open`), the two server
  grace legs whose comment this round rewords (`deployed_role_keeps_orphaned_bytes_within_the_grace_window`,
  `deployed_role_reclaims_at_the_exact_grace_boundary`), and all five `reaper_completing_*` DST
  rows.
- **One edit after that run.** The run showed one of my new comment lines in
  `crates/custodian/tests/gc_mark_sweep.rs` at 109 characters, so I rewrapped
  `:102-105` (same four lines, same words). Then, on the final tree: `cargo fmt --all -- --check`
  clean; `typos` over the three edited test files clean; `cargo clippy -p wyrd-custodian
  --all-targets` clean; `cargo test -p wyrd-custodian --test gc_mark_sweep` **21 passed, 0
  failed**. Nothing else changed after the full run (checked by diffing the patch before and
  after: only those lines differ).
- **`run-verify.sh --classify patch.diff`**: one `ADDED_TEST`,
  `crates/server/tests/multipart_reaper_completing.rs`, and seven `CRATE` rows (core, custodian,
  dst, metadata-conformance, metadata-fdb, metadata-tikv, server). I did not run the full
  `run-verify.sh` or `run-diff-cov.sh`: Check runs them. This round adds no instrumentable line, so
  diff coverage is round 5's.
- **Commit-readiness.** The target's pre-commit hook (`.pre-commit-config.yaml`) is a secret
  guard: a filename block list (no touched path matches) and gitleaks per staged file.
  `gitleaks stdin --no-banner --redact --ignore-gitleaks-allow` over each of the 21 files, as the
  hook runs it, and over the whole patch: "no leaks found". Format and spelling as above.
- **`patch.diff`** is `git diff HEAD` of the worktree with the new test file added intent-to-add
  (then un-added); `git apply --check -R patch.diff` on the worktree succeeds. It touches
  round 5's 20 paths plus `crates/custodian/tests/gc_mark_sweep.rs`, and differs from
  `iteration-v5/patch.diff` only in the comment lines named under *Iteration 6* (checked by
  diffing the two patches' `+`/`-` lines). The bundle's `multipart_reaper_completing.rs` is
  byte-identical to the worktree's, unchanged since iteration 1.
- **Not run this round:** the backend calibration (single-node or replicated) and the
  `fdb`/`tikv` feature builds. No calibration or backend line changed since iteration 2 / round 5,
  whose runs are kept below.
- **Scratch.** Everything throwaway (the saved diffs, logs and note drafts) lived under
  `$PDCA_SCRATCH/pdca-builder-1098-redgreen`. No container was started this round.

---

# Carried forward from round 5 (still describes the code)

Round 6 changed only comments in three test files, so what round 5's notes say about the code
still holds. The sections below are copied from `iteration-v5/build-notes.md` unchanged, except:
round 5's own *Red → green*, *Refute your own test* and *Gates run* are replaced by round 6's
above; round 5's *For the human* is kept under a new heading for the detail of its items 4 and 5;
and three sentences that overstated what the server's grace legs prove are corrected inline,
each marked "round 6".

**Line numbers.** This round moved two blocks: `crates/server/tests/custodian_gc.rs` anchors past
line 464 in these sections are 4 higher in this tree (add 4: e.g. round 3's `:663` is now `:667`, `:946`
is `:950`, `:465` is `:469`), and `crates/custodian/tests/gc.rs` anchors past line 1829 are 2
higher (round 5's `:1846-1848` is `:1848-1850`). Round 5's own note on `knobs.rs` anchors still
applies. Every other file's anchors hold.

## Iteration 5: what changed and why (kept for the record)

The round-4 carry-forward names one item, T3: "Accept the unchanged 2.5-second budget for the
intended deployment or require representative measurements — … source-reported single-node
measurements exclude replica latency and multi-region commits". Rounds 3 and 4 answered it by
narrowing the wording and calling it the human's decision. That is the approach the auto-iterate
sent back twice, so I did not repeat it. This round takes the measurements.

| Carry-forward item | What I did | Where |
|---|---|---|
| **T3: the single-node figures exclude replica latency.** | Ran the **unchanged production calibration** (`batch_budget_calibration_against_{fdb,tikv}`, which call `calibrate_batch_budget` with production's own `MAX_BATCH_OPS`, `MAX_BATCH_BYTES`, `SLOWEST_OP_MILLIS`) on the repo's own replicated stacks: `deploy/fdb-multi-replica` (three `fdbserver` processes, `configure new double ssd`) and `deploy/tikv-multi-replica` (one PD, three TiKV stores, `max-replicas` 3). Then added a network delay to every node's outgoing traffic with `tc netem` (0.1 ms baseline, then 1, 1.5, 2, 5, 8 and 10 ms), to stand for the network between hosts. | raw output under *Replicated calibration* |
| **T3: … and multi-region commits.** | On TiKV, pre-split every timed batch's key range into five regions through PD's split API, checked that each batch's 250 keys sit in 5 regions with leaders on two or three stores, and ran the same production calibration over that layout (0.1 ms and 1 ms). A throwaway harness was needed only to fix the namespace in advance so the split points could be placed; it calls the same production functions and is **not** in the patch. | as above |
| **What the measurements show.** | FoundationDB stays inside 2.5 s up to an 8 ms client round trip (2.40 s), and is over at 10 ms (2.94 s). **TiKV stays inside only up to 1.5 ms (2.28 s) and is over at 2 ms (2.66 s, operation-full).** Splitting a batch over five regions changes nothing measurable (1.55 s vs 1.51 s at 1 ms). So 5 ms per operation is not a property of the backend: a batch costs about one network round trip per precondition read on FDB and about two per operation on TiKV. | — |
| **The source said less than is now known.** | Rewrote the `SLOWEST_OP_MILLIS` doc: it now carries the single-node and replicated figures in one table, the multi-region result, and says plainly that 5 ms holds on FDB under about an 8 ms round trip and on TiKV only under about 1.5 ms. The `MAX_BATCH_OPS` doc now says "Measured, not settled" and that TiKV goes past 2.5 s once its client is 2 ms away. Doc only. | *(patched)* `crates/core/src/multipart/knobs.rs:225-264` (table `:243-252`, conclusion `:258-263`); `:271-282` |
| **No constant changed.** | The brief: "If it is over the bound, change no constant and raise a §6 item: re-valuing is #655's value set and the human's call" (`brief.md:315-318`). On the brief's own runs (`cargo xtask {fdb,tikv}-conformance`, single node) both batches are inside the bound, so the brief's literal rule is met; the over-bound results come from the delayed replicated runs, which I added. Either way the value is #655's to change. | — |

**How the §6 item reaches the human.** The only line the driver lifts from these notes into §6 is
the `NEEDS-HUMAN external dependency:` marker (`src/pdca_harness/assemble.py:985-1004` in
wyrd-pdca). This is not a missing dependency: both stacks ran here. With `dependency_halt = true`
(`pdca.toml:251`) a confirmed marker would skip the review of this round, and a refuted one would
reach §6 as a false claim. So the
finding is in the source the reviewer reads (*(patched)* `knobs.rs:249-252`, `:258-263`) and in
*For the human* below. Do having no channel for a non-dependency §6 item is noted there for Act.

## Replicated calibration (iteration 5)

### Method

- **Stacks.** The repo's own Tier-1 stacks, unedited, started under a project name of mine so
  they could not meet a Tier-1 run: `docker compose -p pdca-builder-1098-fdb -f
  deploy/fdb-multi-replica/docker-compose.yml up -d`, then `fdbcli --exec "configure new double
  ssd"` in `fdb0` and a wait for "Replication health - Healthy"; `docker compose -p
  pdca-builder-1098-tikv -f deploy/tikv-multi-replica/docker-compose.yml up -d`, then a wait for
  three `Up` stores (`/pd/api/v1/stores`). PD reported `max-replicas` 3, and every region listed
  three peers. Both stacks were stopped with `docker compose … down -v` afterwards.
- **Client.** The host, as in `cargo xtask *-conformance`: `WYRD_FDB_CLUSTER_FILE` pointing at a
  cluster file `docker:docker@172.30.58.11:4500,172.30.58.12:4500,172.30.58.13:4500` (the one
  the compose file documents), or `WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379`, then
  `cargo test -q -p wyrd-metadata-{fdb,tikv} --features {fdb,tikv} --test conformance
  batch_budget_calibration_against_{fdb,tikv} -- --nocapture` under `timeout 600`. Test profile
  (debug), as the xtask legs build it.
- **Delay.** A two-line Alpine image with `iproute2-tc`, run in each node's network namespace
  (`docker run --rm --cap-add NET_ADMIN --network container:<node> … qdisc add dev eth0 root netem
  delay <d>`), on every node, PD included. It delays what a node **sends**, so the host's round
  trip to each node is `d` (each run logs a `ping`, e.g. 2.048/2.139/2.387 ms at 2 ms) and two
  nodes are `2d` apart. Removed with `qdisc del` before the next setting.
- **Regions.** For the TiKV multi-region rows, a throwaway test (kept out of the worktree after
  the run) gave each calibration store the namespace `<fixed prefix><tag>/` instead of the
  pid-and-clock prefix of `crates/metadata-tikv/tests/conformance.rs:130-131`, so the keys were
  known in advance. Its body is the same three calls as the real test: build `BatchBudget` from
  `wyrd_core::multipart::{MAX_BATCH_OPS, MAX_BATCH_BYTES, SLOWEST_OP_MILLIS}`, then
  `calibrate_batch_budget(store, budget)` and `stress_batch_experiment(store, budget)`. Before it
  ran, a script split each tag's key range at keys 50, 100, 150, 200 (100–400 for the stress
  batch) via `POST /pd/api/v1/regions/split`, with the keys in TiKV's memcomparable encoding
  (checked against PD's own boundary `7800000100000000FB` for `x\0\0\x01`). The regions went from
  5 to 49, and each run logs, for every batch, "250 keys in 5 regions, leaders on stores …".

### Results (slowest of five runs, operation-full / byte-full; bound 2.5 s)

| Client round trip | FoundationDB 7.3.77, 3 processes, `double` | TiKV v8.5.1, 3 stores × 3 replicas | TiKV, each batch over 5 regions |
|---|---|---|---|
| 0.1 ms (no delay) | 0.020 s / 0.040 s | 0.36 s / 0.49 s | 0.39 s / 0.49 s |
| 1 ms | 0.35 s / 0.31 s | 1.51 s / 1.62 s | 1.55 s / 1.63 s |
| 1.5 ms | — | 2.16 s / 2.28 s | — |
| 2 ms | 0.70 s / 0.60 s | **2.66 s** (operation-full; the test stops there) | — |
| 5 ms | 1.55 s / 1.53 s | **5.76 s** (operation-full) | — |
| 8 ms | 2.40 s / 2.38 s | — | — |
| 10 ms | **2.94 s** (operation-full) | — | — |

Single node, for comparison (iteration 1, the brief's own runs, verbatim further down): FDB
0.024 s / 0.035 s, TiKV 0.31 s / 0.45 s.

Every in-budget batch answered `Committed`, including the over-bound ones; the calibration
asserts the bound after the commit, so a failed run is a slow commit, not a refused one.

**Reading it.** Time grows linearly with the delay. FDB: about 0.3 s per added millisecond for
500 operations, roughly one round trip per precondition read plus the commit. TiKV: about 1.1 s
per added millisecond, about two round trips' worth per operation. I did not break the TiKV
figure down further: PD sits on the same delayed network, and Raft replication runs between nodes
`2d` apart, so more than the client's own requests pay the delay. Past a millisecond of round
trip, the zero-delay time is the smaller part. So whether 5 ms per operation holds depends on how
far the client is from the cluster, not on the backend alone.

**What this does not cover.** One host, so the "network" is emulated: a fixed delay with no
jitter, loss or bandwidth limit, applied on the sending side only. The client is a debug build,
as in the xtask legs; that moves the zero-delay figures, not the per-millisecond slope. FDB's
storage was not split into several shards on purpose; an FDB precondition read goes to one
storage server whichever shard it is in, so I expect the same, but I did not measure it. TiKV
with async commit or 1PC tuned differently, or FDB with other redundancy, may differ.

### Raw output, verbatim

Every line the runs printed, in order, from the log files the runner scripts wrote (blank lines
and the `running N tests` banner dropped). Each block starts with what the runner recorded:
date, host, topology, the `netem` qdisc on every node, a 5-packet `ping` to one node, and the
command.

```
### fdb replicated, no injected delay
date: 2026-12-13T12:14:24Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc noqueue 0: root refcnt 2 
netem fdb1: qdisc noqueue 0: root refcnt 2 
netem fdb2: qdisc noqueue 0: root refcnt 2 
ping host->fdb1: rtt min/avg/max/mdev = 0.070/0.095/0.105/0.012 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 20.141847ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 16.175573ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 16.351885ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 16.307001ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 15.839871ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 20.141847ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 36.513681ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 39.903058ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 37.844498ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 40.26003ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 37.31484ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 40.26003ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 43.722936ms, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 0.36s
exit: 0
### fdb replicated, 1ms egress delay per node (host<->node RTT ~1ms, node<->node ~2ms)
date: 2026-12-13T12:14:46Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc netem 8001: root refcnt 33 limit 1000 delay 1ms seed 14342333212660683940
netem fdb1: qdisc netem 8002: root refcnt 33 limit 1000 delay 1ms seed 5150505547661732196
netem fdb2: qdisc netem 8003: root refcnt 33 limit 1000 delay 1ms seed 12682633545834444660
ping host->fdb1: rtt min/avg/max/mdev = 1.077/1.113/1.127/0.018 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 347.699635ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 335.640859ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 313.65648ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 290.988973ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 285.851271ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 347.699635ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 314.727117ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 306.560687ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 305.037607ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 305.073144ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 309.67163ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 314.727117ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 564.265695ms, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 3.81s
exit: 0
### fdb replicated, 2ms egress delay per node (host<->node RTT ~2ms, node<->node ~4ms)
date: 2026-12-13T12:15:01Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc netem 8004: root refcnt 33 limit 1000 delay 2ms seed 11458947526356246316
netem fdb1: qdisc netem 8005: root refcnt 33 limit 1000 delay 2ms seed 15179923547585213112
netem fdb2: qdisc netem 8006: root refcnt 33 limit 1000 delay 2ms seed 15588977056525509902
ping host->fdb1: rtt min/avg/max/mdev = 2.048/2.139/2.387/0.125 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 688.428692ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 697.391974ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 649.396967ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 565.385014ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 556.109505ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 697.391974ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 597.05603ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 596.019175ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 585.420241ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 579.3966ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 586.518521ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 597.05603ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 1.084946064s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 7.42s
exit: 0
### fdb replicated, 5ms egress delay per node (host<->node RTT ~5ms, node<->node ~10ms)
date: 2026-12-13T12:15:23Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc netem 8007: root refcnt 33 limit 1000 delay 5ms seed 17296705693506853091
netem fdb1: qdisc netem 8008: root refcnt 33 limit 1000 delay 5ms seed 8599527927687835291
netem fdb2: qdisc netem 8009: root refcnt 33 limit 1000 delay 5ms seed 11286885133285715773
ping host->fdb1: rtt min/avg/max/mdev = 5.059/5.333/5.610/0.216 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 1.527471608s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 1.525679251s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 1.552861026s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 1.420556495s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 1.443178888s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 1.552861026s, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 1.503965301s, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 1.473666803s, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 1.467301387s, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 1.528430606s, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 1.432802904s, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 1.528430606s, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 2.869343202s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 18.16s
exit: 0
### fdb replicated, 8ms egress delay per node (host<->node RTT ~8ms, node<->node ~16ms)
date: 2026-12-13T12:15:51Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc netem 800a: root refcnt 33 limit 1000 delay 8ms seed 10269178677091648017
netem fdb1: qdisc netem 800b: root refcnt 33 limit 1000 delay 8ms seed 1443445864055729854
netem fdb2: qdisc netem 800c: root refcnt 33 limit 1000 delay 8ms seed 11943381616476279283
ping host->fdb1: rtt min/avg/max/mdev = 8.075/8.278/8.431/0.146 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 2.399022496s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 2.352018527s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 2.346357449s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 2.384085527s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 2.314235896s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 2.399022496s, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 2.376580895s, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 2.214450027s, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 2.324306373s, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 2.341122663s, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 2.339200532s, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 2.376580895s, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 4.578401824s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out; finished in 28.60s
exit: 0
### fdb replicated, 10ms egress delay per node (host<->node RTT ~10ms, node<->node ~20ms)
date: 2026-12-13T12:16:36Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/fdb-multi-replica (3 fdbserver processes, configure new double ssd), image foundationdb/foundationdb:7.3.77
netem fdb0: qdisc netem 800d: root refcnt 33 limit 1000 delay 10ms seed 4876636150781166017
netem fdb1: qdisc netem 800e: root refcnt 33 limit 1000 delay 10ms seed 17666131176956388837
netem fdb2: qdisc netem 800f: root refcnt 33 limit 1000 delay 10ms seed 3694349868648758331
ping host->fdb1: rtt min/avg/max/mdev = 10.045/10.374/10.596/0.180 ms
$ WYRD_FDB_CLUSTER_FILE=<3-process cluster file> cargo test -p wyrd-metadata-fdb --features fdb --test conformance batch_budget_calibration_against_fdb -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 2.938222716s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 2.91439414s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 2.887669558s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 2.900788832s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 2.888314684s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 2.938222716s, bound 2.5s (500 operations x 5 ms)
thread 'batch_budget_calibration_against_fdb' (1433485) panicked at crates/metadata-conformance/src/lib.rs:1771:9:
operation-full: the slowest run took 2.938222716s, over 500 operations x 5 ms = 2.5s
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
batch_budget_calibration_against_fdb --- FAILED
failures:
failures:
    batch_budget_calibration_against_fdb
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out; finished in 14.53s
error: test failed, to rerun pass `-p wyrd-metadata-fdb --test conformance`
exit: 101
```

```
### tikv replicated, no injected delay
date: 2026-12-13T12:17:26Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, max-replicas 3), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1
netem pd: qdisc noqueue 0: root refcnt 2 
netem tikv-0: qdisc noqueue 0: root refcnt 2 
netem tikv-1: qdisc noqueue 0: root refcnt 2 
netem tikv-2: qdisc noqueue 0: root refcnt 2 
ping host->tikv-1: rtt min/avg/max/mdev = 0.100/0.107/0.123/0.008 ms
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 364.270652ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 345.595649ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 311.838714ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 352.895646ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 329.860807ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 364.270652ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 435.42845ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 494.540157ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 437.854713ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 484.653926ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 457.907582ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 494.540157ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 681.562122ms, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 5.42s
exit: 0
### tikv replicated, 1ms egress delay per node (host<->node RTT ~1ms, node<->node ~2ms)
date: 2026-12-13T12:17:52Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, max-replicas 3), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1
netem pd: qdisc netem 8010: root refcnt 33 limit 1000 delay 1ms seed 10900864133893004692
netem tikv-0: qdisc netem 8011: root refcnt 33 limit 1000 delay 1ms seed 13715506344344180498
netem tikv-1: qdisc netem 8012: root refcnt 33 limit 1000 delay 1ms seed 14150474346154831877
netem tikv-2: qdisc netem 8013: root refcnt 33 limit 1000 delay 1ms seed 7111244533346207186
ping host->tikv-1: rtt min/avg/max/mdev = 1.061/1.115/1.147/0.029 ms
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 1.512586628s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 1.462066963s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 1.384906072s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 1.365243588s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 1.385311746s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 1.512586628s, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 1.556095881s, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 1.559500728s, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 1.486183531s, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 1.568443972s, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 1.619734199s, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 1.619734199s, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 2.627512299s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 19.79s
exit: 0
### tikv replicated, 2ms egress delay per node (host<->node RTT ~2ms, node<->node ~4ms)
date: 2026-12-13T12:18:28Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, max-replicas 3), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1
netem pd: qdisc netem 8014: root refcnt 33 limit 1000 delay 2ms seed 992026036119517204
netem tikv-0: qdisc netem 8015: root refcnt 33 limit 1000 delay 2ms seed 7213960877980208403
netem tikv-1: qdisc netem 8016: root refcnt 33 limit 1000 delay 2ms seed 17727967522008372154
netem tikv-2: qdisc netem 8017: root refcnt 33 limit 1000 delay 2ms seed 16294182619371146015
ping host->tikv-1: rtt min/avg/max/mdev = 2.074/2.175/2.412/0.120 ms
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 2.664861644s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 2.634775436s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 2.650549652s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 2.662776354s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 2.664190559s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 2.664861644s, bound 2.5s (500 operations x 5 ms)
thread 'batch_budget_calibration_against_tikv' (1438081) panicked at crates/metadata-conformance/src/lib.rs:1771:9:
operation-full: the slowest run took 2.664861644s, over 500 operations x 5 ms = 2.5s
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
batch_budget_calibration_against_tikv --- FAILED
failures:
failures:
    batch_budget_calibration_against_tikv
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 13.39s
error: test failed, to rerun pass `-p wyrd-metadata-tikv --test conformance`
exit: 101
### tikv replicated, 5ms egress delay per node (host<->node RTT ~5ms, node<->node ~10ms)
date: 2026-12-13T12:18:57Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, max-replicas 3), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1
netem pd: qdisc netem 8018: root refcnt 33 limit 1000 delay 5ms seed 14551444562229993343
netem tikv-0: qdisc netem 8019: root refcnt 33 limit 1000 delay 5ms seed 6522146727471703594
netem tikv-1: qdisc netem 801a: root refcnt 33 limit 1000 delay 5ms seed 856157428191174520
netem tikv-2: qdisc netem 801b: root refcnt 33 limit 1000 delay 5ms seed 18070150078988051998
ping host->tikv-1: rtt min/avg/max/mdev = 5.075/5.189/5.383/0.120 ms
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 5.751548031s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 5.731673498s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 5.712701324s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 5.708785195s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 5.755328386s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 5.755328386s, bound 2.5s (500 operations x 5 ms)
thread 'batch_budget_calibration_against_tikv' (1439088) panicked at crates/metadata-conformance/src/lib.rs:1771:9:
operation-full: the slowest run took 5.755328386s, over 500 operations x 5 ms = 2.5s
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
batch_budget_calibration_against_tikv --- FAILED
failures:
failures:
    batch_budget_calibration_against_tikv
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 1 filtered out; finished in 28.91s
error: test failed, to rerun pass `-p wyrd-metadata-tikv --test conformance`
exit: 101
### tikv replicated, 1.5ms egress delay per node (host<->node RTT ~1.5ms, node<->node ~3ms)
date: 2026-12-13T12:25:20Z
host: Linux 7.0.0-48-generic x86_64
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, max-replicas 3), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1
netem pd: qdisc netem 8020: root refcnt 33 limit 1000 delay 1.5ms seed 3122648844180240946
netem tikv-0: qdisc netem 8021: root refcnt 33 limit 1000 delay 1.5ms seed 7592565507712428257
netem tikv-1: qdisc netem 8022: root refcnt 33 limit 1000 delay 1.5ms seed 16055171053933586090
netem tikv-2: qdisc netem 8023: root refcnt 33 limit 1000 delay 1.5ms seed 5824254297125072988
ping host->tikv-1: rtt min/avg/max/mdev = 1.568/1.708/1.889/0.144 ms
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 cargo test -p wyrd-metadata-tikv --features tikv --test conformance batch_budget_calibration_against_tikv -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 2.057826378s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 1.889060007s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 2.159265892s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 2.101024135s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 2.102793159s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 2.159265892s, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 2.158874755s, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 2.28010749s, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 2.253834288s, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 2.189244397s, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 2.179867616s, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 2.28010749s, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 4.177432692s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 1 filtered out; finished in 28.78s
exit: 0
```

```
### tikv replicated, batch over 5 regions, no injected delay
date: 2026-12-13T12:22:36Z
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, 3 replicas), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1; namespace prefix wyrd-calibration-mr/a1797164460/
netem pd: qdisc noqueue 0: root refcnt 2 
netem tikv-0: qdisc noqueue 0: root refcnt 2 
netem tikv-1: qdisc noqueue 0: root refcnt 2 
netem tikv-2: qdisc noqueue 0: root refcnt 2 
ping host->tikv-1: rtt min/avg/max/mdev = 0.082/0.095/0.104/0.008 ms
region layout before the run:
calibrate-operation-full-0: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-1: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-2: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-3: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-4: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-byte-full-0: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-byte-full-1: 250 keys in 5 regions, leaders on stores [1, 2]
calibrate-byte-full-2: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-byte-full-3: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-byte-full-4: 250 keys in 5 regions, leaders on stores [1, 7]
stress-experiment: 500 keys in 5 regions, leaders on stores [1, 2, 7]
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 PDCA_SCRATCH_PREFIX=wyrd-calibration-mr/a1797164460/ cargo test -p wyrd-metadata-tikv --features tikv --test pdca_scratch_multiregion -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 364.522638ms, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 389.72923ms, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 375.092807ms, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 336.786769ms, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 340.163612ms, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 389.72923ms, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 482.718408ms, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 492.151345ms, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 475.396521ms, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 482.044769ms, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 483.129142ms, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 492.151345ms, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 684.163264ms, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 5.64s
exit: 0
### tikv replicated, batch over 5 regions, 1ms egress delay per node (host<->node RTT ~1ms, node<->node ~2ms)
date: 2026-12-13T12:24:23Z
topology: deploy/tikv-multi-replica (1 PD + 3 TiKV stores, 3 replicas), images pingcap/pd:v8.5.1 pingcap/tikv:v8.5.1; namespace prefix wyrd-calibration-mr/b1797164572/
netem pd: qdisc netem 801c: root refcnt 33 limit 1000 delay 1ms seed 3239701258107966383
netem tikv-0: qdisc netem 801d: root refcnt 33 limit 1000 delay 1ms seed 4439795130275283794
netem tikv-1: qdisc netem 801e: root refcnt 33 limit 1000 delay 1ms seed 5085755310015405834
netem tikv-2: qdisc netem 801f: root refcnt 33 limit 1000 delay 1ms seed 14755584615959277411
ping host->tikv-1: rtt min/avg/max/mdev = 1.049/1.085/1.125/0.030 ms
region layout before the run:
calibrate-operation-full-0: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-1: 250 keys in 5 regions, leaders on stores [1, 2]
calibrate-operation-full-2: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-3: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-operation-full-4: 250 keys in 5 regions, leaders on stores [2, 7]
calibrate-byte-full-0: 250 keys in 5 regions, leaders on stores [2]
calibrate-byte-full-1: 250 keys in 5 regions, leaders on stores [2]
calibrate-byte-full-2: 250 keys in 5 regions, leaders on stores [1, 2]
calibrate-byte-full-3: 250 keys in 5 regions, leaders on stores [1, 2, 7]
calibrate-byte-full-4: 250 keys in 5 regions, leaders on stores [2, 7]
stress-experiment: 500 keys in 5 regions, leaders on stores [2, 7]
$ WYRD_TIKV_PD_ENDPOINTS=172.30.57.10:2379 PDCA_SCRATCH_PREFIX=wyrd-calibration-mr/b1797164572/ cargo test -p wyrd-metadata-tikv --features tikv --test pdca_scratch_multiregion -- --nocapture
calibration: operation-full batch charged 500 operations (budget 500) and 10250 bytes (budget 5000000)
calibration: byte-full batch charged 500 operations (budget 500) and 5000000 bytes (budget 5000000)
calibration: operation-full run 0: 500 operations, 10250 bytes, 1.54612454s, answered Ok(Committed)
calibration: operation-full run 1: 500 operations, 10250 bytes, 1.382697841s, answered Ok(Committed)
calibration: operation-full run 2: 500 operations, 10250 bytes, 1.430765495s, answered Ok(Committed)
calibration: operation-full run 3: 500 operations, 10250 bytes, 1.402167041s, answered Ok(Committed)
calibration: operation-full run 4: 500 operations, 10250 bytes, 1.416841596s, answered Ok(Committed)
calibration: operation-full: slowest of 5 runs 1.54612454s, bound 2.5s (500 operations x 5 ms)
calibration: byte-full run 0: 500 operations, 5000000 bytes, 1.483081705s, answered Ok(Committed)
calibration: byte-full run 1: 500 operations, 5000000 bytes, 1.502046915s, answered Ok(Committed)
calibration: byte-full run 2: 500 operations, 5000000 bytes, 1.631480655s, answered Ok(Committed)
calibration: byte-full run 3: 500 operations, 5000000 bytes, 1.529070732s, answered Ok(Committed)
calibration: byte-full run 4: 500 operations, 5000000 bytes, 1.531457169s, answered Ok(Committed)
calibration: byte-full: slowest of 5 runs 1.631480655s, bound 2.5s (500 operations x 5 ms)
STRESS EXPERIMENT (not a calibration; asserts nothing): 1000 operations, 20500 bytes (twice the operation budget 500), 2.940335618s, answered Ok(Committed)
.
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 20.08s
exit: 0
```

### The throwaway pieces, for a repeat run

None of these is in the patch; they lived in my scratch directory, which is removed at the end.
The delay helper (`netem.sh`, run as e.g. `netem.sh pdca-builder-1098-tikv- 2ms pd tikv-0 tikv-1
tikv-2`; the image is `FROM alpine:latest`, `RUN apk add --no-cache iproute2-tc`,
`ENTRYPOINT ["tc"]`):

```bash
#!/usr/bin/env bash
# usage: netem.sh <container-prefix> <delay|off> <node...> — set egress delay on each node's eth0
set -euo pipefail
prefix="$1"; delay="$2"; shift 2
for n in "$@"; do
  c="${prefix}${n}-1"
  docker run --rm --cap-add NET_ADMIN --network "container:$c" pdca-builder-1098-netem:local qdisc del dev eth0 root 2>/dev/null || true
  if [ "$delay" != off ]; then
    docker run --rm --cap-add NET_ADMIN --network "container:$c" pdca-builder-1098-netem:local qdisc add dev eth0 root netem delay "$delay"
  fi
done
```

The multi-region harness, placed as `crates/metadata-tikv/tests/pdca_scratch_multiregion.rs` only
for the run and moved out afterwards:

```rust
//! SCRATCH ONLY (#1098 build experiment, never committed): the production calibration under a
//! namespace fixed in advance, so its key ranges can be pre-split into several regions.
#![cfg(feature = "tikv")]

#[test]
fn multiregion_calibration() {
    use wyrd_core::multipart::{MAX_BATCH_BYTES, MAX_BATCH_OPS, SLOWEST_OP_MILLIS};
    use wyrd_metadata_conformance::{calibrate_batch_budget, stress_batch_experiment, BatchBudget};
    use wyrd_metadata_tikv::TikvMetadataStore;
    let endpoints: Vec<String> = std::env::var("WYRD_TIKV_PD_ENDPOINTS")
        .expect("endpoints")
        .split(',')
        .map(str::to_string)
        .collect();
    let prefix = std::env::var("PDCA_SCRATCH_PREFIX").expect("prefix");
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("tokio runtime");
    let budget = BatchBudget {
        max_ops: u64::from(MAX_BATCH_OPS),
        max_bytes: MAX_BATCH_BYTES,
        slowest_op_millis: SLOWEST_OP_MILLIS,
    };
    let store = |tag: String| {
        let endpoints = endpoints.clone();
        let namespace = format!("{prefix}{tag}/").into_bytes();
        async move {
            TikvMetadataStore::connect(endpoints)
                .await
                .expect("connect to TiKV")
                .with_namespace(namespace)
        }
    };
    runtime.block_on(calibrate_batch_budget(store, budget));
    runtime.block_on(stress_batch_experiment(store, budget));
}
```

The split script (`pd_split.py split <prefix>` before the run, `where <prefix>` to check):

```python
"""Pre-split TiKV regions at calibration keys (txn keys, memcomparable-encoded) via PD's HTTP API,
then report which region each key of a batch falls in. usage:
  pd_split.py split <prefix>      split every calibration tag's key range into 5 regions
  pd_split.py where <prefix>      count distinct regions holding each tag's batch keys"""
import json, sys, urllib.request, urllib.parse
PD = "http://172.30.57.10:2379/pd/api/v1"
TAGS = [f"calibrate-{l}-{r}" for l in ("operation-full", "byte-full") for r in range(5)]

def enc(key: bytes) -> bytes:  # tikv codec::bytes::encode_bytes (memcomparable, group 8)
    out = bytearray()
    for i in range(0, len(key) + 1, 8):
        group = key[i:i + 8]
        pad = 8 - len(group)
        out += group + b"\0" * pad + bytes([255 - pad])
        if pad:
            break
    else:
        pass
    return bytes(out)

def keys(prefix, tag, n):
    return [f"{prefix}{tag}/calibrate/{i:06}".encode() for i in range(n)]

def region_of(ekey: bytes):
    url = f"{PD}/region/key/" + urllib.parse.quote(ekey, safe="")
    return json.load(urllib.request.urlopen(url, timeout=10))

def main():
    cmd, prefix = sys.argv[1], sys.argv[2]
    plan = [(t, 250, [50, 100, 150, 200]) for t in TAGS] + [("stress-experiment", 500, [100, 200, 300, 400])]
    if cmd == "split":
        split = [enc(keys(prefix, t, n)[i]).hex().upper() for t, n, pts in plan for i in pts]
        req = urllib.request.Request(f"{PD}/regions/split", data=json.dumps({"split_keys": split, "retry_limit": 5}).encode(),
                                     headers={"Content-Type": "application/json"}, method="POST")
        print("split answer:", urllib.request.urlopen(req, timeout=60).read().decode()[:300])
    for t, n, _ in plan:
        regions, leaders = set(), set()
        for k in keys(prefix, t, n):
            r = region_of(enc(k))
            regions.add(r["id"]); leaders.add(r.get("leader", {}).get("store_id"))
        print(f"{t}: {n} keys in {len(regions)} regions, leaders on stores {sorted(leaders)}")

main()
```

## For the human (round 5, kept for the detail of items 4 and 5)

None of these is build work: each is a choice the brief or 0016 leaves to a person.

1. **T3, now measured: TiKV goes past the 2.5 s bound once its client is 2 ms away.** On the
   repo's replicated TiKV stack the in-budget operation-full batch took 2.16 s at a 1.5 ms client
   round trip and **2.66 s at 2 ms**; FoundationDB stayed inside up to 8 ms (2.40 s) and went over
   at 10 ms (2.94 s). Splitting the batch over five TiKV regions made no difference. Figures and
   raw output under *Replicated calibration*; the source now says the same (*(patched)*
   `crates/core/src/multipart/knobs.rs:243-263`). Per the brief no constant changed. The decision:
   - accept `SLOWEST_OP_MILLIS = 5` with a stated network bound (FDB ≤ ~8 ms, TiKV ≤ ~1.5 ms from
     the custodian to the metadata cluster), which rules out TiKV across availability zones that
     are 2 ms apart; or
   - re-value it in #655's value set (the operation-full batch measured 5.3 ms per operation on
     TiKV at 2 ms and 11.5 ms at 5 ms, against 5 ms assumed); or
   - measure on real hosts first (the Tier-1 FDB / TiKV jobs), since my network is emulated on
     one host.
   Issue #1098's milestone ("0.1 Alpha", per the tracker record in this bundle's `notes.json`)
   follows the FDB go/no-go (#442), the default's flip to FDB, and TiKV development standing down
   (#443). If that holds, the FDB column, with room up to ~8 ms, is the one production relies on.
2. **T3, the brief's own evidence rule.** The first attempt's raw output (single node, the
   `cargo xtask` legs) is kept verbatim under *Calibration (`B_ops`)*. The brief still has you
   run both legs before merge and record the output in §9: `./engine/xtask.sh fdb-conformance`
   and `./engine/xtask.sh tikv-conformance`. To repeat the replicated rows, the commands are under
   *Replicated calibration → Method*.
3. **T4, prior art.** The record from round 4 is under *Prior art* (path by path, all 20 paths).
   Refreshed this round: still no open PR on `getwyrd/wyrd` (`gh pr list --state open` returned
   none), and a PR search for `SLOWEST_OP_MILLIS` finds none.
4. **Deferred: the rollback uses up a Complete attempt even at segment cursor 0.**
   - Today `completing_rollback` always keeps `attempts` charged and always installs the `{seg}`
     obligation (*(patched)* `crates/core/src/multipart/session.rs:576-581`). Complete's own
     release at cursor 0 gives the attempt back and installs nothing
     (`crates/core/src/multipart/complete.rs:1330-1337`). A client whose completer dies before
     its first segment batch is left with one of `MAX_COMPLETE_ATTEMPTS` (3, *(patched)*
     `knobs.rs:391`) fewer; after three such deaths only Abort is left.
   - My reading: a refund at cursor 0 would be safe. The durable cursor is exact
     (`complete.rs:204-205`), and the reaper's fence requires the session's exact bytes, so a
     segment batch landing after the reaper's read turns the fence into a `Conflict`. The cap
     exists to bound how many `seg:` generations one session can mint (*(patched)*
     `knobs.rs:385-390`, `0016:1479`), and a cursor-0 rollback mints none.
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
   The docs say so (round 4). Whether a rollback should count as progress (for example, the idle
   arm reading the fence's stamp) is a 0016 change and the human's call.
6. **Driver observations, not about this patch** (issues for eduralph/pdca-harness if unintended).
   - Rounds 3 and 4 passed every gate with no implementation finding; the auto-iterate rebuilt
     both times on T3 alone, a row the reviewer marks NEEDS-HUMAN.
   - The brief tells Do to "raise a §6 item" when the calibration is over the bound
     (`brief.md:317`), but the only line the assembler lifts from build notes into §6 is the
     `NEEDS-HUMAN external dependency:` marker. With `dependency_halt = true` a marker the driver
     confirms skips review, and one it refutes lands in §6 as a false claim, so neither fits a
     measured finding like item 1. This round relies on the reviewer reading `knobs.rs`.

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
| **Related point: "pins the value that runs, not a copy" rested only on `custodian.rs:121`, which no test reads.** The `G_orphan` boundary leg passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs`). | The deployed loop's own boundary legs already exist: `crates/server/tests/custodian_gc.rs` drives the real run loop (`CustodianService` → `reconcile_pass` with `GC_GRACE_WINDOW_MILLIS`) at `orphaned_at + grace − 1` (`deployed_role_keeps_orphaned_bytes_within_the_grace_window`, keeps) and at exactly `orphaned_at + grace` (`deployed_role_reclaims_at_the_exact_grace_boundary`, reclaims). But their grace was a literal `60_000` whose comment said "`GC_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS`", false after this patch. It now reads `wyrd_custodian::gc::G_ORPHAN_MILLIS`, so those two legs pin that the deployed loop honours `G_orphan` at both ticks. *(Corrected in round 6: they pin that the deployed grace has `G_orphan`'s **value** at both ticks; that it reads `G_orphan` itself holds by construction, and no test can tell it from the equal `LEASE_TTL_MILLIS`. See* Iteration 6.*)* The boundary leg's doc and `G_ORPHAN_MILLIS`'s doc say where each half is pinned. | *(patched)* `crates/server/tests/custodian_gc.rs:462-465` (base same lines); `crates/custodian/tests/gc.rs:1826-1830`; `crates/custodian/src/gc.rs:330-332` |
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
| The same mutant with the test's old literal `GRACE_MILLIS = 60_000` | as above, plus `custodian_gc.rs:465` back to `60_000` | **17 of 17 pass** — so before this round, no test bound the deployed pass to `G_orphan` *(its value; round 6)* |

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
deployed grace's value to `G_orphan`'s (see the iteration-3 negations; round 3 wrote "binds the
deployed pass to `G_orphan`", which overstated it; corrected in round 6).

Iteration 4 adds no new file. It extends the `06-runtime-view.md:116` sentence above with the
same caveat as `08-crosscutting-concepts.md:113` ("while it has an attempt left"; the rollback is
not progress), so the two architecture docs say the same thing.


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

