# Design proposal — issue 1019 / mpu-foreign-clock-expiry

> Do reads ONLY this file. Plan of record: proposal **0016**,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md`, as it stands in the checkout.
> **Read before writing code:**
> - decision 6's foreign-clock skip and its operator exit (`0016:1889-1907`, `:1986-1998`);
> - the terminal predicate (`0016:2206-2217`);
> - implementation order point 3 (`0016:255-262`).
>
> This is the second half of FU-6. It builds on the sibling child #1018 (merged, PR #1103), which
> created `wyrd mpu` and its `abort` verb. The same interim-surface exception applies (Eduard
> Ralph, 2026-07-25, "deviation granted as we can't wait for 0008"), with the same three terms:
> host-access authority, no bulk form, migration owed to M8.
>
> **Narrowed at Plan (Eduard Ralph, 2026-12-03).** The issue's second half — the foreign-clock
> **alarm** — already ships on `main` with #1015. `emit_foreign`
> (`crates/custodian/src/reaper.rs:1338-1350`, called at `:826-829`) emits the audit event
> `reaper-foreign-clock` and the counter `reaper_foreign_clock_sessions`. It carries `mpu:<id>`
> and the session's `clock_source`, fires once per foreign session per pass whatever the state,
> and never fires for an owned-clock session. It is tested at
> `crates/custodian/src/reaper/tests.rs:671` and `crates/server/tests/multipart_reaper.rs:789`.
> That leg could not go red, so it was dropped with its test file. This brief is the **expiry
> verb** only.
>
> **Citations are verified on `origin/main` @ `48057b1`** (2026-12-03).

- **Slug:** mpu-foreign-clock-expiry
- **Track:** alpha
- **Kind:** enhancement (design proposal)
- **Goal:** a `Completed` session stamped under a clock the reaper does not own gets an exit. An
  operator authorizes its terminal expiry with `wyrd mpu expire`, and the custodian's ordinary
  terminal delete then ends it.
  - Today nothing ends such a session. Its tombstone window is measured from a stamp under a
    clock the reaper does not own (`0016:2209-2210`).
  - Abort does not apply to a terminal session (0016 iteration-9 finding 11; the refusal is
    `crates/server/src/cli.rs:3594-3600`).
  - So the session keeps its record and its admission slot for good. `MAX_SESSIONS` of them is a
    permanent `503 SlowDown` (`0016:255-262`).
- **Success criterion:** one NEW test file, `crates/server/tests/multipart_operator_expire.rs`.
  Every leg is asserted on durable store state, read back after the command, or on the command's
  exit status and stderr.
  - **(D1) The verb authorizes.** Seed a `Completed` session whose `clock_source` is not the
    reaper's. `wyrd mpu expire --upload-id <ID> --data-dir <DIR>` exits 0. The authorization is
    **durable** (read back from the store), and the session record is **still present**: the verb
    deleted nothing.
  - **(D2) The custodian consumes it.** The **next pass of #1015's operator one-shot** (argv,
    `wyrd custodian --data-dir <DIR> --reap-abandoned-uploads`) performs the ordinary terminal
    delete (`0016:2211-2217`):
    - the `mpu:` record is gone;
    - the surviving `slot:` records are gone;
    - `mpuctl.count` drops by exactly one.
  - **(D3) Only the authorized one.** An **unauthorized** foreign-clocked `Completed` session in
    the same store is still untouched after that pass.
  - **(D4) The delete still waits for the teardown, on the drain's existing schedule.** The
    terminal delete keeps its preconditions for an authorized session. It is deleted only once its
    owned `sidx:` range is empty and no `retire:` obligation names it.
    - **Retention.** The session record and `mpuctl.count` are unchanged after every one-shot that
      **ends** with an owned entry or such an obligation still present. They are also unchanged
      after the one-shot whose ledger walk clears the last obligation: the session leg runs
      **before** the ledger walk (`crates/custodian/src/retirement.rs:585-591`) and returns at the
      obligation scan while one stands (`crates/custodian/src/retirement/sessions.rs:930-935`).
      So that deletion can only come on a later pass. Owned `sidx:` entries drain inside the
      session leg itself, so for them D4 asserts only the "ends with" half.
    - **Bounded convergence.** After the last obligation and owned entry are gone, the session is
      deleted within `CONVERGE_RUNS` further one-shots, the sibling's bound and rationale
      (`crates/server/tests/multipart_operator_abort.rs:76-79`).
    - **Exactly one release.** Read `mpuctl.count` after every one-shot. It stays at the seeded
      value until the deletion, is exactly one lower from then on, and is never lower than that.
    - This leg asserts the base's drain ordering. It does **not** ask for a same-pass delete, and
      the patch MUST NOT reorder the session leg and the ledger walk.
    - Seeding hint: a one-shot is record-only. It holds an untrusted record rather than retiring it
      by chunk id (`crates/custodian/src/retirement.rs:402-420`), so an obligation can be made to
      outlast a pass.
  - **(D5) Refusals.** Each uses the handled exit status **1**, with a stderr message naming the
    state found, and writes nothing:
    - a session that is `Open`, `Completing` or `Aborting`;
    - no session record;
    - a `Completed` session whose `clock_source` **equals the local one**. Without this assertion,
      "authorize every tombstone" passes leg D.
  - **(D6) One session, flags only.** A second `--upload-id`, a wildcard, a positional argument,
    or any flag the verb does not take (a clock-source flag among them) is refused before the
    store is opened, and nothing is written.
  - **(D7) Idempotence.** Re-authorizing succeeds (exit 0) and changes no bytes.
  - **(D8) Round-trip.** Drive both cases from raw JSON through the codec
    (`wyrd_core::multipart::decode_session_record`, then `wyrd_core::metadata::encode`). The
    session record decodes and re-encodes byte-identically both with the field **absent** and with
    it **present**.
    - On the base, the field-present record is **refused at decode**, because the wire shape is
      closed (`#[serde(deny_unknown_fields)]`, `crates/core/src/multipart.rs:2451`). So this
      assertion goes red there.
    - The field present on a non-`Completed` state, and the spellings `false` and `null`, are
      decode errors.
  - **(D9) Abort points at expire.** `wyrd mpu abort` against a `Completed` session still exits 1,
    and its stderr now **names `wyrd mpu expire`**.
  - **(D10) The consumer judges `foreign` itself.** Seed raw JSON for a `Completed` session under
    `clock_source` `"wall"`, the clock the one-shot's reaper owns
    (`crates/server/src/custodian.rs:520-524`), that **carries the authorization field**. The verb
    would refuse to write this record (D5); a restore or a hand edit can still leave one. After
    `CONVERGE_RUNS` one-shots, the `mpu:` record, its `slot:` records and `mpuctl.count` are
    byte-identical to the seed. This is a guard leg: it is green on the base, where the record
    does not decode. It goes red under negation run 6.

  **Concurrency coverage (C4-ci evidence, appended to EXISTING test files).** The subprocess file
  runs one command at a time against redb, which holds an exclusive lock
  (`multipart_operator_abort.rs:5-9`). It cannot produce a rival writer or an unknown commit
  outcome, and the verb's CAS and its settle-by-re-read are new concurrent code. Target
  `AGENTS.md:203-205` requires seeded Tier-0 coverage for that. Both sets below call the new core
  function, so neither may be an added `tests/*.rs`. C4-verify builds every added test in **one**
  `cargo test` invocation (`engine/scripts/run-verify.sh`, the `TEST_ARGS` loop). A test that
  names a symbol this patch adds cannot build on the RED leg, so the whole leg would report
  UNVERIFIABLE. Appended to existing files, they are reverted on the RED leg and run under the
  gating C4-ci (`cargo xtask ci`, which runs `run_dst`, `xtask/src/main.rs:1749`).
  - **(X) Core, appended to `crates/core/tests/multipart_abort.rs`** beside its (O) leg
    (`:1387-1426`). Reuse its scripted wrapper (`OnCommit`, `:380-430`), extending it where a row
    needs a new action. One row each:
    - **Rival deletion.** Between the verb's read and its commit, the session record is deleted,
      as an authorized terminal delete would delete it. The verb's commit loses, and no `mpu:<id>`
      record exists afterwards: the verb never **resurrects** a deleted session. `mpuctl` is
      unchanged by the verb. The answer is `NoSuchUpload`, since nothing is in doubt.
    - **Rival authorization.** A rival expiry of the same session lands first. The verb's CAS loses,
      its re-read finds the session authorized, and it answers *already authorized* with nothing
      written by it.
    - **Unknown outcome, applied.** The answer is *authorized, unattributed*, never the
      acknowledged *authorized*. That mirrors `FencedUnattributed`
      (`crates/core/src/multipart/abort.rs:342-349`).
    - **Unknown outcome, applied and then deleted before the re-read** (`OnCommit::UnknownTornDown`,
      `:400`). The answer is `AbsentAfterDoubt`, never the `NoSuchUpload` that says nothing was
      written (`abort.rs:363-366`). A later verb, with nothing in doubt, answers `NoSuchUpload`.
    - **Unknown outcome, unapplied.** The settle re-reads and retries within the verb's round
      bound. It never reports authorization it did not see.
  - **(Y) DST, appended to `crates/dst/tests/custodian.rs`** beside `operator_abort_rows`
    (`:8886-9841`), reusing that module's fixtures. Seed a foreign-clocked `Completed` session and
    cut the verb at every instant of its run over the simulated-TiKV model, followed by the
    record-only drain, plus the unknown-outcome fates. The only reachable end states are: the
    session as seeded, unauthorized; or the session authorized, then gone, with `mpuctl` exactly
    one lower. A resurrected `mpu:` record, a count released twice, or a deletion without
    authorization fails the row.
- **Falsifiability:** RED is produced in-process on this child's wave base: `main` @ `48057b1`
  if it builds before 1083, or that plus 1083's fold if after (`$PDCA_VERIFY_BASE`). The command
  is `cargo test -p wyrd-server --test multipart_operator_expire`, over a temp-dir redb store and
  the `CARGO_BIN_EXE_wyrd` subprocess. 1083 changes no session record, no `mpu` verb and no
  terminal check, so every base red below holds on either base.
  - **On the base:**
    - `wyrd mpu expire` is refused as an unknown `mpu` verb (`cli.rs:3233-3246`, exit 2), so D1,
      D2, D5 and D7 fail;
    - every `Completed` session survives the one-shot (`Tombstone::Retain`,
      `crates/custodian/src/retirement/sessions.rs:924`);
    - D8's field-present case fails to decode;
    - D9's stderr lacks `expire`.
  - **The gate.** The dry run of `engine/scripts/run-verify.sh --classify` on this child's
    expected file set returns `ADDED_TEST crates/server/tests/multipart_operator_expire.rs`. The
    RED leg reverts every modified file and keeps the added test.
  - **The test may reference only base symbols.** Drive the verb and the one-shot as argv, and
    the codec through its existing public functions. Record in `build-notes.md` how many tests ran
    and failed in the RED leg.
  - **(X) and (Y) are not on C4-verify's RED leg.** They name the new core function, so they live
    in existing test files (Success criterion, *Concurrency coverage*). Their red is shown by
    negation runs 7 and 8, and their green by C4-ci.
- **Invariant to restore:** **no state of an upload session is absorbing, terminal states
  included.**
  - **Source:** 0016 invariant (3) and the exit table (`0016:568-580`). Also the accepted-costs
    row: "at worst `MAX_SESSIONS` slots, each behind an alarm naming the session and its
    `clock_source`". And implementation order point 3 (`0016:255-262`).
  - **Provenance:** the §6 *Storage lifecycle / reclamation* category, catalogue invariant **C-1**
    (`docs/principles.md` §5–§6: "every state has an actor that exits it in bounded time").
  - §1.2: the smallest change that restores the invariant.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Depends on:**
- **Conflicts with:** 1098, 1083
- **Ordering note:** **Intake-cap override (wyrd-pdca-P1).** Eduard Ralph, in this Plan session
  (2026-12-03), for this batch of 1083, 1098 and 1019: "ignore the cap".
  `scripts/plan-cap --track alpha --need 3` read `planned 4/6 (cap, track alpha) — room for 2,
  need 3`.

  **Scheduling.** The batch runs in three waves: 1019 and 1083 in either order, then 1098.
  Before the plan review this child sat in wave 0 beside 1083. The review's predicate finding
  added a `reconciliation.rs` edit, and that created the conflict with 1083.
  - **No `Depends on`.** The edges the notes asked to add are all satisfied on `main`
    (`48057b1`):
    - child-1 → #1018, merged as PR #1103;
    - #625's skip branch and one-shot → #1015, merged as PR #1097;
    - the terminal delete → #1013, merged as PR #1082.
    `625` itself must **not** be named: its bundle is PLANNED, and an out-of-batch dependency that
    is not COMPLETE aborts the run.
  - **`Conflicts with: 1098`.** Both edit `crates/core/src/multipart.rs` and the single multipart
    bullet of `docs/design/architecture/08-crosscutting-concepts.md:113`.
  - **`Conflicts with: 1083`** (added at plan review, 2026-12-03). This child now passes the
    consuming reaper's `clock_source` into the retirement leg. That edits both arms of
    `reconcile_step`'s retirement dispatch (`crates/custodian/src/reconciliation.rs:184-209`) and
    the leg's entry points (`crates/custodian/src/retirement.rs:548-583`). 1083 dispatches its
    cleanup from that same leg. Their doc edits remain disjoint (`06-runtime-view.md:78-90`
    against this child's `:92`/`:96`).
  - **The notes' `Conflicts with: 637` is moot.** Its children (661–664) are COMPLETE.
  - **Out of batch: #1099** (`W_tombstone`) will change the same terminal check
    (`retirement/sessions.rs:924`) and may add the publication stamp to the same `Completed`
    state. Whichever lands second carries the other's term. Keep 0016's predicate whole:
    `(Completed ∧ ¬foreign ∧ tombstone elapsed) ∨ (Completed ∧ foreign ∧ authorized) ∨ Aborting`.
  - **Release:** ships with or before #508. The PR MUST NOT be marked ready before sign-off.
- **Surfaces:** data
- **Difficulty:** high
- **Do model:** opus
- **Size estimate:** ≈90–140 KB. That covers the session field and codec; the CAS verb in core
  and CLI; the terminal-check term and its clock-identity plumbing; the abort message; the new
  test file with copied helpers; the core (X) rows; the DST (Y) rows; and the docs. Calibration:
  the sibling #1018 (`a2598d8`) was 194 KB, of which 1,033 lines were DST rows. Plan review
  raised this from ≈40–55 KB once the concurrency coverage was required.
- **Scope:**
  - **The `expire` verb.** Exact argv: `wyrd mpu expire --upload-id <ID> --data-dir <DIR>`, plus
    `--metadata-backend <B>` and the log flags. Flags only, one `--upload-id`, no clock-source
    flag: the same strict parse as `abort` (`MPU_ABORT_FLAGS`, `cli.rs:3251-3257`).
    - It records the operator's authorization as **one additive optional field on the `mpu:`
      session record**. The field is **absent** unless authorized (never `false`), omitted by
      `skip_serializing_if`, and accepted at decode only on a `Completed` session.
    - The field is written by a CAS on the session's exact bytes (`require(mpu == prior)`).
    - **Write the reason accurately.** The rule is `AGENTS.md` *Serialization identity*
      (`AGENTS.md:185-188`), plus the session record's own statement of it: every session
      transition is a CAS on the record's exact bytes, and decode is a canonicalisation check
      (`crates/core/src/multipart.rs:2483-2516`). It is **not** 0016's `:475-491` argument about
      `renew_pending`, which concerns `pending:`/`sidx:` entries, not the session.
    - The verb takes the local clock-source identity from the **same definition the deployed
      reaper is built with**: `WALL_CLOCK_SOURCE` (`crates/core/src/multipart.rs:2442`), used by
      `reaper_pass` (`crates/server/src/custodian.rs:520-524`), which every reaper shape and the
      one-shot go through. Never a new literal or a flag.
    - It **deletes nothing itself**. Like abort, it prints the one-shot that ends the session,
      spelled for the store it acted on.
  - **The custodian: the terminal-check term and the identity it reads.**
    - The terminal delete's check (`crates/custodian/src/retirement/sessions.rs:914-929`; the gate
      at `:924`) lets a `Completed` session through, whatever the tombstone input says, **only
      when** it carries the authorization **and** is foreign to the consuming context: its
      `clock_source` differs from the clock source of the reaper this step runs. Everything after
      that gate is unchanged: the obligation scan, the slot deletes, and the `mpuctl` release.
    - **Plumbing, crate-private.** The leg's context, `Drain`
      (`crates/custodian/src/retirement.rs:579-583`), gains the consuming reaper's clock-source
      identity as an `Option<&str>`. It is set from `ReaperContext::clock_source`
      (`crates/custodian/src/reaper.rs:341`, unchanged) at the two retirement calls in
      `reconcile_step`: the fleet arm, `reaper.map(|r| r.clock_source)`
      (`crates/custodian/src/reconciliation.rs:184-195`), and the record-only arm, `reaper.clock_source`
      (`:196-209`). It reaches `Drain` through `reconcile` (`retirement.rs:548-555`) and
      `reconcile_record_only` (`:564-575`). Both are `pub(crate)`. `ReconstructionContext`, the
      public `Tombstone` and every test construction of them stay unchanged.
    - **No reaper in the step** (the fleet arm with `reaper == None`, `reconciliation.rs:263-265`)
      gives no identity. The authorization is then **not** honoured, and the session falls to the
      tombstone input as today. A session whose foreignness cannot be established is never deleted
      on the authorization.
  - **One message change in the sibling's code.** Abort's `Completed` refusal
    (`cli.rs:3594-3600`) names `wyrd mpu expire`. Keep the phrase its test asserts ("abort does
    not apply to a terminal session", `crates/server/tests/multipart_operator_abort.rs:736-740`).
  - **Docs** (`AGENTS.md:169-172`):
    - `docs/design/architecture/06-runtime-view.md` §6.7: the operator-exit paragraph (`:96`) and
      the terminal-delete paragraph (`:92`);
    - `docs/design/architecture/08-crosscutting-concepts.md`: the multipart bullet (`:113`);
    - the `wyrd` usage text (`cli.rs:511-522`).

    They cover the verb, the session field, and the **operator runbook line**: when the
    `reaper-foreign-clock` alarm names a session, run `wyrd mpu abort` for `Open`/`Completing`
    and `wyrd mpu expire` for `Completed`. wyrd has no standalone runbook file; §6.7 and the
    usage text are where operators read this verb family.

  **Out of scope:**
  - the foreign-clock alarm (shipped, #1015), and any edit to `crates/custodian/src/reaper.rs`
    (the plumbing reads `ReaperContext::clock_source` as it stands);
  - any change to the drain's schedule: the session leg runs before the ledger walk
    (`retirement.rs:585-591`), and D4 asserts that order;
  - holding an unauthorized foreign `Completed` session in the reaper's pass outcome;
  - the abort fence and its existing DST cases (#1018); this child appends its own (X)/(Y) rows
    beside them and edits none;
  - `W_tombstone` and the publication stamp (#1099); the reaper's windows, clock guard and
    teardown mechanics (#1015/#1098);
  - record classes and the state machine (#693/#658/#659);
  - S3 wire verbs (#508); the 0008 plane;
  - FU-2 / FU-3 (#630) / FU-4;
  - ADRs, specs and 0016.
- **Repro instruction:** on `origin/main` @ `48057b1`, follow #1018's subprocess recipe
  (`crates/server/tests/multipart_operator_abort.rs`):
  1. Seed raw JSON into a temp-dir redb store: the `mpuctl` ledger, and a `Completed` session
     under `clock_source` `"logical"` (the helpers `session` and `completed`, `:367-399`).
  2. Drop the store.
  3. Run `CARGO_BIN_EXE_wyrd mpu expire --upload-id <ID> --data-dir <DIR>` with a bounded wait:
     refused as an unknown verb, exit 2.
  4. Run the one-shot: the session is untouched.
- **External dependencies:** `typos`, `docs-renderer`, `cmake (tikv-client build dep)`
  - The criterion needs only the base toolchain.
  - `typos` and `docs-renderer` cover the docs inside `cargo xtask ci`.
  - `cmake` is needed by the gating `host-tikv` row, which compiles `wyrd-server --features
    tikv` on every Check and publish (this child edits `cli.rs`'s backend dispatch). It was not
    installed on this host on 2026-12-03.
- **Test file:** `crates/server/tests/multipart_operator_expire.rs`, a **NEW** file, not
  `#![cfg(...)]`-gated.
  - **Copy, don't share,** the helpers from `crates/server/tests/multipart_operator_abort.rs`:
    - the store wrapper with its verb runner and one-shot runner (`:92-244`);
    - `run_bounded` and its kill guard (`:245-300`);
    - `canonical`, `upload` and `nonce` (`:301-314`);
    - `ledger` (`:351-366`);
    - `session`, `completed` and `owned` (`:366-443`);
    - `session_gone` (`:481-493`).
  - A shared `tests/` module would itself count as an added test file.
  - Annotate every wall-clock read with its owning clock (`clippy.toml`, wyrd#619).
  - The (X) and (Y) rows are **appended** to `crates/core/tests/multipart_abort.rs` and
    `crates/dst/tests/custodian.rs`. They are never a second added file (Success criterion,
    *Concurrency coverage*).
- **Verification posture:** flippable red→green for leg D. Record these **negation runs** in
  `build-notes.md`, each turning the named leg red:
  1. The expiry verb performs the terminal delete **itself** ⇒ D1/D2. The verb would also bypass
     the empty-`sidx:` and no-obligation preconditions (D4).
  2. Authorize a locally-clocked `Completed` session ⇒ D5.
  3. The terminal check deletes an authorized session while it still owns an `sidx:` entry or an
     obligation ⇒ D4.
  4. Write the field as `false`/`null` when absent, or accept it on a non-`Completed` state ⇒ D8.
  5. Honour the authorization store-wide (flip the tombstone input) rather than per session ⇒ D3.
  6. Drop the consumption-side `foreign` conjunct, honouring the field whatever the session's clock
     ⇒ D10.
  7. Drop the `require(mpu:<id> == prior)` precondition from the verb's commit ⇒ (X)'s
     rival-deletion row (the record is resurrected) and (Y).
  8. Answer an unknown outcome as the acknowledged *authorized*, or an absence after doubt as
     `NoSuchUpload` ⇒ (X)'s unknown-outcome rows.

  Runs 7 and 8 exercise rows in existing test files. C4-verify reverts those files on its RED
  leg, so they are C4-ci evidence (gating `cargo xtask ci`, including `run_dst`). Record each
  run's red in `build-notes.md` with the row that failed.
- **Production reach:** production traverses all of it at Check.
  - The verb runs through the real CLI and a real store.
  - The authorization is consumed by the custodian's own terminal delete in the retirement leg.
    `reconcile_step` runs that leg after the reaper, record-only in the one-shot
    (`crates/custodian/src/reconciliation.rs:196-209`), and on the fleet in the deployed loop
    (`:184-195`).
- **Citations expected:** `path:line` for every change. Mirror these peers:
  - **The verb, core half:** `operator_abort` (`crates/core/src/multipart/abort.rs:405`). That
    means its outcome enum (`:335-367`), its bounded commit rounds (`ABORT_ROUNDS`, `:76`), and
    its settle-by-re-read on an unknown commit outcome.
  - **The verb, CLI half:**
    - `cmd_mpu` dispatch (`crates/server/src/cli.rs:3233-3246`);
    - `cmd_mpu_abort` (`:3280-3325`) with `MPU_ABORT_FLAGS` (`:3251-3257`);
    - `operator_abort_over_backend` (`:3350-3376`);
    - `operator_abort_answer` (`:3554-3617`) and its store spelling.
  - **The session codec:**
    - `SessionRecordWire` (`crates/core/src/multipart.rs:2444-2464`);
    - `SessionRecord` and its *Serialization identity* (`:2466-2531`);
    - `SessionState` (`:2340-2387`, internally tagged, `deny_unknown_fields`; `Completed` at
      `:2382-2386`);
    - `TryFrom<SessionRecordWire>` (`:2940`), `decode_session_record` (`:2990`) and
      `require_canonical` (`:2272`);
    - the one-spelling rule for an optional field (`de_content_type`, `:2389-2417`).
    State the field's one accepted position in the canonical bytes, as the record does for
    `segment_nonce`.
  - **The terminal delete:** `terminal` (`crates/custodian/src/retirement/sessions.rs:914-987`), and
    the `Tombstone` input it reads (`crates/custodian/src/retirement.rs:386-400`).
  - **The consuming identity:** `ReaperContext::clock_source` (`crates/custodian/src/reaper.rs:330-344`),
    set to `WALL_CLOCK_SOURCE` by `reaper_pass` (`crates/server/src/custodian.rs:520-524`); the
    retirement dispatch (`crates/custodian/src/reconciliation.rs:184-209`, `reap` `:259-279`); the
    leg's entry points and `Drain` (`crates/custodian/src/retirement.rs:548-583`).
  - **The concurrency rows:** the (O) leg and scripted wrapper of
    `crates/core/tests/multipart_abort.rs` (`:1387-1426`, `:380-431`), and `operator_abort_rows`
    in `crates/dst/tests/custodian.rs` (`:8886-9841`).
- **Prior-art check (triage cycles):** searched by path on `origin/main` @ `48057b1`, and in
  open and closed PRs.
  - `crates/server/src/cli.rs`'s `mpu` group came with `a2598d8` (#1018, PR #1103), and it has the
    `abort` verb only.
  - `retirement/sessions.rs` was last changed by `427e5ec` (#1015) and `f54db83` (#1013).
  - `git grep -i 'operator_expiry\|expiry_authorized\|mpu expire'` under `crates/` finds nothing.
  - `gh pr list --search "mpu expire"`: only merged #1103/#1097/#725/#627, none of which adds the
    verb. No open PR exists, and no closed or rejected PR covers it.
  - The bundle had a PLANNED brief on 2026-11-18 (listed in `results/issue_1014/split-proposal.md`).
    It was never built.
- **Disposition hint:** new-feature

## Motivation

0016 makes the operator verb the only exit for a session the reaper declines to judge
(`0016:255-262`, `:1986-1998`). #1018 shipped that exit for `Open`/`Completing`. A `Completed`
foreign-clocked session is the remaining absorbing state: abort refuses it, and its tombstone
window can never be judged.

## Design

- **The record.**
  - One optional field on the `mpu:` record. It is accepted only with `state.kind == "Completed"`,
    omitted when absent, and has exactly one spelling when present.
  - Decode refuses `false`, `null`, and the field under any other state (ADR-0045: a structural
    invariant is a decode error, never a value).
  - Placement is Do's choice (inside the `Completed` variant, or top-level with a cross-field
    check), stated with its canonical position.
- **The verb** (core function plus CLI):
  1. Read `mpu:<id>`.
  2. Refuse unless it is `Completed` and its `clock_source` differs from `WALL_CLOCK_SOURCE`.
  3. Already authorized ⇒ exit 0, nothing written.
  4. Otherwise commit the authorized record with `require(mpu:<id> == prior)`. This precondition
     is what stops the verb from **resurrecting** a session that a terminal delete removed between
     its read and its commit. (X)'s rival-deletion row is its falsifier.
  5. On a lost CAS, re-read and answer from what the record now holds. On an unknown outcome,
     settle by re-reading within a bounded number of rounds, as `operator_abort` does
     (`ABORT_ROUNDS`, `abort.rs:76`).
  6. Print the one-shot that ends it, spelled for the store.

  **The answers**, mirroring `OperatorAbortOutcome` (`abort.rs:333-367`) and its CLI mapping
  `operator_abort_answer` (`cli.rs:3554-3617`). Do names the variants. Claim no more than the
  store showed:

  | Read / outcome | Answer | Exit |
  |---|---|---|
  | commit acknowledged | authorized | 0 |
  | unknown outcome, re-read finds it authorized | authorized, unattributed (this verb or a rival) | 0 |
  | already authorized (first read, or after a lost CAS) | already authorized, nothing written | 0 |
  | `Open` / `Completing` / `Aborting` | refused, naming the state, nothing written | 1 |
  | `Completed` under the local clock source | refused, naming the clock, nothing written | 1 |
  | no record, nothing in doubt | `NoSuchUpload`, nothing written | 1 |
  | no record after an unknown outcome | absent after doubt: possibly authorized and already ended; never "nothing written" | 1, as abort's `AbsentAfterDoubt` (`cli.rs:3608-3615`) |
- **The terminal check: one predicate, 0016's.** In `terminal` (`sessions.rs:924`), a `Completed`
  session is not retained by `Tombstone::Retain` **iff** it carries the authorization **and**
  `session.clock_source` differs from the consuming reaper's `clock_source` (Scope, *Plumbing*).
  That is 0016's term `Completed ∧ foreign ∧ authorized` (`0016:2211-2213`), evaluated where it is
  consumed. Foreignness is relative to the consuming context (`ReaperContext::clock_source`,
  `reaper.rs:330-344`). The verb's authorization-time check (D5) does not establish it.
  - Decode does **not** judge foreignness: it has no consuming context. A `Completed` record under
    any `clock_source` may carry the field. The consumer then refuses to honour it (D10).
  - Every precondition after the gate stays as it is. The delete still requires the exact session
    bytes, no `retire:` obligation and an empty owned range, on the drain's existing schedule (D4).

## Alternatives considered

- **An alarm-only fix with an operator-deletes runbook.** Rejected. It hand-edits the store, and
  the terminal delete's preconditions (obligations, owned range, the count) would be bypassed.
- **A separate authorization record (`mpuexpire:<id>`).** Rejected. It would need its own deleter
  and its own scan. On the session record, the terminal delete's existing `require(mpu == prior)`
  covers it, and the record goes with the session.
- **`--clock-source` on the verb.** Rejected. It would be a second source of truth for the
  reaper's clock identity.

## Impact & compatibility

- **Format.** The session record is a **closed** record (`deny_unknown_fields`). A build without
  this change refuses an authorized record at decode, and its reaper holds the session as
  undecodable. Wyrd has no release yet, so there is no older decoder to keep. **ADR-0050** (the
  upgrade and metadata-migration policy) is still **Proposed**, and its rule requires a format
  epoch for a field added to a closed record.
- **Client behaviour.** Once an authorized session is deleted, an identical Complete retry answers
  `NoSuchUpload` instead of `AlreadyCompleted` (`retirement.rs:386-390`). That is the operator's
  explicit trade, and the docs say so.

## Open questions

- If ADR-0050 is Accepted before this merges, this field needs a format epoch. Sign-off decides
  whether that is a blocker or a follow-up.

## STOP discipline

Draft only until Check sign-off. Pushing to a feature/draft branch and opening a draft PR MAY
happen during the cycle (useful for CI feedback). The PR MUST NOT be marked ready before
sign-off accepts.

Plan-review response: all three findings were accepted and fixed in place on 2026-12-03, each
re-verified on `48057b1`.
- **(1) D4.** D4 now asserts the session is retained through the pass that clears the last
  obligation, is deleted within `CONVERGE_RUNS` further one-shots, and releases the count exactly
  once. It forbids reordering the drain.
- **(2) Concurrency coverage.** The brief now requires concurrency coverage in existing test
  files: core (X) rows for rival deletion (no resurrection), rival authorization, and the
  applied, torn-down and unapplied unknown outcomes; and DST (Y) rows per `AGENTS.md:203-205`. It
  adds negation runs 7 and 8 and an answer table that includes absent-after-doubt. They cannot
  be an added test file, because one added file naming a new symbol makes C4-verify's whole RED
  leg UNVERIFIABLE.
- **(3) The predicate.** It is now 0016's alone: `Completed ∧ foreign ∧ authorized`, judged at
  consumption against the consuming reaper's `clock_source`. That is plumbed crate-privately
  through `Drain`, and a step with no reaper does not honour the field. D10 is a guard leg with
  negation run 6.

What needs the human:
- **Ordering.** That plumbing edits `reconciliation.rs`/`retirement.rs`, which 1083's dispatch
  also edits. `Conflicts with` now names 1083, and the batch runs in three waves instead of two.
- **Size.** The estimate rose to ≈90–140 KB.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Close the reproduced bug and the two test gaps; change nothing else (production logic and scope are sound, size is mostly tests). 1. Fix Doubt::settle (crates/core/src/multipart/expire.rs:429): once a successful read finds none of `puts` and nothing is still in flight, drop the cancelled attempts from `puts`, keeping any attempt that may still commit. Today a cancelled attempt that never landed, followed by a rival authorization, wrongly returns AuthorizedUnattributed and emits the operator-expire-authorized-unattributed audit line (cli.rs:3780); it must return AlreadyAuthorized. 2. Add (X) rows to crates/core/tests/multipart_abort.rs: - [Unknown{applied:false,may_still_commit:false}, RivalExpireFirst] -> AlreadyAuthorized (two commits attempted, no write attributed to this verb); - [Unknown{applied:false,may_still_commit:false}, Fail{transient:true}] -> Err(Stopped), not InDoubt; - [Unknown{applied:false,may_still_commit:false}, DeletedFirst] -> NoSuchUpload, not AbsentAfterDoubt. These must kill the "replace Doubt::settle with ()" mutant. 3. Add a relative --data-dir leg to crates/server/tests/multipart_operator_expire.rs, copied from abort's (crates/server/tests/multipart_operator_abort.rs:928-986), so the printed one-shot names the right store; must kill the cli.rs:3699 `==`->`!=` mutant.
- Sign-off session carry-forward (captured live, before §9 flattened it):
  Close the reproduced bug and the two test gaps; change nothing else (production logic and scope are sound, size is mostly tests).
  1. Fix Doubt::settle (crates/core/src/multipart/expire.rs:429): once a successful read finds none of `puts` and nothing is still in flight, drop the cancelled attempts from `puts`, keeping any attempt that may still commit. Today a cancelled attempt that never landed, followed by a rival authorization, wrongly returns AuthorizedUnattributed and emits the operator-expire-authorized-unattributed audit line (cli.rs:3780); it must return AlreadyAuthorized.
  2. Add (X) rows to crates/core/tests/multipart_abort.rs:
     - [Unknown{applied:false,may_still_commit:false}, RivalExpireFirst] -> AlreadyAuthorized (two commits attempted, no write attributed to this verb);
     - [Unknown{applied:false,may_still_commit:false}, Fail{transient:true}] -> Err(Stopped), not InDoubt;
     - [Unknown{applied:false,may_still_commit:false}, DeletedFirst] -> NoSuchUpload, not AbsentAfterDoubt.
     These must kill the "replace Doubt::settle with ()" mutant.
  3. Add a relative --data-dir leg to crates/server/tests/multipart_operator_expire.rs, copied from abort's (crates/server/tests/multipart_operator_abort.rs:928-986), so the printed one-shot names the right store; must kill the cli.rs:3699 `==`->`!=` mutant.
- Failing gate: C5 surviving mutants on the bundle diff (cargo mutants --in-diff) (advisory) — 76 mutants tested in 51m: 6 missed, 57 caught, 13 unviable
- Failing gate: T4 batched multi-pass rubric review (3x codex, union, triaged) — review-branch: 1 blocking, 0 recorded-rejected, 0 noise-dropped -> /home/eddie/development/wyrd/wyrd-pdca/results/issue_
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
