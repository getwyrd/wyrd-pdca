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
- Outcome: likely-close   (issue closed upstream 2026-12-13 by PR #1220, outside the cycle)
- Confidence: medium
- Recommendation: (set by Do)

## 3. Correctness (Check — chain)
- C1 Spec: none — brief.md
- C2 Reproduction (red pre-fix): none — N/A — close disposition (no patch to verify)
- C3 Change: none — patch.diff
- C4 Verification (red→green): none — N/A — close disposition (no patch to verify)
- C5 Causal adequacy: none — reviewer + human sign-off

## 4. Conformance (Check — stack)
- T1 Structure: none — N/A — close disposition (no patch to verify)
- T2 Shape: none — N/A — close disposition (no patch to verify)
- T3 Runtime: none — N/A — close disposition (no patch to verify)
- T4 Contribution: none — N/A — close disposition (no patch to verify)
- T5 Judgment: none — reviewer + human sign-off
- T5 judgment: → see §5.

## 5. Advisory review (artifact-only, decorrelated)
Reviewer ran without build-notes.md. Summary:

# Advisory review — SKIPPED (close disposition)

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (likely-close), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [ ] Confirm the close disposition 'likely-close' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.
- [ ] **D gives incompatible outcomes for an over-age session with a recent fence.** `brief.md:64` requires a session fenced inside `W_completing` to remain “exactly as seeded,” but `brief.md:59-61,339-342` requires every over-age `Completing` session to go directly to `Aborting@E+1`. The target proposal explicitly identifies completing just before the residency deadline as the case this precedence must handle (`docs/design/proposals/draft/0016-multipart-commit-protocol.md:1920-1927`); its pseudocode checks residency before fence age (`:2194-2198`). Qualify the unchanged fixture as **not over-age**, and require an over-age fixture whose fence is still inside `W_completing` to abort. Otherwise the acceptance rules permit a fence-age guard that recreates the residency defect.
- [ ] **The GC-gate prerequisite is simultaneously optional, mandatory, and undeclared.** `brief.md:103-107` conditions the boundary fixture on a base carrying #1083, while `:108-109,362-365` require a base with that gate folded. Yet `Depends on` is empty (`:133`), and the only updated reference to the gate's replacement, #1176, is a conflict declaration (`:134,147-149`). The supplied target is `getwyrd/wyrd` main at `be363db`, where GC is dispatched directly (`crates/custodian/src/reconciliation.rs:153-159`) and stamped marks proceed from their grace/retirement checks to reclamation intents (`crates/custodian/src/gc.rs:693-710`), without the promised cleanup-certification gate. No `dependency-state.json` or source record was supplied to resolve #1176's state. Decide whether this fix actually requires #1176: declare the prerequisite/stack and use that resolved base consistently, or make the GC-marker setup conditional and define acceptance on the supplied main. A conflict entry and the old #1083 wave narrative leave Do with two different fixture contracts.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: discontinued
- Iteration delta (if iterating): landed outside the cycle by PR #1220; #1098 closed 2026-12-13
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- Plan advisory: 2 finding(s); brief revised: yes (plan-advisory-*.md)
- (empty is the common case)
