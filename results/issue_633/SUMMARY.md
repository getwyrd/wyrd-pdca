# Result — issue 633 / mpu-operator-exit

## 1. Spec (from brief.md)              ← Check verifies against THIS
- Defect: give a session the reaper declines to judge an actual exit — **two operator verbs and
  one alarm**: (1) an operator-authorized **abort** that fences any `Open` or `Completing`
  session to `Aborting`, installing, for a `Completing` session and **in the same batch**,
  `retire:records:{seg:<g>:<E>}` for the segments that attempt already wrote; (2) an
  operator-authorized **terminal expiry** for a `Completed` **foreign-clocked** session whose
  tombstone window cannot be judged (abort does not apply to a terminal session); and (3) the
  **alarm** that names a skipped foreign-clocked session and summons the operator to use them.
- Success criterion: two new test files (see `Test file`), all legs asserted on durable store
  state or on a captured operator signal.
  **(A) Operator abort of an `Open` session.** Against a seeded `Open@E` session with staged
  parts, the abort verb answers success and leaves the session `Aborting@E+1` with
  `retire:bytes:{session}` installed (the Open door's payload, `0016:664`). A subsequent reaper pass (the one #625
  landed) then tears it down to zero — records gone, `orphan:` marks written, `mpuctl.count`
  decremented — so the verb hands off to the ordinary clock-free path rather than growing a
  second teardown.
  **(B) Operator abort of a `Completing` session ALSO retires that attempt's segments.** Against
  a seeded `Completing@E` session that has already written `seg:<g>:<E>:*` records, the verb
  leaves it `Aborting@E+1` **and** `retire:records:{seg:<g>:<E>}` present, and a **later** epoch's
  `seg:` range seeded alongside is **not** named by the obligation; a following reaper pass drains
  the named range empty.
  **One-batch atomicity is REQUIRED but is deliberately NOT in the binding criterion** — for
  either door. Both fences MUST commit their state change and their obligation(s) in a single
  batch (`0016:664-665`; for the `Completing` door, no interleaving may leave a session whose
  segments have no reclaimer — the X57 hole), but an end-state scan cannot tell one batch from
  two, and the C4-verify RED leg runs only the added test files. Atomicity is therefore evidenced
  **outside C4**, and Do owes both: (i) seeded DST cases appended to an existing
  `crates/dst/tests/custodian.rs` that interrupt between the two commits for **each** door, and
  (ii) the batch construction stated in `build-notes.md` for the reviewer to read. A green C4 is
  not a proof of it, and this brief does not pretend otherwise.
  **(C) Abort refuses where 0016 says it must — and the refusal is DISCRIMINATING.** A
  `Completed` session (tombstone) and an absent session are **not** abortable; an
  already-`Aborting` session is idempotent (success, no second fence, no double obligation, epoch
  unchanged). Careful: on the base an unknown command *also* leaves the store untouched and exits
  non-zero, so "store unchanged + non-zero" is **not** an oracle for these subcases — it is
  already true pre-fix. Each refusal subcase must therefore assert what only a *handled* refusal
  produces: a **distinct exit status** (the handled-error path returns `ExitCode::FAILURE` = 1,
  `crates/server/src/cli.rs:429-433`, whereas an unknown command exits **2**, `:419-423`) **and**
  a **stderr message naming the session state and, for the terminal case, the expiry verb**. Both
  are observable only because the tests run the real binary as a subprocess (see `Repro
  instruction`); an in-process `cli::run` returns an `ExitCode` the test cannot compare and writes
  its message straight to the process's stderr.
  **(D) Terminal expiry of a `Completed` foreign-clocked session.** Against a seeded `Completed`
  session whose `clock_source` the reaper does not own — which #625's reaper leaves untouched
  forever, because its tombstone window is measured from a stamp under a clock it does not own —
  the expiry verb records the operator's authorization, and the **next reaper pass** (driven in
  the test by the operator one-shot #625 landed, invoked as argv exactly like the verbs) performs
  the ordinary terminal delete: `mpu:` record gone, surviving `slot:` records gone, `mpuctl.count`
  decremented (0016's terminal predicate, `0016:2209-2215`). Assert **both** halves: the
  authorization is durable, and the pass that consumes it is the reaper's, not a second teardown
  path in the CLI. Assert too that an **unauthorized** foreign-clocked `Completed` session in the
  same store is still untouched by that pass.
  **(E) The alarm fires, and it names the session.** A reaper pass that meets a foreign-clocked
  session emits an operator-visible alarm carrying **the upload id and the `clock_source` it did
  not recognise** — never a silent skip (`0016:1989-1991`, normative). One alarm per skipped
  session per pass; a session whose clock the reaper **does** own produces none. **Store choice is
  a compile constraint, not a preference:** `wyrd-custodian` depends on `wyrd-traits` and
  `wyrd-core` only — it has **no** redb dependency, in `[dependencies]` or `[dev-dependencies]`
  (`crates/custodian/Cargo.toml`) — so this test MUST use the **in-file in-memory `MetadataStore`
  implementation the custodian suite already writes for exactly this purpose**
  (`crates/custodian/tests/gc.rs:46-70`, `gc_telemetry.rs:35-60`), never `RedbMetadataStore`.
  Adding a dev-dependency instead would put the fix in `Cargo.toml`, which the RED leg reverts
  while keeping the test — the compile-error false-PASS this brief exists to avoid. Capture the
  emission the way `gc_telemetry.rs` does (its own test binary, a capture layer, and/or
  `gather_prometheus` read-back).
- Repo + branch target: getwyrd/wyrd @ main
- Scope: three deliverables, on the existing `wyrd` CLI (see `Production reach`):
  (1) **operator abort** — one verb taking the upload id and the store location, fencing
  `Open@E → Aborting@E+1` or `Completing@E → Aborting@E+1` on the operator's authority, in **one**
  batch preconditioned on the session record's exact bytes. **The two doors carry different
  payloads and must not be conflated:** the `Open` door is the ordinary abort/reap fence — 1 put
  plus `retire:bytes:{session}` (`0016:664`) — and the `Completing` door is the dedicated
  transition — 1 put plus `retire:bytes:{session, parts}` **and**
  `retire:records:{seg:<g>:<E>}` for that fence epoch's segments (`0016:665`, "one shape for all
  three doors" refers to the three *Completing* doors only); it refuses a `Completed` or
  absent session and is idempotent against an already-`Aborting` one. It is the **same shape** as
  the restore fence and the `W_session` over-age edge (`0016:665` — "one shape for all three
  doors"); reuse that code path rather than writing a third.
  (2) **terminal expiry** — a second verb that records the operator's authorization to expire a
  **`Completed` foreign-clocked** session whose tombstone window cannot be judged, as an
  **additive optional field on the `mpu:` session record**, written by a fenced CAS
  (`require(mpu == prior)`), read by the reaper's terminal predicate
  (`operator_expiry_authorized`, `0016:2209-2211`), and discarded with the record. **The
  interface is settled here, not left to Do**, because the test and the implementation must agree
  on it. **Exact argv (use these spellings verbatim in the code, the test, the runbook and the
  architecture doc):** `wyrd mpu abort --upload-id <ID> --data-dir <DIR>` and
  `wyrd mpu expire --upload-id <ID> --data-dir <DIR>`, both additionally accepting the role's
  standard `--metadata-backend <B>` and log flags, both flags-only (stray positionals refused as
  `cmd_custodian` does), **exactly one `--upload-id` per invocation — no wildcard, no bulk form**
  (a term of the granted interim-surface exception, Open question 1), and **no clock-source flag** — the local clock-source identity is resolved
  from the **same configuration helper #625's reaper uses**; reuse that symbol rather than
  re-deriving it, and if #625 exposed none, that is a §6 blocker to report, not a second source of
  truth to invent. The record field is a single additive optional value on the session record that
  is **absent** unless authorized (never `false`); the verb takes the **upload id** and the store location and
  **refuses** — with the discriminating exit status and message of criterion C — for (a) a session
  in any state other than `Completed`, and (b) a `Completed` session whose `clock_source` **equals
  the local one** (the reaper judges those itself; authorizing them would let an operator cut short
  a tombstone window S3 retry-idempotence depends on). Comparing `clock_source` therefore requires
  the verb to resolve the **same local clock-source identity the reaper uses**, from the same
  configuration seam — name it, do not re-derive it. The verb is **idempotent**: authorizing an
  already-authorized session succeeds and changes nothing. Add a criterion assertion for the
  locally-clocked refusal; without it, "authorize every tombstone" passes leg D. The field is
  `skip_serializing_if`-omitted when absent. **State the reason accurately:** the base's
  `renew_pending` and `live_lease_guards` precondition on the **raw stored bytes** they read
  (`require(key, current)`, `crates/core/src/metadata.rs:748-760`, `:786-795`), so the "a `null`
  would break every renewal" mechanism 0016 asserts at `:475-491` is not what that code does — do
  not repeat it. The requirement rests on the repo's standing rule (`AGENTS.md` *Serialization
  identity*: optional fields omitted when absent, never emitted as defaults; decode→encode
  byte-identical wherever a CAS or content hash depends on it) and on **#636's own session CAS
  paths**, which re-encode. Ship the decode→encode round-trip test for both shapes (field absent,
  field present). The verb does **not** delete anything itself: the
  terminal delete has preconditions (session-scoped obligations drained, `sidx:` range observed
  empty) that the reaper already implements and that must not be duplicated in a CLI.
  (3) **the alarm** — the reaper's foreign-clock skip emits an operator-visible signal naming the
  upload id and the unrecognised `clock_source`, on the existing durability/audit seam, once per
  skipped session per pass, with the operator's remedy (these two verbs) documented beside it.
  Plus: the **living architecture docs**
  (`docs/design/architecture/06-runtime-view.md`, `08-crosscutting-concepts.md`) updated for the
  new CLI verbs, the new session field and the alarm — a **merge requirement** in this repo
  (`AGENTS.md` "Docs currency"), not a follow-up; and the operator runbook line that tells whoever
  sees the alarm what to run.
  **Two edits inside #625's loop are IN scope, and are the only ones**: the alarm emission in its
  foreign-clock skip branch, and the **additive `operator_expiry_authorized` term in its terminal
  predicate** — consuming the authorization is necessarily a change to #625's behaviour
  (`0016:2209-2215` defines terminality that way), and a scope fence that forbade it would make
  criterion D unimplementable. Everything else in that loop is untouched.
  / out of scope: the **reaper loop's windows, its clock guard, its progress observable and its
  teardown mechanics** (#625, this bundle's prerequisite — beyond the two named edits above);
  #636's **record classes and state machine**, and #508's **S3 client-facing verbs** — this slice adds
  two *management* verbs and exactly one additive field to an existing record, and nothing else; **FU-2** urgent
  operator-forced staged evacuation; **FU-3** drain/admission telemetry and alerting (#630) —
  this slice ships *one* alarm, not the observability surface; **FU-4** surfacing the abandonment
  reason in the S3 error text; **any S3 wire-visible verb** — these are operator verbs, not
  client-facing ones; the **proposal-0008 management API / auth surface** (Milestone 8); any file
  under `docs/design/adr/` or `docs/design/specs/`, and any edit to 0016 itself; and **any change
  to #636's or #625's behaviour beyond the three this brief names** — the additive session field,
  the alarm emission in the reaper's foreign-clock skip branch, and the additive
  `operator_expiry_authorized` term in the reaper's terminal predicate. Anything else is a Check §6
  item to raise, not a silent edit to a layer below.

## 2. Disposition claimed               ← sign-off confirms or overrides
- Outcome: likely-fix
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

The reviewer leaf was skipped: this bundle's Plan concluded a close / no-fix disposition (split), so there is no patch to review.

- NEEDS-HUMAN — Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.


### Finding triage — shadow mode, does not route (docs/finding-triage.md)

Triage unavailable this round: ModuleNotFoundError: No module named 'anthropic'

## 6. NEEDS-HUMAN — items the human must clear before sign-off
- [x] Confirm the close disposition 'split' (no patch was built). Override to a fix path (iterate-to-Do) if the close is wrong.

## 7. Proven / not proven
- Proven by which oracle: gates overall = pass (stub oracles).
- Unproven / needs manual run: anything flagged in §6.

## 8. Ready-to-ship attachments
- patch.diff
- tracker-comment.md     (ALWAYS, every tracker item)
- build-notes.md         (builder rationale — for the human, not the reviewer)

## 9. Check sign-off                     ← human completes Check here
- Disposition confirmed / overridden:
- Outcome: merged-wider
- Iteration delta (if iterating): split parent: children 1018/1019 landed; #633 closed completed 2026-12-07
- By / date: Eduard Ralph / 2026-12-16

## 10. Act candidates (hints for the next Act review)
- (empty is the common case)
