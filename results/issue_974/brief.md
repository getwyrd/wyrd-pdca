# Brief — issue 974 / part-staging-request-check-and-abort-wording

- **Slug:** part-staging-request-check-and-abort-wording
- **Track:** alpha
- **Defect:** two gaps in staging one part of a multipart upload (`crates/core/src/multipart/stage.rs`).
  (1) A request with `max_part_chunks = 0` passes `StageRequest::check` (`:305-343`), whose rule is that a
  request no staging can honour is refused before anything is read or written. It reserves a slot and
  returns a staged part of zero chunks with `chunk_bound_exceeded` set.
  (2) A comment promises more than the code does. When the outcome of a chunk's intent commit is unknown,
  the code finds out later whether it landed. Found through the entry or slot read, the chunk is written
  even if the upload was aborted meanwhile. Found after the session was read as moved, it is refused. The
  comment at `:2417-2418` ("under a session no longer `Open` this is the refusal, and no fragment of the
  chunk is written") is true only for the second path. The public doc of `stage_part` makes the same
  promise to callers (`:1489-1492`): a session that leaves `Open` while the part stages is answered
  `NoSuchUpload`. That is not true of an Abort which staging never sees.
- **Success criterion:** (a) `max_part_chunks = 0` is refused with `Stop::InvalidRequest` by both entry
  points (`reserve_slot` and `stage_part`), with a reason that names the field. No store read, no commit
  and no fragment write happens, and no body is read. `max_part_chunks = 1` still works. The new test
  `crates/core/tests/multipart_stage_zero_chunk_bound.rs` covers this;
  (b) the comments say what each path does, and two tests in
  `crates/core/tests/multipart_upload_part_stage.rs` pin both. In each, chunk 1's intent is held with an
  unknown outcome, then lands, and then a real Abort runs (the hook `[ReleaseHeld, Abort]`). What differs
  is the read after which that happens:
  - after the **first entry read**: the slot read that follows sees the landed batch, the chunk is adopted
    without a look at the session, and the call ends `Staged`, with the chunk's fragments written;
  - after the **slot read** that follows it: that read's answer is from before the landing, so the session
    is read next and found moved, and the call ends `NoSuchUpload` with no fragment written.
  In both, the test checks that the owned entry is durable when the call returns. Without that, the second
  one would only repeat `e_prime_2_a_held_intent_then_an_abort_stops_with_nothing_in_doubt` (`:4123`),
  where the intent never lands. `cargo xtask ci` is green.
- **Falsifiability:** (a) is RED on the plain cargo runner: on the base the call returns a staged part and
  makes one commit. (b) changes no behaviour, so its tests are green before and after. They pin the rule
  the comments then state, and only (a) carries the red leg.
- **Repo + branch target:** getwyrd/wyrd @ main
- **Ordering note:** shares no file with another bundle of this batch. Intake cap: the human overrode the
  cap for this id on 2026-12-28; it is bundle 8 of 6 in track alpha.
- **Surfaces:** data
- **Difficulty:** low
- **Scope:** the request check, and the wording of the adopt rule with tests for both paths, in the
  comment at `:2417` and in the public doc of `stage_part` (`:1477-1494`). That doc must say that a move of
  the session which staging **observes** is answered `NoSuchUpload` (its exception for an unsettled write
  stays), that an Abort it does not observe before it finishes can still end `Staged`, and that what was
  staged then stays for the reaper. Its list of refused requests gains the zero `max_part_chunks`.
  **Decided at
  Plan, between the issue's two options:** the behaviour stays and the comment changes. The ordinary path
  does not look at the session again either: an intent that commits is adopted at once (`:2356`), since
  its own batch required the session to be `Open`, and an Abort just after that commit meets the same
  fragments. They are safe: the entry is durable before any write and evidences them for reclamation. An
  extra session read would only narrow the window. / out of scope: any change to what is written after an
  Abort; the other limits in `StageRequest::check`; the renewal path's comment at `:1765`, unless it is
  wrong in the same way.
- **Repro instruction:** stage a 64-byte body with `max_part_chunks: 0`. It returns `Ok(Staged)` with no
  chunks after one commit that wrote a `slot:` record.
- **External dependencies:** none
- **Test file:** `crates/core/tests/multipart_stage_zero_chunk_bound.rs` (NEW), so that the verify gate
  has an added test to turn red. It must be the only file the patch adds under a `tests/` directory. The
  two pinning tests go into the existing `multipart_upload_part_stage.rs`, whose rig they need.
- **Citations expected:** path:line on the target branch for every change. Peers Do may open: the abort
  hook and rig at `crates/core/tests/multipart_upload_part_stage.rs:637-800`, and the tests at
  `:3834` and `:3887`, which already drive the held intent through the slot read and through a moved session.
- **Prior-art check (triage cycles):** by path. Follow-up of #932. The later changes to `stage.rs` touch
  neither point. No open PR touches it, and no rejected attempt was found.
- **Disposition hint:** likely-fix

## STOP discipline

Draft only until Check sign-off. The PR must not be marked ready before sign-off accepts.

Plan-review response (2026-12-28): both findings hold; brief revised. (1) The public doc of `stage_part` makes the same false
promise, so it is now in scope, with what it must say. (2) The two tests now name the exact read after
which the held intent lands and the Abort runs, because the two places give opposite results. Both also
check that the entry is durable, so the refusal test covers a case that no existing test does.

## Iteration 1 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 1): rebuilding for the implementation-level findings — `crates/core/src/multipart/stage.rs:1500`: The new claim that “nothing looks after the last chunk” is too strong. When the body length is an exact multiple of `chunk_size`, `run` stages the final full chunk at `crates/core/src/multipart/stage.rs:2142`, then awaits EOF through `renewing` at `crates/core/src/multipart/stage.rs:2115`. If EOF remains pending until renewal is due, that renewal can observe an Abort and return `NoSuchUpload` after all fragments have been written. Say that there is no unconditional final session check, while renewals can still observe the session until staging returns.. Deferred, not addressed here: 3 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v1/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).

## Iteration 2 — carry-forward (from the previous attempt)
- Sign-off rationale: Auto-iterate (round 2): rebuilding for the implementation-level findings — T4 Contribution — Confirm the affected-path search covered merged history and closed/rejected work — the brief records that search, but this target contains one synthetic base commit and no remotes, so duplicate/rejected-work risk cannot be independently settled from the supplied evidence (`brief.md:61`, `reviewer-history.log:1`).. Deferred, not addressed here: 2 finding(s) that need human judgment, held in deferred-findings.json for the human at handover — not build work
- Full previous attempt preserved in `iteration-v2/` (patch.diff, build-notes.md, SUMMARY.md, check-*).
- Address the above; do NOT re-attempt the rejected approach unchanged. Satisfy the brief's Success criterion (the end result).
