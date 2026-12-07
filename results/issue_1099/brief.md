# custodian: a `Completed` multipart session exits after a full retry window — `W_tombstone` expiry and the publication stamp (1017 part 2 of 2)

> Do reads ONLY this file. Split from #1017 (third slice of #625) on 2026-11-23. Every
> round-3 finding lives here; they are binding requirements below, not hints. Plan of record:
> proposal 0016, `docs/design/proposals/draft/0016-multipart-commit-protocol.md`. Read before
> writing code: the tombstone rules (`0016:899-910`, `:965-969`), the exit table row
> (`0016:574`), the terminal predicate (`0016:2204-2215`), the tombstone clock row
> (`0016:2520`), the foreign-clock rule (`0016:2277`) and X33 (`0016:2572`). The sibling
> (#1098) owns `Completing`. Do not touch its arms.

- **Slug:** multipart-tombstone-expiry
- **Track:** alpha
- **Kind:** enhancement (design proposal)
- **Defect:** a `Completed` multipart session never leaves the store, and the window that should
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
- **Success criterion:** a NEW test file `crates/server/tests/multipart_reaper_tombstone.rs`.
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
- **Falsifiability:** RED on this child's base, which is the driver's integration line, not bare
  `main`.
  - **Build base.** `main` (e839e76) has no reaper or retirement leg: no
    `crates/custodian/src/reaper.rs`, `retirement.rs`, `retirement/sessions.rs` or
    `crates/server/tests/multipart_reaper.rs`. The base is the run's integration line, which
    the driver records in the bundle's `stack-base` and hands the verify gate as
    `$PDCA_VERIFY_BASE` (`src/pdca_harness/gates.py:574-580`). Today that line is
    `pdca-integration/main-r9dd123c9ed70` (6e44de9, on `origin`). It carries #1011, #1061,
    #1062, #1013 and #1015 (427e5ec), and every file this brief cites. The driver enforces the
    order: while #1015's PR #1097 is unmerged, a run that does not also name 1015 holds this
    bundle rather than build it on a base without #1015 (`src/pdca_harness/flow.py:681-767`,
    #647).
  - **#1098 is not a prerequisite.** The two only conflict (shared files), so #1098's accepted
    result is on the line only if the scheduler ran it in an earlier wave. Nothing here may rely
    on #1098's code. #1016 and #1018 likewise conflict and are not built on.
  - **Do's guard.** If the tree Do is handed lacks `crates/custodian/src/reaper.rs`, stop and
    raise a §6 blocker. Never re-create #1015's (or #1098's) code in this patch.
  - **What goes red.** On that base every tombstone is retained, so G's expiry legs and L fail.
    The base never names a foreign `Completed` session held, so E's first bullet fails. E's
    residue bullet is a guard, already green on the base (its retirement leg drains foreign
    sessions); it stops Do from skipping a foreign session wholesale.
  - **The test file.** The verify gate classifies on **added** test files
    (`engine/scripts/run-verify.sh:138-144`), so the new file is the discriminator. It MUST
    compile against the base: it reaches production through the CLI, the deployed run loop's
    existing public entry, raw seeded records and base-era functions such as
    `complete_answer`, and imports no symbol this slice adds. Otherwise the red run cannot
    build, and the gate reports UNVERIFIABLE, not red.
  - **The stamp** cannot be red-tested from that file: the API it changes is not on the base.
    Its evidence is the appended regressions and the DST row in `Verification posture`, each
    with a recorded negation.
- **Invariant to restore:** a `Completed` session answers an identical Complete retry with
  `AlreadyCompleted` for a full `W_tombstone`, counted from the stamp its own publication
  commit carries. After that, and once nothing is owed for it, its record and admission slot are
  released (`0016:574`, `:965-969`, `:2211`). A session stamped under a clock the reaper does
  not read is never judged (`0016:2277`). C-1 applies.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:** 1015
- **Conflicts with:** 1098, 1016, 1018, 670
- **Ordering note:** `Depends on: 1015` because the reaper pass and the retirement leg this child
  changes are #1015's (COMPLETE, PR #1097 open). `Conflicts with: 1098` because both edit `ReaperPolicy`
  (`crates/custodian/src/reaper.rs`), `crates/dst/tests/custodian.rs`, the multipart bullets of
  `08-crosscutting-concepts.md`, and `crates/server/src/custodian.rs`. They have no build-on
  dependency; #1098 runs first. `Conflicts with: 1016, 1018` for the same shared files: #1016
  edits `crates/server/src/custodian.rs`, `custodian_gc.rs` and `06-runtime-view.md`, and #1018
  edits `crates/dst/tests/custodian.rs`, `06-runtime-view.md` and `08-crosscutting-concepts.md`.
  Both run first.
  - **#670** is the first production caller of the Complete API this child changes. With the
    edge they never build blind on one base. If #670 is on your base, update its call site.
    Otherwise #670 builds on the new API.
  - **#1019's** `Depends on` names this child, in place of #1017.

  This child owns:
  - the tombstone judgment in `crates/custodian/src/reaper.rs`, `retirement.rs` and
    `retirement/sessions.rs`, with their unit tests;
  - the Complete path in `crates/core/src/multipart/complete.rs` (and
    `crates/core/src/staged_publication.rs` if the stamp needs it), plus the appended
    regressions in `crates/core/tests/multipart_complete.rs`;
  - the tombstone DST rows in `crates/dst/tests/custodian.rs`, and the new test file;
  - the tombstone text in `08-crosscutting-concepts.md`, `06-runtime-view.md` and
    `05-building-block-view.md`.

  **Narrow exceptions in #1016's files**, granted at the round-1 and round-2 sign-offs:
  - **`custodian_gc.rs`:** change ONLY the timestamp or age in
    `deployed_retirement_leg_waits_for_the_whole_operator_fleet_and_keeps_completed_tombstones`
    (`crates/server/tests/custodian_gc.rs:1406`), so its completed upload is inside the window
    when asserted. Keep every partial-fleet assertion, and keep the change base-neutral.
  - **`crates/server/src/custodian.rs`:** the tombstone input and its wiring, nothing else.
    Today both reaper paths build that input in this file: the deployed loop sets
    `tombstone: policy.tombstone()` in its `ReconstructionContext` literal (`:624-628`, policy
    built at `:588-590`), and the one-shot builds its `ReaperContext` in
    `reap_abandoned_uploads_once` (`:463-490`). Replacing `Retain` with a per-session
    judgment (Scope) may need those expressions to hand the judgment its window and the loop's
    own clock source (`WALL_CLOCK_SOURCE`, imported at `:78`, the value both contexts already
    use at `:478`, `:637`). So Do may change, in this file only:
    - the tombstone input expression in the deployed loop's `ReconstructionContext` literal, and
      the stale comments above it (`:588-589`, `:624-627`), which say every `Completed` session
      keeps its record;
    - the one-shot's context construction (`:473-480`), only if the record-only path needs the
      same input.

    Every other line of the file stays as it is: `operator_fleet_size` and the partial-fleet
    gating, the scrub/reconstruction/GC passes, and #1016's deployed shapes. #1098's change to
    the GC grace constant (`:115-124`) is #1098's.

  **The existing tombstone literals must keep compiling unchanged.** About 60 struct literals
  set `tombstone: Tombstone::Retain` or `Tombstone::Elapsed` across `crates/custodian/tests`,
  `crates/chunkstore-grpc/tests`, `crates/dst/tests/custodian.rs` and
  `crates/server/tests/custodian_day_one.rs`. The change to the input must not force edits to
  them, and `Retain` / `Elapsed` keep their meaning. If Do finds it cannot avoid that, raise a
  §6 item rather than edit those files.

  Nothing else in `crates/server/*`. If more is needed, raise a §6 item.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/multipart_reaper_tombstone.rs`, a **NEW** file, not
  `#![cfg]`-gated. Copy the one-shot driver and seeders from
  `crates/server/tests/multipart_reaper.rs` (`:89-130`, `:197-255`, `:324-441`) and the
  deployed-loop driver from `crates/server/tests/custodian_gc.rs` (`:337-517`). Do not share
  them. The stamp regressions are appended to the EXISTING `crates/core/tests/multipart_complete.rs`,
  and the DST rows to the EXISTING `crates/dst/tests/custodian.rs`.
- **Verification posture:** red→green at Check for G, E and L. The stamp is evidenced at C4-ci
  instead, because its API is not on the base (see Falsifiability).
  - **When the window starts (decided 2026-11-23).** 0016 puts the stamp in the flip batch
    (`0016:2520`) and judges `now - completed_at > W_tombstone` (`0016:2211`). So the stamp is
    read on the session's clock **after the last segment write**, and immediately before the
    flip batch is built and sent: nothing else is awaited between the reading and the send.
  - **The accepted cost: the flip commit's own latency, from send to landing, comes off the
    client's window.** No 5-second deadline bounds it on every backend. 0016's 5 s
    (`0016:622`, `:1477`) is FoundationDB's transaction envelope, not a deadline the trait
    imposes. What bounds a **successful** flip is each backend's own deadline, and two are
    configurable:
    - TiKV: the whole commit runs under `WYRD_TIKV_OPERATION_TIMEOUT_MS`, default 50 s
      (`crates/metadata-tikv/src/lib.rs:169-181`, applied at `:1359-1365`);
    - FoundationDB: a transaction older than 5 s fails as not committed (`1007`), under a
      driver deadline `WYRD_FDB_TRANSACTION_TIMEOUT_MS`, default 10 s
      (`crates/metadata-fdb/src/lib.rs:367-388`);
    - redb: no deadline, local I/O only (`crates/metadata-redb/src/lib.rs:23-34`).

    So with defaults a client keeps at least 70 s of the 120 s window on TiKV. A commit past
    its deadline returns an **unknown outcome**, and a recovery read after the window is 0016's
    registered X33 (`0016:2572`), not a defect here. Document this in the `W_tombstone` doc:
    the window starts at the stamp, the flip's latency comes off it, both deadline variables
    by name, and that a deadline configured at or above `W_tombstone` leaves no retry window.
    The reaper adds no margin beyond 0016's predicate. Adding a startup check or a new latency
    guarantee is not this child's; if Do judges the cost unacceptable, raise a §6 item.
  - **Appended stamp regressions** (C4-ci), in `crates/core/tests/multipart_complete.rs`:
    - a Complete whose segment-write phase takes longer than `W_tombstone` records a stamp no
      earlier than the clock reading after its last segment write, so an identical retry right
      after publication answers `AlreadyCompleted`;
    - a delayed **successful** flip (the store holds the commit for a delay `D < W_tombstone`
      before landing it): the stamp is the reading taken immediately before the flip's send,
      not one taken before the segment phase or before the flip was built. Assert the retry
      behaviour too: an identical retry straight after the Complete returns answers
      `AlreadyCompleted`, and the window left at that moment, measured on the session's clock,
      is `W_tombstone − D`, no less.
  - **Publish to the store that was verified.** The publication commit goes to the same store
    whose segment records Complete verified. No public API lets a caller verify segments in one
    store and flip in another. If Do splits publication into phases, a regression shows a second
    store is refused. Keeping publication behind the one store-owning call is the simpler way to
    meet this.
  - **Per-session clock identity** (unit tests, C4-ci). The tombstone judgment reads the reaper
    context's clock and `clock_source`, never a fixed name in `ReaperPolicy::default()`. A
    logical-clock context holds a wall-stamped tombstone as foreign and expires one stamped
    under its own name. Also test exact and neighbouring ticks of `W_tombstone`, and a stamp
    ahead of the reaper's clock by more than `δ_clock` being held.
  - **Seeded DST**, appended to `crates/dst/tests/custodian.rs`:
    - **The Complete/reap race.** The publication stamp is driven from the reaper's own
      `ManualClock`, never frozen at fence time. The winning flip's tombstone survives every
      reap inside `W_tombstone`, an identical retry answers `AlreadyCompleted`, and the record
      is gone once the window has passed and nothing is owed.
    - **A crash at each step of the tombstone's terminal delete,** with no I/O after the crash
      point. The state at that point is asserted, and the run converges with the count at its
      true value.
  - **Negations** recorded in `build-notes.md`, each turning the named evidence red:
    - revert the stamp change ⇒ both appended regressions **and** the DST race row (round 3:
      all nine `reaper_*` rows stayed green);
    - swap the deployed input back to `Retain` ⇒ L;
    - (4) walk `sidx:` for `Aborting` only, not `Completed` ⇒ G's residue leg;
    - (5) fire the terminal delete before `sidx:` is observed empty ⇒ G;
    - skip the clock guard for `Completed` ⇒ E;
    - skip a foreign `Completed` session wholesale (no `sidx:` walk, no `retire:` drain) ⇒ E's
      residue bullet;
    - judge on a fixed clock name instead of the context's ⇒ the clock-identity unit test.
- **Production reach:**
  - **Expiry** runs in the deployed loop now (`crates/server/src/custodian.rs:628`) and in the
    one-shot, through the retirement leg's terminal delete.
  - **The stamp** is in core's Complete, which has no production caller yet
    (`crates/core/src/multipart/complete.rs:299`; the server seam body is a stub,
    `crates/server/src/lib.rs:842-854`). It is honoured by the core regressions and DST now.
    Production reaches it when #670 wires `CompleteMultipartUpload`.
- **Scope:**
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
- **Repro instruction:** on the base (the integration line carrying #1015; see Falsifiability):
  1. Seed a local-clock `Completed` session whose `completed_at_millis` is far past
     `W_tombstone`, with no obligation, an empty `sidx:` range and `mpuctl` counting it.
  2. Run `wyrd custodian --data-dir <dir> --reap-abandoned-uploads`, and reopen.

  The record is still there and the count is unchanged.
- **Citations expected:** `path:line` for every change. Mirror these peers:
  - the terminal delete it feeds (`crates/custodian/src/retirement/sessions.rs:912-935`);
  - the reaper's clock guard and the `Open` foreign hold (`crates/custodian/src/reaper.rs:826-843`);
  - the tombstone answer table (`crates/core/src/multipart.rs:5623-5640`);
  - the stamp's current doc (`crates/core/src/multipart/complete.rs:278-297`);
  - the deployed loop's tombstone input (`crates/server/src/custodian.rs:590`, `:628`);
  - the test mechanics (`crates/server/tests/multipart_reaper.rs:197-255`,
    `crates/server/tests/custodian_gc.rs:458-470`).
- **Prior-art check (triage cycles):** by path. `retirement/sessions.rs` gained the terminal
  delete with the `Retain` input in f54db83 (#1013, PR #1082 open). `complete.rs`'s stamp
  arrived with 10f03fd and a0a6479 (flat and segmented publication) and 790214d (unknown-outcome
  recovery). No merged, open or closed PR measures `W_tombstone`. The only earlier attempts are
  #1017's own unmerged rounds (`results/issue_1017/iteration-v1..v3`). Their round-3 findings
  are the requirements above. Re-run by path on your base.
- **Disposition hint:** likely-fix

Plan-review response: all four findings addressed in place. (1) The flip-latency cost is
restated against the real backend deadlines (TiKV 50 s and FDB 10 s by default, both
configurable; redb none), not a 5 s bound, and the delayed-flip regression now asserts the
retry answer and the window left. (2) E adds a foreign tombstone with `sidx:` and `retire:`
residue that must drain while the record and slot stay, plus a whole-session-skip negation.
(3) The `crates/server/src/custodian.rs` exception now covers the tombstone input wiring of the
deployed loop and the one-shot, with the ~60 existing `Tombstone::Retain|Elapsed` literals
required to compile untouched. (4) Falsifiability names the build base (the integration line
carrying #1015, enforced by `stack-base` and the #647 hold), states that #1098 is a conflict and
not a prerequisite, and adds a Do stop if the reaper code is missing.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/multipart/complete.rs:1652`: After a stamped flip returns, `sent_flip` rebuilds the entire `FlipPlan::flip`, although callers only use its `completed` and `publication` fields. This also clones a superseded flat chunk map and serializes every retirement obligation into a discarded `WriteBatch` (`crates/core/src/multipart/complete.rs:1900`). Preserve the completion bytes and response from the stamped construction, or extract their construction from the write contribution, to avoid this extra allocation and serialization on successful, conflicting, and unknown-outcome rounds. Keep the existing preflight checks.. Deferred, not addressed here: 6 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
