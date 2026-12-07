<!-- pdca:split-proposal v1 -->
# Split proposal — issue 633

> **Intake-cap override (wyrd-pdca-P1).** Granted by the human (Eduard Ralph) in the Plan
> session on **2026-10-30**, for **#508, #625, #633, #658 and #659** only. The brief names no
> `Track`, so it counts as `alpha`. The splitter ran the script before drafting:
>
> ```
> $ scripts/plan-cap --track alpha --need 2
> planned 7/6 (cap, track alpha) — room for 0, need 2: Plan intake closed
>   PLANNED            6  508 625 633 658 659 927
>   BUILT              1  654
>   other tracks (their own room): blackbox 4
>   rule wyrd-pdca-P1 (docs/INTEGRATION.md §11): no new brief in track alpha, no `pdca split --accept`, no split or reslicing proposal until its sign-offs make room.
> ```
>
> Arithmetic on accept: #633 leaves PLANNED (`close-disposition = split`) and two children
> enter it, so alpha goes from 7 to **8** against a cap of 6. That is before the parallel splits
> of #508, #625, #658 and #659 add theirs. The override stands on that count. It is why this
> proposal has **two children and not three**.
>
> Citations are the parent brief's (verified against `origin/main` @ `22d71b4`, 2026-07-25).
> The parent's base wording ("`main` + #634 + #635 + #636 + #625") predates the 2026-07-31
> re-slicing. Both children use the parent's 2026-09-11 dependency line instead
> (`625, 693, 658, 659`).

## Why this slice is oversized

The parent's Scope already says it holds **three deliverables**. Its criterion has five legs
and needs two new test files, three DST cases, two CLI verbs, one record field, two edits
inside #625's loop, and a docs-plus-runbook obligation. A rough tally puts the whole slice
at **≈130–180 KB**, well past the 100 KB backstop. Earlier children that shipped cleanly held one
outcome each, at 40–110 KB.

The cut follows **which actor ends the session**, and each half has its own defect, test and
pass condition:

- **child-1 — operator abort (legs A–C).** A non-terminal session (`Open` or `Completing`) can be fenced by the operator.
  It lives in `crates/server/src/cli.rs` plus the existing `Completing → Aborting` fence shape
  (`0016:664-665`). The reaper does not change: it consumes the fence through its ordinary
  clock-free teardown. Its own test file runs the binary as a subprocess. It owns the
  atomicity DST cases for both doors and the X57 hole. Shippable alone: after it lands, every
  `Open` or `Completing` session the reaper skips has an exit.
- **child-2 — terminal expiry and the alarm (legs D–E).** A `Completed` foreign-clocked session gets an exit, and every
  skipped session is named to an operator. It adds the one additive session-record field, the
  `expire` verb, and the **two in-scope edits inside #625's loop**: the
  `operator_expiry_authorized` term in the terminal predicate and the alarm in the
  foreign-clock skip branch.

**Two, not three.** Leg E alone is a real outcome: one emission, its own custodian test binary,
≈25–35 KB. It still does not earn its own cycle:
1. **It shares a module with D.** Both edit the reaper loop #625 lands, one in the skip branch
   and one in the terminal predicate. A third child would carry `Conflicts with` against D and
   run serially anyway, with a whole extra plan/build/review/sign-off cycle.
2. **It names the remedy, and D is half of it.** The alarm fires for a foreign-clocked session
   in any state. Its runbook line tells the operator to run `wyrd mpu abort` (non-terminal) or
   `wyrd mpu expire` (terminal). Shipped before D, it would summon an operator to a `Completed`
   session that has no exit. The parent's own Alternatives reject that: "an alarm with no
   remedy is not an exit".
3. **The cap.** Room is 0 under an override. A third child costs one more PLANNED slot for
   ≈30 KB.

**Not D with A–C.** Both are CLI verbs, so putting the two verbs together looks natural. But that
child would be A–C plus D's field, CAS and predicate edit, ≈110–150 KB, which is the
oversize again. D's other half (the predicate term) is reaper code, the same place E edits.

**Do D–E really belong after #625? Yes, without exception.** D's consumer is a term in #625's
terminal predicate, and leg D drives #625's operator one-shot to show that the reaper did the
delete. E's emission lives inside #625's foreign-clock skip branch. Without #625 neither has a
host. **child-1 is the open question** (see *For the human's decision*, item 1). Its fence needs
only #693/#658/#659. It needs #625 only for the "a subsequent reaper pass tears it down" half
of legs A and B.

## Wave sketch

- **Prerequisites (outside the split): #625 and its chain (#693, #658, #659).** Both children
  inherit the parent's external `Depends on: 625, 693, 658, 659` unchanged, but **in each
  child's `Ordering note` as a post-accept edit, not in the field.** `pdca split --accept`
  refuses an ordering ref that is not a sibling label (`src/pdca_harness/split.py:396-408`),
  the same constraint #664's proposal worked around. **Until a human adds them, child-1 reads
  as unblocked on bare `main`; do not run it in that window.** #625, #658 and #659
  are being split in parallel right now. **The driver does not move edges onto a split parent's
  children**, so once those splits are accepted, a human re-points each id to the child that
  lands the needed piece:
  - for `625`: the child landing the reaper's skip branch, terminal predicate and operator
    one-shot;
  - for `658`: the child landing the `Completing → Aborting` edge;
  - for `659`: the child landing the `retire:` ledger and its drain.
  Until then `pdca status` reads both children as blocked by those ids, which is the true state.
- **Wave A: child-1 alone.** It creates the `wyrd mpu` subcommand group in
  `crates/server/src/cli.rs` (dispatch arm, `usage()`, flag parsing, stray-positional refusal) and
  the `abort` verb. It also creates `crates/server/tests/multipart_operator_abort.rs`, appends DST
  cases to `crates/dst/tests/custodian.rs`, and writes the docs entries for the verb group.
- **Wave A+1: child-2 stacks on child-1 (`Depends on: child-1`).** The edge is a real
  build-on, not just a file conflict:
  - child-2 adds `expire` to the `mpu` group child-1 created;
  - it extends abort's `Completed` refusal message to name `wyrd mpu expire`;
  - its alarm runbook names both verbs.
  A `Conflicts with` edge would let the scheduler run child-2 first, against a CLI with no `mpu`
  group, with an alarm whose remedy did not exist yet. `compute_waves` folds child-1's accepted
  diff onto the integration branch before child-2 builds.
- **External conflict `637`.** It is kept on **child-2**, where the parent's reason applies:
  #637 rewrote `crates/custodian/src/{gc,restore,reconciliation}.rs`, which child-2 edits.
  **#637 is itself closed as `split`** (`results/issue_637/split-lineage.json`: 661, 662, 663,
  664), so the edge points at a frozen bundle. See *For the human's decision*, item 2.
- **Release direction (normative, `0016:255-262`), unchanged.** FU-6 ships **with** #625, the
  verbs and the alarm together, and both land with or before #508. After acceptance:
  - neither #625 nor any of its children may close without **both** of these children landing
    alongside them;
  - **#508's `Depends on: … 633 …` must be re-pointed to both child ids**
    (`results/issue_508/brief.md`), because the driver will not do it.

## For the human's decision

1. **Can child-1 drop its #625 edge?** As drafted, child-1 keeps the parent's
   `Depends on: 625, …` because legs A and B assert that a following reaper pass tears the
   session down, which shows the verb hands off rather than growing a second teardown.
   - **Alternative:** assert that hand-off structurally instead (records still present,
     `Aborting@E+1`, obligation installed, nothing deleted by the CLI). child-1 would then
     depend only on `693, 658, 659` and could build in the **same wave as #625's children**,
     shortening the critical path by one wave.
   - **Cost:** the end-to-end drain is then asserted only by #625's own tests, not this slice's.
   - **Unchanged either way:** release direction.
   - Default as drafted: keep the edge, which is faithful to the brief.
2. **Re-point `Conflicts with: 637`.** #637 is frozen (split). Its open children that touch
   `gc.rs` / `restore.rs` / `reconciliation.rs` (the #664 split's children, and #663) are the
   real conflict set. Whether child-1 needs a conflict edge too depends on where the "one shape
   for all three doors" fence that #658 lands actually lives:
   - in `crates/custodian/src/restore.rs`: child-1 reuses it and should carry the same edges;
   - in `crates/core`: it should not.
   Decide when #658's split is accepted.
3. **Verb spellings** stay as settled in the parent (`wyrd mpu abort` / `wyrd mpu expire`). The
   split adds one wrinkle: leg C's message pointing at the expiry verb moves to child-2, so
   between the two PRs abort's `Completed` refusal names the state but not the remedy. Both
   PRs ship in the same release stack, so no operator sees that gap.

<!-- pdca:child child-1 -->
# mpu: operator abort of an `Open` / `Completing` session (FU-6 part 1 of 2, split from #633)

> Do reads ONLY this file. Plan of record: proposal **0016**,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md` as it stands in the checkout
> (merged by PR #627). **Read before writing code:** decision 3's `Completing → Aborting` edge
> (`0016:572`, batch rows `0016:664-665`), the exit table (`0016:567-579`), and implementation
> order point 3 (`0016:255-262`). This is the first half of FU-6 (`0016:2873`). The terminal
> expiry verb and the foreign-clock alarm are a **sibling child** that builds on this one. Do
> not build them here.
>
> **Interim-surface exception GRANTED, Eduard Ralph, 2026-07-25:** "deviation granted as we
> can't wait for 0008." The verbs land on the existing dev `wyrd` CLI, not on proposal 0008's
> management plane. The grant has three terms, and they are Scope obligations:
> - **(i) authority is host access:** no listener, no network surface, no new auth path;
> - **(ii) no bulk form:** exactly one `--upload-id` per invocation, never a wildcard;
> - **(iii) migration is owed to M8:** the architecture-doc entry records that these verbs
>   move onto the management API when it lands, with semantics and records unchanged.

- **Slug:** mpu-operator-abort
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement (design proposal)
- **Defect:** #625's reaper deliberately **skips** a session whose `clock_source` it does not
  own (`0016:1889-1907`, `:1984-1998`). For a foreign-clocked `Open` or `Completing` session, no
  actor in the system can move it. It keeps its records, its staged bytes and its admission slot
  forever. `MAX_SESSIONS` of them is a permanent `503 SlowDown` on `CreateMultipartUpload` with
  no exit. 0016 names the operator as the exit (`0016:255-262`), but no operator verb exists.
  `crates/server/src/cli.rs` has no multipart or session-management subcommand
  (`:412-428`).
- **Success criterion:** one new test file (see `Test file`), every leg asserted on durable
  store state or on the subprocess's exit status and stderr.
  **(A) Operator abort of an `Open` session.** Seed an `Open@E` session with staged parts.
  - `wyrd mpu abort --upload-id <ID> --data-dir <DIR>` exits 0.
  - The session is left `Aborting@E+1` with `retire:bytes:{session}` installed (the Open
    door's payload, `0016:664`).
  - A following pass of #625's operator one-shot, invoked as argv, tears it down to zero:
    records gone, `orphan:` marks written, `mpuctl.count` decremented. This shows the verb hands
    off to the ordinary clock-free path instead of growing a second teardown.
  **(B) Abort of a `Completing` session ALSO retires that attempt's segments.** Seed a
  `Completing@E` session that has already written `seg:<g>:<E>:*` records, plus a decoy
  `seg:<g>:<E+2>:*` range.
  - The verb leaves the session `Aborting@E+1` **and** `retire:records:{seg:<g>:<E>}` present.
  - `retire:bytes:{session, parts}` is installed too (`0016:665`).
  - The decoy later-epoch range is **not** named by any obligation (F18).
  - A following one-shot pass drains the named range empty and leaves the decoy intact.
  **(C) Abort refuses where 0016 says it must, and the refusal is DISCRIMINATING.**
  - A `Completed` session (tombstone) and an absent session are **not** abortable.
  - An already-`Aborting` session is idempotent: exit 0, no second fence, no double obligation,
    epoch unchanged.
  - **"Store unchanged + non-zero" is not an oracle here.** On the base, an unknown command
    also leaves the store untouched and exits non-zero (**2**, `cli.rs:419-423`).
  - Each refusal therefore asserts the **handled** exit status **1** (`ExitCode::FAILURE`,
    `cli.rs:429-433`) **and** a stderr message naming the session's state. For `Completed`, the
    message says abort does not apply to a terminal session. (The pointer to the expiry verb is
    added and asserted by the sibling child.)
  **One-batch atomicity is REQUIRED but deliberately NOT in the binding criterion.**
  - Both doors MUST commit their state change and their obligation(s) in one batch
    (`0016:664-665`). For the `Completing` door, no interleaving may leave a fenced session whose
    segments have no reclaimer (the X57 hole).
  - An end-state scan cannot tell one batch from two, so Do owes atomicity outside C4, in two
    parts:
    - (i) seeded DST cases **appended to the existing** `crates/dst/tests/custodian.rs`, one per
      door, that interrupt between the two commits and show no reachable unreclaimed state;
    - (ii) the batch construction, stated in `build-notes.md` for the reviewer.
  - If Do cannot construct the interleaving, say so and record the property as a code-read
    obligation. Do not claim a test proves it.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on this child's base (`origin/pdca-integration/main` carrying #625 and its
  prerequisites #693, #658, #659):
  1. Create a temp dir and open `RedbMetadataStore::open(dir.join("meta.redb"))`.
  2. Seed the sessions above as **raw JSON bytes**, or through the prerequisite slices' public
     helpers where they are `pub`, plus `mpuctl`. Then **drop the store**: redb holds an
     exclusive file lock.
  3. Run `Command::new(env!("CARGO_BIN_EXE_wyrd"))` with the verb's argv, wait with a bounded
     timeout, reopen the store and scan the prefixes.

  On the base the command is unknown: exit 2, stderr `unknown command`, every record exactly as
  seeded.
- **Falsifiability:** RED is produced in-process on the folded wave base, with no deploy stack.
  This is a stacked bundle, so the driver exports `$PDCA_VERIFY_BASE =
  origin/pdca-integration/main` (`src/pdca_harness/flow.py:459`, `gates.py:352-360`), and
  `run-verify.sh` honours it (`engine/scripts/run-verify.sh:186-192`). If that export is
  missing, the test fails to **compile** against `origin/main`. The RED leg's non-zero branch has
  **no zero-test guard** (`:415-434`), so it would print a false PASS. Do MUST record, from the
  RED leg, **how many tests ran and failed**. A zero-test run is a non-result.
  **The test may reference only symbols that exist on the base.** It drives the verb and the
  one-shot as **argv strings** through the real binary, never through a symbol this child adds.
- **Invariant to restore:** **no state of an upload session is absorbing.** For every
  non-terminal state, including one the reaper declines to judge, some actor can drive the
  session out. Where the clock cannot supply the judgment, the operator does, and the teardown
  that follows stays clock-free.
  - **Source:** 0016 invariant (3) and the exit table (`0016:567-579`), implementation order
    point 3 (`0016:255-262`).
  - **Provenance:** `docs/principles.md` §6 storage-lifecycle category, catalogue invariant
    **C-1**: a permanent or data-losing failure mode is never an acceptable cost (maintainer's
    standing rule, 2026-07-25; 0016 `:2802-2813`; `crates/custodian/src/gc.rs:22-25`).
  - Structural change, so §1.2 applies: the smallest change that restores the invariant.
- **Scope:**
  - **The `wyrd mpu` subcommand group** in `crates/server/src/cli.rs`: a dispatch arm, a
    `usage()` line, `ParsedArgs` / `VALUELESS_FLAGS` conventions (`:2244-2284`), and
    `cmd_custodian`'s stray-positional refusal and its "a value after a valueless flag does NOT
    disable it" rule (`:913-930`).
  - **The `abort` verb.** Exact argv, verbatim: `wyrd mpu abort --upload-id <ID> --data-dir
    <DIR>`, plus the role's standard `--metadata-backend <B>` and log flags. Flags only, exactly
    one `--upload-id`, no clock-source flag.
  - **The fence.** It fences `Open@E → Aborting@E+1` or `Completing@E → Aborting@E+1` in **one**
    batch preconditioned on the session record's exact bytes (`WriteBatch::require`,
    `crates/traits/src/lib.rs:825-843`). **The two doors carry different payloads and must not
    be conflated:**
    - `Open` gets 1 put + `retire:bytes:{session}` (`0016:664`);
    - `Completing` gets 1 put + `retire:bytes:{session, parts}` + `retire:records:{seg:<g>:<E>}`
      for **that fence epoch only** (`0016:665`).
  - **Reuse, don't rewrite.** The `Completing` door is "one shape for all three doors" with the
    restore fence and the `W_session` edge: **reuse** the path #658 landed. Do not write a third
    copy.
  - **Refusals.** Refuse `Completed` / absent sessions with the handled error. Be idempotent
    against an already-`Aborting` session.
  - **Tests and docs:**
    - the DST cases appended to `crates/dst/tests/custodian.rs`;
    - the living architecture docs (`docs/design/architecture/06-runtime-view.md`,
      `08-crosscutting-concepts.md`), updated for the `mpu` group and the abort verb, including
      grant term (iii). This is a merge requirement (`AGENTS.md` "Docs currency").

  **Out of scope:**
  - the `expire` verb, the session-record field, and **any** edit under `crates/custodian/src/`
    (the sibling child);
  - the alarm;
  - the reaper's windows, clock guard and teardown (#625);
  - the record classes and state machine (#693/#658/#659);
  - any S3 wire-visible verb (#508);
  - the 0008 management plane;
  - FU-2 / FU-3 / FU-4;
  - any file under `docs/design/adr/` or `docs/design/specs/`, and any edit to 0016.

  Anything else is a Check §6 item, not a silent edit to a layer below.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/multipart_operator_abort.rs`. This is a **NEW** file: the
  C4 gate discriminates on an added `crates/<c>/tests/<t>.rs` (`run-verify.sh:93`) and degrades to
  green-only otherwise (`:392-402`). It must not be `#![cfg(...)]`-gated (`:347-366`). The DST
  cases go in the EXISTING `crates/dst/tests/custodian.rs`. Every wall-clock read needs the
  annotation the workspace lint demands (`clippy.toml`, wyrd#619): state which clock owns it.
- **Verification posture:** flippable red→green at Check for legs A–C. Record these
  **negation runs** in `build-notes.md`, each with the leg that catches it:
  1. Fence `Completing` **without** `retire:records:{seg:<g>:<E>}`. Leg B catches it (X57).
  2. Install that obligation in a **second** batch. **Leg B cannot catch this.** The DST case
     catches it, or it becomes a code-read obligation.
  3. Name the whole `seg:<g>:` range instead of the fence epoch's. Leg B's decoy assertion
     catches it (F18).
  4. Let abort apply to `Completed`. Leg C catches it.
  5. Make the verb delete records itself. Leg A's "the one-shot did the teardown" ordering
     catches it.
- **Production reach:** the verb runs through the real CLI dispatch and commits real batches to
  a real store. Nothing is honoured only by a test double.
- **Surfaces:** data
- **Difficulty:** high
- **Size estimate:** ≈60–80 KB (CLI group + verb, fence reuse, subprocess suite, two DST cases,
  docs).
- **Depends on:**
- **Conflicts with:**
- **Ordering note:** first wave of #633's split.
  - **External edges: after acceptance, add `Depends on: 625, 693, 658, 659`** to this line.
    These are the parent's 2026-09-11 edges, unchanged. They are not written into the field
    above because `pdca split --accept` refuses any ordering ref that is not a sibling label
    (`src/pdca_harness/split.py:396-408`). **Until they are added, this child is unblocked on
    bare `main` and must not be run.**
  - Re-point `625` / `658` / `659` to the child that lands the needed piece once those parallel
    splits are accepted. Whether `625` can be dropped is a human decision recorded in the split
    proposal.
  - **The sibling child** depends on this one: it extends the `mpu` group created here.
  - **Release:** ships in the same stack as #625 and with or before #508 (`0016:255-262`). The
    PR MUST NOT be marked ready before sign-off.
<!-- pdca:end child-1 -->

<!-- pdca:child child-2 -->
# mpu: terminal expiry of a foreign-clocked `Completed` session + the foreign-clock alarm (FU-6 part 2 of 2, split from #633)

> Do reads ONLY this file. Plan of record: proposal **0016**,
> `docs/design/proposals/draft/0016-multipart-commit-protocol.md` as it stands in the checkout.
> **Read before writing code:**
> - decision 6's foreign-clock skip and its alarm (`0016:1889-1907`, `:1984-1998`, normative
>   `:1989-1991`);
> - the terminal predicate (`0016:2209-2215`);
> - implementation order point 3 (`0016:255-262`).
>
> This is the second half of FU-6 and builds on the sibling child that created `wyrd mpu` and
> the `abort` verb. The same interim-surface exception applies (Eduard Ralph, 2026-07-25,
> "deviation granted as we can't wait for 0008"), with the same three terms: host-access
> authority, no bulk form, migration owed to M8.

- **Slug:** mpu-foreign-clock-expiry-alarm
- **Track:** <leave as is — `pdca split --accept` writes the parent's track in>
- **Kind:** enhancement (design proposal)
- **Defect:** two exits are still missing after operator abort lands:
  - **No exit for a foreign-clocked `Completed` session.** #625's reaper leaves such a session
    untouched forever. Its tombstone window is measured from a stamp under a clock the reaper
    does not own. Abort does not apply to a terminal session (0016 iteration-9 finding 11), so
    this state is still absorbing.
  - **The skip is silent.** Nothing tells an operator that a session was skipped, but 0016 makes
    the alarm normative (`0016:1989-1991`). An operator who is never told is not an exit.
- **Success criterion:** two new test files (see `Test file`), all legs asserted on durable
  store state or on a captured operator signal.
  **(D) Terminal expiry of a `Completed` foreign-clocked session.** Seed a `Completed` session
  whose `clock_source` the reaper does not own.
  - `wyrd mpu expire --upload-id <ID> --data-dir <DIR>` exits 0 and the authorization is
    **durable** (read back from the store).
  - The **next pass of #625's operator one-shot** (argv) performs the ordinary terminal delete:
    `mpu:` record gone, surviving `slot:` records gone, `mpuctl.count` decremented
    (`0016:2209-2215`). Assert that the reaper's pass consumed the authorization, not the CLI.
  - An **unauthorized** foreign-clocked `Completed` session in the same store is still untouched
    after that pass.
  - **Refusals** use the handled exit status **1** and a stderr message naming the state:
    - a non-`Completed` session;
    - a `Completed` session whose `clock_source` **equals the local one**. Without this
      assertion, "authorize every tombstone" passes leg D.
  - **Idempotence:** re-authorizing succeeds and changes no bytes.
  - **Round-trip:** the session record decodes and re-encodes byte-identically both with the
    field **absent** and with it **present**, driven from raw JSON through the base's codec. On
    the base, an unknown field is dropped, so this assertion goes red there.
  - **The pointer in abort:** `wyrd mpu abort` against a `Completed` session now exits 1 with
    stderr that **names `wyrd mpu expire`**.
  **(E) The alarm fires, and it names the session.** A reaper pass that meets a foreign-clocked
  session emits an operator-visible alarm carrying **the upload id and the unrecognised
  `clock_source`**.
  - Exactly one alarm per skipped session per pass.
  - A session whose clock the reaper **does** own produces none.
  - **Store choice is a compile constraint:** `wyrd-custodian` has **no** redb dependency
    (`crates/custodian/Cargo.toml`). Use the in-file in-memory `MetadataStore` the custodian suite
    already writes (`crates/custodian/tests/gc.rs:46-70`, `gc_telemetry.rs:35-60`), never
    `RedbMetadataStore`. A new dev-dependency would put the fix in `Cargo.toml`, which the RED
    leg reverts while keeping the test, producing a compile-error false PASS.
  - Capture the emission the way `gc_telemetry.rs` does: its own binary, a capture layer, and/or
    `gather_prometheus` read-back.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Reproduction:** on this child's base (`origin/pdca-integration/main` carrying #625, its
  prerequisites and the sibling child).
  - **Leg D:** follow the sibling's subprocess recipe: seed raw JSON into a temp-dir redb store,
    drop it, run `CARGO_BIN_EXE_wyrd` with a bounded wait, reopen and scan. On the base, `mpu
    expire` is refused as an unknown `mpu` subcommand, every record stays as seeded, and the
    one-shot leaves the foreign `Completed` session untouched.
  - **Leg E:** build the reaper context #625 landed over the in-memory store and call
    `reconcile_step` under a capturing subscriber. On the base, the pass skips the foreign
    session silently.
- **Falsifiability:** RED is produced in-process on the folded wave base. The same
  `$PDCA_VERIFY_BASE` precondition and zero-test caveat as the sibling apply
  (`run-verify.sh:186-192`, `:415-434`). Record how many tests ran and failed in the RED leg.
  **The tests may reference only base symbols.**
  - Verbs and the one-shot are driven as argv.
  - The alarm leg uses `reconcile_step` plus #625's publicly constructible reaper context;
    **this child must not change either signature**.
  - If #625's context cannot be constructed from an integration test, report a §6 blocker. Do
    not add a test-only entry: the repo forbids a parallel entry to the fenced control point
    (`crates/custodian/src/gc.rs:124-128`).
- **Invariant to restore:** **no state of an upload session is absorbing, terminal states
  included, and no skip is silent.**
  - **Source:** 0016 invariant (3), the exit table (`0016:567-579`), the accepted-costs row ("at
    worst `MAX_SESSIONS` slots, each behind an alarm naming the session and its
    `clock_source`"), and implementation order point 3.
  - **Provenance:** §6 storage-lifecycle category, catalogue invariant **C-1** (as in the
    sibling child).
  - §1.2: the smallest change that restores the invariant.
- **Scope:**
  - **The `expire` verb.** Exact argv, verbatim: `wyrd mpu expire --upload-id <ID> --data-dir
    <DIR>`, plus `--metadata-backend <B>` and log flags. Flags only, one `--upload-id`, no
    clock-source flag.
    - It records the operator's authorization as **one additive optional field on the `mpu:`
      session record**. The field is **absent** unless authorized, never `false`, and is
      `skip_serializing_if`-omitted.
    - The field is written by a fenced CAS (`require(mpu == prior)`).
    - Write the reason accurately. The rule is `AGENTS.md` *Serialization identity* plus the
      prerequisite slices' re-encoding session CAS paths. It is **not** 0016's `:475-491` claim
      about `renew_pending`, which preconditions on raw stored bytes
      (`crates/core/src/metadata.rs:748-760`, `:786-795`).
    - The verb resolves the local clock-source identity from the **same configuration helper
      #625's reaper uses**. If #625 exposed none, that is a §6 blocker, not a second source of
      truth.
    - It **deletes nothing itself**.
  - **Two edits inside #625's loop, and only these:**
    - the additive `operator_expiry_authorized` term in its terminal predicate
      (`0016:2209-2211`);
    - the alarm emission in its foreign-clock skip branch, on whichever plane #625 used for its
      pass outcomes. If that was the metrics seam, use metrics **and** an audit event. Do not
      split the operator's view.
    - Peers to mirror: `emit_strand` (`crates/custodian/src/restore.rs:433-470`), and
      `DurabilityTelemetry` / `gather_prometheus` (`crates/telemetry/src/lib.rs:79-84`,
      `:170-180`).
  - **One message change in the sibling's code:** abort's `Completed` refusal names `wyrd mpu
    expire`.
  - **Docs:** the living architecture docs (`06-runtime-view.md`, `08-crosscutting-concepts.md`)
    for the expire verb, the session field and the alarm. Also add the **operator runbook line**
    saying what to run when the alarm fires: `wyrd mpu abort` for `Open`/`Completing`, `wyrd mpu
    expire` for `Completed`.

  **Out of scope:**
  - the abort fence and its DST cases (sibling child);
  - the reaper's windows, clock guard, progress observable and teardown mechanics beyond the two
    named edits (#625);
  - record classes and the state machine (#693/#658/#659);
  - S3 wire verbs (#508);
  - the 0008 plane;
  - FU-2 / FU-3 (#630) / FU-4: this child ships *one* alarm, not an observability surface;
  - ADRs, specs and 0016.
- **External dependencies:** `typos`, `docs-renderer`
- **Test file:** `crates/server/tests/multipart_operator_expire.rs` (leg D) and `crates/custodian/tests/multipart_foreign_clock_alarm.rs` (leg E)
  - Both are on this one line deliberately: the driver parses test paths off the label's line.
  - Both are **NEW**, and neither is `#![cfg(...)]`-gated.
  - They are separate binaries **deliberately**: `tracing` caches callsite interest in
    process-global state, so the alarm leg needs its own binary
    (`crates/custodian/tests/gc_telemetry.rs:6-13`, issue #214).
  - Annotate every wall-clock read with its owning clock (`clippy.toml`, wyrd#619).
- **Verification posture:** flippable red→green for legs D and E. Record these **negation
  runs** in `build-notes.md`:
  1. The expiry verb performs the terminal delete **itself**. Leg D's "the reaper's pass
     consumed it" assertion catches it. The verb would also bypass the empty-`sidx:` and
     no-obligation preconditions.
  2. Authorize a locally-clocked `Completed` session. Leg D's refusal catches it.
  3. Emit the alarm without the upload id or `clock_source`. Leg E catches it.
  4. Emit for an owned-clock session, or twice per pass. Leg E catches it.
  5. Write the field as `false` / `null` when absent. Leg D's round-trip catches it.
- **Production reach:**
  - The verb runs through the real CLI and a real store.
  - The authorization is consumed by the reaper's own terminal predicate.
  - The alarm is emitted from the reaper's own skip path through the fenced control point.
- **Surfaces:** data
- **Difficulty:** high
- **Size estimate:** ≈55–75 KB (field + CAS verb + predicate term + alarm + two test files, one
  carrying the in-memory store, + docs/runbook).
- **Depends on:** child-1
- **Conflicts with:**
- **Ordering note:** second wave of #633's split. **After acceptance, add `625, 693, 658, 659`
  to `Depends on` and `637` (re-pointed, see below) to `Conflicts with`.** The fields above
  name siblings only, because `pdca split --accept` refuses any other ref
  (`src/pdca_harness/split.py:396-408`).
  - **`child-1`** is a build-on edge: it extends child-1's `mpu` group and abort message, and its
    runbook names both verbs.
  - **`625`** is genuine: both reaper edits live in #625's loop, and leg D drives #625's
    one-shot. Re-point it to the #625 child that lands the skip branch, terminal predicate and
    one-shot once that split is accepted. Re-point `658`/`659` likewise.
  - **`Conflicts with: 637`** is carried from the parent: #637 rewrote
    `crates/custodian/src/{gc,restore,reconciliation}.rs`. But #637 is closed as `split`
    (661–664), so re-point it to whichever of those children are still open and touch those
    files.
  - **Release:** ships in the same stack as #625 and with or before #508. The PR MUST NOT be
    marked ready before sign-off.
<!-- pdca:end child-2 -->
