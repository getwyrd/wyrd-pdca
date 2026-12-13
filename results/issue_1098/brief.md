# Design proposal — issue 1098 / multipart-reaper-completing-exit

> Do reads ONLY this file. Split from #1017 (the third slice of #625) on 2026-11-23, after three
> build rounds whose `Completing` design held. Plan of record: proposal 0016,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`. Read these before writing code:
> - the exit table (`0016:568-580`);
> - the `Completing` exits (`0016:1913-1932`) and `W_completing`'s origin (`0016:1005-1009`);
> - the reaper pseudocode (`0016:2188-2199`);
> - the knob rows (`0016:1478-1481`);
> - the clock-lifecycle rows (`0016:2514-2520`).
>
> The sibling child (#1099) owns the `Completed` exit. Do not touch the tombstone.
>
> **Citations are re-verified on `origin/main` @ `48057b1`** (2026-12-03), which carries #1015,
> #1016 and #1018.
>
> **Base (re-checked 2026-12-09 on `be363db`).** `main` now also carries #1019 (`c4644a2`) and
> #1099 (`a873ea6`). This bundle builds on `main` plus #1175 and #1176 (#1083's split, which
> brings GC's closed gate), folded in by the waves before it, and #1085 when the same run
> accepts it (a conflict on `gc.rs`; none of it touches the reaper). It `Depends on: 1176`, so the driver
> holds it rather than build it on a base without the gate. Anchors have moved since `48057b1`:
> the reaper's skip of `Completing` is now `crates/custodian/src/reaper.rs:905-911`, and the
> foreign `Open` hold `:888-903`, `hold` `:1362`, `emit_foreign` `:1433`, `fence_cost` `:1210`;
> the budget constants are in `crates/core/src/multipart/knobs.rs` (`MAX_BATCH_BYTES` `:210`,
> `SLOWEST_OP_MILLIS` `:231`, `MAX_BATCH_OPS` `:249`). Re-locate every anchor on the base you are
> given.

- **Slug:** multipart-reaper-completing-exit
- **Track:** alpha
- **Kind:** enhancement (design proposal)
- **Goal:** every `Completing` multipart session has an actor that drives it out without a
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
- **Success criterion:** a NEW test file, `crates/server/tests/multipart_reaper_completing.rs`.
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
- **Falsifiability:** RED on this bundle's base, which is `main` (carrying #1019 and #1099) plus
  #1175 and #1176 folded. None of them touches the reaper's `Completing` arms.
  - **D fails:** the `Completing` sessions are untouched (`reaper.rs:905-911` on `be363db`).
  - **E fails:** the foreign `Completing` session is never named held (`reaper.rs:888-903` holds
    only `Open`).
  - **F's fenced fixtures cannot reach teardown:** the reaper never fences a `Completing` session.
  - **H is vacuous on the base.** Evidence it with the negations below.

  The gate:
  - The verify gate classifies on **added** test files (`engine/scripts/run-verify.sh:138-144`).
    The dry run on this child's file set returns `ADDED_TEST
    crates/server/tests/multipart_reaper_completing.rs`, so the new file is the discriminator.
  - Round 3 earned a real red with this shape (6 of 8 legs failed without the fix).
  - **The file MUST compile against the base.** It reaches production only through the CLI and
    raw seeded records, and imports no symbol this slice adds. A test calling a new symbol cannot
    build on the red run, which the gate reports as UNVERIFIABLE, not red.
  - The one-shot runs in-process over redb on the base toolchain.
  - The gate resolves this bundle's folded base (`main` plus #1175 and #1176) from
    `$PDCA_VERIFY_BASE` (`run-verify.sh:265`).
- **Invariant to restore:** every state in 0016's exit table (`0016:568-580`) has an actor that
  drives it out without a client. Nothing a teardown orphans is reclaimed before a write
  authorized ahead of the fence can land (`0016:1480`, `0016:2518`).
  - After this child, that holds for `Completing` as well as `Open`.
  - **C-1** applies (`docs/principles.md` §6, *Storage lifecycle / reclamation*: "every state has
    an actor that exits it in bounded time").
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1176
- **Conflicts with:** 1085
- **Ordering note:** **Intake-cap override (wyrd-pdca-P1).** Eduard Ralph, in this Plan session
  (2026-12-03), for this batch of 1083, 1098 and 1019: "ignore the cap".
  `scripts/plan-cap --track alpha --need 3` read `planned 4/6 (cap, track alpha) — room for 2,
  need 3`. (The earlier override for #1017's split, dated 2026-11-23, is at the top of
  `results/issue_1017/split-proposal.md`.)

  **Scheduling (revised 2026-12-09, plan review).** This child builds after #1176, on its
  accepted result: `Depends on: 1176`, which puts #1175 on the line too.
  - **Why a dependency, not a conflict.** This child was planned to build after #1083's gate,
    and its `G_orphan` leg is written against that gate. The 2026-12-09 re-pointing turned
    `Conflicts with: 1083` into `1176`. But the driver orders a conflict pair by name, lower
    first (`src/pdca_harness/waves.py:209-221`), and `issue_1098` sorts before `issue_1176`.
    The re-pointing therefore silently put this child *before* the gate, and left it with two
    fixture contracts. A dependency fixes the order and gives Do one base. The cost: this child
    now waits for #1176's acceptance.
  - **The shared files still matter for the fold.** Both edit `crates/custodian/src/gc.rs`
    (#1176: the gate; this child: `G_ORPHAN`'s definition) and `crates/custodian/tests/gc.rs`.
    This child builds on #1176's versions of both.
  - **#1019 and #1099 are merged** (`c4644a2`, `a873ea6`), so `Conflicts with: 1019` is dropped:
    a conflict outside the run schedules nothing (`waves.py:147-164`). Both are on the base.
    #1019 edited `crates/core/src/multipart.rs` (now split into modules) and the multipart bullet
    of `docs/design/architecture/08-crosscutting-concepts.md`. #1099 edited `reaper.rs`.
  - **`Conflicts with: 1085`** (added 2026-12-09, plan review). With the dependency above, this
    child and #1085 would share a wave, since both build right after #1176. Both edit
    `crates/custodian/src/gc.rs`: #1085 the expired-lease arm, this child `G_ORPHAN`'s
    definition. The driver builds `issue_1085` first, so this child builds one wave later. The
    conflict holds nothing: if the run does not accept #1085, this child still builds, without it.
  - Other prerequisites the notes named (1015, 1016, 1018) are merged on `main`.

  This child owns:
  - the `Completing` arms in `crates/custodian/src/reaper.rs` and their unit tests;
  - `G_ORPHAN`'s definition in `crates/custodian/src/gc.rs`;
  - in `crates/server/src/custodian.rs`, **only** the GC grace constant (`:115`) and its
    compile-time check (`:117-124`), so the deployed pass reads `G_orphan`. This exception was
    granted at the round-2 sign-off;
  - in `crates/core/src/multipart.rs`: the `pub` budget constants, `SLOWEST_OP_MILLIS`'s doc, and
    the `(#1017, not yet built)` note in the payload table (`:4157`). Any `Completing`-rollback
    constructor goes beside `SessionRecord::completing_teardown` (`:2767`), and the build-notes
    say why it is in core;
  - `crates/metadata-conformance/src/lib.rs`; the `conformance.rs` files of `crates/metadata-fdb`
    and `crates/metadata-tikv`; their dev-dependencies; and the mechanical `Cargo.lock` change;
  - `crates/dst/tests/custodian.rs`, `crates/custodian/tests/gc.rs`, and the new test file;
  - the `Completing` and `G_orphan` text in `docs/design/architecture/08-crosscutting-concepts.md`.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Scope:**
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
- **Repro instruction:** on `origin/main` @ `48057b1` (and equally on `be363db` and on this
  bundle's folded base):
  1. Seed a local-clock `Completing@E` session whose `fenced_at_millis` is past `W_completing` and
     whose `created_at` is inside `W_session`. Add its `seg:<g>:<E>:` records and `mpuctl`.
  2. Seed a second one that is over-age.
  3. Drop the store, run `wyrd custodian --data-dir <dir> --reap-abandoned-uploads`, and reopen.

  Both sessions are exactly as seeded.
- **External dependencies:** `typos`, `docs-renderer`, `docker`, `libfdb_c loadable`, `fdb headers (bindgen)`, `openssl dev (pkg-config + libssl)`, `cmake (tikv-client build dep)`
  - The binding criterion needs only the base toolchain.
  - The backend tokens serve the off-Check calibration leg.
    - `cargo xtask fdb-conformance` brings up its own single-node FoundationDB in Docker and
      writes its own cluster file (`xtask/src/main.rs:376-404`), so no host cluster is needed.
      `libfdb_c loadable` and `fdb headers (bindgen)` build the `fdb` feature.
    - `openssl dev`, `cmake` and `docker` build and run the `tikv` feature.
  - `cmake` is also needed by the gating `host-tikv` row on every Check. It was not installed on
    this host on 2026-12-03.
- **Test file:** `crates/server/tests/multipart_reaper_completing.rs`, a **NEW** file, not
  `#![cfg]`-gated.
  - **Copy, don't share,** the one-shot driver and seeding helpers from
    `crates/server/tests/multipart_reaper.rs`:
    - the store wrapper (`:88-193`);
    - `reap_once_at` and its bounded runner (`:195-255`);
    - the seeders (`:302-417`);
    - the output readers `reported`/`tally` (`:419-441`), which the held-line assertion needs.
  - A shared `tests/` module would itself count as an added test file.
  - Boundary ticks are unit tests beside the code.
  - DST rows go into the EXISTING `crates/dst/tests/custodian.rs`. The calibration is appended to
    the existing backend `conformance.rs` files. Neither adds a new file, because an added
    `tests/*.rs` joins C4-verify's run.
- **Verification posture:** red→green at Check for D, E and F (see Falsifiability). Also:
  - **Boundary unit tests** (C4-ci): exact and neighbouring ticks for `W_session` on a
    `Completing` session, and for `W_completing`.
  - **Negations**, recorded in `build-notes.md`, each turning the named leg red:
    - (6′) skip the clock guard for `Completing` ⇒ E;
    - (15) roll back an over-age `Completing` session before aborting it ⇒ D;
    - (15′) judge fence age before residency, so an over-age session with a recent fence is left
      alone ⇒ D's over-age, recent-fence fixture;
    - (9) delete and decrement while a `retire:` obligation stands ⇒ F;
    - (8) on a scratch tree only, against #1062's code: treat `reclaiming` as a different-event
      mark ⇒ F's wait fixture;
    - drop the profile check for `Completing` ⇒ H.
  - **Seeded DST**, appended to `crates/dst/tests/custodian.rs`:
    - **A crash at each step** of the rollback and of the over-age edge. A crash stops ALL I/O at
      the crash point, not just one transient error. Assert the state at that point, then
      converge with the count at its true value.
    - **The Complete/rollback race, in both interleavings,** over a **multi-segment** upload, not
      a one-chunk flat one. The flip must land between the rollback's read and its commit, with
      no fallback publish. When the rollback wins, the attempt's staged segments drain. When the
      flip wins, they stay with the published root.
    - Not here: the drain-vs-GC race and drain crash rows (#1061/#1062); X56, two drainers (#660);
      any tombstone row (#1099).
  - **Off-Check: the `B_ops` calibration.**
    - **Fixture.** One `#[test]` per networked backend, appended to the existing
      `crates/metadata-fdb/tests/conformance.rs` and `crates/metadata-tikv/tests/conformance.rs`,
      and gated exactly as the trait-contract test beside it.
    - **Shared code.** Make the batch builder and the timing loop one `pub` function in
      `crates/metadata-conformance/src/lib.rs`, outside `run_all` (`:1526`).
    - **Constants.** Take `MAX_BATCH_OPS` (`crates/core/src/multipart.rs:5949`), `MAX_BATCH_BYTES`
      (`:5910`) and `SLOWEST_OP_MILLIS` (`:5931`) from `wyrd-core` as a dev-dependency. The first
      two are already `pub`; make `SLOWEST_OP_MILLIS` `pub` with its value unchanged. Never copy
      them as literals.
    - **Charge each batch the way production does.** Every precondition, put and delete is one
      operation. Every key and every value is counted: a put's key and value, and a precondition's
      key and its expected value (`fence_cost`, `crates/custodian/src/reaper.rs:1112-1130`; the
      budget doc, `crates/core/src/multipart.rs:5900-5910`, `:5925-5949`). So a guarded put costs
      **two** operations. The tracker notes' "`MAX_BATCH_OPS` `require_absent` puts" would send
      1,000 operations against a budget of 500. Plan review (2026-12-03) replaced it with the
      accounting below. `fence_cost` is private to `wyrd-custodian`, so the shared function
      computes the same charge itself and asserts it before timing.
    - **Two batches, each exactly inside both budgets.**
      - (i) **Operation-full.** `MAX_BATCH_OPS / 2` puts on distinct keys with small values, each
        guarded by `require_absent` on its own key: `MAX_BATCH_OPS` operations in all.
      - (ii) **Byte-full.** The same `MAX_BATCH_OPS` operations, with the guards split between
        `require_absent` and exact-value guards on pre-seeded keys. Value sizes are chosen so that
        the charged bytes (keys, values and expected values together) come as close to
        `MAX_BATCH_BYTES` as the item granularity allows, without exceeding it.
      - Before the first timed run, assert ops `== MAX_BATCH_OPS` and charged bytes
        `≤ MAX_BATCH_BYTES` for each batch, and print both.
    - **Per-run identity.** Each run gets its own identity in the TiKV namespace, as the FDB leg
      already has.
    - **Assertion.** Each batch commits, and its slowest wall time over at least five runs is at
      most *operations charged* × `SLOWEST_OP_MILLIS`, which is `MAX_BATCH_OPS × SLOWEST_OP_MILLIS`
      (2.5 s at today's values). Print every measurement, the operations and the bytes charged.
    - **Stress, separate and optional.** A larger batch (for example twice the budget, against
      the five-second transaction deadline) may be run for information. Label it a stress
      experiment in the output and in `build-notes.md`. It asserts nothing about calibration, and
      an over-bound result there raises no §6 item.
    - **Running it.** The legs are already wired: the TiKV loop is `xtask/src/main.rs:301`, with
      retries at `:342`, and the FDB loop is at `:578`. Do runs `cargo xtask fdb-conformance` and
      `cargo xtask tikv-conformance` where the host allows.
    - **Evidence retention** (decided 2026-11-23). Keep the **first** attempt's raw output
      verbatim in `build-notes.md`: the command, backend version, host, date, every run's time and
      the operations sent. If no cluster was available, say so plainly and quote no figures.
      Otherwise Eduard Ralph runs both before merge and records the raw output in SUMMARY §9.
    - **Results.** These apply only to the two in-budget batches above. If the slowest batch is
      within the bound, replace only the "assumed, not measured" wording, citing the retained
      figures. If it is over the bound, change no constant and raise a §6 item: re-valuing is
      #655's value set and the human's call.
    - Check only compiles the TiKV test (`host-tikv`).
  - **What is built and exercised at Check:** the reaper arms (D, E, F, H), the `G_orphan`
    boundary, the DST rows, and the calibration function compiled. Only the calibration's
    measurement is deferred.
- **Production reach:** the new arms live inside #1015's reaper pass. Every shape of the deployed
  custodian reaches it through one dispatch, `reaper_pass` (`crates/server/src/custodian.rs:497-537`):
  - the fleet loop (`:847`);
  - the no-fleet loop (`:756`);
  - the operator one-shot the test drives (`reap_abandoned_uploads_once`, `:476-490`).

  All go through `reconcile_step`. No new entry point. Do records the call path.
- **Citations expected:** `path:line` for every change. Mirror these peers:
  - **The over-age edge** is the restore fence's `Completing` arm:
    `SessionRecord::completing_teardown` (`crates/core/src/multipart.rs:2767`), committed through
    `wyrd_core::multipart::abort::fence_batch` (`crates/core/src/multipart/abort.rs:95`). Build
    it as `plan_fence` does (`crates/custodian/src/restore.rs:1111-1131`, committed at `:1056`).
    #1018's operator abort crosses the same edge (`abort.rs:405`); reuse the builder, don't fork
    it.
  - **The rollback** is Complete's own release, taken by another actor: `release_batch`
    (`crates/core/src/multipart/complete.rs:1309-1320`) with `RetireObligation::attempt_segments`
    (`crates/core/src/multipart.rs:4635`).
  - **The foreign hold** is the `Open` arm at `reaper.rs:826-843`; the hold helper is at
    `reaper.rs:1267-1279`.
  - **The one-shot test mechanics** are `crates/server/tests/multipart_reaper.rs:195-255`.
  - **GC's inclusive grace check** is `gc.rs:695-698`. The late-write deadline is `gc.rs:289`
    (`W_REPOINT_MILLIS` `:218`, `W_WRITE_MILLIS` `:202`, `DELTA_CLOCK_MILLIS` `:231`).
- **Prior-art check (triage cycles):** searched by path on `origin/main` @ `48057b1`, and in
  open and closed PRs.
  - `crates/custodian/src/reaper.rs` has one commit, `427e5ec` (#1015, PR #1097), which defers
    these arms to #1017. `git grep W_COMPLETING\|G_ORPHAN` under `crates/` finds no constant.
  - The peer for the `Completing → Aborting` edge is #856 (merged, restore fence) and #1018
    (merged, PR #1103, operator abort).
  - No open PR exists. No closed or rejected PR covers a `Completing` reaper arm. The only earlier
    attempts are #1017's own three unmerged rounds (`results/issue_1017/iteration-v1..v3`), whose
    `Completing` design held.
- **Disposition hint:** new-feature

## Motivation

0016 invariant (3): no state is absorbing. `Completing` is the one in-flight state with no
reaper arm today. A completer that dies after its fence holds an admission slot and its attempt's
`seg:` records forever, and `MAX_SESSIONS` of them is a permanent `503 SlowDown`. The
foreign-clocked case is worse: it is silently skipped rather than held for an operator.

## Design

The pseudocode at `0016:2188-2199` is normative.
- **Over-age first.** `now - created_at > W_session` takes `Completing@E → Aborting@E+1` directly,
  installing both teardown obligations in the one fence batch (the restore fence's shape).
- **Otherwise roll back.** `now - fenced_at > W_completing` takes `Completing@E → Open@E+1` with
  `retire:records:{seg:<g>:<E>}`, so only this attempt's segments.
- **Guards.** The clock guard and the profile guard run first, as for `Open`. A foreign-clocked
  `Completing` session is held and named.
- **`G_orphan`** becomes a `wyrd-custodian` constant beside `W_WRITE_MILLIS`, with both strict
  bounds as compile-time checks. The server's deployed grace reads it.

## Alternatives considered

- **Roll back an over-age session first, then abort it on a later pass.** Rejected by 0016
  (`0016:1919-1927`). It spends a pass, re-opens a condemned session, and makes the `W_session`
  promise false by up to `W_completing`.
- **Leave `G_orphan` in the server crate.** Rejected: 0016 names it #625's knob, and the custodian
  owns the reclaim it bounds.

## Impact & compatibility

- **Behaviour.** A stuck `Completing` session now exits. A crashed completer's late publication
  is invalidated by the epoch bump (`0016:1927-1928`).
- **Values.** No deployed value changes: `G_orphan` stays 60 s, and the budget constants keep
  their values.
- **Base.** This child builds on #1176's closed GC gate and #1019's session-record field (merged).
  Neither changes a `Completing` record. The `G_orphan` boundary leg needs #1176's marker first,
  with the clock one grace window past its certification. 1019's clock-identity plumbing in the
  retirement leg does not touch the reaper's state arms.

## Open questions

- None open for Plan. The calibration's outcome is §6 if over the bound (see Verification posture).

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response: both findings were accepted and fixed in place on 2026-12-03, each
re-verified on `48057b1`.
- **(1) F.** F now runs on the drain's existing schedule. The one-shot after the key delete must
  show the fresh `require_absent` mark. The obligation and the session then go within
  `CONVERGE_RUNS` one-shots, with the count read after each one-shot and released exactly once.
  The idempotence leg converges the same way, and reordering the drain is forbidden.
- **(2) Calibration.** The calibration now charges as production's `fence_cost` does: every
  precondition, put, key and expected value. Batch (i) is `MAX_BATCH_OPS / 2` guarded puts.
  Batch (ii) fills `MAX_BATCH_BYTES` by the same charge. Both are asserted in-budget before
  timing, against a bound of *ops charged × `SLOWEST_OP_MILLIS`*. Any larger stress batch is
  labelled separately and cannot trigger the §6 re-valuing.

Unchanged except for one sync: this child stays in the last wave, now wave 2 because 1083 and
1019 conflict. Its `G_orphan` leg now advances one grace window past the marker, to match 1083's
revised gate.

Plan-review response (2026-12-09, revision pass; both findings hold on `be363db` and are fixed in place). (1) D now has an over-age fixture whose fence is still inside `W_completing`: it must end at `Aborting@E+1`, because residency is judged first (`0016:1919-1927`, `:2191-2198`). The "left exactly as seeded" fixture is qualified as not over-age, and a new negation (15′, fence age judged first) turns D red. (2) The gate is now a declared prerequisite: `Depends on: 1176`, with the #1176 and #1019 conflicts dropped. `Conflicts with: 1085` is added, because the dependency would otherwise put this child in #1085's wave, and both edit `gc.rs`. The re-pointing from #1083 to #1176 had silently reversed the order, because the driver builds the lower name of a conflict pair first (`waves.py:209-221`) and `issue_1098` sorts before `issue_1176`. The `G_orphan` leg, Falsifiability and Impact now describe one base (`main` plus #1175 and #1176, and #1085 when the same run accepts it) and one fixture contract. #1019 and #1099 are merged, so the stale wave narrative is gone. Cost for the human to weigh: this child now waits for #1176's acceptance.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — T3 Runtime — Confirm the first-attempt FDB/TiKV calibration evidence and its deployment applicability — neither backend was timed in these reruns, frozen logs contain no measurements, and the source's figures describe single-node topology; review-calibration.log:25, review-calibration.log:33, and crates/core/src/multipart/knobs.rs:237.; T4 Contribution — Confirm path-based merged and closed/rejected prior art for the full changed surface — the brief records the reaper-path search, but the supplied one-commit target cannot settle the calibration/GC history; brief.md:345 and review-prior-art.log:1; the unresolved batch-review defect is detailed below.; T5 Judgment — Repair the dangling `seed_of` documentation link so the new calibration helper does not break private-item documentation builds under the repository's deny policy; crates/metadata-conformance/src/lib.rs:1654, Cargo.toml:293, and review-rustdoc.log:11.; **Residency-first under a fence stamped ahead is claimed but never tested.** `crates/custodian/src/reaper.rs:118-119` promises "the ceiling is judged before the fence's stamp is read, so a fence stamped ahead never keeps an over-age session". This is 0016's residency-first rule (`0016:1919-1927`). I swapped the `ahead(fenced_at)` hold above `over_age` in `judge_completing` (`reaper.rs:1133-1139`). All 49 `wyrd-custodian` reaper unit tests and all 8 integration legs still pass. The failing case: a session with `created_at = now − 40 d` and `fenced_at = now + DELTA_CLOCK_MILLIS + 1` must end at `Aborting@E+1`, but the mutant holds it as `stamp-ahead-of-clock` instead. The tick test's over-age row uses `fenced = T`, which is not ahead (`crates/custodian/src/reaper/tests.rs:856`). Fix: add one row (over-age, fence ahead → `assert_fenced_to_aborting`) to `the_completing_arms_judge_at_their_exact_and_neighbouring_ticks`.; **The `created_at` clock guard for `Completing` never runs and can be deleted with no test failing.** `reaper.rs:1123-1132` is listed as MISS in `gate-logs/C4-diff-cov.log`, and deleting the block leaves 49/49 unit and 8/8 integration tests green. The branch matters when a server's clock was set back between Create and Complete. Example: `created_at = now + 1 h`, `fenced_at = now − 16 min`. With the guard, the session is held as `stamp-ahead-of-clock`. Without it, `over_age` saturates to 0, the fence stamp is not ahead, and the session is rolled back. The module doc (`reaper.rs:117-118`) and `08-crosscutting-concepts.md:113` ("its creation … is held the same way") both promise the hold, so it needs a tick test like the `Open` one.; **`knobs.rs` now disagrees with itself about calibration.** `crates/core/src/multipart/knobs.rs:226` says `SLOWEST_OP_MILLIS` is "a bound the calibration held on both networked backends". But `MAX_BATCH_OPS` still says "**Uncalibrated.** … this slice has no backend to measure … must replace `SLOWEST_OP_MILLIS` with a measured figure" (`knobs.rs:257-260`), and `:247`/`:252` still say "the assumed latency". The brief's "replace only the 'assumed, not measured' wording" was followed literally, but a reader of `B_ops` now gets two opposite answers in one file. Reword `:247-260` to match (or point to `:226`). No constant changes.; `crates/metadata-conformance/src/lib.rs:1654`: The new `seed_of` intra-doc link names no item. The crate inherits `broken_intra_doc_links = "deny"`, so documenting private items (`cargo doc -p wyrd-metadata-conformance --no-deps --document-private-items`) fails on this link. Replace it with plain text referring to the returned seeding batch. Confirmed against the target source and the frozen `T4-batch-review` finding.; T4 batched multi-pass rubric review (3x codex, union, triaged) FAILED (gating) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Failing gate: C4 diff coverage: changed lines executed by the patch's tests (advisory) — diff coverage 74.5% — 237 of 318 instrumentable changed lines executed (below the 80% floor); 318 of 1190 changed lines
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/wyrd/wyrd-pdca/results/issue_1098/review-
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T3 Runtime — Decide whether the unmeasured replicated-cluster latency is acceptable before merge — the documented timings cover single-node clusters, and supplied gate logs contain no live calibration measurements establishing the 2.5-second budget on the deployment topology; `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `brief.md:311`.; **The deployed GC grace is no longer tied to the lease TTL its own doc says it covers.** Before this patch, `GC_GRACE_WINDOW_MILLIS = crate::cli::LEASE_TTL_MILLIS`. Now it is `wyrd_custodian::gc::G_ORPHAN_MILLIS` (`crates/server/src/custodian.rs:121`), a separate `60_000` literal (`crates/custodian/src/gc.rs:334`). Nothing checks `LEASE_TTL_MILLIS` (`crates/server/src/cli.rs:115`) or the gateway's `DEFAULT_LEASE_TTL_MILLIS` (`crates/server/src/lib.rs:121`) against it. The doc at `custodian.rs:99-106` still says the grace "reuses the LONGER of the two" lease timescales, so that "the deployed floor is no shorter than the grace the write path already relies on". Meanwhile `RESTORE_GRACE_WINDOW_MILLIS = LEASE_TTL_MILLIS` (`cli.rs:136`) still follows the TTL. Concrete case: raise `LEASE_TTL_MILLIS` to `90_000`. Before the patch, the deployed GC grace became 90 s. Now it stays 60 s, shorter than the CLI's pending lease, the post-restore grace and GC grace drift apart, and the build stays green. Fix, inside the lines this child owns: add `const _: () = assert!(crate::cli::LEASE_TTL_MILLIS <= GC_GRACE_WINDOW_MILLIS);` and the same check for `crate::DEFAULT_LEASE_TTL_MILLIS` beside the existing asserts at `custodian.rs:131-135`. A related point: the `G_orphan` boundary test passes `G_ORPHAN_MILLIS` straight into `GcContext` (`crates/custodian/tests/gc.rs:1873`). So the claim that it pins "the value that runs, not a copy" rests only on `custodian.rs:121`, which no test reads.. Deferred, not addressed here: 4 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 3 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 3): rebuilding for the implementation-level findings — T3 Runtime — Confirm the retained first-attempt calibration evidence and decide whether the unmeasured replicated topology is acceptable — feature compilation succeeds, but these reruns and frozen gate logs contain no live backend timings, and the documented single-node figures do not exercise replica-network latency (`brief.md:311`, `target/crates/core/src/multipart/knobs.rs:232`, `target/crates/core/src/multipart/knobs.rs:240`, `review-fdb-compile.log:46`, `review-host-tikv.log:201`).; T4 Contribution — Confirm merged and closed/rejected prior art for the full changed surface — the path-by-path local investigation finds only one synthetic base commit and no remotes; the brief records the reaper search but does not supply complete calibration/GC history (`review-prior-art.log:1`, `review-prior-art.log:64`, `brief.md:345`).. Deferred, not addressed here: 5 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v3/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 4 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 4): rebuilding for the implementation-level findings — T3 Runtime — Accept the unchanged 2.5-second budget for the intended deployment or require representative measurements — live FDB/TiKV were not exercised here, frozen logs contain no timings, and source-reported single-node measurements exclude replica latency and multi-region commits; `target/crates/core/src/multipart/knobs.rs:232`, `review-calibration-environment.log:9`, `brief.md:311`.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v4/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 5 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 5): rebuilding for the implementation-level findings — T3 Runtime — Choose the supported network-latency envelope or #655 budget revaluation, and confirm the retained raw measurements — source-reported TiKV at 2 ms takes 2.66 s and FDB at 10 ms takes 2.94 s against 2.5 s; live replicated backends were not exercised here, so timing evidence rests on source-reported results, not these reruns; `target/crates/core/src/multipart/knobs.rs:249`, `target/crates/core/src/multipart/knobs.rs:252`, `brief.md:311`, `review-calibration-environment.log:3`.; **The claim that a test pins the deployed GC grace to `G_orphan` is false.** `crates/server/tests/custodian_gc.rs:462-464` says its boundary legs "pin that the deployed loop honours `G_orphan` itself". `crates/custodian/tests/gc.rs:1826-1829` says the same. I changed `crates/server/src/custodian.rs:123` back to `const GC_GRACE_WINDOW_MILLIS: u64 = crate::cli::LEASE_TTL_MILLIS;`. It still compiles: every compile-time assert at `custodian.rs:129-144` holds at 60 000. All 17 `custodian_gc` tests still pass. No test can tell the two apart, because both constants are 60 000. This is the gap round 2's carry-forward named ("rests only on `custodian.rs:121`, which no test reads"), and switching `GRACE_MILLIS` to read `G_ORPHAN_MILLIS` does not close it. Runtime behaviour is the same today, so this is a claims fix, not a logic fix. Reword both comments to say the wiring holds by construction at `custodian.rs:123` and the value is pinned at `crates/custodian/tests/gc.rs:1846-1848`. In the same pass, fix two stale comments the patch left: `crates/custodian/tests/gc_mark_sweep.rs:16` and `:102-103` still say `GC_GRACE_WINDOW_MILLIS` = `LEASE_TTL_MILLIS`, which is no longer true.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v5/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
